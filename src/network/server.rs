//! Authenticated HTTPS receiver.
//!
//! Security model:
//! * listeners bind to the machine's usable local interfaces (never `0.0.0.0`)
//!   and every handler rejects non-local peer addresses;
//! * pairing requires a short-lived code and is rate limited per address;
//! * every transfer must be approved by the receiver in the TUI;
//! * incoming paths are sanitized and written to a temporary directory before
//!   SHA-256 verification and a collision-safe move into the receive directory.

use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::extract::{ConnectInfo, DefaultBodyLimit, Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

use crate::config::Config;
use crate::error::{Error, Result};
use crate::network::discovery;
use crate::network::protocol::{
    CreateSessionRequest, CreateSessionResponse, DiscoveryReply, ErrorResponse, PairRequest,
    PairResponse, SessionStatusResponse, UploadResponse, DISCOVERY_REPLY_MAGIC, PROTOCOL_VERSION,
};
use crate::network::tls::{server_config, TlsIdentity};
use crate::security::pairing::PairingManager;
use crate::security::paths::{is_local_ip, sanitize_relative, unique_path};
use crate::security::ratelimit::AttemptLimiter;
use crate::storage::{self, move_file_no_overwrite};
use crate::transfer::{
    digests_match, is_valid_digest, Direction, FileEntry, HistoryEntry, HistoryStore,
    TransferStatus,
};

const MAX_MANIFEST_FILES: usize = 20_000;
const SESSION_RETENTION_SECS: i64 = 3600;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionStatus {
    Pending,
    Approved,
    Transferring,
    Completed,
    Failed,
    Cancelled,
    Rejected,
}

impl SessionStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            SessionStatus::Pending => "pending",
            SessionStatus::Approved => "approved",
            SessionStatus::Transferring => "transferring",
            SessionStatus::Completed => "completed",
            SessionStatus::Failed => "failed",
            SessionStatus::Cancelled => "cancelled",
            SessionStatus::Rejected => "rejected",
        }
    }

    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            SessionStatus::Completed
                | SessionStatus::Failed
                | SessionStatus::Cancelled
                | SessionStatus::Rejected
        )
    }

    fn is_open(self) -> bool {
        matches!(
            self,
            SessionStatus::Pending | SessionStatus::Approved | SessionStatus::Transferring
        )
    }
}

#[derive(Debug, Clone)]
pub struct SessionView {
    pub id: String,
    pub sender: String,
    pub status: SessionStatus,
    pub files_total: usize,
    pub files_done: usize,
    pub received_bytes: u64,
    pub total_bytes: u64,
    pub current_file: Option<String>,
    pub error: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl SessionView {
    pub fn progress_fraction(&self) -> f64 {
        if self.total_bytes == 0 {
            if self.status == SessionStatus::Completed {
                1.0
            } else {
                0.0
            }
        } else {
            (self.received_bytes as f64 / self.total_bytes as f64).clamp(0.0, 1.0)
        }
    }
}

struct IncomingSession {
    id: String,
    sender: String,
    device_id: String,
    files: Vec<FileEntry>,
    safe_paths: Vec<PathBuf>,
    total_bytes: u64,
    completed_bytes: u64,
    status: SessionStatus,
    files_done: usize,
    received: Vec<bool>,
    current_file: Option<String>,
    error: Option<String>,
    created_at: DateTime<Utc>,
    temp_dir: PathBuf,
    dest_root: PathBuf,
    cancel: Arc<AtomicBool>,
    active_upload: bool,
}

impl IncomingSession {
    fn view(&self) -> SessionView {
        SessionView {
            id: self.id.clone(),
            sender: self.sender.clone(),
            status: self.status,
            files_total: self.files.len(),
            files_done: self.files_done,
            received_bytes: self.completed_bytes,
            total_bytes: self.total_bytes,
            current_file: self.current_file.clone(),
            error: self.error.clone(),
            created_at: self.created_at,
        }
    }
}

pub struct ReceiverState {
    pub device_name: String,
    pub device_id: String,
    pub fingerprint: String,
    pub listen_addr: SocketAddr,
    pub receive_dir: PathBuf,
    pub config: Config,
    pairing: Mutex<PairingManager>,
    limiter: Mutex<AttemptLimiter>,
    sessions: Mutex<HashMap<String, IncomingSession>>,
    history: Mutex<HistoryStore>,
    placement: Mutex<()>,
    temp_root: PathBuf,
}

impl std::fmt::Debug for ReceiverState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReceiverState")
            .field("device_id", &self.device_id)
            .field("listen_addr", &self.listen_addr)
            .field("receive_dir", &self.receive_dir)
            .finish()
    }
}

