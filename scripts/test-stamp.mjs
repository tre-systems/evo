import assert from "node:assert/strict";
import { test } from "node:test";
import { sentryConfig } from "./sentry-config.mjs";
import { moduleGraph, stampPage, stampScript, stampServiceWorker } from "./stamp.mjs";

test("every way of naming another file gets the version", () => {
  const cases = {
    'import { a } from "./a.js";': 'import { a } from "./a.js?v=7";',
    "import { b } from '../pkg/b.js';": "import { b } from '../pkg/b.js?v=7';",
    'import "./side-effect.js";': 'import "./side-effect.js?v=7";',
    'await import("./later.js")': 'await import("./later.js?v=7")',
    'new Worker(new URL("./w.js", import.meta.url))': 'new Worker(new URL("./w.js?v=7", import.meta.url))',
    "new URL('evo_bg.wasm', import.meta.url)": "new URL('evo_bg.wasm?v=7', import.meta.url)",
    "await import('../../..')": "await import('../../../evo.js?v=7')",
  };
  for (const [before, after] of Object.entries(cases)) assert.equal(stampScript(before, "7", "evo.js"), after);
});

test("an import spread over lines is stamped too", () => {
  assert.match(stampScript('import {\n  a,\n  b,\n} from "./many.js";', "7", "evo.js"), /many\.js\?v=7"/);
});

test("other text is left alone", () => {
  for (const text of ['fetch("/js/a.js")', 'import x from "node:fs";', 'const from = "a.js";', 'new URL(window.location.href)']) {
    assert.equal(stampScript(text, "7", "evo.js"), text);
  }
});

test("the module graph follows imports once each, and not workers", () => {
  const files = {
    "/js/app.js": 'import "./a.js"; import { b } from "../pkg/b.js"; new URL("./worker.js", import.meta.url)',
    "/js/a.js": 'import { b } from "../pkg/b.js"; import("./later.js")',
    "/pkg/b.js": 'import { c } from "./deep/c.js"',
    "/pkg/deep/c.js": 'import { b } from "../b.js"',
  };
  assert.deepEqual([...moduleGraph("/js/app.js", (path) => files[path])], ["/js/app.js", "/js/a.js", "/pkg/b.js", "/pkg/deep/c.js"]);
});

test("a page's files are stamped and its modules announced early", () => {
  const page = '<link rel="icon" href="/favicon.svg" />\n<link href="/css/a.css" />\n  </head><script src="/js/app.js" onerror="x()"></script>';
  const stamped = stampPage(page, "7", ["/js/app.js", "/pkg/evo.js"]);
  assert.match(stamped, /href="\/css\/a\.css\?v=7"/);
  assert.match(stamped, /src="\/js\/app\.js\?v=7" onerror/);
  assert.match(stamped, /<link rel="modulepreload" href="\/js\/app\.js\?v=7" \/>/);
  assert.match(stamped, /<link rel="modulepreload" href="\/pkg\/evo\.js\?v=7" \/>/);
  assert.match(stamped, /href="\/favicon\.svg"/);
});

test("the service worker's cache is named after the version", () => {
  assert.equal(stampServiceWorker('const CACHE = "evo-vdev";', "7"), 'const CACHE = "evo-v7";');
});

test("error reporting is off unless a DSN is given", () => {
  const read = (env) => new Function("window", `${sentryConfig(env, "7")} return window.TRE_STATIC_SENTRY_CONFIG;`)({});
  assert.equal(read({}).dsn, "");
  assert.equal(read({}).release, "7");
  assert.equal(read({ SENTRY_DSN: "https://example.test/1" }).dsn, "https://example.test/1");
});
