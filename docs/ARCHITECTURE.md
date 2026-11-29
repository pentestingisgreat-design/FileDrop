# Architecture

The Linux application is a single Rust binary with a library crate (`filedrop`)
that exposes the application modules and a thin `main.rs` CLI wrapper. Tests and
the interop harness exercise the library directly. The Android application is a
separate Kotlin/Compose project that implements the same wire protocol; see
[Cross-platform architecture](#cross-platform-architecture) below.

## Module map

```
src/
  main.rs              CLI argument parsing, --help/--version/--check-config
  lib.rs               Module exports
  app.rs               Controller: startup, screen state, input handling, event loop
  config.rs            TOML configuration, defaults, validation, save
  error.rs             Shared error and path-error types
  util.rs              Byte/speed/time formatting, hostname, tilde expansion
  screens/             UI state machines and file browser
    send.rs            Send steps, device selection, file browser, selection summary
    organizer.rs       Scan/plan/sort/confirm state
  ui/                  Ratatui rendering only
    mod.rs             Layout dispatch and small-terminal fallback
    widgets.rs         Header, footer, shared styles and layout helpers
    menu.rs send.rs receive.rs organizer.rs history.rs settings.rs about.rs help.rs
  network/
    mod.rs             Bind-address selection and re-exports
    discovery.rs       UDP broadcasting, responder, discovery board
    tls.rs             Identity generation, server config, pinned client verifier
    protocol.rs        JSON wire types and constants
    client.rs          Pinned HTTPS client, streaming uploads, progress
    server.rs          Axum receiver, approval/session state, file processing
  security/
    pairing.rs         Expiring pairing codes and bearer tokens
    ratelimit.rs       Per-address failed-attempt limiter
    paths.rs           Relative-path sanitization, local-IP checks, unique names
  storage/
    mod.rs             XDG paths, device ID, atomic writes, temp cleanup, moves
  transfer/
    manifest.rs        Recursive file collection, SHA-256, manifest validation
    sender.rs          Send orchestration (create, wait for approval, upload)
    progress.rs        Shared progress snapshot used by the TUI
    history.rs         JSONL transfer history
  organizer/
    categorize.rs      Extension → category
    scan.rs            Read-only Downloads scan
    plan.rs            Dry-run move plan with collision preview
    execute.rs         Collision-safe moves + journaling
    journal.rs         Append-only journal and undo
```

Rendering is deliberately separate from state and from network code. UI modules
never perform I/O; the controller performs state transitions.

## Runtime model

The TUI runs on the main thread. A two-worker Tokio runtime is stored in `App` and
hosts:

- the TLS receiver (Axum via `axum-server`),
- the discovery responder,
- the discovery scanner,
- pairing and sending tasks,
- `spawn_blocking` work for recursive manifest hashing.

Background tasks report completion through an unbounded Tokio channel
(`AppEvent`). The UI polls it every 80 ms, redraws, and reads shared progress
handles and receiver snapshots. No async task holds a `std::sync::MutexGuard`
across an `await`.

Receiver state uses short-lived standard mutexes for pairing, rate limiting,
sessions, history and final placement. Discovery has its own board mutex. This
keeps the TUI responsive without a complex actor layer.

## Receiver state machine

```
             approve (TUI)
  Pending ────────────────► Approved ──► Transferring
     │                         ▲              │
     │ reject (TUI)            └──────────────┘  (more files)
     ▼                                        │ all files verified
  Rejected                                    ▼
                                          Completed

  Pending / Approved / Transferring ──cancel──► Cancelled
  Approved / Transferring ──error/hash fail───► Failed
```

Every transition is guarded while holding the sessions mutex. Files cannot be
uploaded before `Approved`. Only one upload per session is active at a time.
Cancellation sets an `AtomicBool` observed by the streaming loop, removes the
temporary directory and, if the transfer is still open, records history exactly
once.

## Transfer protocol

All endpoints are HTTPS with a pinned certificate; every handler rejects non-local
addresses.

| Method | Path | Auth | Purpose |
|--------|------|------|---------|
| GET | `/api/info` | none | Device name, ID, port, fingerprint, version |
| POST | `/api/pair` | pairing code | Exchange a valid code for a bearer token |
| POST | `/api/session` | bearer token | Submit a manifest; returns `pending` |
| GET | `/api/session/{id}` | bearer token | Poll approval/status/progress |
| PUT | `/api/session/{id}/file/{index}` | bearer token + `X-File-SHA256` | Stream one file |
| POST | `/api/session/{id}/cancel` | bearer token | Abort a session |

The sender flow is:

1. discover a device (UDP) and pin its fingerprint,
2. pair with the short-lived code, receiving a token,
3. build the manifest locally (hashes all files),
4. create the session and poll until approved/rejected,
5. upload files sequentially with progress and cancellation,
6. record local history.

The receiver streams to `.filedrop-tmp/<session>/<index>.part`, verifies size and
SHA-256, then moves the file to a collision-free destination with a same-filesystem
rename (or create-new copy across filesystems).

## Persistence

| File | Format | Written by |
|------|--------|------------|
| `config.toml` | TOML | config load/save |
| `identity/cert.pem`, `identity/key.pem` | PEM | TLS identity generation |
| `device-id` | UUID text | first startup |
| `history.jsonl` | one JSON object per line | sender + receiver |
| `journal.jsonl` | one JSON object per line | organizer |

Appends are line-oriented; malformed lines are skipped on load. Configuration and
identity writes use a temporary sibling plus atomic rename. The journal is the
source of truth for undo; each move record has a batch ID and each undo record
references the move it restored.

## Security boundaries

- Path sanitization (`security::paths`) is the boundary for network-supplied
  names.
- TLS pinning (`network::tls::PinnedVerifier`) is the authentication boundary for
  the receiver certificate.
- Pairing + rate limiting (`security::pairing`, `security::ratelimit`) is the
  authorization boundary for a sender.
- Receiver approval is the human authorization boundary for each session.
- The organizer operates only on the configured Downloads tree and only on regular
  files; it cannot delete.

## Cross-platform architecture

The product deliberately has two native implementations rather than a shared
runtime. The stable boundary is the wire protocol documented in
[PROTOCOL.md](PROTOCOL.md), not shared source code.

### Android module map

```
android/app/src/main/java/com/filedrop/app/
  core/          protocol DTOs, path/crypto utilities, TLS identity (PKCS#12)
  data/          settings, history, SAF selection, TransferRepository
  net/           SSLServerSocket HTTP receiver, pinned OkHttp client, UDP discovery
  security/      PairingManager (codes, tokens, rate limits)
  transfer/      ReceiverState and verified placement
  service/       foreground dataSync receiver + notifications
  organizer/     SAF scan/plan/move/undo + persisted journal
  ui/            Compose theme/components/ViewModel/screens
```

One `AppViewModel` observes a repository singleton created in
`FileDropApplication`. Network and disk work run on IO dispatchers. The receiver
uses a deliberately small HTTP/1.1 parser: one request per TLS connection, a
required `Content-Length`, bounded JSON bodies, local-source checks before
parsing, and explicit state transitions guarded per session.

Android-specific design decisions:

- **OkHttp with a custom TrustManager** pins the leaf certificate. Hostname
  verification is intentionally bypassed because the pin is the identity;
  manual connections show the fingerprint before trust.
- **Minimal `SSLServerSocket` server** instead of an embedded server framework.
  This keeps the APK small and the parsing surface auditable, at the cost of
  supporting only the six protocol routes.
- **BouncyCastle certificate generation** runs once per install. Android's
  built-in provider is also named `BC`, so the application passes the bundled
  provider instance directly rather than resolving by name.
- **Foreground dataSync service** keeps discovery and the receiver alive within
  Android background limits; it updates a low-importance notification.
- **SAF everywhere**: sending, folder selection, received-file access, and the
  organizer use user-granted document URIs. The receiver writes only to its own
  app-specific external Downloads directory.
- **Collision handling** uses a numbered name before creating a destination; the
  server never opens an existing path for writing.

### Shared contracts

| Contract | Linux | Android |
|----------|-------|---------|
| Discovery JSON | `DiscoveryReply` | `DiscoveryReply` |
| Pairing/code policy | `security/pairing.rs` | `security/PairingManager.kt` |
| Control/upload API | `network/server.rs` | `net/TransferServer.kt` |
| Client | `network/client.rs` | `net/TransferClient.kt` |
| Manifest/SHA-256 | `transfer/manifest.rs` | `data/Selection.kt` + repository |
| Placement | `security/paths.rs` | `ReceiverState.placeFile` |
| Session states | `SessionStatus` | `SessionState` |

The Android app and Linux app were tested against each other in both directions;
see [COMPATIBILITY.md](COMPATIBILITY.md).

## Testing strategy

- Unit tests live beside their modules: categorization, scanning, plan collisions,
  move/undo, journal recovery, sanitization, pairing expiry, rate limiting, config
  validation, manifest hashing, history parsing, TLS identity persistence.
- `tests/network_transfer.rs` starts a real TLS receiver on loopback and drives it
  with the real pinned client. It covers unauthenticated session creation,
  wrong-code rate limiting, approval gating, successful transfer and placement,
  integrity failure, traversal rejection, collision safety and cancellation.
- All tests use `tempfile` directories; no real Downloads or user data is touched.
- The TUI is smoke-tested in a pseudo-terminal during development; automated tests
  focus on state and network behavior rather than pixel snapshots.
