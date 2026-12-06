# Installation

Kimoyo is a single native binary, about 19 MB, with every tool and the MCP server built in. Pick whichever route fits your machine: Homebrew, a JavaScript package manager, a one-line installer for macOS, Linux or Windows, Scoop, a native Linux package, Cargo, a container image, a GitHub release tool such as mise, or the plain binary from a GitHub release. Every route installs the same Rust binary, and it needs no other software at runtime: no ffmpeg, ImageMagick, Ghostscript, qpdf, Python or Node.

## Quick reference

| Platform | Command |
| --- | --- |
| macOS, Linux | `brew install pulkitxm/tap/kimoyo` |
| macOS, Linux | `curl -fsSL https://kimoyo.pulkit.page/install.sh \| sh` |
| Windows | `powershell -c "irm https://kimoyo.pulkit.page/install.ps1 \| iex"` |
| Windows | `scoop install https://github.com/pulkitxm/kimoyo/releases/latest/download/kimoyo.json` |
| Debian, Ubuntu | `curl -fsSLO https://github.com/pulkitxm/kimoyo/releases/latest/download/kimoyo-$(uname -m).deb && sudo apt install ./kimoyo-$(uname -m).deb` |
| Fedora, RHEL | `sudo dnf install https://github.com/pulkitxm/kimoyo/releases/latest/download/kimoyo-$(uname -m).rpm` |
| Arch Linux | `curl -fsSLO https://github.com/pulkitxm/kimoyo/releases/latest/download/kimoyo-$(uname -m).pkg.tar.zst && sudo pacman -U ./kimoyo-$(uname -m).pkg.tar.zst` |
| Alpine | `wget https://github.com/pulkitxm/kimoyo/releases/latest/download/kimoyo-$(uname -m).apk && apk add --allow-untrusted ./kimoyo-$(uname -m).apk` |
| Any, with Node | `npm i -g kimoyo` (or bun, pnpm, yarn, deno) |
| Any, with Rust | `cargo binstall kimoyo` or `cargo install kimoyo --locked` |
| Any, with Docker | `docker run --rm -v "$PWD:/work" ghcr.io/pulkitxm/kimoyo --help` |
| Any, with mise | `mise use -g github:pulkitxm/kimoyo` |
| Any, with eget | `eget pulkitxm/kimoyo --to ~/.local/bin` |

## Supported platforms

| Platform | Release asset | npm package | Linux packages |
| --- | --- | --- | --- |
| macOS, Apple silicon | `kimoyo-macos-aarch64` | `kimoyo-darwin-arm64` | |
| macOS, Intel | `kimoyo-macos-x86_64` | `kimoyo-darwin-x64` | |
| Linux x86_64 (static, musl) | `kimoyo-linux-x86_64` | `kimoyo-linux-x64` | `kimoyo-x86_64.deb`, `.rpm`, `.apk`, `.pkg.tar.zst` |
| Linux arm64 (static, musl) | `kimoyo-linux-aarch64` | `kimoyo-linux-arm64` | `kimoyo-aarch64.deb`, `.rpm`, `.apk`, `.pkg.tar.zst` |
| Windows x86_64 | `kimoyo-windows-x86_64.exe` | `kimoyo-win32-x64` | |

