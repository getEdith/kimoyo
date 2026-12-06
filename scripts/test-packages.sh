#!/usr/bin/env bash
set -euo pipefail

dir="$(cd "${1:?usage: scripts/test-packages.sh <dir>}" && pwd)"
check="kimoyo --version && test \"\$(echo Hello World | kimoyo kebab-case)\" = hello-world"

run() {
  echo "== $1"
  docker run --rm --platform linux/amd64 -v "$dir:/packages:ro" "$1" sh -euc "$2 && $check"
}

run debian:stable-slim 'apt-get update -qq && apt-get install -y -qq /packages/kimoyo-linux-x86_64.deb'
run ubuntu:24.04 'apt-get update -qq && apt-get install -y -qq /packages/kimoyo-linux-x86_64.deb'
run fedora:latest 'dnf install -y -q /packages/kimoyo-linux-x86_64.rpm'
run alpine:latest 'apk add --allow-untrusted /packages/kimoyo-linux-x86_64.apk'
run archlinux:latest 'pacman -U --noconfirm /packages/kimoyo-linux-x86_64.pkg.tar.zst'
