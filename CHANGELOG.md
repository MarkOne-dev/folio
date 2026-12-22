# Changelog

All notable changes to Folio are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.1] - 2026-12-22

### Added

- In-app one-click auto-updater (`folio-updater`) connected to GitHub Releases with SHA-256 verification and automatic relaunch on Linux, macOS, and Windows.
- Top-right update notifications with **Update & Restart**, manual **Check for Updates...** command, and **Check for updates automatically** setting.

### Fixed

- Cleaned GitHub Release assets to publish only platform installers, portable Linux archives, and `SHA256SUMS.txt`.
- Aligned Linux `.desktop` binary and icon paths (`folio-desktop`) across `install.sh` and `PKGBUILD`.

## [0.1.0] - 2026-12-22

### Added

- Multi-engine authoring support for Typst, LaTeX (Tectonic / TeX), and Markdown with live preview and PDF Studio export.
- Integrated LSP client with inline diagnostics, bulk diagnostic copying, hover documentation, and missing-LSP install prompts.
- Git integration with branch switcher, repository status, and inline Git blame on the active cursor line.
- Project switcher, workspace trust / restricted mode, integrated terminal, command palette, and ACP AI agent panel.
- Light and dark themes, Zed-compatible theme and icon catalogs, customizable typography, and cross-platform title bar window controls.
- Automated release packaging for Linux (`.deb`, `.rpm`, `.AppImage`, `.tar.gz`, `PKGBUILD`), macOS (`.dmg`), and Windows (`.exe`, `.msi`).
