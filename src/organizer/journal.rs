//! Append-only operation journal and undo support for organizer moves.

use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::storage::move_file_no_overwrite;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JournalEntry {
    pub id: String,
    pub batch_id: String,
    pub timestamp: DateTime<Utc>,
    /// `move` or `undo`.
    pub action: String,
    pub source: PathBuf,
    pub destination: PathBuf,
    pub size: u64,
    /// For undo records, the id of the move that was restored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_id: Option<String>,
}

impl JournalEntry {
    pub fn move_record(batch_id: &str, source: PathBuf, destination: PathBuf, size: u64) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            batch_id: batch_id.to_string(),
            timestamp: Utc::now(),
            action: "move".to_string(),
            source,
            destination,
            size,
            target_id: None,
        }
    }

    fn undo_record(&self) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            batch_id: self.batch_id.clone(),
            timestamp: Utc::now(),
            action: "undo".to_string(),
            source: self.source.clone(),
            destination: self.destination.clone(),
            size: self.size,
            target_id: Some(self.id.clone()),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct UndoReport {
    pub batch_id: Option<String>,
    pub restored: usize,
    pub skipped: Vec<(PathBuf, String)>,
}

#[derive(Debug)]
pub struct JournalStore {
    path: PathBuf,
    entries: Vec<JournalEntry>,
}

impl JournalStore {
    pub fn load(path: impl AsRef<Path>) -> Self {
        let path = path.as_ref().to_path_buf();
        let mut entries = Vec::new();
        if let Ok(text) = fs::read_to_string(&path) {
            for line in text.lines().filter(|l| !l.trim().is_empty()) {
                match serde_json::from_str::<JournalEntry>(line) {
                    Ok(entry) => entries.push(entry),
                    Err(err) => tracing::warn!(error = %err, "skipping malformed journal entry"),
                }
            }
        }
        Self { path, entries }
    }

    pub fn append(&mut self, entry: JournalEntry) -> Result<()> {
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
        Ok(())
    }

    pub fn entries(&self) -> &[JournalEntry] {
        &self.entries
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Undo the most recent move batch that has not already been undone.
    /// Only moves whose destination still exists and whose source path is free
    /// are restored. Nothing is ever deleted.
    pub fn undo_last_batch(&mut self) -> Result<UndoReport> {
        let undone: HashSet<String> = self
            .entries
            .iter()
            .filter(|e| e.action == "undo")
            .filter_map(|e| e.target_id.clone())
            .collect();
        let last_batch = self
            .entries
            .iter()
            .rev()
            .find(|e| e.action == "move" && !undone.contains(&e.id))
            .map(|e| e.batch_id.clone());
        let Some(batch_id) = last_batch else {
            return Ok(UndoReport::default());
        };

        let moves: Vec<JournalEntry> = self
            .entries
            .iter()
            .filter(|e| e.action == "move" && e.batch_id == batch_id && !undone.contains(&e.id))
            .cloned()
            .collect();
        let mut report = UndoReport {
            batch_id: Some(batch_id),
            ..Default::default()
        };
        for entry in moves.iter().rev() {
            if !entry.destination.exists() {
                report.skipped.push((
                    entry.destination.clone(),
                    "file is no longer present".into(),
                ));
                continue;
            }
            if fs::symlink_metadata(&entry.destination)
                .map(|m| !m.is_file())
                .unwrap_or(true)
            {
                report.skipped.push((
                    entry.destination.clone(),
                    "destination is not a regular file".into(),
                ));
                continue;
            }
            if fs::symlink_metadata(&entry.source).is_ok() {
                report
                    .skipped
                    .push((entry.source.clone(), "original location is occupied".into()));
                continue;
            }
            let Some(parent) = entry.source.parent() else {
                report
                    .skipped
                    .push((entry.source.clone(), "invalid source path".into()));
                continue;
            };
            if !parent.is_dir() {
                report.skipped.push((
                    entry.source.clone(),
                    "original directory no longer exists".into(),
                ));
                continue;
            }
            match move_file_no_overwrite(&entry.destination, &entry.source) {
                Ok(()) => {
                    let undo = entry.undo_record();
                    self.append(undo)?;
                    report.restored += 1;
                }
                Err(err) => {
                    report
                        .skipped
                        .push((entry.destination.clone(), err.to_string()));
                }
            }
        }
        if report.restored == 0 && report.skipped.is_empty() {
            return Err(Error::organizer("nothing to undo"));
        }
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn undo_restores_last_batch() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let docs = root.join("Documents");
        fs::create_dir(&docs).unwrap();
        let src = root.join("a.pdf");
        let dst = docs.join("a.pdf");
        fs::write(&src, b"content").unwrap();

        let mut journal = JournalStore::load(root.join("journal.jsonl"));
        let batch = "batch-1";
        move_file_no_overwrite(&src, &dst).unwrap();
        journal
            .append(JournalEntry::move_record(
                batch,
                src.clone(),
                dst.clone(),
                7,
            ))
            .unwrap();
        assert!(!src.exists());

        let report = journal.undo_last_batch().unwrap();
        assert_eq!(report.restored, 1);
        assert_eq!(fs::read_to_string(&src).unwrap(), "content");
        assert!(!dst.exists());
    }

    #[test]
    fn undo_skips_occupied_source_and_preserves_data() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("Documents")).unwrap();
        let src = root.join("a.pdf");
        let dst = root.join("Documents/a.pdf");
        fs::write(&dst, b"moved").unwrap();
        fs::write(&src, b"new occupant").unwrap();

