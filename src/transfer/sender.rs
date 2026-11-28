//! Orchestrates a complete send: create session, wait for receiver approval,
//! stream files with progress, and honour cancellation.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::network::client::{TransferClient, UploadContext};
use crate::transfer::{PreparedSend, ProgressHandle};

pub const APPROVAL_TIMEOUT: Duration = Duration::from_secs(600);
const POLL_INTERVAL: Duration = Duration::from_millis(400);
const CANCEL_POLL: Duration = Duration::from_millis(150);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendStatus {
    Completed,
    Cancelled,
    Rejected,
    Failed,
}

impl SendStatus {
    pub fn label(self) -> &'static str {
        match self {
            SendStatus::Completed => "completed",
            SendStatus::Cancelled => "cancelled",
            SendStatus::Rejected => "rejected",
            SendStatus::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone)]
pub struct SendOutcome {
    pub status: SendStatus,
    pub message: String,
}

fn set_failed(progress: &ProgressHandle, message: &str) -> SendOutcome {
    let mut p = progress
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    p.phase = "failed".to_string();
    p.error = Some(message.to_string());
    p.finished = true;
    SendOutcome {
        status: SendStatus::Failed,
        message: message.to_string(),
    }
}

fn set_cancelled(progress: &ProgressHandle) -> SendOutcome {
    let mut p = progress
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    p.phase = "cancelled".to_string();
    p.finished = true;
    SendOutcome {
        status: SendStatus::Cancelled,
        message: "transfer cancelled".to_string(),
    }
}

pub async fn send_prepared(
    client: &TransferClient,
    token: &str,
    prepared: &PreparedSend,
    progress: ProgressHandle,
    cancel: Arc<AtomicBool>,
) -> SendOutcome {
    let manifest = &prepared.manifest;
    {
        let mut p = progress
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        p.phase = "creating session".to_string();
        p.files_total = manifest.files.len();
        p.total_bytes = manifest.total_bytes;
        p.files_done = 0;
        p.bytes = 0;
    }
    let session = match client
        .create_session(token, &manifest.sender, manifest.files.clone())
        .await
    {
        Ok(session) => session,
        Err(err) => return set_failed(&progress, &format!("could not create session: {err}")),
    };
    let session_id = session.session_id.clone();
    {
        let mut p = progress
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        p.phase = if session.status == "pending" {
            "waiting for receiver approval".to_string()
        } else {
            "starting transfer".to_string()
        };
    }

    // Wait for the receiver to approve (or reject) the transfer.
    let deadline = Instant::now() + APPROVAL_TIMEOUT;
    loop {
        if cancel.load(Ordering::SeqCst) {
            let _ = client.cancel(token, &session_id).await;
            return set_cancelled(&progress);
        }
        if Instant::now() >= deadline {
            let _ = client.cancel(token, &session_id).await;
            return set_failed(&progress, "timed out waiting for receiver approval");
        }
        match client.session_status(token, &session_id).await {
            Ok(status) => match status.status.as_str() {
                "pending" => {}
                "approved" | "transferring" => break,
                "rejected" => {
                    let mut p = progress
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    p.phase = "rejected".to_string();
                    p.finished = true;
                    return SendOutcome {
                        status: SendStatus::Rejected,
                        message: "receiver rejected the transfer".to_string(),
                    };
                }
                "cancelled" => return set_cancelled(&progress),
                "failed" => {
                    let reason = status
                        .error
                        .unwrap_or_else(|| "receiver reported a failure".to_string());
                    return set_failed(&progress, &reason);
                }
                other => {
                    return set_failed(&progress, &format!("unexpected session state: {other}"))
                }
            },
            Err(err) => {
                let _ = client.cancel(token, &session_id).await;
                return set_failed(&progress, &format!("lost contact with receiver: {err}"));
            }
        }
        tokio::time::sleep(POLL_INTERVAL).await;
    }

    let started = Instant::now();
    let mut completed_bytes: u64 = 0;
    for (index, file) in manifest.files.iter().enumerate() {
        if cancel.load(Ordering::SeqCst) {
            let _ = client.cancel(token, &session_id).await;
            return set_cancelled(&progress);
        }
        let Some(origin) = prepared.origins.get(index) else {
            return set_failed(&progress, "internal manifest mismatch");
        };
        {
            let mut p = progress
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            p.phase = "transferring".to_string();
            p.current_file = file.path.clone();
            p.files_done = index;
            p.bytes = completed_bytes;
        }
        let context = UploadContext {
            progress: progress.clone(),
            total_bytes: manifest.total_bytes,
            completed_bytes,
            started,
            cancel: cancel.clone(),
        };
        let upload = client.upload_file(
            token,
            &session_id,
            index,
            origin,
            file.size,
            &file.sha256,
            context,
        );
        tokio::pin!(upload);
        let mut ticker = tokio::time::interval(CANCEL_POLL);
        let result = loop {
            tokio::select! {
                result = &mut upload => break result,
                _ = ticker.tick() => {
                    if cancel.load(Ordering::SeqCst) {
                        let _ = client.cancel(token, &session_id).await;
                        return set_cancelled(&progress);
                    }
                }
            }
        };
        match result {
            Ok(()) => {
                completed_bytes = completed_bytes.saturating_add(file.size);
                let mut p = progress
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                p.files_done = index + 1;
                p.bytes = completed_bytes;
                p.current_file.clear();
            }
            Err(err) => {
                if cancel.load(Ordering::SeqCst) {
                    let _ = client.cancel(token, &session_id).await;
                    return set_cancelled(&progress);
                }
                let _ = client.cancel(token, &session_id).await;
                return set_failed(&progress, &format!("'{}' failed: {err}", file.path));
            }
        }
    }
    {
        let mut p = progress
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        p.phase = "completed".to_string();
        p.finished = true;
        p.files_done = manifest.files.len();
        p.bytes = manifest.total_bytes;
        p.eta_secs = Some(0);
    }
    SendOutcome {
        status: SendStatus::Completed,
        message: format!(
            "sent {} file(s), {} bytes",
            manifest.files.len(),
            manifest.total_bytes
        ),
    }
}
