//! HTTPS sender client with certificate fingerprint pinning.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::http::{header, Method, Request, StatusCode};
use bytes::Bytes;
use futures_util::stream::{self, StreamExt};
use http_body_util::combinators::UnsyncBoxBody;
use http_body_util::{BodyExt, Full, StreamBody};
use hyper::body::Frame;
use hyper_util::client::legacy::Client;
use hyper_util::rt::TokioExecutor;
use serde::de::DeserializeOwned;
use serde::Serialize;
use tokio::io::AsyncReadExt;

use crate::error::{Error, Result};
use crate::network::protocol::{
    CreateSessionRequest, CreateSessionResponse, ErrorResponse, PairRequest, PairResponse,
    SessionStatusResponse,
};
use crate::network::tls::pinned_client_config;
use crate::security::paths::is_local_ip;
use crate::transfer::{FileEntry, ProgressHandle};

type HttpClient =
    Client<hyper_rustls::HttpsConnector<hyper_util::client::legacy::connect::HttpConnector>, Body>;

type Body = UnsyncBoxBody<Bytes, std::io::Error>;

const CONTROL_TIMEOUT: Duration = Duration::from_secs(30);
const CHUNK_SIZE: usize = 128 * 1024;

/// Progress inputs for a streamed upload.
pub struct UploadContext {
    pub progress: ProgressHandle,
    pub total_bytes: u64,
    pub completed_bytes: u64,
    pub started: Instant,
    pub cancel: Arc<AtomicBool>,
}

impl UploadContext {
    fn publish(&self, file_name: &str, sent_in_file: u64) {
        let overall = self.completed_bytes.saturating_add(sent_in_file);
        let elapsed = self.started.elapsed().as_secs_f64().max(0.001);
        let speed = overall as f64 / elapsed;
        let remaining = self.total_bytes.saturating_sub(overall);
        let eta = if speed > 1.0 && remaining > 0 {
            Some((remaining as f64 / speed).round() as u64)
        } else if remaining == 0 {
            Some(0)
        } else {
            None
        };
        let mut progress = self
            .progress
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        progress.phase = "transferring".to_string();
        progress.current_file = file_name.to_string();
        progress.bytes = overall;
        progress.total_bytes = self.total_bytes;
        progress.speed_bps = speed;
        progress.eta_secs = eta;
    }
}

pub struct TransferClient {
    addr: SocketAddr,
    base: String,
    fingerprint: String,
    client: HttpClient,
}

impl std::fmt::Debug for TransferClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TransferClient")
            .field("addr", &self.addr)
            .field("fingerprint", &self.fingerprint)
            .finish()
    }
}

