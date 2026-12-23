# Kimoyo documentation

Kimoyo is one native binary with hundreds of local tools for images, PDF, audio and video containers, data, text, developer work, design, files, security, business documents, social media and everyday calculations, plus a built-in MCP server so AI agents can use the same tools. It needs no other programs: no ffmpeg, ImageMagick, Ghostscript, qpdf, Python or Node at runtime. Nothing is uploaded, and everything works offline.

```bash
npm i -g kimoyo
kimoyo image-resize photo.jpg --width 1200
kimoyo mcp install
```

## Start here

- [Getting started](getting-started.md): install, run your first tools and connect an agent in five minutes.
- [Installation](installation.md): Homebrew, npm, bun, pnpm, yarn, deno, curl, PowerShell, Scoop, deb, rpm, Arch and Alpine packages, Cargo and cargo-binstall, Docker, mise and eget, and prebuilt binaries; PATH, updates and uninstalling.

## Using the CLI

- [CLI reference](cli.md): how every command takes its arguments, reads standard input and files, names its output, prints JSON and reports errors.
- [Recipes](recipes.md): real multi-step workflows, from web-ready photos to invoice PDFs and podcast audio.
- [Supported formats](formats.md): what each area reads and writes.
- [Image edit plans](image-edit-plan.md): the JSON plan `image-edit` renders: geometry, adjustments, film looks, redaction, text, shapes, stickers, frames and fonts.
- [Timeline plans](timeline-plan.md): the JSON plan `timeline-render` renders into video, stills or sound.
- [Tool reference](tools/README.md): every tool with its arguments, types, ranges, defaults and examples, generated from the registry.
- [Rust library](library.md): call any tool in-process from a Rust program, with typed functions for images, video and audio.

## AI agents

- [MCP server](mcp.md): compact and direct modes, schemas and validation, results, errors and concurrency.
- [Agent setup](agents.md): exact configuration for Claude Code, Codex, Cursor, VS Code, Windsurf, Gemini CLI, Zed, Cline, Continue and any stdio client.

## Project

- [Benchmarks](benchmarks.md): how speed and size are measured and how to reproduce the numbers.
- [Performance](performance.md): why Kimoyo starts in milliseconds and stays small.
- [Architecture](architecture.md): one declaration per tool feeds the CLI, the MCP server, these docs and the tests.
- [Limitations](limitations.md): what Kimoyo does not do yet, and why.
- [FAQ](faq.md) and [Troubleshooting](troubleshooting.md).

Kimoyo is MIT licensed. The source, issues and releases live at [github.com/getEdith/kimoyo](https://github.com/getEdith/kimoyo).
