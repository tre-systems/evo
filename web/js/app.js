import init, {
  initThreadPool,
  WebSimulation,
  WebGpuRenderer,
  init_panic_hook,
  SimParam,
} from "../pkg/evo.js?v=dev";
import { AudioEngine } from "./audio.js?v=dev";
import { EvolutionHud } from "./hud.js?v=dev";

const WORLD_SIZE = 800.0;
const DEFAULT_SEED = 12345;
const DEFAULT_VOLUME = 0.50;
const DEFAULT_ZOOM = 1.56;
const UI_IDLE_MS = 3000;

const HABITATS = {
  tidal: {
    label: "Tidal Pool · Sun & Reef",
    seed: DEFAULT_SEED,
    habitat: 0,
    params: { sunlight: 1.0, nutrients: 1.0, mutation: 1.0, predation: 1.0, currents: 0.75 },
    visual: { glow: 0.42, trails: 0.84, brightness: 0.96, size: 1.15 },
  },
  abyss: {
    label: "Abyssal Gradient · Split Basin",
    seed: 202607,
    habitat: 1,
    params: { sunlight: 1.05, nutrients: 1.10, mutation: 1.10, predation: 1.05, currents: 0.80 },
    visual: { glow: 0.44, trails: 0.85, brightness: 0.98, size: 1.15 },
  },
  pelagic: {
    label: "Open Pelagic · Current Arena",
    seed: 7331,
    habitat: 2,
    params: { sunlight: 1.0, nutrients: 1.15, mutation: 1.05, predation: 1.15, currents: 1.10 },
    visual: { glow: 0.42, trails: 0.87, brightness: 0.96, size: 1.15 },
  },
  soup: {
    label: "Primordial Soup · Single Ancestor",
    seed: 42071,
    habitat: 3,
    params: { sunlight: 1.15, nutrients: 1.25, mutation: 1.25, predation: 0.95, currents: 0.55 },
    visual: { glow: 0.44, trails: 0.84, brightness: 0.96, size: 1.18 },
  },
  random: {
    label: "Random Seed",
    randomSeed: true,
    habitat: 0,
    params: { sunlight: 1.0, nutrients: 1.0, mutation: 1.0, predation: 1.0, currents: 0.75 },
    visual: { glow: 0.42, trails: 0.84, brightness: 0.96, size: 1.15 },
  },
};

const PARAM_SLIDERS = [
  { id: "param-sunlight", valId: "val-sunlight", key: "sunlight", param: SimParam.Sunlight, decimals: 2 },
  { id: "param-nutrients", valId: "val-nutrients", key: "nutrients", param: SimParam.Nutrients, decimals: 2 },
  { id: "param-mutation", valId: "val-mutation", key: "mutation", param: SimParam.MutationScale, decimals: 2 },
  { id: "param-predation", valId: "val-predation", key: "predation", param: SimParam.Predation, decimals: 2 },
  { id: "param-currents", valId: "val-currents", key: "currents", param: SimParam.CurrentStrength, decimals: 2 },
];

const VISUAL_SLIDERS = [
  { id: "glow", valId: "glow-value", key: "glow", decimals: 2 },
  { id: "trails", valId: "trails-value", key: "trails", decimals: 2 },
  { id: "creature-size", valId: "size-value", key: "size", decimals: 2 },
  { id: "brightness", valId: "brightness-value", key: "brightness", decimals: 2 },
];

const LENS_NAMES = ["Anatomy", "Lineage", "Neural", "Energy"];
const SHOCK_LABELS = ["Solar dimming", "Dropped Gen-0 ancestors", "Mutagen pulse", "Nutrient tide"];
const SIDE_BY_SIDE_MIN_WIDTH = 1360;
const MOBILE_DRAWER_MAX_WIDTH = 740;
const NON_UNLOCKING_KEYS = new Set([
  "Escape",
  "Shift",
  "Control",
  "Alt",
  "Meta",
  "Tab",
  "CapsLock",
  "NumLock",
  "ScrollLock",
  "ArrowUp",
  "ArrowDown",
  "ArrowLeft",
  "ArrowRight",
]);

// Roving-tabindex keyboard fallback when native `focusgroup` is unavailable.
function installToolbarKeyboardFallback(bar) {
  if (!bar || "focusGroup" in HTMLElement.prototype) return;
  const items = [...bar.querySelectorAll("button")];
  if (items.length === 0) return;
  items.forEach((b, i) => {
    b.tabIndex = i === 0 ? 0 : -1;
  });
  bar.addEventListener("focusin", ({ target }) => {
    if (items.includes(target)) {
      items.forEach((b) => {
        b.tabIndex = b === target ? 0 : -1;
      });
    }
  });
  bar.addEventListener("keydown", (e) => {
    const idx = items.indexOf(document.activeElement);
    if (idx < 0) return;
    let next = -1;
    if (e.key === "ArrowRight") next = (idx + 1) % items.length;
    else if (e.key === "ArrowLeft") next = (idx - 1 + items.length) % items.length;
    else if (e.key === "Home") next = 0;
    else if (e.key === "End") next = items.length - 1;
    if (next >= 0) {
      e.preventDefault();
      items[next].focus();
    }
  });
}

class EvoApp {
  constructor() {
    this.simulation = null;
    this.renderer = null;
    this.canvas = null;
    this.wasmMemory = null;
    this.audio = null;
    this.hud = null;

    this.paused = false;
    this.baseTPS = 30;
    this.warp = 1;
    this.simAccumulator = 0;
    this.lastFrameTime = 0;
    this.startTime = performance.now();
    this.lastAudioUpdate = 0;
    this.lastHudUpdate = 0;
    this.renderLoopId = null;

    // Chunked hyper-lapse burst-evolve state (`+25 Gen`)
    this.burstTargetGen = 0;
    this.burstTicksLeft = 0;
    this.burstActive = false;

    this.camera = { zoom: DEFAULT_ZOOM, x: 0, y: 0 };
    this.cameraTarget = { zoom: DEFAULT_ZOOM, x: 0, y: 0 };
    this.autoCamera = false;
    this.autoCameraIndex = 0;
    this.nextAutoCutTime = 0;
    this.followInspected = false;

    this.visual = { glow: 0.42, trails: 0.84, brightness: 0.96, size: 1.15 };
    this.colorMode = 0;
    this.habitatKey = "tidal";
    this.habitatMode = 0;
    this.seed = DEFAULT_SEED;

    this.volume = DEFAULT_VOLUME;
    this.soundOn = false;
    this.audioStarted = false;
    this.audioUnlockCleanup = null;
    this.wakeLock = null;
    this.toastTimer = null;
    this.pendingFeedTimer = null;
    this.fatalError = false;
    this.reducedMotionQuery = window.matchMedia?.("(prefers-reduced-motion: reduce)") || null;

    // Zero-chrome mouse-idle hide timer
    this.uiIdleTimer = null;
    this.pointerOverChrome = false;
    this.touchWokeFromIdle = false;
    this.lastFocusBeforeOverlay = null;
  }

