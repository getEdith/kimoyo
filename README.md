# kimoyo

Hundreds of file, image, PDF, audio, video, data and developer tools in one
native binary, with a built-in MCP server for AI agents. Everything runs
locally: no ffmpeg, ImageMagick, Ghostscript, Python or Node at runtime, and
nothing is uploaded. [kimoyo.pulkit.page](https://kimoyo.pulkit.page)

## Install

| Platform | Command |
| --- | --- |
| macOS, Linux | `brew install pulkitxm/tap/kimoyo` |
| macOS, Linux | `curl -fsSL https://kimoyo.pulkit.page/install.sh \| sh` |
| Windows | `winget install Pulkitxm.Kimoyo` |
| Windows | `choco install kimoyo` |
| Windows | `scoop bucket add pulkitxm https://github.com/pulkitxm/scoop-bucket; scoop install kimoyo` |
| Windows | `powershell -c "irm https://kimoyo.pulkit.page/install.ps1 \| iex"` |
| Linux | `sudo snap install kimoyo` |
| Node | `npm i -g kimoyo` (or `bun`, `pnpm`, `yarn`, `deno`) |
| Python | `uvx kimoyo`, `uv tool install kimoyo` or `pipx install kimoyo` |
| Rust | `cargo binstall kimoyo` or `cargo install kimoyo --locked` |
| Docker | `docker run --rm -v "$PWD:/work" pulkitxm/kimoyo --help` |
| Nix | `nix profile install github:getEdith/kimoyo` |
| mise | `mise use -g github:getEdith/kimoyo` |

<details>
<summary>Debian, Ubuntu, Fedora, RHEL, openSUSE and Alpine repositories</summary>

Debian and Ubuntu:

```bash
sudo install -d -m 0755 /etc/apt/keyrings
curl -fsSL https://kimoyo.pulkit.page/apt/kimoyo.asc | sudo tee /etc/apt/keyrings/kimoyo.asc >/dev/null
echo "deb [signed-by=/etc/apt/keyrings/kimoyo.asc] https://kimoyo.pulkit.page/apt stable main" | sudo tee /etc/apt/sources.list.d/kimoyo.list >/dev/null
sudo apt update && sudo apt install kimoyo
```

Fedora, RHEL, Rocky, Alma and Amazon Linux:

```bash
sudo curl -fsSLo /etc/yum.repos.d/kimoyo.repo https://kimoyo.pulkit.page/rpm/kimoyo.repo
sudo dnf install kimoyo
```

openSUSE:

```bash
sudo zypper addrepo https://kimoyo.pulkit.page/rpm/kimoyo.repo
sudo zypper install kimoyo
```

Alpine, as root:

```bash
wget -qO /etc/apk/keys/kimoyo.rsa.pub https://kimoyo.pulkit.page/apk/kimoyo.rsa.pub
echo https://kimoyo.pulkit.page/apk >> /etc/apk/repositories
apk add kimoyo
```

</details>

`kimoyo update` updates through whichever route you used. Binaries for macOS,
Linux (static) and Windows are on every
[release](https://github.com/getEdith/kimoyo/releases).
[Installation](docs/installation.md) covers every route in depth.

## Use

```bash
kimoyo image-resize photo.jpg --width 1200
kimoyo pdf-merge a.pdf b.pdf -o both.pdf
kimoyo video-compress clip.mp4
kimoyo csv-to-json --text-file people.csv
kimoyo search "remove background"
kimoyo mcp install
```

`kimoyo mcp install` connects Claude Code, Codex, Cursor, VS Code, Windsurf and
Gemini CLI. Every tool takes `--json`, and `kimoyo <tool> --help` shows its
arguments.

### Web app

```bash
kimoyo serve            # opens http://kimoyo.localhost:5466, or the next free port, in your browser
kimoyo serve -b         # serves in the background without opening a browser, even after the terminal closes
kimoyo serve --status   # lists every running server, and where
kimoyo serve --stop     # stops every running server; add --port to stop only one
```

Every tool opens in an editor that fits it: a PDF editor with pages and
thumbnails, an image canvas, an audio and video timeline, and live input and
output for text and data. Long runs show their progress and a time estimate
and can be stopped. It only listens on this computer, and every tool is also a
JSON endpoint (see `/api`).

Every run is kept as a job, with the files you added, the files it made and
the settings it used, in the app data folder (`~/Library/Application
Support/kimoyo/jobs` on macOS, `~/.local/share/kimoyo/jobs` on Linux,
`%LOCALAPPDATA%\kimoyo\jobs` on Windows; `KIMOYO_DATA_DIR` moves it). The Jobs
page lists them, opens any one again in its tool, reveals its folder, saves or
copies its outputs, pins it, or deletes it. Jobs older than 30 days are deleted
automatically; change that, or cap the storage they use, on the Jobs page.
Pinned and running jobs are never deleted. Input files have no size limit.

### Rust library

```rust
let info = kimoyo::image_info("photo.jpg")?;
let slug = kimoyo::run("kebab-case", &[std::ffi::OsString::from("Hello World")])?;
```

Add `kimoyo = "0.7"` to `Cargo.toml` to call any tool in-process, with typed
functions for image, video and audio work. See [Rust library](docs/library.md).

## Benchmarks

Median of 3 runs of the release binary on real files, wall time including
process start, on an Apple silicon MacBook Pro:

| Task | Time | Peak memory |
| --- | ---: | ---: |
| Start up and exit | 14 ms | |
| Resize a 4K JPEG to 1200 px | 241 ms | 102 MB |
| Strip EXIF without re-encoding | 85 ms | 67 MB |
| Merge two 231-page PDFs | 18 ms | 31 MB |
| Extract text from 231 pages | 184 ms | 27 MB |
| Normalize 3 min of audio to -16 LUFS | 630 ms | 20 MB |
| Trim a 1080p MP4 losslessly | 75 ms | 21 MB |
| CSV to JSON, 100,000 rows | 305 ms | 338 MB |
| SHA-256 of 256 MB | 148 ms | 19 MB |
| MCP `initialize` handshake | 7.8 ms | |

The compact MCP `tools/list` an agent loads is 1.9 KB. All 23 tasks and the
per-platform binary sizes are on the
[benchmarks page](https://kimoyo.pulkit.page/benchmarks/);
[Benchmarks](docs/benchmarks.md) explains the method and how to reproduce it.

## Docs

- [Getting started](docs/getting-started.md): install, first tools and an agent in five minutes
- [CLI concepts](docs/cli.md): arguments, output files, JSON, batches, exit codes
- [Architecture](docs/architecture.md): how one declaration becomes a CLI command, an MCP tool and a doc page
- [Performance](docs/performance.md): why it starts in milliseconds and stays small
- [MCP server](docs/mcp.md) and [agent setup](docs/agents.md)
- [Rust library](docs/library.md): call any tool in-process from Rust, with typed media functions
- [Recipes](docs/recipes.md), [formats](docs/formats.md), [limitations](docs/limitations.md), [FAQ](docs/faq.md), [troubleshooting](docs/troubleshooting.md)
- [Tool reference](docs/tools/README.md): every tool with its arguments, generated from the registry

## Development

```bash
cargo fmt --all -- --check && cargo clippy --all-targets -- -D warnings && cargo test
```

[AGENTS.md](AGENTS.md) describes how to add a tool. MIT licensed; the embedded
Geist fonts use the SIL Open Font License (`assets/fonts/OFL.txt`).
