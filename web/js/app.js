import init, {
  initThreadPool,
  WebSimulation,
  WebGpuRenderer,
  init_panic_hook,
  SimParam,
} from "../pkg/evo.js?v=dev";
import { AudioEngine } from "./audio.js?v=dev";
import { EvolutionHud } from "./hud.js?v=dev";

const CONFIG_JSON = "";
const DEFAULT_SEED = 12345;
const DEFAULT_VOLUME = 0.48;
const DEFAULT_ZOOM = 1.28;

// Curated starting worlds: `reef` uses Rust's canonical `browser_default`,
// `split` launches the two-biome allopatric speciation lab from one ancestor,
// and `hunt` runs the hydrothermal-vent arms race.
const SCENARIOS = {
  reef: {
    label: "Reef Bloom",
    seed: DEFAULT_SEED,
    biome: 0,
    tempo: 30,
    params: {},
    visual: { glow: 0.40, trails: 0.87, brightness: 0.92, size: 0.62 },
  },
  split: {
    label: "Split Reef · Speciation Lab",
    seed: 202607,
    biome: 1,
    tempo: 30,
    params: {
      "ambient-energy": 1.55,
      "death-chance": 0.015,
    },
    visual: { glow: 0.40, trails: 0.86, brightness: 0.94, size: 0.62 },
  },
  hunt: {
    label: "Abyssal Vents",
    seed: 42071,
    biome: 2,
    tempo: 36,
    params: {
      "predation-reach": 12,
      "particle-force": 0.25,
      "ambient-energy": 1.65,
      "energy-cost": 0.14,
    },
    visual: { glow: 0.44, trails: 0.88, brightness: 0.95, size: 0.64 },
  },
  drift: {
    label: "Plankton Drift",
    seed: 7331,
    biome: 0,
    tempo: 20,
    params: {
      "predation-reach": 4,
      "particle-force": 0.10,
      "particle-friction": 0.97,
      "ambient-energy": 1.55,
      "food-regrow": 0.048,
    },
    visual: { glow: 0.45, trails: 0.90, brightness: 0.92, size: 0.66 },
  },
  clash: {
    label: "Speciation Clash",
    seed: 88888,
    biome: 0,
    tempo: 34,
    params: {
      "particle-force": 0.45,
      "predation-reach": 10,
      "repro-threshold": 0.45,
      "edge-repulsion": 0.40,
    },
    visual: { glow: 0.42, trails: 0.87, brightness: 0.94, size: 0.62 },
  },
  random: {
    label: "Random Universe",
    randomSeed: true,
    biome: 0,
    tempo: 30,
    params: {},
    visual: { glow: 0.40, trails: 0.87, brightness: 0.92, size: 0.62 },
  },
};

const SLIDERS = [
  { id: "edge-repulsion", valueId: "pressure-value", param: SimParam.EdgeRepulsion, decimals: 2 },
  { id: "death-chance", valueId: "death-value", param: SimParam.DeathChance, decimals: 3 },
  { id: "repro-threshold", valueId: "repro-value", param: SimParam.ReproThreshold, decimals: 2 },
  { id: "energy-cost", valueId: "energy-value", param: SimParam.EnergyCost, decimals: 2 },
  { id: "particle-force", valueId: "pforce-value", param: SimParam.ParticleForce, decimals: 2 },
  { id: "particle-friction", valueId: "pfriction-value", param: SimParam.ParticleFriction, decimals: 2 },
  { id: "ambient-energy", valueId: "food-value", param: SimParam.Food, decimals: 2 },
  { id: "predation-reach", valueId: "predation-value", param: SimParam.Predation, decimals: 0 },
  { id: "food-regrow", valueId: "food-regrow-value", param: SimParam.FoodRegrow, decimals: 3 },
  { id: "food-graze", valueId: "food-graze-value", param: SimParam.FoodGraze, decimals: 3 },
  { id: "food-floor", valueId: "food-floor-value", param: SimParam.FoodFloor, decimals: 2 },
];

const VISUAL_SLIDERS = [
  { id: "glow", valueId: "glow-value", key: "glow", decimals: 2 },
  { id: "trails", valueId: "trails-value", key: "trails", decimals: 3 },
  { id: "brightness", valueId: "brightness-value", key: "brightness", decimals: 2 },
  { id: "creature-size", valueId: "size-value", key: "size", decimals: 2 },
];

const COLOR_MODES = ["Lineage", "Diet", "Speed", "Armor & Sense", "Health"];
const SHOCK_LABELS = ["Famine drought", "Apex predator wave", "Mutagen pulse", "Nutrient bloom"];

// Install roving-tabindex fallback ONLY when native `focusgroup` is unavailable.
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
    const rtl = getComputedStyle(bar).direction === "rtl";
    let next = -1;
    if (e.key === "ArrowRight") next = (idx + (rtl ? -1 : 1) + items.length) % items.length;
    else if (e.key === "ArrowLeft") next = (idx + (rtl ? 1 : -1) + items.length) % items.length;
    else if (e.key === "Home") next = 0;
    else if (e.key === "End") next = items.length - 1;
    if (next >= 0) {
      e.preventDefault();
      items[next].focus();
    }
  });
}

