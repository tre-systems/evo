// Pinned wasm-pack runner with zero npm dependencies (avoids node-tar CVEs).
// Downloads the official GitHub release binary once into target/wasm-pack/
// (gitignored and cached by CI alongside target/) and forwards all CLI args.

import { existsSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawnSync } from "node:child_process";

const VERSION = "0.15.1";
const WINDOWS_TARGET = "x86_64-pc-windows-msvc";

function getTarget() {
  const type = os.type();
  const arch = os.arch();
  if (type === "Darwin" && arch === "arm64") return "aarch64-apple-darwin";
  if (type === "Darwin" && arch === "x64") return "x86_64-apple-darwin";
  if (type === "Linux" && arch === "x64") return "x86_64-unknown-linux-musl";
  if (type === "Linux" && arch === "arm64") return "aarch64-unknown-linux-musl";
  if ((type === "Windows_NT" || type.startsWith("MINGW32_NT-")) && arch === "x64") {
    return WINDOWS_TARGET;
  }
  throw new Error(`Unsupported platform for wasm-pack: ${type} ${arch}`);
}

async function ensureBinary() {
  const target = getTarget();
  const binaryName = target === WINDOWS_TARGET ? "wasm-pack.exe" : "wasm-pack";
  const installDir = path.join("target", "wasm-pack", `v${VERSION}-${target}`);
  const binaryPath = path.join(installDir, binaryName);
  if (existsSync(binaryPath)) return binaryPath;

  const url = `https://github.com/wasm-bindgen/wasm-pack/releases/download/v${VERSION}/wasm-pack-v${VERSION}-${target}.tar.gz`;
  console.error(`Downloading wasm-pack v${VERSION} (${target})...`);
  const res = await fetch(url, { signal: AbortSignal.timeout(60_000) });
  if (!res.ok) {
    throw new Error(`Failed to download ${url}: HTTP ${res.status}`);
  }

  mkdirSync(installDir, { recursive: true });
  const archivePath = path.join(installDir, "wasm-pack.tar.gz");
  try {
    writeFileSync(archivePath, Buffer.from(await res.arrayBuffer()));
    const extract = spawnSync(
      "tar",
      ["-xzf", archivePath, "--strip-components=1", "-C", installDir],
      { stdio: "inherit" },
    );
    if (extract.error) throw extract.error;
    if (extract.status !== 0) {
      throw new Error(`tar exited with status ${extract.status}`);
    }
  } finally {
    rmSync(archivePath, { force: true });
  }

  if (!existsSync(binaryPath)) {
    throw new Error(`Expected wasm-pack binary at ${binaryPath} after extraction`);
  }
  return binaryPath;
}

const binaryPath = await ensureBinary();
const result = spawnSync(binaryPath, process.argv.slice(2), { stdio: "inherit" });
if (result.error) {
  console.error(result.error.message || result.error);
  process.exit(1);
}
process.exit(result.status ?? 1);
