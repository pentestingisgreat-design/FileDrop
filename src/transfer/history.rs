//! Persistent transfer history stored as JSON Lines.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::error::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Sent,
    Received,
}

impl Direction {
    pub fn label(self) -> &'static str {
        match self {
            Direction::Sent => "SENT",
            Direction::Received => "RECV",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TransferStatus {
    Completed,
    Failed,
    Cancelled,
    Rejected,
}

impl TransferStatus {
    pub fn label(&self) -> &'static str {
        match self {
            TransferStatus::Completed => "completed",
            TransferStatus::Failed => "failed",
            TransferStatus::Cancelled => "cancelled",
            TransferStatus::Rejected => "rejected",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: String,
    pub direction: Direction,
    pub peer: String,
    pub file_count: usize,
    pub bytes: u64,
    pub status: TransferStatus,
    pub started_at: DateTime<Utc>,
    pub finished_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl HistoryEntry {
    pub fn new(
        direction: Direction,
        peer: impl Into<String>,
        file_count: usize,
        bytes: u64,
        status: TransferStatus,
        started_at: DateTime<Utc>,
    ) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            direction,
            peer: peer.into(),
            file_count,
            bytes,
            status,
            started_at,
            finished_at: Utc::now(),
            error: None,
        }
    }

    pub fn with_error(mut self, error: impl Into<String>) -> Self {
        self.error = Some(error.into());
        self
    }
}

#[derive(Debug)]
pub struct HistoryStore {
    path: PathBuf,
    entries: Vec<HistoryEntry>,
}

impl HistoryStore {
    /// Load existing history. Malformed trailing lines are ignored so a crash
    /// during append cannot make the application unusable.
    pub fn load(path: impl AsRef<Path>) -> Self {
        let path = path.as_ref().to_path_buf();
        let mut entries = Vec::new();
        if let Ok(text) = fs::read_to_string(&path) {
            for line in text.lines() {
                if line.trim().is_empty() {
                    continue;
                }
                match serde_json::from_str::<HistoryEntry>(line) {
                    Ok(entry) => entries.push(entry),
                    Err(err) => tracing::warn!(error = %err, "skipping malformed history entry"),
                }
            }
        }
        if entries.len() > 1000 {
            entries.drain(..entries.len() - 1000);
        }
        Self { path, entries }
    }

    pub fn add(&mut self, entry: HistoryEntry) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let line = serde_json::to_string(&entry)?;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        writeln!(file, "{line}")?;
        self.entries.push(entry);
        if self.entries.len() > 1000 {
            self.entries.remove(0);
        }
        Ok(())
    }

    /// Newest first.
    pub fn recent(&self, limit: usize) -> Vec<&HistoryEntry> {
        self.entries.iter().rev().take(limit).collect()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appends_and_reloads_history() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.jsonl");
        let mut store = HistoryStore::load(&path);
        let entry = HistoryEntry::new(
            Direction::Received,
            "laptop",
            2,
            4096,
            TransferStatus::Completed,
            Utc::now(),
        );
        store.add(entry.clone()).unwrap();
        let reloaded = HistoryStore::load(&path);
        assert_eq!(reloaded.len(), 1);
        let first = reloaded.recent(1)[0];
        assert_eq!(first.id, entry.id);
        assert_eq!(first.direction, Direction::Received);
        assert_eq!(first.status, TransferStatus::Completed);
    }

    #[test]
    fn malformed_lines_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.jsonl");
        fs::write(&path, "not json\n{\"partial\": true}\n").unwrap();
        let store = HistoryStore::load(&path);
        assert_eq!(store.len(), 0);
    }

    #[test]
    fn recent_returns_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = HistoryStore::load(dir.path().join("history.jsonl"));
        for i in 0..3 {
            store
                .add(HistoryEntry::new(
                    Direction::Sent,
                    format!("peer-{i}"),
                    1,
                    i as u64,
                    TransferStatus::Completed,
                    Utc::now(),
                ))
                .unwrap();
        }
        let recent = store.recent(2);
        assert_eq!(recent[0].peer, "peer-2");
        assert_eq!(recent[1].peer, "peer-1");
    }
}
