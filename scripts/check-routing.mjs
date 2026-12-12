import assert from "node:assert/strict";

const origin = new URL(process.argv[2] ?? "http://127.0.0.1:8788");

async function check(path, expected) {
  const response = await fetch(new URL(path, origin), {
    redirect: "manual",
    signal: AbortSignal.timeout(15000),
  });
  assert.equal(response.status, expected, path);
  return response;
}

const home = await check("/", 200);
assert.match(await home.text(), /<canvas\b/);
assert.equal(home.headers.get("cross-origin-opener-policy"), "same-origin");
assert.equal(home.headers.get("cross-origin-embedder-policy"), "require-corp");

const wasm = await check("/pkg/evo_bg.wasm", 200);
assert.match(wasm.headers.get("content-type") ?? "", /^application\/wasm\b/);
await wasm.body?.cancel();

for (const path of ["/routing-check/missing-page", "/pkg/missing.wasm", "/assets/missing.css"]) {
  const response = await check(path, 404);
  const body = await response.text();
  assert.match(body, /<h1>Page not found<\/h1>/);
  assert.match(body, /href="\/"/);
  assert.doesNotMatch(body, /<canvas\b/i);
}
console.log("Homepage, isolation headers, WASM and 404 routes passed.");
