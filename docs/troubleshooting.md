# Troubleshooting

This page lists problems people actually run into with Kimoyo and how to fix them: installation and `PATH` issues, error messages and exit codes, MCP connections, and output files. The error texts below are copied from real runs. If your problem is not here, see [Report a bug](#report-a-bug).

## `kimoyo: command not found`

The binary is installed but its folder is not on your `PATH`. Find where it went:

| Installed with | Folder |
| --- | --- |
| Shell installer | `~/.local/bin`, or your `KIMOYO_INSTALL_DIR` |
| PowerShell installer | `%LOCALAPPDATA%\Programs\kimoyo`, or your `KIMOYO_INSTALL_DIR` |
| Homebrew | `$(brew --prefix)/bin` |
| Scoop | `~\scoop\shims` |
| apt, dnf, pacman, apk | `/usr/bin` |
| Cargo, cargo-binstall | `~/.cargo/bin` |
| deno | `~/.deno/bin` |
| npm | The `bin` folder of `npm prefix -g` (on Windows, the prefix folder itself) |
| pnpm | The folder `pnpm bin -g` prints; run `pnpm setup` once if it has none |
| bun | `~/.bun/bin` |

Add the folder to your shell's startup file as shown in [Installation](installation.md#add-the-install-folder-to-path) and open a new terminal. On Windows, a `PATH` change made with `SetEnvironmentVariable` only reaches terminals opened afterwards.

If `kimoyo` runs but is an old version, more than one copy is installed. `which -a kimoyo` (or `where.exe kimoyo` on Windows) lists them in `PATH` order; remove the ones you do not want.

## The npm package says a platform package is missing

```text
kimoyo: the kimoyo-linux-x64 package is missing. Reinstall without --no-optional, for example: npm i -g kimoyo
```

The `kimoyo` npm package is only a launcher. The binary lives in an optional dependency named for your platform (`kimoyo-darwin-arm64`, `kimoyo-darwin-x64`, `kimoyo-linux-arm64`, `kimoyo-linux-x64` or `kimoyo-win32-x64`), and the launcher stops with this message when that package is not installed. The usual causes:

- Optional dependencies were turned off: `--omit=optional`, `--no-optional`, `optional=false` in `.npmrc`, or `--ignore-optional` with yarn. Reinstall without them.
- A lockfile created on another OS or CPU was reused, so the package manager skipped the package for your platform. Delete `node_modules` and the lockfile, then install again.
- `node_modules` was copied from another machine, for example into a Docker image built on a Mac. Install inside the target environment instead.

A different message means your platform has no prebuilt binary at all:

```text
kimoyo: no prebuilt binary for linux ia32. Build from source: cargo install kimoyo
```

Use `cargo install kimoyo` there. See [Installation](installation.md#cargo).

## macOS blocks a downloaded binary

A binary downloaded with a web browser carries the `com.apple.quarantine` attribute, and Gatekeeper refuses to run it with a message that the developer cannot be verified or that the file cannot be opened. Remove the attribute:

```bash
xattr -d com.apple.quarantine ~/.local/bin/kimoyo
```

Use the path where you put the binary. Binaries installed through npm, Cargo or the `curl` installer are not quarantined.

## `permission denied` when running the binary

A binary downloaded by hand is not executable yet:

```bash
chmod +x ~/.local/bin/kimoyo
```

The shell installer and the npm packages set the mode for you. If the error persists, check that the folder is not on a file system mounted with `noexec`.

## Exit codes

Every command exits with one of three codes:

| Code | Meaning |
| --- | --- |
| `0` | Success |
| `1` | The tool ran and failed, for example it could not write its output |
| `2` | Invalid arguments: a wrong flag, a value out of range, a missing or unreadable input, or an input that is not the expected kind of file |

In scripts, treat `2` as "fix the command" and `1` as "something went wrong while running it". Error messages go to standard error and start with `error:`. With `--json`, the error is printed to standard output instead, as `{"error": "..."}`, with the same exit code.

### Exit code 2: invalid arguments

A value outside the allowed range:

```text
$ kimoyo image-resize photo.png --width 0
error: `width` must be between 1 and 20000, got 0
```

A flag the tool does not have:

```text
$ kimoyo image-resize photo.png --bogus
error: unexpected argument '--bogus' found

  tip: to pass '--bogus' as a value, use '-- --bogus'

Usage: kimoyo image-resize <INPUT>...

For more information, try '--help'.
```

An unknown tool name gets suggestions:

```text
$ kimoyo image-shrink photo.png
error: unrecognized subcommand 'image-shrink'

  tip: some similar subcommands exist: 'image-compress', 'image-compare', 'image-convert', ...
```

A file that is missing or is not what the tool expects:

```text
$ kimoyo image-resize nothing.jpg --width 100
error: `input`: cannot read nothing.jpg: No such file or directory (os error 2)
$ kimoyo pdf-merge notes.pdf other.pdf -o both.pdf
error: notes.pdf is not a PDF file
```

`kimoyo <tool> --help` lists every flag with its type and range, and `kimoyo describe <tool>` shows the same as a parameter list. If you are not sure of the tool name, use `kimoyo search <words>`.

### Exit code 1: the tool failed

The arguments were valid but the work could not be done, for example the output folder is not writable:

```text
$ kimoyo image-resize photo.png --width 50 -o readonly/small.png
error: failed to write readonly/small.png: Permission denied (os error 13)
```

Check the path, permissions and free disk space. If the message points at Kimoyo itself rather than your files, [report it](#report-a-bug).

## A command hangs with no output

Tools whose main argument is text read it from standard input when you leave the argument out and standard input is not a terminal. In a script or a CI job where standard input is an open pipe that never closes, the tool waits for it. Pass the text as an argument or with `--<name>-file`:

```bash
kimoyo kebab-case "Hello World"
kimoyo kebab-case --text-file title.txt
```

Redirecting standard input from `/dev/null` (`< /dev/null`) also stops the wait: a missing argument then fails at once with `missing required argument` and exit code 2.

## "unknown argument" over MCP

Over MCP, arguments are checked strictly against the tool's JSON Schema, and a key the tool does not take is rejected:

```text
Invalid arguments: unknown argument `txt`; this tool takes: text, text_file, to
```

The message lists the keys the tool accepts. Common causes:

- Using CLI flag spelling. MCP argument names are snake_case (`max_width`), while CLI flags are kebab-case (`--max-width`).
- Guessing names. In compact mode, call `describe_tool` first to get the exact schema; then pass the arguments inside `run_tool`'s `arguments` object, not at the top level.
- Passing both `text` and `text_file`. Use one or the other.

Other `Invalid arguments:` messages (wrong type, out of range, missing required argument, input path does not exist) say what to change in the same way. See [MCP server](mcp.md#schemas-and-validation).

## An agent does not see the Kimoyo tools

1. Restart the client, or reload its MCP servers. Most agents read their MCP configuration only at startup.
2. Check what was written. `kimoyo mcp install` prints one line per agent with the outcome (`connected`, `updated`, `already connected` or `failed`) and the config location. Agents it did not detect are skipped silently; name them to force an entry:

   ```bash
   kimoyo mcp install --agent cursor --agent vs-code
   ```

   The accepted names are `claude-code`, `codex`, `cursor`, `vs-code`, `windsurf` and `gemini-cli`. Claude Code needs the `claude` command on `PATH`.
3. Compare with the expected entry. `kimoyo mcp install --print` prints the JSON that the installer would use, for pasting into any client:

   ```bash
   kimoyo mcp install --print
   ```

   The `command` is `kimoyo` when the running binary is the one on your `PATH`, and an absolute path otherwise. If that absolute path no longer exists (you moved, reinstalled or deleted the binary), run `kimoyo mcp install` again.
4. Check that the client can start the server. Many GUI apps do not inherit your shell's `PATH`, so a bare `kimoyo` command may not be found. Put the absolute path from `which kimoyo` in `command`, or use `npx` with `"args": ["-y", "kimoyo", "mcp"]`.
5. If `kimoyo mcp install` reports `failed` with "is not plain JSON", the config file has comments or trailing commas. Add the entry by hand from `--print`.
6. With `--tools`, only the selected tools are exposed. Without it, the agent sees four tools, `search_tools`, `describe_tool`, `run_tool` and `run_pipeline`, not hundreds. That is intended; see [MCP server](mcp.md#compact-mode-the-default).

If the tools appear but files are "not found", remember that relative paths resolve against the folder the agent started the server in, which is usually the project the agent was opened in. Pass absolute paths when in doubt.

## The output file did not overwrite the old one

Without `-o`, a tool that writes files puts the result next to the input with a descriptive suffix, and never replaces an existing file. If the name is taken, it adds `-2`, `-3` and so on:

```text
$ kimoyo image-resize q.png --width 50
Wrote q-resized.png (1.3 KB) in 4.2ms
$ kimoyo image-resize q.png --width 50
Wrote q-resized-2.png (1.3 KB) in 5.4ms
```

To write to an exact file, pass `-o` (or `--output`). An explicit file path is written as given and replaces an existing file:

```bash
kimoyo image-resize q.png --width 50 -o q-small.png
```

If `-o` names an existing folder, or ends with `/`, the derived name is used inside that folder and the `-2` rule still applies. With several inputs, `-o` is always treated as a folder.

## File too large for memory

```text
error: `input`: scan.pdf is 9.1 GiB, but `pdf-merge` reads the whole file into memory and this computer allows it at most 8.0 GiB, half of its 16.0 GiB of RAM
```

Tools that read the whole input into memory, such as image, PDF and data tools, refuse a file larger than half of the computer's RAM before they start, rather than running out of memory. Split or export a smaller file, or run the tool on a computer with more memory. Video, audio, archive, hash and encryption tools read their input as a stream and have no size limit. See [Limitations](limitations.md#input-limits).

## Text is not UTF-8

Text read with a `--<name>-file` flag (or `<name>_file` over MCP) must be valid UTF-8:

```text
error: `text_file`: notes.txt is not UTF-8 text
```

Convert the file first, for example `iconv -f WINDOWS-1252 -t UTF-8 notes.txt > notes-utf8.txt`, and remove a UTF-16 byte order mark if the file was saved as "Unicode" on Windows.

## Unsupported format

A tool that gets a file it cannot read exits with code 2 and names what it expected, for example:

```text
error: clip.webm is not an MP4, MOV, M4V or 3GP file; other video formats need a decoder, which Kimoyo does not include
```

Kimoyo reads and writes only the formats its built-in Rust code handles. [Supported formats](formats.md) lists them per area, and [Limitations](limitations.md) explains the gaps, such as video re-encoding, AVIF input and lossy WebP output.

## A recording will not open after a crash

A screen or camera recording that stopped because the app crashed, the disk filled up or the connection dropped is usually missing its index (the `moov` box), which MP4 and MOV writers add only when recording ends. The frames are still in the file. `video-repair` copies every complete frame and sound packet into a new file without re-encoding:

```bash
kimoyo video-repair broken.mp4 -o repaired.mp4
```

Most apps keep the codec settings only in the index, so the tool then asks for `--reference`: any good recording made with the same app, camera and settings.

```bash
kimoyo video-repair broken.mp4 --reference good.mp4 -o repaired.mp4
```

The result reports `recovered_seconds`, the frames kept per track, `dropped_samples` (frames an existing index pointed past the end of the file), `skipped_bytes` (damaged data the tool stepped over) and `cut_off_bytes` (the last, incomplete frame). Without a reference, sound is assumed to be 48 kHz and `sample_rate_assumed` says so. The repaired copy is a new MP4, or a MOV when the output or the damaged file ends in .mov; the damaged file is only read, never changed. H.264 and HEVC video with AAC sound are supported; a reference recorded with other settings is refused rather than producing a broken file.

## Report a bug

Open an issue at [github.com/getEdith/kimoyo/issues](https://github.com/getEdith/kimoyo/issues) with:

- The output of `kimoyo --version` and your OS and CPU.
- How you installed it (Homebrew, npm, bun, pnpm, yarn, deno, shell or PowerShell installer, Scoop, a Linux package, Cargo, Docker or a release binary).
- The exact command you ran.
- The output of the same command with `--json`, which includes the error message.
- If you can share it, a small input file that reproduces the problem. Do not attach files with private data.

For MCP problems, add the agent's name and version and the `run_tool` arguments it sent.
