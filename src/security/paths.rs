//! Path traversal protection and collision-safe destination naming.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::{Component, Path, PathBuf};

use crate::error::PathError;

const MAX_DEPTH: usize = 32;
const MAX_NAME_LEN: usize = 255;

/// Validate a path that arrived over the network. Only relative, normalized
/// paths consisting of ordinary components are accepted.
///
/// This deliberately refuses backslashes, control characters, absolute paths,
/// `.`/`..` traversal and excessively deep nesting. The returned path is safe to
/// join onto a destination root.
pub fn sanitize_relative(input: &str) -> std::result::Result<PathBuf, PathError> {
    if input.trim().is_empty() {
        return Err(PathError::Empty);
    }
    if input.contains('\0') || input.contains('\u{1b}') || input.chars().any(|c| c.is_control()) {
        return Err(PathError::ControlCharacter);
    }
    if input.contains('\\') {
        return Err(PathError::Backslash);
    }
    let path = Path::new(input);
    if path.is_absolute() {
        return Err(PathError::Absolute);
    }
    let mut out = PathBuf::new();
    let mut depth = 0usize;
    for component in path.components() {
        match component {
            Component::Normal(name) => {
                let name = name.to_string_lossy();
                if name.len() > MAX_NAME_LEN {
                    return Err(PathError::NameTooLong);
                }
                out.push(name.as_ref());
                depth += 1;
                if depth > MAX_DEPTH {
                    return Err(PathError::TooDeep);
                }
            }
            Component::CurDir => {}
            Component::ParentDir => return Err(PathError::ParentTraversal),
            Component::RootDir | Component::Prefix(_) => return Err(PathError::RootComponent),
        }
    }
    if out.as_os_str().is_empty() {
        return Err(PathError::NoComponents);
    }
    Ok(out)
}

/// Lexical containment check. Used as a second line of defence after
/// sanitization, and by the organizer before touching files.
pub fn ensure_within(root: &Path, candidate: &Path) -> bool {
    candidate.starts_with(root) && candidate != root
}

/// Return a path in `dir` for `relative` that does not already exist.
/// Existing files are never overwritten: a counter suffix is inserted before
/// the extension (`report.pdf` -> `report (1).pdf`).
pub fn unique_path(dir: &Path, relative: &Path) -> PathBuf {
    let candidate = dir.join(relative);
    if !path_exists(&candidate) {
        return candidate;
    }
    let parent = candidate.parent().unwrap_or(dir);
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
        if !path_exists(&next) {
            return next;
        }
    }
    // Practically unreachable; avoid ever returning an existing path.
    parent.join(format!("{stem}-{}", uuid::Uuid::new_v4()))
}

/// Existence check that also notices dangling symlinks.
pub fn path_exists(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// True for addresses that may participate in discovery/transfers.
/// FileDrop intentionally refuses public addresses.
pub fn is_local_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_local_v4(v4),
        IpAddr::V6(v6) => is_local_v6(v6),
    }
}

fn is_local_v4(ip: Ipv4Addr) -> bool {
    ip.is_private() || ip.is_loopback() || ip.is_link_local() || ip.is_unspecified()
}

fn is_local_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_local_v4(v4);
    }
    ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local() || ip.is_unspecified()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_normal_relative_paths() {
        assert_eq!(
            sanitize_relative("photos/cat.jpg").unwrap(),
            PathBuf::from("photos/cat.jpg")
        );
        assert_eq!(
            sanitize_relative("./a/b.txt").unwrap(),
            PathBuf::from("a/b.txt")
        );
    }

    #[test]
    fn rejects_absolute_paths() {
        assert_eq!(sanitize_relative("/etc/passwd"), Err(PathError::Absolute));
    }

    #[test]
    fn rejects_parent_traversal() {
        assert_eq!(
            sanitize_relative("../../etc/shadow"),
            Err(PathError::ParentTraversal)
        );
        assert_eq!(
            sanitize_relative("a/../../b"),
            Err(PathError::ParentTraversal)
        );
    }

    #[test]
    fn rejects_backslashes_and_control_characters() {
        assert_eq!(sanitize_relative("a\\b"), Err(PathError::Backslash));
        assert_eq!(
            sanitize_relative("a\u{1b}[31m"),
            Err(PathError::ControlCharacter)
        );
        assert_eq!(sanitize_relative("a\0b"), Err(PathError::ControlCharacter));
    }

    #[test]
    fn rejects_empty_and_current_only() {
        assert_eq!(sanitize_relative(""), Err(PathError::Empty));
        assert_eq!(sanitize_relative("."), Err(PathError::NoComponents));
        assert_eq!(sanitize_relative("./"), Err(PathError::NoComponents));
    }

    #[test]
    fn rejects_excessive_depth() {
        let deep = vec!["a"; MAX_DEPTH + 1].join("/");
        assert_eq!(sanitize_relative(&deep), Err(PathError::TooDeep));
    }

    #[test]
    fn unique_path_avoids_collisions() {
        let dir = tempfile::tempdir().unwrap();
        let rel = Path::new("report.pdf");
        assert_eq!(unique_path(dir.path(), rel), dir.path().join("report.pdf"));
        std::fs::write(dir.path().join("report.pdf"), b"x").unwrap();
        assert_eq!(
            unique_path(dir.path(), rel),
            dir.path().join("report (1).pdf")
        );
        std::fs::write(dir.path().join("report (1).pdf"), b"x").unwrap();
        assert_eq!(
            unique_path(dir.path(), rel),
            dir.path().join("report (2).pdf")
        );
    }

    #[test]
    fn unique_path_handles_no_extension() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("LICENSE"), b"x").unwrap();
        assert_eq!(
            unique_path(dir.path(), Path::new("LICENSE")),
            dir.path().join("LICENSE (1)")
        );
    }

    #[test]
    fn local_address_classification() {
        assert!(is_local_ip("192.168.1.5".parse().unwrap()));
        assert!(is_local_ip("10.0.0.2".parse().unwrap()));
        assert!(is_local_ip("172.16.4.9".parse().unwrap()));
        assert!(is_local_ip("127.0.0.1".parse().unwrap()));
        assert!(is_local_ip("::1".parse().unwrap()));
        assert!(is_local_ip("fd00::1".parse().unwrap()));
        assert!(!is_local_ip("8.8.8.8".parse().unwrap()));
        assert!(!is_local_ip("1.1.1.1".parse().unwrap()));
        assert!(!is_local_ip("2001:4860:4860::8888".parse().unwrap()));
    }
}