impl ReceiverState {
    pub fn new(
        device_id: String,
        device_name: String,
        fingerprint: String,
        listen_addr: SocketAddr,
        config: Config,
    ) -> Result<Arc<Self>> {
        Self::with_history(
            device_id,
            device_name,
            fingerprint,
            listen_addr,
            config,
            storage::history_path(),
        )
    }

    pub fn with_history(
        device_id: String,
        device_name: String,
        fingerprint: String,
        listen_addr: SocketAddr,
        config: Config,
        history_path: PathBuf,
    ) -> Result<Arc<Self>> {
        config.ensure_runtime_dirs()?;
        let temp_root = config.receive_dir.join(".filedrop-tmp");
        std::fs::create_dir_all(&temp_root)?;
        let removed = storage::cleanup_temp(&temp_root, Duration::from_secs(24 * 3600));
        if removed > 0 {
            tracing::info!(removed, "cleaned stale incomplete transfers");
        }
        let history = HistoryStore::load(history_path);
        let limiter = AttemptLimiter::new(config.auth_attempts_per_minute, Duration::from_secs(60));
        Ok(Arc::new(Self {
            device_name,
            device_id,
            fingerprint,
            listen_addr,
            receive_dir: config.receive_dir.clone(),
            config: config.clone(),
            pairing: Mutex::new(PairingManager::new(Duration::from_secs(
                config.pair_code_ttl_secs,
            ))),
            limiter: Mutex::new(limiter),
            sessions: Mutex::new(HashMap::new()),
            history: Mutex::new(history),
            placement: Mutex::new(()),
            temp_root,
        }))
    }

    pub fn discovery_reply(&self) -> DiscoveryReply {
        DiscoveryReply {
            magic: DISCOVERY_REPLY_MAGIC.to_string(),
            id: self.device_id.clone(),
            name: self.device_name.clone(),
            version: PROTOCOL_VERSION.to_string(),
            port: self.listen_addr.port(),
            fingerprint: self.fingerprint.clone(),
            requires_approval: true,
        }
    }

    pub fn pairing_code(&self) -> String {
        discovery::lock(&self.pairing).current_code()
    }

    pub fn pairing_remaining_secs(&self) -> u64 {
        discovery::lock(&self.pairing).code_remaining_secs()
    }

    pub fn rotate_pairing_code(&self) {
        discovery::lock(&self.pairing).force_rotate();
    }

    fn pair_device(
        &self,
        code: &str,
        device_id: &str,
        _device_name: &str,
        peer: IpAddr,
    ) -> std::result::Result<String, PairError> {
        {
            let mut limiter = discovery::lock(&self.limiter);
            if !limiter.allow(peer) {
                return Err(PairError::RateLimited);
            }
        }
        let mut pairing = discovery::lock(&self.pairing);
        if !pairing.verify(code) {
            discovery::lock(&self.limiter).failure(peer);
            return Err(PairError::InvalidCode);
        }
        discovery::lock(&self.limiter).success(peer);
        Ok(pairing.issue_token(device_id))
    }

    fn authorize(&self, headers: &HeaderMap) -> Option<String> {
        let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
        let token = value.strip_prefix("Bearer ")?;
        discovery::lock(&self.pairing).validate_token(token)
    }

    pub fn sessions_snapshot(&self) -> Vec<SessionView> {
        let mut sessions = discovery::lock(&self.sessions);
        let now = Utc::now();
        sessions.retain(|_, s| {
            !s.status.is_terminal() || (now - s.created_at).num_seconds() < SESSION_RETENTION_SECS
        });
        let mut views: Vec<_> = sessions.values().map(|s| s.view()).collect();
        views.sort_by(|a, b| {
            let rank = |s: SessionStatus| match s {
                SessionStatus::Pending => 0,
                SessionStatus::Approved | SessionStatus::Transferring => 1,
                _ => 2,
            };
            rank(a.status)
                .cmp(&rank(b.status))
                .then_with(|| b.created_at.cmp(&a.created_at))
        });
        views
    }

    pub fn pending_count(&self) -> usize {
        discovery::lock(&self.sessions)
            .values()
            .filter(|s| s.status == SessionStatus::Pending)
            .count()
    }

