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

asset="kimoyo-$os-$arch.tar.xz"
url="https://github.com/$repo/releases/latest/download/$asset"
sums="https://github.com/$repo/releases/latest/download/SHA256SUMS"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

echo "Downloading $asset"
curl -fsSL "$url" -o "$tmp/$asset"
curl -fsSL "$sums" -o "$tmp/SHA256SUMS"

expected="$(grep " $asset\$" "$tmp/SHA256SUMS" | cut -d' ' -f1)"
if command -v sha256sum >/dev/null 2>&1; then
  actual="$(sha256sum "$tmp/$asset" | cut -d' ' -f1)"
else
  actual="$(shasum -a 256 "$tmp/$asset" | cut -d' ' -f1)"
fi
if [ -z "$expected" ] || [ "$expected" != "$actual" ]; then
  echo "kimoyo: checksum mismatch for $asset" >&2
  exit 1
fi

if ! tar -xJf "$tmp/$asset" -C "$tmp" kimoyo; then
  echo "kimoyo: could not unpack $asset; install xz (the xz-utils package) and try again" >&2
  exit 1
fi

mkdir -p "$dir"
install -m 755 "$tmp/kimoyo" "$dir/kimoyo"
echo "Installed kimoyo to $dir/kimoyo"
case ":$PATH:" in
  *":$dir:"*) ;;
  *) echo "Add $dir to your PATH to run kimoyo." ;;
esac
echo "Connect your AI agents with: kimoyo mcp install"
