#!/bin/sh
set -eu

kimoyo=$1
here=$(cd "$(dirname "$0")" && pwd)
fixtures="$here/../tests/fixtures"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

"$kimoyo" video-remux "$fixtures/tiny-h264-aac.mp4" -o "$work/remux.mov" >/dev/null
"$kimoyo" video-converter "$fixtures/tiny-h264-aac.mp4" -o "$work/converted.mov" >/dev/null
"$kimoyo" video-mux "$fixtures/tiny-h264-aac.mp4" --audio "$fixtures/tiny-aac.m4a" -o "$work/muxed.mov" >/dev/null
"$kimoyo" video-remux "$fixtures/tiny-h264-aac.mp4" -o "$work/remux.mp4" >/dev/null

swiftc -O -suppress-warnings "$here/avfoundation-check.swift" -o "$work/avfoundation-check"
"$work/avfoundation-check" 30 "$work/remux.mov" "$work/converted.mov" "$work/muxed.mov" "$work/remux.mp4"