    pub fn active_count(&self) -> usize {
        discovery::lock(&self.sessions)
            .values()
            .filter(|s| s.status.is_open())
            .count()
    }

    pub fn approve(&self, id: &str) -> std::result::Result<(), String> {
        let mut sessions = discovery::lock(&self.sessions);
        let session = sessions
            .get_mut(id)
            .ok_or_else(|| "transfer session no longer exists".to_string())?;
        if session.status != SessionStatus::Pending {
            return Err(format!(
                "session is {}, not waiting for approval",
                session.status.as_str()
            ));
        }
        session.status = SessionStatus::Approved;
        tracing::info!(session = id, sender = %session.sender, "incoming transfer approved");
        Ok(())
    }

    pub fn reject(&self, id: &str) -> std::result::Result<(), String> {
        let info = {
            let mut sessions = discovery::lock(&self.sessions);
            let session = sessions
                .get_mut(id)
                .ok_or_else(|| "transfer session no longer exists".to_string())?;
            if session.status != SessionStatus::Pending {
                return Err("only pending sessions can be rejected".to_string());
            }
            session.status = SessionStatus::Rejected;
            session.cancel.store(true, Ordering::SeqCst);
            let _ = std::fs::remove_dir_all(&session.temp_dir);
            session.view()
        };
        self.record_history(
            &info,
            TransferStatus::Rejected,
            Some("rejected by receiver"),
        );
        tracing::info!(session = id, "incoming transfer rejected");
        Ok(())
    }

    /// Cancel a pending, approved or active session. Used both by the TUI and by
    /// a sender that aborts its upload.
    pub fn cancel(
        &self,
        id: &str,
        by_sender_device: Option<&str>,
    ) -> std::result::Result<(), String> {
        let view = {
            let mut sessions = discovery::lock(&self.sessions);
            let session = sessions
                .get_mut(id)
                .ok_or_else(|| "transfer session no longer exists".to_string())?;
            if let Some(device) = by_sender_device {
                if session.device_id != device {
                    return Err("not your transfer session".to_string());
                }
            }
            if session.status.is_terminal() {
                return Err(format!("session is already {}", session.status.as_str()));
            }
            session.status = SessionStatus::Cancelled;
            session.cancel.store(true, Ordering::SeqCst);
            session.current_file = None;
            session.active_upload = false;
            let view = session.view();
            let _ = std::fs::remove_dir_all(&session.temp_dir);
            view
        };
        self.record_history(&view, TransferStatus::Cancelled, None);
        tracing::info!(session = id, "transfer cancelled");
        Ok(())
    }

    pub fn history_len(&self) -> usize {
        discovery::lock(&self.history).len()
    }

    fn record_history(&self, view: &SessionView, status: TransferStatus, error: Option<&str>) {
        let mut entry = HistoryEntry::new(
            Direction::Received,
            view.sender.clone(),
            view.files_total,
            view.received_bytes,
            status,
            view.created_at,
        );
        if let Some(error) = error {
            entry = entry.with_error(error);
        }
        if let Err(err) = discovery::lock(&self.history).add(entry) {
            tracing::warn!(error = %err, "could not write transfer history");
        }
    }

