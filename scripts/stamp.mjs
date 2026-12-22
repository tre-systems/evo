// Gives every reference between the site's own files a `?v=` version, so each build is a new set of
// addresses and an old file can never be mixed with a new one. Pure text and graph work.

import { posix } from "node:path";

const RELATIVE_IMPORT = /(\bfrom\s*|\bimport\s*\(\s*|\bimport\s*|new URL\(\s*)(["'])(\.{1,2}\/[^"'?]+\.(?:js|wasm))\2/g;
// wasm-bindgen names its binary, and its worker imports the package folder, in their own ways.
const BARE_WASM = /(new URL\(\s*)(["'])([\w-]+\.wasm)\2/g;
const PACKAGE_IMPORT = /import\((["'])\.\.\/\.\.\/\.\.\1\)/g;
const PAGE_REFERENCE = /\b(src|href)="(\/(?:js|css)\/[^"?]+)"/g;

export function stampScript(text, version, packageEntry) {
  return text
    .replace(PACKAGE_IMPORT, `import('../../../${packageEntry}')`)
    .replace(RELATIVE_IMPORT, `$1$2$3?v=${version}$2`)
    .replace(BARE_WASM, `$1$2$3?v=${version}$2`);
}

/** Every module a script loads at once, itself first, given `read(path)` for the scripts' text. */
export function moduleGraph(entry, read, found = new Set()) {
  if (found.has(entry)) return found;
  found.add(entry);
  for (const [, how, , path] of read(entry).matchAll(RELATIVE_IMPORT)) {
    if (!how.includes("(")) moduleGraph(posix.join(posix.dirname(entry), path), read, found);
  }
  return found;
}

export function stampPage(html, version, modules = []) {
  const preloads = modules.map((path) => `    <link rel="modulepreload" href="${path}" />\n`).join("");
  return html
    .replace("  </head>", `${preloads}  </head>`)
    .replace(PAGE_REFERENCE, `$1="$2?v=${version}"`)
    .replace(/(rel="modulepreload" href="[^"?]+)"/g, `$1?v=${version}"`);
}

export const stampServiceWorker = (text, version) => text.replace('"evo-vdev"', `"evo-v${version}"`);
