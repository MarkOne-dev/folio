# Contributing to Folio

Thank you for your interest in contributing to Folio. This document outlines the workflow, coding standards, and verification steps for contributors.

## Getting Started

### Prerequisites

- **Rust** (stable toolchain, edition 2024 — see [Cargo.toml](Cargo.toml))
- **Git**
- **Linux system libraries** (on Linux): `pkg-config`, `libxkbcommon-dev`, `libxkbcommon-x11-dev`, `libwayland-dev`, `libxcb1-dev`, `libvulkan-dev`, `libssl-dev`, `libasound2-dev`, `libfontconfig1-dev`

### Building and Running Locally

```sh
git clone https://github.com/folio-IDE/folio-desktop-app.git
cd folio
cargo run -p folio-desktop
```

## Development Workflow

1. Branch from `develop`:
   ```sh
   git checkout develop
   git pull origin develop
   git checkout -b feat/your-feature-name
   ```
2. Keep changes focused and modular. Follow the existing crate boundaries under `crates/` and `apps/folio-desktop/`.
3. Format and lint your code before committing:
   ```sh
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets
   cargo test --workspace
   ```
4. Write clear commit messages (for example, `feat(desktop): ...`, `fix(vcs): ...`, `docs: ...`).
5. Open a Pull Request targeting `develop`.

## Reporting Bugs and Requesting Features

- Use the GitHub issue templates under `.github/ISSUE_TEMPLATE/` when filing bug reports or feature requests.
- For security vulnerabilities, do not open a public issue; follow the instructions in [SECURITY.md](SECURITY.md).

## License

By contributing to Folio, you agree that your contributions will be dual-licensed under the [MIT License](LICENSE-MIT) and the [Apache License, Version 2.0](LICENSE-APACHE).
