//! Shared transfer progress rendered by the TUI.

use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Default)]
pub struct TransferProgress {
    pub phase: String,
    pub peer: String,
    pub files_total: usize,
    pub files_done: usize,
    pub current_file: String,
    pub bytes: u64,
    pub total_bytes: u64,
    pub speed_bps: f64,
    pub eta_secs: Option<u64>,
    pub error: Option<String>,
    pub finished: bool,
}

impl TransferProgress {
    pub fn fraction(&self) -> f64 {
        if self.total_bytes == 0 {
            if self.finished {
                1.0
            } else {
                0.0
            }
        } else {
            (self.bytes as f64 / self.total_bytes as f64).clamp(0.0, 1.0)
        }
    }
}

/// Thread-safe handle shared between a background transfer task and the UI.
pub type ProgressHandle = Arc<Mutex<TransferProgress>>;

pub fn new_handle(peer: impl Into<String>) -> ProgressHandle {
    Arc::new(Mutex::new(TransferProgress {
        phase: "starting".to_string(),
        peer: peer.into(),
        ..Default::default()
    }))
}
