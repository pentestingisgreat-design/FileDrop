//! End-to-end loopback tests for the authenticated HTTPS transfer path.
//! All files live in temporary directories; real user Downloads are untouched.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};

use filedrop::config::Config;
use filedrop::network::client::{TransferClient, UploadContext};
use filedrop::network::server::{start_server_with_history, ReceiverState, RunningServer};
use filedrop::network::tls::load_or_create_identity;
use filedrop::transfer::{new_handle, prepare_send, send_prepared, FileEntry, SendStatus};

struct Harness {
    _root: tempfile::TempDir,
    server: RunningServer,
    client: TransferClient,
    token: String,
    receive_dir: PathBuf,
    send_dir: PathBuf,
    history_path: PathBuf,
}

fn config_for(receive: &Path, attempts: u32) -> Config {
    Config {
        receive_dir: receive.to_path_buf(),
        downloads_dir: receive.join("Downloads"),
        listen_port: 0,
        max_concurrent_incoming: 8,
        auth_attempts_per_minute: attempts,
        ..Config::default()
    }
}

async fn harness(attempts: u32) -> Harness {
    let root = tempfile::tempdir().unwrap();
    let receive_dir = root.path().join("receive");
    let send_dir = root.path().join("send");
    let identity_dir = root.path().join("identity");
    let history_path = root.path().join("history.jsonl");
    fs::create_dir_all(&receive_dir).unwrap();
    fs::create_dir_all(&send_dir).unwrap();
    fs::create_dir_all(&identity_dir).unwrap();
    let identity = load_or_create_identity(&identity_dir).unwrap();
    let config = config_for(&receive_dir, attempts);
    let server = start_server_with_history(
        "device-b".into(),
        "receiver-test".into(),
        identity,
        "127.0.0.1".parse().unwrap(),
        0,
        config,
        history_path.clone(),
    )
    .unwrap();
    let client = TransferClient::new(server.local_addr, &server.state.fingerprint).unwrap();
    let code = server.state.pairing_code();
    let token = client
        .pair(&code, "device-a", "sender-test")
        .await
        .unwrap()
        .token;
    Harness {
        _root: root,
        server,
        client,
        token,
        receive_dir,
        send_dir,
        history_path,
    }
}

impl Harness {
    fn write_source(&self, name: &str, contents: &[u8]) -> PathBuf {
        let path = self.send_dir.join(name);
        fs::write(&path, contents).unwrap();
        path
    }

