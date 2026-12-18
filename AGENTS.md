# Working on Kimoyo

Kimoyo is a single-crate Rust 2024 binary. Every tool is declared once in a
registry and is reachable three ways from that one declaration: as a CLI
subcommand (`kimoyo <tool>`), as an MCP tool (`kimoyo mcp`), and in the generated
reference (`kimoyo docs docs/tools`). Nothing shells out to another program:
no ffmpeg, no ImageMagick, no Ghostscript, no qpdf. Every format is handled by a
Rust crate linked into the binary.

## Layout

```text
src/
  main.rs          entry point
  cli.rs           builds the clap tree from the registry, collects argv into JSON
  mcp.rs           stdio JSON-RPC server (compact or direct tool sets)
  mcp/install.rs   writes MCP config for Claude Code, Codex, Cursor, VS Code, Windsurf, Gemini CLI
  serve.rs         `kimoyo serve`: local web app and JSON API on kimoyo.localhost
  serve/page.rs    server-rendered HTML; serve/ui holds the CSS, JS and icons
  spec.rs          parameter kinds, JSON Schema, strict validation, typed Args
  registry.rs      Tool, Alias, Category, lookup and search
  output.rs        Output, output path derivation, file writing
  docs.rs          generated Markdown reference and catalog.json
  tools/           one module per area, each exporting `pub fn tools() -> Vec<Tool>`
tests/e2e*.rs      run the built binary against real sample files
```

## Adding a tool

```rust
Tool::new(
    "image-resize",
    Category::Image,
    "Resize images by width, height or percentage",
    params![
        files("input", "Images to resize").pos(),
        int("width", "Target width in pixels", 1, 20_000).optional(),
        out("Output file, or a folder when several inputs are given"),
    ],
    image_resize,
)
.writes()
.aliases(aliases![alias("batch-resize", "Resize many images at once")]),
```

- The name is kebab-case, unique across tools and aliases, and never one of
  `list`, `search`, `describe`, `run`, `catalog`, `mcp`, `serve`, `update`,
  `completions`, `docs`, `help`, `jobs` or `api`.
- Wrap parameter lists in `params![...]` and alias lists in `aliases![...]`;
  they make the slices `'static`.
- Parameter names are snake_case. CLI flags are the same names in kebab-case.
- Every parameter has the tightest bounds that make sense: text lengths
  (`.len(min, max)`), integer and float ranges, enumerated choices. Validation
  happens before the runner is called, so runners may rely on it.
- Long text parameters built with `text()` automatically accept
  `<name>_file` as an alternative. Use `short()` for short strings.
- At most one parameter is `.pos()`, the positional CLI argument.
- A runner that writes files calls `.writes()`, takes an optional `out(...)`
  parameter named `output`, derives defaults with `output::target` or
  `output::targets`, never silently overwrites a derived path, and returns
  `Output::written(&paths, extra_json)`.
- Return `Output::text`, `Output::json` or `Output::with(text, data)`. `data`
  must be a JSON object for MCP structured content.
- User mistakes return `crate::spec::Invalid` so the CLI exits with code 2 and
  MCP labels the error as invalid arguments.
- Aliases cover alternative names, with an optional preset that fills
  parameters, for example `alias("jpg-to-png", "...").preset(&[("format", "png")])`.

## House rules

- No comments in tracked files, in any language.
- Never use the em-dash character anywhere.
- No `unwrap`, `expect` or `panic!` outside tests; return `Result` with context.
- Prefer established crates over hand-rolled implementations, but only pure
  Rust ones, so the binary stays self-contained and cross-compiles.
- Keep builds light: `cargo` runs with four jobs (`.cargo/config.toml`).

## Verifying

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

`tests/e2e.rs` builds real inputs (images, PDFs, WAV files, CSV, JSON) in a
temporary folder, runs the binary through argv and checks the outputs:
dimensions, page counts, durations, round trips and exit codes.

## Releasing

Every merge to `main` that touches a shipped file is a release. Merges that
only change CI, the website, benchmark scripts, lint settings or docs other
than `docs/formats.md` and `docs/limitations.md` (both compiled into the
binary) do not release; the `paths` filter in `release.yml` lists them. The
Release workflow bumps the patch version in `Cargo.toml`, `Cargo.lock`,
`npm/kimoyo/package.json`, the Claude plugin manifest and
`docs/tools/catalog.json`, commits `Release vX.Y.Z` to `main`, tags it and
publishes every channel. Label the PR `release:minor` or
`release:major` for a bigger bump. A version already set in `Cargo.toml` that
has no tag yet is released as is. Rebuild an existing tag with the workflow's
manual run. Both macOS binaries build on Intel runners (`macos-15-intel`), one job
per target in parallel, with Apple silicon cross-compiled, because arm64 runners are often
unavailable for hours. A pull request that changes `release.yml` runs the
build jobs and publishes nothing.

The crate is also a library (`src/lib.rs`, public API in `src/api.rs`,
documented in `docs/library.md`). A pull request that changes that public API
in a way that breaks callers (removing or renaming a function, type, field or
variant, or changing a signature) takes the `release:minor` label, so the
release raises the minor version as semver requires below 1.0. Adding
functions or tools needs no label.

The Release workflow does not push the Homebrew formula or the Scoop
manifest. Once `kimoyo.rb` and `kimoyo.json` are on the release, the Packages
workflow dispatches `update.yml` in `pulkitxm/homebrew-tap` and
`pulkitxm/scoop-bucket` with the `TAP_DISPATCH_TOKEN` secret, which copies
them from the latest release. Their hourly schedule is often delayed by many
hours. If the dispatch step warns, run both by hand:

```sh
pukbot workflow dispatch --repo pulkitxm/homebrew-tap --ref main update.yml --watch
pukbot workflow dispatch --repo pulkitxm/scoop-bucket --ref main update.yml --watch
```

Then check that `Formula/kimoyo.rb` in the tap and `bucket/kimoyo.json` in the
bucket name the new version.