  async init() {
    this.setupUiAutoHide();
    this.hud = new EvolutionHud({
      onSelectClade: (cid) => this.selectClade(cid),
      onClearInspection: () => this.clearInspection(),
      onToggleFollow: () => this.toggleFollowInspected(),
      onFossilsOpened: () => {
        if (window.innerWidth < SIDE_BY_SIDE_MIN_WIDTH && this.hud?.isInspectorOpen()) {
          this.clearInspection({ restoreFocus: false });
        }
        this.revealUi();
      },
      onFossilsClosed: () => {
        this.pointerOverChrome = false;
        this.restoreFocusIfInside(document.getElementById("fossil-drawer"));
        this.scheduleUiHide();
      },
      onInspectorOpened: () => {
        const active = document.activeElement;
        if (active instanceof HTMLElement && !document.getElementById("inspector-card")?.contains(active)) {
          this.lastFocusBeforeOverlay = active;
        }
        if (window.innerWidth < SIDE_BY_SIDE_MIN_WIDTH) {
          this.hud?.setFossilsOpen(false);
        }
        if (window.innerWidth < MOBILE_DRAWER_MAX_WIDTH) {
          this.setPanelOpen?.(false);
        }
      },
      onSpecimenDied: () => {
        this.pointerOverChrome = false;
        this.setFollowInspected(false);
        this.audio?.setInspectedPulse?.(false);
        this.restoreFocusIfInside(document.getElementById("inspector-card"));
        this.showToast("Specimen died");
        this.scheduleUiHide();
      },
    });

    const initial = this.resolveInitialWorld();
    this.habitatKey = initial.habitatKey;
    this.habitatMode = HABITATS[this.habitatKey].habitat;
    this.seed = initial.seed;

    if (!navigator.gpu) {
      this.showUnsupportedNotice({
        title: "WebGPU required",
        body: "Evo renders dark-field cellular microscopy directly on your GPU using WebGPU, which isn’t available in this browser.",
        hint: "Try a recent Chrome, Edge, or Safari release with hardware acceleration enabled.",
      });
      return;
    }

    if (!window.crossOriginIsolated || typeof SharedArrayBuffer !== "function") {
      this.showUnsupportedNotice({
        title: "Cross-origin isolation required",
        body: "Evo runs multi-threaded WebAssembly physics using SharedArrayBuffer, which requires cross-origin isolation headers.",
        hint: "Open Evo directly from its main host (with COOP: same-origin and COEP: require-corp) rather than an unisolated embed or local file.",
      });
      return;
    }

    try {
      const wasm = await init();
      this.wasmMemory = wasm.memory;
      init_panic_hook();
      await initThreadPool(Math.max(1, navigator.hardwareConcurrency || 4));

      this.canvas = document.getElementById("simulation-canvas");
      this.resizeCanvas();
      this.createSimulation();

      console.log("Initializing WebGPU renderer...");
      this.renderer = await WebGpuRenderer.create(this.canvas);
      console.log("WebGPU renderer initialized successfully!");

      this.setupEventListeners();
      this.applyHabitatSettings(this.habitatKey);
      this.applyVisualParams();
      this.renderer.set_habitat_mode(this.habitatMode);
      this.armAudioAutostart();
      this.refreshHud(true);
      this.startRenderLoop();

      const loading = document.getElementById("loading");
      if (loading) {
        loading.classList.add("done");
        setTimeout(() => {
          loading.hidden = true;
        }, 480);
      }
      document.body.dataset.evoReady = "1";
    } catch (error) {
      console.error("Failed to initialize:", error);
      const message =
        error instanceof Error
          ? error.message
          : error instanceof Uint8Array
            ? new TextDecoder().decode(error)
            : String(error);
      const isGpu = /adapter|device|surface|webgpu|gpu/i.test(message);
      this.showUnsupportedNotice({
        title: isGpu ? "WebGPU required" : "Unable to start simulation",
        body: isGpu
          ? "Evo couldn’t acquire a WebGPU graphics device in this browser or context."
          : "An unexpected error prevented the simulation from starting.",
        hint: "Ensure WebGPU and hardware acceleration are enabled, or try a recent Chrome, Edge, or Safari browser.",
        detail: message,
      });
    }
  }

  // -------------------------------------------------------------------------
  // Zero-Chrome Mouse-Reveal Lifecycle
  // -------------------------------------------------------------------------
  setupUiAutoHide() {
    const isPinnedOpen = () => {
      const panel = document.getElementById("controls");
      const panelOpen = panel && !panel.classList.contains("collapsed");
      const popover = document.getElementById("shortcuts-popover");
      const popoverOpen = Boolean(popover && popover.matches(":popover-open"));
      return (
        this.pointerOverChrome ||
        panelOpen ||
        popoverOpen ||
        this.burstActive ||
        (this.hud && (this.hud.isFossilsOpen() || this.hud.isInspectorOpen()))
      );
    };

    this.scheduleUiHide = () => {
      clearTimeout(this.uiIdleTimer);
      this.uiIdleTimer = setTimeout(() => {
        if (!isPinnedOpen()) {
          document.body.classList.add("ui-idle");
        }
      }, UI_IDLE_MS);
    };

    this.revealUi = (e) => {
      if (e && e.type === "pointerdown") {
        this.touchWokeFromIdle =
          e.pointerType === "touch" && document.body.classList.contains("ui-idle");
      }
      document.body.classList.remove("ui-idle");
      this.scheduleUiHide();
    };

    window.addEventListener("pointermove", this.revealUi, { capture: true, passive: true });
    window.addEventListener("pointerdown", this.revealUi, { capture: true, passive: true });
    window.addEventListener("wheel", this.revealUi, { capture: true, passive: true });
    window.addEventListener("keydown", this.revealUi, { capture: true, passive: true });

    for (const sel of ["#dock", "#controls", "#fossil-drawer", "#inspector-card"]) {
      const el = document.querySelector(sel);
      if (!el) continue;
      el.addEventListener("pointerenter", () => {
        this.pointerOverChrome = true;
        clearTimeout(this.uiIdleTimer);
        document.body.classList.remove("ui-idle");
      });
      el.addEventListener("pointerleave", () => {
        this.pointerOverChrome = false;
        this.scheduleUiHide();
      });
    }
  }

