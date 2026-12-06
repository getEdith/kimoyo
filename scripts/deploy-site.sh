#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
binary="${KIMOYO_BIN:-$root/target/release/kimoyo}"
dist="$root/site/dist"

rm -rf "$dist"
mkdir -p "$dist"
"$binary" docs "$dist/reference"
cp "$dist/reference/catalog.json" "$dist/catalog.json"
cp "$dist/reference/llms.txt" "$dist/llms.txt"
rm -rf "$dist/reference"
cp "$root/site/index.html" "$root/site/icon.svg" "$root/install.sh" "$dist/"
cp "$root/site/index.html" "$dist/404.html"

cd "$root/site"
wrangler deploy
