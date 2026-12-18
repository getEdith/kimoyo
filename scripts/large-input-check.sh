#!/usr/bin/env bash
set -euo pipefail

if [ $# -lt 1 ]; then
  echo "usage: scripts/large-input-check.sh <kimoyo binary> [work folder]" >&2
  exit 2
fi

kimoyo=$1
work=${2:-$(mktemp -d)}
mkdir -p "$work"
source="$work/large.mkv"
wide=$((4 * 1024 * 1024 * 1024))

size_of() {
  if stat -f %z "$1" > /dev/null 2>&1; then
    stat -f %z "$1"
  else
    stat -c %s "$1"
  fi
}

if [ ! -f "$source" ] || [ "$(size_of "$source")" -le "$wide" ]; then
  ffmpeg -v error -nostdin -y \
    -f lavfi -i "nullsrc=size=3840x2160:rate=25,geq=random(1)*255:128:128" \
    -f lavfi -i "sine=frequency=440:sample_rate=48000" \
    -t 16 -c:v libx264 -preset ultrafast -qp 1 -pix_fmt yuv420p -g 25 \
    -c:a aac -b:a 128k -shortest "$source"
fi
bytes=$(size_of "$source")
echo "source: $bytes bytes"
if [ "$bytes" -le "$wide" ]; then
  echo "the source is not larger than 4 GiB; raise -t" >&2
  exit 1
fi

frames_of() {
  ffprobe -v error -select_streams v:0 -count_packets -show_entries stream=nb_read_packets -of csv=p=0 "$1"
}

duration_of() {
  ffprobe -v error -show_entries format=duration -of csv=p=0 "$1"
}

expected=$(frames_of "$source")

"$kimoyo" video-remux "$source" --output "$work/remuxed.mp4" --overwrite > /dev/null
remuxed=$(size_of "$work/remuxed.mp4")
echo "remuxed: $remuxed bytes, $(frames_of "$work/remuxed.mp4") of $expected frames"
test "$(frames_of "$work/remuxed.mp4")" = "$expected"
if [ "$remuxed" -le "$wide" ]; then
  echo "the remuxed MP4 is not larger than 4 GiB, so 64-bit chunk offsets were not exercised" >&2
  exit 1
fi
if [ "$(head -c $((64 * 1024 * 1024)) "$work/remuxed.mp4" | LC_ALL=C grep -ac co64)" = 0 ]; then
  echo "the remuxed MP4 has no co64 box" >&2
  exit 1
fi
duration=$(duration_of "$work/remuxed.mp4")
echo "remuxed: co64 chunk offsets, $duration s of $(duration_of "$source") s"
awk -v a="$duration" -v b="$(duration_of "$source")" 'BEGIN { d = a - b; if (d < 0) d = -d; exit !(d < 0.1) }'
ffmpeg -v error -nostdin -xerror -i "$work/remuxed.mp4" -map 0:v -f null -
ffmpeg -v error -nostdin -xerror -ss "$(awk -v d="$duration" 'BEGIN { print d - 0.5 }')" -i "$work/remuxed.mp4" -map 0:v -frames:v 1 -f null -
echo "remuxed: every frame decodes, and a seek 0.5 s before the end decodes"

"$kimoyo" video-compress "$source" --output "$work/compressed.mp4" --overwrite > /dev/null
echo "compressed: $(size_of "$work/compressed.mp4") bytes, $(frames_of "$work/compressed.mp4") of $expected frames"
test "$(frames_of "$work/compressed.mp4")" = "$expected"
ffmpeg -v error -nostdin -xerror -i "$work/compressed.mp4" -f null -

ffmpeg -v error -nostdin -y -f lavfi -i "color=c=gray:size=64x64" -frames:v 1 "$work/small.png"
cp "$work/small.png" "$work/large.png"
if [ -r /proc/meminfo ]; then
  memory=$(($(awk '/^MemTotal:/ {print $2}' /proc/meminfo) * 1024))
else
  memory=$(sysctl -n hw.memsize)
fi
truncate -s $((memory / 2 + 1)) "$work/large.png"
if "$kimoyo" image-metadata "$work/large.png" > "$work/refused.txt" 2>&1; then
  echo "image-metadata accepted a file larger than half of the RAM" >&2
  exit 1
fi
grep -q 'reads the whole file into memory' "$work/refused.txt"
echo "image-metadata refused: $(cat "$work/refused.txt")"
echo "large input check passed in $work"
