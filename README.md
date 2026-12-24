<div align="center">

  <img src="packaging/icons/folio.svg" alt="Folio Logo" width="112" height="112">

  # Folio

  <p><em>A GPU-accelerated desktop IDE for Markdown + Typst technical writing powered by Pandoc — built in Rust with GPUI.</em></p>

  <p>
    <a href="https://github.com/folio-IDE/folio-desktop-app/releases/latest">
      <img src="https://img.shields.io/github/v/release/folio-IDE/folio-desktop-app?style=flat-square&color=2563eb&label=release" alt="Latest Release">
    </a>
    <a href="https://github.com/folio-IDE/folio-desktop-app/actions/workflows/ci.yml">
      <img src="https://img.shields.io/github/actions/workflow/status/folio-IDE/folio-desktop-app/ci.yml?branch=develop&style=flat-square&label=CI" alt="CI Status">
    </a>
    <a href="https://github.com/folio-IDE/folio-desktop-app/actions/workflows/release.yml">
      <img src="https://img.shields.io/github/actions/workflow/status/folio-IDE/folio-desktop-app/release.yml?style=flat-square&label=release%20pipeline" alt="Release Pipeline">
    </a>
    <img src="https://img.shields.io/badge/rust-1.85%2B-f97316?style=flat-square&logo=rust&logoColor=white" alt="Rust 1.85+">
    <a href="#license">
      <img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-10b981?style=flat-square" alt="License: MIT OR Apache-2.0">
    </a>
  </p>

</div>

<!--
  Tip: When you capture a workspace screenshot, save it to docs/assets/preview-dark.png
  and uncomment the block below:

<div align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/preview-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/preview-light.png">
    <img src="docs/assets/preview-dark.png" alt="Folio IDE Preview" width="100%">
  </picture>
</div>
-->

---

## Features

- **Native GPU Performance** — Built from the ground up in **Rust** on top of **GPUI** (`gpui-kit`) with zero Electron overhead, instant startup, and crisp 120fps rendering.
- **Typst + Pandoc Authoring** — Write clean **Markdown** (`.md`) chapters with embedded raw `{=typst}` blocks, converted seamlessly via **Pandoc** and compiled with **Typst** using a centralized `templates/style.typ` design system.
- **PDF Studio** — Virtualized on-demand page rasterization, interactive text selection, hierarchical document outline, live compilation latency metrics, and background PDF export with real-time progress and desktop notifications.
- **Zed-Style LSP & Diagnostics** — Native autocomplete, hover previews, go-to-definition, overview ruler ticks, and a virtualized diagnostics panel grouped by file with severity filters and click-to-jump navigation.
- **Agentic Workspace (ACP)** — Integrated AI agent panel with per-workspace thread persistence, discoverable skills, voice input, and one-click *Send to Agent* from diagnostics.
- **Integrated Git & Terminal** — Built-in commit graph, diff viewer, branch switcher in the title bar, and multi-tab PTY terminal.

---

## Installation

