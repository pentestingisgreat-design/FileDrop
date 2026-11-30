//! Configuration loading, validation and persistence.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::storage;

/// Fallback category applied to extensions that are not mapped explicitly.
pub const OTHER_CATEGORY: &str = "Other";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Directory scanned and organized by the Downloads Organizer.
    pub downloads_dir: PathBuf,
    /// Directory where incoming files are placed.
    pub receive_dir: PathBuf,
    /// Optional network interface name (e.g. `wlan0`). Empty means auto-detect
    /// the first private IPv4 interface.
    pub network_interface: Option<String>,
    /// Listen on, and discover peers through, an active Tailscale tailnet.
    /// LAN transfers work identically when this is off.
    pub tailscale_enabled: bool,
    /// Extra tailnet peers to probe, as `host`, `host:port`, `100.x.y.z` or a
    /// MagicDNS name. Useful when broadcast discovery is unavailable and the
    /// local daemon does not report the peer.
    pub tailnet_peers: Vec<String>,
    /// HTTPS port used for transfers.
    pub listen_port: u16,
    /// UDP port used for local network discovery.
    pub discovery_port: u16,
    /// Maximum accepted file size in MiB; 0 disables the limit.
    pub max_file_size_mb: u64,
    /// Maximum accepted session size in MiB; 0 disables the limit.
    pub max_session_size_mb: u64,
    /// Maximum number of pending or active incoming sessions.
    pub max_concurrent_incoming: usize,
    /// Failed pairing attempts allowed per minute per address.
    pub auth_attempts_per_minute: u32,
    /// Lifetime of a pairing code in seconds.
    pub pair_code_ttl_secs: u64,
    /// Ask before the organizer moves files.
    pub require_confirmation: bool,
    /// Log level: error, warn, info, debug or trace.
    pub log_level: String,
    /// Write logs to the data directory in addition to stderr logging file.
    pub log_to_file: bool,
    /// Organizer settings.
    pub organizer: OrganizerConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OrganizerConfig {
    /// Category name -> lower-case extensions (without dots).
    pub categories: BTreeMap<String, Vec<String>>,
    /// Files at or above this size in MiB are highlighted as large.
    pub large_file_threshold_mb: u64,
    /// Include files in subdirectories, preserving relative paths.
    pub scan_subdirectories: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            downloads_dir: default_downloads_dir(),
            receive_dir: default_receive_dir(),
            network_interface: None,
            tailscale_enabled: true,
            tailnet_peers: Vec::new(),
            listen_port: 45_998,
            discovery_port: 45_999,
            max_file_size_mb: 0,
            max_session_size_mb: 0,
            max_concurrent_incoming: 8,
            auth_attempts_per_minute: 5,
            pair_code_ttl_secs: 300,
            require_confirmation: true,
            log_level: "info".to_string(),
            log_to_file: true,
            organizer: OrganizerConfig::default(),
        }
    }
}

impl Default for OrganizerConfig {
    fn default() -> Self {
        let mut categories: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut add = |name: &str, exts: &[&str]| {
            categories.insert(
                name.to_string(),
                exts.iter().map(|e| e.to_string()).collect(),
            );
        };
        add(
            "Documents",
            &[
                "pdf", "doc", "docx", "odt", "rtf", "txt", "md", "markdown", "epub", "mobi", "tex",
                "csv", "xls", "xlsx", "ods", "ppt", "pptx", "odp",
            ],
        );
        add(
            "Images",
            &[
                "jpg", "jpeg", "png", "gif", "webp", "svg", "bmp", "tiff", "tif", "heic", "avif",
                "ico", "raw", "cr2", "nef",
            ],
        );
        add(
            "Videos",
            &[
                "mp4", "mkv", "avi", "mov", "webm", "m4v", "flv", "wmv", "mpeg", "mpg", "3gp",
            ],
        );
        add(
            "Audio",
            &[
                "mp3", "flac", "wav", "ogg", "opus", "m4a", "aac", "wma", "aiff", "mid", "midi",
            ],
        );
        add(
            "Archives",
            &[
                "zip", "tar", "gz", "tgz", "bz2", "xz", "7z", "rar", "zst", "lz4", "iso", "cab",
            ],
        );
        add(
            "Installers",
            &[
                "deb", "rpm", "appimage", "exe", "msi", "apk", "flatpak", "snap", "pkg", "run",
                "dmg",
            ],
        );
        add(
            "Code",
            &[
                "rs", "py", "js", "ts", "jsx", "tsx", "c", "h", "cpp", "hpp", "go", "java", "rb",
                "php", "sh", "bash", "zsh", "fish", "json", "yaml", "yml", "toml", "xml", "html",
                "css", "scss", "sql", "lua", "pl", "swift", "kt", "patch", "diff",
            ],
        );
        add("Other", &[]);
        Self {
            categories,
            large_file_threshold_mb: 500,
            scan_subdirectories: false,
        }
    }
}

