#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
binary="${KIMOYO_BIN:-$root/target/release/kimoyo}"

if [ ! -x "$binary" ]; then
  echo "kimoyo binary not found at $binary; run cargo build --release or set KIMOYO_BIN" >&2
  exit 1
fi

KIMOYO_BIN="$(cd "$(dirname "$binary")" && pwd)/$(basename "$binary")"
export KIMOYO_BIN

cd "$root/site"
npm ci
npm run build
wrangler deploy