The Linux binaries are statically linked against musl, so they run on glibc distributions and on Alpine alike. Windows on Arm runs the x86_64 build through emulation. On any other platform, build from source with [Cargo](#cargo).

## Homebrew

On macOS or Linux:

```bash
brew install pulkitxm/tap/kimoyo
```

The formula lives in the [pulkitxm/homebrew-tap](https://github.com/pulkitxm/homebrew-tap) tap. It downloads the release binary for your platform, checks its SHA-256 and installs `kimoyo` under `brew --prefix`. Every release updates the formula, so `brew upgrade kimoyo` picks up new versions.

## JavaScript package managers

All five install the same `kimoyo` package from npm.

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

### deno

```bash
deno install -g -A -n kimoyo npm:kimoyo
```

Deno puts a `kimoyo` launcher in `~/.deno/bin`. By default Deno skips npm versions published less than 24 hours ago, so right after a release it installs the previous version; pass `--min-dep-age 0` to take the newest one immediately.

### Run without installing

Each package manager can fetch and run Kimoyo in one step. The first run downloads the package, later runs use the cache.

```bash
npx -y kimoyo image-resize photo.jpg --width 1200
bunx kimoyo image-resize photo.jpg --width 1200
pnpm dlx kimoyo image-resize photo.jpg --width 1200
yarn dlx kimoyo image-resize photo.jpg --width 1200
deno run -A npm:kimoyo image-resize photo.jpg --width 1200
```

This is also the easiest way to give an AI agent Kimoyo without a global install: point the client at `npx -y kimoyo mcp`. See [MCP server](mcp.md).

### How the npm package works

The `kimoyo` package contains no native code of its own. It holds a small Node script, `bin/kimoyo.js`, and lists five optional dependencies, one per platform: `kimoyo-darwin-arm64`, `kimoyo-darwin-x64`, `kimoyo-linux-arm64`, `kimoyo-linux-x64` and `kimoyo-win32-x64`. Each of those declares its `os` and `cpu`, so the package manager installs only the one that matches your machine. That package holds the release binary for your platform in its `bin/` folder.

When you run `kimoyo`, the script:

1. Picks the package name from `process.platform` and `process.arch`.
2. Resolves `<package>/bin/kimoyo` (`kimoyo.exe` on Windows).
3. Starts that binary with your arguments and the same standard input, output and error, then exits with the binary's exit code. If the binary is killed by a signal, the script re-raises that signal.

Node is used only as this launcher, and the package needs Node 18 or later. All work happens in the native binary. There are no install scripts.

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
3. Downloads the matching asset, for example `kimoyo-macos-aarch64`, and `SHA256SUMS` from the latest GitHub release.
4. Checks the SHA-256 of the download against `SHA256SUMS` with `sha256sum`, or `shasum -a 256` where `sha256sum` is missing, and stops with `kimoyo: checksum mismatch` if they differ.
5. Installs the binary as `kimoyo` with mode 755 into `~/.local/bin`, creating the folder if needed.
6. Tells you if that folder is not on your `PATH`.

To install somewhere else, set `KIMOYO_INSTALL_DIR`. Note that the variable goes on the `sh` side of the pipe:

```bash
curl -fsSL https://kimoyo.pulkit.page/install.sh | KIMOYO_INSTALL_DIR=/usr/local/bin sh
```

A system folder such as `/usr/local/bin` may need `sudo sh` instead of `sh`.

## Windows

### PowerShell installer

```powershell
powershell -c "irm https://kimoyo.pulkit.page/install.ps1 | iex"
```

The script downloads `kimoyo-windows-x86_64.exe` and `SHA256SUMS` from the latest GitHub release, checks the SHA-256, installs the binary as `kimoyo.exe` in `%LOCALAPPDATA%\Programs\kimoyo`, and adds that folder to your user `PATH` and to the current session. It works in Windows PowerShell 5.1 and PowerShell 7, needs no administrator rights, and runs on x64 and on Arm (through emulation). Set `KIMOYO_INSTALL_DIR` first to install elsewhere:

```powershell
$env:KIMOYO_INSTALL_DIR = "C:\tools\kimoyo"; irm https://kimoyo.pulkit.page/install.ps1 | iex
```

Run the same line again to update.

### Scoop

```powershell
scoop install https://github.com/pulkitxm/kimoyo/releases/latest/download/kimoyo.json
```

Every release publishes a Scoop manifest, `kimoyo.json`, with that release's checksum. Scoop remembers where the manifest came from, so `scoop update kimoyo` follows new releases.

### npm

The JavaScript route works on Windows the same way as elsewhere:

```powershell
npm i -g kimoyo
```

### By hand

Download `kimoyo-windows-x86_64.exe`, save it as `kimoyo.exe` in a folder of your own and add that folder to your user `PATH`. In PowerShell:

```powershell
$dir = "$env:LOCALAPPDATA\Programs\kimoyo"
New-Item -ItemType Directory -Force -Path $dir | Out-Null
Invoke-WebRequest -Uri https://github.com/pulkitxm/kimoyo/releases/latest/download/kimoyo-windows-x86_64.exe -OutFile "$dir\kimoyo.exe"
Get-FileHash "$dir\kimoyo.exe" -Algorithm SHA256
$userPath = [Environment]::GetEnvironmentVariable("Path", "User")
[Environment]::SetEnvironmentVariable("Path", "$userPath;$dir", "User")
```

Compare the hash that `Get-FileHash` prints with the `kimoyo-windows-x86_64.exe` line of `SHA256SUMS` from the same release. The new `PATH` applies to terminals opened afterwards, so open a new PowerShell window before running `kimoyo`.

## Linux packages

Every release carries native packages for x86_64 and arm64, named by the architecture that `uname -m` prints, so the commands below pick the right one on either. Each package installs the static binary as `/usr/bin/kimoyo` and its license, and has no dependencies. The packages are not signed by a repository key; the release's `SHA256SUMS` lists their checksums.

### Debian and Ubuntu

```bash
curl -fsSLO https://github.com/pulkitxm/kimoyo/releases/latest/download/kimoyo-$(uname -m).deb
sudo apt install ./kimoyo-$(uname -m).deb
```

### Fedora, RHEL, CentOS Stream and Amazon Linux

```bash
sudo dnf install https://github.com/pulkitxm/kimoyo/releases/latest/download/kimoyo-$(uname -m).rpm
```

### Arch Linux and Manjaro

```bash
curl -fsSLO https://github.com/pulkitxm/kimoyo/releases/latest/download/kimoyo-$(uname -m).pkg.tar.zst
sudo pacman -U ./kimoyo-$(uname -m).pkg.tar.zst
```

### Alpine

```bash
wget https://github.com/pulkitxm/kimoyo/releases/latest/download/kimoyo-$(uname -m).apk
apk add --allow-untrusted ./kimoyo-$(uname -m).apk
```

Run `apk add` as root, or with `doas` or `sudo`.

## Cargo

### cargo-binstall

With [cargo-binstall](https://github.com/cargo-bins/cargo-binstall), Cargo downloads the release binary for your platform instead of compiling:

```bash
cargo binstall kimoyo
```

The crate's metadata maps every released macOS, Linux and Windows target to its GitHub release asset, so this takes seconds. It installs into `~/.cargo/bin` like `cargo install`.

### From crates.io

```bash
cargo install kimoyo --locked
```

This builds the `kimoyo` crate from crates.io. It needs Rust 1.88 or later (the crate uses the 2024 edition); update with `rustup update stable` if Cargo complains about the edition or the version. Every dependency is pure Rust, so no C compiler, system libraries or `pkg-config` are needed beyond what Rust itself requires. The release profile uses fat LTO and a single codegen unit, so the build takes several minutes and a fair amount of memory. `--locked` builds with the exact dependency versions the release was tested with.

### From the latest source

```bash
cargo install --git https://github.com/pulkitxm/kimoyo --locked
```

Cargo puts the binary in `~/.cargo/bin`, which `rustup` normally adds to your `PATH`.

## Docker

A multi-architecture image (linux/amd64 and linux/arm64) is published to the GitHub Container Registry with every release, tagged with the version and `latest`. Mount the folder you want to work on at `/work`, the image's working directory:

```bash
docker run --rm -v "$PWD:/work" ghcr.io/pulkitxm/kimoyo image-resize photo.jpg --width 1200
echo "Hello World" | docker run --rm -i ghcr.io/pulkitxm/kimoyo kebab-case
```

The image holds only the static binary on a distroless base. Files it writes belong to root on Linux; add `--user "$(id -u):$(id -g)"` to keep your own ownership. Podman takes the same commands. For an MCP client, use `docker` as the command with `run --rm -i ghcr.io/pulkitxm/kimoyo mcp` as its arguments, and add a `-v` mount for the folders the agent should reach.

## mise, eget and ubi

Tools that install binaries straight from GitHub releases work with Kimoyo without any extra setup:

```bash
mise use -g github:pulkitxm/kimoyo
eget pulkitxm/kimoyo --to ~/.local/bin
ubi --project pulkitxm/kimoyo --in ~/.local/bin
```

Each one picks the asset for your OS and CPU from the latest release. `mise` waits a day before it offers a new release by default; name a version, such as `github:pulkitxm/kimoyo@0.2.0`, to take it sooner.

## Prebuilt binaries

Every [GitHub release](https://github.com/pulkitxm/kimoyo/releases) carries the five binaries from the [platform table](#supported-platforms), the Linux packages, the Homebrew formula, the Scoop manifest and a `SHA256SUMS` file that covers all of them. The binaries are plain executables, not archives.

```bash
asset=kimoyo-linux-x86_64
curl -fsSLO "https://github.com/pulkitxm/kimoyo/releases/latest/download/$asset"
curl -fsSLO https://github.com/pulkitxm/kimoyo/releases/latest/download/SHA256SUMS
grep " $asset\$" SHA256SUMS | sha256sum -c -
chmod +x "$asset"
mkdir -p ~/.local/bin
mv "$asset" ~/.local/bin/kimoyo
```

On macOS, use `shasum -a 256 -c -` in place of `sha256sum -c -`. If you downloaded the macOS binary with a web browser rather than `curl`, remove the quarantine flag before the first run, as described in [Troubleshooting](troubleshooting.md#macos-blocks-a-downloaded-binary).

## Add the install folder to PATH

The shell installer uses `~/.local/bin`, Cargo and cargo-binstall use `~/.cargo/bin`, Deno uses `~/.deno/bin`, and npm uses its global prefix (`npm prefix -g` prints it; the binaries are in its `bin` folder on macOS and Linux). If `kimoyo` is not found after installing, add the folder to `PATH`.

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

| Installed with | Update command |
| --- | --- |
| npm | `npm i -g kimoyo@latest` |
| bun | `bun add -g kimoyo@latest` |
| pnpm | `pnpm add -g kimoyo@latest` |
| yarn | `yarn global add kimoyo@latest` |
| deno | `deno install -g -A -f -n kimoyo npm:kimoyo` |
| `npx`, `bunx`, `pnpm dlx`, `yarn dlx`, `deno run` | Use `kimoyo@latest` in the command, for example `npx -y kimoyo@latest` |
| Homebrew | `brew upgrade kimoyo` |
| Shell installer | Run the same `curl ... \| sh` line again; it replaces the binary |
| PowerShell installer | Run the same `irm ... \| iex` line again |
| Scoop | `scoop update kimoyo` |
| apt, dnf, pacman, apk | Download the new package and install it with the same command |
| Cargo | `cargo install kimoyo --locked` (installs only when a newer version exists; add `--force` to rebuild the same version) |
| cargo-binstall | `cargo binstall kimoyo` |
| Docker | `docker pull ghcr.io/pulkitxm/kimoyo` |
| mise | `mise upgrade github:pulkitxm/kimoyo` |
| eget, ubi | Run the same command again |
| Prebuilt binary | Download the new asset and replace the old file |

MCP entries written by `kimoyo mcp install` point at `kimoyo` on your `PATH` when the running binary is the one on `PATH`, so they keep working after an update. If the entry holds an absolute path (because `kimoyo` was not on `PATH` when you ran the installer) and the binary moved, run `kimoyo mcp install` again.

## Uninstalling

Remove the binary with the command for your install method:

| Installed with | Remove command |
| --- | --- |
| npm | `npm uninstall -g kimoyo` |
| bun | `bun remove -g kimoyo` |
| pnpm | `pnpm remove -g kimoyo` |
| yarn | `yarn global remove kimoyo` |
| deno | `deno uninstall -g kimoyo` |
| Homebrew | `brew uninstall kimoyo` |
| Shell installer | `rm ~/.local/bin/kimoyo` (or the file in your `KIMOYO_INSTALL_DIR`) |
| PowerShell installer | Delete `%LOCALAPPDATA%\Programs\kimoyo` and remove it from your user `PATH` |
| Scoop | `scoop uninstall kimoyo` |
| apt | `sudo apt remove kimoyo` |
| dnf | `sudo dnf remove kimoyo` |
| pacman | `sudo pacman -R kimoyo` |
| apk | `apk del kimoyo` |
| Cargo, cargo-binstall | `cargo uninstall kimoyo` |
| Docker | `docker rmi ghcr.io/pulkitxm/kimoyo` |
| mise | `mise uninstall github:pulkitxm/kimoyo` and remove it from your mise config |
| eget, ubi, prebuilt binary | Delete the file, and on Windows remove its folder from your user `PATH` |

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
