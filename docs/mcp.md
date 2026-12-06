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

## Compact mode (the default)

Hundreds of tool schemas would fill an agent's context before it does any work, and some clients cap the number of tools a server may offer. So by default the server lists three tools, and the whole `tools/list` response is under 2 KB:

| Tool | Arguments | What it returns |
| --- | --- | --- |
| `search_tools` | `query` (keywords, optional), `category` (optional), `limit` (1 to 200, default 25) | Matching tool and alias names with one-line summaries, whether each writes files, and the total number of matches |
| `describe_tool` | `name` | The tool's summary, category, whether it writes files, its strict JSON Schema as `inputSchema`, and runnable `examples` |
| `run_tool` | `name`, `arguments` | The tool's text result and the same JSON that `kimoyo <tool> --json` prints, plus links to written files |

A typical exchange:

1. `search_tools {"query": "merge pdf"}` returns `pdf-merge: Combine several PDFs into one, in the order given` among others.
2. `describe_tool {"name": "pdf-merge"}` returns the schema: `inputs` is an array of 2 to 500 existing paths, `output` is an optional path.
3. `run_tool {"name": "pdf-merge", "arguments": {"inputs": ["report.pdf", "appendix.pdf"], "output": "both.pdf"}}` merges them.

Aliases work in every step: `describe_tool {"name": "jpg-to-png"}` describes the alias, reports `aliasOf: "image-convert"` and the preset it applies, and `run_tool` with an alias name applies the preset for you.

Leave `query` empty and pass a `category` to list a whole area. Categories are `image`, `pdf`, `media`, `data`, `developer`, `text`, `design`, `files`, `security`, `business`, `social` and `utilities`; the server's instructions list them with their tool counts.

## Direct mode

To expose tools directly instead, pass `--tools` with `all`, or a comma-separated list of categories and tool names:

```bash
kimoyo mcp --tools all
kimoyo mcp --tools image,pdf
kimoyo mcp --tools image-resize,pdf-merge,text-stats
kimoyo mcp install --tools pdf,image
```

Direct tools use snake_case names (`pdf_merge`), carry the original name as `title`, and have the category in their description. Each has annotations: `readOnlyHint` is true for tools that only read and compute and false for tools that write files; `destructiveHint` and `openWorldHint` are always false, because no tool deletes files or talks to the network.

```json
{
  "name": "pdf_merge",
  "title": "pdf-merge",
  "description": "Combine several PDFs into one, in the order given (PDF)",
  "inputSchema": {
    "type": "object",
    "properties": {
      "inputs": {
        "type": "array",
        "minItems": 2,
        "maxItems": 500,
        "items": { "type": "string", "minLength": 1, "maxLength": 4096 },
        "description": "PDF files to merge, in order (paths to existing files)"
      },
      "output": { "type": "string", "minLength": 1, "maxLength": 4096, "description": "Output PDF file" }
    },
    "required": ["inputs"],
    "additionalProperties": false
  },
  "annotations": { "readOnlyHint": false, "destructiveHint": false, "idempotentHint": false, "openWorldHint": false }
}
```

Which mode to use: compact suits general-purpose agents that may need any tool. Direct suits a focused agent that always does the same kind of work, for example a documents agent with `--tools pdf,business`, because it skips the search and describe round trips.

## Schemas and validation

Every tool's `inputSchema` is generated from the same parameter declarations that build the CLI flags, so it is always exact:

- Types: `string`, `integer`, `number`, `boolean`, arrays of strings, or JSON objects and arrays.
- Ranges and lengths: `minimum` and `maximum` for numbers, `minLength` and `maxLength` for text, `minItems` and `maxItems` for lists.
- Choices: `enum` lists every accepted value.
- Defaults: `default` shows what is used when an argument is left out.
- `required` lists the arguments without defaults, and `additionalProperties` is always false.

The server checks every call against the schema before the tool runs: types, required fields, ranges, lengths, enumerations, and that input files and folders exist (files up to 2 GiB). Unknown keys are rejected rather than ignored, so a misspelled argument never silently falls back to a default. The tools themselves can then rely on valid input.

