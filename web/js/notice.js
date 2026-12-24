// Messages about the page itself: the brief toast, and the notice shown when the tank cannot run.

const TOAST_MS = 2200;
// News of a death takes longer to read than a button's echo.
export const NEWS_TOAST_MS = 5000;
const OVERLAYS = ["controls", "dock", "fossil-drawer", "inspector-card", "status-toast"];

const el = (id) => document.getElementById(id);
let toastTimer = null;

export function hideToast() {
  el("status-toast")?.classList.remove("is-visible");
}

export function showToast(text, ms = TOAST_MS) {
  const toast = el("status-toast");
  if (!toast || toast.hidden) return;
  toast.textContent = text;
  toast.classList.add("is-visible");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(hideToast, ms);
}

/** Whatever was thrown, in words. Rust panics arrive as bytes. */
export function messageOf(error) {
  if (error instanceof Error) return error.message;
  return error instanceof Uint8Array ? new TextDecoder().decode(error) : String(error);
}

function closeShortcuts() {
  const popover = el("shortcuts-popover");
  if (!popover) return;
  if (popover.matches(":popover-open")) popover.hidePopover();
  popover.hidden = true;
  popover.inert = true;
}

/** Replace the tank and its controls with an explanation and a way to try again. */
export function showNotice({ title, body, hint = "", detail = "" }) {
  if (el("loading")) el("loading").hidden = true;
  closeShortcuts();
  hideToast();
  for (const overlay of OVERLAYS.map(el).filter(Boolean)) {
    overlay.hidden = true;
    overlay.inert = true;
  }
  if (!el("status-notice")) return;
  el("status-notice-title").textContent = title;
  el("status-notice-body").textContent = body;
  el("status-notice-hint").textContent = hint;
  el("status-notice-detail").textContent = detail;
  el("status-notice-detail").hidden = !detail;
  el("status-notice").hidden = false;
  el("status-retry")?.addEventListener("click", () => location.reload(), { once: true });
}

export const NOTICES = {
  noWebGpu: {
    title: "WebGPU required",
    body: "Evo renders dark-field cellular microscopy directly on your GPU using WebGPU, which isn’t available in this browser.",
    hint: "Try a recent Chrome, Edge, or Safari release with hardware acceleration enabled.",
  },
  noWebGpuAdapter: {
    title: "WebGPU graphics unavailable",
    body: "This browser exposes WebGPU, but no compatible graphics adapter is available here (for example when hardware acceleration is off, or on an unsupported GPU or driver).",
    hint: "Enable hardware acceleration in your browser settings, update your graphics drivers, or try a recent Chrome, Edge, or Safari release.",
  },
  notIsolated: {
    title: "Cross-origin isolation required",
    body: "Evo runs multi-threaded WebAssembly physics using SharedArrayBuffer, which requires cross-origin isolation headers.",
    hint: "Open Evo directly from its main host (with COOP: same-origin and COEP: require-corp) rather than an unisolated embed or local file.",
  },
  deviceGone: {
    title: "Graphics context lost",
    body: "The graphics device was lost and could not be restarted, often after a GPU reset, driver update, or sleep cycle.",
    hint: "Reload the page to restore the live microscopy tank.",
  },
  halted: {
    title: "Simulation halted",
    body: "An unexpected runtime error stopped the simulation loop.",
    hint: "Try reloading the page or restarting your browser graphics context.",
  },
};

const NO_WEBGPU_ADAPTER = /failed to find webgpu adapter:\s*notfound\b|no\s+(?:compatible\s+)?webgpu\s+adapter/i;

/** Whether a startup error means the browser simply has no usable WebGPU adapter. */
export function isNoWebGpuAdapter(error) {
  return NO_WEBGPU_ADAPTER.test(messageOf(error));
}

/** Why the tank could not start. */
export function startupNotice(error) {
  if (isNoWebGpuAdapter(error)) return NOTICES.noWebGpuAdapter;
  const detail = messageOf(error);
  const isGpu = /adapter|device|surface|webgpu|gpu/i.test(detail);
  return {
    title: isGpu ? "WebGPU required" : "Unable to start simulation",
    body: isGpu
      ? "Evo couldn’t acquire a WebGPU graphics device in this browser or context."
      : "An unexpected error prevented the simulation from starting.",
    hint: "Ensure WebGPU and hardware acceleration are enabled, or try a recent Chrome, Edge, or Safari browser.",
    detail,
  };
}
