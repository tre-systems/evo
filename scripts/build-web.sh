#!/bin/bash

set -euo pipefail

echo "🚀 Building Evolution Simulation for Web..."

# Generate cache busting version number (append a timestamp on dirty local
# trees so Cache-Control: immutable never pins a stale local WASM build).
if [ -n "${CACHE_VERSION:-}" ]; then
    echo "🔢 Using provided cache version: $CACHE_VERSION"
elif command -v git &> /dev/null && git rev-parse --git-dir > /dev/null 2>&1; then
    CACHE_VERSION=$(git rev-parse --short HEAD)
    if [ -n "$(git status --porcelain)" ]; then
        CACHE_VERSION="${CACHE_VERSION}-$(date +%s)"
    fi
    echo "🔢 Generated cache version from git: $CACHE_VERSION"
else
    CACHE_VERSION=$(date +%s)
    echo "🔢 Generated cache version from timestamp: $CACHE_VERSION"
fi

# Portable in-place sed wrapper (BSD macOS + GNU Linux).
patch_file() {
    local expr="$1"
    local file="$2"
    sed -i.bak "$expr" "$file"
    rm -f "${file}.bak"
}

# Clean previous build outputs so stale snippets never linger.
echo "🧹 Cleaning previous build..."
rm -rf pkg/ web/pkg/

# Build WASM package via the single pinned wasm-pack runner (scripts/wasm-pack.mjs).
echo "🔨 Building WASM package..."
export CARGO_UNSTABLE_BUILD_STD=std,panic_abort
node scripts/wasm-pack.mjs build --target web --out-dir pkg
echo "✅ WASM package built successfully!"

# Patch pkg/ once before copying to web/pkg/ so web/ inherits every rewrite.
# Note: /pkg/* is served with `Cache-Control: immutable` (see web/_headers), so
# every asset URL inside pkg/ must carry `?v=$CACHE_VERSION`.
echo "🔧 Patching cache-busted asset and worker paths in pkg/..."
patch_file "s/'evo_bg\.wasm'/'evo_bg.wasm?v=$CACHE_VERSION'/g" pkg/evo.js
patch_file "s|workerHelpers\.js'|workerHelpers.js?v=$CACHE_VERSION'|g" pkg/evo.js

WORKER_FILE=$(find pkg/snippets -name "workerHelpers.js" -type f 2>/dev/null | head -n 1 || true)
if [ -n "$WORKER_FILE" ]; then
    echo "📁 Found worker file: $WORKER_FILE"
    patch_file "s|await import('\.\./\.\./\.\.');|await import('../../../evo.js?v=$CACHE_VERSION');|g" "$WORKER_FILE"
    # Version the worker-spawn URL too so a stale cached worker never imports an old evo.js.
    patch_file "s|new URL('\./workerHelpers\.js', import\.meta\.url)|new URL('./workerHelpers.js?v=$CACHE_VERSION', import.meta.url)|g" "$WORKER_FILE"
else
    echo "⚠️  No worker helpers file found (this is normal if not using rayon)"
fi

# Copy the already-patched pkg/ into web/pkg/.
echo "📁 Copying patched WASM files to web/pkg/..."
cp -r pkg web/pkg

