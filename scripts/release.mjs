#!/usr/bin/env node
// Release helpers, used by .github/workflows/release.yml (and runnable locally).
//
//   node scripts/release.mjs npm <artifacts-dir> <version> <out-dir>
//     Build the npm packages: one per platform (@opencult/cli-<os>-<arch>) plus the
//     `opencult` launcher that depends on them. Publish each directory under <out-dir>.
//
//   node scripts/release.mjs homebrew <version> <SHA256SUMS>
//     Print a Homebrew formula for OpenCult/homebrew-tap.

import { execFileSync } from "node:child_process";
import { chmodSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const REPO = "https://github.com/OpenCult/opencult";
const TARGETS = [
  { target: "aarch64-apple-darwin", npm: "darwin-arm64", os: "darwin", cpu: "arm64", ext: "tar.gz" },
  { target: "x86_64-apple-darwin", npm: "darwin-x64", os: "darwin", cpu: "x64", ext: "tar.gz" },
  { target: "aarch64-unknown-linux-musl", npm: "linux-arm64", os: "linux", cpu: "arm64", ext: "tar.gz" },
  { target: "x86_64-unknown-linux-musl", npm: "linux-x64", os: "linux", cpu: "x64", ext: "tar.gz" },
  { target: "x86_64-pc-windows-msvc", npm: "win32-x64", os: "win32", cpu: "x64", ext: "zip" },
];

const [command, ...args] = process.argv.slice(2);
if (command === "npm") npm(...args);
else if (command === "homebrew") homebrew(...args);
else fail("usage: release.mjs npm <artifacts-dir> <version> <out-dir> | homebrew <version> <SHA256SUMS>");

function npm(artifacts, version, out) {
  if (!artifacts || !version || !out) fail("usage: release.mjs npm <artifacts-dir> <version> <out-dir>");
  rmSync(out, { recursive: true, force: true });
  const optional = {};
  for (const t of TARGETS) {
    const archive = join(artifacts, `opencult-${t.target}.${t.ext}`);
    if (!existsSync(archive)) fail(`missing ${archive}`);
    const tmp = mkdtempSync(join(tmpdir(), "opencult-"));
    if (t.ext === "zip") execFileSync("unzip", ["-q", archive, "-d", tmp]);
    else execFileSync("tar", ["-xzf", archive, "-C", tmp]);

    const name = `@opencult/cli-${t.npm}`;
    const exe = t.os === "win32" ? "opencult.exe" : "opencult";
    const dir = join(out, "platforms", t.npm);
    mkdirSync(join(dir, "bin"), { recursive: true });
    cpSync(join(tmp, exe), join(dir, "bin", exe));
    chmodSync(join(dir, "bin", exe), 0o755);
    writeJson(join(dir, "package.json"), {
      name,
      version,
      description: `The opencult binary for ${t.npm}. Install the \`opencult\` package instead.`,
      homepage: "https://opencult.org",
      repository: { type: "git", url: `git+${REPO}.git` },
      license: "MIT",
      os: [t.os],
      cpu: [t.cpu],
      files: ["bin"],
      preferUnplugged: true,
    });
    writeFileSync(
      join(dir, "README.md"),
      `# ${name}\n\nThe prebuilt \`opencult\` binary for ${t.npm}. Install [\`opencult\`](https://www.npmjs.com/package/opencult) instead: it picks the right platform package.\n`,
    );
    optional[name] = version;
    rmSync(tmp, { recursive: true, force: true });
  }

  const main = join(out, "opencult");
  cpSync(join(root, "packages", "npm"), main, { recursive: true });
  const pkg = JSON.parse(readFileSync(join(main, "package.json"), "utf8"));
  pkg.version = version;
  pkg.optionalDependencies = optional;
  writeJson(join(main, "package.json"), pkg);
  console.log(`npm packages for ${version} in ${out}`);
}

function homebrew(version, sumsFile) {
  if (!version || !sumsFile) fail("usage: release.mjs homebrew <version> <SHA256SUMS>");
  const sums = {};
  for (const line of readFileSync(sumsFile, "utf8").trim().split("\n")) {
    const [hash, file] = line.trim().split(/\s+/);
    sums[file.replace(/^\*/, "")] = hash;
  }
  const asset = (target) => {
    const file = `opencult-${target}.tar.gz`;
    if (!sums[file]) fail(`no checksum for ${file}`);
    return `      url "${REPO}/releases/download/v${version}/${file}"\n      sha256 "${sums[file]}"`;
  };
  process.stdout.write(`class Opencult < Formula
  desc "Discover, install and deploy free, open source tools"
  homepage "https://opencult.org"
  version "${version}"
  license "MIT"

  on_macos do
    on_arm do
${asset("aarch64-apple-darwin")}
    end
    on_intel do
${asset("x86_64-apple-darwin")}
    end
  end

  on_linux do
    on_arm do
${asset("aarch64-unknown-linux-musl")}
    end
    on_intel do
${asset("x86_64-unknown-linux-musl")}
    end
  end

  def install
    bin.install "opencult"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/opencult --version")
  end
end
`);
}

function writeJson(path, value) {
  writeFileSync(path, JSON.stringify(value, null, 2) + "\n");
}

function fail(message) {
  console.error(message);
  process.exit(1);
}
