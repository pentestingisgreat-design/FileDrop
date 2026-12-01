# mvFile on Windows

mvFile runs on Windows 10 and 11 (64-bit) as a terminal application. It uses
the same Rust transfer engine, protocol and certificate pinning as the Linux
build, so Windows is a peer in the same network rather than a separate
implementation.

## Install

Two artifacts are published for every release:

| Artifact | Use it when |
|----------|-------------|
| `mvFile-<version>-windows-x86_64-setup.exe` | You want Start Menu shortcuts, an uninstaller and an optional PATH entry. |
| `mvFile-<version>-windows-x86_64.zip` | You prefer a portable copy, or you cannot run installers. |

The installer does not need administrator rights. It installs per user into
`%LOCALAPPDATA%\Programs\mvFile`, adds a Start Menu shortcut that opens
mvFile in Windows Terminal (or `cmd`), can add the directory to your user
`PATH`, and can add the inbound firewall rule for private networks so receiving
works immediately. The firewall step is the only part that needs elevation, so
it raises a single UAC prompt; decline it and mvFile still installs and simply
asks for the rule on first run. Uninstall through Settings → Apps, or Start Menu
→ Uninstall; the firewall rule and the `PATH` entry are removed too.

### Upgrading from the previous name

The installer keeps the same Setup `AppId`, so running it over an existing
installation is an upgrade: it installs into `%LOCALAPPDATA%\Programs\mvFile`,
removes the old `%LOCALAPPDATA%\Programs\FileDrop` directory, and cleans the old
`PATH` entry and firewall rule. On first start the app moves the old
`%APPDATA%\filedrop` configuration and identity into `%APPDATA%\mvfile`, so
existing pairings and history survive.

Verify a download against the release's `SHA256SUMS.txt`:

```powershell
certutil -hashfile .\mvFile-<version>-windows-x86_64-setup.exe SHA256
```

## First run

1. Start mvFile from the Start Menu shortcut or `mvfile.exe`.
2. Windows Defender Firewall asks whether to allow incoming connections. Allow
   it for **private** networks. Receiving cannot work without this rule; sending
   can.
3. The main menu shows the receiver address, the certificate pin and, when
   Tailscale is running, the tailnet status.

mvFile is a console application: it needs a real terminal. Launching it from
Explorer opens a console window, which stays open for the session.

## Where files go

| Item | Location |
|------|----------|
| Configuration | `%APPDATA%\mvfile\config.toml` |
| Device identity, history, journal, log | `%APPDATA%\mvfile\` |
| Received files | `%USERPROFILE%\Downloads\mvFile` |
| Temporary partial transfers | `%USERPROFILE%\Downloads\mvFile\.mvfile-tmp\` |

Downloads is resolved through the Windows Known Folder API, so a redirected or
OneDrive-backed Downloads folder is honoured.

`mvfile.exe --check-config` prints the resolved paths, ports and Tailscale
status without starting the interface.

## Windows-specific behaviour

- **Reserved names.** Incoming names that Windows cannot store are refused
  rather than silently renamed: `CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`,
  `LPT1`–`LPT9` (including with an extension), trailing dots or spaces, and the
  characters `< > : " | ? *`.
- **Long paths.** A destination path longer than 240 UTF-16 units is rejected
  before the file is written, with an error naming the cause. Move
  `receive_dir` closer to the drive root if you routinely receive deep folder
  trees from Linux.
- **Existing files.** Nothing is ever overwritten. A colliding name becomes
  `report (1).pdf`, `report (2).pdf`, and so on.
- **Drive letters and separators.** Paths travel over the protocol as
  `/`-separated relative names; drive letters never appear on the wire, and a
  received path cannot escape the chosen destination.
- **Locked files.** A destination that is open in another program fails with a
  clear placement error and the temporary file is cleaned up.
- **Unicode.** Names are stored as UTF-8 on the wire and as UTF-16 on disk, so
  emoji, accents and non-Latin scripts survive the round trip.
- **Atomic writes.** Config, identity and history are written to a temporary
  file and renamed. Windows cannot rename over an existing file, so mvFile
  removes the old file first; the temporary file still prevents a half-written
  config from ever being read.

## Signing and SmartScreen

The executable and the installer carry an Authenticode signature from the
project's certificate, `CN=mvFile contributors`. That certificate is
self-signed: it lets you confirm a download was produced by this project's
release pipeline and that it has not been altered, but Windows does not trust
the issuer. SmartScreen therefore still shows "Windows protected your PC" on
first run:

1. Click **More info**.
2. Confirm the publisher is unknown and the file name matches this release.
3. Click **Run anyway**.

Do not disable SmartScreen system-wide. A self-signed certificate cannot remove
the warning; only a commercially trusted code-signing certificate (or an
organisation-managed trust policy that installs the project certificate) does.
If you own such a certificate, replace `WINDOWS_SIGNING_PFX_BASE64` and
`WINDOWS_SIGNING_PFX_PASSWORD` in the repository secrets and the existing
`packaging/windows/sign.ps1` step will use it unchanged.

The 1.1.0 artifacts still published on the releases page predate the rename and
are signed by the same project certificate under its former subject,
`CN=FileDrop contributors`. Builds from this tree use `CN=mvFile contributors`.

Check the signature yourself with:

```powershell
Get-AuthenticodeSignature .\mvFile-<version>-windows-x86_64-setup.exe | Format-List
```

## Build from source

```powershell
rustup default stable
cargo build --release --locked
.\target\release\mvfile.exe
```

Building on Windows also embeds the icon and version resource from
`packaging/windows/mvfile.ico`. To produce the installer locally, install Inno
Setup 6 and run:

```powershell
ISCC /DMyAppVersion=1.0.0 /DMySource="$PWD\target\release" /DMyOutputDir="$PWD\out" packaging\windows\mvfile.iss
```

## Troubleshooting

| Symptom | Cause and fix |
|---------|----------------|
| "mvFile requires an interactive terminal" | Started with redirected stdout, for example from a service or a pipe. Run it in Windows Terminal, `cmd` or PowerShell. |
| Other devices never appear | Firewall blocking UDP 45999, or the network is a guest/hotspot network with client isolation. Allow mvFile on private networks; see [TROUBLESHOOTING.md](TROUBLESHOOTING.md). |
| Receiver shows "offline" | Port 45998 is already in use. Change `listen_port` in the config, or stop the conflicting program. |
| A phone times out although both are on the same Wi-Fi | Look at the address in the header or run `mvfile --check-config`. If it shows a VirtualBox/VMware/Hyper-V address (`192.168.56.x`, `172.x`, `10.0.2.x`), the wrong adapter was picked: update to 1.1.0, which ranks real LAN adapters first and binds all of them. `network_interface` in `config.toml` can force `Wi-Fi` or `Ethernet`. |
| Worked yesterday, times out today | The laptop changed address (DHCP or a reconnect). mvFile re-binds within ten seconds; if the header still shows the old address, the adapter is down. Reconnect Wi-Fi or run `ipconfig`. |
| Transfer fails with "destination error" | The receive folder is read-only, on a disconnected network drive, or the path is too long. |
| Garbled characters in the interface | Use Windows Terminal rather than the legacy console host, and make sure the font supports the characters. |
