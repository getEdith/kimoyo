#!/usr/bin/env bash
set -euo pipefail

channel=$1
reported=$2
policy=${3:-strict}

version=$(printf '%s\n' "$reported" | grep -oE '[0-9]+\.[0-9]+\.[0-9]+' | head -n 1 || true)
latest=$(gh release view --repo "$GITHUB_REPOSITORY" --json tagName --jq .tagName)
age=$(gh release view --repo "$GITHUB_REPOSITORY" --json publishedAt --jq '(now - (.publishedAt | fromdateiso8601)) | floor')
want=${latest#v}
summary=${GITHUB_STEP_SUMMARY:-/dev/null}

if [ ! -s "$summary" ]; then
  printf '| Channel | Version | Latest | Status |\n| --- | --- | --- | --- |\n' >> "$summary"
fi

if [ "$version" = "$want" ]; then
  printf '| %s | %s | %s | current |\n' "$channel" "$version" "$want" >> "$summary"
  exit 0
fi

if [ -n "$version" ] && [ "$(printf '%s\n%s\n' "$want" "$version" | sort -V | tail -n 1)" = "$version" ]; then
  printf '| %s | %s | %s | ahead of the latest release |\n' "$channel" "$version" "$want" >> "$summary"
  exit 0
fi

hours=$((age / 3600))
if [ "$policy" = strict ] && [ "$age" -gt 86400 ]; then
  printf '| %s | %s | %s | behind for %s h |\n' "$channel" "${version:-unknown}" "$want" "$hours" >> "$summary"
  echo "::error::$channel installs ${version:-an unknown version}, but $latest was published ${hours} hours ago"
  exit 1
fi

printf '| %s | %s | %s | behind (%s h since release) |\n' "$channel" "${version:-unknown}" "$want" "$hours" >> "$summary"
echo "::warning::$channel installs ${version:-an unknown version}, not $latest yet (${hours} hours after release)"