  createSimulation() {
    if (this.simulation) {
      this.simulation.free();
      this.simulation = null;
    }
    this.simulation = WebSimulation.with_seed_and_habitat(
      WORLD_SIZE,
      "",
      this.seed,
      this.habitatMode
    );
  }

  resolveInitialWorld() {
    let habitatKey = "tidal";
    let explicitSeed = null;
    try {
      const params = new URLSearchParams(window.location.search);
      const hab = params.get("habitat") || params.get("scenario");
      if (hab && Object.prototype.hasOwnProperty.call(HABITATS, hab)) {
        habitatKey = hab;
      }
      const raw = params.get("seed");
      if (raw !== null && /^\d+$/.test(raw.trim())) {
        const parsed = Number.parseInt(raw.trim(), 10);
        if (Number.isSafeInteger(parsed) && parsed >= 0) explicitSeed = parsed;
      }
    } catch {}
    const spec = HABITATS[habitatKey];
    const seed =
      explicitSeed !== null
        ? explicitSeed
        : spec.randomSeed
          ? Math.floor(Math.random() * 1_000_000_000) + 1
          : spec.seed;
    return { habitatKey, seed };
  }

  syncUrlParams() {
    try {
      const url = new URL(window.location.href);
      url.searchParams.set("habitat", this.habitatKey);
      url.searchParams.set("seed", String(this.seed));
      url.searchParams.delete("scenario");
      window.history.replaceState(null, "", url.toString());
    } catch {}
  }

  resizeCanvas() {
    if (!this.canvas) return;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const w = Math.max(1, Math.floor(window.innerWidth * dpr));
    const h = Math.max(1, Math.floor(window.innerHeight * dpr));
    if (this.canvas.width !== w || this.canvas.height !== h) {
      this.canvas.width = w;
      this.canvas.height = h;
      if (this.renderer) this.renderer.resize(w, h);
    }
  }

  setupEventListeners() {
    window.addEventListener("resize", () => {
      this.resizeCanvas();
      if (window.innerWidth < SIDE_BY_SIDE_MIN_WIDTH && this.hud?.isFossilsOpen() && this.hud?.isInspectorOpen()) {
        this.hud.setFossilsOpen(false);
      }
    });

    document.addEventListener("visibilitychange", () => {
      this.audio?.setSuspended?.(document.hidden);
      if (!document.hidden) {
        this.lastFrameTime = performance.now();
        this.syncWakeLockOnVisible();
      }
    });

    const controls = document.getElementById("controls");
    const toggleBtn = document.getElementById("controls-toggle");
    const closeBtn = document.getElementById("controls-close");
    const isPanelOpen = () => controls && !controls.classList.contains("collapsed");

    const setPanelOpen = (open) => {
      if (!controls || !toggleBtn) return;
      controls.classList.toggle("collapsed", !open);
      toggleBtn.setAttribute("aria-expanded", String(open));
      if (open) {
        this.hud.setFossilsOpen(false);
        if (window.innerWidth < MOBILE_DRAWER_MAX_WIDTH && this.hud?.isInspectorOpen()) {
          this.clearInspection({ restoreFocus: false });
        }
        this.revealUi();
      } else {
        this.pointerOverChrome = false;
        this.scheduleUiHide();
      }
    };
    this.setPanelOpen = setPanelOpen;

    toggleBtn?.addEventListener("click", () => setPanelOpen(!isPanelOpen()));
    closeBtn?.addEventListener("click", () => setPanelOpen(false));

    // Blur dock buttons after mouse clicks so focus doesn't permanently pin the dock open,
    // while keeping keyboard focus (:focus-visible, e.detail === 0) intact.
    document.getElementById("dock")?.addEventListener("click", (e) => {
      const btn = e.target instanceof Element ? e.target.closest("button") : null;
      if (btn && e.detail > 0) btn.blur();
    });

    // Close Lab drawer when clicking outside it (except on the toggle button itself)
    document.addEventListener("pointerdown", (e) => {
      if (!isPanelOpen()) return;
      if (controls.contains(e.target) || toggleBtn.contains(e.target)) return;
      setPanelOpen(false);
    });

    // Warp toolbar & `+25 Gen` hyper-lapse burst
    const warpBar = document.getElementById("warp-toolbar");
    installToolbarKeyboardFallback(warpBar);
    warpBar?.querySelectorAll("button[data-warp]").forEach((btn) => {
      btn.addEventListener("click", () => {
        const w = Number.parseInt(btn.dataset.warp || "1", 10);
        this.setWarp(w);
      });
    });

    document.getElementById("burst-evolve-btn")?.addEventListener("click", () => {
      this.startBurstEvolve(25);
    });

    document.getElementById("ancestors-btn")?.addEventListener("click", () => {
      this.dropAncestors();
    });

    document.getElementById("dock-sound-btn")?.addEventListener("click", () => {
      this.toggleSound();
    });

    // Habitat selector
    const select = document.getElementById("scenario-select");
    if (select) {
      select.value = this.habitatKey;
      select.addEventListener("change", () => {
        this.switchHabitat(select.value);
      });
    }

    document.getElementById("new-seed")?.addEventListener("click", () => this.newRandomSeed());
    document.getElementById("reset")?.addEventListener("click", () => {
      this.resetWorld();
      this.showToast("Restarted habitat");
    });

    document.getElementById("pause")?.addEventListener("click", () => this.togglePause());
    document.getElementById("cull")?.addEventListener("click", () => {
      if (!this.simulation) return;
      this.simulation.cull(0.5);
      this.audio?.cullPulse();
      this.showToast("Population bottleneck");
      this.refreshHud(true);
    });

    const colorBtn = document.getElementById("color-mode");
    colorBtn?.addEventListener("click", () => {
      this.colorMode = (this.colorMode + 1) % LENS_NAMES.length;
      colorBtn.textContent = "Lens: " + LENS_NAMES[this.colorMode];
      this.renderer?.set_color_mode(this.colorMode);
    });

    document.querySelectorAll(".shock-btn").forEach((btn) => {
      btn.addEventListener("click", () => {
        const kind = Number.parseInt(btn.dataset.shock || "0", 10);
        if (!this.simulation) return;
        this.simulation.trigger_shock(kind);
        this.audio?.shockCue(kind);
        this.showToast(SHOCK_LABELS[kind] || "Selection event");
        this.refreshHud(true);
      });
    });

    document.getElementById("autopilot-toggle")?.addEventListener("change", (e) => {
      this.setAutoCamera(e.target.checked);
    });

    const volSlider = document.getElementById("volume-slider");
    const volVal = document.getElementById("volume-value");
    volSlider?.addEventListener("input", (e) => {
      const v = Number.parseInt(e.target.value, 10) / 100;
      if (volVal) volVal.textContent = `${Math.round(v * 100)}%`;
      this.setVolume(v);
    });

    // Physics sliders
    for (const s of PARAM_SLIDERS) {
      const el = document.getElementById(s.id);
      const label = document.getElementById(s.valId);
      el?.addEventListener("input", (e) => {
        const val = Number.parseFloat(e.target.value);
        if (label) label.textContent = val.toFixed(s.decimals);
        this.simulation?.update_param(s.param, val);
      });
    }

    // Visual optics sliders
    for (const s of VISUAL_SLIDERS) {
      const el = document.getElementById(s.id);
      const label = document.getElementById(s.valId);
      el?.addEventListener("input", (e) => {
        const val = Number.parseFloat(e.target.value);
        if (label) label.textContent = val.toFixed(s.decimals);
        this.visual[s.key] = val;
        this.applyVisualParams();
      });
    }

    document.getElementById("share-seed-btn")?.addEventListener("click", () => this.shareSeed());
    document.getElementById("save-poster-btn")?.addEventListener("click", () => this.savePoster());
    this.setupWakeLock();
    this.setupCanvasInteraction(isPanelOpen, setPanelOpen);

    // Keyboard shortcuts
    window.addEventListener("keydown", (e) => {
      if (e.target && ["INPUT", "SELECT", "TEXTAREA"].includes(e.target.tagName)) return;
      if (e.key === "h" || e.key === "H") {
        setPanelOpen(!isPanelOpen());
      } else if (e.key === "e" || e.key === "E") {
        this.hud.toggleFossils();
        this.revealUi();
      } else if (e.key === "g" || e.key === "G") {
        this.startBurstEvolve(25);
      } else if (e.key === "b" || e.key === "B") {
        this.dropAncestors();
      } else if (e.key === "1") {
        this.setWarp(1);
      } else if (e.key === "4") {
        this.setWarp(4);
      } else if (e.code === "Space" || e.key === " ") {
        e.preventDefault();
        this.togglePause();
      } else if (e.key === "a" || e.key === "A") {
        this.setAutoCamera(!this.autoCamera);
      } else if (e.key === "f" || e.key === "F") {
        this.frameHabitat();
      } else if (e.key === "n" || e.key === "N") {
        this.newRandomSeed();
      } else if (e.key === "r" || e.key === "R") {
        this.resetWorld();
        this.showToast("Restarted habitat");
      } else if (e.key === "m" || e.key === "M") {
        this.toggleSound();
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        this.setVolume(this.volume + 0.05);
      } else if (e.key === "ArrowDown") {
        e.preventDefault();
        this.setVolume(this.volume - 0.05);
      } else if (e.key === "Escape") {
        const popover = document.getElementById("shortcuts-popover");
        if (popover && popover.matches(":popover-open")) return;
        if (isPanelOpen()) setPanelOpen(false);
        else if (this.hud.isFossilsOpen()) this.hud.setFossilsOpen(false);
        else this.clearInspection();
      }
    });
  }

