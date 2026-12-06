#!/usr/bin/env bash
set -euo pipefail

dir="$(cd "${1:?usage: scripts/test-packages.sh <dir>}" && pwd)"
# shellcheck source=scripts/container-check.sh
. "$(dirname "$0")/container-check.sh"

run debian:stable-slim apt 'apt-get update -qq && apt-get install -y -qq /packages/kimoyo-x86_64.deb'
run ubuntu:24.04 apt 'apt-get update -qq && apt-get install -y -qq /packages/kimoyo-x86_64.deb'
run fedora:latest dnf 'dnf install -y -q /packages/kimoyo-x86_64.rpm'
run alpine:latest apk 'apk add --allow-untrusted /packages/kimoyo-x86_64.apk'
run archlinux:latest pacman 'pacman -U --noconfirm /packages/kimoyo-x86_64.pkg.tar.zst'
