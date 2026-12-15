# Benchmarks

Kimoyo is meant to feel instant: a native binary that starts in milliseconds and does its work in-process, without booting an interpreter or spawning helper programs. This page explains what is measured and how to reproduce it. The current numbers are on the [benchmarks page](https://kimoyo.pulkit.page/benchmarks/), rendered from [`site/src/data/benchmarks.json`](https://github.com/getEdith/kimoyo/blob/main/site/src/data/benchmarks.json).

## What is measured

- **Binary size** of the release build for each platform: macOS Apple silicon and Intel, Linux arm64 and x86_64 (static, musl), and Windows x86_64. This is the whole install: there are no shared libraries, data files or runtimes next to it.
- **Startup**: wall time for the process to start, do trivial work and exit.
- **Tasks**: real jobs on real files, one per row, such as resizing a 4K JPEG, merging two 231-page PDFs, normalizing three minutes of audio, trimming a 1080p MP4 or hashing 256 MB.
- **Peak memory**: the maximum resident set size of the process during each task.
- **MCP server**: the `initialize` handshake, `tools/list`, a `search_tools` call and a `run_tool` call on a text tool, measured as round trips over stdio, plus the size in bytes of the compact `tools/list` response that an agent loads into its context.

## Method

- The release binary (`cargo build --release`), not a debug build. Debug builds are many times slower.
- Wall time measured from outside the process, so every task time includes process start and exit, not only the work.
- The median of 3 runs per task.
- Peak memory from `/usr/bin/time -l` on macOS (`maximum resident set size`).
- Inputs are ordinary files of realistic size, not synthetic best cases: camera-size JPEGs, long PDFs, minutes of audio, 100,000-row CSVs.
- Outputs are written to disk as in normal use, so file writing is included.

The `in <time>` that Kimoyo prints after each result, and the `elapsed_ms` field in `--json` output, measure only validation and the work inside the process. They are slightly lower than the wall times on the benchmarks page, which include process start.

## Reproduce it

The whole table comes from one script. It builds its own inputs with kimoyo (a 4K image, a 231-page PDF, three minutes of audio, a 100,000-row CSV and a 256 MB file), runs every task three times and writes the JSON the site renders:

```bash
cargo build --release
python3 scripts/bench.py target/release/kimoyo site/src/data/benchmarks.json
```

When ffmpeg is installed, the script also makes an MP3 and a 1080p MP4 for the MP3 and video rows. Kimoyo itself never needs it.

To time a single command by hand:

Build the release binary:

```bash
git clone https://github.com/getEdith/kimoyo
cd kimoyo
cargo build --release
ls -l target/release/kimoyo
```

Time a task three times and take the middle value. On macOS, `/usr/bin/time -l` prints both wall time and peak memory:

```bash
for run in 1 2 3; do
  /usr/bin/time -l target/release/kimoyo image-resize photo.jpg --width 1200 -o /tmp/resized.jpg 2>&1 \
    | grep -E "real|maximum resident"
done
```

On Linux, use `/usr/bin/time -v` and read `Elapsed (wall clock) time` and `Maximum resident set size`. [hyperfine](https://github.com/sharkdp/hyperfine) gives the same medians with less typing:

```bash
hyperfine --runs 3 'target/release/kimoyo image-resize photo.jpg --width 1200 -o /tmp/resized.jpg'
hyperfine --runs 3 'target/release/kimoyo pdf-merge a.pdf b.pdf -o /tmp/merged.pdf'
hyperfine --runs 3 'target/release/kimoyo file-hash big.bin --algorithm sha256'
```

You can create inputs with Kimoyo itself, for example a test PDF with `kimoyo text-to-pdf --text-file long.txt -o a.pdf` or mock data with the data tools, so a benchmark run needs nothing but the binary and your files.

To time the MCP handshake, pipe JSON-RPC messages into the server:

```bash
time (printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"bench","version":"1"}}}' \
  | target/release/kimoyo mcp > /dev/null)
```

```bash
printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"tools/list"}' | target/release/kimoyo mcp | wc -c
```

The second command prints the size of the compact tool list in bytes.

## Video compression against ffmpeg (Kimoyo 0.6.34)

`scripts/quality.py bench` compares `video-compress` at its default settings with ffmpeg's libx264 at `-preset medium -crf 26`, the CRF that matches Kimoyo's default quality in the [quality harness](https://github.com/getEdith/kimoyo/blob/main/scripts/quality.py) sweep. It encodes the five synthetic clips that harness uses (a static screen, a fast scroll, camera motion with light and heavy grain, and an animation, each 10 seconds of 1080p or 720p at 25 fps) plus a 30-second 3344x1962 screen recording made the way a browser records one (H.264 Baseline). For each clip and encoder it reports the median wall time of 3 runs, the peak resident memory, the output size, and PSNR and SSIM against the source, as a Markdown table on standard output and JSON in the report file:

```bash
cargo build --release
python3 scripts/quality.py bench /tmp/kimoyo-bench target/release/kimoyo /tmp/kimoyo-bench.json
```

It needs ffmpeg on `PATH` to make the clips, run the comparison and score both outputs. On macOS the browser-style clip is encoded with VideoToolbox, as a browser would; elsewhere libx264 Baseline stands in.

Kimoyo 0.6.34 on an idle Apple M4 Pro (14 cores, 24 GB) against ffmpeg 9.1 with libx264, median of 3 runs:

| Clip | Encoder | Time | Peak memory | Size | PSNR | SSIM |
| --- | --- | --- | --- | --- | --- | --- |
| screen-static | kimoyo | 0.9 s | 132 MiB | 25 KB | 52.94 dB | 0.9974 |
| screen-static | ffmpeg | 0.3 s | 894 MiB | 27 KB | 51.91 dB | 0.9974 |
| screen-scroll | kimoyo | 2.6 s | 150 MiB | 435 KB | 47.72 dB | 0.9948 |
| screen-scroll | ffmpeg | 0.6 s | 890 MiB | 564 KB | 49.92 dB | 0.9985 |
| camera-motion | kimoyo | 8.9 s | 173 MiB | 4.79 MB | 44.37 dB | 0.9875 |
| camera-motion | ffmpeg | 2.3 s | 947 MiB | 1.95 MB | 43.45 dB | 0.9870 |
| camera-grain | kimoyo | 51.3 s | 178 MiB | 13.19 MB | 33.99 dB | 0.7865 |
| camera-grain | ffmpeg | 3.8 s | 990 MiB | 4.99 MB | 33.96 dB | 0.7701 |
| animation | kimoyo | 6.0 s | 81 MiB | 5.69 MB | 38.49 dB | 0.9823 |
| animation | ffmpeg | 1.1 s | 463 MiB | 4.17 MB | 37.84 dB | 0.9854 |
| screen-chrome | kimoyo | 4.9 s | 959 MiB | 194 KB | 59.85 dB | 0.9999 |
| screen-chrome | ffmpeg | 4.9 s | 2649 MiB | 199 KB | 65.26 dB | 0.9999 |

## Reading the numbers

- Results depend on the machine, the disk and the input files. Compare runs on the same machine, and expect absolute numbers to differ on yours.
- Most tasks are dominated by decoding and encoding. Lossless operations, such as stripping EXIF without re-encoding or trimming an MP4 without touching its frames, are much faster than operations that decode pixels or samples.
- Memory is roughly proportional to the decoded size of the input: a 4K image needs a few tens of megabytes as raw pixels, while streaming work such as hashing or encrypting a large file stays small.

See [Architecture](architecture.md) for why there is no process spawning, and [Limitations](limitations.md) for what is not supported.
