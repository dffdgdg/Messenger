//! Typed `/ws/v1` WebSocket client with ticket auth, outbound commands, heartbeat RTT, and backoff reconnect.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::{SinkExt as _, StreamExt as _};
use messenger_protocol::PROTOCOL_VERSION;
use messenger_protocol::ids::UserId;
use messenger_protocol::ws::{ClientEvent, ServerEvent};
use tokio::sync::{mpsc, watch};
use tokio_tungstenite::tungstenite::Message;
use tracing::{debug, info, warn};

use crate::ClientConfig;
use crate::auth::AuthSessionManager;
use crate::error::{ClientError, ClientResult};

#[derive(Debug, Clone, PartialEq)]
pub enum WsConnectionEvent {
    Connecting,
    Connected {
        user_id: UserId,
        protocol_version: u16,
    },
    PingRtt {
        millis: u64,
    },
    ServerEvent(Box<ServerEvent>),
    Disconnected {
        reason: String,
    },
}

/// Spawns a managed `/ws/v1` loop without outbound commands.
pub fn spawn_ws_loop(
    auth: Arc<AuthSessionManager>,
    config: ClientConfig,
    events_tx: mpsc::Sender<WsConnectionEvent>,
    shutdown_rx: watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    let (_tx, rx) = mpsc::channel(1);
    spawn_ws_loop_with_outbound(auth, config, events_tx, rx, shutdown_rx)
}

/// Spawns a managed `/ws/v1` loop forwarding `outbound_rx` client events over the active socket.
pub fn spawn_ws_loop_with_outbound(
    auth: Arc<AuthSessionManager>,
    config: ClientConfig,
    events_tx: mpsc::Sender<WsConnectionEvent>,
    mut outbound_rx: mpsc::Receiver<ClientEvent>,
    mut shutdown_rx: watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut backoff = config.ws_reconnect_min_backoff;

        loop {
            if *shutdown_rx.borrow() {
                break;
            }

            let _ = events_tx.send(WsConnectionEvent::Connecting).await;
            match run_single_connection(
                &auth,
                &config,
                &events_tx,
                &mut outbound_rx,
                &mut shutdown_rx,
            )
            .await
            {
                Ok(()) => {
                    backoff = config.ws_reconnect_min_backoff;
                    if *shutdown_rx.borrow() {
                        break;
                    }
                    let _ = events_tx
                        .send(WsConnectionEvent::Disconnected {
                            reason: "connection closed".to_owned(),
                        })
                        .await;
                }
                Err(err) => {
                    warn!(error = %err, backoff_secs = backoff.as_secs(), "ws connection failed");
                    let _ = events_tx
                        .send(WsConnectionEvent::Disconnected {
                            reason: err.to_string(),
                        })
                        .await;
                    if matches!(
                        err,
                        ClientError::Unauthorized(_) | ClientError::Forbidden(_)
                    ) {
                        break;
                    }
                }
            }

            tokio::select! {
                () = tokio::time::sleep(backoff) => {}
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                }
            }
            backoff = (backoff * 2).min(config.ws_reconnect_max_backoff);
        }
    })
}

async fn run_single_connection(
    auth: &AuthSessionManager,
    config: &ClientConfig,
    events_tx: &mpsc::Sender<WsConnectionEvent>,
    outbound_rx: &mut mpsc::Receiver<ClientEvent>,
    shutdown_rx: &mut watch::Receiver<bool>,
) -> ClientResult<()> {
    let ticket = auth.issue_ws_ticket().await?;
    let ws_url = auth.clients().ws_url("/ws/v1", &ticket.ticket)?;
    let (stream, _) = tokio_tungstenite::connect_async(ws_url.as_str())
        .await
        .map_err(|e| ClientError::WebSocket(e.to_string()))?;
    let (mut writer, mut reader) = stream.split();

    let hello = serde_json::to_string(&ClientEvent::Hello {
        protocol_version: PROTOCOL_VERSION,
    })
    .map_err(|e| ClientError::Serialization(e.to_string()))?;
    writer
        .send(Message::Text(hello.into()))
        .await
        .map_err(|e| ClientError::WebSocket(e.to_string()))?;

    let mut pending_pings: HashMap<u64, Instant> = HashMap::new();
    let mut next_nonce: u64 = 1;
    let mut heartbeat = tokio::time::interval(config.ws_heartbeat_interval);
    heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    let _ = writer.send(Message::Close(None)).await;
                    return Ok(());
                }
            }
            Some(outbound) = outbound_rx.recv() => {
                let payload = serde_json::to_string(&outbound)
                    .map_err(|e| ClientError::Serialization(e.to_string()))?;
                writer
                    .send(Message::Text(payload.into()))
                    .await
                    .map_err(|e| ClientError::WebSocket(e.to_string()))?;
            }
            _ = heartbeat.tick() => {
                let nonce = next_nonce;
                next_nonce = next_nonce.wrapping_add(1);
                pending_pings.insert(nonce, Instant::now());
                let payload = serde_json::to_string(&ClientEvent::Ping { nonce })
                    .map_err(|e| ClientError::Serialization(e.to_string()))?;
                writer
                    .send(Message::Text(payload.into()))
                    .await
                    .map_err(|e| ClientError::WebSocket(e.to_string()))?;
            }
            maybe_frame = reader.next() => {
                let Some(frame_res) = maybe_frame else {
                    return Ok(());
                };
                let frame = frame_res.map_err(|e| ClientError::WebSocket(e.to_string()))?;
                match frame {
                    Message::Text(text) => {
                        let event: ServerEvent = serde_json::from_str(&text)
                            .map_err(|e| ClientError::Serialization(e.to_string()))?;
                        handle_server_event(event, &mut pending_pings, events_tx).await;
                    }
                    Message::Ping(bytes) => {
                        writer
                            .send(Message::Pong(bytes))
                            .await
                            .map_err(|e| ClientError::WebSocket(e.to_string()))?;
                    }
                    Message::Close(_) => return Ok(()),
                    Message::Binary(_) | Message::Pong(_) | Message::Frame(_) => {}
                }
            }
        }
    }
}

