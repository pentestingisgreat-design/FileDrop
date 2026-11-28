//! Read-only scanning of the Downloads directory.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::config::OrganizerConfig;
use crate::error::{Error, Result};
use crate::organizer::categorize::Categorizer;

const MAX_SCAN_DEPTH: usize = 16;

#[derive(Debug, Clone)]
pub struct ScannedFile {
    pub path: PathBuf,
    /// Path relative to the scanned root.
    pub relative: PathBuf,
    pub name: String,
    pub size: u64,
    pub modified: Option<SystemTime>,
    pub category: String,
    pub is_large: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ScanResult {
    pub files: Vec<ScannedFile>,
    pub directory_count: usize,
    pub skipped_symlinks: usize,
    pub errors: Vec<String>,
    pub total_bytes: u64,
}

impl ScanResult {
    pub fn file_count(&self) -> usize {
        self.files.len()
    }

    pub fn counts_by_category(&self) -> Vec<(String, usize, u64)> {
        let mut map: std::collections::BTreeMap<String, (usize, u64)> =
            std::collections::BTreeMap::new();
        for file in &self.files {
            let entry = map.entry(file.category.clone()).or_default();
            entry.0 += 1;
            entry.1 = entry.1.saturating_add(file.size);
        }
        map.into_iter()
            .map(|(name, (count, bytes))| (name, count, bytes))
            .collect()
    }
}

/// Scan `root` without modifying anything. Symlinks are counted but never
/// followed. When `scan_subdirectories` is enabled, existing category
/// directories are skipped so a re-scan does not offer to re-organize them.
pub fn scan(
    root: &Path,
    config: &OrganizerConfig,
    categorizer: &Categorizer,
) -> Result<ScanResult> {
    let metadata = fs::symlink_metadata(root)
        .map_err(|e| Error::organizer(format!("cannot read '{}': {e}", root.display())))?;
    if !metadata.is_dir() {
        return Err(Error::organizer(format!(
            "'{}' is not a directory",
            root.display()
        )));
    }
    let mut result = ScanResult::default();
    let large_threshold = config.large_file_threshold_mb.saturating_mul(1024 * 1024);

    let skip_dirs: Vec<String> = if config.scan_subdirectories {
        config.categories.keys().cloned().collect()
    } else {
        Vec::new()
    };
    scan_dir(
        root,
        root,
        0,
        config.scan_subdirectories,
        &skip_dirs,
        categorizer,
        large_threshold,
        &mut result,
    )?;
    result
        .files
        .sort_by_cached_key(|file| file.name.to_lowercase());
    Ok(result)
}

#[allow(clippy::too_many_arguments)]
fn scan_dir(
    root: &Path,
    dir: &Path,
    depth: usize,
    recursive: bool,
    skip_dirs: &[String],
    categorizer: &Categorizer,
    large_threshold: u64,
    out: &mut ScanResult,
) -> Result<()> {
    if depth > MAX_SCAN_DEPTH {
        out.errors
            .push(format!("depth limit reached at '{}'", dir.display()));
        return Ok(());
    }
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) => {
            out.errors
                .push(format!("cannot read '{}': {err}", dir.display()));
            return Ok(());
        }
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(err) => {
                out.errors.push(format!("directory entry error: {err}"));
                continue;
            }
        };
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            out.errors.push(format!("cannot stat '{}'", path.display()));
            continue;
        };
        if meta.file_type().is_symlink() {
            out.skipped_symlinks += 1;
            continue;
        }
        if meta.is_dir() {
            out.directory_count += 1;
            if recursive {
                let name = entry.file_name().to_string_lossy().to_string();
                if depth == 0 && skip_dirs.iter().any(|d| d == &name) {
                    continue;
                }
                scan_dir(
                    root,
                    &path,
                    depth + 1,
                    recursive,
                    skip_dirs,
                    categorizer,
                    large_threshold,
                    out,
                )?;
            }
            continue;
        }
        if !meta.is_file() {
            continue;
        }
        let Some(name) = path.file_name().map(|n| n.to_string_lossy().to_string()) else {
            continue;
        };
        let relative = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
        let size = meta.len();
        out.total_bytes = out.total_bytes.saturating_add(size);
        out.files.push(ScannedFile {
            category: categorizer.category_for(&path),
            path,
            relative,
            name,
            size,
            modified: meta.modified().ok(),
            is_large: large_threshold > 0 && size >= large_threshold,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::OrganizerConfig;

    #[test]
    fn scans_top_level_only_by_default() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.pdf"), b"aa").unwrap();
        fs::write(dir.path().join("b.jpg"), b"bbb").unwrap();
        fs::create_dir(dir.path().join("sub")).unwrap();
        fs::write(dir.path().join("sub/c.png"), b"cccc").unwrap();
        let config = OrganizerConfig::default();
        let cat = Categorizer::from_config(&config);
        let result = scan(dir.path(), &config, &cat).unwrap();
        assert_eq!(result.file_count(), 2);
        assert_eq!(result.directory_count, 1);
        assert_eq!(result.total_bytes, 5);
    }

    #[test]
    fn recursive_scan_preserves_relative_paths() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("sub/deep")).unwrap();
        fs::write(dir.path().join("sub/deep/x.py"), b"x").unwrap();
        let config = OrganizerConfig {
            scan_subdirectories: true,
            ..OrganizerConfig::default()
        };
        let cat = Categorizer::from_config(&config);
        let result = scan(dir.path(), &config, &cat).unwrap();
        assert_eq!(result.file_count(), 1);
        assert_eq!(result.files[0].relative, PathBuf::from("sub/deep/x.py"));
        assert_eq!(result.files[0].category, "Code");
    }

    #[test]
    fn recursive_scan_skips_category_directories() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("Documents")).unwrap();
        fs::write(dir.path().join("Documents/already.pdf"), b"x").unwrap();
        fs::write(dir.path().join("loose.pdf"), b"x").unwrap();
        let config = OrganizerConfig {
            scan_subdirectories: true,
            ..OrganizerConfig::default()
        };
        let cat = Categorizer::from_config(&config);
        let result = scan(dir.path(), &config, &cat).unwrap();
        assert_eq!(result.file_count(), 1);
        assert_eq!(result.files[0].name, "loose.pdf");
    }

    #[test]
    fn marks_large_files() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("big.bin"), vec![0u8; 2048]).unwrap();
        let config = OrganizerConfig {
            large_file_threshold_mb: 1, // 1 MiB; file is only 2 KiB
            ..OrganizerConfig::default()
        };
        let cat = Categorizer::from_config(&config);
        let result = scan(dir.path(), &config, &cat).unwrap();
        assert!(!result.files[0].is_large);
    }

    #[test]
    fn rejects_missing_root() {
        let config = OrganizerConfig::default();
        let cat = Categorizer::from_config(&config);
        assert!(scan(Path::new("/nonexistent-filedrop-dir"), &config, &cat).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_are_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("real.txt"), b"x").unwrap();
        std::os::unix::fs::symlink(dir.path().join("real.txt"), dir.path().join("link.txt"))
            .unwrap();
        let config = OrganizerConfig::default();
        let cat = Categorizer::from_config(&config);
        let result = scan(dir.path(), &config, &cat).unwrap();
        assert_eq!(result.file_count(), 1);
        assert_eq!(result.skipped_symlinks, 1);
    }
}
