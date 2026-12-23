# Cloudflare Deployment Guide

Pushing to `main` deploys Evo to Cloudflare Pages: CI (`.github/workflows/ci-cd.yml`) runs the checks, builds the site,
tests it in a browser and publishes `dist/`. The steps below deploy from your own machine instead.

## Prerequisites

1. **Cloudflare Account**: [Sign up](https://cloudflare.com)
2. **Toolchain and packages**: `npm run setup` installs the pinned Rust nightly, its WebAssembly target and the npm packages.
   Wrangler runs through `npx`.

## One-Command Deployment

```bash
npm run deploy
```

This runs `build` (compiling Rust to WASM) and then `wrangler pages deploy`. Set `SENTRY_DSN` and
`SENTRY_ENVIRONMENT` first, as CI does; without them the deployed site reports no errors until the next CI deploy.

## Manual Steps

If you prefer to run steps individually:

1. **Build Web Assembly**:
   ```bash
   npm run build
   ```
   *Output*: Compiles WASM to `pkg/`, then puts the whole site together in `dist/`.

2. **Deploy to Pages**:
   ```bash
   npx wrangler pages deploy dist --project-name evo
   ```

## Local Testing

To run locally the same way Cloudflare serves the site:

```bash
npm run dev
```
*Note: This assembles `dist/` from `web/` and the last `pkg/` build, then uses `wrangler pages dev`, which serves it on port 8788 and respects the `_headers` file (so `SharedArrayBuffer` and threads work).*

After editing anything in `web/`, run `npm run assemble` to bring a running server up to date. Rust changes need
`npm run build`.

Pages uses `404.html` for unknown paths and missing assets. Run
`node scripts/check-routing.mjs` and `npm run test:smoke` against the local server to check the homepage,
isolation headers, WASM file, 404 responses, and browser boot. Pass an origin as the first
argument to check a deployed site.

## Critical Configuration: SharedArrayBuffer

This project uses multi-threading (`rayon`), which requires `SharedArrayBuffer`. This feature is only available in secure contexts with specific headers:

- **Config File**: `web/_headers`
- **Required Headers**:
  ```
  Cross-Origin-Opener-Policy: same-origin
  Cross-Origin-Embedder-Policy: require-corp
  ```

**Troubleshooting:**
- **Error**: "SharedArrayBuffer is not defined"
- **Fix**: Ensure `web/_headers` exists and is deployed. Note that some local dev servers (like `python -m http.server`) do NOT send these headers. Use `npm run dev` (Wrangler `pages dev`), which sends the required headers, for local testing.

## Error Reporting

The live site sends errors to the `evo` project in Sentry (`web/js/sentry.js`), including fatal ones the page catches in
order to explain them. Each report holds the error, the page address, the browser and version, the build, and recent
clicks and console messages. Visits, timings and recordings are not sent. Sentry
is told not to store the IP address, but it does add the approximate city it works out from the connection.

CI passes the repository variables `SENTRY_DSN` and `SENTRY_ENVIRONMENT` to the build. Without a DSN, or on any host
outside `tre.systems`, the script does nothing, so local and CI runs report nothing. To turn reporting off, delete the
`SENTRY_DSN` variable and deploy again.
