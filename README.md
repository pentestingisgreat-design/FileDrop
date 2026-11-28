# FileDrop

**A keyboard-driven local network file transfer and Downloads organizer for Linux.**

FileDrop is a single, self-contained terminal application. It sends files, folders and
multiple selections to another FileDrop device on your LAN over an authenticated,
certificate-pinned TLS connection, and it helps you organize your Downloads folder
without automatically deleting or moving anything.

```
  FileDrop v1.0.0  workstation  ● receiving on 192.168.1.20:45998
  ────────────────────────────────────────────────────────────────
   ┌ Main Menu ──────────────────────────┐ ┌ Overview ─────────────┐
   │▸ 1  Send Files            enter     │ │ Pair with another     │
   │  2  Receive Files         enter     │ │ FileDrop device...    │
   │  3  Downloads Organizer   enter     │ │                       │
   │  4  Transfer History      enter     │ │ Receiver   online     │
   │  5  Settings              enter     │ │ Certificate pin ...   │
   │  6  About                 enter     │ │                       │
   │  Q  Quit                  leave     │ │                       │
   └─────────────────────────────────────┘ └───────────────────────┘
   i Ready
   ↑/↓ move • Enter open • 1-6 jump • Q quit • ? help
```

## Features

### Local network transfer

- Send one file, multiple files, or whole directories (recursively).
- Discover FileDrop devices on the local network automatically.
- Display transfer progress, speed, file count and estimated remaining time.
- Cancel a transfer from either the sender or the receiver.
- Receiver approval is mandatory for every incoming transfer.
- Pairing uses a short-lived six-character code; failed attempts are rate limited.
- TLS with a self-signed identity, pinned to the discovered SHA-256 certificate
  fingerprint.
- SHA-256 verification of every received file before final placement.
- Transfers are written to a temporary directory, then moved into place without
  overwriting existing files.
- Persistent transfer history for sent, received, failed, rejected and cancelled
  transfers.
- Discovery and connections are restricted to private/local network addresses.
  FileDrop never binds the receiver to the public internet automatically.
- Transferred files are never executed.

### Downloads organizer

- Detects your Downloads directory (configurable).
- Read-only scanning; no file is modified during a scan.
- Extension-based categories with sensible defaults: Documents, Images, Videos,
  Audio, Archives, Installers, Code and Other.
- File counts, storage totals and per-category summaries.
- Sort by name, size or modification date.
- Large-file highlighting with a configurable threshold.
- Dry-run previews: source → destination, including collision renames.
- Confirmation before moving files.
- Collision-safe moves: an existing file is never overwritten.
- Append-only operation journal and undo for supported moves.
- Never deletes files and never reorganizes Downloads automatically.

### Terminal interface

Ratatui/crossterm TUI with menu, Send, Receive, Organizer, History, Settings and
About screens. Keyboard-only, context-sensitive footer hints, a scrollable help
overlay, progress gauges, status messages and layouts that adapt to terminal
resizing. No mouse is required.

## Requirements

- Linux (developed and tested on Arch Linux; any glibc Linux should work).
- Rust 1.85 or newer (stable).
- A terminal. No runtime libraries beyond glibc are required: TLS is provided by
  Rustls, so there is no OpenSSL dependency.
- Both devices on the same local network for discovery.

## Installation on Arch Linux

Install the build toolchain if it is not already present:

```bash
sudo pacman -S --needed base-devel rust
```

Clone or copy this repository, then build and install for the current user
(no root required):

```bash
cd filedrop
cargo build --release --locked
install -Dm755 target/release/filedrop ~/.local/bin/filedrop
```

Ensure `~/.local/bin` is on your `PATH`, then run:

```bash
filedrop
```

Alternatively install with Cargo:

```bash
cargo install --path . --locked
```

A system-wide install is optional and needs elevated privileges:

```bash
sudo install -Dm755 target/release/filedrop /usr/local/bin/filedrop
```

### Firewall

If you use a host firewall, allow these ports on the local network only:

| Port | Protocol | Purpose |
|------|----------|---------|
| 45999 | UDP | Device discovery |
| 45998 | TCP | Encrypted HTTPS transfers |

Example with UFW, scoped to your LAN:

