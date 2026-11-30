//! End-to-end transfer over a real Tailscale interface address.
//!
//! The test is skipped (not failed) on machines without an active tailnet, so it
//! is safe in CI. When a tailnet is present it proves the whole path a remote
//! peer would use: binding the listener to the tailnet address, pinning the
//! certificate, pairing, approval, integrity verification and placement.

use std::fs;
use std::net::IpAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use filedrop::config::Config;
use filedrop::network::client::TransferClient;
use filedrop::network::server::{start_server_multi, SessionStatus};
use filedrop::network::tls::load_or_create_identity;
use filedrop::transfer::{new_handle, prepare_send, send_prepared, SendStatus};

fn tailnet_ipv4() -> Option<IpAddr> {
    filedrop::network::tailscale::local_tailnet_ips()
        .into_iter()
        .find(IpAddr::is_ipv4)
}

fn config_for(receive: &Path) -> Config {
    Config {
        receive_dir: receive.to_path_buf(),
        downloads_dir: receive.join("Downloads"),
        listen_port: 0,
        ..Config::default()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn transfer_over_the_tailnet_address() {
    let Some(ip) = tailnet_ipv4() else {
        eprintln!("skipping: no Tailscale IPv4 address on this machine");
        return;
    };

    let root = tempfile::tempdir().unwrap();
    let receive_dir = root.path().join("receive");
    let send_dir = root.path().join("send");
    let identity_dir = root.path().join("identity");
    for dir in [&receive_dir, &send_dir, &identity_dir] {
        fs::create_dir_all(dir).unwrap();
    }
    let identity = load_or_create_identity(&identity_dir).unwrap();
    let server = start_server_multi(
        "device-tailnet".into(),
        "receiver-tailnet".into(),
        identity,
        vec![ip],
        0,
        config_for(&receive_dir),
        root.path().join("history.jsonl"),
    )
    .unwrap();

    let addr = server.local_addr;
    assert_eq!(addr.ip(), ip, "listener should sit on the tailnet address");
    assert!(server.addrs().contains(&addr));

    let client = TransferClient::new(addr, &server.state.fingerprint).unwrap();
    let code = server.state.pairing_code();
    let token = client
        .pair(&code, "device-sender", "sender-tailnet")
        .await
        .unwrap()
        .token;

    let payload = vec![7u8; 256 * 1024];
    let source = send_dir.join("tailnet-payload.bin");
    fs::write(&source, &payload).unwrap();
    let prepared = prepare_send(&[source], "sender-tailnet").unwrap();

    // The sender creates the session and waits for approval; the approver polls
    // the receiver state until that session appears.
    let sender = send_prepared(
        &client,
        &token,
        &prepared,
        new_handle("sender"),
        Arc::new(std::sync::atomic::AtomicBool::new(false)),
    );
    let approver = async {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(session) = server
                .state
                .sessions_snapshot()
                .into_iter()
                .find(|s| s.status == SessionStatus::Pending)
            {
                server.state.approve(&session.id).unwrap();
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    let (outcome, approved) = tokio::join!(sender, approver);
    assert!(approved, "receiver never saw a pending session");
    assert_eq!(outcome.status, SendStatus::Completed, "{}", outcome.message);

    let placed = receive_dir.join("tailnet-payload.bin");
    let received = fs::read(&placed).expect("received file should exist");
    assert_eq!(received, payload, "received bytes must match the source");
    assert!(server
        .state
        .sessions_snapshot()
        .iter()
        .any(|s| { s.status == SessionStatus::Completed && s.files_done == 1 }));

    server.shutdown();
}