        let mut journal = JournalStore::load(root.join("journal.jsonl"));
        journal
            .append(JournalEntry::move_record("b", src.clone(), dst.clone(), 5))
            .unwrap();
        let report = journal.undo_last_batch().unwrap();
        assert_eq!(report.restored, 0);
        assert_eq!(report.skipped.len(), 1);
        assert_eq!(fs::read_to_string(&src).unwrap(), "new occupant");
        assert_eq!(fs::read_to_string(&dst).unwrap(), "moved");
    }

    #[test]
    fn undo_is_idempotent_across_batches() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("Documents")).unwrap();
        let a = root.join("a.pdf");
        let b = root.join("b.pdf");
        let da = root.join("Documents/a.pdf");
        let db = root.join("Documents/b.pdf");
        fs::write(&a, b"a").unwrap();
        fs::write(&b, b"b").unwrap();
        let mut journal = JournalStore::load(root.join("journal.jsonl"));
        move_file_no_overwrite(&a, &da).unwrap();
        journal
            .append(JournalEntry::move_record("one", a.clone(), da, 1))
            .unwrap();
        move_file_no_overwrite(&b, &db).unwrap();
        journal
            .append(JournalEntry::move_record("two", b.clone(), db, 1))
            .unwrap();

        assert_eq!(journal.undo_last_batch().unwrap().restored, 1); // b
        assert!(b.exists());
        assert_eq!(journal.undo_last_batch().unwrap().restored, 1); // a
        assert!(a.exists());
        assert!(journal.undo_last_batch().unwrap().restored == 0);
    }

    #[test]
    fn malformed_journal_lines_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("journal.jsonl");
        fs::write(&path, "garbage\n").unwrap();
        let store = JournalStore::load(&path);
        assert!(store.entries().is_empty());
    }

    #[test]
    fn undo_does_not_overwrite_destination_conflicts() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let src = root.join("a.pdf");
        let dst = root.join("new-a.pdf");
        fs::write(&src, b"new file").unwrap();
        fs::write(&dst, b"old file").unwrap();
        let mut journal = JournalStore::load(root.join("journal.jsonl"));
        journal
            .append(JournalEntry::move_record("x", src.clone(), dst.clone(), 3))
            .unwrap();
        let report = journal.undo_last_batch().unwrap();
        assert_eq!(report.restored, 0);
        assert_eq!(fs::read_to_string(&src).unwrap(), "new file");
        assert_eq!(fs::read_to_string(&dst).unwrap(), "old file");
    }
}
