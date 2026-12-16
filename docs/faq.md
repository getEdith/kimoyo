# FAQ

Short answers to the questions people ask most about Kimoyo: privacy, size, speed, platforms, file handling, scripting and AI agents. Each answer links to the page with the details.

## Is anything uploaded?

No. Every tool runs on your machine, inside the Kimoyo binary, and works offline. Files are read from and written to your disk and nothing is sent anywhere. Kimoyo touches the network only when you install or update it, and when you run the [`http-client`](tools/developer.md#http-client) tool, which requests exactly the URL you give it.

## Does Kimoyo collect telemetry?

No. There is no telemetry, analytics, crash reporting or background update check. The HTTP client in the binary is used only by `kimoyo update` and the `http-client` tool, and only when you run them. Apart from the package manager that `kimoyo update` calls, the only external program Kimoyo starts is the `claude` command, when `kimoyo mcp install` adds the server to Claude Code. The MCP server also runs `jq` in a second copy of itself, so a runaway jq program cannot take the server down.

## Why doesn't it need ffmpeg or ImageMagick?

Every format is handled by a pure-Rust crate linked into the binary: `image` and `resvg` for images and SVG, `lopdf` and `hayro` for PDF, `symphonia` for audio decoding, its own MP4 box parser for video containers, and so on. Nothing shells out to ffmpeg, ImageMagick, Ghostscript, qpdf, Python or Node, so there is nothing else to install and no version mismatch to debug. The trade-off is that a format with no mature pure-Rust implementation is not supported; see [Limitations](limitations.md).

## How big is it?

About 19 MB on macOS Apple silicon, and 20 to 26 MB on the other platforms. That single file holds every tool, their schemas, the MCP server and the embedded Geist fonts.

## Which platforms are supported?

Prebuilt binaries exist for macOS on Apple silicon and Intel, Linux on x86_64 and arm64 (statically linked, so Alpine works too) and Windows on x86_64. Anything else can build from source with `cargo install kimoyo`. See [Installation](installation.md#supported-platforms).

## Why is it fast?

It is native code that starts in about 14 ms, with no interpreter, no runtime to boot and no child processes to spawn per file. Batch tools process many inputs in one run. [Benchmarks](benchmarks.md) has measured numbers.

## How many tools are there, and what are aliases?

Several hundred tools across 12 categories, plus several hundred aliases; `kimoyo --help` prints the exact counts for your version, and the [tool reference](tools/README.md) lists them all. An alias is another name for a tool, often the name people search for, and some aliases preset arguments. For example `jpg-to-png` is `image-convert` with `format` set to `png`:

```text
$ kimoyo describe jpg-to-png
jpg-to-png (image)
Convert JPEG photos to PNG
Alias of image-convert
  preset format = png
```

`kimoyo list` shows only the tools, `kimoyo search <words>` also matches aliases, and `kimoyo describe <alias>` tells you what an alias maps to. The [tool reference](tools/README.md) lists every tool with its aliases.

## Will it overwrite my files?

Not unless you ask it to. Without `-o`, output goes next to the input with a descriptive suffix (`photo-resized.jpg`), and if that name exists Kimoyo picks `photo-resized-2.jpg` instead. Input files are never modified in place. If you pass `-o` with a file path, that file is written as given, replacing whatever was there. See [Troubleshooting](troubleshooting.md#the-output-file-did-not-overwrite-the-old-one).

## How do I use it in scripts?

Add `--json` to any command for structured output on standard output, and check the exit code: `0` success, `1` the tool failed, `2` invalid arguments. With `--json`, errors are also JSON (`{"error": "..."}`). Text arguments can be piped on standard input or read with `--<name>-file`, and many tools take several input files at once.

```bash
kimoyo image-resize photos/*.jpg --width 1200 -o resized/ --json
```

[CLI reference](cli.md) covers the conventions and [Recipes](recipes.md) has worked examples.

## How do I use it with AI agents?

```bash
kimoyo mcp install
```

This adds a `kimoyo` MCP server to Claude Code, Codex, Cursor, VS Code, Windsurf and Gemini CLI, whichever are installed. For any other client, `kimoyo mcp install --print` prints the JSON to paste. The agent then reaches every tool through three MCP tools: `search_tools`, `describe_tool` and `run_tool`. See [MCP server](mcp.md) and [Agent setup](agents.md).

## Why does the MCP server expose only four tools?

Hundreds of tool schemas would fill an agent's context window before it did any work, and some clients cap how many tools a server may offer. In compact mode the agent searches for a tool, reads that one schema and runs it, so it pays only for what it uses. The fourth tool, `run_pipeline`, chains several tools in one call. If you want tools exposed directly, pass `--tools all`, a list of categories (`--tools pdf,image`) or tool names (`--tools image-resize,pdf-merge`), to `kimoyo mcp` or `kimoyo mcp install`.

## Can it re-encode, resize or extract frames from video?

Yes. Kimoyo reads MP4, MOV, M4V, 3GP, fragmented MP4, MKV, WebM, AVI, MPEG transport streams (`.ts`, `.m2ts`, `.mts`), MPEG program streams (`.mpg`, `.vob`), Ogg (`.ogv`) and raw DV (`.dv`), decodes
H.264,
HEVC,
AV1,
VP8,
VP9,
MPEG-1,
MPEG-2,
MPEG-4 Part 2 (Xvid, DivX),
H.263 (phone 3GP),
ProRes,
Motion JPEG,
DV (DV, DVCPRO and DVCPRO 50),
uncompressed 4:2:2 (v210, 2vuy),
FFV1,
Theora,
Apple Animation,
PNG frames
and Ut Video, and writes H.264, plus AV1 in WebM and MKV. It extracts frames and thumbnails, makes GIFs, resizes, crops, compresses and converts, and still trims, mutes, rotates, changes speed and rewraps (a `.ts` or `.m2ts` recording into MP4, for example) without re-encoding. Decoding is software only, so it is slower than ffmpeg. See [Limitations](limitations.md#video).

## Can it write MP3 or AAC?

Yes. Every tool that writes audio can write MP3, AAC (M4A), Opus and Ogg Vorbis as well as WAV, FLAC and AIFF, with a `bitrate` for the lossy formats. `extract-audio` copies a video's AAC, MP3 or Opus track without re-encoding when the format matches.

## Is a `pdf-sign` signature legally binding?

`pdf-sign` places a signature image or typed signature on the page. It is a visual signature, not a cryptographic digital signature with a certificate, so it does not prove who signed or detect later changes.

## Can I run it in CI or Docker?

Yes. The Linux binaries are static, so they run in minimal images such as Alpine or distroless. Download the release asset in your build, or use `npx -y kimoyo` where Node is already present.

## What is the license?

MIT. The embedded Geist fonts are licensed under the SIL Open Font License; the license text is in [assets/fonts/OFL.txt](https://github.com/getEdith/kimoyo/blob/main/assets/fonts/OFL.txt).

Kimoyo includes vendored H.264 and HEVC codecs under their own licenses. The H.264 decoder is rust_h264 (MIT or Apache 2.0), with its license texts in [src/tools/media/h264_decoder](https://github.com/getEdith/kimoyo/tree/main/src/tools/media/h264_decoder). The HEVC decoder is rust_h265 (MIT or Apache 2.0), with its license texts in [src/tools/media/h265_decoder](https://github.com/getEdith/kimoyo/tree/main/src/tools/media/h265_decoder). The H.264 encoder is rusty_h264 (BSD 2-Clause, Copyright (c) 2026, Mata Network), with its license text in [src/tools/media/h264_encoder/LICENSE](https://github.com/getEdith/kimoyo/blob/main/src/tools/media/h264_encoder/LICENSE); the same license and notice cover its rusty_h264-common and rusty_h264-accel support crates, which Kimoyo uses as dependencies.

AV1 output uses rav1e (BSD 2-Clause, Copyright (c) 2017-2023, the rav1e contributors) as a dependency, under its own license, and AV1 is royalty-free under the [Alliance for Open Media Patent License 1.0](https://aomedia.org/license/patent-license/), which rav1e ships as its PATENTS file.

AMR-NB sound is decoded with amr-nb (Apache 2.0) as a dependency, under its own license. Its NOTICE file reads:

```text
amr-nb: a Rust port of the AMR-NB codec from opencore-amr 0.1.6.

This product includes software derived from opencore-amr
(https://sourceforge.net/projects/opencore-amr/):
  Copyright (C) 1998-2009 PacketVideo
  Licensed under the Apache License, Version 2.0.

Portions are derived from the following 3GPP standard:
  3GPP TS 26.073, ANSI-C code for the Adaptive Multi-Rate (AMR) speech codec
  (C) 2004, 3GPP Organizational Partners (ARIB, ATIS, CCSA, ETSI, TTA, TTC)
  As stated in the opencore-amr sources: "Permission to distribute, modify and use this
  file under the standard license terms listed above has been obtained from the copyright
  holder."
```

## How do I request a tool or contribute one?

Open an issue at [github.com/getEdith/kimoyo/issues](https://github.com/getEdith/kimoyo/issues) describing what the tool should do, with an example input and the output you expect. To add it yourself, [AGENTS.md](https://github.com/getEdith/kimoyo/blob/main/AGENTS.md) explains how a tool is declared once in the registry and becomes a CLI command, an MCP tool and a reference entry, along with the house rules and the checks to run. [Architecture](architecture.md) describes the code layout.