  setupCanvasInteraction(isPanelOpen, setPanelOpen) {
    this.canvas.addEventListener(
      "wheel",
      (e) => {
        e.preventDefault();
        this.revealUi();
        this.setAutoCamera(false, true);
        const factor = Math.exp(-e.deltaY * 0.0012);
        this.camera.zoom = Math.min(Math.max(this.camera.zoom * factor, 0.55), 8.0);
        this.cameraTarget.zoom = this.camera.zoom;
      },
      { passive: false }
    );

    const pointers = new Map();
    let downX = 0;
    let downY = 0;
    let moved = false;
    let multiTouch = false;
    let dismissedPanel = false;
    let wokeFromIdle = false;
    let suppressDblClickUntil = 0;
    let pinchDist = 0;
    let pinchMidX = 0;
    let pinchMidY = 0;

    const cancelPendingFeed = () => {
      if (this.pendingFeedTimer !== null) {
        clearTimeout(this.pendingFeedTimer);
        this.pendingFeedTimer = null;
      }
    };

    const getPinch = () => {
      const [a, b] = [...pointers.values()];
      return {
        dist: Math.hypot(b.x - a.x, b.y - a.y),
        midX: (a.x + b.x) * 0.5,
        midY: (a.y + b.y) * 0.5,
      };
    };

    const panByPixels = (dxPx, dyPx) => {
      const { x: scaleX, y: scaleY, rect } = this.getAspectScale();
      const ndcDx = dxPx / Math.max(rect.width * 0.5, 1);
      const ndcDy = dyPx / Math.max(rect.height * 0.5, 1);
      this.camera.x += ndcDx / (this.camera.zoom * scaleX);
      this.camera.y -= ndcDy / (this.camera.zoom * scaleY);
      this.cameraTarget.x = this.camera.x;
      this.cameraTarget.y = this.camera.y;
    };

    this.canvas.addEventListener("pointerdown", (e) => {
      if (e.pointerType === "mouse" && e.button !== 0) return;
      cancelPendingFeed();
      this.canvas.setPointerCapture(e.pointerId);
      pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
      if (pointers.size === 1) {
        downX = e.clientX;
        downY = e.clientY;
        moved = false;
        multiTouch = false;
        dismissedPanel = isPanelOpen();
        wokeFromIdle = e.pointerType === "touch" && this.touchWokeFromIdle;
        this.touchWokeFromIdle = false;
        if (dismissedPanel) setPanelOpen(false);
        if (dismissedPanel || wokeFromIdle) suppressDblClickUntil = Date.now() + 450;
      } else if (pointers.size === 2) {
        multiTouch = true;
        moved = true;
        const p = getPinch();
        pinchDist = Math.max(p.dist, 1);
        pinchMidX = p.midX;
        pinchMidY = p.midY;
      }
    });

    this.canvas.addEventListener("pointermove", (e) => {
      const prev = pointers.get(e.pointerId);
      if (!prev) return;
      const dx = e.clientX - prev.x;
      const dy = e.clientY - prev.y;
      prev.x = e.clientX;
      prev.y = e.clientY;

      if (pointers.size === 2) {
        const p = getPinch();
        this.setAutoCamera(false, true);
        this.setFollowInspected(false);
        // Zoom anchored at the pinch midpoint so the world point stays under the fingers
        const worldBefore = this.screenToWorld(pinchMidX, pinchMidY);
        const factor = p.dist / Math.max(pinchDist, 1);
        const newZoom = Math.min(Math.max(this.camera.zoom * factor, 0.55), 8.0);
        this.camera.zoom = newZoom;
        this.cameraTarget.zoom = newZoom;
        const { x: scaleX, y: scaleY, rect } = this.getAspectScale();
        const nx = (p.midX - rect.left) / Math.max(rect.width, 1);
        const ny = (p.midY - rect.top) / Math.max(rect.height, 1);
        const ndcX = nx * 2 - 1;
        const ndcY = 1 - ny * 2;
        const half = WORLD_SIZE * 0.5;
        this.camera.x = ndcX / (newZoom * scaleX) - worldBefore.worldX / half;
        this.camera.y = ndcY / (newZoom * scaleY) + worldBefore.worldY / half;
        this.cameraTarget.x = this.camera.x;
        this.cameraTarget.y = this.camera.y;
        pinchDist = Math.max(p.dist, 1);
        pinchMidX = p.midX;
        pinchMidY = p.midY;
        return;
      }

      if (!moved && Math.hypot(e.clientX - downX, e.clientY - downY) > 6) {
        moved = true;
        cancelPendingFeed();
        this.setAutoCamera(false, true);
        this.setFollowInspected(false);
      }
      if (moved) panByPixels(dx, dy);
    });

    const endPointer = (e) => {
      if (e.pointerType === "mouse" && e.button !== 0) return;
      const had = pointers.delete(e.pointerId);
      if (!had || pointers.size > 0) return;
      if (e.type === "pointercancel" || moved || multiTouch || dismissedPanel || wokeFromIdle || !this.simulation) {
        return;
      }

      const { worldX, worldY } = this.screenToWorld(e.clientX, e.clientY);
      const pan = Math.max(-1, Math.min(1, worldX / (WORLD_SIZE * 0.5)));

      if (e.shiftKey) {
        cancelPendingFeed();
        this.simulation.bloom_at(worldX, worldY, 8);
        this.audio?.bloomChime(pan);
        this.showToast("Seeded protocell cluster");
        this.refreshHud(true);
        return;
      }

      // Click directly on a live organism → open Microscope Specimen Inspector!
      const pickRadius = Math.max(18, 34 / Math.max(this.camera.zoom, 0.6));
      if (this.simulation.inspect_at(worldX, worldY, pickRadius)) {
        cancelPendingFeed();
        suppressDblClickUntil = Date.now() + 450;
        if (window.innerWidth < SIDE_BY_SIDE_MIN_WIDTH) this.hud.setFossilsOpen(false);
        if (window.innerWidth < MOBILE_DRAWER_MAX_WIDTH) setPanelOpen(false);
        this.refreshHud(true);
        this.revealUi();
        return;
      }

      // If an inspector was open and user clicks empty water, clear selection gently;
      // otherwise drop organic nutrient droplets into the water (deferred on mouse so
      // a double-click bloom doesn't double-feed first).
      if (this.hud.isInspectorOpen()) {
        cancelPendingFeed();
        this.clearInspection({ restoreFocus: false });
      } else if (e.pointerType === "touch") {
        this.simulation.drop_food(worldX, worldY);
        this.audio?.feedChime(pan);
      } else {
        cancelPendingFeed();
        this.pendingFeedTimer = setTimeout(() => {
          this.pendingFeedTimer = null;
          if (!this.simulation) return;
          this.simulation.drop_food(worldX, worldY);
          this.audio?.feedChime(pan);
        }, 220);
      }
    };

    this.canvas.addEventListener("pointerup", endPointer);
    this.canvas.addEventListener("pointercancel", endPointer);
    this.canvas.addEventListener("dblclick", (e) => {
      cancelPendingFeed();
      if (e.button !== 0 || !this.simulation || Date.now() < suppressDblClickUntil) return;
      const { worldX, worldY } = this.screenToWorld(e.clientX, e.clientY);
      const pan = Math.max(-1, Math.min(1, worldX / (WORLD_SIZE * 0.5)));
      this.simulation.bloom_at(worldX, worldY, 8);
      this.audio?.bloomChime(pan);
      this.showToast("Seeded protocell cluster");
      this.refreshHud(true);
    });
  }

