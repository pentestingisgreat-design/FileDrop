# Tailscale connectivity

FileDrop has exactly two networking modes:

1. **Direct LAN** — Wi-Fi, Ethernet or a mobile hotspot. No internet required.
2. **Tailscale** — optional, worldwide, using the Tailscale you already run.

There is no third mode. FileDrop operates no relay, signalling server or cloud
storage, so the product stays free to operate no matter how many people use it.

## Why Tailscale and not a relay

A relay service would have to be paid for, hosted and maintained by someone, and
it would see users' traffic metadata. Tailscale already solves NAT traversal and
key distribution for the machines its users own, and its client runs on Linux,
Windows and Android. FileDrop therefore treats the tailnet as just another
network path and reuses its own TLS protocol on top of it.

## What FileDrop does and does not do

Does:

- Detect an active Tailscale interface and read the device's tailnet addresses.
- Ask the local daemon (`tailscale status --json`) which peers are online and
  what their addresses are.
- Unicast a normal FileDrop discovery probe to those peers, because broadcast
  does not cross a tailnet.
- Listen on the device's own tailnet address in addition to its LAN address, so
  incoming transfers work over either path with the same pairing code and
  session state.
- Label every discovered device as `LAN` or `Tailscale` in the interface.
- Fall back to a manually configured peer list when the daemon is unavailable or
  does not report a peer.

Does not:

- Ship, embed or bundle Tailscale.
- Ask for Tailscale credentials, auth keys or account access.
- Modify tailnet settings, ACLs or device approval.
- Use Tailscale's administrative API.
- Require MagicDNS: literal `100.x.y.z` addresses work too.
- Depend on any paid Tailscale feature.

## Tailscale plan requirements

Checked against <https://tailscale.com/pricing> on 2026-11-30:

| Personal plan | Value |
|---------------|-------|
| Price | $0, free forever, non-commercial use |
| Users | up to 6 |
| User devices (laptops, phones, desktops) | unlimited |
| Tagged resources | 50 included |
| MagicDNS, subnet routers, exit nodes | included |

FileDrop needs nothing beyond what Personal includes: two or more of your own
devices, on the same tailnet, with MagicDNS either on or off. Nothing in FileDrop
requires Standard, Premium or Enterprise.

## Setup

### 1. Install Tailscale on the devices

- **Windows:** <https://tailscale.com/download/windows> — the MSI installs the
  daemon and a tray app.
- **Linux:** use your distribution package (`tailscale` on Arch, Debian, Ubuntu,
  Fedora) or the static binaries from Tailscale.
- **Android:** install **Tailscale** from Google Play or F-Droid, then sign in.

Sign in to the same tailnet on every device. FileDrop never sees this login.

### 2. Verify the tailnet on each device

```bash
tailscale status
tailscale ip -4
```

On Windows, `tailscale status` is also available from
`C:\Program Files\Tailscale\tailscale.exe`. FileDrop finds the CLI automatically
at the standard install paths; set `FILEDROP_TAILSCALE_BIN` if it lives elsewhere.

FileDrop's own check:

```bash
filedrop --check-config
```

prints a `tailscale` line with one of:

- `active · <magicdns-name> · 100.x.y.z · N peers online`
- `installed but not connected`
- `unavailable · <reason>`
- `not detected (LAN only)`

### 3. Android specifics

The official Tailscale app uses Android's VPN service. FileDrop does not create a
VPN itself and does not request the VPN permission; it only observes the address
Tailscale assigns to the tun interface. Consequences worth knowing:

- Only one VPN can be active at a time on Android. If another VPN is connected,
  Tailscale is not, and FileDrop will show no tailnet address.
- Android may pause Tailscale in the background on battery-saving settings. Keep
  Tailscale exempt from battery optimisation if transfers fail when the screen is
  off.
- When Tailscale is connected, the phone's own tailnet address and port are shown
  on the Receive screen (`Tailscale 100.x.y.z:45998`), next to the LAN address.

### 4. Connect

1. Start FileDrop's receiver on the target device (Receive Files on Linux/Windows,
   Receive tab on Android). Note the pairing code.
2. On the sender, open Send Files. Tailnet peers appear in the device list marked
   `Tailscale`; LAN peers are marked `LAN`.
3. Select the device, enter the six-character code, choose files, confirm.
4. The receiver approves the transfer and files land in its receive folder.

If a peer does not appear, add it explicitly in `config.toml`:

```toml
tailscale_enabled = true
tailnet_peers = ["100.101.7.9", "desktop.my-tailnet.ts.net"]
```

On Android, use **manual address entry** with the peer's `100.x.y.z` address and
port `45998`; the app probes that address, pins the certificate it finds and then
pairs exactly as it does on a LAN.

## Networking details

- Tailscale assigns every node an address in `100.64.0.0/10` and an IPv6 address
  under `fd7a:115c:a1e0::/48`. FileDrop treats both as private overlay addresses.
- The transfer listener is bound to the LAN address and, when present, the
  device's own tailnet address. Nothing else is bound; the public internet cannot
  reach it.
- Discovery over a tailnet is unicast: FileDrop probes each online peer's
  `discovery_port` (default 45999) and validates the reply exactly like a LAN
  broadcast reply, including the 64-hex certificate fingerprint.
- Address changes are handled by re-reading daemon status every 60 seconds and
  probing every 5 seconds. Devices that stop answering disappear from the list
  after 15 seconds.
- Sleep and wake, daemon restarts and interface changes are absorbed by that
  loop; if Tailscale is down, FileDrop simply reports `unavailable` and LAN
  transfers continue.

## Security over a tailnet

Being on the same tailnet is not treated as authorisation:

- Every connection still pins the receiver's certificate fingerprint.
- Every session still needs a pairing code and explicit receiver approval.
- Every file is still SHA-256 verified before it is placed.
- Path traversal, reserved names and overwrite protection are unchanged.
- FileDrop never accepts a peer address outside private, link-local or tailnet
  ranges.

Tailscale's WireGuard encryption protects the path; FileDrop's TLS and approval
steps protect the transfer itself.

## Verified so far

What has actually been exercised in this repository:

- Parsing of real `tailscale status --json` output from Tailscale 1.104.2 on
  Linux, including peers, offline peers and a stopped daemon.
- Detection of a live `tailscale0` interface and its `100.86.217.106` address.
- A FileDrop receiver bound to both LAN and tailnet addresses, with a sender
  connecting over the tailnet address and completing a pinned, approved,
  SHA-256-verified transfer.

Not verified: two physically separate sites, Tailscale on real Windows hardware,
and Tailscale on a real Android device. Those are the next checks a user can
perform; report results in the issue tracker.
