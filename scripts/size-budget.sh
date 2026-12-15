#!/bin/sh
set -eu
if [ $# -ne 2 ]; then
  echo "usage: scripts/size-budget.sh <target> <release binary>" >&2
  exit 2
fi
target=$1
binary=$2
budget="$(dirname "$0")/../packaging/size-budget.tsv"
row=$(awk -F '\t' -v target="$target" '$1 == target { print $2, $3 }' "$budget")
if [ -z "$row" ]; then
  echo "packaging/size-budget.tsv has no limit for $target" >&2
  exit 1
fi
baseline=${row% *}
limit=${row#* }
size=$(wc -c < "$binary" | tr -d ' ')
printf '%s release binary: %s bytes, %+d against the %s byte baseline, limit %s bytes (%s left)\n' \
  "$target" "$size" "$((size - baseline))" "$baseline" "$limit" "$((limit - size))"
if [ "$size" -gt "$limit" ]; then
  echo "$target is over its size limit; if the growth is intended, raise the limit in packaging/size-budget.tsv in the same pull request" >&2
  exit 1
fi