Pre-built installers for **Linux**, **macOS**, and **Windows** are published automatically on the [GitHub Releases](https://github.com/folio-IDE/folio-desktop-app/releases/latest) page.

### Linux

**Universal Installer (Recommended — Zed-style):**
```sh
curl -fsSL https://raw.githubusercontent.com/folio-IDE/folio-desktop-app/develop/script/install.sh | sh
```
Installs `folio` into `~/.local/folio.app`, links `~/.local/bin/folio`, and registers the `.desktop` entry and application icon.

**Distribution Packages (from [Releases](https://github.com/folio-IDE/folio-desktop-app/releases/latest)):**
- **Debian / Ubuntu / Linux Mint:** Download the `.deb` package and install with `sudo apt install ./folio_*.deb`.
- **Fedora / RHEL / openSUSE:** Download the `.rpm` package and install with `sudo dnf install ./folio-*.rpm`.
- **Universal Portable:** Download the `.AppImage` (`chmod +x Folio-*.AppImage && ./Folio-*.AppImage`) or `.tar.gz`.
- **Arch Linux:** Use the release `PKGBUILD` attached to each release (or [`packaging/arch/PKGBUILD`](packaging/arch/PKGBUILD)):
  ```sh
  makepkg -si
  ```

### macOS

- Download the `.dmg` for **Apple Silicon** (`aarch64`) or **Intel** (`x86_64`) from [Releases](https://github.com/folio-IDE/folio-desktop-app/releases/latest), open it, and drag **Folio** into **Applications**.

### Windows

- Download the **NSIS Setup** (`.exe`) or **Windows Installer** (`.msi`) from [Releases](https://github.com/folio-IDE/folio-desktop-app/releases/latest) and run the installer.

---

## Building from Source

### Prerequisites

- **Rust `1.85+`** ([rustup.rs](https://rustup.rs/))
- **Linux system libraries** (Debian/Ubuntu):
  ```sh
  sudo apt-get update && sudo apt-get install -y \
    pkg-config libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
    libxcb1-dev libvulkan-dev libssl-dev libasound2-dev libfontconfig1-dev
  ```
- **Arch Linux:** `sudo pacman -S --needed pkgconf libxkbcommon libxkbcommon-x11 wayland libxcb vulkan-icd-loader openssl alsa-lib fontconfig`
- **macOS / Windows:** Standard Xcode Command Line Tools (macOS) or Visual Studio C++ Build Tools (Windows).

### Run & Test

```sh
git clone https://github.com/folio-IDE/folio-desktop-app.git
cd folio

# Run the desktop application
cargo run -p folio-desktop

# Run clippy (pedantic) and workspace tests
cargo clippy --workspace --tests -- -D clippy::all -W clippy::pedantic -D warnings
cargo test --workspace
```

---

## Workspace Architecture

Folio is structured as a modular Rust workspace following Clean Architecture & DDD bounded contexts:

| Crate | Responsibility |
| :--- | :--- |
| [`apps/folio-desktop`](apps/folio-desktop) | GPUI desktop shell, multi-window management, views, and keybindings |
| [`crates/folio-kernel`](crates/folio-kernel) | Core domain primitives, document IDs, severity types, and error abstractions |
| [`crates/folio-authoring`](crates/folio-authoring) | Workspace management, project scaffolding, file tree, and Typst/PDF studio engine |
| [`crates/folio-intelligence`](crates/folio-intelligence) | LSP client lifecycle, diagnostics unification, and editor intelligence |
| [`crates/folio-agent`](crates/folio-agent) | Agent Client Protocol (ACP) integration, thread store, and skill discovery |
| [`crates/folio-extensions`](crates/folio-extensions) | Document engine registry, LSP registry, and Zed icon/color theme loaders |
| [`crates/folio-settings`](crates/folio-settings) | TOML configuration (`settings.toml`, `.folio/pdf.toml`) and EN/ES i18n catalogs |
| [`crates/folio-vcs`](crates/folio-vcs) | Git CLI provider, status, commit graph layout, and diff inspection |
| [`crates/folio-terminal`](crates/folio-terminal) | Cross-platform PTY session management (`portable-pty` + `alacritty_terminal`) |

---

## Contributing

Contributions are welcome!

1. Fork the repository and branch from `develop`:
   ```sh
   git checkout -b feat/my-change develop
   ```
2. Ensure formatting, pedantic clippy lints, and tests pass:
   ```sh
   cargo clippy --workspace --tests -- -D clippy::all -W clippy::pedantic -D warnings
   cargo test --workspace
   ```
3. Open a Pull Request targeting `develop`.

---

## License

Folio is dual-licensed under either of:

- **MIT License** ([LICENSE-MIT](LICENSE-MIT))
- **Apache License, Version 2.0** ([LICENSE-APACHE](LICENSE-APACHE))

at your option.