impl TransferClient {
    pub fn new(addr: SocketAddr, fingerprint: &str) -> Result<Self> {
        if !is_local_ip(addr.ip()) {
            return Err(Error::security(
                "refusing to connect to a non-local address",
            ));
        }
        let tls = pinned_client_config(fingerprint)?;
        let connector = hyper_rustls::HttpsConnectorBuilder::new()
            .with_tls_config(tls)
            .https_only()
            .enable_http1()
            .build();
        let client = Client::builder(TokioExecutor::new()).build(connector);
        Ok(Self {
            addr,
            base: format!("https://{addr}"),
            fingerprint: fingerprint.to_ascii_lowercase(),
            client,
        })
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn fingerprint(&self) -> &str {
        &self.fingerprint
    }

    pub async fn pair(
        &self,
        code: &str,
        device_id: &str,
        device_name: &str,
    ) -> Result<PairResponse> {
        let payload = PairRequest {
            code: code.to_string(),
            device_id: device_id.to_string(),
            device_name: device_name.to_string(),
        };
        self.json_request(Method::POST, "/api/pair", None, &payload)
            .await
    }

    pub async fn create_session(
        &self,
        token: &str,
        sender: &str,
        files: Vec<FileEntry>,
    ) -> Result<CreateSessionResponse> {
        let payload = CreateSessionRequest {
            sender: sender.to_string(),
            files,
        };
        self.json_request(Method::POST, "/api/session", Some(token), &payload)
            .await
    }

    pub async fn session_status(
        &self,
        token: &str,
        session_id: &str,
    ) -> Result<SessionStatusResponse> {
        self.request_json::<SessionStatusResponse>(
            Method::GET,
            &format!("/api/session/{session_id}"),
            Some(token),
            None,
        )
        .await
    }

    pub async fn cancel(&self, token: &str, session_id: &str) -> Result<()> {
        let body = full_body(Bytes::from_static(b"{}"));
        let (status, _) = self
            .send(
                Method::POST,
                &format!("/api/session/{session_id}/cancel"),
                Some(token),
                Vec::new(),
                body,
                CONTROL_TIMEOUT,
            )
            .await?;
        if status.is_success() {
            Ok(())
        } else {
            Err(Error::network(format!(
                "server refused cancellation (HTTP {status})"
            )))
        }
    }

    /// Stream one file. The body is generated incrementally with progress
    /// updates; cancellation aborts the request.
    #[allow(clippy::too_many_arguments)]
    pub async fn upload_file(
        &self,
        token: &str,
        session_id: &str,
        index: usize,
        path: &Path,
        size: u64,
        sha256: &str,
        context: UploadContext,
    ) -> Result<()> {
        let file = tokio::fs::File::open(path)
            .await
            .map_err(|e| Error::transfer(format!("cannot open '{}': {e}", path.display())))?;
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "file".to_string());

        struct StreamState {
            file: tokio::fs::File,
            sent: u64,
            size: u64,
            name: String,
            context: UploadContext,
        }
        let state = StreamState {
            file,
            sent: 0,
            size,
            name: file_name,
            context,
        };
        let stream = stream::unfold(state, |mut st| async move {
            if st.context.cancel.load(Ordering::SeqCst) {
                return Some((
                    Err(std::io::Error::new(
                        std::io::ErrorKind::Interrupted,
                        "transfer cancelled",
                    )),
                    st,
                ));
            }
            if st.sent >= st.size {
                return None;
            }
            let mut buffer = vec![0u8; CHUNK_SIZE];
            match st.file.read(&mut buffer).await {
                Ok(0) => Some((
                    Err(std::io::Error::new(
                        std::io::ErrorKind::UnexpectedEof,
                        "file ended before declared size",
                    )),
                    st,
                )),
                Ok(read) => {
                    st.sent += read as u64;
                    st.context.publish(&st.name, st.sent);
                    buffer.truncate(read);
                    Some((Ok(Bytes::from(buffer)), st))
                }
                Err(err) => Some((Err(err), st)),
            }
        });
        let body: Body = StreamBody::new(stream.map(|item| item.map(Frame::data))).boxed_unsync();
        let headers = vec![
            ("X-File-Sha256".to_string(), sha256.to_string()),
            (
                header::CONTENT_TYPE.as_str().to_string(),
                "application/octet-stream".to_string(),
            ),
            (
                header::CONTENT_LENGTH.as_str().to_string(),
                size.to_string(),
            ),
        ];
        let (status, bytes) = self
            .send(
                Method::PUT,
                &format!("/api/session/{session_id}/file/{index}"),
                Some(token),
                headers,
                body,
                Duration::from_secs(24 * 3600),
            )
            .await?;
        if !status.is_success() {
            return Err(server_error(status, &bytes));
        }
        let response: crate::network::protocol::UploadResponse = serde_json::from_slice(&bytes)
            .map_err(|e| Error::network(format!("invalid upload response: {e}")))?;
        if !response.ok {
            return Err(Error::transfer("receiver rejected the uploaded file"));
        }
        Ok(())
    }

