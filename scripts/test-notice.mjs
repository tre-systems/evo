import assert from "node:assert/strict";
import { test } from "node:test";
import { isNoWebGpuAdapter, messageOf, NOTICES, startupNotice } from "../web/js/notice.js";

test("missing WebGPU adapter errors are recognised and show a plain fallback without raw Rust details", () => {
  const wgpuNotFound = new Error(
    "Failed to find WebGPU adapter: NotFound { active_backends: Backends(BROWSER_WEBGPU), no_adapter_backends: Backends(BROWSER_WEBGPU) }"
  );
  assert.equal(isNoWebGpuAdapter(wgpuNotFound), true);
  assert.equal(isNoWebGpuAdapter(wgpuNotFound.message), true);

  const notice = startupNotice(wgpuNotFound);
  assert.deepEqual(notice, NOTICES.noWebGpuAdapter);
  assert.equal(notice.detail, undefined);
});

test("other GPU and runtime startup failures still preserve diagnostic detail", () => {
  const surfaceError = new Error("Failed to create surface: CreateSurfaceError");
  assert.equal(isNoWebGpuAdapter(surfaceError), false);
  const gpuNotice = startupNotice(surfaceError);
  assert.equal(gpuNotice.title, "WebGPU required");
  assert.equal(gpuNotice.detail, surfaceError.message);

  const unexpected = new Error("WASM instantiation failed");
  const genericNotice = startupNotice(unexpected);
  assert.equal(genericNotice.title, "Unable to start simulation");
  assert.equal(genericNotice.detail, unexpected.message);

  assert.equal(messageOf(new TextEncoder().encode("rust panic")), "rust panic");
});
