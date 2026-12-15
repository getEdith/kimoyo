#!/usr/bin/env bash
set -euo pipefail

base="${1:?usage: scripts/test-repos.sh <base-url>}"
# shellcheck source=scripts/container-check.sh
. "$(dirname "$0")/container-check.sh"

apt_setup="apt-get update -qq && apt-get install -y -qq curl ca-certificates >/dev/null
install -d -m 0755 /etc/apt/keyrings
curl -fsSL $base/apt/kimoyo.asc -o /etc/apt/keyrings/kimoyo.asc
echo \"deb [signed-by=/etc/apt/keyrings/kimoyo.asc] $base/apt stable main\" >/etc/apt/sources.list.d/kimoyo.list
apt-get update -qq && apt-get install -y -qq kimoyo"
run debian:stable-slim apt "$apt_setup"
run ubuntu:24.04 apt "$apt_setup"
run ubuntu:22.04 apt "$apt_setup"

rpm_setup="curl -fsSL $base/rpm/kimoyo.repo -o /etc/yum.repos.d/kimoyo.repo && dnf install -y -q kimoyo"
run fedora:latest dnf "$rpm_setup"
run rockylinux:9 dnf "$rpm_setup"
run opensuse/leap:15.6 zypper "zypper -q --non-interactive modifyrepo --disable --all && zypper -q --non-interactive --gpg-auto-import-keys addrepo $base/rpm/kimoyo.repo && zypper -q --non-interactive --gpg-auto-import-keys install kimoyo"

run alpine:latest apk "wget -qO /etc/apk/keys/kimoyo.rsa.pub $base/apk/kimoyo.rsa.pub
echo $base/apk >>/etc/apk/repositories
apk add -q kimoyo"
