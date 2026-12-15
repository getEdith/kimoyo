# Installation

Kimoyo is a single native binary, about 19 MB, with every tool and the MCP server built in. Pick whichever route fits your machine: Homebrew, WinGet, Chocolatey, Scoop, Snap, PyPI, the apt, dnf, zypper and apk repositories, a JavaScript package manager, a one-line installer for macOS, Linux or Windows, Cargo, a container image, Nix, a GitHub release tool such as mise, or the plain binary from a GitHub release. Every route can later be updated with `kimoyo update`. Every route installs the same Rust binary, and it needs no other software at runtime: no ffmpeg, ImageMagick, Ghostscript, qpdf, Python or Node.

## Quick reference

| Platform | Command |
| --- | --- |
| macOS, Linux | `brew install pulkitxm/tap/kimoyo` |
| macOS, Linux | `curl -fsSL https://kimoyo.pulkit.page/install.sh \| sh` |
| Windows | `powershell -c "irm https://kimoyo.pulkit.page/install.ps1 \| iex"` |
| Windows | `winget install Pulkitxm.Kimoyo` |
| Windows | `choco install kimoyo` |
| Windows | `scoop bucket add pulkitxm https://github.com/pulkitxm/scoop-bucket` then `scoop install kimoyo` |
| Debian, Ubuntu | [apt repository](#debian-and-ubuntu), then `sudo apt install kimoyo` |
| Fedora, RHEL, Rocky, Alma | [dnf repository](#fedora-rhel-and-friends), then `sudo dnf install kimoyo` |
| openSUSE | [zypper repository](#opensuse), then `sudo zypper install kimoyo` |
| Alpine | [apk repository](#alpine), then `apk add kimoyo` |
| Linux with snapd | `sudo snap install kimoyo` |
| Any, with Node | `npm i -g kimoyo` (or bun, pnpm, yarn, deno) |
| Any, with Python | `uvx kimoyo`, `uv tool install kimoyo` or `pipx install kimoyo` |
| Any, with Rust | `cargo binstall kimoyo` or `cargo install kimoyo --locked` |
| Any, with Docker | `docker run --rm -v "$PWD:/work" pulkitxm/kimoyo --help` |
| Any, with Nix | `nix profile install github:getEdith/kimoyo` |
| Any, with mise | `mise use -g github:getEdith/kimoyo` |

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

The `kimoyo` package contains no native code of its own. It holds a small Node launcher, `bin/kimoyo`, and lists five optional dependencies, one per platform: `kimoyo-darwin-arm64`, `kimoyo-darwin-x64`, `kimoyo-linux-arm64`, `kimoyo-linux-x64` and `kimoyo-win32-x64`. Each of those declares its `os` and `cpu`, so the package manager installs only the one that matches your machine. That package holds the release binary for your platform in its `bin/` folder.

On macOS and Linux, a `postinstall` script replaces `bin/kimoyo` with a symlink to the platform binary once it has checked that the binary runs. Your shell then starts the native binary directly, so a command costs a few milliseconds instead of the 60 to 100 it takes to boot Node first.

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
5. Unpacks the archive with `tar -xJf`. Where `tar` cannot read `.tar.xz`, as on a minimal Debian or Ubuntu image without `xz-utils`, it downloads and checks the uncompressed binary instead.
6. Installs the binary as `kimoyo` with mode 755 into `~/.local/bin`, creating the folder if needed.
7. Tells you if that folder is not on your `PATH`.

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

The script downloads `kimoyo-windows-x86_64.zip` and `SHA256SUMS` from the latest GitHub release, checks the SHA-256, unpacks `kimoyo.exe` into `%LOCALAPPDATA%\Programs\kimoyo`, and adds that folder to your user `PATH` and to the current session. It works in Windows PowerShell 5.1 and PowerShell 7, needs no administrator rights, and runs on x64 and on Arm (through emulation). Set `KIMOYO_INSTALL_DIR` first to install elsewhere:

```powershell
$env:KIMOYO_INSTALL_DIR = "C:\tools\kimoyo"; irm https://kimoyo.pulkit.page/install.ps1 | iex
```

Run the same line again to update.

### WinGet

```powershell
winget install Pulkitxm.Kimoyo
```

WinGet installs the release executable as a portable command. Every release is submitted to the [WinGet community repository](https://github.com/microsoft/winget-pkgs) and appears after Microsoft's validation, usually within a day.

### Chocolatey

```powershell
choco install kimoyo
```

The [kimoyo package](https://community.chocolatey.org/packages/kimoyo) downloads the release executable and checks its SHA-256. Chocolatey moderates every version, so a release can take a few days to appear there.

### Scoop

```powershell
scoop bucket add pulkitxm https://github.com/pulkitxm/scoop-bucket
scoop install kimoyo
```

The [pulkitxm/scoop-bucket](https://github.com/pulkitxm/scoop-bucket) bucket follows every release, so `scoop update kimoyo` picks up new versions.

## Linux package repositories

Signed apt, dnf, zypper and apk repositories carry every release for x86_64 and arm64. Add the repository once; after that the system package manager installs and upgrades Kimoyo like any other package. Each package installs the static binary as `/usr/bin/kimoyo` and has no dependencies. The repositories and the rpm and apk packages are signed; the apt, dnf and zypper keys are the same OpenPGP key, fingerprint `B1E6 A849 C6D2 8DF0 BA59  E2D9 8228 CFFE ADFC 71D7`.

### Debian and Ubuntu

```bash
sudo install -d -m 0755 /etc/apt/keyrings
curl -fsSL https://kimoyo.pulkit.page/apt/kimoyo.asc | sudo tee /etc/apt/keyrings/kimoyo.asc >/dev/null
echo "deb [signed-by=/etc/apt/keyrings/kimoyo.asc] https://kimoyo.pulkit.page/apt stable main" | sudo tee /etc/apt/sources.list.d/kimoyo.list >/dev/null
sudo apt update && sudo apt install kimoyo
```

### Fedora, RHEL and friends

Fedora, RHEL, Rocky Linux, AlmaLinux, CentOS Stream and Amazon Linux:

```bash
sudo curl -fsSLo /etc/yum.repos.d/kimoyo.repo https://kimoyo.pulkit.page/rpm/kimoyo.repo
sudo dnf install kimoyo
```

### openSUSE

```bash
sudo zypper addrepo https://kimoyo.pulkit.page/rpm/kimoyo.repo
sudo zypper install kimoyo
```

### Alpine

As root:

```bash
wget -qO /etc/apk/keys/kimoyo.rsa.pub https://kimoyo.pulkit.page/apk/kimoyo.rsa.pub
echo https://kimoyo.pulkit.page/apk >> /etc/apk/repositories
apk add kimoyo
```

### Snap

On any Linux with snapd:

```bash
sudo snap install kimoyo
```

The snap is strictly confined: Kimoyo can read and write files in your home folder and on removable media, and reach the network for `kimoyo update --check` and the HTTP tools. snapd refreshes it automatically.

### Arch Linux

Use the [shell installer](#shell-installer-macos-and-linux), [Homebrew](#homebrew) or [mise](#mise-eget-and-ubi). Every release also carries `kimoyo-x86_64.pkg.tar.zst` and `kimoyo-aarch64.pkg.tar.zst` for `pacman -U`.

## Python

The [kimoyo package on PyPI](https://pypi.org/project/kimoyo/) ships the same native binary in a wheel for each platform, so no Python code runs when you use it:

```bash
uvx kimoyo image-resize photo.jpg --width 1200
uv tool install kimoyo
pipx install kimoyo
```

`uvx` runs Kimoyo without installing it, like `npx`. `pip install kimoyo` works too, inside a virtual environment.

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

This builds the `kimoyo` crate from crates.io. It needs Rust 1.100.1 or later, the `rust-version` in its `Cargo.toml`; update with `rustup update stable` if Cargo complains about the edition or the version. Every dependency is pure Rust, so no C compiler, system libraries or `pkg-config` are needed beyond what Rust itself requires. The release profile uses fat LTO and a single codegen unit, so the build takes several minutes and a fair amount of memory. `--locked` builds with the exact dependency versions the release was tested with.

### From the latest source

```bash
cargo install --git https://github.com/getEdith/kimoyo --locked
```

Cargo puts the binary in `~/.cargo/bin`, which `rustup` normally adds to your `PATH`.

## Docker

A multi-architecture image (linux/amd64 and linux/arm64) is published to Docker Hub as `pulkitxm/kimoyo` and to the GitHub Container Registry as `ghcr.io/getedith/kimoyo` with every release, tagged with the version and `latest`. Mount the folder you want to work on at `/work`, the image's working directory:

```bash
docker run --rm -v "$PWD:/work" pulkitxm/kimoyo image-resize photo.jpg --width 1200
echo "Hello World" | docker run --rm -i pulkitxm/kimoyo kebab-case
```

The image holds only the static binary on a distroless base. Files it writes belong to root on Linux; add `--user "$(id -u):$(id -g)"` to keep your own ownership. Podman takes the same commands. For an MCP client, use `docker` as the command with `run --rm -i pulkitxm/kimoyo mcp` as its arguments, and add a `-v` mount for the folders the agent should reach.

## Nix

```bash
nix profile install github:getEdith/kimoyo
nix run github:getEdith/kimoyo -- image-resize photo.jpg --width 1200
```

The flake in the repository builds Kimoyo from source with the Rust toolchain from nixpkgs, for Linux and macOS on x86_64 and arm64.

## mise, eget and ubi

Tools that install binaries straight from GitHub releases work with Kimoyo without any extra setup:

```bash
mise use -g github:getEdith/kimoyo
eget getEdith/kimoyo --asset ^.xz --asset ^.zip --to ~/.local/bin
ubi --project getEdith/kimoyo --in ~/.local/bin
```

Each one picks the asset for your OS and CPU from the latest release. The `--asset` filters tell eget to take the plain binary rather than ask which of it and its compressed copy you want. `mise` waits a day before it offers a new release by default; name a version, such as `github:getEdith/kimoyo@0.2.0`, to take it sooner.

## Prebuilt binaries

Every [GitHub release](https://github.com/getEdith/kimoyo/releases) carries the five binaries from the [platform table](#supported-platforms), the `.deb`, `.rpm`, `.apk` and `.pkg.tar.zst` packages, the Homebrew formula, the Scoop and WinGet manifests and a `SHA256SUMS` file that covers all of them. The binaries are plain executables. Each one also comes compressed, as `<asset>.tar.xz` on macOS and Linux and `kimoyo-windows-x86_64.zip` on Windows, at about a third of the size; `kimoyo update` downloads those.

```bash
asset=kimoyo-linux-x86_64
curl -fsSLO "https://github.com/getEdith/kimoyo/releases/latest/download/$asset"
curl -fsSLO https://github.com/getEdith/kimoyo/releases/latest/download/SHA256SUMS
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
| deno | Runs `deno install --global --allow-all --force --name kimoyo npm:kimoyo@latest` |
| Homebrew | Runs `brew upgrade kimoyo` |
| mise | Runs `mise upgrade github:getEdith/kimoyo` |
| cargo-binstall | Runs `cargo binstall --no-confirm --disable-strategies compile kimoyo`, which downloads the release binary |
| Cargo | Runs `cargo install kimoyo --locked`, which rebuilds from source |
| Shell installer, PowerShell installer, eget, ubi or prebuilt binary | Downloads the release asset for your platform, checks it against the release's `SHA256SUMS`, and replaces the binary in place |
| apt, dnf, zypper, apk | Never touches the package's files; prints the command, such as `sudo apt update && sudo apt install --only-upgrade kimoyo` or `sudo dnf upgrade kimoyo`, and exits with code 1 |
| A `.pkg.tar.zst` installed with pacman | Prints the download and `sudo pacman -U` command for the new package and exits with code 1 |
| Scoop | Prints `scoop update kimoyo` and exits with code 1, because Scoop will not replace a program that is running |
| WinGet | Prints `winget upgrade --id Pulkitxm.Kimoyo --exact` and exits with code 1, for the same reason |
| Nix | Prints `nix profile upgrade kimoyo` and exits with code 1 |
| Chocolatey | Prints `choco upgrade kimoyo` and exits with code 1, because it needs an administrator shell |
| Snap | Prints `sudo snap refresh kimoyo` and exits with code 1; snapd also refreshes it on its own |
| `uv tool install` | Runs `uv tool upgrade kimoyo` |
| pipx | Runs `pipx upgrade kimoyo` |
| pip | Prints `python -m pip install --upgrade kimoyo` and exits with code 1, since the environment that owns it is yours to choose |
| The container image | Prints `docker pull pulkitxm/kimoyo` and exits with code 1 |
| `npx`, `bunx`, `pnpm dlx`, `yarn dlx`, `deno run`, `uvx` | Nothing to replace; prints the `kimoyo@latest` form of the runner command, for example `npx -y kimoyo@latest` |
| A project's `node_modules` | Stops with an error naming the project, since its `package.json` owns the version |

The package manager's own output is shown as it runs. Afterwards Kimoyo checks the installed version and fails if it did not change, which happens when a release has reached GitHub but not yet the package manager.

```text
$ kimoyo update
Updating kimoyo 0.2.0 to 0.3.0 with `npm install --global kimoyo@latest`

changed 2 packages in 623ms
Updated kimoyo from 0.2.0 to 0.3.0 with npm
```

A web app from `kimoyo serve` that still runs an older version is stopped once the update is in place, and one started with `kimoyo serve -b` comes back on the new version at the same address, without opening a browser. One running in a terminal is only stopped; start it again with `kimoyo serve`. With `--json`, the `servers` list names each one.

`kimoyo update --check` only reports whether a newer release exists and the command that would install it. With `--json`, both forms print one object:

```json
{
  "status": "available",
  "current_version": "0.2.0",
  "latest_version": "0.3.0",
  "method": "npm",
  "command": "npm install --global kimoyo@latest",
  "path": "/opt/homebrew/lib/node_modules/kimoyo/node_modules/kimoyo-darwin-arm64/bin/kimoyo",
  "servers": []
}
```

`status` is `up_to_date`, `available` or `updated`. `method` is `npm`, `bun`, `pnpm`, `yarn`, `deno`, `homebrew`, `mise`, `cargo-binstall`, `cargo`, `standalone`, `apt`, `dnf`, `zypper`, `yum`, `apk`, `pacman`, `scoop`, `winget`, `chocolatey`, `snap`, `uv-tool`, `pipx`, `pip`, `nix`, `docker`, `npx`, `bunx`, `pnpm-dlx`, `yarn-dlx`, `deno-run`, `uvx` or `project`. Kimoyo never runs `sudo` or an elevated command itself.

Downloads use `curl`, or `wget` where `curl` is missing. On Windows, and where neither is installed, as in the container image, Kimoyo downloads over its own HTTPS client. A standalone binary in a folder you cannot write to, such as `/usr/local/bin`, needs `sudo kimoyo update`.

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
| apt | `sudo apt remove kimoyo`, then delete `/etc/apt/sources.list.d/kimoyo.list` and `/etc/apt/keyrings/kimoyo.asc` |
| dnf | `sudo dnf remove kimoyo`, then delete `/etc/yum.repos.d/kimoyo.repo` |
| zypper | `sudo zypper remove kimoyo` and `sudo zypper removerepo kimoyo` |
| pacman | `sudo pacman -R kimoyo` |
| apk | `apk del kimoyo`, then remove the line from `/etc/apk/repositories` |
| Nix | `nix profile remove kimoyo` |
| WinGet | `winget uninstall --id Pulkitxm.Kimoyo --exact` |
| Chocolatey | `choco uninstall kimoyo` |
| Snap | `sudo snap remove kimoyo` |
| uv | `uv tool uninstall kimoyo` |
| pipx | `pipx uninstall kimoyo` |
| Cargo, cargo-binstall | `cargo uninstall kimoyo` |
| Docker | `docker rmi pulkitxm/kimoyo` |
| mise | `mise uninstall github:getEdith/kimoyo` and remove it from your mise config |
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
