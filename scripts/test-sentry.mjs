import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const source = readFileSync(new URL("../web/js/sentry.js", import.meta.url), "utf8");

/** Run the script on a pretend page, and return what it did. */
function visit({ hostname = "evo.tre.systems", dsn = "https://key@example.test/1" } = {}) {
  const listeners = {};
  const scripts = [];
  const sent = [];
  const window = {
    TRE_STATIC_SENTRY_CONFIG: { app: "evo", dsn, environment: "production", release: "abc" },
    addEventListener: (type, listener) => (listeners[type] = listener),
    removeEventListener: (type) => delete listeners[type],
  };
  const document = { createElement: () => ({}), head: { appendChild: (script) => scripts.push(script) } };
  new Function("window", "document", "location", source)(window, document, { hostname });
  const load = () => {
    window.Sentry = { init: (options) => (window.options = options), captureException: (error) => sent.push(error) };
    scripts[0].onload();
  };
  return { window, listeners, scripts, sent, load };
}

test("nothing is loaded without a DSN, or away from the live site", () => {
  for (const page of [{ dsn: "" }, { hostname: "127.0.0.1" }, { hostname: "evo-dgc.pages.dev" }, { hostname: "eviltre.systems" }]) {
    const { window, scripts } = visit(page);
    assert.equal(scripts.length, 0);
    assert.equal(window.evoReport, undefined);
  }
});

test("errors from before Sentry loads are sent once it has", () => {
  const { window, listeners, sent, load } = visit();
  const [thrown, rejected, caught, later] = ["thrown", "rejected", "caught", "later"].map((name) => new Error(name));
  listeners.error({ error: thrown });
  listeners.unhandledrejection({ reason: rejected });
  listeners.error({});
  window.evoReport(caught);
  load();
  assert.deepEqual(sent, [thrown, rejected, caught]);
  assert.deepEqual(listeners, {}, "Sentry listens for itself from here");
  window.evoReport(later);
  assert.equal(sent.at(-1), later);
});

test("only errors are sent, without personal details, by a script that cannot be swapped", () => {
  const { window, scripts, load } = visit();
  load();
  const kept = window.options.integrations([{ name: "BrowserSession" }, { name: "CultureContext" }, { name: "GlobalHandlers" }]);
  assert.deepEqual(kept, [{ name: "GlobalHandlers" }]);
  assert.equal(window.options.sendDefaultPii, false);
  assert.equal("tracesSampleRate" in window.options, false);
  assert.match(scripts[0].integrity, /^sha384-/);
});

test("expected missing WebGPU adapter rejections are ignored while genuine GPU errors pass", () => {
  const { window, load } = visit();
  load();
  const patterns = window.options.ignoreErrors;
  assert.ok(Array.isArray(patterns) && patterns.length > 0);
  const matches = (message) => patterns.some((pattern) => pattern.test(message));
  assert.equal(
    matches("Failed to find WebGPU adapter: NotFound { active_backends: Backends(BROWSER_WEBGPU) }"),
    true
  );
  assert.equal(matches("Failed to create surface: CreateSurfaceError"), false);
  assert.equal(matches("The graphics device could not be restarted"), false);
});
