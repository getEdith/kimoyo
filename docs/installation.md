# Installation

Kimoyo is a single native binary, about 19 MB, with every tool and the MCP server built in. You can install it with a JavaScript package manager, with a one-line shell installer, with Cargo, or by downloading the binary from a GitHub release. Whichever route you pick, the program that runs is the same Rust binary, and it needs no other software at runtime: no ffmpeg, ImageMagick, Ghostscript, qpdf, Python or Node.

## Supported platforms

| Platform | Release asset | npm package |
| --- | --- | --- |
| macOS, Apple silicon | `kimoyo-macos-aarch64.tar.xz` | `kimoyo-darwin-arm64` |
| macOS, Intel | `kimoyo-macos-x86_64.tar.xz` | `kimoyo-darwin-x64` |
| Linux x86_64 (static, musl) | `kimoyo-linux-x86_64.tar.xz` | `kimoyo-linux-x64` |
| Linux arm64 (static, musl) | `kimoyo-linux-aarch64.tar.xz` | `kimoyo-linux-arm64` |
| Windows x86_64 | `kimoyo-windows-x86_64.zip` | `kimoyo-win32-x64` |

The Linux binaries are statically linked against musl, so they run on glibc distributions and on Alpine alike. On any other platform, build from source with [Cargo](#cargo).

## Package managers

All four package managers install the same `kimoyo` package from npm.

### npm

```bash
npm i -g kimoyo
```

### bun

```bash
bun add -g kimoyo
```

### pnpm

```bash
pnpm add -g kimoyo
```

If pnpm reports that there is no global bin directory, run `pnpm setup` once, open a new shell and try again.

### yarn

```bash
yarn global add kimoyo
```

`yarn global` exists in Yarn 1 (Classic) only. With Yarn 2 or later, use npm for the global install or run Kimoyo with `yarn dlx`.

### Run without installing

Each package manager can fetch and run Kimoyo in one step. The first run downloads the package, later runs use the cache.

```bash
npx -y kimoyo image-resize photo.jpg --width 1200
bunx kimoyo image-resize photo.jpg --width 1200
pnpm dlx kimoyo image-resize photo.jpg --width 1200
yarn dlx kimoyo image-resize photo.jpg --width 1200
```

This is also the easiest way to give an AI agent Kimoyo without a global install: point the client at `npx -y kimoyo mcp`. See [MCP server](mcp.md).

### How the npm package works

The `kimoyo` package contains no native code of its own. It holds a small Node launcher, `bin/kimoyo`, and lists five optional dependencies, one per platform: `kimoyo-darwin-arm64`, `kimoyo-darwin-x64`, `kimoyo-linux-arm64`, `kimoyo-linux-x64` and `kimoyo-win32-x64`. Each of those declares its `os` and `cpu`, so the package manager installs only the one that matches your machine. That package holds the release binary for your platform in its `bin/` folder.

On macOS and Linux, a `postinstall` script replaces `bin/kimoyo` with a symlink to the platform binary once it has checked that the binary runs. Your shell then starts the native binary directly, so a command costs a couple of milliseconds instead of the hundred or so it takes to boot Node first.

When the install script does not run (Windows, `--ignore-scripts`, Yarn Plug'n'Play, or a package manager that blocks install scripts until you approve them), `bin/kimoyo` stays a Node launcher. When you run `kimoyo`, it:

1. Picks the package name from `process.platform` and `process.arch`.
2. Resolves `<package>/bin/kimoyo` (`kimoyo.exe` on Windows).
3. Starts that binary with your arguments and the same standard input, output and error, then exits with the binary's exit code. If the binary is killed by a signal, the launcher re-raises that signal.

The package needs Node 18 or later. All work happens in the native binary.

If optional dependencies are disabled (for example `npm i -g kimoyo --omit=optional`, `--no-optional`, or an `.npmrc` with `optional=false`), the platform package is never installed and every command stops with:

```text
kimoyo: the kimoyo-darwin-arm64 package is missing. Reinstall without --no-optional, for example: npm i -g kimoyo
```

with your platform's package name in place of `kimoyo-darwin-arm64`. On a platform with no prebuilt binary, such as 32-bit Linux, the script prints `kimoyo: no prebuilt binary for <platform> <arch>. Build from source: cargo install kimoyo` instead. Both exit with code 1. See [Troubleshooting](troubleshooting.md#the-npm-package-says-a-platform-package-is-missing).

## Shell installer (macOS and Linux)

```bash
curl -fsSL https://kimoyo.pulkit.page/install.sh | sh
```

The script:

1. Detects the OS with `uname -s` (macOS or Linux; anything else exits with a pointer to npm or Cargo).
2. Detects the CPU with `uname -m` (`arm64`/`aarch64` or `x86_64`/`amd64`).
3. Downloads the matching archive, for example `kimoyo-macos-aarch64.tar.xz`, and `SHA256SUMS` from the latest GitHub release.
4. Checks the SHA-256 of the download against `SHA256SUMS` with `sha256sum`, or `shasum -a 256` where `sha256sum` is missing, and stops with `kimoyo: checksum mismatch` if they differ.
5. Unpacks the archive with `tar -xJf`. On Linux that needs `xz` (the `xz-utils` package), which almost every distribution ships; macOS unpacks it natively.
6. Installs the binary as `kimoyo` with mode 755 into `~/.local/bin`, creating the folder if needed.
7. Tells you if that folder is not on your `PATH`.

To install somewhere else, set `KIMOYO_INSTALL_DIR`. Note that the variable goes on the `sh` side of the pipe:

```bash
curl -fsSL https://kimoyo.pulkit.page/install.sh | KIMOYO_INSTALL_DIR=/usr/local/bin sh
```

A system folder such as `/usr/local/bin` may need `sudo sh` instead of `sh`.

## Cargo

```bash
cargo install kimoyo
```

This builds the `kimoyo` crate from crates.io. It needs Rust 1.88 or later (the crate uses the 2024 edition); update with `rustup update stable` if Cargo complains about the edition or the version. Every dependency is pure Rust, so no C compiler, system libraries or `pkg-config` are needed beyond what Rust itself requires. The release profile uses fat LTO and a single codegen unit, so the build takes several minutes and a fair amount of memory.

Add `--locked` to build with the exact dependency versions the release was tested with:

```bash
cargo install kimoyo --locked
```

Cargo puts the binary in `~/.cargo/bin`, which `rustup` normally adds to your `PATH`.

## Prebuilt binaries

Every [GitHub release](https://github.com/pulkitxm/kimoyo/releases) carries the five archives from the [platform table](#supported-platforms) and a `SHA256SUMS` file. The macOS and Linux archives are `.tar.xz` files holding one executable, `kimoyo`; the Windows archive is a `.zip` holding `kimoyo.exe`. Compression makes each download about a third of the binary's size.

```bash
asset=kimoyo-linux-x86_64.tar.xz
curl -fsSLO "https://github.com/pulkitxm/kimoyo/releases/latest/download/$asset"
curl -fsSLO https://github.com/pulkitxm/kimoyo/releases/latest/download/SHA256SUMS
grep " $asset\$" SHA256SUMS | sha256sum -c -
tar -xJf "$asset" kimoyo
mkdir -p ~/.local/bin
mv kimoyo ~/.local/bin/kimoyo
```

On macOS, use `shasum -a 256 -c -` in place of `sha256sum -c -`. If you downloaded the macOS binary with a web browser rather than `curl`, remove the quarantine flag before the first run, as described in [Troubleshooting](troubleshooting.md#macos-blocks-a-downloaded-binary).

## Windows

The npm route works on Windows the same way as elsewhere:

```powershell
npm i -g kimoyo
```

The shell installer does not support Windows. To install the binary by hand, download `kimoyo-windows-x86_64.zip`, unpack `kimoyo.exe` into a folder of your own and add that folder to your user `PATH`. In PowerShell:

```powershell
$dir = "$env:LOCALAPPDATA\Programs\kimoyo"
$zip = "$env:TEMP\kimoyo-windows-x86_64.zip"
New-Item -ItemType Directory -Force -Path $dir | Out-Null
Invoke-WebRequest -Uri https://github.com/pulkitxm/kimoyo/releases/latest/download/kimoyo-windows-x86_64.zip -OutFile $zip
Get-FileHash $zip -Algorithm SHA256
Expand-Archive -Path $zip -DestinationPath $dir -Force
$userPath = [Environment]::GetEnvironmentVariable("Path", "User")
[Environment]::SetEnvironmentVariable("Path", "$userPath;$dir", "User")
```

Compare the hash that `Get-FileHash` prints with the `kimoyo-windows-x86_64.zip` line of `SHA256SUMS` from the same release. The new `PATH` applies to terminals opened afterwards, so open a new PowerShell window before running `kimoyo`.

## Add the install folder to PATH

The shell installer uses `~/.local/bin`, Cargo uses `~/.cargo/bin`, and npm uses its global prefix (`npm prefix -g` prints it; the binaries are in its `bin` folder on macOS and Linux). If `kimoyo` is not found after installing, add the folder to `PATH`.

bash (`~/.bashrc`):

```bash
echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.bashrc
source ~/.bashrc
```

zsh (`~/.zshrc`):

```bash
echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.zshrc
source ~/.zshrc
```

fish:

```bash
fish_add_path ~/.local/bin
```

Replace `~/.local/bin` with your `KIMOYO_INSTALL_DIR` or `~/.cargo/bin` as needed.

## Verify the install

```bash
kimoyo --version
kimoyo list
```

```text
$ kimoyo --version
kimoyo 0.1.0
$ kimoyo list | head -3
Images
  add-caption                  Add a caption bar with text above or below images
  add-text                     Draw text anywhere on images, with size, color, opacity, outline and wrapping
```

`kimoyo --help` shows the tool count per category. A quick end-to-end check that needs no input files:

```bash
echo "Hello World" | kimoyo kebab-case
```

Next, connect your AI agents with `kimoyo mcp install` (see [MCP server](mcp.md)) or read [Getting started](getting-started.md).

## Shell completions

`kimoyo completions <shell>` prints a completion script for `bash`, `elvish`, `fish`, `powershell` or `zsh`. The scripts cover every tool and flag, so they are large (roughly 1 MB for elvish up to about 20 MB for fish). Write them to a file once rather than generating them at every shell start, and regenerate them after updating Kimoyo.

bash (needs the `bash-completion` package):

```bash
mkdir -p ~/.local/share/bash-completion/completions
kimoyo completions bash > ~/.local/share/bash-completion/completions/kimoyo
```

zsh:

```bash
mkdir -p ~/.zfunc
kimoyo completions zsh > ~/.zfunc/_kimoyo
```

Then add `fpath=(~/.zfunc $fpath)` to `~/.zshrc` before the line that runs `compinit` (add `autoload -U compinit && compinit` if there is none).

fish:

```bash
mkdir -p ~/.config/fish/completions
kimoyo completions fish > ~/.config/fish/completions/kimoyo.fish
```

elvish:

```bash
mkdir -p ~/.config/elvish
kimoyo completions elvish > ~/.config/elvish/kimoyo-completions.elv
```

Then add `eval (slurp < ~/.config/elvish/kimoyo-completions.elv)` to `~/.config/elvish/rc.elv`.

PowerShell:

```powershell
kimoyo completions powershell > "$HOME\kimoyo-completions.ps1"
Add-Content $PROFILE '. "$HOME\kimoyo-completions.ps1"'
```

Open a new shell to load the completions.

## Updating

```bash
kimoyo update
```

`kimoyo update` asks the npm registry for the latest release and, when it is newer than the running version, updates Kimoyo the same way it was installed. It works out the install method from where the running binary lives, so there is nothing to configure:

| Installed with | What `kimoyo update` does |
| --- | --- |
| npm | Runs `npm install --global kimoyo@latest` |
| bun | Runs `bun add --global kimoyo@latest` |
| pnpm | Runs `pnpm add --global kimoyo@latest` |
| yarn | Runs `yarn global add kimoyo@latest` |
| Cargo | Runs `cargo install kimoyo --locked`, which rebuilds from source |
| Shell installer or prebuilt binary | Downloads the release asset for your platform, checks it against the release's `SHA256SUMS`, and replaces the binary in place |
| `npx`, `bunx`, `pnpm dlx`, `yarn dlx` | Nothing to replace; prints the `kimoyo@latest` form of the runner command, for example `npx -y kimoyo@latest` |
| A project's `node_modules` | Stops with an error naming the project, since its `package.json` owns the version |

The package manager's own output is shown as it runs. Afterwards Kimoyo checks the installed version and fails if it did not change, which happens when a release has reached GitHub but not yet the package manager.

```text
$ kimoyo update
Updating kimoyo 0.2.0 to 0.3.0 with `npm install --global kimoyo@latest`

changed 2 packages in 623ms
Updated kimoyo from 0.2.0 to 0.3.0 with npm
```

`kimoyo update --check` only reports whether a newer release exists and the command that would install it. With `--json`, both forms print one object:

```json
{
  "status": "available",
  "current_version": "0.2.0",
  "latest_version": "0.3.0",
  "method": "npm",
  "command": "npm install --global kimoyo@latest",
  "path": "/opt/homebrew/lib/node_modules/kimoyo/node_modules/kimoyo-darwin-arm64/bin/kimoyo"
}
```

`status` is `up_to_date`, `available` or `updated`. `method` is `npm`, `bun`, `pnpm`, `yarn`, `cargo`, `standalone`, `npx`, `bunx`, `pnpm-dlx`, `yarn-dlx` or `project`.

Downloads use `curl`, or `wget` where `curl` is missing, and PowerShell on Windows. A standalone binary in a folder you cannot write to, such as `/usr/local/bin`, needs `sudo kimoyo update`.

MCP entries written by `kimoyo mcp install` point at `kimoyo` on your `PATH` when the running binary is the one on `PATH`, so they keep working after an update. If the entry holds an absolute path (because `kimoyo` was not on `PATH` when you ran the installer) and the binary moved, run `kimoyo mcp install` again.

## Uninstalling

Remove the binary with the command for your install method:

| Installed with | Remove command |
| --- | --- |
| npm | `npm uninstall -g kimoyo` |
| bun | `bun remove -g kimoyo` |
| pnpm | `pnpm remove -g kimoyo` |
| yarn | `yarn global remove kimoyo` |
| Shell installer | `rm ~/.local/bin/kimoyo` (or the file in your `KIMOYO_INSTALL_DIR`) |
| Cargo | `cargo uninstall kimoyo` |
| Prebuilt binary | Delete the file, and on Windows remove its folder from your user `PATH` |

The npm route also removes the platform package. `npx` and the other runners keep a cache that their own cache commands clear (for example `npm cache clean --force`).

Delete any completion script you installed, from the paths in [Shell completions](#shell-completions).

### Remove the MCP entries

`kimoyo mcp install` writes to the configuration of each agent it found. Uninstalling Kimoyo does not touch those files, so remove the entries yourself, or the agents will report a server that fails to start.

| Agent | How to remove the entry |
| --- | --- |
| Claude Code | `claude mcp remove --scope user kimoyo` |
| Codex | Delete the `[mcp_servers.kimoyo]` table (its `command` and `args` lines) from `~/.codex/config.toml` |
| Cursor | Delete the `kimoyo` key under `mcpServers` in `~/.cursor/mcp.json` |
| VS Code | Delete the `kimoyo` key under `servers` in the user `mcp.json` |
| Windsurf | Delete the `kimoyo` key under `mcpServers` in `~/.codeium/windsurf/mcp_config.json` |
| Gemini CLI | Delete the `kimoyo` key under `mcpServers` in `~/.gemini/settings.json` |

The VS Code user `mcp.json` lives in:

- macOS: `~/Library/Application Support/Code/User/mcp.json`
- Linux: `$XDG_CONFIG_HOME/Code/User/mcp.json`, or `~/.config/Code/User/mcp.json` when `XDG_CONFIG_HOME` is not set
- Windows: `%APPDATA%\Code\User\mcp.json`

For example, after removal a Cursor file that held only Kimoyo looks like this:

```json
{
  "mcpServers": {}
}
```

Entries you added by hand to other clients, such as the `npx -y kimoyo mcp` snippet from `kimoyo mcp install --print`, need the same treatment in that client's configuration.