pub fn default_downloads_dir() -> PathBuf {
    dirs::download_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join("Downloads")))
        .unwrap_or_else(|| PathBuf::from("Downloads"))
}

pub fn default_receive_dir() -> PathBuf {
    default_downloads_dir().join("FileDrop")
}

impl Config {
    /// Default config file location.
    pub fn default_path() -> PathBuf {
        storage::config_dir().join("config.toml")
    }

    /// Load config from `path`, creating a documented default file when absent.
    pub fn load_or_create(path: &Path) -> Result<Self> {
        if !path.exists() {
            let cfg = Config::default();
            cfg.save(path)?;
            tracing::info!(path = %path.display(), "created default configuration");
            return Ok(cfg);
        }
        let text = std::fs::read_to_string(path)?;
        let cfg: Config =
            toml::from_str(&text).map_err(|e| Error::Config(format!("{}: {e}", path.display())))?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// Load without creating anything. Used by tests and `--check-config`.
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)?;
        let cfg: Config = toml::from_str(&text)?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        self.validate()?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let body = self.to_toml_with_header()?;
        storage::atomic_write(path, body.as_bytes())
    }

    fn to_toml_with_header(&self) -> Result<String> {
        let header = "\
# FileDrop configuration
# Edit this file, then restart FileDrop to apply network or path changes.
# Paths must be absolute. \"/\" is not a valid destination.
";
        Ok(format!("{header}\n{}", toml::to_string_pretty(self)?))
    }

    /// Validate all invariants required by the rest of the application.
    pub fn validate(&self) -> Result<()> {
        if self.listen_port == 0 || self.discovery_port == 0 {
            return Err(Error::config("ports must be between 1 and 65535"));
        }
        if self.listen_port == self.discovery_port {
            return Err(Error::config(
                "listen_port and discovery_port must be different",
            ));
        }
        validate_directory("downloads_dir", &self.downloads_dir)?;
        validate_directory("receive_dir", &self.receive_dir)?;
        if self.max_file_size_mb > 0
            && self.max_session_size_mb > 0
            && self.max_file_size_mb > self.max_session_size_mb
        {
            return Err(Error::config(
                "max_file_size_mb cannot exceed max_session_size_mb",
            ));
        }
        if self.max_concurrent_incoming == 0 {
            return Err(Error::config("max_concurrent_incoming must be at least 1"));
        }
        if self.auth_attempts_per_minute == 0 {
            return Err(Error::config("auth_attempts_per_minute must be at least 1"));
        }
        if self.pair_code_ttl_secs < 30 {
            return Err(Error::config("pair_code_ttl_secs must be at least 30"));
        }
        const LEVELS: [&str; 5] = ["error", "warn", "info", "debug", "trace"];
        if !LEVELS.contains(&self.log_level.to_ascii_lowercase().as_str()) {
            return Err(Error::config(format!(
                "log_level must be one of {}",
                LEVELS.join(", ")
            )));
        }
        if let Some(name) = &self.network_interface {
            if name.trim().is_empty() || name.contains(char::is_whitespace) {
                return Err(Error::config("network_interface cannot be blank"));
            }
        }
        for peer in &self.tailnet_peers {
            if peer.trim().is_empty() {
                return Err(Error::config("tailnet_peers cannot contain empty entries"));
            }
            if peer.contains(char::is_whitespace) || peer.chars().any(char::is_control) {
                return Err(Error::config(format!(
                    "tailnet_peers entry '{peer}' contains whitespace or control characters"
                )));
            }
        }
        if self.organizer.categories.is_empty() {
            return Err(Error::config("organizer.categories cannot be empty"));
        }
        let mut seen: BTreeMap<String, String> = BTreeMap::new();
        for (category, exts) in &self.organizer.categories {
            validate_category_name(category)?;
            for ext in exts {
                let normalized = ext.trim().trim_start_matches('.').to_ascii_lowercase();
                if normalized.is_empty() {
                    return Err(Error::config(format!(
                        "category '{category}' contains an empty extension"
                    )));
                }
                if normalized.contains('/') || normalized.contains('\\') {
                    return Err(Error::config(format!(
                        "category '{category}' extension '{ext}' contains a path separator"
                    )));
                }
                if let Some(previous) = seen.insert(normalized.clone(), category.clone()) {
                    if previous != *category {
                        return Err(Error::config(format!(
                            "extension '{normalized}' is assigned to both '{previous}' and '{category}'"
                        )));
                    }
                }
            }
        }
        if !self.organizer.categories.contains_key(OTHER_CATEGORY) {
            return Err(Error::config(format!(
                "organizer.categories must contain the fallback category '{OTHER_CATEGORY}'"
            )));
        }
        if self.organizer.large_file_threshold_mb == 0 {
            return Err(Error::config(
                "organizer.large_file_threshold_mb must be at least 1",
            ));
        }
        Ok(())
    }

    /// Effective per-file limit in bytes, or `None` when unlimited.
    pub fn max_file_bytes(&self) -> Option<u64> {
        (self.max_file_size_mb > 0).then(|| self.max_file_size_mb * 1024 * 1024)
    }

    /// Effective per-session limit in bytes, or `None` when unlimited.
    pub fn max_session_bytes(&self) -> Option<u64> {
        (self.max_session_size_mb > 0).then(|| self.max_session_size_mb * 1024 * 1024)
    }

    /// Ensure the receive directory exists before the server starts.
    pub fn ensure_runtime_dirs(&self) -> Result<()> {
        std::fs::create_dir_all(&self.receive_dir)?;
        Ok(())
    }
}

