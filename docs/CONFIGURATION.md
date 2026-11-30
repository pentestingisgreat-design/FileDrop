# Configuration Reference

FileDrop stores configuration in
`$XDG_CONFIG_HOME/filedrop/config.toml` (normally
`~/.config/filedrop/config.toml`). The file is created with documented defaults on
first run. Use `--config <PATH>` to point at another file, and run
`filedrop --check-config --config <PATH>` to validate without starting the TUI.

Paths must be absolute. The filesystem root is not a valid destination. Unknown
keys are rejected by the strict TOML parser, so typos fail loudly.

## Top-level fields

| Key | Type | Default | Description |
|-----|------|---------|-------------|
| `downloads_dir` | string | XDG Downloads (`~/Downloads`) | Directory scanned by the organizer. |
| `receive_dir` | string | `~/Downloads/FileDrop` | Destination for received files. Any writable directory works; relative paths and `/` are rejected. |
| `network_interface` | string or omitted | auto | Interface name such as `wlan0`, `eno1`, `Wi-Fi` or `Ethernet`. It must exist and have a private IPv4 address. Omitted means every usable LAN address is bound, ranked by default route, with virtual adapters (VirtualBox host-only, Docker bridges, hypervisor switches) skipped when a real adapter exists; loopback is added when nothing else is available. |
| `tailscale_enabled` | bool | `true` | Listen on, and discover peers through, an active Tailscale tailnet. Set to `false` for strictly LAN-only behaviour; LAN transfers are unaffected either way. |
| `tailnet_peers` | array of strings | `[]` | Extra tailnet peers to probe, as `100.x.y.z`, `host`, `host:port`, or a MagicDNS name. Needed only when the local daemon does not report a peer or broadcast is impossible. |
| `listen_port` | integer | `45998` | TCP port for the HTTPS receiver. Must be 1–65535 and differ from `discovery_port`. Ports below 1024 normally require privileges and are not recommended. |
| `discovery_port` | integer | `45999` | UDP port for LAN discovery. Same constraints as above. |
| `max_file_size_mb` | integer | `0` | Maximum accepted size per incoming file in MiB. `0` means unlimited. |
| `max_session_size_mb` | integer | `0` | Maximum accepted total size per incoming session. `0` means unlimited. When both limits are set, the file limit cannot exceed the session limit. |
| `max_concurrent_incoming` | integer | `8` | Maximum pending + approved + transferring sessions. Must be at least 1. Further requests receive HTTP 429. |
| `auth_attempts_per_minute` | integer | `5` | Failed pairing attempts allowed per peer address in a rolling minute. Must be at least 1. |
| `pair_code_ttl_secs` | integer | `300` | Lifetime of a pairing code. Minimum 30 seconds. |
| `require_confirmation` | boolean | `true` | Ask before the organizer moves files. Even when false, pressing `X` is an explicit action; automatic organization never happens. |
| `log_level` | string | `"info"` | One of `error`, `warn`, `info`, `debug`, `trace`. |
| `log_to_file` | boolean | `true` | Write logs to the data directory. When false logs are discarded to avoid corrupting the TUI. |
| `[organizer]` | table | see below | Organizer-specific settings. |
| `[organizer.categories]` | table of arrays | see below | Category name → extension list. |

## Organizer fields

| Key | Type | Default | Description |
|-----|------|---------|-------------|
| `large_file_threshold_mb` | integer | `500` | Files at or above this size are flagged large. Must be at least 1. |
| `scan_subdirectories` | boolean | `false` | Scan nested directories. Relative paths are preserved under the category. Existing top-level category folders are skipped to avoid re-organizing already sorted files. |
| `categories` | table | built-in defaults | Category names and their lower-case extensions (without a leading dot). |

### Category rules

- Every category name must be non-empty, at most 64 characters, and must not
  contain `/`, `\`, NUL, or be `.`/`..`.
- Every extension must be non-empty, lower-case after normalization, without a
  dot or path separator.
- An extension may appear in only one category.
- The fallback category **`Other`** must exist. It can have no extensions.
- Unknown extensions and files without an extension (including dotfiles such as
  `.bashrc`) use `Other`.

The default categories cover:

| Category | Example extensions |
|----------|--------------------|
| Documents | pdf, docx, odt, txt, md, epub, csv, xlsx, pptx |
| Images | jpg, jpeg, png, gif, webp, svg, heic, avif, raw |
| Videos | mp4, mkv, avi, mov, webm, m4v, mpeg |
| Audio | mp3, flac, wav, ogg, opus, m4a, aac |
| Archives | zip, tar, gz, tgz, xz, 7z, rar, zst, iso |
| Installers | deb, rpm, appimage, exe, msi, apk, flatpak |
| Code | rs, py, js, ts, c, cpp, go, java, sh, json, toml, yaml, html, css |
| Other | everything else |

## Validation summary

Configuration is validated on load, before saving, and by `--check-config`:

- ports are non-zero, distinct and within range;
- directory paths are absolute and not `/`;
- session/file limits are consistent;
- concurrency, auth-attempt and pairing-lifetime minimums hold;
- log level is recognized;
- interface name contains no whitespace;
- at least one category exists, `Other` is present, names/extensions are safe,
  and no extension is assigned twice.

Invalid configuration prevents startup and prints the reason. FileDrop never
silently repairs a user configuration.

## Minimal example

```toml
downloads_dir = "/home/alice/Downloads"
receive_dir = "/home/alice/Downloads/FileDrop"
listen_port = 45998
discovery_port = 45999
max_file_size_mb = 0
max_session_size_mb = 0
max_concurrent_incoming = 8
auth_attempts_per_minute = 5
pair_code_ttl_secs = 300
require_confirmation = true
log_level = "info"
log_to_file = true

[organizer]
large_file_threshold_mb = 500
scan_subdirectories = false

[organizer.categories]
Documents = ["pdf", "docx", "odt", "txt", "md", "epub", "csv", "xlsx", "pptx"]
Images = ["jpg", "jpeg", "png", "gif", "webp", "svg", "heic", "avif", "raw"]
Videos = ["mp4", "mkv", "avi", "mov", "webm", "m4v", "mpeg"]
Audio = ["mp3", "flac", "wav", "ogg", "opus", "m4a", "aac"]
Archives = ["zip", "tar", "gz", "tgz", "xz", "7z", "rar", "zst", "iso"]
Installers = ["deb", "rpm", "appimage", "exe", "msi", "apk", "flatpak"]
Code = ["rs", "py", "js", "ts", "c", "cpp", "go", "java", "sh", "json", "toml", "yaml", "html", "css"]
Other = []
```

A complete example with all default categories is provided in
[`../config.example.toml`](../config.example.toml).

## Changing settings

- Paths, ports, interface and limits take effect after restarting FileDrop.
- The organizer `require_confirmation` preference can also be toggled with
  `Space` and saved with `S` on the Settings screen.
- Saving from the Settings screen rewrites the TOML file in canonical form
  (comments are not preserved).
- Receiver approval is mandatory and is intentionally not configurable.
