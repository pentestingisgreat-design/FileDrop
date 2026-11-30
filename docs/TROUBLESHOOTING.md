# Troubleshooting

## The sender sees no devices

- Both machines must be on the same LAN/subnet.
- Start FileDrop on the receiver and open **Receive Files**; the responder runs
  whenever the receiver is online.
- Allow UDP port 45999 (discovery) and TCP port 45998 (transfer) through the host
  firewall, scoped to your LAN.
- Check the addresses under Settings → Receiver. Auto-detection binds every
  usable LAN IPv4 address and ranks the one with a default route first; virtual
  adapters (VirtualBox host-only, Docker bridges, hypervisor switches) are
  skipped when a real adapter exists. VPN or Tailscale addresses
  (`100.64.0.0/10`) are handled separately. Set `network_interface` to
  `wlan0`/`Wi-Fi`/`Ethernet` to force one adapter.
- Verify what FileDrop sees with `filedrop --check-config`; it prints every
  interface it will advertise.
- Discovery is broadcast-based. Some Wi-Fi networks enable client isolation, which
  blocks device-to-device traffic.
- Restart FileDrop after changing interface or port settings.

## "Receiver unavailable" / receiver offline

The receiver could not bind its address or port:

- Another FileDrop instance may already be running. Check:
  `ss -lunpt | grep -E '45998|45999'`.
- The configured interface may not exist or may lack a private IPv4 address.
- The TLS identity may be unreadable; see the log file.
- The receive directory may not be creatable or writable.

Change `listen_port`/`discovery_port` or `network_interface`, then restart. Sending
still works without a local receiver if discovery and the peer are healthy.

## "Pairing code is invalid or expired"

- Pairing codes expire after `pair_code_ttl_secs` (default 300 s) and rotate
  automatically. Press `N` on the receiver and enter the new code.
- The code is six characters; hyphens are optional. Avoid confusing the receiver's
  code with another device's.
- Check that you selected the intended device.

## "Too many failed pairing attempts"

The receiver rate-limits failed codes per address (default 5 per minute). Wait for
the rolling minute to pass, verify the code, then retry. Do not repeatedly guess.

## The transfer is stuck waiting for approval

The receiver must open **Receive Files** and press `A` on the pending request.
The sender waits at most 10 minutes, then cancels and reports a timeout. Check that
the receiver window shows a pending session; if not, the sender may be connected
to a stale discovery entry. Return to the device list and retry.

## "certificate fingerprint does not match the discovered device"

- The receiver regenerated its identity (for example, the identity directory was
  deleted or the certificate was corrupted). Go back to the device list so it is
  rediscovered, or restart FileDrop on both sides.
- A stale discovery advertisement can be involved. Wait ~15 seconds for entries to
  expire.
- On an untrusted network, this error may indicate spoofing. Do not bypass it.

## Transfer fails with "SHA-256 integrity check failed"

The bytes received did not match the sender's manifest. Retry the transfer. If it
recurs, check for disk errors, full disks, failing network hardware, or a proxy
that modifies traffic. FileDrop never places an unverified file.

## "too many concurrent incoming transfers"

The receiver is at `max_concurrent_incoming` (default 8) pending/approved/active
sessions. Approve, reject, cancel, or wait for sessions to finish. Restarting
FileDrop clears in-memory sessions but keeps history.

## "could not place file without overwriting"

The receive directory changed during placement, or it is not writable. Check free
space and permissions on `receive_dir` and its category/parent directories.

## Organizer scan fails

- Verify `downloads_dir` exists, is absolute, is not `/`, and is readable.
- Permission errors are listed as scan warnings; the affected subtree is skipped.
- Run `filedrop --check-config` to catch configuration mistakes.

## A move failed

- Cross-filesystem moves use a create-new copy; check free space and permissions
  in both locations.
- Name collisions are renamed, never overwritten.
- If the app reports "moved, but journal write failed", undo cannot restore that
  file. Check free space/permissions on the data directory.

## Undo restored fewer files than expected

Undo skips a move when:

- the destination no longer exists;
- the destination is no longer a regular file;
- the original source path is occupied;
- the original parent directory no longer exists.

The skip reasons are reported. Undo never deletes or overwrites.

## The screen is blank, garbled, or too small

FileDrop needs at least 54×16 terminal cells and shows a resize message below
that. If a crash left the terminal in raw mode, run `reset` (or close/reopen the
terminal). FileDrop installs a panic hook that restores the alternate screen and
cursor, but an external kill cannot run it.

## Where are the logs?

`~/.local/share/filedrop/filedrop.log` when `log_to_file = true` (the default).
Set `log_level = "debug"` or `"trace"` for more detail, then restart. Logs may
contain device names, addresses and paths; treat them as sensitive.

## Reset a broken installation

- Configuration: move `~/.config/filedrop/config.toml` aside; FileDrop recreates a
  default.
- Identity: remove `~/.local/share/filedrop/identity/`; a new certificate and
  fingerprint are generated. Existing pinned peers must rediscover it.
- In-memory sessions disappear when FileDrop restarts.
- Do not delete `journal.jsonl` if you need undo for past organizer moves.

Never delete files from the Downloads directory as a troubleshooting step; use the
organizer's undo instead.
