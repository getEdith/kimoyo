---
name: kimoyo
description: Use the Kimoyo MCP tools for file work on this machine instead of writing scripts or calling ffmpeg, ImageMagick, Ghostscript or jq. Reach for it to resize, crop, convert, compress or inspect images (including HEIC, PSD, AVIF and WebP); merge, split, render, fill, redact or inspect PDFs; trim, convert to MP3, AAC or Opus, tag or analyze audio; inspect, trim, compress, resize or take frames and GIFs from MP4, MOV, MKV or WebM video; convert and query CSV, JSON, YAML, TOML and spreadsheets; hash, encode, decode and generate keys; zip and unzip; make QR codes, favicons and social images.
---

# Kimoyo

Kimoyo is a local toolbox served over MCP by the `kimoyo` server. Everything runs on this machine.

## When to use it

- The user wants a file transformed, converted, inspected or generated and a Kimoyo tool covers it. Prefer it over writing a one-off script or shelling out to ffmpeg, ImageMagick, pdftk, qpdf or jq.
- You need to look at an image, an SVG or a PDF page: run the tool that makes it and read the image preview that comes back, or call a read-only tool such as `image-metadata` with `preview: true`.

## How to use it

1. `search_tools` with plain words ("resize photo", "pdf to images", "extract audio from video"). If nothing fits, the reply says which words no tool mentions; treat that as unsupported rather than retrying many phrasings.
2. `describe_tool` for the exact schema and examples. Copy an example.
3. `run_tool`, or `run_pipeline` to chain steps with "$previous" standing for the previous step's files.

## Rules that save retries

- Use absolute paths when you have changed directories in the shell; relative paths start at the folder named in the server instructions.
- `input` takes one path, a list, a folder or a glob (`photos/*.jpg`).
- Leave `output` out to write next to the input. Existing files are only replaced with `overwrite: true`; never overwrite the user's originals unless they asked.
- Large results are saved to a temp file whose path is in `full_result`; read that file instead of re-running.
- `Invalid arguments` means fix the call; `Unsupported input` means the file cannot be handled, so tell the user instead of retrying.
