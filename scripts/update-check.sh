#!/bin/sh
set -eu
if [ $# -ne 2 ]; then
  echo "usage: scripts/update-check.sh <update --check --json report> <install method>" >&2
  exit 2
fi
if [ "${GITHUB_EVENT_NAME:-}" = pull_request ]; then
  fresh='.status == "up_to_date" or (.status == "available" and (.latest_version | split(".") | map(tonumber)) > (.current_version | split(".") | map(tonumber)))'
else
  fresh='.status == "up_to_date"'
fi
jq -e --arg method "$2" ".method == \$method and ($fresh)" "$1"
