#!/usr/bin/env bash
set -euo pipefail

version="${1:?usage: scripts/publish-npm.sh <version> [--dry-run]}"
dry_run="${2:-}"
root="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

gh release download "v${version}" --repo pulkitxm/kimoyo --dir "$work/assets" --pattern 'kimoyo-*'

publish() {
  local name
  name="$(node -p "require('$1/package.json').name")"
  if [ "$dry_run" != "--dry-run" ] && npm view "$name@$version" version >/dev/null 2>&1; then
    echo "$name@$version is already published"
    return
  fi
  local args=(publish --access public)
  if [ "$dry_run" = "--dry-run" ]; then
    args+=(--dry-run)
  fi
  if [ -n "${NPM_OTP:-}" ]; then
    args+=(--otp "$NPM_OTP")
  fi
  if [ -n "${NPM_PROVENANCE:-}" ]; then
    args+=(--provenance)
  fi
  npm "${args[@]}" "$1"
}

while read -r npm_name asset os cpu exe; do
  dir="$work/$npm_name"
  mkdir -p "$dir/bin"
  case "$asset" in
    *.zip) unzip -q -o "$work/assets/$asset" "kimoyo$exe" -d "$dir/bin" ;;
    *) tar -xJf "$work/assets/$asset" -C "$dir/bin" "kimoyo$exe" ;;
  esac
  chmod 755 "$dir/bin/kimoyo$exe"
  cat >"$dir/package.json" <<JSON
{
  "name": "$npm_name",
  "version": "$version",
  "description": "The kimoyo binary for $os $cpu",
  "repository": { "type": "git", "url": "git+https://github.com/pulkitxm/kimoyo.git" },
  "homepage": "https://kimoyo.pulkit.page",
  "license": "MIT",
  "os": ["$os"],
  "cpu": ["$cpu"],
  "files": ["bin"],
  "preferUnplugged": true
}
JSON
  publish "$dir"
done <<'TABLE'
kimoyo-darwin-arm64 kimoyo-macos-aarch64.tar.xz darwin arm64
kimoyo-darwin-x64 kimoyo-macos-x86_64.tar.xz darwin x64
kimoyo-linux-arm64 kimoyo-linux-aarch64.tar.xz linux arm64
kimoyo-linux-x64 kimoyo-linux-x86_64.tar.xz linux x64
kimoyo-win32-x64 kimoyo-windows-x86_64.zip win32 x64 .exe
TABLE

main="$work/kimoyo"
cp -R "$root/npm/kimoyo" "$main"
cp "$root/README.md" "$main/README.md"
node -e '
const fs = require("fs");
const file = process.argv[1];
const version = process.argv[2];
const pkg = JSON.parse(fs.readFileSync(file, "utf8"));
pkg.version = version;
for (const name of Object.keys(pkg.optionalDependencies)) pkg.optionalDependencies[name] = version;
fs.writeFileSync(file, JSON.stringify(pkg, null, 2) + "\n");
' "$main/package.json" "$version"
publish "$main"
