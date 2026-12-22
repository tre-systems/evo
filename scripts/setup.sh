#!/bin/bash

# Evo - Development Setup Script
# Installs the pinned Rust toolchain, WASM/build-std components, and npm deps.

set -euo pipefail

echo "🚀 Evo Setup"
echo "============"

# Check if Rust is installed
if ! command -v rustc &> /dev/null; then
    echo "📦 Installing Rust..."
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
    # shellcheck disable=SC1090
    source ~/.cargo/env
    echo "✅ Rust installed!"
else
    echo "✅ Rust is already installed"
fi

# Install the pinned toolchain and required components (single source: rust-toolchain.toml)
TOOLCHAIN=$(grep '^channel' rust-toolchain.toml | sed -E 's/.*"(.*)".*/\1/')
echo "🦀 Ensuring Rust $TOOLCHAIN toolchain, wasm32 target, and rust-src..."
rustup toolchain install "$TOOLCHAIN" --component rustfmt,clippy,rust-src --target wasm32-unknown-unknown

# Install npm dependencies
echo "📦 Installing npm dependencies..."
npm install

echo ""
echo "🎉 Setup complete!"
echo ""
echo "Commands:"
echo "  npm run build       - Compile threaded WASM and put the site together in dist/"
echo "  npm run dev         - Run local server (http://127.0.0.1:8788 with COOP/COEP)"
echo "  npm run test:smoke  - Run Playwright live WebGPU + fallback smoke tests"
echo "  cargo bench         - Run Criterion benchmarks"
echo "  npm run deploy      - Build and deploy to Cloudflare Pages"
