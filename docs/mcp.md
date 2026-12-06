# Using Kimoyo from AI agents

`kimoyo mcp` serves every Kimoyo tool over the Model Context Protocol on
standard input and output. Agents start it themselves; you never run it by hand.

## Connect your agents

```bash
kimoyo mcp install
kimoyo mcp install --agent claude-code --agent cursor
kimoyo mcp install --print
```

`install` finds the agents on this machine and adds a `kimoyo` server to each:

| Agent | Where the entry goes |
| --- | --- |
| Claude Code | `claude mcp add --scope user kimoyo -- kimoyo mcp` |
| Codex | `~/.codex/config.toml` |
| Cursor | `~/.cursor/mcp.json` |
| VS Code | `Code/User/mcp.json` |
| Windsurf | `~/.codeium/windsurf/mcp_config.json` |
| Gemini CLI | `~/.gemini/settings.json` |

Running it again changes nothing when the entry is already right. `--print`
shows the JSON to paste into any other client. Without a global install, point
the client at npx:

```json
{
  "mcpServers": {
    "kimoyo": { "command": "npx", "args": ["-y", "kimoyo", "mcp"] }
  }
}
```

## Compact by default

Hundreds of tool schemas would fill an agent's context before it does any work,
and some clients cap the number of tools. So by default the server offers three:

| Tool | What it does |
| --- | --- |
| `search_tools` | Finds tools by keywords and/or category and returns names with one-line summaries |
| `describe_tool` | Returns a tool's summary, whether it writes files, and the strict JSON Schema of its arguments |
| `run_tool` | Runs a tool with `{ "name": "...", "arguments": { ... } }` |

A typical exchange: `search_tools {"query": "merge pdf"}`, then
`describe_tool {"name": "pdf-merge"}`, then
`run_tool {"name": "pdf-merge", "arguments": {"input": ["a.pdf", "b.pdf"], "output": "both.pdf"}}`.

To expose tools directly instead, pass `--tools`:

```bash
kimoyo mcp --tools all
kimoyo mcp --tools image,pdf
kimoyo mcp --tools image-resize,pdf-merge,text-stats
kimoyo mcp install --tools pdf,image
```

Direct tools use snake_case names (`image_resize`) and carry annotations:
`readOnlyHint` is true for tools that only read and compute, false for tools
that write files.

## Arguments and results

- Every argument is checked against the tool's schema before the tool runs:
  types, required fields, integer and number ranges, string and list lengths,
  enumerations, and that input paths exist. Unknown keys are rejected.
- Long text arguments can be read from a file instead: pass `<name>_file`
  (for example `text_file`) rather than `text`.
- Relative paths resolve against the folder the agent started the server in.
- Tools that write files take an optional `output`. When it is missing, the
  file goes next to the input with a descriptive suffix and never overwrites
  an existing file.
- A result carries readable text plus `structuredContent` with the same JSON
  that `kimoyo <tool> --json` prints, including the paths and sizes of written
  files.
- Mistakes come back as tool results with `isError: true` and a message that
  starts with `Invalid arguments:` and says what to change. The server never
  crashes on bad input.
- Calls run concurrently, and the server answers every call before it exits.
