FileDrop for Windows
====================

FileDrop sends files and folders directly to another device on your Wi-Fi,
Ethernet or mobile-hotspot network, or to a device on your Tailscale tailnet.
There is no FileDrop account, no cloud storage and no relay server.

Requirements
------------
* Windows 10 or 11, 64-bit.
* No .NET, Java or Visual C++ redistributable is needed.

Running the portable build
--------------------------
1. Extract the zip anywhere you like.
2. Open Windows Terminal or Command Prompt in that folder.
3. Run:  filedrop.exe

The program is a terminal interface and needs an interactive console. Running it
by double-clicking opens a console window; the window closes when you quit, which
is expected.

This build carries an Authenticode signature from the project certificate
(CN=FileDrop contributors). The certificate is self-signed, so Windows still
shows an "Unknown publisher" warning; verify the SHA-256 digest against the
SHA256SUMS.txt file from the same GitHub release:

  certutil -hashfile filedrop.exe SHA256

Firewall
--------
The installer offers to add the inbound rule for private networks (one UAC
prompt). If you skipped it, the first run asks Windows Defender Firewall for
permission; allow it on private networks so other devices can send you files.
Receiving needs the rule, sending does not.

Where things are stored
-----------------------
* Configuration: %APPDATA%\filedrop\config.toml
* Identity, history and logs: %APPDATA%\filedrop\
* Received files: %USERPROFILE%\Downloads\FileDrop

Use a file manager or Notepad to edit the config, then restart FileDrop.
`filedrop.exe --check-config` validates it and prints the Tailscale status.

Tailscale
---------
Install Tailscale for Windows from https://tailscale.com/download, sign in with
your own account (the free personal plan is enough), and leave it running.
FileDrop detects the tailnet automatically and accepts transfers on its
Tailscale address as well as on the LAN. Nothing is configured inside FileDrop
and FileDrop never asks for your Tailscale credentials.

If discovery does not find a remote device, add it to `tailnet_peers` in the
config, for example:

  tailnet_peers = ["100.64.1.2", "desktop.tailnet-name.ts.net"]

Docs: https://github.com/pentestingisgreat-design/FileDrop