class EvolutionApp {
  constructor() {
    this.simulation = null;
    this.renderer = null;
    this.canvas = null;
    this.animationId = null;

    this.lastRenderedStep = -1;
    this.entityPtr = 0;
    this.entityCount = 0;
    this.foodPtr = 0;
    this.foodCount = 0;
    this.effectPtr = 0;
    this.effectCount = 0;

    // Base simulation rate (ticks/sec) × warp multiplier (1, 2, 4, 8).
    this.targetFPS = 30;
    this.warpFactor = 1;
    this.simAccumulatorMs = 0;
    this.paused = false;
    this.visualTime = 0;
    this.lastFrameTime = 0;

    this.visual = { glow: 0.40, trails: 0.87, brightness: 0.92, size: 0.62 };
    this.colorMode = 0;

    this.audio = null;
    this.audioEnabled = true;
    this.volume = DEFAULT_VOLUME;
    this.lastAudioTime = 0;
    this.lastHudTime = 0;

    const initial = this.resolveInitialWorld();
    this.scenarioKey = initial.scenarioKey;
    this.seed = initial.seed;
    this.biomeMode = SCENARIOS[this.scenarioKey]?.biome ?? 0;

    this.sliderDefaults = new Map();
    this.toastTimer = null;
    this.loadingDismissed = false;
    this.wakeLock = null;
    this.keepAwake = false;

    this.autoCamera = false;
    this.autoCameraIndex = 0;
    this.nextAutoCutTime = 0;
    this.followInspected = false;

    this.camera = { zoom: DEFAULT_ZOOM, x: 0.0, y: 0.0 };
    this.cameraTarget = { zoom: DEFAULT_ZOOM, x: 0.0, y: 0.0 };

    this.hud = new EvolutionHud({
      onSelectClade: (cladeId) => this.selectClade(cladeId),
      onClearInspect: () => this.clearInspection(),
      onToggleFollow: () => this.toggleFollowInspected(),
    });

    this.init();
  }

  async init() {
    try {
      if (!window.SharedArrayBuffer) {
        this.showUnsupportedNotice({
          title: "Cross-origin isolation required",
          body: "Evo uses multi-threaded WebAssembly (SharedArrayBuffer), which requires Cross-Origin Isolation headers.",
          hint: "Start local development with `npm run dev` (Wrangler) so COOP/COEP headers are served.",
        });
        return;
      }

      if (!navigator.gpu) {
        this.showUnsupportedNotice({
          title: "WebGPU required",
          body: "Evo renders on the GPU using WebGPU, which isn’t available in this browser or graphics context.",
          hint: "Open this page in a recent Chrome, Edge, Safari, or WebGPU-enabled Firefox browser with hardware acceleration enabled.",
        });
        return;
      }

      await init();
      init_panic_hook();
      await initThreadPool(navigator.hardwareConcurrency);

      this.canvas = document.getElementById("simulation-canvas");
      this.createSimulation();

      console.log("Initializing WebGPU renderer...");
      this.renderer = await WebGpuRenderer.create(this.canvas);
      console.log("WebGPU renderer initialized successfully!");

      this.setupEventListeners();
      this.applyScenarioOverrides(this.scenarioKey);
      this.applyVisualParams();
      this.renderer.set_biome_mode(this.biomeMode);
      this.armAudioAutostart();
      this.refreshHud(true);
      this.startRenderLoop();
      document.body.dataset.evoReady = "1";
    } catch (error) {
      console.error("Failed to initialize:", error);
      const message =
        error instanceof Error
          ? error.message
          : error instanceof Uint8Array
            ? new TextDecoder().decode(error)
            : String(error);
      const isWebGpuError = /adapter|device|surface|webgpu|gpu/i.test(message);
      this.showUnsupportedNotice({
        title: isWebGpuError ? "WebGPU required" : "Unable to start simulation",
        body: isWebGpuError
          ? "Evo couldn’t acquire a WebGPU graphics device in this browser or graphics context."
          : "An unexpected error prevented the simulation from starting.",
        hint: "Ensure WebGPU and hardware acceleration are enabled, or try a recent Chrome, Edge, or Safari browser.",
        detail: message,
      });
    }
  }

  setupEventListeners() {
    const panelControls = this.setupPanelControls();
    this.setupSliders();
    this.setupActionButtons();
    this.setupWarpToolbar();
    this.setupDrawerTools();
    this.setupKeyboardShortcuts(panelControls);
    this.setupCanvasCamera(panelControls);
  }

  setupWarpToolbar() {
    const bar = document.getElementById("warp-toolbar");
    if (!bar) return;
    installToolbarKeyboardFallback(bar);
    bar.querySelectorAll(".warp-btn").forEach((btn) => {
      btn.addEventListener("click", () => {
        const w = Number.parseInt(btn.dataset.warp || "1", 10);
        this.setWarp(w);
      });
    });
  }

  setWarp(factor) {
    const allowed = [1, 2, 4, 8];
    const next = allowed.includes(factor) ? factor : 1;
    this.warpFactor = next;
    document.querySelectorAll("#warp-toolbar .warp-btn").forEach((btn) => {
      const w = Number.parseInt(btn.dataset.warp || "1", 10);
      btn.setAttribute("aria-pressed", String(w === next));
    });
    this.showToast(next === 1 ? "Speed 1×" : `Evolution warp ${next}×`);
  }