    /// Create a session after protocol and limit validation.
    fn create_session(
        &self,
        device_id: &str,
        sender: &str,
        files: Vec<FileEntry>,
    ) -> std::result::Result<(String, SessionStatus), String> {
        if files.is_empty() {
            return Err("manifest is empty".to_string());
        }
        if files.len() > MAX_MANIFEST_FILES {
            return Err(format!("manifest exceeds {MAX_MANIFEST_FILES} files"));
        }
        let mut safe_paths = Vec::with_capacity(files.len());
        let mut seen = HashSet::new();
        let mut total: u64 = 0;
        for file in &files {
            if !is_valid_digest(&file.sha256) {
                return Err(format!("invalid SHA-256 for '{}'", file.path));
            }
            let safe = sanitize_relative(&file.path)
                .map_err(|e| format!("unsafe path '{}': {e}", file.path))?;
            if !seen.insert(safe.clone()) {
                return Err(format!("duplicate path '{}'", file.path));
            }
            if let Some(max) = self.config.max_file_bytes() {
                if file.size > max {
                    return Err(format!(
                        "'{}' is larger than the configured per-file limit",
                        file.path
                    ));
                }
            }
            total = total
                .checked_add(file.size)
                .ok_or_else(|| "session size overflow".to_string())?;
            safe_paths.push(safe);
        }
        if let Some(max) = self.config.max_session_bytes() {
            if total > max {
                return Err("session is larger than the configured session limit".to_string());
            }
        }
        // Explicit receiver approval is mandatory for every transfer.
        let status = SessionStatus::Pending;
        let id = uuid::Uuid::new_v4().to_string();
        let temp_dir = storage::session_temp_dir(&self.temp_root, &id)
            .map_err(|e| format!("could not prepare temporary storage: {e}"))?;
        let session = IncomingSession {
            id: id.clone(),
            sender: sender.to_string(),
            device_id: device_id.to_string(),
            files: files.clone(),
            safe_paths,
            total_bytes: total,
            completed_bytes: 0,
            status,
            files_done: 0,
            received: vec![false; files.len()],
            current_file: None,
            error: None,
            created_at: Utc::now(),
            temp_dir,
            dest_root: self.receive_dir.clone(),
            cancel: Arc::new(AtomicBool::new(false)),
            active_upload: false,
        };
        {
            let mut sessions = discovery::lock(&self.sessions);
            let open = sessions.values().filter(|s| s.status.is_open()).count();
            if open >= self.config.max_concurrent_incoming {
                let _ = std::fs::remove_dir_all(&session.temp_dir);
                return Err("too many concurrent incoming transfers".to_string());
            }
            sessions.insert(id.clone(), session);
        }
        tracing::info!(session = %id, sender, files = files.len(), bytes = total, "incoming session created");
        Ok((id, status))
    }

    fn session_status_for(
        &self,
        id: &str,
        device_id: Option<&str>,
    ) -> Option<SessionStatusResponse> {
        let sessions = discovery::lock(&self.sessions);
        let session = sessions.get(id)?;
        if let Some(device) = device_id {
            if session.device_id != device {
                return None;
            }
        }
        Some(SessionStatusResponse {
            session_id: session.id.clone(),
            status: session.status.as_str().to_string(),
            files_total: session.files.len(),
            files_done: session.files_done,
            received_bytes: session.completed_bytes,
            total_bytes: session.total_bytes,
            current_file: session.current_file.clone(),
            error: session.error.clone(),
        })
    }

