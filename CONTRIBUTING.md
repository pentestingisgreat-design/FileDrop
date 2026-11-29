# Contributing to FileDrop

Thanks for taking the time to help. FileDrop is a small project with two native
clients that must keep speaking the same protocol.

## Before you start

- Read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) and
  [docs/PROTOCOL.md](docs/PROTOCOL.md).
- Search existing issues before opening a new one.
- For a large feature, open an issue first so the design can be discussed.

## Project layout

| Path | Contents |
|------|----------|
| `src/` | Linux TUI and networking (Rust) |
| `android/` | Android app (Kotlin, Compose) |
| `docs/` | Protocol, architecture, security, usage, testing |
| `tests/` | Rust integration tests over real sockets |
| `.github/workflows/` | CI and release automation |

## Development

Linux:

```bash
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
cargo run -- --check-config
```

Android:

```bash
cd android
./gradlew :app:testDebugUnitTest :app:assembleDebug
```

Both suites must pass before a pull request is ready.

## Protocol changes

The wire format is versioned. Changing request or response fields, adding
required fields, or altering semantics requires:

1. a protocol version bump where compatibility breaks,
2. updating both clients,
3. updating `docs/PROTOCOL.md`,
4. recording what was actually tested in `docs/COMPATIBILITY.md`.

Never describe an untested combination as working.

## Style

- Rust: `rustfmt` defaults, `clippy` clean with `-D warnings`.
- Kotlin: official Kotlin style, 4-space indentation, Compose idioms.
- Documentation: plain Markdown, no marketing claims, no invented benchmarks.
- Commits: imperative, scoped, for example `fix(android): keep saved folder
  across restarts`.

## Pull requests

- One logical change per pull request.
- Describe what you ran to verify the change, and what you could not run.
- Do not commit build output, APKs, keystores, tokens, personal paths or
  network details.

## Licensing

By contributing you agree that your contribution is licensed under the
[MIT License](LICENSE), matching the rest of the project.
