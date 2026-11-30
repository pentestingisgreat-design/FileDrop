# FileDrop protocol v1

Status: **implemented by FileDrop for Linux 1.0 and FileDrop for Android 1.0.0**.

FileDrop uses one protocol for every platform. Both applications speak the same
HTTPS/JSON control API and stream file bytes with plain HTTP/1.1 request bodies.
There is no cloud service and no central server.

## 1. Transport and identity

| Item | Value |
|------|-------|
| Application protocol | HTTPS / HTTP/1.1 |
| TLS versions | TLS 1.2 and TLS 1.3 (platform defaults) |
| Certificate | Self-signed per install |
| Authentication | Certificate fingerprint pinning + pairing token |
| Hostname validation | Disabled; the SHA-256 leaf fingerprint is the identity |
| Default TCP port | 45998 |
| Default UDP discovery port | 45999 |
| Encoding | UTF-8 JSON; binary bodies for uploads |

Each device generates a certificate/private-key identity on first run:

- Linux: ECDSA identity stored in `~/.local/share/filedrop/identity/`.
- Android: RSA-2048 identity stored in a password-protected PKCS#12 file inside
  app-private storage.

The public identity of a device is the lowercase hex SHA-256 digest of the DER
leaf certificate (`fingerprint`). The sender **must** pin this value before
connecting. It is obtained from UDP discovery, a scanned QR code, or a manual
address probe whose fingerprint the user explicitly confirms (trust on first
use). A different certificate fails the TLS handshake.

Both implementations reject peers whose source address is not loopback,
link-local, private (10/8, 172.16/12, 192.168/16, fc00::/7) or Tailscale's
overlay ranges (100.64.0.0/10, fd7a:115c:a1e0::/48).

The Linux and Windows receiver binds the selected LAN address and, when an
active Tailscale interface exists, its own tailnet address — one listener per
address, sharing one session/pairing/history state. The Android receiver binds
all interfaces because mobile interface addresses change, but its HTTP layer
refuses any other source before parsing a request. None of these is reachable
from the public internet.

The transport is network-agnostic: the same HTTPS protocol, certificate pinning
and approval flow run over LAN and over a tailnet. Tailscale changes only which
addresses a peer can be reached on.

## 2. Discovery

The scanner broadcasts the ASCII request below to UDP port 45999 on every local
IPv4 broadcast address and to `255.255.255.255`:

```
FILEDROP_DISCOVER_V1
```

On a tailnet, broadcast is unavailable. The scanner instead sends the same
request as a unicast datagram to each online peer's discovery port (addresses
from `tailscale status --json` plus `tailnet_peers`). The reply format, validation
and certificate pinning are identical; only the addressing differs. A responder
answers any request whose source is an accepted address type.

A listener replies with a single JSON datagram to the request's source
address/port:

```json
{
  "magic": "FILEDROP_DEVICE_V1",
  "id": "27b04e0e-...",
  "name": "Workstation",
  "version": "1.0",
  "port": 45998,
  "fingerprint": "64 lowercase hex characters",
  "requires_approval": true
}
```

Rules:

- Requests and replies are limited to 4096 bytes.
- `id` must be stable per install and must not equal the receiver's own ID.
- `port` must be 1–65535 and `fingerprint` must be exactly 64 hex characters.
- Discovery carries no file data, token, or pairing code.
- `magic`, `version` and `requires_approval` are optional on the wire: some
  serializers omit fields that match their defaults. A receiver that omits
  `magic` is treated as having sent `FILEDROP_DEVICE_V1`, which is still
  validated.
- Peers expire after 15 seconds without a reply.
- Discovery must not be the only way to connect. Manual address entry and QR
  pairing are always available.

## 3. Pairing

### Manual and QR pairing

QR codes contain a URI (never sent over the network):

```
filedrop://pair?ip=192.168.1.20&port=45998&fp=<fingerprint>&code=ABC234&name=Workstation&id=<device-id>
```

The code is the receiver's current short-lived pairing code. Scanning it is
equivalent to selecting the device and typing the code. A manual connection
first probes `GET /api/info`, shows the certificate fingerprint, and requires
explicit user confirmation before pairing.

### Pairing endpoint

`POST /api/pair` — no bearer token.

```json
{ "code": "ABC234", "device_id": "sender-uuid", "device_name": "Pixel 8" }
```

Success `200`:

```json
{ "token": "<64 hex characters>", "expires_in_secs": 3600 }
```

Failure `401`:

```json
{ "error": "pairing code is invalid or expired" }
```

Failure `429` after too many failures:

```json
{ "error": "too many failed pairing attempts; try again later" }
```

Pairing-code rules (both implementations):

- 6 characters from `ABCDEFGHJKLMNPQRSTUVWXYZ23456789` (no ambiguous 0/O/1/I).
- Default TTL 300 seconds; a new code rotates after expiry or on request.
- Input is case-insensitive; comparison is constant-time.
- At most 5 failed attempts per minute per source address; the limit is reset by
  a successful pairing.
- Tokens are random 32-byte values (64 hex characters), valid for one hour,
  held in memory only, and sent as `Authorization: Bearer <token>`.
- The receiver requires human approval regardless of pairing.

## 4. Control API

All endpoints below require `Authorization: Bearer <token>` unless noted and are
only served to local peers.

### `GET /api/info` (no auth, local peers only)

Returns the same JSON shape as a discovery reply, including the current port and
fingerprint. Used for manual-address trust-on-first-use.

### `POST /api/session`

Creates an incoming transfer request in `pending` state.

```json
{
  "sender": "Pixel 8",
  "files": [
    { "path": "photo.jpg", "size": 483920, "sha256": "<64 hex>" },
    { "path": "trip/day1/clip.mp4", "size": 12003442, "sha256": "<64 hex>" }
  ]
}
```

