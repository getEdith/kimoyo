# Performance

Kimoyo starts in about 14 ms and does most jobs in well under a second. This page explains where that speed comes from. [Benchmarks](benchmarks.md) explains how the numbers are measured, and the [benchmarks page](https://kimoyo.pulkit.page/benchmarks/) has the full table.

## Native and in-process

Every format is handled by a Rust crate linked into the binary. Nothing boots an interpreter, loads a runtime or starts a helper program such as ffmpeg or ImageMagick, so a task costs process start plus the work itself. Kimoyo runs another program only to manage itself: `claude` during `kimoyo mcp install`, and the package manager it was installed with during `kimoyo update`. See [Architecture](architecture.md).

## A small, optimized build

The release profile in `Cargo.toml` trades build time for a fast, compact binary:

| Setting | Effect |
| --- | --- |
| `lto = "fat"` | Optimizes across every crate as one program |
| `codegen-units = 1` | Lets the optimizer see each crate whole |
| `opt-level = "s"` | Optimizes for size, which keeps 445 tools at 20 to 26 MB |
| `panic = "abort"` | Drops the unwinding machinery |
| `strip = "symbols"` | Ships no debug symbols |

Linux builds are statically linked against musl, so the same file runs on any distribution with nothing else to load.

## Skip work that is not needed

Where a format allows it, Kimoyo edits the file instead of decoding and re-encoding it:

- Stripping EXIF rewrites the metadata segments and copies the image data as it is (85 ms for a 4K JPEG).
- Trimming, muting or rotating an MP4 rewrites the container's index and copies the encoded frames (75 ms for a 1080p clip).
- Merging PDFs copies page objects without rendering anything (18 ms for 462 pages).

Arguments are validated against each tool's schema before the tool runs, so a mistake fails at once instead of after the work.

## Stream large files

Hashing and encryption read the input in chunks instead of loading it, so memory stays flat as files grow: SHA-256 of 256 MB peaks at 19 MB. Memory for decoding tasks follows the decoded size of the input, such as the raw pixels of a 4K image.

## Keep the agent's context small

By default the MCP server exposes four tools that search, describe and run the rest, so the `tools/list` an agent loads is 1.9 KB instead of hundreds of schemas. The `initialize` handshake takes 7.8 ms and a search about 0.4 ms. See [MCP server](mcp.md).
