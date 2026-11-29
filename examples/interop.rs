//! Automated interoperability harness for the real FileDrop Linux network stack.
//!
//! This is not a second implementation: `receive` runs the production receiver
//! and auto-approves sessions, while `send` uses the production client and send
//! orchestrator. It exists so Android/desktop interop can be exercised without
//! driving the TUI, and is also useful for headless acceptance tests.
//!
//! Usage:
//!   cargo run --release --example interop -- receive --port 45998 --dir /tmp/filedrop-rx
//!   cargo run --release --example interop -- send --addr 192.168.1.20:45998 \
//!       --fingerprint <64-hex> --code ABC234 --file ./photo.jpg

use std::fs;
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};

use filedrop::config::Config;
use filedrop::network::client::TransferClient;
use filedrop::network::server::{start_server, SessionStatus};
use filedrop::network::tls::load_or_create_identity;
use filedrop::transfer::{new_handle, prepare_send, send_prepared, SendStatus};

fn usage() -> ! {
    eprintln!(
        "usage:\n  interop receive --port PORT --dir DIR [--name NAME]\n  interop send --addr IP:PORT --fingerprint HEX --code CODE --sender NAME --file PATH... [--identity DIR]"
    );
    std::process::exit(2);
}

fn value(args: &[String], key: &str) -> Option<String> {
    args.iter()
        .position(|a| a == key)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn values(args: &[String], key: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == key {
            if let Some(v) = args.get(i + 1) {
                out.push(v.clone());
            }
            i += 2;
        } else {
            i += 1;
        }
    }
    out
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("receive") => receive(&args).await,
        Some("send") => send(&args).await,
        _ => usage(),
    }
}

async fn receive(args: &[String]) {
    let port: u16 = value(args, "--port")
        .and_then(|v| v.parse().ok())
        .unwrap_or(45998);
    let dir = PathBuf::from(value(args, "--dir").unwrap_or_else(|| "/tmp/filedrop-rx".into()));
    let name = value(args, "--name").unwrap_or_else(|| "Linux test receiver".into());
    fs::create_dir_all(&dir).expect("create receive directory");
    let identity_dir = dir.join(".identity");
    fs::create_dir_all(&identity_dir).expect("create identity directory");
    let identity = load_or_create_identity(&identity_dir).expect("identity");
    let config = Config {
        receive_dir: dir.clone(),
        downloads_dir: dir.join("Downloads"),
        listen_port: port,
        ..Config::default()
    };
    let server = start_server(
        format!("linux-{}", std::process::id()),
        name,
        identity,
        Ipv4Addr::UNSPECIFIED.into(),
        port,
        config,
    )
    .expect("start receiver");
    let addr = server.local_addr;
    println!(
        "RECEIVER_READY {}",
        serde_json::json!({
            "addr": addr.to_string(),
            "port": addr.port(),
            "fingerprint": server.state.fingerprint,
            "code": server.state.pairing_code(),
            "receive_dir": dir,
        })
    );
    let deadline = Instant::now() + Duration::from_secs(600);
    loop {
        for session in server.state.sessions_snapshot() {
            if session.status == SessionStatus::Pending {
                if let Err(err) = server.state.approve(&session.id) {
                    eprintln!("approve failed: {err}");
                } else {
                    println!("APPROVED {} from {}", session.id, session.sender);
                }
            }
        }
        let terminal: Vec<_> = server
            .state
            .sessions_snapshot()
            .into_iter()
            .filter(|s| s.status.is_terminal())
            .collect();
        if let Some(done) = terminal.first() {
            println!(
                "RESULT {}",
                serde_json::json!({
                    "status": done.status.as_str(),
                    "sender": done.sender,
                    "files_done": done.files_done,
                    "files_total": done.files_total,
                    "bytes": done.received_bytes,
                    "error": done.error,
                })
            );
            server.shutdown();
            std::process::exit(if done.status == SessionStatus::Completed {
                0
            } else {
                1
            });
        }
        if Instant::now() >= deadline {
            eprintln!("timed out waiting for a transfer");
            server.shutdown();
            std::process::exit(1);
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

async fn send(args: &[String]) {
    let addr: std::net::SocketAddr = value(args, "--addr")
        .unwrap_or_else(|| usage())
        .parse()
        .expect("addr");
    let fingerprint = value(args, "--fingerprint").unwrap_or_else(|| usage());
    let code = value(args, "--code").unwrap_or_else(|| usage());
    let sender = value(args, "--sender").unwrap_or_else(|| "Linux test sender".into());
    let files: Vec<PathBuf> = values(args, "--file")
        .into_iter()
        .map(PathBuf::from)
        .collect();
    if files.is_empty() {
        usage();
    }
    let identity_dir = PathBuf::from(
        value(args, "--identity").unwrap_or_else(|| "/tmp/filedrop-interop-identity".into()),
    );
    fs::create_dir_all(&identity_dir).expect("identity dir");
    let _identity = load_or_create_identity(&identity_dir).expect("identity");
    let client = TransferClient::new(addr, &fingerprint).expect("pinned client");
    let paired = client
        .pair(&code, &format!("linux-{}", std::process::id()), &sender)
        .await
        .expect("pair");
    println!("PAIRED token_len={}", paired.token.len());
    let prepared = prepare_send(&files, &sender).expect("prepare files");
    let progress = new_handle(sender.clone());
    let printer = progress.clone();
    let watcher = tokio::spawn(async move {
        loop {
            let snapshot = {
                let p = printer.lock().unwrap_or_else(|e| e.into_inner());
                (
                    p.phase.clone(),
                    p.current_file.clone(),
                    p.bytes,
                    p.total_bytes,
                    p.finished,
                )
            };
            println!(
                "PROGRESS {} {} {}/{} finished={}",
                snapshot.0, snapshot.1, snapshot.2, snapshot.3, snapshot.4
            );
            if snapshot.4 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
    });
    let outcome = send_prepared(
        &client,
        &paired.token,
        &prepared,
        progress,
        Arc::new(AtomicBool::new(false)),
    )
    .await;
    watcher.abort();
    println!("RESULT {} {}", outcome.status.label(), outcome.message);
    if outcome.status != SendStatus::Completed {
        std::process::exit(1);
    }
}
