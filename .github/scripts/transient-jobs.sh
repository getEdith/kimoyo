#!/usr/bin/env bash
set -euo pipefail

repo=$1
run=$2
attempt=$3

service='not acquired by Runner|CreateArtifact|FinalizeArtifact|ArtifactService|twirp|Request timeout|Unable to download artifact|Cache service responded with 5[0-9][0-9]|ECONNRESET|socket hang up'
service_step='upload-artifact|download-artifact|actions/cache|rust-cache'

gh api "repos/$repo/actions/runs/$run/attempts/$attempt/jobs?per_page=100" \
  --jq '.jobs[] | select(.conclusion == "cancelled" or .conclusion == "failure") | [.id, .name] | @tsv' |
  while IFS=$'\t' read -r job name; do
    messages=$(gh api "repos/$repo/check-runs/$job/annotations" --jq '.[].message')
    if grep -q 'not acquired by Runner' <<<"$messages"; then
      printf 'transient\t%s\t%s\tno runner\n' "$job" "$name"
      continue
    fi
    steps=$(gh api "repos/$repo/actions/jobs/$job" --jq '.steps[] | select(.conclusion == "failure") | .name')
    if [ -z "$steps" ] && [ "$attempt" -lt 3 ] && grep -q 'lost communication with the server' <<<"$messages"; then
      printf 'transient\t%s\t%s\tlost runner\n' "$job" "$name"
      continue
    fi
    if [ -n "$steps" ] && ! grep -qviE "$service_step" <<<"$steps" && grep -qiE "$service" <<<"$messages"; then
      printf 'transient\t%s\t%s\tartifact or cache service\n' "$job" "$name"
      continue
    fi
    printf 'real\t%s\t%s\n' "$job" "$name"
  done
