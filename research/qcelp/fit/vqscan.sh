#!/bin/bash
cd "$(dirname "$0")/../probe" && mkdir -p vq && cd vq
Q=../../proto/target/release/qproto
base=(56 89 126 17 13)
sizes=(64 128 128 64 64)
for book in 0 1 2 3 4; do
  for ((i=0; i<${sizes[$book]}; i++)); do
    codes=("${base[@]}"); codes[$book]=$i
    name="b${book}_$i"
    echo "half lspv=$(IFS=,; echo "${codes[*]}") plag=0 cbgain=8 cbindex=0 x=2" > $name.txt
    $Q craft $name.txt $name.qcp
    ffmpeg -v error -i $name.qcp -c:a pcm_f32le -f f32le $name.f32 -y
    r=$($Q $name.qcp $name.f32 | grep -oE "rates [^ ]+ [^ ]+|snr [-0-9.]+ dB" | tr '\n' ' ')
    echo "$book $i $r"
  done
done
