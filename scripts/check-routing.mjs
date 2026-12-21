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
assert.equal(home.headers.get("x-content-type-options"), "nosniff");
assert.equal(home.headers.get("referrer-policy"), "strict-origin-when-cross-origin");
assert.match(home.headers.get("cache-control") ?? "", /must-revalidate/);

const biology = await check("/biology", 200);
assert.match(await biology.text(), /From Protocell to Reef/);
assert.equal(biology.headers.get("x-content-type-options"), "nosniff");
assert.match(biology.headers.get("cache-control") ?? "", /must-revalidate/);

const sound = await check("/sound", 200);
assert.match(await sound.text(), /A Score That Evolves With Life/);
assert.equal(sound.headers.get("x-content-type-options"), "nosniff");
assert.match(sound.headers.get("cache-control") ?? "", /must-revalidate/);

const manifestRes = await check("/manifest.json", 200);
assert.match(manifestRes.headers.get("cache-control") ?? "", /must-revalidate/);
const manifest = await manifestRes.json();
assert.equal(manifest.short_name, "Evo");
assert.equal(manifest.display, "standalone");

const sw = await check("/sw.js", 200);
assert.match(sw.headers.get("cache-control") ?? "", /must-revalidate/);
assert.match(await sw.text(), /const CACHE = "evo-v/);

const robots = await check("/robots.txt", 200);
assert.match(await robots.text(), /Allow:\s*\//);

const ogCard = await check("/og-card.png", 200);
assert.match(ogCard.headers.get("content-type") ?? "", /^image\/png\b/);
await ogCard.body?.cancel();

const wasm = await check("/pkg/evo_bg.wasm", 200);
assert.match(wasm.headers.get("content-type") ?? "", /^application\/wasm\b/);
assert.equal(wasm.headers.get("x-content-type-options"), "nosniff");
assert.match(wasm.headers.get("cache-control") ?? "", /immutable/);
await wasm.body?.cancel();

for (const path of ["/routing-check/missing-page", "/pkg/missing.wasm", "/assets/missing.css"]) {
  const response = await check(path, 404);
  const body = await response.text();
  assert.match(body, /<h1>Page not found<\/h1>/);
  assert.match(body, /href="\/"/);
  assert.doesNotMatch(body, /<canvas\b/i);
}
console.log("Homepage, companion pages, PWA shell, isolation headers, WASM and 404 routes passed.");