  // -------------------------------------------------------------------------
  // Actions: Burst-Evolve (+25 Gen), Ancestors, Warp, Habitats
  // -------------------------------------------------------------------------
  startBurstEvolve(deltaGen = 25) {
    if (!this.simulation || this.burstActive) return;
    if (this.paused) this.togglePause();
    const cur = this.simulation.get_max_generation();
    this.burstTargetGen = cur + deltaGen;
    this.burstTicksLeft = 3600;
    this.burstActive = true;
    const btn = document.getElementById("burst-evolve-btn");
    if (btn) {
      btn.classList.add("busy");
      btn.textContent = "Evolving…";
    }
    this.audio?.burstChime();
    this.revealUi();
  }

  finishBurstEvolve() {
    this.burstActive = false;
    this.burstTicksLeft = 0;
    const btn = document.getElementById("burst-evolve-btn");
    if (btn) {
      btn.classList.remove("busy");
      btn.textContent = "+25 Gen";
    }
    const gen = this.simulation ? this.simulation.get_max_generation() : 0;
    this.showToast(`Reached Gen ${gen}`);
    this.refreshHud(true);
    this.scheduleUiHide();
  }

  dropAncestors() {
    if (!this.simulation) return;
    const added = this.simulation.reintroduce_ancestors(14);
    this.audio?.ancestorChime();
    this.showToast(`Dropped ${added} Gen-0 ancestors (gold ring)`);
    this.refreshHud(true);
  }

