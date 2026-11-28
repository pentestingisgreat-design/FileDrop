//! Executing a previewed organization plan.

use std::fs;

use crate::error::Result;
use crate::organizer::journal::{JournalEntry, JournalStore};
use crate::organizer::plan::Plan;
use crate::security::paths::unique_path;
use crate::storage::move_file_no_overwrite;

#[derive(Debug, Clone, Default)]
pub struct ExecutionReport {
    pub batch_id: String,
    pub moved: usize,
    pub bytes: u64,
    pub failed: Vec<(String, String)>,
}

/// Move every file in the plan. Destinations are recomputed against the live
/// filesystem so a file created between preview and execution is never
/// overwritten. Every successful move is journaled immediately.
pub fn execute(plan: &Plan, journal: &mut JournalStore) -> Result<ExecutionReport> {
    let batch_id = uuid::Uuid::new_v4().to_string();
    let mut report = ExecutionReport {
        batch_id: batch_id.clone(),
        ..Default::default()
    };
    for planned in &plan.moves {
        let meta = match fs::symlink_metadata(&planned.source) {
            Ok(meta) => meta,
            Err(err) => {
                report
                    .failed
                    .push((planned.source.display().to_string(), err.to_string()));
                continue;
            }
        };
        if !meta.is_file() || meta.file_type().is_symlink() {
            report.failed.push((
                planned.source.display().to_string(),
                "no longer a regular file".to_string(),
            ));
            continue;
        }
        let Some(parent) = planned.destination.parent() else {
            report.failed.push((
                planned.destination.display().to_string(),
                "invalid destination".to_string(),
            ));
            continue;
        };
        if let Err(err) = fs::create_dir_all(parent) {
            report
                .failed
                .push((parent.display().to_string(), err.to_string()));
            continue;
        }
        let Some(relative) = planned.destination.file_name() else {
            report.failed.push((
                planned.destination.display().to_string(),
                "invalid destination name".to_string(),
            ));
            continue;
        };
        let destination = unique_path(parent, std::path::Path::new(relative));
        match move_file_no_overwrite(&planned.source, &destination) {
            Ok(()) => {
                let size = meta.len();
                report.moved += 1;
                report.bytes = report.bytes.saturating_add(size);
                if let Err(err) = journal.append(JournalEntry::move_record(
                    &batch_id,
                    planned.source.clone(),
                    destination,
                    size,
                )) {
                    // The move happened but could not be journaled; surface it
                    // so the user knows undo is not available for this file.
                    report.failed.push((
                        planned.source.display().to_string(),
                        format!("moved, but journal write failed: {err}"),
                    ));
                }
            }
            Err(err) => {
                report
                    .failed
                    .push((planned.source.display().to_string(), err.to_string()));
            }
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::OrganizerConfig;
    use crate::organizer::categorize::Categorizer;
    use crate::organizer::plan::preview;
    use crate::organizer::scan::scan;
    use std::fs;

    fn prepare() -> (tempfile::TempDir, OrganizerConfig, Categorizer) {
        let dir = tempfile::tempdir().unwrap();
        let cfg = OrganizerConfig::default();
        let cat = Categorizer::from_config(&cfg);
        (dir, cfg, cat)
    }

    #[test]
    fn moves_files_into_categories_and_journals() {
        let (dir, cfg, cat) = prepare();
        fs::write(dir.path().join("a.pdf"), b"pdf").unwrap();
        fs::write(dir.path().join("b.jpg"), b"img").unwrap();
        fs::write(dir.path().join("c.unknown"), b"?").unwrap();
        let scanned = scan(dir.path(), &cfg, &cat).unwrap();
        let plan = preview(&scanned.files, dir.path(), &cfg, &cat).unwrap();
        let mut journal = JournalStore::load(dir.path().join("journal.jsonl"));
        let report = execute(&plan, &mut journal).unwrap();
        assert_eq!(report.moved, 3);
        assert!(dir.path().join("Documents/a.pdf").exists());
        assert!(dir.path().join("Images/b.jpg").exists());
        assert!(dir.path().join("Other/c.unknown").exists());
        assert!(!dir.path().join("a.pdf").exists());
        assert_eq!(journal.entries().len(), 3);
    }

    #[test]
    fn does_not_overwrite_collision_created_after_preview() {
        let (dir, cfg, cat) = prepare();
        fs::write(dir.path().join("a.pdf"), b"new").unwrap();
        fs::create_dir(dir.path().join("Documents")).unwrap();
        let scanned = scan(dir.path(), &cfg, &cat).unwrap();
        let plan = preview(&scanned.files, dir.path(), &cfg, &cat).unwrap();
        // Simulate an external file appearing after the preview.
        fs::write(dir.path().join("Documents/a.pdf"), b"old").unwrap();
        let mut journal = JournalStore::load(dir.path().join("journal.jsonl"));
        execute(&plan, &mut journal).unwrap();
        assert_eq!(
            fs::read_to_string(dir.path().join("Documents/a.pdf")).unwrap(),
            "old"
        );
        assert_eq!(
            fs::read_to_string(dir.path().join("Documents/a (1).pdf")).unwrap(),
            "new"
        );
    }

    #[test]
    fn missing_sources_are_reported_not_fatal() {
        let (dir, cfg, cat) = prepare();
        fs::write(dir.path().join("a.pdf"), b"x").unwrap();
        let scanned = scan(dir.path(), &cfg, &cat).unwrap();
        let plan = preview(&scanned.files, dir.path(), &cfg, &cat).unwrap();
        fs::remove_file(dir.path().join("a.pdf")).unwrap();
        let mut journal = JournalStore::load(dir.path().join("journal.jsonl"));
        let report = execute(&plan, &mut journal).unwrap();
        assert_eq!(report.moved, 0);
        assert_eq!(report.failed.len(), 1);
    }
}
