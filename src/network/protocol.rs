//! Wire protocol shared by the transfer server and client.

use serde::{Deserialize, Serialize};

use crate::transfer::FileEntry;

// These byte strings are the on-the-wire discovery identifiers. They are *not*
// branding: every released mvFile/FileDrop client validates them, so changing
// them would silently break transfers between versions. They stay frozen.
pub const DISCOVERY_MAGIC: &str = "FILEDROP_DISCOVER_V1";
pub const PROTOCOL_VERSION: &str = "1.0";
pub const DISCOVERY_REPLY_MAGIC: &str = "FILEDROP_DEVICE_V1";

fn default_reply_magic() -> String {
    DISCOVERY_REPLY_MAGIC.to_string()
}

fn default_protocol_version() -> String {
    PROTOCOL_VERSION.to_string()
}

fn default_requires_approval() -> bool {
    true
}

/// Advertised in UDP discovery replies.
///
/// Some clients omit JSON fields that match their serialization defaults, so the
/// magic, version and approval flag are optional on the wire. Receivers still
/// validate `magic` explicitly after deserialization.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveryReply {
    #[serde(default = "default_reply_magic")]
    pub magic: String,
    pub id: String,
    pub name: String,
    #[serde(default = "default_protocol_version")]
    pub version: String,
    pub port: u16,
    pub fingerprint: String,
    /// Informational: the receiver requires approval (always true in practice).
    #[serde(default = "default_requires_approval")]
    pub requires_approval: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairRequest {
    pub code: String,
    pub device_id: String,
    pub device_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairResponse {
    pub token: String,
    pub expires_in_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateSessionRequest {
    pub sender: String,
    pub files: Vec<FileEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateSessionResponse {
    pub session_id: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionStatusResponse {
    pub session_id: String,
    pub status: String,
    pub files_total: usize,
    pub files_done: usize,
    pub received_bytes: u64,
    pub total_bytes: u64,
    pub current_file: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UploadResponse {
    pub ok: bool,
    pub path: String,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorResponse {
    pub error: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_status_roundtrips() {
        let status = SessionStatusResponse {
            session_id: "abc".into(),
            status: "approved".into(),
            files_total: 2,
            files_done: 1,
            received_bytes: 10,
            total_bytes: 20,
            current_file: Some("a.txt".into()),
            error: None,
        };
        let json = serde_json::to_string(&status).unwrap();
        let parsed: SessionStatusResponse = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.session_id, "abc");
        assert_eq!(parsed.files_done, 1);
    }
}
