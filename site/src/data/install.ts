export const packageManagers = [
  { id: "npm", install: "npm i -g kimoyo", runner: { command: "npx", args: ["-y", "kimoyo", "mcp"] } },
  { id: "bun", install: "bun add -g kimoyo", runner: { command: "bunx", args: ["kimoyo", "mcp"] } },
  { id: "pnpm", install: "pnpm add -g kimoyo", runner: { command: "pnpm", args: ["dlx", "kimoyo", "mcp"] } },
  { id: "yarn", install: "yarn global add kimoyo", runner: { command: "yarn", args: ["dlx", "kimoyo", "mcp"] } },
];

export const directInstalls = [
  { id: "curl", install: "curl -fsSL https://kimoyo.pulkit.page/install.sh | sh" },
  { id: "cargo", install: "cargo install kimoyo" },
];

export const binaryRunner = { command: "kimoyo", args: ["mcp"] };

export function mcpConfig(runner: { command: string; args: string[] }): string {
  const args = runner.args.map((arg) => JSON.stringify(arg)).join(", ");
  return `{\n  "mcpServers": {\n    "kimoyo": {\n      "command": ${JSON.stringify(runner.command)},\n      "args": [${args}]\n    }\n  }\n}`;
}