    async fn approve_pending(&self) -> String {
        for _ in 0..100 {
            let pending: Vec<_> = self
                .server
                .state
                .sessions_snapshot()
                .into_iter()
                .filter(|s| s.status == filedrop::network::server::SessionStatus::Pending)
                .collect();
            if let Some(session) = pending.first() {
                self.server.state.approve(&session.id).unwrap();
                return session.id.clone();
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("no pending session appeared");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pairing_is_required_for_transfers() {
    let h = harness(5).await;
    let source = h.write_source("secret.txt", b"hello");
    let prepared = prepare_send(&[source], "sender-test").unwrap();
    // Without a valid token, creating a session fails at the HTTP layer.
    let client = TransferClient::new(h.server.local_addr, &h.server.state.fingerprint).unwrap();
    let err = client
        .create_session("invalid-token", "s", prepared.manifest.files)
        .await
        .unwrap_err();
    assert!(matches!(err, filedrop::error::Error::Security(_)));
    h.server.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn wrong_pairing_code_is_rejected_and_rate_limited() {
    let h = harness(2).await;
    let client = TransferClient::new(h.server.local_addr, &h.server.state.fingerprint).unwrap();
    for _ in 0..2 {
        assert!(client.pair("AAAAAA", "device-x", "x").await.is_err());
    }
    let code = h.server.state.pairing_code();
    let err = client.pair(&code, "device-x", "x").await.unwrap_err();
    assert!(err.to_string().contains("too many"), "{err}");
    h.server.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn transfer_requires_receiver_approval() {
    let h = harness(5).await;
    let source = h.write_source("hello.txt", b"hello world");
    let prepared = prepare_send(&[source], "sender-test").unwrap();
    let created = h
        .client
        .create_session(&h.token, "sender-test", prepared.manifest.files.clone())
        .await
        .unwrap();
    assert_eq!(created.status, "pending");
    let progress = new_handle("receiver");
    let cancel = Arc::new(AtomicBool::new(false));
    let file = &prepared.manifest.files[0];
    let err = h
        .client
        .upload_file(
            &h.token,
            &created.session_id,
            0,
            &prepared.origins[0],
            file.size,
            &file.sha256,
            UploadContext {
                progress,
                total_bytes: prepared.manifest.total_bytes,
                completed_bytes: 0,
                started: Instant::now(),
                cancel,
            },
        )
        .await
        .unwrap_err();
    assert!(err.to_string().contains("approved"), "{err}");
    assert!(!h.receive_dir.join("hello.txt").exists());
    h.server.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn complete_transfer_verifies_and_places_file() {
    let h = harness(5).await;
    let contents = b"FileDrop integration test payload";
    let source = h.write_source("payload.bin", contents);
    let prepared = prepare_send(&[source], "sender-test").unwrap();
    let progress = new_handle("receiver");
    let cancel = Arc::new(AtomicBool::new(false));
    let sender = send_prepared(&h.client, &h.token, &prepared, progress.clone(), cancel);
    let approver = async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        h.approve_pending().await;
    };
    let (outcome, _) = tokio::join!(sender, approver);
    assert_eq!(outcome.status, SendStatus::Completed, "{}", outcome.message);
    let received = h.receive_dir.join("payload.bin");
    assert_eq!(fs::read(&received).unwrap(), contents);
    let views = h.server.state.sessions_snapshot();
    assert_eq!(
        views[0].status,
        filedrop::network::server::SessionStatus::Completed
    );
    assert!(h.history_path.exists());
    let history = fs::read_to_string(&h.history_path).unwrap();
    assert!(history.contains("\"received\""));
    let p = progress.lock().unwrap();
    assert!(p.finished);
    assert!((p.fraction() - 1.0).abs() < f64::EPSILON);
    h.server.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn integrity_failure_leaves_no_file() {
    let h = harness(5).await;
    let source = h.write_source("tampered.txt", b"actual contents");
    let mut prepared = prepare_send(&[source], "sender-test").unwrap();
    // Declare a digest that does not match the bytes that will be sent.
    prepared.manifest.files[0].sha256 = "0".repeat(64);
    let created = h
        .client
        .create_session(&h.token, "sender-test", prepared.manifest.files.clone())
        .await
        .unwrap();
    h.server.state.approve(&created.session_id).unwrap();
    let file = &prepared.manifest.files[0];
    let err = h
        .client
        .upload_file(
            &h.token,
            &created.session_id,
            0,
            &prepared.origins[0],
            file.size,
            &file.sha256,
            UploadContext {
                progress: new_handle("receiver"),
                total_bytes: prepared.manifest.total_bytes,
                completed_bytes: 0,
                started: Instant::now(),
                cancel: Arc::new(AtomicBool::new(false)),
            },
        )
        .await
        .unwrap_err();
    assert!(err.to_string().contains("SHA-256"), "{err}");
    assert!(!h.receive_dir.join("tampered.txt").exists());
    tokio::time::sleep(Duration::from_millis(50)).await;
    let views = h.server.state.sessions_snapshot();
    assert_eq!(
        views[0].status,
        filedrop::network::server::SessionStatus::Failed
    );
    h.server.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn path_traversal_is_rejected() {
    let h = harness(5).await;
    let digest = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824".to_string();
    let files = vec![FileEntry {
        path: "../../etc/escape".into(),
        size: 5,
        sha256: digest,
    }];
    let err = h
        .client
        .create_session(&h.token, "sender-test", files)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("unsafe path"), "{err}");
    h.server.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn collisions_do_not_overwrite_existing_files() {
    let h = harness(5).await;
    let source = h.write_source("duplicate.txt", b"version one");
    let prepared = prepare_send(&[source], "sender-test").unwrap();
    let progress = new_handle("receiver");
    let cancel = Arc::new(AtomicBool::new(false));
    let sender = send_prepared(&h.client, &h.token, &prepared, progress, cancel);
    let approver = async {
        tokio::time::sleep(Duration::from_millis(80)).await;
        h.approve_pending().await;
    };
    let (outcome, _) = tokio::join!(sender, approver);
    assert_eq!(outcome.status, SendStatus::Completed, "{}", outcome.message);
    assert_eq!(
        fs::read(h.receive_dir.join("duplicate.txt")).unwrap(),
        b"version one"
    );

    // Send the same name again with different contents.
    let source2 = h.write_source("duplicate.txt", b"version two");
    let prepared2 = prepare_send(&[source2], "sender-test").unwrap();
    let sender2 = send_prepared(
        &h.client,
        &h.token,
        &prepared2,
        new_handle("receiver"),
        Arc::new(AtomicBool::new(false)),
    );
    let approver2 = async {
        tokio::time::sleep(Duration::from_millis(80)).await;
        h.approve_pending().await;
    };
    let (outcome2, _) = tokio::join!(sender2, approver2);
    assert_eq!(
        outcome2.status,
        SendStatus::Completed,
        "{}",
        outcome2.message
    );
    assert_eq!(
        fs::read(h.receive_dir.join("duplicate.txt")).unwrap(),
        b"version one"
    );
    assert_eq!(
        fs::read(h.receive_dir.join("duplicate (1).txt")).unwrap(),
        b"version two"
    );
    h.server.shutdown();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancellation_mid_transfer_is_recorded() {
    let h = harness(5).await;
    let source = h.write_source("big.bin", &vec![7u8; 2 * 1024 * 1024]);
    let prepared = prepare_send(&[source], "sender-test").unwrap();
    let created = h
        .client
        .create_session(&h.token, "sender-test", prepared.manifest.files.clone())
        .await
        .unwrap();
    h.server.state.approve(&created.session_id).unwrap();
    h.server.state.cancel(&created.session_id, None).unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    let views = h.server.state.sessions_snapshot();
    assert_eq!(
        views[0].status,
        filedrop::network::server::SessionStatus::Cancelled
    );
    assert!(!h.receive_dir.join("big.bin").exists());
    h.server.shutdown();
}

#[allow(dead_code)]
fn _state_is_send(_: Arc<ReceiverState>) {}

/// The receiver keeps a listener per usable address; the network monitor uses
/// this to follow Wi-Fi/Ethernet changes without dropping sessions.
#[tokio::test]
async fn listeners_can_be_added_and_removed_at_runtime() {
    let h = harness(10).await;
    let primary = h.server.local_addr;

    // Already-bound addresses are a no-op, not an error or a second listener.
    assert_eq!(h.server.listen_on(primary.ip(), 0).unwrap(), primary);
    assert_eq!(h.server.addrs(), vec![primary]);

    // Removing an address that was never bound changes nothing.
    let absent: std::net::IpAddr = "203.0.113.9".parse().unwrap();
    assert!(!h.server.stop_listening_on(absent));
    assert_eq!(h.server.addrs(), vec![primary]);

    assert!(h.server.summaries()[0].starts_with("https://"));
}
