# FAQ

Short answers to the questions people ask most about Kimoyo: privacy, size, speed, platforms, file handling, scripting and AI agents. Each answer links to the page with the details.

## Is anything uploaded?

No. Every tool runs on your machine, inside the Kimoyo binary, and works offline. Files are read from and written to your disk and nothing is sent anywhere. The only time Kimoyo touches the network is when you install or update it.

## Does Kimoyo collect telemetry?

No. There is no telemetry, analytics, crash reporting or update check. The source has no HTTP client and no socket code: searching `src/` for `reqwest`, `ureq`, `hyper`, `TcpStream`, `UdpSocket` and `tokio` finds only the Rust code that the `curl-convert` tool prints as text, a test URL and the word "hyperlink" in the DOCX reader. The one use of `std::net` is the IP address types behind the `subnet` tool. The only external program Kimoyo ever starts is the `claude` command, and only when `kimoyo mcp install` adds the server to Claude Code.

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

## Why does the MCP server expose only three tools?

Hundreds of tool schemas would fill an agent's context window before it did any work, and some clients cap how many tools a server may offer. In compact mode the agent searches for a tool, reads that one schema and runs it, so it pays only for what it uses. If you want tools exposed directly, pass `--tools all`, a list of categories (`--tools pdf,image`) or tool names (`--tools image-resize,pdf-merge`), to `kimoyo mcp` or `kimoyo mcp install`.

## Can it re-encode, resize or extract frames from video?

No. Video support is container-level only: inspecting, trimming, muting, rotating and changing the speed of MP4, MOV, M4V and 3GP files, and extracting their audio, all without re-encoding the video stream. Re-encoding needs an H.264 or HEVC codec, and no pure-Rust one is mature enough yet. See [Limitations](limitations.md#video).

## Can it write MP3 or AAC?

No. Kimoyo decodes MP3, AAC, ALAC, FLAC, Ogg Vorbis, AIFF, WAV, CAF and more, but writes audio as WAV or FLAC. `extract-audio --format m4a` copies a video's existing audio track without re-encoding it.

## Is a `pdf-sign` signature legally binding?

`pdf-sign` places a signature image or typed signature on the page. It is a visual signature, not a cryptographic digital signature with a certificate, so it does not prove who signed or detect later changes.

## Can I run it in CI or Docker?

Yes. The Linux binaries are static, so they run in minimal images such as Alpine or distroless. Download the release asset in your build, or use `npx -y kimoyo` where Node is already present.

## What is the license?

MIT. The embedded Geist fonts are licensed under the SIL Open Font License; the license text is in [assets/fonts/OFL.txt](https://github.com/pulkitxm/kimoyo/blob/main/assets/fonts/OFL.txt).

## How do I request a tool or contribute one?

Open an issue at [github.com/pulkitxm/kimoyo/issues](https://github.com/pulkitxm/kimoyo/issues) describing what the tool should do, with an example input and the output you expect. To add it yourself, [AGENTS.md](https://github.com/pulkitxm/kimoyo/blob/main/AGENTS.md) explains how a tool is declared once in the registry and becomes a CLI command, an MCP tool and a reference entry, along with the house rules and the checks to run. [Architecture](architecture.md) describes the code layout.