  setupPanelControls() {
    const panel = document.getElementById("controls");
    const handle = document.getElementById("controls-toggle");
    let hideTimer = null;

    const isOpen = () => !panel.classList.contains("collapsed");
    const scheduleHide = () => {
      clearTimeout(hideTimer);
      if (!isOpen()) {
        hideTimer = setTimeout(() => {
          if (!isOpen()) panel.classList.add("chrome-hidden");
        }, 3200);
      }
    };
    const revealChrome = () => {
      panel.classList.remove("chrome-hidden");
      scheduleHide();
    };

    const setCollapsed = (collapsed) => {
      panel.classList.toggle("collapsed", collapsed);
      handle.setAttribute("aria-expanded", String(!collapsed));
      handle.title = collapsed ? "Show controls (drag to move)" : "Hide controls (drag to move)";
      if (collapsed) {
        scheduleHide();
      } else {
        clearTimeout(hideTimer);
        panel.classList.remove("chrome-hidden");
      }
    };
    const moveTo = (left, top) => {
      panel.style.left = left + "px";
      panel.style.top = top + "px";
      panel.style.right = "auto";
      panel.style.bottom = "auto";
      panel.style.transform = "none";
    };
    const clampIntoView = () => {
      if (!panel.style.left) return;
      const r = panel.getBoundingClientRect();
      moveTo(
        Math.max(4, Math.min(parseFloat(panel.style.left), window.innerWidth - r.width - 4)),
        Math.max(4, Math.min(parseFloat(panel.style.top), window.innerHeight - r.height - 4))
      );
    };
    const toggle = () => {
      setCollapsed(!panel.classList.contains("collapsed"));
      clampIntoView();
    };
    const collapse = () => setCollapsed(true);

    window.addEventListener("pointermove", revealChrome, { passive: true });
    window.addEventListener("pointerdown", revealChrome, { passive: true });
    window.addEventListener("keydown", revealChrome, { passive: true });
    panel.addEventListener("focusin", revealChrome);
    scheduleHide();

    document.addEventListener("pointerdown", (e) => {
      if (isOpen() && !panel.contains(e.target)) {
        collapse();
      }
    });

    try {
      const saved = JSON.parse(localStorage.getItem("evo-panel-pos-v2") || "null");
      if (saved && Number.isFinite(saved.left) && Number.isFinite(saved.top)) {
        moveTo(saved.left, saved.top);
        clampIntoView();
      }
    } catch {}

    let startX, startY, baseLeft, baseTop, dragging = false, moved = false;
    handle.addEventListener("pointerdown", (e) => {
      dragging = true;
      moved = false;
      const r = panel.getBoundingClientRect();
      baseLeft = r.left;
      baseTop = r.top;
      startX = e.clientX;
      startY = e.clientY;
      handle.setPointerCapture(e.pointerId);
    });
    handle.addEventListener("pointermove", (e) => {
      if (!dragging) return;
      const dx = e.clientX - startX;
      const dy = e.clientY - startY;
      if (!moved && Math.hypot(dx, dy) > 4) moved = true;
      if (!moved) return;
      moveTo(baseLeft + dx, baseTop + dy);
      clampIntoView();
    });
    const endDrag = (e) => {
      if (!dragging) return;
      dragging = false;
      try {
        handle.releasePointerCapture(e.pointerId);
      } catch {}
      if (moved) {
        try {
          localStorage.setItem(
            "evo-panel-pos-v2",
            JSON.stringify({
              left: parseFloat(panel.style.left),
              top: parseFloat(panel.style.top),
            })
          );
        } catch {}
      }
    };
    handle.addEventListener("pointerup", endDrag);
    handle.addEventListener("pointercancel", endDrag);
    handle.addEventListener("click", () => {
      if (moved) {
        moved = false;
        return;
      }
      toggle();
    });

    return { toggle, collapse, isOpen };
  }

  setupActionButtons() {
    const scenarioSelect = document.getElementById("scenario-select");
    if (scenarioSelect) {
      scenarioSelect.value = this.scenarioKey;
      scenarioSelect.addEventListener("change", (e) => {
        this.selectScenario(e.target.value);
      });
    }

    document.getElementById("reset").addEventListener("click", () => {
      this.reset();
      this.showToast("Restarted world");
    });

    const pauseBtn = document.getElementById("pause");
    if (pauseBtn) {
      pauseBtn.addEventListener("click", () => this.togglePause());
    }

    document.getElementById("cull").addEventListener("click", () => {
      this.simulation.cull(0.5);
      if (this.audio && this.audioEnabled) this.audio.cullSigh();
      this.lastRenderedStep = -1;
      this.showToast("Population culled");
    });
    document.getElementById("bloom").addEventListener("click", () => {
      this.simulation.bloom(400);
      if (this.audio && this.audioEnabled) this.audio.bloomChime(0.5, 0.5);
      this.lastRenderedStep = -1;
      this.showToast("Life bloomed");
    });

    document.querySelectorAll(".shock-btn").forEach((btn) => {
      btn.addEventListener("click", () => {
        const kind = Number.parseInt(btn.dataset.shock || "0", 10);
        this.triggerShock(kind);
      });
    });

    const autopilotToggle = document.getElementById("autopilot-toggle");
    if (autopilotToggle) {
      autopilotToggle.addEventListener("change", (e) => {
        this.setAutoCamera(e.target.checked);
      });
    }

    const volumeSlider = document.getElementById("volume-slider");
    if (volumeSlider) {
      volumeSlider.value = String(Math.round(this.volume * 100));
      volumeSlider.addEventListener("input", (e) => {
        const level = parseFloat(e.target.value) / 100;
        this.setVolume(level);
      });
    }

    const soundBtn = document.getElementById("sound");
    if (soundBtn) {
      soundBtn.addEventListener("click", () => this.toggleSound());
    }
    this.syncSoundControls();
  }

  triggerShock(kind) {
    if (!this.simulation) return;
    this.simulation.trigger_shock(kind);
    if (this.audio && this.audioEnabled) this.audio.shockCue(kind);
    this.lastRenderedStep = -1;
    this.refreshHud(true);
    this.showToast(SHOCK_LABELS[kind] || "Selection shock");
  }

