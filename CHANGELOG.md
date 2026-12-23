# Changelog

All notable changes to Folio are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.2] - 2026-12-23

### Fixed

- Fixed Windows tab opening by stripping the `\\?\` verbatim prefix from canonicalized paths in `Workspace::resolve_existing_path`.
- Eliminated visible console/terminal popups on Windows during engine, LSP, and ACP toolchain probing and extraction (`CREATE_NO_WINDOW`), and replaced PowerShell `Expand-Archive` with native Windows `tar.exe` for `.zip` extraction.
- Added Windows ACP subprocess termination (`taskkill /F /T /PID`) in `AcpConnection::abort`, Windows clipboard image/file attachment reading, and Windows executable extension (`.exe`, `.cmd`, `.bat`, `.com`) and user bin directory resolution for agent CLIs.
- Added `windows-aarch64` target support for ACP and engine asset selection, and expanded CI to run `clippy` and tests on both `ubuntu-24.04` and `windows-latest`.

## [0.2.1] - 2026-12-23

### Fixed

- Fixed `Invalid cross-device link (os error 18)` during Linux portable `.tar.gz` self-updates when `/tmp` and `$HOME` reside on different filesystems, by staging extraction in the target parent directory with a backup-and-copy fallback.

## [0.2.0] - 2026-12-23

### Added

- Specialized Docs-as-Code authoring workflow centered on **Typst** and **Pandoc**, with hybrid Markdown (`{=typst}`) support and automated toolchain/font bootstrapping (`typst`, `pandoc`, and `Inter` via Fontsource).
- Data-driven **Style Packs** (`apa-7`, `ieee`, `report`, `article`, `book`, `blank`) with language and structure selection in the New Project modal.
- **Fontsource** font directory in Settings with category filtering, live `HoverCard` previews, and one-click local font installation.
- **Markdown | Typst** preview mode toggle for Markdown files and percentage `Progress` bars for LSP and Skills installation.
- Legacy multi-engine / Dual project detection to guide migration to the unified Typst + Pandoc structure.

### Changed

- Rendered PDF Studio preview pages natively through Typst without external Poppler (`pdftoppm`/`pdfinfo`) dependencies.
- Trimmed built-in engine registry to the Typst + Pandoc toolchain (`typst`, `pandoc`, `pandoc-crossref`, `typstyle`).

### Fixed

- Full Windows compatibility across terminal, agent, and file URI handling (removed hardcoded Unix `which`/`sh` assumptions, added `CREATE_NO_WINDOW`, and stripped Windows verbatim path prefixes).
- Embedded application icon in Windows executables and set Linux `app_id` with a 512x512 icon asset.
- Enforced strict SHA-256 checksum verification in `folio-updater` and `script/install.sh`, and validated release tag inputs in CI.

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
