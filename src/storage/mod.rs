//! Filesystem locations and safe persistence helpers.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::error::Result;

/// Directory name used by releases before the mvFile rename. It is only read
/// once, to carry an existing installation over; nothing new is written there.
const LEGACY_DIR: &str = "filedrop";
/// Directory name used by every current build.
const APP_DIR: &str = "mvfile";

/// Directory holding user configuration (`~/.config/mvfile`).
pub fn config_dir() -> PathBuf {
    config_root().join(APP_DIR)
}

/// Directory holding runtime state (`~/.local/share/mvfile`).
pub fn data_dir() -> PathBuf {
    data_root().join(APP_DIR)
}

fn config_root() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from("."))
}

fn data_root() -> PathBuf {
    dirs::data_dir().unwrap_or_else(|| PathBuf::from("."))
}

/// Carry a pre-rename installation's configuration and state into the mvFile
/// directories. Called once at startup.
///
/// The directories are renamed, not copied, so the TLS identity (and therefore
/// every existing pairing), download history, journal and settings survive the
/// product rename. If a rename is impossible across filesystems a recursive
/// copy is used instead. Returns true when something was migrated.
pub fn migrate_legacy_dirs() -> bool {
    let mut migrated = false;
    for (old, new) in [
        (config_root().join(LEGACY_DIR), config_dir()),
        (data_root().join(LEGACY_DIR), data_dir()),
    ] {
        migrated |= migrate_dir(&old, &new);
    }
    migrated
}

fn migrate_dir(old: &Path, new: &Path) -> bool {
    if new.exists() || !old.is_dir() {
        return false;
    }
    if let Some(parent) = new.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if fs::rename(old, new).is_ok() {
        return true;
    }
    copy_dir(old, new).is_ok()
}

pub fn identity_dir() -> PathBuf {
    data_dir().join("identity")
}

pub fn history_path() -> PathBuf {
    data_dir().join("history.jsonl")
}

pub fn journal_path() -> PathBuf {
    data_dir().join("journal.jsonl")
}

pub fn log_path() -> PathBuf {
    data_dir().join("mvfile.log")
}

/// Stable random identifier for this device, persisted between runs.
pub fn device_id() -> Result<String> {
    let path = data_dir().join("device-id");
    if let Ok(existing) = fs::read_to_string(&path) {
        let trimmed = existing.trim();
        if !trimmed.is_empty() {
            return Ok(trimmed.to_string());
        }
    }
    let id = uuid::Uuid::new_v4().to_string();
    atomic_write(&path, format!("{id}\n").as_bytes())?;
    Ok(id)
}

/// Recursively copy a directory tree. Used only when a same-filesystem rename
/// is not possible during legacy migration.
fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let source = entry.path();
        let target = to.join(entry.file_name());
        let meta = fs::symlink_metadata(&source)?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            copy_dir(&source, &target)?;
        } else {
            fs::copy(&source, &target)?;
        }
    }
    Ok(())
}

/// Write a file via a temporary sibling and an atomic rename, so a crash never
/// leaves a half-written config or journal that appears complete.
pub fn atomic_write(path: &Path, contents: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| crate::error::Error::other("path has no parent directory"))?;
    fs::create_dir_all(parent)?;
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "mvfile".to_string());
    let tmp = parent.join(format!(".{file_name}.{}.tmp", uuid::Uuid::new_v4()));
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(contents)?;
        file.sync_all()?;
    }
    if let Err(err) = fs::rename(&tmp, path) {
        // Windows refuses to rename over an existing file. Retrying after
        // removing the destination keeps config saves and journal appends
        // working; the window between the two calls is tiny and the temporary
        // file still protects against a half-written result.
        #[cfg(windows)]
        {
            if path.exists() && fs::remove_file(path).is_ok() {
                if fs::rename(&tmp, path).is_ok() {
                    return Ok(());
                }
            }
        }
        let _ = fs::remove_file(&tmp);
        return Err(err.into());
    }
    Ok(())
}