  setupDrawerTools() {
    const shareBtn = document.getElementById("share-seed-btn");
    if (shareBtn) {
      shareBtn.addEventListener("click", () => this.shareSeed());
    }

    const posterBtn = document.getElementById("save-poster-btn");
    if (posterBtn) {
      posterBtn.addEventListener("click", () => this.savePoster());
    }

    const wakeRow = document.getElementById("wake-row");
    const wakeToggle = document.getElementById("keep-awake");
    if ("wakeLock" in navigator && wakeRow && wakeToggle) {
      wakeRow.hidden = false;
      wakeToggle.addEventListener("change", async (e) => {
        this.keepAwake = e.target.checked;
        if (this.keepAwake) {
          const ok = await this.acquireWakeLock();
          if (!ok) {
            this.keepAwake = false;
            wakeToggle.checked = false;
          } else {
            this.showToast("Screen wake lock on");
          }
        } else {
          await this.releaseWakeLock();
          this.showToast("Screen wake lock off");
        }
      });
      document.addEventListener("visibilitychange", () => {
        if (document.visibilityState === "visible" && this.keepAwake) {
          this.acquireWakeLock();
        }
      });
    }
  }

  setupKeyboardShortcuts({ toggle, collapse, isOpen }) {
    document.addEventListener("keydown", (e) => {
      if (
        e.target.tagName === "INPUT" ||
        e.target.tagName === "SELECT" ||
        e.target.tagName === "TEXTAREA"
      ) {
        return;
      }
      if (e.key === "h" || e.key === "H") {
        toggle();
      } else if (e.key === "e" || e.key === "E") {
        this.hud.toggle();
      } else if (e.key === "Escape") {
        const popover = document.getElementById("shortcuts-popover");
        if (popover && popover.matches(":popover-open")) return;
        if (isOpen()) {
          collapse();
        } else {
          this.clearInspection();
        }
      } else if (e.code === "Space" || e.key === " ") {
        e.preventDefault();
        this.togglePause();
      } else if (e.key === "1") {
        this.setWarp(1);
      } else if (e.key === "2") {
        this.setWarp(2);
      } else if (e.key === "4") {
        this.setWarp(4);
      } else if (e.key === "8") {
        this.setWarp(8);
      } else if (e.key === "r" || e.key === "R") {
        this.reset();
        this.showToast("Restarted world");
      } else if (e.key === "n" || e.key === "N") {
        this.newUniverse();
      } else if (e.key === "a" || e.key === "A") {
        this.toggleAutoCamera();
      } else if (e.key === "f" || e.key === "F") {
        this.frame();
      } else if (e.key === "m" || e.key === "M") {
        this.toggleSound();
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        this.setVolume(this.volume + 0.05);
      } else if (e.key === "ArrowDown") {
        e.preventDefault();
        this.setVolume(this.volume - 0.05);
      }
    });
  }

  setupCanvasCamera(panelControls) {
    this.canvas.addEventListener("wheel", (e) => {
      e.preventDefault();
      this.setAutoCamera(false, { silent: true });
      const factor = Math.exp(-e.deltaY * 0.001);
      this.camera.zoom = Math.min(Math.max(this.camera.zoom * factor, 0.25), 10.0);
      this.cameraTarget.zoom = this.camera.zoom;
    }, { passive: false });

    const pointers = new Map();
    let downX = 0;
    let downY = 0;
    let moved = false;
    let multiTouch = false;
    let dismissedPanel = false;
    let pinchDist = 0;
    let pinchMidX = 0;
    let pinchMidY = 0;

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
      const ndcDx = dxPx / (rect.width * 0.5);
      const ndcDy = dyPx / (rect.height * 0.5);
      this.camera.x += ndcDx / (this.camera.zoom * scaleX);
      this.camera.y -= ndcDy / (this.camera.zoom * scaleY);
      this.cameraTarget.x = this.camera.x;
      this.cameraTarget.y = this.camera.y;
    };

    this.canvas.addEventListener("pointerdown", (e) => {
      if (e.pointerType === "mouse" && e.button !== 0) return;
      dismissedPanel = panelControls.isOpen();
      this.canvas.setPointerCapture(e.pointerId);
      pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
      if (pointers.size === 1) {
        downX = e.clientX;
        downY = e.clientY;
        moved = false;
        multiTouch = false;
      } else if (pointers.size === 2) {
        multiTouch = true;
        moved = true;
        this.setAutoCamera(false, { silent: true });
        this.setFollowInspected(false);
        const p = getPinch();
        pinchDist = p.dist;
        pinchMidX = p.midX;
        pinchMidY = p.midY;
      }
    });

    this.canvas.addEventListener("pointermove", (e) => {
      const prev = pointers.get(e.pointerId);
      if (!prev) return;
      const dxPx = e.clientX - prev.x;
      const dyPx = e.clientY - prev.y;
      prev.x = e.clientX;
      prev.y = e.clientY;

      if (pointers.size === 2) {
        const p = getPinch();
        if (pinchDist > 4 && p.dist > 4) {
          const factor = p.dist / pinchDist;
          this.camera.zoom = Math.min(Math.max(this.camera.zoom * factor, 0.25), 10.0);
          this.cameraTarget.zoom = this.camera.zoom;
        }
        panByPixels(p.midX - pinchMidX, p.midY - pinchMidY);
        pinchDist = p.dist;
        pinchMidX = p.midX;
        pinchMidY = p.midY;
        return;
      }

      if (pointers.size === 1 && !multiTouch) {
        if (!moved && Math.hypot(e.clientX - downX, e.clientY - downY) > 4) {
          moved = true;
          this.setAutoCamera(false, { silent: true });
          this.setFollowInspected(false);
        }
        if (moved) panByPixels(dxPx, dyPx);
      }
    });

