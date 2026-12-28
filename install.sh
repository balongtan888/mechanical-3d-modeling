#!/usr/bin/env bash
# Mechanical 3D Modeling (mechanical3d) one-line installer for Linux / macOS.
#
#   curl -fsSL https://raw.githubusercontent.com/balongtan888/mechanical-3d-modeling/main/install.sh | bash
#
# Environment overrides:
#   MECHANICAL3D_VERSION=v0.1.0     install a specific release tag
#   MECHANICAL3D_INSTALL=/path/bin  install directory (default: ~/.local/bin)
#   MECHANICAL3D_FROM_SOURCE=1      build from source with cargo instead of downloading a release
set -euo pipefail

REPO="${MECHANICAL3D_REPO:-balongtan888/mechanical-3d-modeling}"
VERSION="${MECHANICAL3D_VERSION:-latest}"
INSTALL_DIR="${MECHANICAL3D_INSTALL:-$HOME/.local/bin}"
BIN="mechanical3d"

info() { printf '\033[1;34m[mechanical3d]\033[0m %s\n' "$*"; }
err()  { printf '\033[1;31m[mechanical3d]\033[0m %s\n' "$*" >&2; exit 1; }

os="$(uname -s | tr '[:upper:]' '[:lower:]')"
arch="$(uname -m)"
case "$os" in
  linux)  os_tag="linux" ;;
  darwin) os_tag="macos" ;;
  *) err "unsupported OS: $os (use install.ps1 on Windows, or cargo install)" ;;
esac
case "$arch" in
  x86_64|amd64) arch_tag="x86_64" ;;
  aarch64|arm64) arch_tag="aarch64" ;;
  *) err "unsupported architecture: $arch (build from source with MECHANICAL3D_FROM_SOURCE=1)" ;;
esac

mkdir -p "$INSTALL_DIR"

if [ "${MECHANICAL3D_FROM_SOURCE:-0}" = "1" ] || ! command -v curl >/dev/null 2>&1; then
  command -v cargo >/dev/null 2>&1 || err "cargo not found; install Rust from https://rustup.rs first"
  info "building from source (cargo install --git https://github.com/$REPO)"
  cargo install --git "https://github.com/$REPO" --bin "$BIN" --root "$(dirname "$INSTALL_DIR")" --locked
else
  if [ "$VERSION" = "latest" ]; then
    ASSET="${BIN}-${os_tag}-${arch_tag}.tar.gz"
    URL="https://github.com/$REPO/releases/latest/download/$ASSET"
  else
    ASSET="${BIN}-${VERSION}-${os_tag}-${arch_tag}.tar.gz"
    URL="https://github.com/$REPO/releases/download/${VERSION}/$ASSET"
  fi
  tmp="$(mktemp -d)"
  trap 'rm -rf "$tmp"' EXIT
  info "downloading $URL"
  if curl -fsSL "$URL" -o "$tmp/$ASSET"; then
    tar -xzf "$tmp/$ASSET" -C "$tmp"
    if [ -f "$tmp/$BIN" ]; then
      install -m 0755 "$tmp/$BIN" "$INSTALL_DIR/$BIN"
    elif [ -f "$tmp/${ASSET%.tar.gz}/$BIN" ]; then
      install -m 0755 "$tmp/${ASSET%.tar.gz}/$BIN" "$INSTALL_DIR/$BIN"
    else
      err "archive did not contain the mechanical3d binary"
    fi
  else
    info "no prebuilt release asset found; falling back to building from source"
    command -v cargo >/dev/null 2>&1 || err "cargo not found; install Rust from https://rustup.rs first"
    cargo install --git "https://github.com/$REPO" --bin "$BIN" --root "$(dirname "$INSTALL_DIR")" --locked
  fi
fi

case ":$PATH:" in
  *":$INSTALL_DIR:"*) ;;
  *) info "note: $INSTALL_DIR is not on your PATH. Add this to your shell profile:"
     printf '    export PATH="%s:$PATH"\n' "$INSTALL_DIR" ;;
esac

info "installed $("$INSTALL_DIR/$BIN" version 2>/dev/null || echo "$BIN")"
info "try: mechanical3d formats && mechanical3d create --example -o mounting_plate.step --mesh mounting_plate.stl"