    async fn json_request<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        payload: &impl Serialize,
    ) -> Result<T> {
        let bytes = serde_json::to_vec(payload)?;
        self.request_json(method, path, token, Some(Bytes::from(bytes)))
            .await
    }

    async fn request_json<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        payload: Option<Bytes>,
    ) -> Result<T> {
        let has_payload = payload.is_some();
        let body = payload.map(full_body).unwrap_or_else(empty_body);
        let headers = if has_payload {
            vec![(
                header::CONTENT_TYPE.as_str().to_string(),
                "application/json".to_string(),
            )]
        } else {
            Vec::new()
        };
        let (status, bytes) = self
            .send(method, path, token, headers, body, CONTROL_TIMEOUT)
            .await?;
        if !status.is_success() {
            return Err(server_error(status, &bytes));
        }
        serde_json::from_slice(&bytes)
            .map_err(|e| Error::network(format!("invalid server response: {e}")))
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        extra_headers: Vec<(String, String)>,
        body: Body,
        timeout: Duration,
    ) -> Result<(StatusCode, Bytes)> {
        let uri = format!("{}{}", self.base, path)
            .parse::<axum::http::Uri>()
            .map_err(|e| Error::network(format!("invalid request URI: {e}")))?;
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(token) = token {
            builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        for (name, value) in extra_headers {
            builder = builder.header(name, value);
        }
        let request = builder
            .body(body)
            .map_err(|e| Error::network(format!("could not build request: {e}")))?;
        let response = tokio::time::timeout(timeout, self.client.request(request))
            .await
            .map_err(|_| {
                Error::network(format!(
                    "no response from {} within {} s — the address may be unreachable, the receiver offline, or a firewall is dropping the connection",
                    self.addr,
                    timeout.as_secs().max(1)
                ))
            })?
            .map_err(|e| Error::network(describe_connect_error(self.addr, &e)))?;
        let status = response.status();
        let bytes = response
            .into_body()
            .collect()
            .await
            .map_err(|e| Error::network(format!("could not read response: {e}")))?
            .to_bytes();
        Ok((status, bytes))
    }
}

/// Turn a low-level connection failure into something a person can act on.
/// The generic "connection failed" text hides the difference between a closed
/// port, a dropped firewall packet and an unreachable subnet.
fn describe_connect_error(addr: SocketAddr, err: &hyper_util::client::legacy::Error) -> String {
    match io_kind(err) {
        Some(std::io::ErrorKind::ConnectionRefused) => format!(
            "{addr} refused the connection — nothing is listening on that address (receiver offline, wrong interface or port, or blocked by Windows Firewall)"
        ),
        Some(std::io::ErrorKind::TimedOut) => format!(
            "{addr} did not answer — the device is unreachable; check that both machines share this network and that the receiver is listening on that interface"
        ),
        Some(std::io::ErrorKind::HostUnreachable) | Some(std::io::ErrorKind::NetworkUnreachable) => {
            format!(
                "{addr} is not routable from this machine — check the subnet, VPN or network selection"
            )
        }
        _ => format!("connection to {addr} failed: {err}"),
    }
}

fn io_kind(err: &hyper_util::client::legacy::Error) -> Option<std::io::ErrorKind> {
    let mut source: Option<&(dyn std::error::Error + 'static)> = Some(err);
    while let Some(error) = source {
        if let Some(io) = error.downcast_ref::<std::io::Error>() {
            return Some(io.kind());
        }
        source = error.source();
    }
    None
}

fn empty_body() -> Body {
    Full::new(Bytes::new())
        .map_err(|never| match never {})
        .boxed_unsync()
}

fn full_body(bytes: Bytes) -> Body {
    Full::new(bytes)
        .map_err(|never| match never {})
        .boxed_unsync()
}

fn server_error(status: StatusCode, body: &[u8]) -> Error {
    let message = serde_json::from_slice::<ErrorResponse>(body)
        .map(|response| response.error)
        .unwrap_or_else(|_| String::from_utf8_lossy(body).trim().to_string());
    let message = if message.is_empty() {
        format!("server returned HTTP {status}")
    } else {
        format!("{message} (HTTP {status})")
    };
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Error::Security(message),
        StatusCode::TOO_MANY_REQUESTS => Error::Transfer(message),
        _ => Error::Transfer(message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_public_peers() {
        assert!(TransferClient::new("8.8.8.8:45998".parse().unwrap(), &"a".repeat(64)).is_err());
    }

    #[test]
    fn rejects_bad_fingerprint() {
        assert!(
            TransferClient::new("127.0.0.1:45998".parse().unwrap(), "not-a-fingerprint").is_err()
        );
    }

    #[test]
    fn accepts_local_peers_with_valid_fingerprint() {
        assert!(TransferClient::new("127.0.0.1:45998".parse().unwrap(), &"a".repeat(64)).is_ok());
        assert!(TransferClient::new("192.168.1.4:45998".parse().unwrap(), &"b".repeat(64)).is_ok());
    }
}
