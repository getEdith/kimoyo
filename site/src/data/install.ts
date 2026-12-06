export type Runner = { command: string; args: string[] };
export type InstallOption = { id: string; install: string; runner?: Runner };
export type InstallGroup = { id: string; options: InstallOption[] };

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
      { id: "winget", install: "winget install Pulkitxm.Kimoyo" },
      { id: "choco", install: "choco install kimoyo" },
      { id: "powershell", install: 'powershell -c "irm https://kimoyo.pulkit.page/install.ps1 | iex"' },
      { id: "scoop", install: "scoop bucket add pulkitxm https://github.com/pulkitxm/scoop-bucket; scoop install kimoyo" },
    ],
  },
  {
    id: "linux",
    options: [
      {
        id: "apt",
        install: [
          "sudo install -d -m 0755 /etc/apt/keyrings",
          "curl -fsSL https://kimoyo.pulkit.page/apt/kimoyo.asc | sudo tee /etc/apt/keyrings/kimoyo.asc >/dev/null",
          'echo "deb [signed-by=/etc/apt/keyrings/kimoyo.asc] https://kimoyo.pulkit.page/apt stable main" | sudo tee /etc/apt/sources.list.d/kimoyo.list >/dev/null',
          "sudo apt update && sudo apt install kimoyo",
        ].join("\n"),
      },
      { id: "dnf", install: "sudo curl -fsSLo /etc/yum.repos.d/kimoyo.repo https://kimoyo.pulkit.page/rpm/kimoyo.repo\nsudo dnf install kimoyo" },
      { id: "zypper", install: "sudo zypper addrepo https://kimoyo.pulkit.page/rpm/kimoyo.repo\nsudo zypper install kimoyo" },
      {
        id: "apk",
        install: "wget -qO /etc/apk/keys/kimoyo.rsa.pub https://kimoyo.pulkit.page/apk/kimoyo.rsa.pub\necho https://kimoyo.pulkit.page/apk >> /etc/apk/repositories\napk add kimoyo",
      },
      { id: "snap", install: "sudo snap install kimoyo" },
    ],
  },
  {
    id: "python",
    options: [
      { id: "uvx", install: "uvx kimoyo --help", runner: { command: "uvx", args: ["kimoyo", "mcp"] } },
      { id: "uv", install: "uv tool install kimoyo" },
      { id: "pipx", install: "pipx install kimoyo" },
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
      { id: "docker", install: 'docker run --rm -v "$PWD:/work" pulkitxm/kimoyo --help', runner: { command: "docker", args: ["run", "--rm", "-i", "pulkitxm/kimoyo", "mcp"] } },
      { id: "nix", install: "nix profile install github:pulkitxm/kimoyo" },
      { id: "mise", install: "mise use -g github:pulkitxm/kimoyo" },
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