  setWarp(mult) {
    this.warp = Math.max(1, Math.min(8, mult));
    document.querySelectorAll('#warp-toolbar button[data-warp]').forEach((b) => {
      b.setAttribute("aria-pressed", String(Number(b.dataset.warp) === this.warp));
    });
    this.showToast(this.warp === 1 ? "Real-time 1×" : `Evolution warp ${this.warp}×`);
  }

  switchHabitat(key) {
    const spec = HABITATS[key] || HABITATS.tidal;
    this.habitatKey = key;
    this.habitatMode = spec.habitat;
    this.seed = spec.randomSeed
      ? Math.floor(Math.random() * 1_000_000_000) + 1
      : spec.seed;
    this.syncUrlParams();
    this.resetWorld();
    this.showToast(spec.label);
  }

  newRandomSeed() {
    this.seed = Math.floor(Math.random() * 1_000_000_000) + 1;
    const select = document.getElementById("scenario-select");
    if (select) select.value = "random";
    this.habitatKey = "random";
    this.syncUrlParams();
    this.resetWorld();
    this.showToast(`New seed · ${this.seed}`);
  }

  resetWorld() {
    this.burstActive = false;
    this.burstTicksLeft = 0;
    this.burstTargetGen = 0;
    const burstBtn = document.getElementById("burst-evolve-btn");
    if (burstBtn) {
      burstBtn.classList.remove("busy");
      burstBtn.textContent = "+25 Gen";
    }
    this.followInspected = false;
    this.pointerOverChrome = false;
    this.hud.setFollowState(false);
    this.hud.reset?.();
    this.audio?.reset?.();
    this.audio?.setInspectedPulse?.(false);
    this.createSimulation();
    this.applyHabitatSettings(this.habitatKey);
    this.renderer?.set_habitat_mode(this.habitatMode);
    this.renderer?.reset_trails();
    this.camera = { zoom: DEFAULT_ZOOM, x: 0, y: 0 };
    this.cameraTarget = { zoom: DEFAULT_ZOOM, x: 0, y: 0 };
    this.refreshHud(true);
  }

  applyHabitatSettings(key) {
    const spec = HABITATS[key] || HABITATS.tidal;
    for (const s of PARAM_SLIDERS) {
      const val = spec.params[s.key] ?? 1.0;
      const el = document.getElementById(s.id);
      const label = document.getElementById(s.valId);
      if (el) el.value = String(val);
      if (label) label.textContent = val.toFixed(s.decimals);
      this.simulation?.update_param(s.param, val);
    }
    if (spec.visual) {
      Object.assign(this.visual, spec.visual);
      for (const s of VISUAL_SLIDERS) {
        const el = document.getElementById(s.id);
        const label = document.getElementById(s.valId);
        const val = this.visual[s.key];
        if (el) el.value = String(val);
        if (label) label.textContent = val.toFixed(s.decimals);
      }
      this.applyVisualParams();
    }
  }

  applyVisualParams() {
    this.renderer?.set_visual_params(
      this.visual.glow,
      this.visual.trails,
      this.visual.brightness,
      this.visual.size
    );
  }

  togglePause() {
    this.paused = !this.paused;
    const btn = document.getElementById("pause");
    if (btn) {
      btn.setAttribute("aria-pressed", String(this.paused));
      btn.classList.toggle("active", this.paused);
    }
    this.showToast(this.paused ? "Paused" : "Resumed");
  }

  selectClade(cid) {
    if (!this.simulation) return;
    this.simulation.set_highlighted_clade(cid);
    this.refreshHud(true);
  }

  clearInspection({ restoreFocus = true } = {}) {
    if (!this.simulation) return;
    this.hud?.suppressNextDeathNotice?.();
    this.simulation.clear_inspection();
    this.setFollowInspected(false);
    this.pointerOverChrome = false;
    this.audio?.setInspectedPulse?.(false);
    if (restoreFocus) {
      this.restoreFocusIfInside(document.getElementById("inspector-card"));
    }
    this.refreshHud(true);
    this.scheduleUiHide();
  }

  restoreFocusIfInside(container) {
    if (!container || !container.contains(document.activeElement)) return;
    const target = this.lastFocusBeforeOverlay;
    if (target && target.isConnected && !target.closest("[hidden]")) {
      target.focus({ preventScroll: true });
      return;
    }
    const fallback = document.getElementById("dock-status-btn");
    if (fallback && !fallback.closest("[hidden]")) {
      fallback.focus({ preventScroll: true });
    }
  }

  toggleFollowInspected() {
    this.setFollowInspected(!this.followInspected);
  }

  setFollowInspected(on) {
    this.followInspected = Boolean(on);
    if (this.followInspected) {
      this.setAutoCamera(false, true);
      if (this.cameraTarget.zoom < 2.2) this.cameraTarget.zoom = 2.45;
    }
    this.hud.setFollowState(this.followInspected);
  }

  setAutoCamera(on, silent = false) {
    const changed = this.autoCamera !== on;
    this.autoCamera = on;
    if (on) this.setFollowInspected(false);
    const toggle = document.getElementById("autopilot-toggle");
    if (toggle && toggle.checked !== on) toggle.checked = on;
    if (on) this.advanceAutoCamera(performance.now());
    if (!silent && changed) {
      this.showToast(on ? "Autopilot microscope on" : "Autopilot off");
    }
  }

  advanceAutoCamera(now) {
    if (!this.simulation) return;
    const f = this.simulation.get_hotspot_focus(this.autoCameraIndex++);
    const half = WORLD_SIZE * 0.5;
    const r = Math.max(f[2], 1);
    this.cameraTarget.zoom = Math.min(Math.max((0.72 * half) / r, 1.5), 3.4);
    this.cameraTarget.x = -f[0] / half;
    this.cameraTarget.y = f[1] / half;
    this.nextAutoCutTime = now + 8000;
  }

  frameHabitat() {
    this.setAutoCamera(false, true);
    this.setFollowInspected(false);
    this.cameraTarget = { zoom: DEFAULT_ZOOM, x: 0, y: 0 };
  }

