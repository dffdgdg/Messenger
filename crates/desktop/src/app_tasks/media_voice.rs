//! Domain async task builders extracted from `app_tasks`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use iced::Task;
use messenger_protocol::ids::MessageId;

use crate::MessengerApp;
use crate::actions::Action;
use crate::audio;
use crate::helpers::{downloads_dir, open_local_path, unique_download_path};
use crate::types::Screen;

impl MessengerApp {
    pub(crate) fn load_downloaded_files_task(&self) -> Task<Action> {
        let Some(cache) = self.cache.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                let rows = cache.list_downloaded_files().await.unwrap_or_default();
                let mut map = BTreeMap::new();
                for r in rows {
                    let p = PathBuf::from(&r.local_path);
                    if p.exists() {
                        map.insert(r.download_url, p);
                    } else {
                        let _ = cache.remove_downloaded_file(&r.download_url).await;
                    }
                }
                map
            },
            Action::DownloadedFilesLoaded,
        )
    }

    pub(crate) fn open_or_download_attachment(
        &mut self,
        download_url: String,
        file_name: String,
    ) -> Task<Action> {
        let existing = match &mut self.screen {
            Screen::Workspace(ws) => {
                let hit = ws.downloaded_files.get(&download_url).cloned();
                if let Some(ref p) = hit
                    && !p.exists()
                {
                    ws.downloaded_files.remove(&download_url);
                    if let Some(cache) = self.cache.clone() {
                        let url_del = download_url.clone();
                        drop(tokio::spawn(async move {
                            let _ = cache.remove_downloaded_file(&url_del).await;
                        }));
                    }
                    None
                } else {
                    hit
                }
            }
            _ => None,
        };
        if let Some(path) = existing {
            open_local_path(&path);
            return self.show_toast(format!("Открыто: {file_name}"));
        }
        self.download_task(download_url, file_name)
    }

    pub(crate) fn seek_voice(
        &mut self,
        message_id: MessageId,
        download_url: String,
        duration_ms: u32,
        fraction: f32,
    ) -> Task<Action> {
        let clamped = fraction.clamp(0.0, 0.99);
        let (is_active, cached) = match &self.screen {
            Screen::Workspace(ws) => (
                ws.voice_playback.message_id == Some(message_id) && !ws.voice_playback.finished,
                ws.voice_cache.get(&message_id).cloned(),
            ),
            _ => return Task::none(),
        };
        if is_active {
            self.voice_player.seek(message_id, clamped);
            let snap = self.voice_player.snapshot();
            if let Screen::Workspace(ws) = &mut self.screen {
                ws.voice_playback = snap;
            }
            return Task::none();
        }
        if let Some(bytes) = cached {
            return match self
                .voice_player
                .play_ogg_at(message_id, &bytes, duration_ms, clamped)
            {
                Ok(()) => {
                    let snap = self.voice_player.snapshot();
                    if let Screen::Workspace(ws) = &mut self.screen {
                        ws.voice_playback = snap;
                    }
                    Task::none()
                }
                Err(err) => self.show_toast(err),
            };
        }
        self.load_voice_bytes_task(message_id, download_url, duration_ms, clamped)
    }

    pub(crate) fn load_voice_bytes_task(
        &mut self,
        message_id: MessageId,
        download_url: String,
        duration_ms: u32,
        start_fraction: f32,
    ) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        if let Screen::Workspace(ws) = &mut self.screen {
            ws.voice_loading_id = Some(message_id);
        }
        Task::perform(
            async move {
                let res = auth
                    .download_bytes(&download_url)
                    .await
                    .map_err(|e| e.to_string());
                Action::VoiceBytesLoaded {
                    message_id,
                    duration_ms,
                    start_fraction,
                    result: res,
                }
            },
            |m| m,
        )
    }

    pub(crate) fn toggle_voice_play(
        &mut self,
        message_id: MessageId,
        download_url: String,
        duration_ms: u32,
    ) -> Task<Action> {
        let current = match &self.screen {
            Screen::Workspace(ws) => (
                ws.voice_playback.clone(),
                ws.voice_cache.get(&message_id).cloned(),
            ),
            _ => return Task::none(),
        };
        if current.0.message_id == Some(message_id) && !current.0.finished {
            if current.0.paused {
                self.voice_player.resume();
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.voice_playback.paused = false;
                }
            } else {
                self.voice_player.pause();
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.voice_playback.paused = true;
                }
            }
            return Task::none();
        }

        if let Some(bytes) = current.1 {
            return match self.voice_player.play_ogg(message_id, &bytes, duration_ms) {
                Ok(()) => {
                    if let Screen::Workspace(ws) = &mut self.screen {
                        ws.voice_playback = audio::PlaybackSnapshot {
                            message_id: Some(message_id),
                            paused: false,
                            position_ms: 0,
                            duration_ms,
                            speed: ws.voice_playback.speed,
                            finished: false,
                            error: None,
                        };
                    }
                    Task::none()
                }
                Err(err) => self.show_toast(err),
            };
        }

        self.load_voice_bytes_task(message_id, download_url, duration_ms, 0.0)
    }

    pub(crate) fn download_task(&self, download_url: String, file_name: String) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let url_ret = download_url.clone();
        let name_ret = file_name.clone();
        Task::perform(
            async move {
                let bytes = auth
                    .download_bytes(&download_url)
                    .await
                    .map_err(|e| e.to_string())?;
                let dir = downloads_dir();
                tokio::fs::create_dir_all(&dir)
                    .await
                    .map_err(|e| e.to_string())?;
                let safe_name = file_name.rsplit(['/', '\\']).next().unwrap_or("attachment");
                let dest = unique_download_path(&dir, safe_name);
                let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
                tokio::fs::write(&dest, bytes)
                    .await
                    .map_err(|e| e.to_string())?;
                Ok((dest, len))
            },
            move |result| Action::DownloadFinished {
                download_url: url_ret,
                file_name: name_ret,
                result,
            },
        )
    }

    pub(crate) fn send_voice_record_task(&mut self) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let (chat_id, reply_id) = match &mut self.screen {
            Screen::Workspace(ws) => {
                ws.voice_recording = None;
                let Some(cid) = ws.selected_chat_id else {
                    self.voice_recorder.cancel();
                    return Task::none();
                };
                let rid = ws.reply_to.take().map(|r| r.message_id);
                (cid, rid)
            }
            _ => return Task::none(),
        };
        let rec_handle = self.voice_recorder.clone();
        Task::perform(
            async move {
                let recorded = tokio::task::spawn_blocking(move || rec_handle.finish())
                    .await
                    .map_err(|e| e.to_string())??;
                auth.send_voice_message(
                    chat_id,
                    recorded.ogg_bytes,
                    recorded.duration_ms,
                    &recorded.waveform,
                    reply_id,
                )
                .await
                .map_err(|e| e.to_string())
            },
            |res| Action::VoiceRecordFinished(Box::new(res)),
        )
    }
}
