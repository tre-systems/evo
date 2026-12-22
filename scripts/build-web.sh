#!/bin/bash

# Compiles the simulation to threaded WebAssembly in pkg/, then assembles the site in dist/.

set -euo pipefail

# Stale worker snippets have hashed names, so start from nothing.
rm -rf pkg/

CARGO_UNSTABLE_BUILD_STD=std,panic_abort node scripts/wasm-pack.mjs build --target web --out-dir pkg
node scripts/assemble.mjs