fn validate_directory(field: &str, path: &Path) -> Result<()> {
    if !path.is_absolute() {
        return Err(Error::config(format!("{field} must be an absolute path")));
    }
    if path == Path::new("/") {
        return Err(Error::config(format!(
            "{field} cannot be the filesystem root"
        )));
    }
    Ok(())
}

fn validate_category_name(name: &str) -> Result<()> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(Error::config("category names cannot be empty"));
    }
    if trimmed != name {
        return Err(Error::config(format!(
            "category name '{name}' has leading or trailing whitespace"
        )));
    }
    if name.contains('/') || name.contains('\\') || name.contains('\0') {
        return Err(Error::config(format!(
            "category name '{name}' contains an illegal character"
        )));
    }
    if name == "." || name == ".." {
        return Err(Error::config(format!("category name '{name}' is reserved")));
    }
    if name.chars().count() > 64 {
        return Err(Error::config(format!("category name '{name}' is too long")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_config() -> Config {
        Config::default()
    }

    #[test]
    fn default_config_is_valid() {
        valid_config()
            .validate()
            .expect("default config should be valid");
    }

    #[test]
    fn default_receive_dir_sits_inside_downloads() {
        let cfg = Config::default();
        assert_eq!(cfg.receive_dir, cfg.downloads_dir.join("FileDrop"));
    }

    #[test]
    fn rejects_zero_ports() {
        let mut cfg = valid_config();
        cfg.listen_port = 0;
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn rejects_equal_ports() {
        let mut cfg = valid_config();
        cfg.discovery_port = cfg.listen_port;
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn rejects_relative_directories() {
        let mut cfg = valid_config();
        cfg.downloads_dir = PathBuf::from("relative/downloads");
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn rejects_root_directory() {
        let mut cfg = valid_config();
        cfg.receive_dir = PathBuf::from("/");
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn rejects_unsafe_category_name() {
        let mut cfg = valid_config();
        cfg.organizer
            .categories
            .insert("../escape".to_string(), vec!["x".into()]);
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn rejects_duplicate_extension_between_categories() {
        let mut cfg = valid_config();
        cfg.organizer
            .categories
            .get_mut("Images")
            .unwrap()
            .push("pdf".into());
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn requires_other_category() {
        let mut cfg = valid_config();
        cfg.organizer.categories.remove(OTHER_CATEGORY);
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn rejects_bad_log_level() {
        let mut cfg = valid_config();
        cfg.log_level = "verbose".into();
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn rejects_file_limit_above_session_limit() {
        let mut cfg = valid_config();
        cfg.max_file_size_mb = 100;
        cfg.max_session_size_mb = 10;
        assert!(cfg.validate().is_err());
    }

    #[test]
    fn roundtrips_through_toml() {
        let cfg = valid_config();
        let text = toml::to_string_pretty(&cfg).unwrap();
        let parsed: Config = toml::from_str(&text).unwrap();
        parsed.validate().unwrap();
        assert_eq!(parsed.listen_port, cfg.listen_port);
    }

    #[test]
    fn missing_fields_use_defaults() {
        let parsed: Config = toml::from_str("log_level = \"debug\"").unwrap();
        assert_eq!(parsed.log_level, "debug");
        assert!(parsed.require_confirmation);
    }
}
