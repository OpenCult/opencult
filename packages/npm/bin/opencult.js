#!/usr/bin/env node
"use strict";
// Runs the prebuilt opencult binary from the platform package npm installed alongside this one.

const { spawnSync } = require("node:child_process");

const PACKAGES = {
  "darwin-arm64": "@opencult/cli-darwin-arm64",
  "darwin-x64": "@opencult/cli-darwin-x64",
  "linux-arm64": "@opencult/cli-linux-arm64",
  "linux-x64": "@opencult/cli-linux-x64",
  "win32-x64": "@opencult/cli-win32-x64",
};

const key = `${process.platform}-${process.arch}`;
const pkg = PACKAGES[key];
if (!pkg) {
  console.error(`opencult: no prebuilt binary for ${key}. Install from source instead: cargo install opencult`);
  process.exit(1);
}

let bin;
try {
  bin = require.resolve(`${pkg}/bin/opencult${process.platform === "win32" ? ".exe" : ""}`);
} catch {
  console.error(`opencult: ${pkg} isn't installed. Reinstall without --no-optional / --omit=optional.`);
  process.exit(1);
}

const result = spawnSync(bin, process.argv.slice(2), { stdio: "inherit" });
if (result.error) {
  console.error(`opencult: ${result.error.message}`);
  process.exit(1);
}
if (result.signal) {
  process.kill(process.pid, result.signal);
}
process.exit(result.status ?? 1);