    async fn receive_file(
        &self,
        session_id: &str,
        device_id: &str,
        index: usize,
        header_digest: &str,
        content_length: Option<u64>,
        body: Body,
    ) -> std::result::Result<UploadResponse, (StatusCode, String)> {
        let (temp_path, declared_size, relative, dest_root, cancel, declared_digest) = {
            let mut sessions = discovery::lock(&self.sessions);
            let session = sessions.get_mut(session_id).ok_or((
                StatusCode::NOT_FOUND,
                "transfer session not found".to_string(),
            ))?;
            if session.device_id != device_id {
                return Err((StatusCode::FORBIDDEN, "not your transfer session".into()));
            }
            match session.status {
                SessionStatus::Approved | SessionStatus::Transferring => {}
                SessionStatus::Pending => {
                    return Err((
                        StatusCode::FORBIDDEN,
                        "transfer has not been approved by the receiver".into(),
                    ))
                }
                other => {
                    return Err((
                        StatusCode::CONFLICT,
                        format!("session is {}", other.as_str()),
                    ))
                }
            }
            if index >= session.files.len() {
                return Err((StatusCode::BAD_REQUEST, "file index out of range".into()));
            }
            if session.received[index] {
                return Err((StatusCode::CONFLICT, "file already received".into()));
            }
            if session.active_upload {
                return Err((
                    StatusCode::CONFLICT,
                    "another file in this session is active".into(),
                ));
            }
            let file = &session.files[index];
            if !digests_match(header_digest, &file.sha256) {
                return Err((
                    StatusCode::BAD_REQUEST,
                    "digest does not match the declared manifest".into(),
                ));
            }
            if let Some(length) = content_length {
                if length != file.size {
                    return Err((
                        StatusCode::BAD_REQUEST,
                        "content length does not match manifest".into(),
                    ));
                }
            }
            session.status = SessionStatus::Transferring;
            session.current_file = Some(file.path.clone());
            session.active_upload = true;
            (
                session.temp_dir.join(format!("{index}.part")),
                file.size,
                session.safe_paths[index].clone(),
                session.dest_root.clone(),
                session.cancel.clone(),
                file.sha256.clone(),
            )
        };

        if let Err(err) = tokio::fs::remove_file(&temp_path).await {
            if err.kind() != std::io::ErrorKind::NotFound {
                self.fail_upload(session_id, &format!("cannot reset temporary file: {err}"))
                    .await;
                return Err((
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "temporary storage error".into(),
                ));
            }
        }
        let mut file = match tokio::fs::File::create(&temp_path).await {
            Ok(file) => file,
            Err(err) => {
                self.fail_upload(session_id, &format!("cannot create temporary file: {err}"))
                    .await;
                return Err((
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "temporary storage error".into(),
                ));
            }
        };
        let mut hasher = Sha256::new();
        let mut written: u64 = 0;
        let mut stream = body.into_data_stream();
        while let Some(chunk) = stream.next().await {
            if cancel.load(Ordering::SeqCst) {
                drop(file);
                let _ = tokio::fs::remove_file(&temp_path).await;
                return Err((StatusCode::CONFLICT, "transfer cancelled".into()));
            }
            let chunk = match chunk {
                Ok(chunk) => chunk,
                Err(err) => {
                    drop(file);
                    self.fail_upload(session_id, &format!("upload interrupted: {err}"))
                        .await;
                    return Err((StatusCode::BAD_REQUEST, "upload interrupted".into()));
                }
            };
            written = written.saturating_add(chunk.len() as u64);
            if written > declared_size {
                drop(file);
                self.fail_upload(session_id, "received more data than declared")
                    .await;
                return Err((StatusCode::BAD_REQUEST, "file exceeds declared size".into()));
            }
            if let Err(err) = file.write_all(&chunk).await {
                drop(file);
                self.fail_upload(session_id, &format!("write failed: {err}"))
                    .await;
                return Err((StatusCode::INTERNAL_SERVER_ERROR, "write failed".into()));
            }
            hasher.update(&chunk);
            let mut sessions = discovery::lock(&self.sessions);
            if let Some(session) = sessions.get_mut(session_id) {
                session.completed_bytes = session
                    .files
                    .iter()
                    .zip(session.received.iter())
                    .filter(|(_, received)| **received)
                    .map(|(f, _)| f.size)
                    .sum::<u64>()
                    .saturating_add(written);
            }
        }
        if let Err(err) = file.sync_all().await {
            drop(file);
            self.fail_upload(session_id, &format!("flush failed: {err}"))
                .await;
            return Err((StatusCode::INTERNAL_SERVER_ERROR, "flush failed".into()));
        }
        drop(file);
        if written != declared_size {
            self.fail_upload(session_id, "received size does not match manifest")
                .await;
            return Err((StatusCode::BAD_REQUEST, "incomplete file".into()));
        }
        let observed = hex::encode(hasher.finalize());
        if !digests_match(&observed, &declared_digest) {
            self.fail_upload(session_id, "SHA-256 integrity check failed")
                .await;
            return Err((
                StatusCode::BAD_REQUEST,
                "SHA-256 integrity check failed".into(),
            ));
        }

        // Place the verified file, retrying if a collision appears concurrently.
        // The placement mutex is never held across an await.
        enum Placement {
            Ok(PathBuf),
            CreateFailed(String),
            Conflict,
        }
        let placement = {
            let _guard = discovery::lock(&self.placement);
            let mut result = Placement::Conflict;
            for _ in 0..5 {
                let candidate = unique_path(&dest_root, &relative);
                if let Err(err) = crate::security::paths::check_windows_path_length(&candidate) {
                    result = Placement::CreateFailed(format!(
                        "{err} (rename the destination or enable long paths)"
                    ));
                    break;
                }
                if let Some(parent) = candidate.parent() {
                    if let Err(err) = std::fs::create_dir_all(parent) {
                        result = Placement::CreateFailed(err.to_string());
                        break;
                    }
                }
                match move_file_no_overwrite(&temp_path, &candidate) {
                    Ok(()) => {
                        result = Placement::Ok(candidate);
                        break;
                    }
                    Err(err) => {
                        tracing::warn!(error = %err, "destination collision while placing file");
                    }
                }
            }
            result
        };
        let destination = match placement {
            Placement::Ok(path) => path,
            Placement::CreateFailed(err) => {
                self.fail_upload(session_id, &format!("cannot create destination: {err}"))
                    .await;
                return Err((
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "destination error".into(),
                ));
            }
            Placement::Conflict => {
                self.fail_upload(session_id, "could not place file without overwriting")
                    .await;
                return Err((StatusCode::CONFLICT, "destination conflict".into()));
            }
        };

        let completed = {
            let mut sessions = discovery::lock(&self.sessions);
            let Some(session) = sessions.get_mut(session_id) else {
                return Err((StatusCode::CONFLICT, "session vanished".into()));
            };
            if session.status == SessionStatus::Cancelled {
                let _ = std::fs::remove_file(&destination);
                return Err((StatusCode::CONFLICT, "transfer cancelled".into()));
            }
            session.received[index] = true;
            session.files_done += 1;
            session.active_upload = false;
            session.current_file = None;
            let sum: u64 = session
                .files
                .iter()
                .zip(session.received.iter())
                .filter(|(_, received)| **received)
                .map(|(f, _)| f.size)
                .sum();
            session.completed_bytes = sum;
            if session.files_done == session.files.len() {
                session.status = SessionStatus::Completed;
                Some(session.view())
            } else {
                session.status = SessionStatus::Approved;
                None
            }
        };
        if let Some(view) = completed {
            self.record_history(&view, TransferStatus::Completed, None);
            let temp_dir = discovery::lock(&self.sessions)
                .get(session_id)
                .map(|s| s.temp_dir.clone());
            if let Some(dir) = temp_dir {
                let _ = std::fs::remove_dir_all(dir);
            }
            tracing::info!(session = session_id, "incoming transfer completed");
        }
        Ok(UploadResponse {
            ok: true,
            path: destination.display().to_string(),
            sha256: observed,
        })
    }