```bash
sudo ufw allow from 192.168.1.0/24 to any port 45999 proto udp
sudo ufw allow from 192.168.1.0/24 to any port 45998 proto tcp
```

## Quick start

On both machines, start `filedrop` and open **Receive Files** on the receiving
machine to display its pairing code.

1. Sender: **Send Files** → select the discovered device → enter the
   six-character code.
2. Sender: mark files or folders, press `C`, review the confirmation, press
   `Enter`.
3. Receiver: open **Receive Files**, select the pending request, press `A` to
   approve (or `X` to reject).
4. Both sides show live progress. Either side can cancel.

Received files are placed in `~/FileDrop` by default. See
[Usage](docs/USAGE.md) for a full walkthrough.

## Downloads Organizer

1. Open **Downloads Organizer**. FileDrop scans Downloads read-only.
2. Sort with `1` (name), `2` (size) or `3` (modified).
3. Press `P` to preview the plan. Nothing has moved yet.
4. Press `X`, then `Enter` to confirm the moves.
5. Press `U`, then `Enter` to undo the most recent batch.

Every successful move is recorded in `journal.jsonl`. Undo only restores files
whose destination still exists and whose original path is free; it never
overwrites or deletes anything.

## Configuration

FileDrop reads `~/.config/filedrop/config.toml` (respecting
`$XDG_CONFIG_HOME`) and creates a documented default on first run.

```bash
filedrop --check-config
filedrop --config /path/to/config.toml
```

See the [configuration reference](docs/CONFIGURATION.md) and
[`config.example.toml`](config.example.toml).

## Keyboard shortcuts

| Context | Keys |
|---------|------|
| Global | `?`/`F1` help, `Ctrl+C` quit, `Esc` back |
| Main menu | `↑`/`↓` move, `Enter` open, `1`–`6` jump, `Q` quit |
| Send | `Enter` pair/open, `Space` mark, `A` add folder, `a` mark all, `C` continue |
| Receive | `A` approve, `X` reject, `C` cancel, `N` new pairing code |
| Organizer | `S` scan, `P` preview, `1`/`2`/`3` sort, `X` move, `U` undo |
| Settings | `Space` toggle, `S` save |

The complete reference is in [docs/KEYBINDINGS.md](docs/KEYBINDINGS.md) and in the
in-app help overlay.

## File locations

| Path | Purpose |
|------|---------|
| `~/.config/filedrop/config.toml` | Configuration |
| `~/.local/share/filedrop/identity/` | TLS certificate and private key |
| `~/.local/share/filedrop/device-id` | Stable random device identifier |
| `~/.local/share/filedrop/history.jsonl` | Transfer history |
| `~/.local/share/filedrop/journal.jsonl` | Organizer move journal |
| `~/.local/share/filedrop/filedrop.log` | Log file (when enabled) |
| `~/FileDrop/` | Default receive directory |
| `~/FileDrop/.filedrop-tmp/` | In-progress transfers; stale entries are cleaned at startup |

## Documentation

- [Usage guide](docs/USAGE.md)
- [Keyboard reference](docs/KEYBINDINGS.md)
- [Configuration reference](docs/CONFIGURATION.md)
- [Security model](docs/SECURITY.md)
- [Architecture](docs/ARCHITECTURE.md)
- [Troubleshooting](docs/TROUBLESHOOTING.md)

## Development and verification

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release --locked
```

The test suite covers categorization, scanning, collision handling, previews,
moves and undo, configuration validation, path traversal, pairing and rate
limiting, TLS identity handling, and end-to-end HTTPS transfers on loopback
(authentication, approval, integrity failure, collision safety, cancellation).
Tests use temporary directories and never touch a real Downloads folder.

## Limitations

- Discovery is LAN-only and IPv4-based; there is no manual host entry yet.
- Both devices must run FileDrop; transfers cannot be resumed after an
  interruption.
- The receiver must be running and online to approve a transfer.
- Pairing is per run/session; tokens are kept in memory and expire after one hour.
- No bandwidth throttling or compression.
- One instance per host by default (fixed default ports).
- Linux only; the TUI is keyboard-only by design.
- History and logs are stored in plain text on disk.

## License

MIT. See [LICENSE](LICENSE).
