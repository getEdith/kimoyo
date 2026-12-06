# kimoyo

Hundreds of file, image, PDF, audio, data and developer tools in one small native
binary, with a built-in MCP server so AI agents can use them.

Resize and convert images, merge and encrypt PDFs, trim audio, mute or trim
videos, convert CSV to JSON, sign JWTs, generate QR codes, invoices and favicons,
and a few hundred more, all locally. Nothing is uploaded and nothing shells out
to ffmpeg, ImageMagick, Ghostscript or qpdf: every format is handled by Rust
code inside the binary.

**421 tools and 877 aliases** across images, PDF, audio and video, data, text,
developer utilities, design, files, security, business documents, social media
and calculators. Site: [kimoyo.pulkit.page](https://kimoyo.pulkit.page).

Works out of the box: one ~20 MB file, nothing else to install. No ffmpeg, no
ImageMagick, no Ghostscript, no qpdf, no Python and no Node.js at runtime. It
starts in about 14 ms and every result tells you how long it took:

```text
$ kimoyo image-resize photo.jpg --width 1200
Wrote photo-resized.jpg (298.3 KB) in 241ms
```

## Install

macOS and Linux:

```bash
brew install pulkitxm/tap/kimoyo
```

```bash
curl -fsSL https://kimoyo.pulkit.page/install.sh | sh
```

Windows:

```powershell
powershell -c "irm https://kimoyo.pulkit.page/install.ps1 | iex"
```

```powershell
scoop install https://github.com/pulkitxm/kimoyo/releases/latest/download/kimoyo.json
```

Any platform with Node, Rust or Docker:

```bash
npm i -g kimoyo            # or: bun add -g, pnpm add -g, yarn global add, deno install -g -A -n kimoyo npm:kimoyo
cargo binstall kimoyo      # or: cargo install kimoyo --locked
docker run --rm -v "$PWD:/work" ghcr.io/pulkitxm/kimoyo --help
```

Native Linux packages, for x86_64 and arm64:

```bash
curl -fsSLO https://github.com/pulkitxm/kimoyo/releases/latest/download/kimoyo-$(uname -m).deb && sudo apt install ./kimoyo-$(uname -m).deb
sudo dnf install https://github.com/pulkitxm/kimoyo/releases/latest/download/kimoyo-$(uname -m).rpm
curl -fsSLO https://github.com/pulkitxm/kimoyo/releases/latest/download/kimoyo-$(uname -m).pkg.tar.zst && sudo pacman -U ./kimoyo-$(uname -m).pkg.tar.zst
wget https://github.com/pulkitxm/kimoyo/releases/latest/download/kimoyo-$(uname -m).apk && apk add --allow-untrusted ./kimoyo-$(uname -m).apk
```

GitHub release installers work too: `mise use -g github:pulkitxm/kimoyo`, `eget pulkitxm/kimoyo` or `ubi --project pulkitxm/kimoyo`.

Prebuilt binaries for macOS (Apple silicon and Intel), Linux (x86_64 and arm64,
static) and Windows (x86_64) are attached to every
[GitHub release](https://github.com/pulkitxm/kimoyo/releases) with a
`SHA256SUMS` file. [Installation](docs/installation.md) covers every route,
updating and uninstalling.

## Use it

```bash
kimoyo image-resize photo.jpg --width 1200
kimoyo image-convert *.png --format jpg --quality 85 -o out/
kimoyo remove-metadata photo.jpg
kimoyo pdf-merge a.pdf b.pdf -o both.pdf
kimoyo pdf-protect report.pdf --user-password correct-horse
kimoyo pdf-to-image slides.pdf --dpi 150
kimoyo audio-trimmer song.mp3 --start 0.5 --end 30
kimoyo video-trim clip.mp4 --start 2 --end 9
kimoyo csv-to-json --text-file people.csv
kimoyo qr-generator --kind wifi --ssid Home --password hunter22
kimoyo jwt-decode "$TOKEN" --secret "$SECRET"
echo "Hello World" | kimoyo kebab-case
```

```text
$ kimoyo image-resize photo.jpg --width 1200
Wrote photo-resized.jpg (298.3 KB) in 241ms
width: 1200
height: 675
format: jpeg
```

- `kimoyo list [category]` lists tools, `kimoyo search <words>` finds them, and
  `kimoyo <tool> --help` shows one tool's arguments.
- `kimoyo describe <tool> --json` prints the tool's JSON Schema.
- Every tool takes `--json` and prints structured output.
- Text arguments can be piped on standard input or read from a file with
  `--<name>-file`.
- Tools that write files put the result next to the input with a descriptive
  suffix and never overwrite an existing file unless you pass `-o`.
- Exit codes: `0` success, `1` the tool failed, `2` invalid arguments.

The [tool reference](docs/tools/README.md) is generated from the registry and
lists every tool with its arguments, types, ranges and defaults. The
[documentation](docs/README.md) covers installation, the CLI conventions, MCP
and agent setup, recipes, supported formats, benchmarks and architecture.

## Use it from AI agents

```bash
kimoyo mcp install
```

That adds a `kimoyo` MCP server to Claude Code, Codex, Cursor, VS Code, Windsurf
and Gemini CLI, whichever are installed. For any other client:

```json
{
  "mcpServers": {
    "kimoyo": { "command": "npx", "args": ["-y", "kimoyo", "mcp"] }
  }
}
```

By default the server exposes three small tools, `search_tools`,
`describe_tool` and `run_tool`, so an agent can reach every tool without
loading hundreds of schemas into its context. `kimoyo mcp --tools all` or
`--tools pdf,image` exposes tools directly instead. Arguments are validated
strictly against each tool's schema, and results carry structured JSON plus
links to every file written. See [docs/mcp.md](docs/mcp.md).

## What is inside

| Area | Highlights |
| --- | --- |
| [Images](docs/tools/image.md) | Convert, compress, resize, crop, rotate, filters and adjustments, lossless metadata removal, watermarks, memes, background and green-screen removal, GIFs, contact sheets |
| [PDF](docs/tools/pdf.md) | Merge, split, reorder, rotate, compress, AES-256 protect and unlock, watermark, page numbers, Bates, n-up, booklets, render to images, extract text and images, Markdown, DOCX and PPTX to PDF |
| [Audio and video](docs/tools/media.md) | Decode MP3, AAC, ALAC, FLAC, Vorbis and AIFF; trim, fade, normalize to LUFS, tempo and pitch, waveforms, spectrograms, generators; lossless MP4 and MOV trim, mute, rotate, speed and audio extraction |
| [Data](docs/tools/data.md) | JSON, CSV, YAML, TOML, XML and SQL formatting, validation and conversion, JSONPath, JSON Schema, TypeScript types, statistics, charts, mock data, XLSX to CSV |
| [Developer](docs/tools/developer.md) | Regex, JWT sign and verify, UUIDs, encodings, URLs, HTML and CSS formatting, timestamps, cron, curl to code, gitignore, semver, subnets |
| [Text](docs/tools/text.md) | Counts and readability, case conversion, line tools, extraction, diffs, Markdown, cleaning, slugs |
| [Design](docs/tools/design.md) | QR codes and barcodes, SVG, favicons and app icons, social images, mockups, palettes, color and CSS generators |
| [Files](docs/tools/files.md) and [Security](docs/tools/security.md) | Hashes, zip and tar, streaming AES-256-GCM encryption, SSH and PEM keys, passwords, passphrases, TOTP |
| [Business](docs/tools/business.md), [Social](docs/tools/social.md), [Calculators](docs/tools/utilities.md) | Invoices and receipts as PDF, platform-aware character counts and threads, finance, unit, date and time-zone calculators |

## Limitations

- Video is handled at the container level only: inspect, trim, mute, rotate,
  speed and audio extraction work losslessly on MP4 and MOV. Re-encoding,
  resizing and frame extraction would need a video codec, and no pure-Rust
  H.264 or HEVC decoder is mature enough yet.
- AVIF input is not supported, and WebP output is lossless.
- Browser-only tools (screen and webcam recorders, playgrounds, live timers)
  have no CLI equivalent.

## Development

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

The unit tests and the end-to-end suites in `tests/` build real images, PDFs,
audio files, CSV and JSON in temporary folders and run the binary against them.
[AGENTS.md](AGENTS.md) describes how to add a tool.

## License

MIT. The embedded Geist fonts are licensed under the SIL Open Font License
(`assets/fonts/OFL.txt`).
