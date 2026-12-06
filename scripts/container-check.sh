#!/usr/bin/env bash

check="kimoyo --version && test \"\$(echo Hello World | kimoyo kebab-case)\" = hello-world"
dev="${KIMOYO_DEV_BINARY:-}"
if [ -n "$dev" ]; then
  dev="$(cd "$(dirname "$dev")" && pwd)/$(basename "$dev")"
fi

run() {
  local image="$1" slug="$2" setup="$3" out
  echo "== $image"
  out="$(mktemp -d)"
  local mounts=(-v "$out:/out")
  if [ -n "${dir:-}" ]; then
    mounts+=(-v "$dir:/packages:ro")
  fi
  local update=true
  if [ -n "$dev" ]; then
    mounts+=(-v "$dev:/dev-kimoyo:ro")
    update="install -m 755 /dev-kimoyo /usr/bin/kimoyo && kimoyo update --check --json >/out/update.json"
  fi
  docker run --rm --network host --platform linux/amd64 "${mounts[@]}" "$image" sh -euc "$setup && $check && $update"
  if [ -n "$dev" ]; then
    jq -e --arg slug "$slug" '.method == $slug and .status == "up_to_date"' "$out/update.json"
  fi
  rm -rf "$out"
}
