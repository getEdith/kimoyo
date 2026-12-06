#!/bin/sh
set -eu

repo="pulkitxm/kimoyo"
dir="${KIMOYO_INSTALL_DIR:-$HOME/.local/bin}"

case "$(uname -s)" in
  Darwin) os="macos" ;;
  Linux) os="linux" ;;
  *) echo "kimoyo: unsupported OS $(uname -s); use npm i -g kimoyo or cargo install kimoyo" >&2; exit 1 ;;
esac

case "$(uname -m)" in
  arm64 | aarch64) arch="aarch64" ;;
  x86_64 | amd64) arch="x86_64" ;;
  *) echo "kimoyo: unsupported CPU $(uname -m)" >&2; exit 1 ;;
esac

binary="kimoyo-$os-$arch"
base="https://github.com/$repo/releases/latest/download"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

curl -fsSL "$base/SHA256SUMS" -o "$tmp/SHA256SUMS"

fetch() {
  echo "Downloading $1"
  curl -fsSL "$base/$1" -o "$tmp/$1"
  expected="$(grep " $1\$" "$tmp/SHA256SUMS" | cut -d' ' -f1)"
  if command -v sha256sum >/dev/null 2>&1; then
    actual="$(sha256sum "$tmp/$1" | cut -d' ' -f1)"
  else
    actual="$(shasum -a 256 "$tmp/$1" | cut -d' ' -f1)"
  fi
  if [ -z "$expected" ] || [ "$expected" != "$actual" ]; then
    echo "kimoyo: checksum mismatch for $1" >&2
    exit 1
  fi
}

fetch "$binary.tar.xz"
if ! tar -xJf "$tmp/$binary.tar.xz" -C "$tmp" kimoyo 2>/dev/null; then
  echo "This system cannot unpack .tar.xz (no xz); fetching the uncompressed binary instead"
  fetch "$binary"
  mv "$tmp/$binary" "$tmp/kimoyo"
fi

mkdir -p "$dir"
install -m 755 "$tmp/kimoyo" "$dir/kimoyo"
echo "Installed kimoyo to $dir/kimoyo"
case ":$PATH:" in
  *":$dir:"*) ;;
  *) echo "Add $dir to your PATH to run kimoyo." ;;
esac
echo "Connect your AI agents with: kimoyo mcp install"
