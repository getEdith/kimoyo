#!/usr/bin/env bash
set -uo pipefail

if [ $# -lt 3 ]; then
  echo "usage: publish-retry.sh <published check> <already-published pattern> <command...>" >&2
  exit 2
fi

check=$1
already=$2
shift 2
transient='(status|error|code)[^0-9]{0,20}5[0-9][0-9]|50[0-4] |Internal Server Error|Bad Gateway|Service Unavailable|Gateway Time-?out|ETIMEDOUT|ECONNRESET|ECONNREFUSED|EAI_AGAIN|socket hang up|timed out|Connection reset|Could not resolve host|network error'
delay=${PUBLISH_RETRY_DELAY:-30}
log=$(mktemp)
trap 'rm -f "$log"' EXIT

for attempt in 1 2 3; do
  if bash -c "$check" > /dev/null 2>&1; then
    echo "already published; nothing to do"
    exit 0
  fi
  if "$@" 2>&1 | tee "$log"; then
    exit 0
  fi
  if grep -qiE 'previously staged|staged version' "$log"; then
    echo "::error::the registry is holding a staged version for maintainer approval; approve it (npm stage list, then npm stage approve) or reject it, then rerun this job"
    exit 1
  fi
  if grep -qiE "$already" "$log"; then
    echo "the registry already has this version"
    exit 0
  fi
  if ! grep -qiE "$transient" "$log"; then
    echo "::error::publishing failed with a non-transient error; not retrying"
    exit 1
  fi
  if [ "$attempt" = 3 ]; then
    echo "::error::publishing still failed after 3 attempts"
    exit 1
  fi
  echo "::warning::publishing hit a server or network error (attempt $attempt of 3); retrying in $((attempt * delay)) s"
  sleep $((attempt * delay))
done
