# Architecture

Kimoyo is a single Rust crate that compiles to one self-contained binary. Its central idea is that every tool is declared exactly once, in a registry, and everything else is generated from that declaration: the CLI subcommand and its flags, the MCP tool and its JSON Schema, the strict validator, the reference documentation and the generic test suites. Adding a tool never means updating four places by hand, so the CLI, the MCP server and the docs cannot drift apart.

## One declaration per tool

A tool is a name, a category, a one-line summary, a list of typed parameters, a runner function and some metadata:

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

- **Parameters** have a kind (text, integer, number, boolean, choice, file, files, folder, output, list or JSON), the tightest bounds that make sense (length, range, item count, allowed values), an optional default, and at most one is positional on the command line.
- **`writes()`** marks tools that write files. It drives the MCP `readOnlyHint` annotation and the output conventions.
- **Aliases** are alternative names, optionally with a preset that fills parameters: `jpg-to-png` is `image-convert` with `format` set to `png`.
- **Examples** are JSON argument objects with a title and an expected output fragment. They are rendered into the docs and returned by `describe_tool`, and the test suite runs every one of them.

The source layout follows the same split:

```text
src/
  main.rs          entry point
  cli.rs           builds the clap command tree from the registry, collects argv into JSON
  mcp.rs           stdio JSON-RPC server, compact or direct tool sets
  mcp/install.rs   writes MCP config for Claude Code, Codex, Cursor, VS Code, Windsurf, Gemini CLI
  spec.rs          parameter kinds, JSON Schema generation, strict validation, typed arguments
  registry.rs      Tool, Alias, Example, Category, lookup and search
  output.rs        results, output path derivation, file writing, timing
  examples.rs      example placeholders and CLI rendering
  docs.rs          generated Markdown reference, catalog.json and llms.txt
  tools/           one module per area, each exporting its tools
```

## From declaration to every surface

```text
                 +--> clap subcommand, flags, --help, completions   (cli.rs)
                 |
Tool declaration +--> JSON Schema for describe and MCP              (spec.rs)
                 |
                 +--> strict validator, then the runner              (spec.rs, cli.rs)
                 |
                 +--> Markdown reference, catalog.json, llms.txt     (docs.rs)
                 |
                 +--> generic tests and example tests                (tools/example_tests.rs)
```

**CLI.** `cli.rs` walks the registry and builds a clap subcommand per tool and per alias. Parameter names become kebab-case flags, integer and number kinds get typed parsers, choices get possible values for help and completions, text parameters get their `--<name>-file` twin, and the positional parameter also gets a hidden flag form. The parsed command line is collected into a JSON object, the same shape an MCP client sends.

**Validation.** Both front ends call one function, `spec::validate`, with that JSON object. It rejects unknown keys, fills defaults, reads `<name>_file` inputs, and checks every value against its kind and bounds, including that input files exist and are at most 2 GiB. Errors are a dedicated `Invalid` type, which the CLI maps to exit code 2 and the MCP server to `Invalid arguments:`. Runners receive typed, already-valid arguments and never re-check them.

**Results.** A runner returns an `Output`: human-readable text, a JSON object, and the list of files written. The CLI prints the text or, with `--json`, the object. The MCP server returns both, plus a `resource_link` per file. Timing is added in one place for every tool.

**Docs.** `kimoyo docs <folder>` writes one Markdown page per category with every tool's usage, examples and argument table, plus `catalog.json` and `llms.txt`. The committed [tool reference](tools/README.md) and this website are generated from it at build time.

## The MCP server

The server in `mcp.rs` is a small hand-written JSON-RPC loop over standard input and output. It answers `initialize`, `tools/list`, `tools/call`, resources, prompts and completion, asks the client for its roots, runs each call on its own thread with a progress reporter and a cancel flag (`progress.rs`), bounds each result and attaches image previews (`tools/preview.rs`), and serializes responses through one locked writer. Compact mode wraps the registry's search, describe and run functions, plus a pipeline runner, as four tools; direct mode turns each selected tool's declaration into an MCP tool. Both call the same `run_tool` function as the CLI. See [MCP server](mcp.md).

## A pure-Rust stack

Kimoyo never starts another program to do its work. Every format is handled by a Rust crate linked into the binary, which is why it works on a fresh machine and cross-compiles to static Linux builds:

| Area | Crates |
| --- | --- |
| Images | `image`, `imageproc`, `png`, `gif`, `img-parts`, `kamadak-exif`, `color_quant` |
| SVG and text rendering | `resvg`, `ab_glyph`, `ttf-parser`, `subsetter`, with the Geist fonts embedded |
| PDF | `lopdf` for reading and writing, `hayro` for rendering pages to images |
| Audio | `symphonia` for decoding, `hound` and `flacenc` for writing, `rubato` for resampling, `rustfft`, `ebur128` for loudness |
| Video containers | Kimoyo's own MP4 and MOV box handling for lossless edits |
| Documents | `pulldown-cmark`, `html5ever`, `htmd`, `calamine` for spreadsheets, `zip` and `quick-xml` for DOCX and PPTX |
| Data | `serde_json`, `csv`, `toml`, `yaml_serde`, `quick-xml`, `roxmltree`, `sqlformat`, `serde_json_path`, `json-patch` |
| Crypto and security | `sha2`, `sha3`, `blake3`, `aes-gcm`, `argon2`, `bcrypt`, `ed25519-dalek`, `p256`, `rsa`, `ssh-key`, `jsonwebtoken` with RustCrypto, `zxcvbn` |
| Archives | `zip`, `tar`, `flate2` with `zlib-rs`, `bzip2`, `lzma-rust2`, `ruzstd` |
| Codes | `qrcode` and `rqrr` for QR codes, `barcoders` |
| Time | `jiff` with the time zone database bundled |

Kimoyo runs another program only to manage itself: `claude` during `kimoyo mcp install`, and the package manager it was installed with during `kimoyo update`. The HTTP tools and `kimoyo update` use a built-in HTTPS client.

The limits of this approach are real: a format is supported only when a mature pure-Rust implementation exists, so some video profiles and audio codecs are not decoded. See [Limitations](limitations.md).

## Testing

- Unit tests sit next to the code they test.
- Generic suites iterate over the registry: every tool's schema is valid, bad arguments are rejected with exit code 2, boundary values are accepted, and every example runs against real sample files and produces its expected output.
- End-to-end suites in `tests/` build real images, PDFs, WAV files, CSV and JSON in temporary folders, run the compiled binary through argv and check dimensions, page counts, durations, round trips and exit codes.

## House rules

- Every tool name is unique across tools and aliases, kebab-case, and never one of the built-in commands.
- Parameter bounds are as tight as makes sense, because validation is the contract with both humans and agents.
- No `unwrap`, `expect` or `panic!` outside tests; errors carry context.
- Only pure-Rust crates, so the binary stays self-contained.

[AGENTS.md](https://github.com/getEdith/kimoyo/blob/main/AGENTS.md) in the repository walks through adding a tool step by step.