  // -------------------------------------------------------------------------
  // Audio Unlock & Controls (starts honestly muted; no 6s IR instantiated
  // until the user explicitly enables sound)
  // -------------------------------------------------------------------------
  armAudioAutostart() {
    if (this.audioUnlockCleanup) return;
    const retryResume = async (e) => {
      if (e.type === "keydown" && (e.repeat || NON_UNLOCKING_KEYS.has(e.key))) return;
      if (!this.soundOn || !this.audio) return;
      try {
        await this.audio.setEnabled(true);
        if (this.audio.ctx?.state === "running") {
          this.audioUnlockCleanup?.();
        }
      } catch {}
    };
    window.addEventListener("pointerdown", retryResume, { passive: true });
    window.addEventListener("keydown", retryResume, { passive: true });
    this.audioUnlockCleanup = () => {
      window.removeEventListener("pointerdown", retryResume);
      window.removeEventListener("keydown", retryResume);
      this.audioUnlockCleanup = null;
    };
  }

  async toggleSound() {
    const btn = document.getElementById("dock-sound-btn");
    const wantOn = !this.soundOn;
    if (!wantOn) {
      this.soundOn = false;
      this.audio?.setInspectedPulse?.(false);
      if (this.audio) {
        try {
          await this.audio.setEnabled(false);
        } catch {}
      }
      btn?.setAttribute("aria-pressed", "false");
      this.showToast("Sound muted");
      return;
    }

    try {
      if (!this.audio) {
        this.audio = new AudioEngine();
        this.audio.setVolume(this.volume);
        this.audioStarted = true;
      }
      await this.audio.setEnabled(true);
      if (this.audio.ctx && this.audio.ctx.state !== "running") {
        this.soundOn = false;
        btn?.setAttribute("aria-pressed", "false");
        this.showToast("Sound blocked by browser — tap again");
        return;
      }
      this.soundOn = true;
      btn?.setAttribute("aria-pressed", "true");
      this.audioUnlockCleanup?.();
      this.showToast("Sound on");
    } catch {
      this.soundOn = false;
      btn?.setAttribute("aria-pressed", "false");
      this.showToast("Audio unavailable");
    }
  }

  setVolume(level) {
    this.volume = Math.min(Math.max(level, 0), 1);
    const slider = document.getElementById("volume-slider");
    const val = document.getElementById("volume-value");
    if (slider) slider.value = String(Math.round(this.volume * 100));
    if (val) val.textContent = `${Math.round(this.volume * 100)}%`;
    this.audio?.setVolume(this.volume);
  }

  // -------------------------------------------------------------------------
  // Main Render & Simulation Loop
  // -------------------------------------------------------------------------
  renderCurrentFrame(now, interp = 1.0) {
    if (!this.simulation || !this.renderer) return;
    const shocks = this.simulation.get_shock_state();
    this.renderer.set_shock_visuals(
      shocks[0] > 0 ? Math.min(1, shocks[0] / 40) : 0,
      shocks[1] > 0 ? Math.min(1, shocks[1] / 40) : 0
    );
    this.simulation.sync_render_buffers();
    const elapsed = (now - this.startTime) / 1000;
    this.renderer.render(
      this.simulation.cell_buffer_ptr(),
      this.simulation.cell_count(),
      this.simulation.bond_buffer_ptr(),
      this.simulation.bond_count(),
      this.simulation.rock_buffer_ptr(),
      this.simulation.rock_count(),
      this.simulation.nutrient_buffer_ptr(),
      this.simulation.nutrient_count(),
      this.simulation.effect_buffer_ptr(),
      this.simulation.effect_count(),
      WORLD_SIZE,
      interp,
      this.camera.zoom,
      this.camera.x,
      this.camera.y,
      elapsed
    );
  }

  startRenderLoop() {
    this.lastFrameTime = performance.now();
    const tick = (now) => {
      if (this.fatalError) return;
      this.renderLoopId = requestAnimationFrame(tick);
      if (!this.simulation || !this.renderer) return;

      try {
        const dt = Math.min((now - this.lastFrameTime) / 1000, 0.1);
        this.lastFrameTime = now;

        if (!this.paused) {
          if (this.burstActive) {
            // Hyper-lapse burst: 90 ticks per frame (~0.5 s for +25 generations!)
            const chunk = Math.min(90, this.burstTicksLeft);
            this.simulation.step_many(chunk);
            this.burstTicksLeft -= chunk;
            if (
              this.simulation.get_max_generation() >= this.burstTargetGen ||
              this.burstTicksLeft <= 0
            ) {
              this.finishBurstEvolve();
            }
          } else {
            const stepDt = 1 / (this.baseTPS * this.warp);
            this.simAccumulator = Math.min(this.simAccumulator + dt, stepDt * 8);
            let steps = 0;
            while (this.simAccumulator >= stepDt && steps < 8) {
              this.simAccumulator -= stepDt;
              steps++;
            }
            if (steps > 0) this.simulation.step_many(steps);
          }
        }

        this.updateCamera(now);

        const interp = this.paused || this.burstActive ? 1.0 : Math.min(1, this.simAccumulator * this.baseTPS * this.warp);
        this.renderCurrentFrame(now, interp);

        if (now - this.lastHudUpdate >= (this.hud.isInspectorOpen() || this.burstActive ? 90 : 280)) {
          this.lastHudUpdate = now;
          this.refreshHud(false);
        }

        if (this.audio && this.soundOn && now - this.lastAudioUpdate >= 160) {
          this.lastAudioUpdate = now;
          this.audio.update(this.simulation.audio_features(), {
            zoom: this.camera.zoom,
            paused: this.paused,
            rateScale: this.burstActive ? 3.0 : this.warp,
            cameraX: this.camera.x,
            halfWorld: WORLD_SIZE * 0.5,
          });
        }
      } catch (error) {
        this.fatalError = true;
        if (this.renderLoopId !== null) {
          cancelAnimationFrame(this.renderLoopId);
          this.renderLoopId = null;
        }
        this.audio?.setSuspended?.(true);
        console.error("Fatal simulation error:", error);
        const message =
          error instanceof Error
            ? error.message
            : error instanceof Uint8Array
              ? new TextDecoder().decode(error)
              : String(error);
        this.showUnsupportedNotice({
          title: "Simulation halted",
          body: "An unexpected runtime error stopped the simulation loop.",
          hint: "Try reloading the page or restarting your browser graphics context.",
          detail: message,
        });
      }
    };
    this.renderLoopId = requestAnimationFrame(tick);
  }

