"use strict";

const packages = {
  "darwin arm64": "kimoyo-darwin-arm64",
  "darwin x64": "kimoyo-darwin-x64",
  "linux arm64": "kimoyo-linux-arm64",
  "linux x64": "kimoyo-linux-x64",
  "win32 x64": "kimoyo-win32-x64",
};

function binaryPath() {
  const key = `${process.platform} ${process.arch}`;
  const name = packages[key];
  if (!name) {
    throw new Error(`no prebuilt binary for ${key}. Build from source: cargo install kimoyo`);
  }
  try {
    return require.resolve(`${name}/bin/kimoyo${process.platform === "win32" ? ".exe" : ""}`);
  } catch {
    throw new Error(`the ${name} package is missing. Reinstall without --no-optional, for example: npm i -g kimoyo`);
  }
}

module.exports = { binaryPath };
