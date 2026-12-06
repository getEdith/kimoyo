# Getting started

This page takes you from nothing to running Kimoyo tools on real files and connecting an AI agent, in about five minutes. Kimoyo is one native binary: once it is installed there is nothing else to set up, no account to create and no service to start.

## 1. Install

Pick one:

```bash
brew install pulkitxm/tap/kimoyo
npm i -g kimoyo
curl -fsSL https://kimoyo.pulkit.page/install.sh | sh
cargo binstall kimoyo
```

On Windows:

```powershell
powershell -c "irm https://kimoyo.pulkit.page/install.ps1 | iex"
```

Then check it:

```bash
kimoyo --version
```

[Installation](installation.md) covers every other route (bun, pnpm, yarn, deno, Scoop, deb, rpm, Arch and Alpine packages, Docker, mise, eget and prebuilt binaries), PATH setup, updates and uninstalling.

## 2. Find a tool

Every tool is a subcommand. Search by what you want to do:

```bash
kimoyo search compress pdf
kimoyo list image
kimoyo pdf-compress --help
```

`--help` lists each argument with its type and limits, for example `[integer, 1 to 20000]`, so you know what is accepted before you run anything. The [tool reference](tools/README.md) has the same information for every tool, with examples.

## 3. Run it on a file

```bash
kimoyo image-resize photo.jpg --width 1200
```

```text
Wrote photo-resized.jpg (298.3 KB) in 241ms
width: 1200
height: 675
format: jpeg
```

The result lands next to the input with a descriptive suffix. Run the same command again and you get `photo-resized-2.jpg`: Kimoyo never overwrites a file it named itself. Pass `-o` to choose the path:

```bash
kimoyo image-resize photo.jpg --width 1200 -o web/hero.jpg
```

A few more to try:

```bash
kimoyo qr-generator "https://kimoyo.pulkit.page" -o qr.png
kimoyo pdf-merge report.pdf appendix.pdf -o both.pdf
kimoyo pdf-info both.pdf
kimoyo remove-metadata *.jpg
kimoyo image-convert *.png --format webp -o out/
```

## 4. Pipe text through it

Text tools read standard input when you do not pass the text, so they fit in pipes:

```bash
echo "Hello World" | kimoyo kebab-case
cat notes.md | kimoyo text-stats
kimoyo csv-to-json --text-file people.csv > people.json
```

Note that a text tool's positional argument is the text itself. To read a file, use the `--<name>-file` flag (`--text-file` above) or a pipe.

## 5. Script it

Add `--json` to any command for structured output, and rely on the exit code: `0` success, `1` the tool failed, `2` invalid arguments.

```bash
kimoyo image-resize photo.jpg --width 1200 --json
```

```json
{
  "files": [{ "path": "photo-resized.jpg", "bytes": 305459 }],
  "width": 1200,
  "height": 675,
  "format": "jpeg",
  "elapsed_ms": 238.4
}
```

The [CLI reference](cli.md) explains every convention: argument kinds, file inputs, output naming, batch inputs, JSON, timing and exit codes.

## 6. Connect your AI agent

```bash
kimoyo mcp install
```

This adds Kimoyo to Claude Code, Codex, Cursor, VS Code, Windsurf and Gemini CLI, whichever are installed. Restart the agent and ask it something like "shrink every photo in this folder to 1600 pixels wide and strip their metadata". It finds the right tools with `search_tools`, reads their schemas with `describe_tool` and runs them with `run_tool`, all on your machine.

For other clients, or to use npx, bunx, pnpm dlx or yarn dlx instead of a global install, see [Agent setup](agents.md). The [MCP server](mcp.md) page explains what the agent sees.

## Next steps

- [Recipes](recipes.md): multi-step workflows such as web-ready photos, invoice PDFs and podcast audio.
- [Supported formats](formats.md): what each area reads and writes.
- [Benchmarks](benchmarks.md): how fast it is, and how that is measured.
- [FAQ](faq.md) and [Troubleshooting](troubleshooting.md).
