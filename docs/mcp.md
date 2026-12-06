# MCP server

`kimoyo mcp` serves every Kimoyo tool over the [Model Context Protocol](https://modelcontextprotocol.io) on standard input and output. Agents start it themselves as a subprocess; you never run it by hand. The server is part of the same binary as the CLI, so an agent gets exactly the tools, validation and output rules described in the [CLI reference](cli.md), with nothing uploaded and nothing else to install.

## Connect your agents

```bash
kimoyo mcp install
kimoyo mcp install --agent claude-code --agent cursor
kimoyo mcp install --print
```

`install` finds the agents on this machine and adds a `kimoyo` server to each:

| Agent | `--agent` | Where the entry goes |
| --- | --- | --- |
| Claude Code | `claude-code` | `claude mcp add --scope user kimoyo -- kimoyo mcp` |
| Codex | `codex` | `~/.codex/config.toml` |
| Cursor | `cursor` | `~/.cursor/mcp.json` |
| VS Code | `vs-code` | `mcp.json` in the VS Code user folder |
| Windsurf | `windsurf` | `~/.codeium/windsurf/mcp_config.json` |
| Gemini CLI | `gemini-cli` | `~/.gemini/settings.json` |

Running it again changes nothing when the entry is already right, and other servers in those files are left alone. `--print` shows the JSON to paste into any other client. [Agent setup](agents.md) has the exact configuration for every client, including Zed, Cline and Continue, and for running through npx, bunx, pnpm dlx or yarn dlx without a global install:

```json
{
  "mcpServers": {
    "kimoyo": { "command": "npx", "args": ["-y", "kimoyo", "mcp"] }
  }
}
```

## Claude Code plugin

The repository is also a Claude Code plugin marketplace. The plugin registers the `kimoyo` MCP server and adds a short skill that tells Claude when to reach for Kimoyo instead of writing a script:

```bash
claude plugin marketplace add pulkitxm/kimoyo
claude plugin install kimoyo@kimoyo
```

The plugin runs `kimoyo mcp`, so install the binary first. `kimoyo mcp install` from an npm install registers the native binary's absolute path rather than the Node launcher, so the server still starts when Node is broken.

## Compact mode (the default)

Hundreds of tool schemas would fill an agent's context before it does any work, and some clients cap the number of tools a server may offer. So by default the server lists four tools, and the whole `tools/list` response is a few KB:

| Tool | Arguments | What it returns |
| --- | --- | --- |
| `search_tools` | `query` (keywords, optional), `category` (optional), `limit` (1 to 200, default 25) | Tools ranked by how well they match, with one-line summaries, matching alias names, whether each writes files, and the total |
| `describe_tool` | `name` | The tool's summary, category, whether it writes files, its strict JSON Schema as `input_schema`, the fields its result can hold as `result_fields`, and runnable `examples` |
| `run_tool` | `name`, `arguments`, `preview` (optional) | The tool's text result and the same JSON that `kimoyo <tool> --json` prints, links to written files and an image preview |
| `run_pipeline` | `steps` (1 to 20 of `name` and `arguments`), `preview` (optional) | Runs the steps in order; `"$previous"` in a step's arguments stands for the files the step before wrote |

A typical exchange:

1. `search_tools {"query": "merge pdf"}` returns `pdf-merge: Combine several PDFs into one, in the order given` first.
2. `describe_tool {"name": "pdf-merge"}` returns the schema: `input` takes 2 to 500 existing paths (or a folder or glob), `output` is an optional path.
3. `run_tool {"name": "pdf-merge", "arguments": {"input": ["report.pdf", "appendix.pdf"], "output": "both.pdf"}}` merges them.

Search ranks every tool by how many query words match its name, aliases, summary and choices, so "extract audio from video", "hash file sha256" or "concatenate videos" find the right tool. Words are stemmed, matched as whole words and expanded through a synonym table (join and concatenate, checksum and hash, thumbnail and frame). "X to Y" phrasing prefers tools that produce Y. When nothing matches, the closest names come back with `nearest: true`, and words that no tool mentions are named in `note`, which usually means the format or feature is not supported.

Aliases work in every step: `describe_tool {"name": "jpg-to-png"}` describes the alias, reports `alias_of: "image-convert"` and the typed preset it applies (also shown as the schema default), and `run_tool` with an alias name applies the preset for you.

Leave `query` empty and pass a `category` to list a whole area. Categories are `image`, `pdf`, `media`, `data`, `developer`, `text`, `design`, `files`, `security`, `business`, `social` and `utilities`; the server's instructions list them with their tool counts.

A pipeline that resizes, compresses and converts in one call:

```json
{ "steps": [
  { "name": "image-resize", "arguments": { "input": "photos/*.jpg", "width": 1600 } },
  { "name": "image-compress", "arguments": { "input": "$previous", "quality": 80 } },
  { "name": "image-convert", "arguments": { "input": "$previous", "format": "webp" } }
] }
```

Intermediate files go to a temp folder and the last step writes next to the first step's input unless it has its own `output`.

## Direct mode

To expose tools directly instead, pass `--tools` with `all`, or a comma-separated list of categories and tool names:

```bash
kimoyo mcp --tools image,pdf
kimoyo mcp --tools image-resize,pdf-merge,text-stats
kimoyo mcp install --tools pdf,image
```

`--tools all` lists every schema, about 500 KB or well over 100k tokens, which crowds out the agent's own context. Prefer compact mode, or a few categories as a profile, for example `--tools pdf,business` for a documents agent or `--tools image,design,social` for a design agent.

Direct tools use snake_case names (`pdf_merge`), carry the original name as `title`, and have the category in their description. Each has an `outputSchema` listing its result fields, and annotations: `readOnlyHint` is true for tools that only read and compute; tools that write files have `destructiveHint: true`, because `overwrite: true` lets them replace files; `openWorldHint` is true only for the tools that make network requests.

## Schemas and validation

Every tool's input schema is generated from the same parameter declarations that build the CLI flags, so it is always exact:

- Types: `string`, `integer`, `number`, `boolean`, arrays of strings, or JSON objects and arrays. File-list arguments accept one path or a list.
- Ranges and lengths: `minimum` and `maximum` for numbers, `minLength` and `maxLength` for text, `minItems` and `maxItems` for lists.
- Choices: `enum` lists every accepted value.
- Defaults: `default` shows what is used when an argument is left out.
- `required` lists the arguments without defaults, and `additionalProperties` is always false.

The server checks every call against the schema before the tool runs: types, required fields, ranges, lengths, enumerations, and that input files and folders exist (files up to 2 GiB). Unknown keys are rejected rather than ignored, so a misspelled argument never silently falls back to a default.

A few obvious forms are accepted and converted rather than rejected: numbers and booleans sent as strings (`"7"`, `"true"`), whole floats for integers, numbers for numeric choices (`90` for `"90"`), choices in another case or by a common synonym (`jpg`, `tif`, `yml`), and times such as `90`, `1:30`, `00:01:30.5` or `1.5s` for arguments measured in seconds.

Long text arguments have a file form: pass `<name>_file` (for example `text_file`) with a path instead of the text itself. When the text you pass is itself the name of a file, the result carries a note suggesting `<name>_file`.

## Examples in describe_tool

Most tools ship runnable examples, and `describe_tool` returns them with the schema. Each example has a title, the exact `arguments` object for `run_tool`, the equivalent `cli` line, and often a fragment of the expected output:

```json
{
  "title": "Merge two PDFs",
  "arguments": { "input": ["report.pdf", "appendix.pdf"], "output": "out/merged.pdf" },
  "cli": "kimoyo pdf-merge report.pdf appendix.pdf -o out/merged.pdf",
  "output_includes": "pages: 5"
}
```

The examples are part of the test suite, which runs each one against real sample files and records the fields each result holds, so an agent can copy them with confidence.

## Results

A successful call returns:

- `content[0]`: the readable text result, the same text the CLI prints, including `Wrote <file> (<size>) in <time>` for tools that write files.
- One `resource_link` per written file, with an absolute `file://` URI, the file name and its MIME type.
- An `image` block with a preview of the first image, SVG or PDF the tool wrote: a JPEG or PNG at most 768 pixels on a side and about 200 KB. Pass `preview: false` to skip it, or `preview: true` on a read-only tool such as `image-metadata` to preview its input. `kimoyo mcp --no-previews` turns previews off for every call.
- `structuredContent`: the same JSON object that `kimoyo <tool> --json` prints, with typed snake_case fields, a `files` array of paths and byte sizes, and `elapsed_ms`.

```json
{
  "content": [
    { "type": "text", "text": "Wrote both.pdf (4.1 KB) in 11ms\npages: 2\nfiles_merged: 2" },
    { "type": "resource_link", "uri": "file:///Users/me/project/both.pdf", "name": "both.pdf", "mimeType": "application/pdf" },
    { "type": "image", "mimeType": "image/jpeg", "data": "/9j/4AAQ..." }
  ],
  "isError": false,
  "structuredContent": {
    "files": [{ "path": "both.pdf", "bytes": 4199 }],
    "pages": 2,
    "files_merged": 2,
    "elapsed_ms": 10.74
  }
}
```

Text tools return their text in `content` and under `result` in `structuredContent`.

Results are bounded. When the text and structured result together pass about 24 KB, for example a 300,000-row CSV converted to JSON without `output`, the full result is written to a file in the system temp folder (`kimoyo-results/`) and the reply holds the first part, `truncated: true`, `full_result` (the path), `full_bytes` and a shortened `preview` of the structured result. This keeps replies under client output limits; read the file, or pass `output` to choose where results like this go.

## Paths and output files

- Relative paths resolve against the client's first root when the client shares roots (the server asks for them after `initialized`, and again on `notifications/roots/list_changed`), otherwise against the folder the server started in. The server instructions name that folder, and path errors show the resolved path and the folder relative paths start from.
- Absolute paths, `~/...` and `file://` URIs (including the ones the server returns) all work.
- File-list arguments such as `input` take one path, a list of paths, a folder (its files, without hidden ones) or a glob such as `photos/*.jpg` or `shots/**/*.png`.
- Tools that write files take an optional `output`. Without it, the file goes next to the input with a descriptive suffix and never overwrites an existing file: `photo-resized.jpg`, then `photo-resized-2.jpg`.
- An `output` that names an existing file is refused unless `overwrite` is true. This also stops a tool from writing over its own input.
- When one file is written, an `output` without an extension gets the right one (`small` becomes `small.png`). When several files are written, `output` must be a folder; an `output` that is an existing folder, or ends in `/`, receives derived names.
- Tools that only read and compute also take `output`, to save their result instead of returning it: a `.json` name saves the structured result, any other name the text.
- `kimoyo mcp --confine` refuses any path outside that folder, including `../` escapes and symlinks that lead out of it.

## Errors

Mistakes come back as tool results with `isError: true`, never as protocol errors, so the agent sees the message and can correct itself:

```json
{
  "content": [{ "type": "text", "text": "Invalid arguments: unknown argument `inputs`; this tool takes: input, output, overwrite" }],
  "isError": true
}
```

- `Invalid arguments: ...` means the call did not match the schema or named a tool that does not exist. The message says what to change, and for an unknown tool it suggests the closest names.
- `Unsupported input: ...` means the file cannot be handled: an unsupported format or codec, or a damaged or truncated file. Retrying with other arguments will not help.
- `Failed: ...` means the arguments were valid but the work failed, for example a network error.
- `Cancelled: ...` appears only in the CLI; over MCP a cancelled call gets no reply, as the protocol requires.

The CLI uses the same classes as exit codes: 2 for invalid arguments, 3 for unsupported input, 1 for failures.

The server never crashes on bad input. A line that is not valid JSON gets a JSON-RPC parse error (`-32700`), an unknown method gets `-32601`, and any request but `initialize` and `ping` before initialization gets `-32002`.

## Progress and cancellation

When a `tools/call` carries `_meta.progressToken`, long jobs send `notifications/progress` with `progress`, `total` and a message such as `450 of 3600 frames`, at most four times a second. A `notifications/cancelled` for a running call stops it at the next frame, page or step, and the server sends no response for it.

## Concurrency

Each `tools/call` runs on its own thread, so an agent can start several calls at once and slow work does not block quick lookups. Responses carry the request `id` and may arrive in a different order than the requests. When the client closes standard input, the server finishes every call in flight and answers it before exiting.

## Resources, prompts and completion

- Resources: `kimoyo://guide` (how to use Kimoyo from an agent), `kimoyo://formats` and `kimoyo://limitations` (the format and limitation pages), `kimoyo://tools/<category>` (every tool in a category), and the template `kimoyo://tool/{name}` (a tool's description as JSON).
- Prompts: `prepare-images-for-web`, `clean-pdf-for-sharing` and `make-social-assets`, each taking a `path`.
- `completion/complete` completes file paths for prompt arguments and category names for resources.

## Protocol details

- Transport: newline-delimited JSON-RPC 2.0 over stdio.
- Protocol versions: `2025-11-25`, `2025-06-18`, `2025-03-26` and `2024-11-05`. The server answers with the version the client asks for, or the newest one.
- Capabilities: `tools`, `resources`, `prompts`, `completions` and `logging` (`logging/setLevel` is accepted). Lists do not change while the server runs. `ping` is supported.
- The `initialize` result includes `instructions` that summarize what Kimoyo does, the folder relative paths start from, how outputs and previews work, which tools use the network, and the categories with their tool counts.

## Try it by hand

You can talk to the server without an agent to see exactly what it returns:

```bash
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"shell","version":"1"}}}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"search_tools","arguments":{"query":"resize image","limit":3}}}' \
  | kimoyo mcp
```

For an interactive view, the MCP Inspector works too: `npx @modelcontextprotocol/inspector kimoyo mcp`.
