//! Preview of a Downloads organization run. A plan is pure data; nothing is
//! modified until the caller explicitly executes it.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use crate::config::OrganizerConfig;
use crate::error::Result;
use crate::organizer::scan::ScannedFile;
use crate::security::paths::{path_exists, sanitize_relative};

#[derive(Debug, Clone)]
pub struct PlannedMove {
    pub source: PathBuf,
    pub destination: PathBuf,
    pub category: String,
    pub size: u64,
    /// True when the destination was renamed to avoid an existing file.
    pub collision_resolved: bool,
}

#[derive(Debug, Clone)]
pub struct SkippedFile {
    pub path: PathBuf,
    pub reason: String,
}

#[derive(Debug, Clone, Default)]
pub struct CategorySummary {
    pub name: String,
    pub count: usize,
    pub bytes: u64,
}

#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub root: PathBuf,
    pub moves: Vec<PlannedMove>,
    pub skipped: Vec<SkippedFile>,
    pub total_bytes: u64,
    pub categories: Vec<CategorySummary>,
}

impl Plan {
    pub fn move_count(&self) -> usize {
        self.moves.len()
    }

    pub fn is_empty(&self) -> bool {
        self.moves.is_empty()
    }
}

/// Build a dry-run plan. Candidate names are checked against both the current
/// filesystem and other planned moves, so the preview does not promise to
/// overwrite anything.
pub fn preview(
    files: &[ScannedFile],
    root: &Path,
    config: &OrganizerConfig,
    categorizer: &crate::organizer::categorize::Categorizer,
) -> Result<Plan> {
    let mut plan = Plan {
        root: root.to_path_buf(),
        ..Default::default()
    };
    let mut taken: HashSet<PathBuf> = HashSet::new();
    let mut summaries: BTreeMap<String, CategorySummary> = BTreeMap::new();

    for file in files {
        let category = categorizer.category_for(&file.path);
        let category_dir = root.join(&category);
        let relative = match sanitize_relative(&file.relative.to_string_lossy()) {
            Ok(rel) => rel,
            Err(err) => {
                plan.skipped.push(SkippedFile {
                    path: file.path.clone(),
                    reason: format!("unsafe relative path: {err}"),
                });
                continue;
            }
        };
        let (destination, collision_resolved) =
            unique_destination(&category_dir, &relative, &mut taken);
        plan.total_bytes = plan.total_bytes.saturating_add(file.size);
        summaries
            .entry(category.clone())
            .or_insert_with(|| CategorySummary {
                name: category.clone(),
                ..Default::default()
            });
        let summary = summaries.get_mut(&category).expect("inserted above");
        summary.count += 1;
        summary.bytes = summary.bytes.saturating_add(file.size);
        plan.moves.push(PlannedMove {
            source: file.path.clone(),
            destination,
            category,
            size: file.size,
            collision_resolved,
        });
    }

    // Keep configured categories visible even when empty, for a stable UI.
    for name in config.categories.keys() {
        summaries
            .entry(name.clone())
            .or_insert_with(|| CategorySummary {
                name: name.clone(),
                ..Default::default()
            });
    }
    plan.categories = summaries.into_values().collect();
    Ok(plan)
}

fn unique_destination(
    category_dir: &Path,
    relative: &Path,
    taken: &mut HashSet<PathBuf>,
) -> (PathBuf, bool) {
    let candidate = category_dir.join(relative);
    if !taken.contains(&candidate) && !path_exists(&candidate) {
        taken.insert(candidate.clone());
        return (candidate, false);
    }
    let parent = candidate.parent().unwrap_or(category_dir);
    let file_name = candidate
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let (stem, extension) = match file_name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => {
            (stem.to_string(), Some(ext.to_string()))
        }
        _ => (file_name.clone(), None),
    };
    for counter in 1..=10_000 {
        let name = match &extension {
            Some(ext) => format!("{stem} ({counter}).{ext}"),
            None => format!("{stem} ({counter})"),
        };
        let next = parent.join(name);
        if !taken.contains(&next) && !path_exists(&next) {
            taken.insert(next.clone());
            return (next, true);
        }
    }
    let fallback = parent.join(format!("{stem}-{}", uuid::Uuid::new_v4()));
    taken.insert(fallback.clone());
    (fallback, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::OrganizerConfig;
    use crate::organizer::categorize::Categorizer;
    use crate::organizer::scan::scan;
    use std::fs;

    #[test]
    fn preview_does_not_modify_downloads() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.pdf"), b"pdf").unwrap();
        let cfg = OrganizerConfig::default();
        let cat = Categorizer::from_config(&cfg);
        let scan_result = scan(dir.path(), &cfg, &cat).unwrap();
        let plan = preview(&scan_result.files, dir.path(), &cfg, &cat).unwrap();
        assert_eq!(plan.move_count(), 1);
        assert_eq!(
            plan.moves[0].destination,
            dir.path().join("Documents/a.pdf")
        );
        // Source still present, destination not created yet.
        assert!(dir.path().join("a.pdf").exists());
        assert!(!dir.path().join("Documents").exists());
    }

    #[test]
    fn preview_resolves_collisions_against_existing_files() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("Documents")).unwrap();
        fs::write(dir.path().join("Documents/report.pdf"), b"old").unwrap();
        fs::write(dir.path().join("report.pdf"), b"new").unwrap();
        let cfg = OrganizerConfig::default();
        let cat = Categorizer::from_config(&cfg);
        let scan_result = scan(dir.path(), &cfg, &cat).unwrap();
        let plan = preview(&scan_result.files, dir.path(), &cfg, &cat).unwrap();
        assert_eq!(
            plan.moves[0].destination,
            dir.path().join("Documents/report (1).pdf")
        );
        assert!(plan.moves[0].collision_resolved);
    }

    #[test]
    fn preview_resolves_duplicate_source_names() {
        let dir = tempfile::tempdir().unwrap();
        // Two files cannot share a name in one directory, so craft scan data
        // with a duplicate relative path to exercise the taken-set logic.
        let cfg = OrganizerConfig::default();
        let cat = Categorizer::from_config(&cfg);
        let file = ScannedFile {
            path: dir.path().join("same.pdf"),
            relative: PathBuf::from("same.pdf"),
            name: "same.pdf".into(),
            size: 1,
            modified: None,
            category: "Documents".into(),
            is_large: false,
        };
        let plan = preview(&[file.clone(), file], dir.path(), &cfg, &cat).unwrap();
        assert_eq!(
            plan.moves[0].destination,
            dir.path().join("Documents/same.pdf")
        );
        assert_eq!(
            plan.moves[1].destination,
            dir.path().join("Documents/same (1).pdf")
        );
    }

    #[test]
    fn totals_and_categories_are_computed() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.pdf"), b"1234").unwrap();
        fs::write(dir.path().join("b.jpg"), b"12").unwrap();
        let cfg = OrganizerConfig::default();
        let cat = Categorizer::from_config(&cfg);
        let scan_result = scan(dir.path(), &cfg, &cat).unwrap();
        let plan = preview(&scan_result.files, dir.path(), &cfg, &cat).unwrap();
        assert_eq!(plan.total_bytes, 6);
        let docs = plan
            .categories
            .iter()
            .find(|c| c.name == "Documents")
            .unwrap();
        assert_eq!(docs.count, 1);
        let images = plan.categories.iter().find(|c| c.name == "Images").unwrap();
        assert_eq!(images.bytes, 2);
    }
}