# Update cache-busting versions in static frontend entry points.
echo "🔄 Updating cache-busting versions in web/..."
patch_file "s|from \"\.\./pkg/evo\.js?v=[^\"]*\"|from \"../pkg/evo.js?v=$CACHE_VERSION\"|g" web/js/app.js
patch_file "s|from \"\./audio\.js?v=[^\"]*\"|from \"./audio.js?v=$CACHE_VERSION\"|g" web/js/app.js
patch_file "s|from \"\./field-notes\.js?v=[^\"]*\"|from \"./field-notes.js?v=$CACHE_VERSION\"|g" web/js/app.js
patch_file "s|from \"\./naturalist\.js?v=[^\"]*\"|from \"./naturalist.js?v=$CACHE_VERSION\"|g" web/js/field-notes.js
patch_file "s|from \"\./traits\.js?v=[^\"]*\"|from \"./traits.js?v=$CACHE_VERSION\"|g" web/js/naturalist.js
patch_file "s|from \"\./score\.js?v=[^\"]*\"|from \"./score.js?v=$CACHE_VERSION\"|g" web/js/app.js
patch_file "s|from \"\./score\.js?v=[^\"]*\"|from \"./score.js?v=$CACHE_VERSION\"|g" web/js/field-notes.js
patch_file "s|from \"\./score\.js?v=[^\"]*\"|from \"./score.js?v=$CACHE_VERSION\"|g" web/js/audio.js
patch_file "s|from \"\./instruments\.js?v=[^\"]*\"|from \"./instruments.js?v=$CACHE_VERSION\"|g" web/js/audio.js
patch_file "s|from \"\./motifs\.js?v=[^\"]*\"|from \"./motifs.js?v=$CACHE_VERSION\"|g" web/js/audio.js
patch_file "s|from \"\./stage\.js?v=[^\"]*\"|from \"./stage.js?v=$CACHE_VERSION\"|g" web/js/audio.js
patch_file "s|from \"\./harmony\.js?v=[^\"]*\"|from \"./harmony.js?v=$CACHE_VERSION\"|g" web/js/instruments.js
patch_file "s|from \"\./form\.js?v=[^\"]*\"|from \"./form.js?v=$CACHE_VERSION\"|g" web/js/score.js
patch_file "s|from \"\./harmony\.js?v=[^\"]*\"|from \"./harmony.js?v=$CACHE_VERSION\"|g" web/js/score.js
patch_file "s|from \"\./motifs\.js?v=[^\"]*\"|from \"./motifs.js?v=$CACHE_VERSION\"|g" web/js/score.js
patch_file "s|from \"\./hud\.js?v=[^\"]*\"|from \"./hud.js?v=$CACHE_VERSION\"|g" web/js/app.js
patch_file "s|from \"\./jump\.js?v=[^\"]*\"|from \"./jump.js?v=$CACHE_VERSION\"|g" web/js/app.js
patch_file "s|from \"\./then-now\.js?v=[^\"]*\"|from \"./then-now.js?v=$CACHE_VERSION\"|g" web/js/app.js
patch_file "s|from \"\./hud\.js?v=[^\"]*\"|from \"./hud.js?v=$CACHE_VERSION\"|g" web/js/then-now.js
patch_file "s|from \"\./family\.js?v=[^\"]*\"|from \"./family.js?v=$CACHE_VERSION\"|g" web/js/app.js
patch_file "s|from \"\./family\.js?v=[^\"]*\"|from \"./family.js?v=$CACHE_VERSION\"|g" web/js/family-notice.js
patch_file "s|from \"\./family-notice\.js?v=[^\"]*\"|from \"./family-notice.js?v=$CACHE_VERSION\"|g" web/js/app.js
patch_file "s|from \"\./trace-card\.js?v=[^\"]*\"|from \"./trace-card.js?v=$CACHE_VERSION\"|g" web/js/app.js
patch_file "s|from \"\./jump\.js?v=[^\"]*\"|from \"./jump.js?v=$CACHE_VERSION\"|g" web/js/family.js
patch_file "s|from \"\./hud\.js?v=[^\"]*\"|from \"./hud.js?v=$CACHE_VERSION\"|g" web/js/trace-card.js
patch_file "s|src=\"js/app\.js?v=[^\"]*\"|src=\"js/app.js?v=$CACHE_VERSION\"|g" web/index.html
patch_file "s|src=\"js/sentry-config\.js?v=[^\"]*\"|src=\"js/sentry-config.js?v=$CACHE_VERSION\"|g" web/index.html
patch_file "s|src=\"js/sentry\.js?v=[^\"]*\"|src=\"js/sentry.js?v=$CACHE_VERSION\"|g" web/index.html
patch_file "s|href=\"css/style\.css?v=[^\"]*\"|href=\"css/style.css?v=$CACHE_VERSION\"|g" web/index.html
patch_file "s|href=\"css/family\.css?v=[^\"]*\"|href=\"css/family.css?v=$CACHE_VERSION\"|g" web/index.html
patch_file "s|href=\"css/phone\.css?v=[^\"]*\"|href=\"css/phone.css?v=$CACHE_VERSION\"|g" web/index.html
patch_file "s|from \"\./viewport\.js?v=[^\"]*\"|from \"./viewport.js?v=$CACHE_VERSION\"|g" web/js/app.js
patch_file "s|from \"\./days\.js?v=[^\"]*\"|from \"./days.js?v=$CACHE_VERSION\"|g" web/js/naturalist.js
patch_file "s|href=\"/css/article\.css?v=[^\"]*\"|href=\"/css/article.css?v=$CACHE_VERSION\"|g" web/biology.html
patch_file "s|href=\"/css/article\.css?v=[^\"]*\"|href=\"/css/article.css?v=$CACHE_VERSION\"|g" web/sound.html
patch_file "s|const CACHE = \"evo-v[^\"]*\"|const CACHE = \"evo-v$CACHE_VERSION\"|g" web/sw.js

node scripts/write-sentry-config.mjs evo web/js/sentry-config.js "$CACHE_VERSION"

# Verify the build
echo "🔍 Verifying build..."
if [ -f "web/pkg/evo.js" ] && [ -f "web/pkg/evo_bg.wasm" ]; then
    echo "✅ Build verification passed"
else
    echo "❌ Build verification failed - missing required files"
    exit 1
fi

echo "🎉 Build complete! Run 'npm run dev' to start the server."
echo "📁 Built files:"
ls -la web/pkg/
echo "🔢 Cache version: $CACHE_VERSION"
