# Security Documentation

FileDrop is a local-network utility. It is designed to be safe by default on a
trusted-or-semi-trusted LAN, not to replace an internet-facing file server.

## Scope and trust model

- **In scope:** preventing public exposure, authenticating pairing, encrypting
  transfers, requiring receiver approval, verifying integrity, preventing path
  traversal, preventing accidental overwrites, and keeping the organizer from
  deleting or silently reorganizing files.
- **Out of scope:** protecting against a compromised operating system, a
  malicious user with the same local account, an attacker who already has the
  pairing code and receiver approval, physical access, and denial-of-service
  attacks that exhaust local resources.
- Discovery metadata (device name, address, port, fingerprint) is public on the
  LAN. File contents, pairing codes and tokens are not sent in discovery.

## Network exposure

- The HTTPS listener binds to a single selected **private/local** IPv4 address.
  Auto-selection chooses the first non-loopback private address, falling back to
  loopback when offline. A configured interface is rejected unless it exists and
  has a private address.
- Every request handler rejects non-local peer addresses (private, loopback,
  link-local; IPv6 unique-local is also accepted when present).
- Discovery uses UDP broadcast on the local subnet. Responses from non-local
  source addresses are ignored.
- FileDrop never binds `0.0.0.0` and never requests a public port mapping. It does
  not use UPnP, NAT traversal or a relay.

If a machine has only a public address, FileDrop's interface validation refuses
it rather than exposing the receiver.

## Encrypted, authenticated transport

- TLS 1.2/1.3 via Rustls with the `ring` provider. No OpenSSL dependency.
- A self-signed certificate and private key are generated on first use and stored
  under `~/.local/share/filedrop/identity/`; the key is written with mode `0600`.
- The SHA-256 fingerprint of the certificate is advertised over discovery. The
  client **pins exactly that fingerprint** for the TLS handshake and rejects any
  other certificate, including a valid public CA certificate.
- The server presents its certificate; client certificates are not used. Sender
  authorization is carried by bearer tokens over the pinned TLS channel.

### Pairing

1. The receiver generates a six-character code from a 32-character alphabet using
   a cryptographically secure RNG (about 30 bits of entropy). The code is shown
   only in the receiver's TUI.
2. The code expires after `pair_code_ttl_secs` (default 300 s) and can be rotated
   at any time with `N`.
3. A correct code yields a random 256-bit bearer token, stored only in receiver
   memory, bound to the sender's device identifier, and valid for one hour.
4. Failed attempts are limited per peer address
   (`auth_attempts_per_minute`, default 5 per rolling minute). Exceeding the limit
   returns HTTP 429 until the window expires.
5. Tokens are required for session creation, status polling, uploads and
   cancellation. A sender cannot touch another device's session.

Code comparison is constant-time for equal-length inputs. Codes are normalized
(case and hyphens ignored) before comparison.

### Receiver approval

Every incoming session starts **Pending**, even if the sender has a valid token.
No file bytes are accepted until a human presses `A` in the receiver's Receive
screen. Approving is a one-way transition for that session; rejecting or
cancelling removes its temporary directory. Automatic approval is not
configurable.

## Transfer integrity and storage safety

- Each manifest entry declares a relative path, size, and lower-case SHA-256.
- The server validates every path, size and digest, rejects duplicate paths,
  enforces optional size limits, and caps manifests at 20,000 files.
- Uploads stream to `receive_dir/.filedrop-tmp/<session-id>/<index>.part`.
- The server hashes while writing, refuses more bytes than declared, requires the
  received size to match, and compares the final SHA-256 before placement.
- Only after verification is the file moved into the receive directory. Existing
  files are never overwritten: collisions are renamed `name (1).ext`.
- Any integrity, size, I/O or approval failure removes the temporary file. Cancel
  and failure remove the session's temporary directory.
- Stale temporary session directories older than 24 hours are removed at startup.
  Only direct child directories are considered, and symlinks in the temp root are
  unlinked rather than followed.
- Received files are never executed, opened through a shell, or added to `PATH`.

### Path traversal protection

Incoming paths are rejected if they:

- are empty or absolute;
- contain `..`, a root/prefix component, a backslash, NUL, ESC or any control
  character;
- exceed 32 components or 255 bytes per component.

Accepted paths are normalized and joined to the receive root. A second lexical
containment check exists for organizer operations. The server never trusts a
sender-provided absolute path or destination.

Symlinks are never followed while building outgoing manifests or while scanning
Downloads, and are never moved by the organizer.

## Organizer safety

- Scanning is read-only.
- Only regular files are moved; directories and symlinks are skipped.
- Destination directories are created under the configured Downloads directory.
- Collision-safe naming is applied at execution time, not just preview time, so a
  file appearing after the preview cannot be overwritten.
- Every successful move is appended to `journal.jsonl` before the app continues.
  A journal-write failure is reported to the user.
- Undo restores only when the destination still exists, the source path is free,
  and the original parent directory exists. It never deletes or overwrites.
- The organizer never runs automatically and never deletes files.

## Resource limits

- `max_file_size_mb` and `max_session_size_mb` cap accepted data.
- `max_concurrent_incoming` caps pending/active sessions.
- Pairing attempts are rate limited per address.
- Control-plane JSON bodies are limited to 8 MiB; upload bodies are streamed and
  bounded by the approved manifest size.
- Manifest count, path depth and component length are bounded.

There is no explicit TCP connection or TLS-handshake rate limit; an attacker on
the LAN can still attempt resource-exhaustion. Run FileDrop on a trusted network
and use host firewall rules scoped to your LAN.

## Logging and privacy

- Logs record lifecycle events such as server startup, pairing success, session
  creation, approval, completion and failures. They do not record file contents or
  pairing codes/tokens.
- Logs may contain device names, peer addresses and file paths. Treat the log file
  as sensitive.
- Transfer history and the organizer journal are plain-text JSON Lines. They are
  not encrypted at rest.

## Known limitations

- Discovery is unauthenticated UDP. An active LAN attacker can spoof discovery
  advertisements, hide devices, or advertise a different certificate fingerprint.
  Pinning prevents silent substitution of the real receiver's certificate, but a
  determined relay attacker who obtains the pairing code (entered by the sender)
  and obtains receiver approval could relay a transfer. Verify the receiver's
  identity/name when approving, and use FileDrop only on networks you trust.
- Sender names shown in approval prompts are self-asserted and not
  cryptographically bound to a long-term identity.
- Pairing tokens live in memory and are lost when the receiver restarts.
- No audit log is tamper-evident; a local user who can edit the journal can alter
  undo behavior.
- The receiver approval prompt is the last line of defense: do not approve
  sessions you did not expect.

## Reporting security issues

This is a standalone utility project without a hosted service. Report issues to
the maintainer of the repository you obtained it from, including reproduction
steps and the FileDrop version (`filedrop --version`).
