//! Building transfer manifests and hashing local files.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::security::paths::{path_exists, sanitize_relative};

const HASH_BUFFER: usize = 128 * 1024;
const MAX_MANIFEST_FILES: usize = 20_000;
const MAX_WALK_DEPTH: usize = 32;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileEntry {
    /// Path relative to the receiving directory root, using `/` separators.
    pub path: String,
    pub size: u64,
    /// Lower-case hex SHA-256 of the file contents.
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub sender: String,
    pub files: Vec<FileEntry>,
    pub total_bytes: u64,
}

impl Manifest {
    pub fn file_count(&self) -> usize {
        self.files.len()
    }
}

/// A manifest plus the local absolute path for every entry, aligned with
/// `manifest.files` after sorting.
#[derive(Debug, Clone)]
pub struct PreparedSend {
    pub manifest: Manifest,
    pub origins: Vec<PathBuf>,
}

/// Build a manifest for selected files and directories. Directories are walked
/// recursively without following symlinks. Relative paths preserve the selected
/// item's name and any nested structure.
pub fn build_manifest(selected: &[PathBuf], sender: &str) -> Result<Manifest> {
    Ok(prepare_send(selected, sender)?.manifest)
}

pub fn prepare_send(selected: &[PathBuf], sender: &str) -> Result<PreparedSend> {
    if selected.is_empty() {
        return Err(Error::transfer("no files selected"));
    }
    let mut collected: Vec<(PathBuf, PathBuf)> = Vec::new(); // (relative, absolute)
    for path in selected {
        let metadata = fs::symlink_metadata(path)
            .map_err(|e| Error::transfer(format!("cannot read '{}': {e}", path.display())))?;
        if metadata.file_type().is_symlink() {
            return Err(Error::transfer(format!(
                "'{}' is a symlink; symlinks are not sent",
                path.display()
            )));
        }
        let name = path
            .file_name()
            .map(PathBuf::from)
            .ok_or_else(|| Error::transfer(format!("invalid path '{}'", path.display())))?;
        if metadata.is_dir() {
            walk_directory(path, &name, 0, &mut collected)?;
        } else if metadata.is_file() {
            collected.push((name, path.clone()));
        } else {
            return Err(Error::transfer(format!(
                "'{}' is not a regular file or directory",
                path.display()
            )));
        }
    }
    if collected.is_empty() {
        return Err(Error::transfer("selection contains no regular files"));
    }
    if collected.len() > MAX_MANIFEST_FILES {
        return Err(Error::transfer(format!(
            "selection contains more than {MAX_MANIFEST_FILES} files"
        )));
    }
    // Deduplicate relative paths if two selected items had the same name.
    let mut used: Vec<PathBuf> = Vec::new();
    let mut entries: Vec<(FileEntry, PathBuf)> = Vec::with_capacity(collected.len());
    let mut total_bytes = 0u64;
    for (relative, absolute) in collected {
        // Windows relative paths stringify with backslashes; the wire format is
        // always `/`-separated, so normalize before validating.
        let relative_slash = relative.to_string_lossy().replace('\\', "/");
        let safe = sanitize_relative(&relative_slash)
            .map_err(|e| Error::security(format!("unsafe local path: {e}")))?;
        let mut unique = safe.clone();
        if used.contains(&unique) {
            let parent = unique.parent().map(Path::to_path_buf).unwrap_or_default();
            let file_name = unique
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
                let candidate_name = match &extension {
                    Some(ext) => format!("{stem} ({counter}).{ext}"),
                    None => format!("{stem} ({counter})"),
                };
                let candidate = parent.join(candidate_name);
                if !used.contains(&candidate) {
                    unique = candidate;
                    break;
                }
            }
        }
        used.push(unique.clone());
        let size = fs::metadata(&absolute)?.len();
        let sha256 = sha256_file(&absolute)?;
        total_bytes = total_bytes.saturating_add(size);
        entries.push((
            FileEntry {
                path: unique.to_string_lossy().replace('\\', "/"),
                size,
                sha256,
            },
            absolute,
        ));
    }
    entries.sort_by(|a, b| a.0.path.cmp(&b.0.path));
    let (files, origins): (Vec<FileEntry>, Vec<PathBuf>) = entries.into_iter().unzip();
    Ok(PreparedSend {
        manifest: Manifest {
            sender: sender.to_string(),
            files,
            total_bytes,
        },
        origins,
    })
}

fn walk_directory(
    dir: &Path,
    relative: &Path,
    depth: usize,
    out: &mut Vec<(PathBuf, PathBuf)>,
) -> Result<()> {
    if depth > MAX_WALK_DEPTH {
        return Err(Error::transfer("directory tree is too deep"));
    }
    let mut entries: Vec<_> = fs::read_dir(dir)?.flatten().map(|e| e.path()).collect();
    entries.sort();
    for child in entries {
        let meta = match fs::symlink_metadata(&child) {
            Ok(m) => m,
            Err(_) => continue,
        };
        let Some(name) = child.file_name() else {
            continue;
        };
        let child_relative = relative.join(name);
        if meta.file_type().is_symlink() {
            tracing::debug!(path = %child.display(), "skipping symlink while building manifest");
            continue;
        }
        if meta.is_dir() {
            walk_directory(&child, &child_relative, depth + 1, out)?;
        } else if meta.is_file() {
            out.push((child_relative, child));
        }
    }
    Ok(())
}

/// Streaming SHA-256 of a file, hex encoded.
pub fn sha256_file(path: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; HASH_BUFFER];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Constant-time-ish comparison of hex digests (normalizes case/whitespace).
pub fn digests_match(a: &str, b: &str) -> bool {
    let a = a.trim().to_ascii_lowercase();
    let b = b.trim().to_ascii_lowercase();
    if a.len() != b.len() || a.len() != 64 {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.bytes().zip(b.bytes()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Validate a hex-encoded SHA-256 digest.
pub fn is_valid_digest(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Ensure a path exists (used by callers after moving a file).
pub fn require_present(path: &Path) -> Result<()> {
    if path_exists(path) {
        Ok(())
    } else {
        Err(Error::transfer(format!(
            "missing file '{}'",
            path.display()
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn hashes_known_content() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("hello.txt");
        fs::write(&file, b"hello").unwrap();
        assert_eq!(
            sha256_file(&file).unwrap(),
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
    }

    #[test]
    fn builds_manifest_for_directory_tree() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("album");
        fs::create_dir_all(root.join("nested")).unwrap();
        fs::write(root.join("a.jpg"), b"a").unwrap();
        fs::write(root.join("nested/b.png"), b"bc").unwrap();
        let manifest = build_manifest(std::slice::from_ref(&root), "me@test").unwrap();
        let paths: Vec<_> = manifest.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, vec!["album/a.jpg", "album/nested/b.png"]);
        assert_eq!(manifest.total_bytes, 3);
    }

    #[test]
    fn rejects_empty_selection() {
        assert!(build_manifest(&[], "me").is_err());
    }

    #[test]
    fn rejects_missing_paths() {
        assert!(build_manifest(&[PathBuf::from("/nonexistent/filedrop-test")], "me").is_err());
    }

    #[test]
    fn digest_comparison_is_strict() {
        let digest = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
        assert!(digests_match(digest, &digest.to_ascii_uppercase()));
        assert!(!digests_match(digest, &"0".repeat(64)));
        assert!(!digests_match("short", digest));
        assert!(is_valid_digest(digest));
        assert!(!is_valid_digest("xyz"));
    }
}
