# Security policy

FileDrop moves files over the local network and stores received files in your
own folders. Security reports are welcome and are taken seriously.

## Supported versions

| Version | Supported |
|---------|-----------|
| 1.0.x   | yes       |

## Reporting a vulnerability

**Do not open a public issue for a security problem.**

Use GitHub's private reporting channel:

1. Open <https://github.com/pentestingisgreat-design/FileDrop/security/advisories/new>
   (repository → **Security** → **Report a vulnerability**), or
2. If private advisories are unavailable, contact the repository owner through
   the contact details on their GitHub profile.

Please include:

- FileDrop version (`filedrop --version` on Linux, Settings → About on Android),
- platform and OS version,
- what an attacker can achieve and the preconditions,
- reproduction steps or a proof of concept.

Do not include live pairing codes, tokens, private keys, or other people's data.

## What to expect

This is a small, volunteer-maintained project. Reports are acknowledged as soon
as practical; there is no paid bounty and no formal SLA. Fixes for confirmed
issues are released as patch versions and documented in
[CHANGELOG.md](CHANGELOG.md).

## Scope

In scope: network exposure, pairing and token handling, TLS pinning, path
traversal, overwrite protection, integrity verification, and organizer safety.

Out of scope: a compromised operating system, an attacker with your local user
account, denial of service on a LAN you do not trust, and the self-asserted
device names shown in approval prompts.

The full threat model is in [docs/SECURITY.md](docs/SECURITY.md).