    const endPointer = (e) => {
      if (!pointers.has(e.pointerId)) return;
      const wasSingleTap = pointers.size === 1 && !moved && !multiTouch;
      pointers.delete(e.pointerId);
      try {
        this.canvas.releasePointerCapture(e.pointerId);
      } catch {}
      if (pointers.size === 2) {
        const p = getPinch();
        pinchDist = p.dist;
        pinchMidX = p.midX;
        pinchMidY = p.midY;
      }
      if (wasSingleTap && e.type === "pointerup" && !dismissedPanel) {
        if (e.shiftKey) {
          this.seedLifeAtScreen(e.clientX, e.clientY);
        } else {
          this.handleCanvasTap(e.clientX, e.clientY);
        }
      }
      if (pointers.size === 0) {
        dismissedPanel = false;
      }
    };

    this.canvas.addEventListener("pointerup", endPointer);
    this.canvas.addEventListener("pointercancel", endPointer);
    this.canvas.addEventListener("dblclick", (e) => {
      this.seedLifeAtScreen(e.clientX, e.clientY);
    });
  }

  // Smart click: clicking directly on a creature inspects it and highlights its
  // entire clade; clicking open water drops a renewable food cloud.
  handleCanvasTap(clientX, clientY) {
    if (!this.simulation) return;
    const { worldX, worldY, nx, ny } = this.screenToWorld(clientX, clientY);
    const pickRadius = Math.max(14, (this.simulation.get_world_size() * 0.022) / Math.max(this.camera.zoom, 0.4));
    if (this.simulation.inspect_at(worldX, worldY, pickRadius)) {
      this.lastRenderedStep = -1;
      this.refreshHud(true);
      if (this.audio && this.audioEnabled) this.audio.ping(nx, ny);
      return;
    }
    this.dropFoodAtScreen(clientX, clientY);
  }

  selectClade(cladeId) {
    if (!this.simulation) return;
    this.simulation.set_highlighted_clade(cladeId);
    if (cladeId === 0) this.setFollowInspected(false);
    this.lastRenderedStep = -1;
    this.refreshHud(true);
  }

  clearInspection() {
    if (!this.simulation) return;
    this.simulation.clear_inspection();
    this.setFollowInspected(false);
    this.lastRenderedStep = -1;
    this.refreshHud(true);
  }

  setFollowInspected(on) {
    this.followInspected = Boolean(on);
    if (this.followInspected) {
      this.setAutoCamera(false, { silent: true });
    }
    this.hud.setFollowState(this.followInspected);
  }

  toggleFollowInspected() {
    this.setFollowInspected(!this.followInspected);
    if (this.followInspected) {
      this.showToast("Following organism");
    }
  }

  setupSliders() {
    for (const s of SLIDERS) {
      const el = document.getElementById(s.id);
      if (!el) continue;
      this.sliderDefaults.set(s.id, parseFloat(el.value));
      el.addEventListener("input", (e) => {
        const value = parseFloat(e.target.value);
        document.getElementById(s.valueId).textContent = value.toFixed(s.decimals);
        this.simulation.update_param(s.param, value);
      });
    }

    for (const s of VISUAL_SLIDERS) {
      const el = document.getElementById(s.id);
      if (!el) continue;
      el.addEventListener("input", (e) => {
        const value = parseFloat(e.target.value);
        document.getElementById(s.valueId).textContent = value.toFixed(s.decimals);
        this.visual[s.key] = value;
        this.applyVisualParams();
      });
    }

    const colorBtn = document.getElementById("color-mode");
    if (colorBtn) {
      colorBtn.addEventListener("click", () => {
        this.colorMode = (this.colorMode + 1) % COLOR_MODES.length;
        colorBtn.textContent = "Colour: " + COLOR_MODES[this.colorMode];
        if (this.renderer) this.renderer.set_color_mode(this.colorMode);
      });
    }

    const simSpeedSlider = document.getElementById("sim-speed");
    simSpeedSlider.addEventListener("input", (e) => {
      const value = parseFloat(e.target.value);
      document.getElementById("sim-speed-value").textContent = value.toFixed(0);
      this.targetFPS = value;
    });
  }

  resolveInitialWorld() {
    let scenarioKey = "reef";
    let explicitSeed = null;
    try {
      const params = new URLSearchParams(window.location.search);
      const scen = params.get("scenario");
      if (scen && Object.prototype.hasOwnProperty.call(SCENARIOS, scen)) {
        scenarioKey = scen;
      }
      const raw = params.get("seed");
      if (raw !== null && /^\d+$/.test(raw.trim())) {
        const parsed = Number.parseInt(raw.trim(), 10);
        if (Number.isSafeInteger(parsed) && parsed >= 0) explicitSeed = parsed;
      }
    } catch {}
    const spec = SCENARIOS[scenarioKey];
    const seed =
      explicitSeed !== null
        ? explicitSeed
        : spec.randomSeed
          ? Math.floor(Math.random() * 1_000_000_000) + 1
          : spec.seed;
    return { scenarioKey, seed };
  }

  applyScenarioOverrides(scenarioKey) {
    const spec = SCENARIOS[scenarioKey] || SCENARIOS.reef;
    for (const s of SLIDERS) {
      const el = document.getElementById(s.id);
      if (!el) continue;
      const base = this.sliderDefaults.has(s.id)
        ? this.sliderDefaults.get(s.id)
        : parseFloat(el.value);
      const val =
        spec.params && Object.prototype.hasOwnProperty.call(spec.params, s.id)
          ? spec.params[s.id]
          : base;
      el.value = String(val);
      const label = document.getElementById(s.valueId);
      if (label) label.textContent = val.toFixed(s.decimals);
      if (this.simulation && val !== base) {
        this.simulation.update_param(s.param, val);
      }
    }

    const simSpeed = document.getElementById("sim-speed");
    if (simSpeed && Number.isFinite(spec.tempo)) {
      this.targetFPS = spec.tempo;
      simSpeed.value = String(spec.tempo);
      const label = document.getElementById("sim-speed-value");
      if (label) label.textContent = spec.tempo.toFixed(0);
    }

    if (spec.visual) {
      Object.assign(this.visual, spec.visual);
      for (const s of VISUAL_SLIDERS) {
        const el = document.getElementById(s.id);
        const val = this.visual[s.key];
        if (el) el.value = String(val);
        const label = document.getElementById(s.valueId);
        if (label) label.textContent = val.toFixed(s.decimals);
      }
      this.applyVisualParams();
    }
  }

  selectScenario(scenarioKey) {
    const spec = SCENARIOS[scenarioKey];
    if (!spec) return;
    this.scenarioKey = scenarioKey;
    this.biomeMode = spec.biome ?? 0;
    this.seed = spec.randomSeed
      ? Math.floor(Math.random() * 1_000_000_000) + 1
      : spec.seed;
    this.syncUrlParams();
    this.reset();
    this.showToast(spec.label);
  }

  syncUrlParams() {
    try {
      const url = new URL(window.location.href);
      if (this.scenarioKey && this.scenarioKey !== "reef") {
        url.searchParams.set("scenario", this.scenarioKey);
      } else {
        url.searchParams.delete("scenario");
      }
      if (this.seed !== DEFAULT_SEED || this.scenarioKey !== "reef") {
        url.searchParams.set("seed", String(this.seed));
      } else {
        url.searchParams.delete("seed");
      }
      window.history.replaceState(null, "", url);
    } catch {}
  }

  sizeCanvas() {
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    this.canvas.width = Math.max(1, Math.round(window.innerWidth * dpr));
    this.canvas.height = Math.max(1, Math.round(window.innerHeight * dpr));
  }

  getAspectScale() {
    const rect = this.canvas.getBoundingClientRect();
    const a = rect.width / Math.max(rect.height, 1);
    return { x: Math.min(1, 1 / a), y: Math.min(1, a), rect };
  }

  createSimulation() {
    this.sizeCanvas();
    const worldSize = Math.max(window.innerWidth, window.innerHeight);
    this.simulation = WebSimulation.with_seed_and_biome(
      worldSize,
      CONFIG_JSON,
      this.seed,
      this.biomeMode
    );
    this.lastRenderedStep = -1;
    this.simAccumulatorMs = 0;
  }

  reset() {
    this.paused = false;
    this.syncPauseButton();
    this.setAutoCamera(false, { silent: true });
    this.setFollowInspected(false);
    this.createSimulation();
    this.applyScenarioOverrides(this.scenarioKey);
    if (this.renderer) {
      this.renderer.set_biome_mode(this.biomeMode);
      this.renderer.reset_trails();
    }
    this.cameraTarget = { zoom: DEFAULT_ZOOM, x: 0.0, y: 0.0 };
    this.refreshHud(true);
  }

  togglePause() {
    this.paused = !this.paused;
    if (!this.paused) {
      this.lastFrameTime = performance.now();
      this.simAccumulatorMs = 0;
    }
    this.syncPauseButton();
    this.showToast(this.paused ? "Paused" : "Resumed");
  }

  syncPauseButton() {
    const btn = document.getElementById("pause");
    if (!btn) return;
    btn.textContent = this.paused ? "Resume" : "Pause";
    btn.classList.toggle("active", this.paused);
  }

  newUniverse() {
    this.seed = Math.floor(Math.random() * 1_000_000_000) + 1;
    const select = document.getElementById("scenario-select");
    if (select) select.value = "random";
    this.scenarioKey = "random";
    this.biomeMode = 0;
    this.syncUrlParams();
    this.reset();
    this.showToast("New universe · seed " + this.seed);
  }

  toggleAutoCamera() {
    this.setAutoCamera(!this.autoCamera);
  }

  setAutoCamera(on, { silent = false } = {}) {
    const changed = this.autoCamera !== on;
    this.autoCamera = on;
    if (on) this.setFollowInspected(false);
    const toggle = document.getElementById("autopilot-toggle");
    if (toggle && toggle.checked !== on) toggle.checked = on;
    if (on) {
      this.advanceAutoCamera(performance.now());
    }
    if (!silent && changed) {
      this.showToast(on ? "Autopilot camera on" : "Autopilot camera off");
    }
  }

  advanceAutoCamera(now) {
    if (!this.simulation) return;
    const f = this.simulation.get_hotspot_focus(this.autoCameraIndex++);
    const half = this.simulation.get_world_size() / 2;
    const r = Math.max(f[2], 1e-3);
    this.cameraTarget.zoom = Math.min(Math.max((0.72 * half) / r, 1.15), 3.6);
    this.cameraTarget.x = -f[0] / half;
    this.cameraTarget.y = f[1] / half;
    this.nextAutoCutTime = now + 7500;
  }

  updateCamera(currentTime) {
    if (this.followInspected && this.simulation) {
      const pos = this.simulation.get_selected_position();
      if (pos && pos.length === 2) {
        const half = this.simulation.get_world_size() / 2;
        this.cameraTarget.x = -pos[0] / half;
        this.cameraTarget.y = pos[1] / half;
      } else {
        this.setFollowInspected(false);
      }
    } else if (this.autoCamera && currentTime >= this.nextAutoCutTime) {
      this.advanceAutoCamera(currentTime);
    }
    const c = this.camera;
    const t = this.cameraTarget;
    const k = this.followInspected ? 0.14 : this.autoCamera ? 0.025 : 0.1;
    c.zoom += (t.zoom - c.zoom) * k;
    c.x += (t.x - c.x) * k;
    c.y += (t.y - c.y) * k;
  }

  frame() {
    if (!this.simulation) return;
    this.setAutoCamera(false, { silent: true });
    this.setFollowInspected(false);
    const f = this.simulation.get_view_focus();
    const half = this.simulation.get_world_size() / 2;
    const r = Math.max(f[2], 1e-3);
    this.cameraTarget.zoom = Math.min(Math.max((0.78 * half) / r, 0.35), 6.0);
    this.cameraTarget.x = -f[0] / half;
    this.cameraTarget.y = f[1] / half;
  }

  screenToWorld(clientX, clientY) {
    const { x: scaleX, y: scaleY, rect } = this.getAspectScale();
    const nx = (clientX - rect.left) / rect.width;
    const ny = (clientY - rect.top) / rect.height;
    const ndcX = nx * 2 - 1;
    const ndcY = 1 - ny * 2;
    const half = this.simulation.get_world_size() / 2;
    const z = this.camera.zoom;
    return {
      worldX: (ndcX / (z * scaleX) - this.camera.x) * half,
      worldY: (this.camera.y - ndcY / (z * scaleY)) * half,
      nx,
      ny,
    };
  }

  dropFoodAtScreen(clientX, clientY) {
    if (!this.simulation) return;
    const { worldX, worldY, nx, ny } = this.screenToWorld(clientX, clientY);
    this.simulation.drop_food(worldX, worldY);
    if (this.audio && this.audioEnabled) {
      this.audio.ping(nx, ny);
    }
    this.lastRenderedStep = -1;
  }

  seedLifeAtScreen(clientX, clientY) {
    if (!this.simulation) return;
    const { worldX, worldY, nx, ny } = this.screenToWorld(clientX, clientY);
    this.simulation.bloom_at(worldX, worldY, 40);
    if (this.audio && this.audioEnabled) {
      this.audio.bloomChime(nx, ny);
    }
    this.lastRenderedStep = -1;
  }

  async toggleSound() {
    if (!this.audio) {
      try {
        this.audio = new AudioEngine();
        this.audio.setVolume(this.volume);
      } catch (e) {
        console.error("Audio init failed:", e);
        return;
      }
    }
    this.audioEnabled = !this.audioEnabled;
    await this.audio.setEnabled(this.audioEnabled);
    this.syncSoundControls();
    this.showToast(this.audioEnabled ? "Sound on" : "Sound muted");
  }

  setVolume(level) {
    this.volume = Math.min(Math.max(level, 0), 1);
    if (this.audio) {
      this.audio.setVolume(this.volume);
    }
    this.syncSoundControls();
  }

  syncSoundControls() {
    const btn = document.getElementById("sound");
    if (btn) {
      const muted = !this.audioEnabled || this.volume <= 0.001;
      btn.textContent = muted ? "🔇" : "🔊";
      btn.setAttribute("aria-pressed", String(!muted));
      btn.classList.toggle("muted", muted);
    }
    const slider = document.getElementById("volume-slider");
    if (slider) {
      const pct = String(Math.round(this.volume * 100));
      if (slider.value !== pct) slider.value = pct;
    }
  }

  armAudioAutostart() {
    const start = () => {
      window.removeEventListener("pointerdown", start);
      window.removeEventListener("keydown", start);
      if (!this.audioEnabled) return;
      if (!this.audio) {
        try {
          this.audio = new AudioEngine();
          this.audio.setVolume(this.volume);
        } catch (e) {
          console.error("Audio init failed:", e);
          return;
        }
      }
      this.audio.setEnabled(true);
      this.syncSoundControls();
    };
    window.addEventListener("pointerdown", start);
    window.addEventListener("keydown", start);
  }

  showToast(message) {
    const el = document.getElementById("status-toast");
    if (!el) return;
    el.textContent = message;
    el.classList.add("show");
    clearTimeout(this.toastTimer);
    this.toastTimer = setTimeout(() => {
      el.classList.remove("show");
    }, 1800);
  }

  dismissLoading() {
    if (this.loadingDismissed) return;
    this.loadingDismissed = true;
    const el = document.getElementById("loading");
    if (!el) return;
    el.classList.add("done");
    setTimeout(() => {
      el.hidden = true;
    }, 520);
  }

  async shareSeed() {
    const url = new URL(window.location.href);
    url.searchParams.set("seed", String(this.seed));
    if (this.scenarioKey && this.scenarioKey !== "reef") {
      url.searchParams.set("scenario", this.scenarioKey);
    }
    const href = url.toString();
    try {
      await navigator.clipboard.writeText(href);
      this.showToast("Seed link copied");
    } catch {
      window.history.replaceState(null, "", url);
      this.showToast("Seed updated in URL");
    }
  }

  savePoster() {
    if (!this.canvas || !this.renderer) return;
    requestAnimationFrame((now) => {
      this.render(now);
      this.canvas.toBlob(
        (blob) => {
          if (!blob) {
            this.showToast("Unable to export poster");
            return;
          }
          const url = URL.createObjectURL(blob);
          const a = document.createElement("a");
          a.href = url;
          a.download = `evo-seed-${this.seed}.png`;
          document.body.appendChild(a);
          a.click();
          a.remove();
          setTimeout(() => URL.revokeObjectURL(url), 1000);
          this.showToast("Saved poster");
        },
        "image/png"
      );
    });
  }

  async acquireWakeLock() {
    if (!("wakeLock" in navigator)) return false;
    try {
      this.wakeLock = await navigator.wakeLock.request("screen");
      this.wakeLock.addEventListener("release", () => {
        this.wakeLock = null;
      });
      return true;
    } catch {
      return false;
    }
  }

  async releaseWakeLock() {
    if (!this.wakeLock) return;
    try {
      await this.wakeLock.release();
    } catch {}
    this.wakeLock = null;
  }

  applyVisualParams() {
    if (!this.renderer) return;
    const v = this.visual;
    this.renderer.set_visual_params(v.glow, v.trails, v.brightness, v.size);
  }

  refreshHud(force = false) {
    if (!this.simulation) return;
    const now = performance.now();
    if (!force && now - this.lastHudTime < 220) return;
    this.lastHudTime = now;

    let history = null;
    try {
      const raw = this.simulation.get_evolution_history_json();
      if (raw) history = JSON.parse(raw);
    } catch {}

    let inspected = null;
    try {
      const raw = this.simulation.get_inspected_json();
      if (raw) inspected = JSON.parse(raw);
    } catch {}

    const shocks = this.simulation.get_shock_state();
    if (this.renderer && shocks && shocks.length >= 2) {
      this.renderer.set_shock_visuals(
        Math.min(shocks[0] / 90, 1),
        Math.min(shocks[1] / 90, 1)
      );
    }

    this.hud.update({
      history,
      highlightedClade: this.simulation.get_highlighted_clade(),
      inspected,
      biomeMode: this.biomeMode,
      shocks,
    });
  }

  startRenderLoop() {
    const animate = (currentTime) => {
      const dtMs = Math.min(Math.max(currentTime - this.lastFrameTime, 0), 80);
      this.lastFrameTime = currentTime;

      if (!this.paused) {
        this.visualTime += dtMs * 0.001;
        const effectiveRate = this.targetFPS * this.warpFactor;
        const stepIntervalMs = 1000 / Math.max(effectiveRate, 1);
        this.simAccumulatorMs += dtMs;

        // Bounded multi-step accumulator: genuinely runs 2×/4×/8× evolutionary
        // warp (up to 8 ticks per frame) without spiral-of-death lag.
        const maxSteps = Math.max(2, this.warpFactor * 2);
        let steps = Math.floor(this.simAccumulatorMs / stepIntervalMs);
        if (steps > maxSteps) {
          steps = maxSteps;
          this.simAccumulatorMs = 0;
        } else if (steps > 0) {
          this.simAccumulatorMs -= steps * stepIntervalMs;
        }
        if (steps === 1) {
          this.simulation.update();
        } else if (steps > 1) {
          this.simulation.step_many(steps);
        }
      }

      this.updateCamera(currentTime);
      this.render();
      this.dismissLoading();
      this.refreshHud(false);

      if (this.audioEnabled && this.audio && currentTime - this.lastAudioTime > 120) {
        this.lastAudioTime = currentTime;
        this.audio.update(this.simulation.audio_features(), {
          zoom: this.camera.zoom,
          paused: this.paused,
        });
      }

      this.animationId = requestAnimationFrame(animate);
    };

    const now = performance.now();
    this.lastFrameTime = now;
    this.animationId = requestAnimationFrame(animate);
  }

  render() {
    if (!this.simulation || !this.renderer) return;

    const step = this.simulation.get_step();
    if (step !== this.lastRenderedStep) {
      this.entityPtr = this.simulation.update_entity_buffer();
      this.entityCount = this.simulation.entity_count();
      this.foodPtr = this.simulation.update_food_buffer();
      this.foodCount = this.simulation.food_count();
      this.effectPtr = this.simulation.update_effect_buffer();
      this.effectCount = this.simulation.effect_count();
      this.lastRenderedStep = step;
    }

    const worldSize = this.simulation.get_world_size();
    const effectiveRate = this.targetFPS * this.warpFactor;
    const stepIntervalMs = 1000 / Math.max(effectiveRate, 1);
    const interpolationFactor =
      this.paused || this.warpFactor >= 4
        ? 1.0
        : Math.min(1.0, this.simAccumulatorMs / stepIntervalMs);

    this.renderer.render(
      this.entityPtr,
      this.entityCount,
      this.foodPtr,
      this.foodCount,
      this.effectPtr,
      this.effectCount,
      worldSize,
      interpolationFactor,
      this.camera.zoom,
      this.camera.x,
      this.camera.y,
      this.visualTime
    );
  }

  showUnsupportedNotice({ title, body, hint, detail = "" }) {
    this.dismissLoading();
    const notice = document.getElementById("status-notice");
    if (!notice) return;
    document.getElementById("status-notice-title").textContent = title;
    document.getElementById("status-notice-body").textContent = body;
    document.getElementById("status-notice-hint").textContent = hint;
    const detailEl = document.getElementById("status-notice-detail");
    if (detail) {
      detailEl.textContent = detail;
      detailEl.hidden = false;
    } else {
      detailEl.textContent = "";
      detailEl.hidden = true;
    }
    notice.hidden = false;

    const controls = document.getElementById("controls");
    if (controls) {
      controls.hidden = true;
      controls.inert = true;
    }
    this.hud.setHiddenInert(true);
  }
}

window.addEventListener("load", () => {
  const app = new EvolutionApp();

  if ("serviceWorker" in navigator) {
    navigator.serviceWorker.register("/sw.js").catch(() => {});
  }

  window.addEventListener("resize", () => {
    if (!app.canvas) return;
    app.sizeCanvas();
    if (app.renderer) {
      app.renderer.resize(app.canvas.width, app.canvas.height);
    }
    app.refreshHud(true);
  });
});