    async fn fail_upload(&self, session_id: &str, message: &str) {
        let view = {
            let mut sessions = discovery::lock(&self.sessions);
            let Some(session) = sessions.get_mut(session_id) else {
                return;
            };
            if !matches!(
                session.status,
                SessionStatus::Approved | SessionStatus::Transferring
            ) {
                return;
            }
            session.status = SessionStatus::Failed;
            session.error = Some(message.to_string());
            session.active_upload = false;
            session.current_file = None;
            let view = session.view();
            let _ = std::fs::remove_dir_all(&session.temp_dir);
            view
        };
        self.record_history(&view, TransferStatus::Failed, Some(message));
        tracing::warn!(
            session = session_id,
            reason = message,
            "incoming transfer failed"
        );
    }
}

#[derive(Debug, PartialEq, Eq)]
enum PairError {
    RateLimited,
    InvalidCode,
}

pub fn router(state: Arc<ReceiverState>) -> Router {
    Router::new()
        .route("/api/info", get(info))
        .route("/api/pair", post(pair))
        .route(
            "/api/session",
            post(create_session).layer(DefaultBodyLimit::max(8 * 1024 * 1024)),
        )
        .route("/api/session/{id}", get(session_status))
        .route(
            "/api/session/{id}/file/{index}",
            put(upload_file).layer(DefaultBodyLimit::disable()),
        )
        .route("/api/session/{id}/cancel", post(cancel_session))
        .with_state(state)
}

fn api_error(status: StatusCode, message: impl Into<String>) -> Response {
    (
        status,
        Json(ErrorResponse {
            error: message.into(),
        }),
    )
        .into_response()
}

fn local_peer(peer: &SocketAddr) -> bool {
    is_local_ip(peer.ip())
}

async fn info(State(state): State<Arc<ReceiverState>>) -> Json<DiscoveryReply> {
    Json(state.discovery_reply())
}

async fn pair(
    State(state): State<Arc<ReceiverState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Json(request): Json<PairRequest>,
) -> Response {
    if !local_peer(&peer) {
        return api_error(StatusCode::FORBIDDEN, "only local network peers may pair");
    }
    let device_id = request.device_id.trim();
    if device_id.is_empty() || device_id.len() > 128 || device_id.chars().any(|c| c.is_control()) {
        return api_error(StatusCode::BAD_REQUEST, "invalid device identifier");
    }
    let name: String = request
        .device_name
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect();
    match state.pair_device(&request.code, device_id, &name, peer.ip()) {
        Ok(token) => {
            tracing::info!(peer = %peer, device = device_id, "device paired");
            Json(PairResponse {
                token,
                expires_in_secs: 3600,
            })
            .into_response()
        }
        Err(PairError::RateLimited) => api_error(
            StatusCode::TOO_MANY_REQUESTS,
            "too many failed pairing attempts; try again later",
        ),
        Err(PairError::InvalidCode) => api_error(
            StatusCode::UNAUTHORIZED,
            "pairing code is invalid or expired",
        ),
    }
}

