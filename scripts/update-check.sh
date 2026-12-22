#!/bin/sh
set -eu
if [ $# -ne 2 ]; then
  echo "usage: scripts/update-check.sh <update --check --json report> <install method>" >&2
  exit 2
fi
source_version="$(grep -m1 '^version' "$(dirname "$0")/../Cargo.toml" 2>/dev/null | cut -d'"' -f2 || true)"
newer='(.status == "available" and (.latest_version | split(".") | map(tonumber)) > (.current_version | split(".") | map(tonumber)))'
if [ "${GITHUB_EVENT_NAME:-}" = pull_request ]; then
  fresh=".status == \"up_to_date\" or $newer"
else
  fresh=".status == \"up_to_date\" or (.current_version == \$source and $newer)"
fi
jq -e --arg method "$2" --arg source "$source_version" ".method == \$method and ($fresh)" "$1"
