#!/usr/bin/env sh
set -eu

# Universal Linux installer for Folio (Zed-style)
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/folio-IDE/folio-desktop-app/develop/script/install.sh | sh

REPO="${FOLIO_REPO:-folio-IDE/folio-desktop-app}"
INSTALL_DIR="${FOLIO_INSTALL_DIR:-$HOME/.local/folio.app}"
BIN_DIR="${FOLIO_BIN_DIR:-$HOME/.local/bin}"
APPS_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
ICONS_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/scalable/apps"

arch="$(uname -m)"
case "$arch" in
  x86_64|amd64) target_arch="x86_64" ;;
  aarch64|arm64) target_arch="aarch64" ;;
  *)
    echo "Unsupported Linux architecture: $arch" >&2
    exit 1
    ;;
esac

asset="folio-linux-${target_arch}.tar.gz"
if [ -n "${FOLIO_VERSION:-}" ]; then
  base_url="https://github.com/${REPO}/releases/download/v${FOLIO_VERSION}"
else
  base_url="https://github.com/${REPO}/releases/latest/download"
fi
url="${base_url}/${asset}"
sums_url="${base_url}/SHA256SUMS.txt"

tmp_dir="$(mktemp -d)"
trap 'rm -rf "$tmp_dir"' EXIT

echo "Downloading Folio for linux-${target_arch}..."
if command -v curl >/dev/null 2>&1; then
  curl -fSL "$url" -o "$tmp_dir/$asset"
  curl -fSL "$sums_url" -o "$tmp_dir/SHA256SUMS.txt"
elif command -v wget >/dev/null 2>&1; then
  wget -qO "$tmp_dir/$asset" "$url"
  wget -qO "$tmp_dir/SHA256SUMS.txt" "$sums_url"
else
  echo "Either curl or wget is required to install Folio." >&2
  exit 1
fi

expected_hash="$(awk -v file="$asset" '$2 == file || $2 == ("*" file) { print $1; exit }' "$tmp_dir/SHA256SUMS.txt")"
if [ -z "$expected_hash" ]; then
  echo "Missing SHA-256 checksum for $asset in SHA256SUMS.txt." >&2
  exit 1
fi

if command -v sha256sum >/dev/null 2>&1; then
  actual_hash="$(sha256sum "$tmp_dir/$asset" | awk '{print $1}')"
elif command -v shasum >/dev/null 2>&1; then
  actual_hash="$(shasum -a 256 "$tmp_dir/$asset" | awk '{print $1}')"
else
  echo "Either sha256sum or shasum is required to verify Folio download." >&2
  exit 1
fi

if [ "$actual_hash" != "$expected_hash" ]; then
  echo "SHA-256 checksum mismatch for $asset." >&2
  exit 1
fi

rm -rf "$INSTALL_DIR"
mkdir -p "$INSTALL_DIR" "$BIN_DIR" "$APPS_DIR" "$ICONS_DIR"

tar -xzf "$tmp_dir/$asset" -C "$tmp_dir"
cp -R "$tmp_dir/folio-app/." "$INSTALL_DIR/"
chmod +x "$INSTALL_DIR/bin/folio-desktop"
ln -sf "$INSTALL_DIR/bin/folio-desktop" "$BIN_DIR/folio-desktop"
ln -sf "$INSTALL_DIR/bin/folio-desktop" "$BIN_DIR/folio"

cp "$INSTALL_DIR/share/applications/folio.desktop" "$APPS_DIR/folio-desktop.desktop"
cp "$INSTALL_DIR/share/icons/hicolor/scalable/apps/folio-desktop.svg" "$ICONS_DIR/folio-desktop.svg"

if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f "${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor" >/dev/null 2>&1 || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$APPS_DIR" >/dev/null 2>&1 || true
fi

echo "Folio installed successfully to $BIN_DIR/folio"
case ":$PATH:" in
  *":$BIN_DIR:"*) ;;
  *) echo "Add $BIN_DIR to your PATH to run 'folio' from any terminal." ;;
esac