  refreshHud(force) {
    if (!this.simulation || !this.hud) return;
    if (!force && document.body.classList.contains("ui-idle") && !this.hud.isInspectorOpen()) {
      return;
    }
    let payload = null;
    try {
      const raw = this.simulation.get_evolution_json();
      if (raw) payload = JSON.parse(raw);
    } catch {}
    let inspected = null;
    try {
      const raw = this.simulation.get_inspected_json();
      if (raw) inspected = JSON.parse(raw);
    } catch {}
    this.hud.update({
      payload,
      highlightedClade: this.simulation.get_highlighted_clade(),
      inspected,
    });
    if (this.audio) {
      if (this.soundOn && inspected && inspected.alive) {
        const outs = inspected.brain?.outputs || [];
        const activity =
          outs.length > 0
            ? Math.min(1, outs.reduce((acc, v) => acc + Math.abs(v || 0), 0) / outs.length)
            : 0.25;
        const pos = this.simulation.get_selected_position();
        const pan =
          pos && pos.length === 2
            ? Math.max(-1, Math.min(1, pos[0] / (WORLD_SIZE * 0.5)))
            : 0;
        this.audio.setInspectedPulse?.(true, {
          activity,
          pan,
          hue: inspected.hue ?? 0.5,
        });
      } else {
        this.audio.setInspectedPulse?.(false);
      }
    }
  }

  updateCamera(now) {
    if (this.followInspected && this.simulation) {
      const pos = this.simulation.get_selected_position();
      if (pos && pos.length === 2) {
        const half = WORLD_SIZE * 0.5;
        this.cameraTarget.x = -pos[0] / half;
        this.cameraTarget.y = pos[1] / half;
      } else {
        this.setFollowInspected(false);
      }
    } else if (this.autoCamera && now >= this.nextAutoCutTime) {
      this.advanceAutoCamera(now);
    }
    const reduced = Boolean(this.reducedMotionQuery?.matches);
    const k = reduced ? 1 : this.followInspected ? 0.14 : this.autoCamera ? 0.025 : 0.12;
    this.camera.zoom += (this.cameraTarget.zoom - this.camera.zoom) * k;
    this.camera.x += (this.cameraTarget.x - this.camera.x) * k;
    this.camera.y += (this.cameraTarget.y - this.camera.y) * k;
  }

  getAspectScale() {
    const rect = this.canvas.getBoundingClientRect();
    const aspect = rect.width / Math.max(rect.height, 1);
    return {
      x: Math.min(1, 1 / aspect),
      y: Math.min(1, aspect),
      rect,
    };
  }

  screenToWorld(clientX, clientY) {
    const { x: scaleX, y: scaleY, rect } = this.getAspectScale();
    const nx = (clientX - rect.left) / rect.width;
    const ny = (clientY - rect.top) / rect.height;
    const ndcX = nx * 2 - 1;
    const ndcY = 1 - ny * 2;
    const half = WORLD_SIZE * 0.5;
    const z = this.camera.zoom;
    return {
      worldX: (ndcX / (z * scaleX) - this.camera.x) * half,
      worldY: -(ndcY / (z * scaleY) - this.camera.y) * half,
    };
  }

  showToast(text) {
    const el = document.getElementById("status-toast");
    if (!el || el.hidden) return;
    el.textContent = text;
    el.classList.add("is-visible");
    clearTimeout(this.toastTimer);
    this.toastTimer = setTimeout(() => {
      el.classList.remove("is-visible");
    }, 2200);
  }

  async shareSeed() {
    this.syncUrlParams();
    try {
      await navigator.clipboard.writeText(window.location.href);
      this.showToast("Seed URL copied");
    } catch {
      this.showToast(`Seed ${this.seed}`);
    }
  }

  savePoster() {
    if (!this.canvas) return;
    try {
      this.renderCurrentFrame(performance.now(), 1.0);
      const link = document.createElement("a");
      link.download = `evo-${this.habitatKey}-${this.seed}.png`;
      link.href = this.canvas.toDataURL("image/png");
      link.click();
      this.showToast("Saved microscopy poster");
    } catch {
      this.showToast("Poster export unavailable");
    }
  }

  async acquireWakeLock(toggle) {
    try {
      const lock = await navigator.wakeLock.request("screen");
      this.wakeLock = lock;
      lock.addEventListener("release", () => {
        if (this.wakeLock === lock) this.wakeLock = null;
        if (!document.hidden && toggle) toggle.checked = false;
      });
    } catch {
      this.wakeLock = null;
      if (toggle) toggle.checked = false;
    }
  }

  syncWakeLockOnVisible() {
    const toggle = document.getElementById("keep-awake");
    if (!("wakeLock" in navigator) || !toggle || !toggle.checked) return;
    if (!this.wakeLock) {
      this.acquireWakeLock(toggle);
    }
  }

  setupWakeLock() {
    const row = document.getElementById("wake-row");
    const toggle = document.getElementById("keep-awake");
    if (!("wakeLock" in navigator) || !row || !toggle) return;
    row.hidden = false;
    toggle.addEventListener("change", async () => {
      if (toggle.checked) {
        await this.acquireWakeLock(toggle);
      } else {
        await this.wakeLock?.release().catch(() => {});
        this.wakeLock = null;
      }
    });
  }

  showUnsupportedNotice({ title, body, hint, detail }) {
    if (this.renderLoopId !== null) {
      cancelAnimationFrame(this.renderLoopId);
      this.renderLoopId = null;
    }
    const loading = document.getElementById("loading");
    if (loading) loading.hidden = true;
    const popover = document.getElementById("shortcuts-popover");
    if (popover) {
      if (popover.matches?.(":popover-open")) {
        try {
          popover.hidePopover?.();
        } catch {}
      }
      popover.hidden = true;
      popover.inert = true;
    }
    for (const id of ["controls", "dock", "fossil-drawer", "inspector-card", "status-toast"]) {
      const el = document.getElementById(id);
      if (!el) continue;
      if (id === "status-toast") el.classList.remove("is-visible");
      el.hidden = true;
      el.inert = true;
    }
    const notice = document.getElementById("status-notice");
    if (!notice) return;
    document.getElementById("status-notice-title").textContent = title;
    document.getElementById("status-notice-body").textContent = body;
    document.getElementById("status-notice-hint").textContent = hint || "";
    const detailEl = document.getElementById("status-notice-detail");
    if (detailEl) {
      detailEl.textContent = detail || "";
      detailEl.hidden = !detail;
    }
    notice.hidden = false;
    document.getElementById("status-retry")?.addEventListener("click", () => location.reload(), { once: true });
  }
}

if ("serviceWorker" in navigator) {
  window.addEventListener("load", () => {
    navigator.serviceWorker.register("/sw.js").catch(() => {});
  });
}

const app = new EvoApp();
app.init();
