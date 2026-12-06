# Agent setup

Kimoyo works with any AI agent or editor that speaks the Model Context Protocol over stdio. For six popular clients one command writes the configuration for you; for the rest this page has the exact entry to add. Once connected, the agent can search, describe and run every Kimoyo tool on local files. See [MCP server](mcp.md) for what the server exposes.

## The quick way

```bash
kimoyo mcp install
```

```text
Claude Code  connected          claude mcp (user scope)
Codex        connected          /Users/me/.codex/config.toml
Cursor       connected          /Users/me/.cursor/mcp.json
```

`kimoyo mcp install` detects Claude Code, Codex, Cursor, VS Code, Windsurf and Gemini CLI and adds a `kimoyo` server to each one it finds. It is safe to run again: entries that are already right are reported as `already connected`, outdated ones are `updated`, and other servers in the same files are kept.

```bash
kimoyo mcp install --agent cursor --agent vs-code
kimoyo mcp install --tools pdf,image
kimoyo mcp install --print
kimoyo mcp install --json
```

- `--agent` limits the install to the named clients (`claude-code`, `codex`, `cursor`, `vs-code`, `windsurf`, `gemini-cli`) and configures them even if their folders do not exist yet.
- `--tools` writes a server that exposes tools directly instead of the compact three; see [Direct mode](mcp.md#direct-mode).
- `--print` prints the JSON entry instead of writing anything.

The entry points at `kimoyo` when the binary on your `PATH` is the one running the install, and at the binary's absolute path otherwise. If you later move or delete that binary, run `kimoyo mcp install` again. Restart the client, or reload its MCP servers, after any change.

## Choosing the command

Every configuration below uses `kimoyo` with the argument `mcp`, which assumes a global install (see [Installation](installation.md)). Without one, use your package manager's runner instead; it downloads Kimoyo on first use:

| Runner | `command` | `args` |
| --- | --- | --- |
| Global install | `kimoyo` | `["mcp"]` |
| npm | `npx` | `["-y", "kimoyo", "mcp"]` |
| bun | `bunx` | `["kimoyo", "mcp"]` |
| pnpm | `pnpm` | `["dlx", "kimoyo", "mcp"]` |
| yarn | `yarn` | `["dlx", "kimoyo", "mcp"]` |

Desktop apps on macOS do not always inherit your shell's `PATH`. If a client reports that `kimoyo` or `npx` cannot be found, use the absolute path from `which kimoyo` as the command. On Windows, some clients need runners wrapped in `cmd`: `"command": "cmd", "args": ["/c", "npx", "-y", "kimoyo", "mcp"]`.

## Claude Code

`kimoyo mcp install` runs this for you:

```bash
claude mcp add --scope user kimoyo -- kimoyo mcp
```

`--scope user` makes Kimoyo available in every project. To share it with a team instead, add it to the project's `.mcp.json`:

```json
{
  "mcpServers": {
    "kimoyo": { "command": "kimoyo", "args": ["mcp"] }
  }
}
```

Check it with `claude mcp get kimoyo`, or `/mcp` inside a session.

## Codex

Add a section to `~/.codex/config.toml`:

```toml
[mcp_servers.kimoyo]
command = "kimoyo"
args = ["mcp"]
```

## Cursor

Global configuration lives in `~/.cursor/mcp.json`; a project can have its own `.cursor/mcp.json`:

```json
{
  "mcpServers": {
    "kimoyo": { "command": "kimoyo", "args": ["mcp"] }
  }
}
```

Kimoyo then appears under Settings, MCP, where you can toggle it.

## VS Code

VS Code uses a `servers` key and an explicit `type`. The user configuration is `mcp.json` in the VS Code user folder (`~/Library/Application Support/Code/User` on macOS, `%APPDATA%\Code\User` on Windows, `~/.config/Code/User` on Linux), which the command palette opens with "MCP: Open User Configuration". For one workspace, use `.vscode/mcp.json`:

```json
{
  "servers": {
    "kimoyo": { "type": "stdio", "command": "kimoyo", "args": ["mcp"] }
  }
}
```

The tools are available to Copilot in agent mode.

## Windsurf

Add the server to `~/.codeium/windsurf/mcp_config.json`:

```json
{
  "mcpServers": {
    "kimoyo": { "command": "kimoyo", "args": ["mcp"] }
  }
}
```

## Gemini CLI

Add the server to `~/.gemini/settings.json`, or to `.gemini/settings.json` in a project:

```json
{
  "mcpServers": {
    "kimoyo": { "command": "kimoyo", "args": ["mcp"] }
  }
}
```

Run `/mcp` inside Gemini CLI to see the connected servers and their tools.

## Zed

Add a context server to Zed's `settings.json` (Zed, Settings, Open Settings):

```json
{
  "context_servers": {
    "kimoyo": {
      "source": "custom",
      "command": "kimoyo",
      "args": ["mcp"]
    }
  }
}
```

The tools are available in the Agent Panel.

## Cline

Open Cline's MCP Servers view, choose "Configure MCP Servers", and add Kimoyo to `cline_mcp_settings.json`:

```json
{
  "mcpServers": {
    "kimoyo": {
      "command": "kimoyo",
      "args": ["mcp"],
      "disabled": false
    }
  }
}
```

## Continue

Create `.continue/mcpServers/kimoyo.yaml` in your workspace, or add the `mcpServers` entry to your `config.yaml`:

```yaml
name: Kimoyo
version: 0.0.1
schema: v1
mcpServers:
  - name: kimoyo
    command: kimoyo
    args:
      - mcp
```

MCP tools are used in Continue's agent mode.

## Claude Desktop and other clients

Any client that launches stdio servers takes the same three fields: a name, a command and its arguments. Most use the `mcpServers` shape that `kimoyo mcp install --print` prints, for example Claude Desktop's `claude_desktop_config.json`:

```json
{
  "mcpServers": {
    "kimoyo": { "command": "kimoyo", "args": ["mcp"] }
  }
}
```

To expose tools directly, add `--tools` to the arguments, for example `["mcp", "--tools", "pdf,image"]`.

## Check that it works

Ask the agent something only Kimoyo can do locally, for example "make a QR code for `https://example.com` and save it as qr.png" or "how many pages are in report.pdf?". It should call `search_tools`, then `describe_tool`, then `run_tool`. If the tools do not show up, see [Troubleshooting](troubleshooting.md).

## Removing Kimoyo from an agent

Delete the `kimoyo` entry from the file listed above, or for Claude Code run `claude mcp remove --scope user kimoyo`. [Installation](installation.md#remove-the-mcp-entries) lists every location.