/// Remove stale incomplete transfers. Only direct child directories of
/// `temp_root` are considered, and only if they are older than `max_age`.
/// Returns the number of entries removed.
pub fn cleanup_temp(root: &Path, max_age: Duration) -> usize {
    let Ok(entries) = fs::read_dir(root) else {
        return 0;
    };
    let now = SystemTime::now();
    let mut removed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            let _ = fs::remove_file(&path);
            continue;
        }
        if !meta.is_dir() {
            continue;
        }
        let age = meta
            .modified()
            .ok()
            .and_then(|m| now.duration_since(m).ok())
            .unwrap_or_default();
        if age >= max_age && fs::remove_dir_all(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// Move a regular file without ever overwriting an existing destination.
/// Uses a same-filesystem rename when possible, and a create-new copy for
/// cross-device moves (for example Downloads on a separate mount).
pub fn move_file_no_overwrite(src: &Path, dst: &Path) -> Result<()> {
    if crate::security::paths::path_exists(dst) {
        return Err(crate::error::Error::organizer(format!(
            "destination already exists: {}",
            dst.display()
        )));
    }
    let meta = fs::symlink_metadata(src)?;
    if !meta.is_file() {
        return Err(crate::error::Error::organizer(format!(
            "source is not a regular file: {}",
            src.display()
        )));
    }
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    // A hard link fails atomically if the destination exists, so it cannot
    // overwrite a file that appeared after the caller's uniqueness check.
    match fs::hard_link(src, dst) {
        Ok(()) => match fs::remove_file(src) {
            Ok(()) => Ok(()),
            Err(err) => {
                // Do not leave a duplicate behind if the source cannot be removed.
                let _ = fs::remove_file(dst);
                Err(err.into())
            }
        },
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
            Err(crate::error::Error::organizer(format!(
                "destination already exists: {}",
                dst.display()
            )))
        }
        // Filesystems without hard-link support (or a cross-device move) use a
        // create-new copy, which still refuses to overwrite.
        Err(_) => copy_across_devices(src, dst, &meta),
    }
}

fn copy_across_devices(src: &Path, dst: &Path, meta: &fs::Metadata) -> Result<()> {
    use std::io::Read;

    let mut input = fs::File::open(src)?;
    let mut output = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dst)?;
    let result = (|| -> Result<()> {
        let mut buffer = vec![0u8; 128 * 1024];
        loop {
            let read = input.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            output.write_all(&buffer[..read])?;
        }
        output.sync_all()?;
        fs::set_permissions(dst, meta.permissions())?;
        Ok(())
    })();
    drop(output);
    if let Err(err) = result {
        let _ = fs::remove_file(dst);
        return Err(err);
    }
    fs::remove_file(src)?;
    Ok(())
}

/// Create a unique temporary directory for one incoming session.
pub fn session_temp_dir(temp_root: &Path, session_id: &str) -> Result<PathBuf> {
    if session_id.is_empty()
        || session_id.len() > 64
        || !session_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return Err(crate::error::Error::security("invalid session identifier"));
    }
    let dir = temp_root.join(session_id);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_replaces_and_creates_parents() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("file.txt");
        atomic_write(&path, b"one").unwrap();
        atomic_write(&path, b"two").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "two");
    }

    #[test]
    fn move_refuses_to_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("source.txt");
        let dst = dir.path().join("destination.txt");
        fs::write(&src, b"new").unwrap();
        fs::write(&dst, b"old").unwrap();
        assert!(move_file_no_overwrite(&src, &dst).is_err());
        assert_eq!(fs::read_to_string(&src).unwrap(), "new");
        assert_eq!(fs::read_to_string(&dst).unwrap(), "old");
        fs::remove_file(&dst).unwrap();
        move_file_no_overwrite(&src, &dst).unwrap();
        assert!(!src.exists());
        assert_eq!(fs::read_to_string(&dst).unwrap(), "new");
    }

    #[test]
    fn cleanup_removes_only_directories() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("session-a")).unwrap();
        fs::write(dir.path().join("loose-file"), b"x").unwrap();
        let removed = cleanup_temp(dir.path(), Duration::ZERO);
        assert_eq!(removed, 1);
        assert!(!dir.path().join("session-a").exists());
        assert!(dir.path().join("loose-file").exists());
    }

    #[test]
    fn session_temp_dir_rejects_bad_ids() {
        let dir = tempfile::tempdir().unwrap();
        assert!(session_temp_dir(dir.path(), "../escape").is_err());
        assert!(session_temp_dir(dir.path(), "").is_err());
        assert!(session_temp_dir(dir.path(), "abc-123").is_ok());
    }
}
