// Puts the site together in dist/: web/ as it is written, pkg/ as wasm-pack built it, and one
// version stamped on every reference between them. Takes a moment, so `npm run dev` runs it too.

import { execFileSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { moduleGraph, stampPage, stampScript, stampServiceWorker } from "./stamp.mjs";
import { sentryConfig } from "./sentry-config.mjs";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const dist = join(root, "dist");
const PACKAGE_ENTRY = "evo.js";
const ENTRY = "/js/app.js";
// What wasm-pack writes for npm, which a site has no use for.
const NPM_FILES = new Set([".gitignore", "package.json", "README.md", "LICENSE"]);

const git = (...args) => execFileSync("git", args, { cwd: root, encoding: "utf8" }).trim();

/** The commit, and the time as well when there are changes that are not in it. */
function currentVersion() {
  if (process.env.CACHE_VERSION) return process.env.CACHE_VERSION;
  const commit = git("rev-parse", "--short", "HEAD");
  return git("status", "--porcelain") ? `${commit}-${Date.now()}` : commit;
}

function rewrite(path, change) {
  writeFileSync(path, change(readFileSync(path, "utf8")));
}

function filesIn(folder, extension) {
  return readdirSync(folder, { recursive: true })
    .filter((name) => name.endsWith(extension))
    .map((name) => join(folder, name));
}

if (!existsSync(join(root, "pkg", PACKAGE_ENTRY))) {
  console.error("pkg/ has no WebAssembly build. Run `npm run build` first.");
  process.exit(1);
}

const version = currentVersion();
mkdirSync(dist, { recursive: true });
// Empty the folder rather than remove it, so a server that is watching it keeps running.
for (const name of readdirSync(dist)) rmSync(join(dist, name), { recursive: true });
cpSync(join(root, "web"), dist, { recursive: true });
cpSync(join(root, "pkg"), join(dist, "pkg"), {
  recursive: true,
  filter: (path) => !NPM_FILES.has(basename(path)) && !path.endsWith(".d.ts"),
});
writeFileSync(join(dist, "js/sentry-config.js"), sentryConfig(process.env, version));

const modules = [...moduleGraph(ENTRY, (path) => readFileSync(join(dist, path), "utf8"))];
for (const folder of ["js", "pkg"]) {
  for (const path of filesIn(join(dist, folder), ".js")) {
    rewrite(path, (text) => stampScript(text, version, PACKAGE_ENTRY));
  }
}
for (const page of ["index.html", "biology.html", "sound.html"]) {
  rewrite(join(dist, page), (html) => stampPage(html, version, page === "index.html" ? modules : []));
}
rewrite(join(dist, "sw.js"), (text) => stampServiceWorker(text, version));
console.log(`dist/ is ready: version ${version}, ${modules.length} modules.`);
