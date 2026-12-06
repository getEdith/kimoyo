export type Runner = { command: string; args: string[] };
export type InstallOption = { id: string; install: string; runner?: Runner };
export type InstallGroup = { id: string; options: InstallOption[] };

const latest = "https://github.com/pulkitxm/kimoyo/releases/latest/download";

export const installGroups: InstallGroup[] = [
  {
    id: "js",
    options: [
      { id: "npm", install: "npm i -g kimoyo", runner: { command: "npx", args: ["-y", "kimoyo", "mcp"] } },
      { id: "bun", install: "bun add -g kimoyo", runner: { command: "bunx", args: ["kimoyo", "mcp"] } },
      { id: "pnpm", install: "pnpm add -g kimoyo", runner: { command: "pnpm", args: ["dlx", "kimoyo", "mcp"] } },
      { id: "yarn", install: "yarn global add kimoyo", runner: { command: "yarn", args: ["dlx", "kimoyo", "mcp"] } },
      { id: "deno", install: "deno install -g -A -n kimoyo npm:kimoyo", runner: { command: "deno", args: ["run", "-A", "npm:kimoyo", "mcp"] } },
    ],
  },
  { id: "brew", options: [{ id: "brew", install: "brew install pulkitxm/tap/kimoyo" }] },
  { id: "curl", options: [{ id: "curl", install: "curl -fsSL https://kimoyo.pulkit.page/install.sh | sh" }] },
  {
    id: "windows",
    options: [
      { id: "powershell", install: 'powershell -c "irm https://kimoyo.pulkit.page/install.ps1 | iex"' },
      { id: "scoop", install: `scoop install ${latest}/kimoyo.json` },
    ],
  },
  {
    id: "linux",
    options: [
      { id: "apt", install: `curl -fsSLO ${latest}/kimoyo-$(uname -m).deb && sudo apt install ./kimoyo-$(uname -m).deb` },
      { id: "dnf", install: `sudo dnf install ${latest}/kimoyo-$(uname -m).rpm` },
      { id: "pacman", install: `curl -fsSLO ${latest}/kimoyo-$(uname -m).pkg.tar.zst && sudo pacman -U ./kimoyo-$(uname -m).pkg.tar.zst` },
      { id: "apk", install: `wget ${latest}/kimoyo-$(uname -m).apk && apk add --allow-untrusted ./kimoyo-$(uname -m).apk` },
    ],
  },
  {
    id: "cargo",
    options: [
      { id: "cargo", install: "cargo install kimoyo --locked" },
      { id: "binstall", install: "cargo binstall kimoyo" },
    ],
  },
  {
    id: "more",
    options: [
      { id: "docker", install: 'docker run --rm -v "$PWD:/work" ghcr.io/pulkitxm/kimoyo --help', runner: { command: "docker", args: ["run", "--rm", "-i", "ghcr.io/pulkitxm/kimoyo", "mcp"] } },
      { id: "mise", install: "mise use -g github:pulkitxm/kimoyo" },
      { id: "eget", install: "eget pulkitxm/kimoyo --to ~/.local/bin" },
    ],
  },
];

export const defaultRunner: Runner = installGroups[0].options[0].runner!;
export const binaryRunner: Runner = { command: "kimoyo", args: ["mcp"] };

export function runnerFor(option: InstallOption): Runner {
  return option.runner ?? binaryRunner;
}

export function mcpConfig(runner: Runner): string {
  const args = runner.args.map((arg) => JSON.stringify(arg)).join(", ");
  return `{\n  "mcpServers": {\n    "kimoyo": {\n      "command": ${JSON.stringify(runner.command)},\n      "args": [${args}]\n    }\n  }\n}`;
}