Long text arguments have a file form: pass `<name>_file` (for example `text_file`) with a path instead of the text itself. The schema lists both, and a text argument is satisfied by either. This keeps large CSV, JSON or Markdown out of the agent's context.

## Examples in describe_tool

Most tools ship runnable examples, and `describe_tool` returns them with the schema. Each example has a title, the exact `arguments` object for `run_tool`, the equivalent `cli` line, and often a fragment of the expected output:

```json
{
  "title": "Merge two PDFs",
  "arguments": { "inputs": ["report.pdf", "appendix.pdf"], "output": "out/merged.pdf" },
  "cli": "kimoyo pdf-merge report.pdf appendix.pdf -o out/merged.pdf",
  "outputIncludes": "pages: 5"
}
```

The examples are part of the test suite, which runs each one against real sample files, so an agent can copy them with confidence. The same examples appear in the [tool reference](tools/README.md).

## Results

A successful call returns:

- `content[0]`: the readable text result, the same text the CLI prints, including `Wrote <file> (<size>) in <time>` for tools that write files.
- One `resource_link` per written file, with an absolute `file://` URI, the file name and its MIME type, so clients can open or attach the result.
- `structuredContent`: the same JSON object that `kimoyo <tool> --json` prints, with typed fields, a `files` array of paths and byte sizes, and `elapsed_ms`.

```json
{
  "content": [
    { "type": "text", "text": "Wrote both.pdf (4.1 KB) in 11ms\npages: 2\nfiles_merged: 2" },
    { "type": "resource_link", "uri": "file:///Users/me/project/both.pdf", "name": "both.pdf", "mimeType": "application/pdf" }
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

## Paths and output files

- Relative paths resolve against the folder the agent started the server in, usually the project folder. Absolute paths always work.
- Tools that write files take an optional `output`. Without it, the file goes next to the input with a descriptive suffix and never overwrites an existing file: `photo-resized.jpg`, then `photo-resized-2.jpg`.
- An `output` that names a file writes exactly there and replaces that file. An `output` that is an existing folder, or ends in `/`, receives derived names.

## Errors

Mistakes come back as tool results with `isError: true`, never as protocol errors, so the agent sees the message and can correct itself:

```json
{
  "content": [{ "type": "text", "text": "Invalid arguments: unknown argument `input`; this tool takes: inputs, output" }],
  "isError": true
}
```

- `Invalid arguments: ...` means the call did not match the schema or named a tool that does not exist. The message says what to change, and for an unknown tool it suggests the closest names.
- `Failed: ...` means the arguments were valid but the work failed, for example a damaged file or a wrong password.

The server never crashes on bad input. A line that is not valid JSON gets a JSON-RPC parse error (`-32700`), and an unknown method gets `-32601`.

## Concurrency

Each `tools/call` runs on its own thread, so an agent can start several calls at once and slow work does not block quick lookups. Responses carry the request `id` and may arrive in a different order than the requests. When the client closes standard input, the server finishes every call in flight and answers it before exiting.

## Protocol details

- Transport: newline-delimited JSON-RPC 2.0 over stdio.
- Protocol versions: `2025-11-25`, `2025-06-18`, `2025-03-26` and `2024-11-05`. The server answers with the version the client asks for, or the newest one.
- Capabilities: `tools` (the list does not change while the server runs). `resources/list`, `resources/templates/list` and `prompts/list` return empty lists, and `ping` is supported.
- The `initialize` result includes `instructions` that summarize what Kimoyo does, how paths and outputs work, and the categories with their tool counts.

## Try it by hand

You can talk to the server without an agent to see exactly what it returns:

```bash
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"shell","version":"1"}}}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"search_tools","arguments":{"query":"resize image","limit":3}}}' \
  | kimoyo mcp
```

For an interactive view, the MCP Inspector works too: `npx @modelcontextprotocol/inspector kimoyo mcp`.