async fn handle_server_event(
    event: ServerEvent,
    pending_pings: &mut HashMap<u64, Instant>,
    events_tx: &mpsc::Sender<WsConnectionEvent>,
) {
    match event {
        ServerEvent::Hello {
            protocol_version,
            user_id,
            ..
        } => {
            info!(%user_id, protocol_version, "ws connected");
            let _ = events_tx
                .send(WsConnectionEvent::Connected {
                    user_id,
                    protocol_version,
                })
                .await;
        }
        ServerEvent::Pong { nonce } => {
            if let Some(sent_at) = pending_pings.remove(&nonce) {
                let elapsed: Duration = sent_at.elapsed();
                let millis = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
                debug!(millis, "ws pong received");
                let _ = events_tx.send(WsConnectionEvent::PingRtt { millis }).await;
            }
        }
        other => {
            let _ = events_tx
                .send(WsConnectionEvent::ServerEvent(Box::new(other)))
                .await;
        }
    }
}

/// Runs a reconnecting authenticated binary Opus WebSocket relay for an active call.
#[expect(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "reconnecting binary call audio relay with heartbeat watchdog and manual retry signal"
)]
pub async fn run_call_audio_ws(
    auth: Arc<AuthSessionManager>,
    call_id: uuid::Uuid,
    mut outbound_rx: mpsc::Receiver<Vec<u8>>,
    inbound_tx: mpsc::Sender<Vec<u8>>,
    connected: Arc<std::sync::atomic::AtomicBool>,
    reconnect_attempt: Arc<std::sync::atomic::AtomicU32>,
    mut reconnect_rx: watch::Receiver<u64>,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    use std::sync::atomic::Ordering;

    const PING_INTERVAL: Duration = Duration::from_secs(10);
    const READ_TIMEOUT: Duration = Duration::from_secs(25);

    let mut backoff = Duration::from_millis(250);
    let mut attempt: u32 = 0;
    let path = format!("/ws/v1/calls/{call_id}/audio");

    loop {
        if *shutdown_rx.borrow() {
            break;
        }
        attempt = attempt.saturating_add(1);
        reconnect_attempt.store(attempt, Ordering::Relaxed);
        let Ok(ticket) = auth.issue_ws_ticket().await else {
            connected.store(false, Ordering::Relaxed);
            tokio::select! {
                () = tokio::time::sleep(backoff) => {}
                _ = reconnect_rx.changed() => {
                    backoff = Duration::from_millis(250);
                }
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                }
            }
            backoff = (backoff * 2).min(Duration::from_secs(5));
            continue;
        };
        let Ok(ws_url) = auth.clients().ws_url(&path, &ticket.ticket) else {
            break;
        };
        match tokio_tungstenite::connect_async(ws_url.as_str()).await {
            Ok((stream, _)) => {
                backoff = Duration::from_millis(250);
                attempt = 0;
                reconnect_attempt.store(0, Ordering::Relaxed);
                connected.store(true, Ordering::Relaxed);
                let (mut writer, mut reader) = stream.split();
                let mut last_rx = Instant::now();
                let mut heartbeat = tokio::time::interval(PING_INTERVAL);
                heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                heartbeat.tick().await;
                loop {
                    tokio::select! {
                        _ = shutdown_rx.changed() => {
                            if *shutdown_rx.borrow() {
                                let _ = writer.send(Message::Close(None)).await;
                                connected.store(false, Ordering::Relaxed);
                                reconnect_attempt.store(0, Ordering::Relaxed);
                                return;
                            }
                        }
                        _ = reconnect_rx.changed() => {
                            let _ = writer.send(Message::Close(None)).await;
                            backoff = Duration::from_millis(250);
                            break;
                        }
                        _ = heartbeat.tick() => {
                            if last_rx.elapsed() > READ_TIMEOUT {
                                warn!(%call_id, "call audio ws heartbeat timeout; reconnecting");
                                break;
                            }
                            if writer.send(Message::Ping(Vec::new().into())).await.is_err() {
                                break;
                            }
                        }
                        maybe_out = outbound_rx.recv() => {
                            let Some(pkt) = maybe_out else {
                                let _ = writer.send(Message::Close(None)).await;
                                connected.store(false, Ordering::Relaxed);
                                reconnect_attempt.store(0, Ordering::Relaxed);
                                return;
                            };
                            if writer.send(Message::Binary(pkt.into())).await.is_err() {
                                break;
                            }
                        }
                        maybe_in = reader.next() => {
                            let Some(Ok(frame)) = maybe_in else {
                                break;
                            };
                            last_rx = Instant::now();
                            match frame {
                                Message::Binary(bytes) => {
                                    let _ = inbound_tx.try_send(bytes.to_vec());
                                }
                                Message::Ping(bytes) => {
                                    if writer.send(Message::Pong(bytes)).await.is_err() {
                                        break;
                                    }
                                }
                                Message::Close(_) => break,
                                Message::Text(_) | Message::Pong(_) | Message::Frame(_) => {}
                            }
                        }
                    }
                }
                connected.store(false, Ordering::Relaxed);
            }
            Err(err) => {
                connected.store(false, Ordering::Relaxed);
                warn!(%call_id, attempt, error = %err, "call audio ws connect failed");
            }
        }
        tokio::select! {
            () = tokio::time::sleep(backoff) => {}
            _ = reconnect_rx.changed() => {
                backoff = Duration::from_millis(250);
            }
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    break;
                }
            }
        }
        backoff = (backoff * 2).min(Duration::from_secs(5));
    }
    connected.store(false, Ordering::Relaxed);
    reconnect_attempt.store(0, Ordering::Relaxed);
}

