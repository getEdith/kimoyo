#!/usr/bin/env node
"use strict";

const { spawnSync } = require("node:child_process");

const packages = {
  "darwin arm64": "kimoyo-darwin-arm64",
  "darwin x64": "kimoyo-darwin-x64",
  "linux arm64": "kimoyo-linux-arm64",
  "linux x64": "kimoyo-linux-x64",
  "win32 x64": "kimoyo-win32-x64",
};

const key = `${process.platform} ${process.arch}`;
const name = packages[key];
if (!name) {
  process.stderr.write(`kimoyo: no prebuilt binary for ${key}. Build from source: cargo install --git https://github.com/pulkitxm/kimoyo\n`);
  process.exit(1);
}

let binary;
try {
  binary = require.resolve(`${name}/bin/kimoyo${process.platform === "win32" ? ".exe" : ""}`);
} catch {
  process.stderr.write(`kimoyo: the ${name} package is missing. Reinstall without --no-optional, for example: npm i -g kimoyo\n`);
  process.exit(1);
}

const result = spawnSync(binary, process.argv.slice(2), { stdio: "inherit", windowsHide: true });
if (result.error) {
  process.stderr.write(`kimoyo: ${result.error.message}\n`);
  process.exit(1);
}
if (result.signal) {
  process.kill(process.pid, result.signal);
}
process.exit(result.status ?? 1);
