# CLI reference

Every Kimoyo tool is a subcommand of one binary: `kimoyo <tool> [arguments]`. All tools share the same conventions for arguments, input, output, JSON and exit codes, because the command line is generated from the same declaration that defines each tool. Learn the rules on this page once and they apply to every tool in the [tool reference](tools/README.md).

## Built-in commands

| Command | What it does |
| --- | --- |
| `kimoyo list [category]` | Lists tools, grouped by category. Categories: `image`, `pdf`, `media`, `data`, `developer`, `text`, `design`, `files`, `security`, `business`, `social`, `utilities` |
| `kimoyo search <words>...` | Finds tools and aliases by keywords, best matches first |
| `kimoyo describe <tool>` | Shows a tool's parameters, types and defaults; with `--json`, its full JSON Schema and examples |
| `kimoyo <tool> --help` | Shows the arguments of one tool, with types, ranges and choices |
| `kimoyo run <tool>` | Runs a tool with JSON arguments and streams progress and the result as JSON lines; see [Apps that run Kimoyo](#apps-that-run-kimoyo) |
| `kimoyo session` | Keeps one process open and runs tools sent as JSON lines on standard input, for editors that call many tools in a row; see [Apps that run Kimoyo](#apps-that-run-kimoyo) |
| `kimoyo catalog` | Prints every tool with its parameters as one JSON document; see [Apps that run Kimoyo](#apps-that-run-kimoyo) |
| `kimoyo timeline-preview` | Plays a [timeline plan](timeline-plan.md) for an editor: commands as JSON lines on stdin, frames in a shared file and sound on the output device; see [Timeline preview](timeline-preview.md). macOS and Linux |
| `kimoyo mcp` | Serves the tools to an AI agent over MCP; see [MCP server](mcp.md) |
| `kimoyo mcp install` | Connects the AI agents installed on this machine; see [Agent setup](agents.md) |
| `kimoyo completions <shell>` | Prints a completion script for `bash`, `elvish`, `fish`, `powershell` or `zsh` |
| `kimoyo update` | Updates Kimoyo the same way it was installed; `--check` only reports; see [Updating](installation.md#updating) |
| `kimoyo --version` | Prints the version |

```bash
kimoyo list pdf
kimoyo search merge pdf
kimoyo describe image-resize
kimoyo describe pdf-merge --json
```

Running `kimoyo` with no arguments prints the command list and a count of tools per category.

## Positional arguments and flags

Each tool has at most one positional argument, usually its main input: the image to resize, the PDFs to merge or the text to transform. Every other parameter is a flag named after the parameter in kebab-case, so the `page_size` parameter is `--page-size`. The output path is always `-o` or `--output`.

```bash
kimoyo image-resize photo.jpg --width 1200
kimoyo pdf-merge report.pdf appendix.pdf -o both.pdf
kimoyo case "Hello Big World" --to snake
```

The positional argument can also be passed as a flag with its own name, which helps in scripts and when a value starts with a dash:

```bash
kimoyo image-resize --input photo.jpg --width 1200
```

Flags can come in any order. When a flag takes several values (see lists below), put it after the positional argument or use the flag form of the positional, so the shell words are not read as more list items.

## Argument kinds

Every parameter has one of these kinds. `kimoyo <tool> --help` prints the kind and its limits in brackets after each description, for example `[integer, 1 to 20000]`.

| Kind | On the command line | Checked before the tool runs |
| --- | --- | --- |
| Text | `--title "Quarterly report"` | Length in characters, for example 1 to 200. Long text can come from a file or standard input, see below |
| Integer | `--width 1200` | Whole number within a range; negative numbers are allowed where the range allows them |
| Number | `--gamma 1.8` | Decimal number within a range |
| Boolean | `--landscape` | A switch: present means true. Booleans default to false |
| Choice | `--format webp` | One of a fixed set of values, listed in `--help` and completed by the shell |
| File | `report.pdf` | Path to an existing file; any size when the tool streams it, up to half of the RAM when it reads the whole file |
| Files | `a.pdf b.pdf c.pdf` | One or more existing files, with a minimum and maximum count (`pdf-merge` needs 2 to 500) |
| Folder | `./project` | Path to an existing folder |
| Output | `-o out/` | Path to write to: a file, or a folder for several results |
| List | `--columns name email` | Several short strings after one flag |
| JSON | `--claims '{"sub":"42"}'` | A JSON object or array, quoted for the shell |

Unknown flags, wrong types, out-of-range numbers, values that are not in a choice list and paths that do not exist are rejected with exit code 2 and a message that names the argument:

```text
$ kimoyo image-resize photo.jpg --width 0
error: `width` must be between 1 and 20000, got 0
```

## Long text: inline, from a file, or from standard input

Parameters of the text kind take their value inline. The positional text of a text tool is the text itself, not a file name: `kimoyo csv-to-json people.csv` converts the eleven characters `people.csv`, not the file.

Every long text parameter has a file form named `--<name>-file`, which reads the value from a UTF-8 file:

```bash
kimoyo csv-to-json --text-file people.csv
kimoyo markdown-to-pdf --text-file notes.md -o notes.pdf
```

When a tool's positional argument is long text and you give neither the text nor its file, Kimoyo reads standard input:

```bash
echo "Hello World" | kimoyo kebab-case
cat people.csv | kimoyo csv-to-json
pbpaste | kimoyo text-stats
```

`--help` says so with the line "Text can also be piped on standard input." Passing both the inline value and the file form is an error. Over MCP the file form is the `<name>_file` argument, for example `text_file`.

## Output files

Tools that write files follow the same rules everywhere:

- Without `-o`, the result goes next to the input with a descriptive suffix: `photo.jpg` becomes `photo-resized.jpg`, `report.pdf` becomes `report-protected.pdf`. Tools without an input file use a sensible base name.
- A derived name never overwrites an existing file. If `photo-resized.jpg` exists, the next run writes `photo-resized-2.jpg`, then `photo-resized-3.jpg`.
- `-o` with a file path writes exactly there and replaces that file if it exists. Missing parent folders are created.
- `-o` with an existing folder, or any path ending in `/`, writes the derived names inside that folder, again without overwriting.
- The output format usually follows the extension you give, for example `-o photo.webp`, unless the tool has an explicit `--format`.

Every tool that writes files reports each path and size, and how long the work took:

```text
$ kimoyo image-resize photo.jpg --width 1200
Wrote photo-resized.jpg (298.3 KB) in 241ms
width: 1200
height: 675
format: jpeg
```

## Batch inputs

Tools whose positional argument is a list of files process all of them in one run, up to 1,000 files. With several inputs, `-o` names a folder:

```bash
kimoyo image-resize *.jpg --width 1600 -o web/
kimoyo image-convert *.png --format webp -o out/
kimoyo remove-metadata *.jpg
```

```text
Wrote 2 files in 36ms:
out/a-resized.png (3.8 KB)
out/b-resized.png (3.8 KB)
count: 2
sizes: ["200x105","200x105"]
```

Two inputs with the same file name in different folders still get distinct outputs (`photo-resized.jpg` and `photo-resized-2.jpg`).

## JSON output

`--json` works on every tool and built-in command. It prints one JSON object with the same data the text output shows, typed, plus `elapsed_ms`. Tools that write files include a `files` array with each path and size in bytes:

```bash
kimoyo image-resize photo.jpg --width 100 --json
```

```json
{
  "files": [
    { "path": "photo-resized.jpg", "bytes": 1781 }
  ],
  "width": 100,
  "height": 53,
  "format": "jpeg",
  "elapsed_ms": 33.16
}
```

Tools that return text put it under `result`. Errors with `--json` print `{"error": "..."}` on standard output and still set the exit code, so scripts can parse both cases:

```json
{
  "error": "`width` must be between 1 and 20000, got 0"
}
```

`kimoyo list --json`, `kimoyo search <words> --json` and `kimoyo describe <tool> --json` return machine-readable listings and schemas.

## Apps that run Kimoyo

Apps that use Kimoyo as their engine call two commands with stable, versioned output.

`kimoyo catalog` prints one JSON document: `protocol` (the format version, currently `1`), `version`, the `categories`, and every tool with its `name`, `title`, `category`, `summary`, `workspace`, `writes_files`, `network`, `terminal`, `input` (the main input parameter, if any), `input_mode` (`file`, or `text` for tools that read text and also take it from a file through `input_file_key`), `input_min`, `input_max`, `accepts` (file extensions the main input takes, `*` for any), `params` (each with `name`, `label`, `help`, `kind`, `required`, `default`, bounds or `options`, and `positional`; a structured parameter also has a `shape`, with `fields` for a `record` and `rows` (its `key`, `template`, `canvas` and `variants`, each with its own `fields`) for `rows`, where every field has a `name`, `label`, `kind`, `main` and its bounds or `options`), `input_schema`, `result_fields` and `aliases`.

`kimoyo run <tool>` takes the arguments as a JSON object, from `--args` or standard input, and prints one JSON object per line:

```bash
echo '{"input": "clip.webm", "output": "clip.mp4"}' | kimoyo run video-converter
```

```json
{"event":"started","tool":"video-converter"}
{"event":"progress","done":12,"total":48,"message":"12 of 48 frames"}
{"event":"result","text":"Wrote clip.mp4 (210.4 KB) in 1.21s","data":{"files":[{"path":"clip.mp4","bytes":215449}],"elapsed_ms":1210.5},"files":["clip.mp4"]}
```

The first line is `started` once the run can be cancelled, and the last line is always a `result` or an `error` with a `kind` of `invalid`, `unsupported`, `cancelled` or `failed` and a `message`, and the exit code matches the kind. `SIGINT` or `SIGTERM` cancels the run at its next progress step; a second signal stops it at once. Files are written under a temporary name and renamed when complete, so a cancelled run never leaves a half-written output.

`kimoyo session` saves starting a process for every call, which matters for editors that render pages or thumbnails while the user scrolls. Each line on standard input is one request: `id` (any JSON value, echoed back), `tool` and `args`. Requests run one at a time in the order they arrive, and every line the session prints is a `run` event with the request's `id` added. A line `{"cancel": <id>}` drops that request if it has not started, answering it with a `cancelled` error, or stops it at its next progress step if it is running. The session ends when standard input closes, after the requests already sent have finished.

```bash
printf '%s\n' '{"id":1,"tool":"pdf-to-image","args":{"input":"report.pdf","pages":"1","dpi":72,"output":"p1.png"}}' '{"id":2,"tool":"pdf-page-count","args":{"input":"report.pdf"}}' | kimoyo session
```

```json
{"event":"started","tool":"pdf-to-image","id":1}
{"event":"progress","done":0.0,"total":1.0,"message":"0 of 1 pages","id":1}
{"event":"progress","done":1.0,"total":1.0,"message":"1 of 1 pages","id":1}
{"event":"result","text":"Wrote p1.png (20.6 KB) in 11ms\npages: 1\ndpi: 72.0\nformat: png\nimages: [{\"page\":1,\"width\":612,\"height\":792}]","data":{"files":[{"path":"p1.png","bytes":21128}],"pages":1,"dpi":72.0,"format":"png","images":[{"page":1,"width":612,"height":792}],"elapsed_ms":10.55},"files":["p1.png"],"id":1}
{"event":"started","tool":"pdf-page-count","id":2}
{"event":"result","text":"2","data":{"total":2,"files":[{"path":"report.pdf","pages":2}],"elapsed_ms":0.19},"files":[],"id":2}
```

An app that ships its own copy of Kimoyo places a `kimoyo.managed` file next to the binary, holding the app's name. `kimoyo update` then refuses to replace that copy and names the app that manages it.

## Timing

Results that write files end their first line with `in <time>`: `0.7ms`, `241ms` or `3.39s`. Tools that print text show `done in <time>` on standard error when standard error is a terminal, so pipes and redirected output stay clean. With `--json`, the time is the `elapsed_ms` field in milliseconds. The time covers argument validation and the work itself, not process start.

## Exit codes

| Code | Meaning |
| --- | --- |
| `0` | Success, including `--help` and `--version` |
| `1` | The tool ran and failed, for example a corrupt file or a wrong PDF password |
| `2` | Invalid arguments: unknown tool or flag, wrong type, out of range, missing required argument, missing input file |
| `3` | The input is not supported, for example a format the tool cannot read |
| `130` | The run was cancelled |

```bash
if kimoyo pdf-info contract.pdf --json > info.json; then
  echo "ok"
else
  echo "failed with $?"
fi
```

An unknown tool name exits with 2 and suggests similar commands.

## Aliases

Many tools answer to more than one name. `merge-pdf` is the same as `pdf-merge`, and some aliases also preset arguments: `jpg-to-png` is `image-convert --format png`. Aliases are hidden from `kimoyo --help` but work everywhere, including `describe`, `search` and MCP:

```text
$ kimoyo describe jpg-to-png
jpg-to-png (image)
Convert JPEG photos to PNG
Alias of image-convert
  preset format = png
```

## Shell completions

`kimoyo completions <shell>` prints a completion script for `bash`, `elvish`, `fish`, `powershell` or `zsh` that covers every tool, flag and choice. The scripts are large, so write them to a file once instead of generating them at every shell start:

```bash
mkdir -p ~/.config/fish/completions
kimoyo completions fish > ~/.config/fish/completions/kimoyo.fish
```

[Installation](installation.md#shell-completions) has the exact steps for each shell.

## Limits

- Input files: no size limit for video, audio, archive, hash, encryption and compare inputs, which are read as a stream. Tools that read the whole file, such as image, PDF and data tools, accept files up to half of the computer's RAM; see [Limitations](limitations.md#input-limits).
- Batch inputs: at most 1,000 files per run.
- Text: each parameter declares its own limit. General text accepts up to 16 MiB, data tools such as the CSV converters up to 1 GiB, and short fields such as titles a few hundred characters.
- Paths: at most 4,096 bytes.

See [Limitations](limitations.md) for what the tools themselves cannot do yet.
