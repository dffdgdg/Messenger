//! Background maintenance worker for expired `pending_uploads` and `file_deletion_outbox`.

use std::time::Duration;

use messenger_server_app::ports::FileRepository as _;
use messenger_server_infra::security::resolve_under_root;
use tokio::sync::watch;

use crate::state::AppState;

const DELETION_BATCH_SIZE: u32 = 50;

/// Executes one maintenance pass (reap expired pending uploads + unlink due outbox files).
///
/// Exposed for deterministic integration testing without waiting on background timers.
pub async fn run_file_maintenance_tick(state: &AppState) -> (u64, u64) {
    let reaped = match state.file_repo.reap_expired_pending_uploads().await {
        Ok(n) => n,
        Err(err) => {
            tracing::warn!(error = %err, "failed to reap expired pending uploads");
            0
        }
    };

    let items = match state
        .file_repo
        .claim_due_deletions(DELETION_BATCH_SIZE)
        .await
    {
        Ok(list) => list,
        Err(err) => {
            tracing::warn!(error = %err, "failed to claim due file deletions");
            return (reaped, 0);
        }
    };

    let mut deleted_count = 0_u64;
    for item in items {
        let Ok(path) = resolve_under_root(&state.uploads_dir, &item.storage_key) else {
            tracing::error!(
                outbox_id = item.id,
                key = %item.storage_key,
                "refusing to delete outbox key outside uploads root"
            );
            let _ = state.file_repo.complete_deletion(item.id).await;
            continue;
        };

        match tokio::fs::remove_file(&path).await {
            Ok(()) => {
                let _ = state.file_repo.complete_deletion(item.id).await;
                deleted_count += 1;
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                let _ = state.file_repo.complete_deletion(item.id).await;
                deleted_count += 1;
            }
            Err(err) => {
                tracing::warn!(
                    outbox_id = item.id,
                    key = %item.storage_key,
                    error = %err,
                    "failed to delete file from outbox; scheduling retry"
                );
                let _ = state.file_repo.retry_deletion(item.id, item.attempts).await;
            }
        }
    }

    if let Err(err) = state.users.expire_statuses().await {
        tracing::warn!(error = %err, "failed to expire user statuses");
    }

    (reaped, deleted_count)
}

pub fn spawn_file_maintenance(
    state: AppState,
    interval: Duration,
    mut shutdown: watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _ = ticker.tick() => {
                    let _ = run_file_maintenance_tick(&state).await;
                }
                _ = shutdown.changed() => {
                    if *shutdown.borrow() {
                        break;
                    }
                }
            }
        }
    })
}

/// Dispatches up to `batch_size` due scheduled messages atomically (`FOR UPDATE SKIP LOCKED`).
/// Exposed for deterministic integration testing without waiting on background timers.
pub async fn run_scheduled_dispatch_tick(state: &AppState) -> u64 {
    let due = match state.scheduled_repo.claim_due(20).await {
        Ok(list) => list,
        Err(err) => {
            tracing::warn!(error = %err, "failed to claim due scheduled messages");
            return 0;
        }
    };
    let mut sent = 0_u64;
    for rec in due {
        match state
            .messaging
            .send_message_with_silent(
                rec.chat_id,
                rec.sender_id,
                format!("sched-{}", rec.id),
                Some(&rec.content),
                rec.reply_to_message_id,
                None,
                rec.is_silent,
                Vec::new(),
            )
            .await
        {
            Ok(msg) => {
                let _ = state.scheduled_repo.mark_sent(rec.id, msg.id).await;
                sent += 1;
            }
            Err(err) => {
                tracing::warn!(
                    scheduled_id = rec.id,
                    error = %err,
                    "failed to dispatch scheduled message"
                );
                let _ = state
                    .scheduled_repo
                    .mark_failed(rec.id, &err.to_string())
                    .await;
            }
        }
    }
    sent
}

pub fn spawn_scheduled_dispatcher(
    state: AppState,
    interval: Duration,
    mut shutdown: watch::Receiver<bool>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _ = ticker.tick() => {
                    let _ = run_scheduled_dispatch_tick(&state).await;
                }
                _ = shutdown.changed() => {
                    if *shutdown.borrow() {
                        break;
                    }
                }
            }
        }
    })
}
