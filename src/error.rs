//! Error types shared across FileDrop.

use std::path::Path;

use thiserror::Error;

/// Result alias used throughout the application.
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("configuration error: {0}")]
    Config(String),

    #[error("invalid configuration file: {0}")]
    Toml(#[from] toml::de::Error),

    #[error("could not serialize data: {0}")]
    Serialize(#[from] toml::ser::Error),

    #[error("invalid JSON: {0}")]
    Json(#[from] serde_json::Error),

    #[error("security policy violation: {0}")]
    Security(String),

    #[error("transfer failed: {0}")]
    Transfer(String),

    #[error("network error: {0}")]
    Network(String),

    #[error("organizer error: {0}")]
    Organizer(String),

    #[error("{0}")]
    Other(String),
}

impl Error {
    pub fn config(msg: impl Into<String>) -> Self {
        Self::Config(msg.into())
    }

    pub fn security(msg: impl Into<String>) -> Self {
        Self::Security(msg.into())
    }

    pub fn transfer(msg: impl Into<String>) -> Self {
        Self::Transfer(msg.into())
    }

    pub fn network(msg: impl Into<String>) -> Self {
        Self::Network(msg.into())
    }

    pub fn organizer(msg: impl Into<String>) -> Self {
        Self::Organizer(msg.into())
    }

    pub fn other(msg: impl Into<String>) -> Self {
        Self::Other(msg.into())
    }
}

/// Error used by path validation, kept separate so callers cannot accidentally
/// treat a traversal attempt as an ordinary I/O failure.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum PathError {
    #[error("path is empty")]
    Empty,
    #[error("absolute paths are not allowed")]
    Absolute,
    #[error("parent directory component ('..') is not allowed")]
    ParentTraversal,
    #[error("root or prefix components are not allowed")]
    RootComponent,
    #[error("path component contains control characters")]
    ControlCharacter,
    #[error("path is nested too deeply")]
    TooDeep,
    #[error("a file name component is too long")]
    NameTooLong,
    #[error("path resolves outside of the destination directory")]
    EscapesDestination,
    #[error("path has no usable components")]
    NoComponents,
    #[error("path contains a backslash")]
    Backslash,
    #[error("file name is reserved by Windows")]
    WindowsReservedName,
    #[error("file name contains characters Windows cannot store")]
    WindowsInvalidCharacter,
    #[error("file name ends with a dot or space, which Windows strips")]
    WindowsTrailingDotOrSpace,
    #[error("resulting path is too long for Windows")]
    WindowsPathTooLong,
}

impl PathError {
    pub fn into_error(self, path: &Path) -> Error {
        Error::Security(format!("unsafe path '{}': {self}", path.display()))
    }
}