async fn create_session(
    State(state): State<Arc<ReceiverState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(request): Json<CreateSessionRequest>,
) -> Response {
    if !local_peer(&peer) {
        return api_error(
            StatusCode::FORBIDDEN,
            "only local network peers may transfer files",
        );
    }
    let Some(device_id) = state.authorize(&headers) else {
        return api_error(StatusCode::UNAUTHORIZED, "missing or expired token");
    };
    let sender: String = request
        .sender
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect();
    match state.create_session(&device_id, sender.trim(), request.files) {
        Ok((id, status)) => Json(CreateSessionResponse {
            session_id: id,
            status: status.as_str().to_string(),
        })
        .into_response(),
        Err(message) => {
            let status = if message.contains("too many concurrent") {
                StatusCode::TOO_MANY_REQUESTS
            } else {
                StatusCode::BAD_REQUEST
            };
            api_error(status, message)
        }
    }
}

async fn session_status(
    State(state): State<Arc<ReceiverState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    if !local_peer(&peer) {
        return api_error(StatusCode::FORBIDDEN, "local network peers only");
    }
    let Some(device_id) = state.authorize(&headers) else {
        return api_error(StatusCode::UNAUTHORIZED, "missing or expired token");
    };
    match state.session_status_for(&id, Some(&device_id)) {
        Some(status) => Json(status).into_response(),
        None => api_error(StatusCode::NOT_FOUND, "session not found"),
    }
}

async fn upload_file(
    State(state): State<Arc<ReceiverState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path((id, index)): Path<(String, usize)>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    if !local_peer(&peer) {
        return api_error(StatusCode::FORBIDDEN, "local network peers only");
    }
    let Some(device_id) = state.authorize(&headers) else {
        return api_error(StatusCode::UNAUTHORIZED, "missing or expired token");
    };
    let Some(digest) = headers
        .get("x-file-sha256")
        .and_then(|value| value.to_str().ok())
        .map(|s| s.trim().to_string())
    else {
        return api_error(StatusCode::BAD_REQUEST, "missing X-File-SHA256 header");
    };
    let content_length = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok());
    match state
        .receive_file(&id, &device_id, index, &digest, content_length, body)
        .await
    {
        Ok(response) => Json(response).into_response(),
        Err((status, message)) => api_error(status, message),
    }
}

async fn cancel_session(
    State(state): State<Arc<ReceiverState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    if !local_peer(&peer) {
        return api_error(StatusCode::FORBIDDEN, "local network peers only");
    }
    let Some(device_id) = state.authorize(&headers) else {
        return api_error(StatusCode::UNAUTHORIZED, "missing or expired token");
    };
    match state.cancel(&id, Some(&device_id)) {
        Ok(()) => Json(serde_json::json!({"ok": true})).into_response(),
        Err(message) => api_error(StatusCode::CONFLICT, message),
    }
}

/// A running receiver server.
///
/// A device can be reachable on several addresses at once (a LAN address and a
/// Tailscale address), so the server keeps one listener per interface and one
/// shared `ReceiverState`. Sessions, pairing codes and the transfer history are
/// therefore identical no matter which path a sender used.
pub struct RunningServer {
    pub state: Arc<ReceiverState>,
    /// Primary address, shown in the UI and used for the advertised port.
    pub local_addr: SocketAddr,
    listeners: Mutex<Vec<Listener>>,
    tls: axum_server::tls_rustls::RustlsConfig,
}

struct Listener {
    addr: SocketAddr,
    handle: axum_server::Handle,
}

impl RunningServer {
    /// Every address that currently accepts a listener, primary first.
    pub fn addrs(&self) -> Vec<SocketAddr> {
        let guard = discovery::lock(&self.listeners);
        guard.iter().map(|listener| listener.addr).collect()
    }

    pub fn summaries(&self) -> Vec<String> {
        self.addrs()
            .iter()
            .map(|addr| format!("https://{addr}"))
            .collect()
    }

