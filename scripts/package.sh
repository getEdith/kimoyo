#!/usr/bin/env bash
set -euo pipefail

tag="${1:?usage: scripts/package.sh <tag> <out-dir>}"
out="${2:?usage: scripts/package.sh <tag> <out-dir>}"
version="${tag#v}"
repo="${KIMOYO_REPO:-getEdith/kimoyo}"
root="$(cd "$(dirname "$0")/.." && pwd)"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
assets="$(mktemp -d)"
trap 'rm -rf "$assets"' EXIT

gh release download "$tag" --repo "$repo" --dir "$assets" \
  --pattern kimoyo-macos-aarch64 --pattern kimoyo-macos-x86_64 \
  --pattern kimoyo-linux-aarch64 --pattern kimoyo-linux-x86_64 \
  --pattern kimoyo-windows-x86_64.exe --pattern SHA256SUMS

digest() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$@"
  else
    shasum -a 256 "$@"
  fi
}

sum_of() {
  local value
  value="$(awk -v name="$1" '$2 == name || $2 == "*" name { print $1 }' "$assets/SHA256SUMS")"
  if [ -z "$value" ]; then
    echo "package: $tag has no checksum for $1" >&2
    exit 1
  fi
  printf '%s' "$value"
}

(cd "$assets" && digest --check --ignore-missing SHA256SUMS >/dev/null)

render() {
  sed -e "s/@VERSION@/$version/g" \
    -e "s/@SHA256_MACOS_AARCH64@/$(sum_of kimoyo-macos-aarch64.tar.xz)/" \
    -e "s/@SHA256_MACOS_X86_64@/$(sum_of kimoyo-macos-x86_64.tar.xz)/" \
    -e "s/@SHA256_LINUX_AARCH64@/$(sum_of kimoyo-linux-aarch64.tar.xz)/" \
    -e "s/@SHA256_LINUX_X86_64@/$(sum_of kimoyo-linux-x86_64.tar.xz)/" \
    -e "s/@SHA256_WINDOWS_X86_64@/$(sum_of kimoyo-windows-x86_64.zip)/g" \
    -e "s/@SHA256_WINDOWS_X86_64_UPPER@/$(sum_of kimoyo-windows-x86_64.zip | tr '[:lower:]' '[:upper:]')/g" \
    -e "s/@RELEASE_DATE@/$release_date/g" \
    "$1" >"$2"
  if grep -n '@[A-Z0-9_]*@' "$2"; then
    echo "package: unrendered placeholder in $2" >&2
    exit 1
  fi
}

release_date="$(gh release view "$tag" --repo "$repo" --json publishedAt --jq '.publishedAt[0:10]')"
render "$root/packaging/homebrew/kimoyo.rb" "$out/kimoyo.rb"
render "$root/packaging/scoop/kimoyo.json" "$out/kimoyo.json"
mkdir -p "$assets/winget"
for manifest in "$root"/packaging/winget/*.yaml; do
  render "$manifest" "$assets/winget/$(basename "$manifest")"
done
(cd "$assets/winget" && zip -q -X -9 "$out/kimoyo-winget-manifests.zip" ./*.yaml)
mkdir -p "$assets/chocolatey/tools"
render "$root/packaging/chocolatey/kimoyo.nuspec" "$assets/chocolatey/kimoyo.nuspec"
render "$root/packaging/chocolatey/tools/chocolateyinstall.ps1" "$assets/chocolatey/tools/chocolateyinstall.ps1"
(cd "$assets/chocolatey" && zip -q -X -9 -r "$out/kimoyo-chocolatey.zip" kimoyo.nuspec tools)

for pair in x86_64:amd64 aarch64:arm64; do
  arch="${pair%%:*}"
  stage="$assets/stage-$arch"
  mkdir -p "$stage"
  install -m 755 "$assets/kimoyo-linux-$arch" "$stage/kimoyo"
  install -m 644 "$root/LICENSE" "$stage/LICENSE"
  for format in deb:.deb rpm:.rpm apk:.apk archlinux:.pkg.tar.zst; do
    (cd "$stage" && KIMOYO_ARCH="${pair#*:}" KIMOYO_VERSION="$version" \
      nfpm package --config "$root/packaging/nfpm.yaml" --packager "${format%%:*}" \
      --target "$out/kimoyo-$arch${format#*:}")
  done
done

cd "$out"
generated=(kimoyo-x86_64.* kimoyo-aarch64.* kimoyo.rb kimoyo.json kimoyo-winget-manifests.zip kimoyo-chocolatey.zip)
{
  printf '%s\n' "${generated[@]}" | awk 'NR == FNR { made[$0] = 1; next } { name = $2; sub(/^\*/, "", name); if (!(name in made)) print }' - "$assets/SHA256SUMS"
  digest "${generated[@]}"
} | sort -k2 >SHA256SUMS
ls -l "$out"