/// Runs a reconnecting authenticated binary JPEG screen-share WebSocket relay for an active call.
pub async fn run_call_screen_ws(
    auth: Arc<AuthSessionManager>,
    call_id: uuid::Uuid,
    mut outbound_rx: mpsc::Receiver<Vec<u8>>,
    inbound_tx: mpsc::Sender<Vec<u8>>,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    const PING_INTERVAL: Duration = Duration::from_secs(10);
    const READ_TIMEOUT: Duration = Duration::from_secs(25);

    let mut backoff = Duration::from_millis(250);
    let path = format!("/ws/v1/calls/{call_id}/screen");

    loop {
        if *shutdown_rx.borrow() {
            break;
        }
        let Ok(ticket) = auth.issue_ws_ticket().await else {
            tokio::select! {
                () = tokio::time::sleep(backoff) => {}
                _ = shutdown_rx.changed() => {
                    if *shutdown_rx.borrow() {
                        break;
                    }
                }
            }
            backoff = (backoff * 2).min(Duration::from_secs(5));
            continue;
        };
        let Ok(ws_url) = auth.clients().ws_url(&path, &ticket.ticket) else {
            break;
        };
        match tokio_tungstenite::connect_async(ws_url.as_str()).await {
            Ok((stream, _)) => {
                backoff = Duration::from_millis(250);
                let (mut writer, mut reader) = stream.split();
                let mut last_rx = Instant::now();
                let mut heartbeat = tokio::time::interval(PING_INTERVAL);
                heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                heartbeat.tick().await;
                loop {
                    tokio::select! {
                        _ = shutdown_rx.changed() => {
                            if *shutdown_rx.borrow() {
                                let _ = writer.send(Message::Close(None)).await;
                                return;
                            }
                        }
                        _ = heartbeat.tick() => {
                            if last_rx.elapsed() > READ_TIMEOUT {
                                warn!(%call_id, "call screen ws heartbeat timeout; reconnecting");
                                break;
                            }
                            if writer.send(Message::Ping(Vec::new().into())).await.is_err() {
                                break;
                            }
                        }
                        maybe_out = outbound_rx.recv() => {
                            let Some(pkt) = maybe_out else {
                                let _ = writer.send(Message::Close(None)).await;
                                return;
                            };
                            if writer.send(Message::Binary(pkt.into())).await.is_err() {
                                break;
                            }
                        }
                        maybe_in = reader.next() => {
                            let Some(Ok(frame)) = maybe_in else {
                                break;
                            };
                            last_rx = Instant::now();
                            match frame {
                                Message::Binary(bytes) => {
                                    let _ = inbound_tx.try_send(bytes.to_vec());
                                }
                                Message::Ping(bytes) => {
                                    if writer.send(Message::Pong(bytes)).await.is_err() {
                                        break;
                                    }
                                }
                                Message::Close(_) => break,
                                Message::Text(_) | Message::Pong(_) | Message::Frame(_) => {}
                            }
                        }
                    }
                }
            }
            Err(err) => {
                warn!(%call_id, error = %err, "call screen ws connect failed");
            }
        }
        tokio::select! {
            () = tokio::time::sleep(backoff) => {}
            _ = shutdown_rx.changed() => {
                if *shutdown_rx.borrow() {
                    break;
                }
            }
        }
        backoff = (backoff * 2).min(Duration::from_secs(5));
    }
}