    /// Start an additional listener on `ip`, for example after Wi-Fi reconnects
    /// with a different address. Returns the bound address; binding twice on the
    /// same address is a no-op.
    pub fn listen_on(&self, ip: IpAddr, port: u16) -> Result<SocketAddr> {
        let port = if port == 0 {
            self.local_addr.port()
        } else {
            port
        };
        {
            let guard = discovery::lock(&self.listeners);
            if let Some(existing) = guard.iter().find(|listener| listener.addr.ip() == ip) {
                return Ok(existing.addr);
            }
        }
        let listener = std::net::TcpListener::bind(SocketAddr::new(ip, port)).map_err(|e| {
            Error::network(format!("cannot bind HTTPS listener on {ip}:{port}: {e}"))
        })?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        let handle = axum_server::Handle::new();
        let app = router(self.state.clone());
        let server =
            axum_server::from_tcp_rustls(listener, self.tls.clone()).handle(handle.clone());
        tokio::spawn(async move {
            if let Err(err) = server
                .serve(app.into_make_service_with_connect_info::<SocketAddr>())
                .await
            {
                tracing::error!(error = %err, addr = %addr, "receiver server stopped");
            }
        });
        tracing::info!(addr = %addr, "receiver HTTPS server listening");
        discovery::lock(&self.listeners).push(Listener { addr, handle });
        Ok(addr)
    }

    /// Stop accepting connections on `ip` (the network went away).
    pub fn stop_listening_on(&self, ip: IpAddr) -> bool {
        let mut guard = discovery::lock(&self.listeners);
        let before = guard.len();
        guard.retain(|listener| {
            if listener.addr.ip() != ip {
                return true;
            }
            listener
                .handle
                .graceful_shutdown(Some(Duration::from_millis(500)));
            false
        });
        before != guard.len()
    }

    pub fn shutdown(&self) {
        let guard = discovery::lock(&self.listeners);
        for listener in guard.iter() {
            listener
                .handle
                .graceful_shutdown(Some(Duration::from_secs(1)));
        }
    }
}

/// Bind and start the HTTPS server. The listener is bound synchronously so port
/// conflicts are reported to the caller instead of failing in the background.
pub fn start_server(
    device_id: String,
    device_name: String,
    identity: TlsIdentity,
    bind_ip: IpAddr,
    port: u16,
    config: Config,
) -> Result<RunningServer> {
    start_server_with_history(
        device_id,
        device_name,
        identity,
        bind_ip,
        port,
        config,
        storage::history_path(),
    )
}

pub fn start_server_with_history(
    device_id: String,
    device_name: String,
    identity: TlsIdentity,
    bind_ip: IpAddr,
    port: u16,
    config: Config,
    history_path: PathBuf,
) -> Result<RunningServer> {
    start_server_multi(
        device_id,
        device_name,
        identity,
        vec![bind_ip],
        port,
        config,
        history_path,
    )
}

/// Bind every address in `bind_ips`. The first address is required; additional
/// addresses are best effort, so a machine without an active Tailscale interface
/// still starts normally.
pub fn start_server_multi(
    device_id: String,
    device_name: String,
    identity: TlsIdentity,
    bind_ips: Vec<IpAddr>,
    port: u16,
    config: Config,
    history_path: PathBuf,
) -> Result<RunningServer> {
    let mut listeners = Vec::new();
    for (index, ip) in bind_ips.iter().enumerate() {
        match std::net::TcpListener::bind(SocketAddr::new(*ip, port)) {
            Ok(listener) => {
                listener.set_nonblocking(true)?;
                listeners.push(listener);
            }
            Err(err) if index == 0 => {
                return Err(Error::network(format!(
                    "cannot bind HTTPS listener on {ip}:{port}: {err}"
                )));
            }
            Err(err) => {
                tracing::warn!(ip = %ip, error = %err, "extra listener not started");
            }
        }
    }
    let local_addr = listeners[0].local_addr()?;
    let state = ReceiverState::with_history(
        device_id,
        device_name,
        identity.fingerprint.clone(),
        local_addr,
        config,
        history_path,
    )?;
    let tls = server_config(&identity)?;
    let tls_config = axum_server::tls_rustls::RustlsConfig::from_config(tls);
    let current = RunningServer {
        state: state.clone(),
        local_addr,
        listeners: Mutex::new(Vec::new()),
        tls: tls_config,
    };
    for listener in listeners {
        let addr = listener.local_addr()?;
        let handle = axum_server::Handle::new();
        let app = router(state.clone());
        let server =
            axum_server::from_tcp_rustls(listener, current.tls.clone()).handle(handle.clone());
        tokio::spawn(async move {
            if let Err(err) = server
                .serve(app.into_make_service_with_connect_info::<SocketAddr>())
                .await
            {
                tracing::error!(error = %err, addr = %addr, "receiver server stopped");
            }
        });
        tracing::info!(addr = %addr, "receiver HTTPS server listening");
        discovery::lock(&current.listeners).push(Listener { addr, handle });
    }
    Ok(current)
}