Success `200`:

```json
{ "session_id": "uuid", "status": "pending" }
```

Manifest rules:

- At least 1 file; at most 20,000 files.
- Each path is relative, `/`-separated, at most 255 bytes per component and 32
  components deep.
- Rejected: absolute paths, `..`, backslashes, NUL/control characters, empty
  components, duplicate paths.
- `size` is a non-negative integer; total size must not overflow 64-bit.
- `sha256` must be 64 hex characters.
- The receiver may impose larger configuration limits (file/session size,
  concurrency). Android accepts up to 8 open sessions.
- The sender is trusted for metadata only. The receiver independently hashes the
  bytes and rejects mismatches.

### `GET /api/session/{session_id}`

```json
{
  "session_id": "uuid",
  "status": "pending|approved|transferring|completed|failed|cancelled|rejected",
  "files_total": 2,
  "files_done": 1,
  "received_bytes": 483920,
  "total_bytes": 12487362,
  "current_file": "trip/day1/clip.mp4",
  "error": null
}
```

Polling interval used by both clients: 400–600 ms. Approval timeout: 600
seconds, after which the sender cancels.

### `PUT /api/session/{session_id}/file/{index}`

Headers:

```
Authorization: Bearer <token>
X-File-SHA256: <digest from the manifest>
Content-Type: application/octet-stream
Content-Length: <exact file size>
```

The body is the raw file streamed in chunks (128 KiB buffers in both clients).
`index` is the zero-based manifest index.

Success `200`:

```json
{ "ok": true, "path": "/absolute/received/path", "sha256": "<observed digest>" }
```

Rules:

- Upload is allowed only in `approved` or `transferring` state.
- Only one upload can be active per session; each index may be uploaded once.
- Content-Length and `X-File-SHA256` must exactly match the manifest.
- Bytes are written to a temporary file inside the receive root:
  `.filedrop-tmp/<session>/<index>.part` (Linux) or an app-private temporary
  directory (Android).
- The receiver computes SHA-256 while streaming, fsyncs, then compares size and
  digest. Only then is the file atomically moved into place.
- **Collisions are never overwritten.** If `name.ext` exists, the new file is
  placed as `name (1).ext`, `name (2).ext`, and so on.
- A failed or interrupted upload deletes its temporary file. The session goes to
  `failed` and cannot be resumed.
- Upload does not require `Content-Range`; resume is not implemented in v1.

### `POST /api/session/{session_id}/cancel`

Empty JSON body `{}`. Either side may cancel while the session is open.

Success `200`: `{ "ok": true }`.
`409` if the session is already terminal or does not belong to the caller.

Cancellation sets a flag observed by the streaming loop, removes temporary data,
and records the terminal state exactly once.

### Errors

```json
{ "error": "human-readable message" }
```

| Status | Meaning |
|--------|---------|
| 400 | Malformed JSON, unsafe path, bad manifest, digest/size mismatch |
| 401 | Missing, malformed, expired, or invalid token |
| 403 | Session not approved, not owned by this token, or non-local peer |
| 404 | Unknown route/session |
| 409 | Cancellation conflict or invalid state transition |
| 411 | Missing Content-Length |
| 429 | Pairing/rate limit exceeded |

Connections are closed after each response (`Connection: close`). There is no
chunked transfer encoding requirement; a valid `Content-Length` is mandatory.

## 5. Session lifecycle

```
POST /api/session
       │
       ▼
    pending ──receiver approves──► approved ──first upload──► transferring
       │                              ▲                            │
       │ receiver rejects             └──── more files remain ◄────┤
       ▼                                                           │ all files verified
    rejected                                                    completed
       │
       └── either side cancels ──► cancelled
           approval/upload error ─► failed
```

- The receiver UI must display the sender, file count, and size before approval.
- Metadata may be shown from the manifest, but it is not trusted until hashing.
- Files are never executed. Received files are placed in the configured receive
  directory (Linux `~/Downloads/FileDrop` by default; Android: the folder chosen
  under Settings → Receive folder, otherwise public `Downloads/FileDrop`).

## 6. Platform notes

### Android

- Foreground `dataSync` service keeps the receiver alive; Android may still kill
  the process under memory pressure. Interrupted transfers fail cleanly.
- The Storage Access Framework provides send-file/folder and organizer access.
- `POST_NOTIFICATIONS` is requested for ongoing status; denial does not block
  transfers.
- Camera permission is optional (QR scanning).

### Linux desktop

- The TUI receives and approves sessions interactively.
- `examples/interop.rs` uses the same production server/client modules for
  headless acceptance tests.
- Windows uses the same Rust implementation as Linux and the same receive
  folder semantics, with Windows-specific path validation (reserved names,
  trailing dots, long paths) applied on receipt.
- macOS is **not implemented**. A port can reuse the JSON and streaming
  contract; TLS pinning and the same address policy would be required.

## 7. Versioning and compatibility

`version` is `"1.0"`. There is currently no negotiation or backward-compatible
variant: peers assume this document. Any wire change must increment the protocol
version and be documented here. Unknown JSON fields are ignored by both
implementations; missing required fields are rejected.

## 8. Security invariants

1. No file transfer without a valid bearer token obtained through pairing.
2. No file bytes before explicit receiver approval.
3. Every byte is authenticated by the pinned TLS channel and verified by SHA-256
   before final placement.
4. No path from the network is used without sanitization; the receiver chooses
   the final destination under a fixed root.
5. No overwrite and no deletion of pre-existing user files.
6. Temporary data is removed on failure/cancellation/stale cleanup.
7. Pairing codes and tokens are never sent over UDP or embedded in logs.
8. Public internet exposure is not a supported configuration.
