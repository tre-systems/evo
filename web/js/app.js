import init, {
  initThreadPool,
  WebSimulation,
  WebGpuRenderer,
  init_panic_hook,
  SimParam,
} from "../pkg/evo.js?v=dev";
import { AudioEngine } from "./audio.js?v=dev";

// The simulation's starting parameters live in Rust as the single source of
// truth (`SimulationConfig::browser_default`), tested there so the shipped
// balance can't silently regress into a die-off. Passing an empty config string
// to the constructor selects it; the live panel then tweaks individual
// parameters on top via update_param. The slider start values in index.html
// mirror those defaults (display only — the sim uses the Rust values).
const CONFIG_JSON = "";
const DEFAULT_SEED = 12345;
const DEFAULT_VOLUME = 0.48;

// Curated starting worlds — each selects a seed and gentle slider overrides
// (while leaving `reef` on Rust's canonical `SimulationConfig::browser_default`).
const SCENARIOS = {
  reef: {
    label: "Reef Bloom",
    seed: DEFAULT_SEED,
    tempo: 30,
    params: {},
    visual: { glow: 0.36, trails: 0.835, brightness: 0.8, size: 0.2 },
  },
  hunt: {
    label: "Abyssal Hunt",
    seed: 42071,
    tempo: 42,
    params: {
      "predation-reach": 14,
      "particle-force": 0.4,
      "ambient-energy": 1.25,
      "energy-cost": 0.24,
    },
    visual: { glow: 0.42, trails: 0.855, brightness: 0.85, size: 0.2 },
  },
  drift: {
    label: "Plankton Drift",
    seed: 7331,
    tempo: 18,
    params: {
      "predation-reach": 3,
      "particle-force": 0.1,
      "particle-friction": 0.97,
      "ambient-energy": 1.25,
      "food-regrow": 0.045,
    },
    visual: { glow: 0.44, trails: 0.885, brightness: 0.82, size: 0.22 },
  },
  clash: {
    label: "Speciation Clash",
    seed: 88888,
    tempo: 34,
    params: {
      "particle-force": 0.65,
      "predation-reach": 11,
      "repro-threshold": 0.4,
      "edge-repulsion": 0.45,
    },
    visual: { glow: 0.38, trails: 0.84, brightness: 0.82, size: 0.2 },
  },
  random: {
    label: "Random Universe",
    randomSeed: true,
    tempo: 30,
    params: {},
    visual: { glow: 0.36, trails: 0.835, brightness: 0.8, size: 0.2 },
  },
};

// Ecosystem + motion sliders, each mapping one DOM slider to one SimParam.
// Adding a slider is a one-line entry here plus the markup in index.html.
const SLIDERS = [
  { id: "edge-repulsion", valueId: "pressure-value", param: SimParam.EdgeRepulsion, decimals: 2 },
  { id: "death-chance", valueId: "death-value", param: SimParam.DeathChance, decimals: 2 },
  { id: "repro-threshold", valueId: "repro-value", param: SimParam.ReproThreshold, decimals: 2 },
  { id: "energy-cost", valueId: "energy-value", param: SimParam.EnergyCost, decimals: 2 },
  { id: "particle-force", valueId: "pforce-value", param: SimParam.ParticleForce, decimals: 1 },
  { id: "particle-friction", valueId: "pfriction-value", param: SimParam.ParticleFriction, decimals: 2 },
  { id: "ambient-energy", valueId: "food-value", param: SimParam.Food, decimals: 2 },
  { id: "predation-reach", valueId: "predation-value", param: SimParam.Predation, decimals: 0 },
  { id: "food-regrow", valueId: "food-regrow-value", param: SimParam.FoodRegrow, decimals: 3 },
  { id: "food-graze", valueId: "food-graze-value", param: SimParam.FoodGraze, decimals: 3 },
  { id: "food-floor", valueId: "food-floor-value", param: SimParam.FoodFloor, decimals: 2 },
];

// Visual sliders — purely cosmetic, applied instantly via renderer.set_visual_params
// so dragging one is immediately visible (the delight controls). `key` indexes the
// app's `visual` state object.
const VISUAL_SLIDERS = [
  { id: "glow", valueId: "glow-value", key: "glow", decimals: 2 },
  { id: "trails", valueId: "trails-value", key: "trails", decimals: 3 },
  { id: "brightness", valueId: "brightness-value", key: "brightness", decimals: 2 },
  { id: "creature-size", valueId: "size-value", key: "size", decimals: 2 },
];

class EvolutionApp {
  constructor() {
    this.simulation = null;
    this.renderer = null;
    this.canvas = null;
    this.animationId = null;
    // Render-upload gating: the instance buffer is repacked only when the sim
    // step advances (see render()); other frames re-use the cached pointer.
    this.lastRenderedStep = -1;
    this.entityPtr = 0;
    this.entityCount = 0;
    this.foodPtr = 0;
    this.foodCount = 0;
    this.effectPtr = 0;
    this.effectCount = 0;
    // Simulation ticks per second. The renderer runs at full refresh rate and
    // interpolates between ticks, so a low sim rate gives smooth, fluid, slow
    // motion (and far less birth/death flicker) rather than 60 jumps a second.
    this.targetFPS = 30;
    this.paused = false;
    this.visualTime = 0;
    this.lastFrameTime = 0;

    // Cosmetic visual params (the Visuals sliders), pushed to the renderer via
    // applyVisualParams(). Defaults match the renderer's built-in cinematic look.
    this.visual = { glow: 0.36, trails: 0.835, brightness: 0.8, size: 0.2 };
    // Trait lens: 0=lineage hue, 1=speed, 2=health, 3=behaviour.
    this.colorMode = 0;

    // Generative audio: on by default, but browsers require a user gesture to
    // start a Web Audio context, so the engine is built + resumed on the first
    // interaction (see armAudioAutostart). Toggle with the Sound button or M.
    this.audio = null;
    this.audioEnabled = true;
    this.volume = DEFAULT_VOLUME;
    this.lastAudioTime = 0;

    // Optional `?scenario=` and `?seed=` URL parameters.
    const initial = this.resolveInitialWorld();
    this.scenarioKey = initial.scenarioKey;
    this.seed = initial.seed;
    this.sliderDefaults = new Map();
    this.toastTimer = null;
    this.loadingDismissed = false;
    this.wakeLock = null;
    this.keepAwake = false;

    // Optional nature-documentary auto-director camera (toggle with `A`).
    // Smoothly glides between active clusters, hunts, and feeding patches,
    // and yields immediately whenever the user pans, zooms, or frames.
    this.autoCamera = false;
    this.autoCameraIndex = 0;
    this.nextAutoCutTime = 0;

    // Camera state. The default zoom fills the frame with the settled swarm so
    // the view isn't mostly empty void. `target` is where the camera eases to:
    // programmatic moves (frame/reset/auto-cam) animate toward it, while manual
    // pan/zoom snap both `camera` and `target` together so they never fight.
    this.camera = {
      zoom: 1.65,
      x: 0.0,
      y: 0.0,
    };
    this.cameraTarget = { zoom: 1.65, x: 0.0, y: 0.0 };

    this.init();
  }

  async init() {
    try {
      // Check for SharedArrayBuffer support (required for wasm-bindgen-rayon)
      if (!window.SharedArrayBuffer) {
        this.showUnsupportedNotice({
          title: "Cross-origin isolation required",
          body: "Evo uses multi-threaded WebAssembly (SharedArrayBuffer), which requires Cross-Origin Isolation headers.",
          hint: "Start local development with `npm run dev` (Wrangler) so COOP/COEP headers are served.",
        });
        return;
      }

      // Initialize WebGPU check early before loading simulation if unavailable
      if (!navigator.gpu) {
        this.showUnsupportedNotice({
          title: "WebGPU required",
          body: "Evo renders on the GPU using WebGPU, which isn’t available in this browser or graphics context.",
          hint: "Open this page in a recent Chrome, Edge, Safari, or WebGPU-enabled Firefox browser with hardware acceleration enabled.",
        });
        return;
      }

      // Initialize WASM
      await init();
      init_panic_hook();

      // Initialize thread pool
      await initThreadPool(navigator.hardwareConcurrency);

      // Get the canvas and build the simulation.
      this.canvas = document.getElementById("simulation-canvas");
      this.createSimulation();

      // Initialize WebGPU renderer (required - no fallback)
      console.log("Initializing WebGPU renderer...");
      this.renderer = await WebGpuRenderer.create(this.canvas);
      console.log("WebGPU renderer initialized successfully!");

      this.setupEventListeners();
      this.applyScenarioOverrides(this.scenarioKey);
      this.applyVisualParams(); // push the cinematic defaults into the renderer
      this.armAudioAutostart(); // sound is on by default; starts on first gesture
      this.startRenderLoop();
      document.body.dataset.evoReady = "1";
    } catch (error) {
      console.error("Failed to initialize:", error);
      const message = error instanceof Error ? error.message : String(error);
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
    this.setupDrawerTools();
    this.setupKeyboardShortcuts(panelControls);
    this.setupCanvasCamera(panelControls);
  }

  // Control panel: a discreet SVG cog toggles it (tap) and drags it (press +
  // move), and fades away after stillness so the canvas stays 100% unobstructed.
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
      handle.title = collapsed
        ? "Show controls (drag to move)"
        : "Hide controls (drag to move)";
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
      // Dragging switches off the centred bottom default (CSS left/bottom/transform).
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

    // Reveal the collapsed cog on pointer or keyboard activity, then fade again
    // once the viewer sits back to watch.
    window.addEventListener("pointermove", revealChrome, { passive: true });
    window.addEventListener("pointerdown", revealChrome, { passive: true });
    window.addEventListener("keydown", revealChrome, { passive: true });
    panel.addEventListener("focusin", revealChrome);
    scheduleHide();

    // Clicking anywhere outside the open panel dismisses it. Using pointerdown
    // ensures dragging a slider thumb outside the panel never closes it.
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

  // Instant actions — immediate, visible effect on the population without
  // touching the (deliberately gradual) ecosystem balance.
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
      this.lastRenderedStep = -1; // force a repack so the change shows at once
      this.showToast("Population culled");
    });
    document.getElementById("bloom").addEventListener("click", () => {
      this.simulation.bloom(500);
      if (this.audio && this.audioEnabled) this.audio.bloomChime(0.5, 0.5);
      this.lastRenderedStep = -1;
      this.showToast("Life bloomed");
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

    // Sound toggle. The click is the user gesture that lets the Web Audio context
    // start; the engine is built lazily on first enable.
    const soundBtn = document.getElementById("sound");
    if (soundBtn) {
      soundBtn.addEventListener("click", () => this.toggleSound());
    }
    this.syncSoundControls();
  }

  // Drawer footer tools & Screen Wake Lock (collection parity with galacto/accreto).
  setupDrawerTools() {
    const shareBtn = document.getElementById("share-seed-btn");
    if (shareBtn) {
      shareBtn.addEventListener("click", () => this.shareSeed());
    }

    const posterBtn = document.getElementById("save-poster-btn");
    if (posterBtn) {
      posterBtn.addEventListener("click", () => this.savePoster());
    }

    // Only expose "Keep screen awake" on browsers that implement Wake Lock API.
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

  // Keyboard shortcuts (ignored while editing controls).
  setupKeyboardShortcuts({ toggle, collapse }) {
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
      } else if (e.key === "Escape") {
        const popover = document.getElementById("shortcuts-popover");
        if (popover && popover.matches(":popover-open")) return;
        collapse();
      } else if (e.code === "Space" || e.key === " ") {
        e.preventDefault();
        this.togglePause();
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

  // Unified pointer + wheel camera controls: wheel or two-finger pinch zooms,
  // drag pans 1:1 with isotropic aspect correction, tap/click drops food.
  setupCanvasCamera(panelControls) {
    this.canvas.addEventListener("wheel", (e) => {
      e.preventDefault();
      this.setAutoCamera(false, { silent: true });
      const factor = Math.exp(-e.deltaY * 0.001);
      this.camera.zoom = Math.min(Math.max(this.camera.zoom * factor, 0.1), 10.0);
      this.cameraTarget.zoom = this.camera.zoom; // manual zoom: no tween lag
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
      // If the control panel is open, this outside click is dismissing it
      // rather than dropping food (still allow drag-to-pan).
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
          this.camera.zoom = Math.min(Math.max(this.camera.zoom * factor, 0.1), 10.0);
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
          this.dropFoodAtScreen(e.clientX, e.clientY);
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

  // Wire every parameter slider from the SLIDERS table; the sim-speed slider is
  // special — it sets the tick rate, not a SimParam.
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

    // Visual sliders: update local state + the value label, then push to the
    // renderer immediately so the effect is visible as you drag.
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

    // Trait lens: cycle what creature colour represents.
    const COLOR_MODES = ["Lineage", "Speed", "Health", "Behaviour"];
    const colorBtn = document.getElementById("color-mode");
    if (colorBtn) {
      colorBtn.addEventListener("click", () => {
        this.colorMode = (this.colorMode + 1) % COLOR_MODES.length;
        colorBtn.textContent = "Colour: " + COLOR_MODES[this.colorMode];
        if (this.renderer) this.renderer.set_color_mode(this.colorMode);
      });
    }

    // Sim Speed sets the simulation tick rate (ticks/sec); the renderer keeps
    // interpolating at full refresh rate, so lower = slower, smoother motion.
    const simSpeedSlider = document.getElementById("sim-speed");
    simSpeedSlider.addEventListener("input", (e) => {
      const value = parseFloat(e.target.value);
      document.getElementById("sim-speed-value").textContent = value.toFixed(0);
      this.targetFPS = value;
    });
  }

  // Parse optional `?scenario=<key>` and `?seed=<n>` URL parameters.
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

  // Apply a scenario's slider/param/visual preset onto the live simulation and DOM.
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

  // Size the canvas backing buffer for crisp HiDPI / Retina rendering (capped at 2x).
  sizeCanvas() {
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    this.canvas.width = Math.max(1, Math.round(window.innerWidth * dpr));
    this.canvas.height = Math.max(1, Math.round(window.innerHeight * dpr));
  }

  // Match the shader's isotropic `aspect_scale()` so pan and click stay 1:1.
  getAspectScale() {
    const rect = this.canvas.getBoundingClientRect();
    const a = rect.width / Math.max(rect.height, 1);
    return { x: Math.min(1, 1 / a), y: Math.min(1, a), rect };
  }

  // Size the canvas to the window and build a fresh deterministic simulation.
  // Shared by init(), reset(), and newUniverse() so construction lives in one place.
  createSimulation() {
    this.sizeCanvas();
    // Use CSS viewport size for world coordinates so Retina DPR sharpens pixels
    // without thinning out ecosystem density.
    const worldSize = Math.max(window.innerWidth, window.innerHeight);
    this.simulation = WebSimulation.with_seed(worldSize, CONFIG_JSON, this.seed);
    this.lastRenderedStep = -1; // fresh sim — force a repack on the next frame
  }

  reset() {
    this.paused = false;
    this.syncPauseButton();
    this.setAutoCamera(false, { silent: true });
    this.createSimulation();
    this.applyScenarioOverrides(this.scenarioKey);
    // Ease back to the default framing as the new world spawns and grows.
    this.cameraTarget = { zoom: 1.65, x: 0.0, y: 0.0 };
  }

  // Freeze or resume simulation time (Space key or Pause button). Camera
  // pan/zoom and cursor actions stay active while paused.
  togglePause() {
    this.paused = !this.paused;
    if (!this.paused) {
      this.lastUpdateTime = performance.now();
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

  // Roll a brand-new random universe (fresh particle-life physics + lineages)
  // and reflect it in `?seed=` so memorable worlds can be bookmarked or shared.
  newUniverse() {
    this.seed = Math.floor(Math.random() * 1_000_000_000) + 1;
    const select = document.getElementById("scenario-select");
    if (select) select.value = "random";
    this.scenarioKey = "random";
    this.syncUrlParams();
    this.reset();
    this.showToast("New universe · seed " + this.seed);
  }

  // Toggle the optional nature-documentary auto-director camera (`A` key).
  toggleAutoCamera() {
    this.setAutoCamera(!this.autoCamera);
  }

  setAutoCamera(on, { silent = false } = {}) {
    const changed = this.autoCamera !== on;
    this.autoCamera = on;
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
    this.cameraTarget.zoom = Math.min(Math.max((0.72 * half) / r, 1.3), 4.2);
    this.cameraTarget.x = -f[0] / half;
    this.cameraTarget.y = f[1] / half;
    this.nextAutoCutTime = now + 7500;
  }

  // Smoothly ease the live camera toward its target each frame. Manual pan/zoom
  // keep target == camera, so this only animates programmatic moves.
  updateCamera(currentTime) {
    if (this.autoCamera && currentTime >= this.nextAutoCutTime) {
      this.advanceAutoCamera(currentTime);
    }
    const c = this.camera;
    const t = this.cameraTarget;
    const k = this.autoCamera ? 0.025 : 0.1;
    c.zoom += (t.zoom - c.zoom) * k;
    c.x += (t.x - c.x) * k;
    c.y += (t.y - c.y) * k;
  }

  // Frame the live swarm: centre on its centroid and zoom so it fills most of
  // the view. Animated via the camera tween. Bound to the 'f' key.
  frame() {
    if (!this.simulation) return;
    this.setAutoCamera(false, { silent: true });
    const f = this.simulation.get_view_focus(); // [cx, cy, radius] in world units
    const half = this.simulation.get_world_size() / 2;
    const r = Math.max(f[2], 1e-3);
    // A world point at distance r maps to ndc r/half; fit it to ~78% of the view.
    this.cameraTarget.zoom = Math.min(Math.max((0.78 * half) / r, 0.3), 8.0);
    this.cameraTarget.x = -f[0] / half;
    this.cameraTarget.y = f[1] / half;
  }

  // Convert screen coordinates to world coordinates (inverting shader.wgsl).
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

  // Drop a patch of food at a screen position (a canvas tap/click).
  dropFoodAtScreen(clientX, clientY) {
    if (!this.simulation) return;
    const { worldX, worldY, nx, ny } = this.screenToWorld(clientX, clientY);
    this.simulation.drop_food(worldX, worldY);
    if (this.audio && this.audioEnabled) {
      // A note that sounds like where you clicked (pitch by height, pan by side).
      this.audio.ping(nx, ny);
    }
    this.lastRenderedStep = -1; // force a repack so the drop shows at once
  }

  // Seed a burst of fresh creatures at a screen position (Shift+click or dbl-click).
  seedLifeAtScreen(clientX, clientY) {
    if (!this.simulation) return;
    const { worldX, worldY, nx, ny } = this.screenToWorld(clientX, clientY);
    this.simulation.bloom_at(worldX, worldY, 40);
    if (this.audio && this.audioEnabled) {
      this.audio.bloomChime(nx, ny);
    }
    this.lastRenderedStep = -1; // force a repack so the burst shows even while paused
  }

  // Toggle the generative soundscape (also bound to the M key). The first enable
  // lazily builds the engine; the triggering click/keypress is the gesture that
  // lets the audio context start.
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

  // Reflect audio mute & volume level on the drawer controls.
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

  // Audio is on by default, but a Web Audio context can't start until a user
  // gesture — so build + resume the engine on the first interaction.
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

  // Ephemeral top-center confirmation toast (never stays on screen).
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

  // Dissolve the initial boot overlay right after the first rendered frame.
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

  // Copy a direct bookmarkable link to the current universe seed.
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

  // Capture a crisp PNG snapshot synchronously after a WebGPU render pass
  // so the swapchain buffer is guaranteed to contain the live frame.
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

  // Push the cosmetic visual params (Glow / Trails / Brightness / Size) to the
  // renderer. Cheap, so it's fine to call on every slider input.
  applyVisualParams() {
    if (!this.renderer) return;
    const v = this.visual;
    this.renderer.set_visual_params(v.glow, v.trails, v.brightness, v.size);
  }

  startRenderLoop() {
    const animate = (currentTime) => {
      const dt = Math.min((currentTime - this.lastFrameTime) * 0.001, 0.1);
      this.lastFrameTime = currentTime;

      if (!this.paused) {
        this.visualTime += dt;
        // Update simulation at target FPS
        const targetInterval = 1000 / this.targetFPS;
        if (currentTime - this.lastUpdateTime >= targetInterval) {
          this.simulation.update();
          this.lastUpdateTime = currentTime;
        }
      }

      // Ease the camera toward its target (no-op when they already match), then
      // render.
      this.updateCamera(currentTime);
      this.render(currentTime);
      this.dismissLoading();

      // Drive the soundscape from the live sim features (~8x/sec; look-ahead
      // scheduler keeps notes sample-accurate regardless of frame rate).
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
    this.lastUpdateTime = now;
    this.lastFrameTime = now;
    this.animationId = requestAnimationFrame(animate);
  }

  render(currentTime = performance.now()) {
    if (!this.simulation || !this.renderer) return;

    // Repack/upload the instance buffer only when the sim actually ticked. On
    // in-between frames the positions are unchanged — only the interpolation
    // factor moves — so the cached buffer is re-rendered. cull/bloom/reset set
    // lastRenderedStep to -1 to force a repack on the next frame.
    const step = this.simulation.get_step();
    if (step !== this.lastRenderedStep) {
      this.entityPtr = this.simulation.update_entity_buffer();
      this.entityCount = this.simulation.entity_count();
      // Food patches drift slowly; repack them on the same cadence as entities.
      this.foodPtr = this.simulation.update_food_buffer();
      this.foodCount = this.simulation.food_count();
      // Transient effects age every tick, so repack on the same cadence.
      this.effectPtr = this.simulation.update_effect_buffer();
      this.effectCount = this.simulation.effect_count();
      this.lastRenderedStep = step;
    }

    const worldSize = this.simulation.get_world_size();
    const targetInterval = 1000 / this.targetFPS;
    const interpolationFactor = this.paused
      ? 1.0
      : Math.min(1.0, (currentTime - this.lastUpdateTime) / targetInterval);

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

    // Hide the non-functional control panel so keyboard/screen-reader users
    // don't interact with inert controls over a dead canvas.
    const controls = document.getElementById("controls");
    if (controls) {
      controls.hidden = true;
      controls.inert = true;
    }
  }
}

// Start the application when the page loads
window.addEventListener("load", () => {
  const app = new EvolutionApp();

  if ("serviceWorker" in navigator) {
    navigator.serviceWorker.register("/sw.js").catch(() => {});
  }

  // Handle window resize (preserving HiDPI backing scale)
  window.addEventListener("resize", () => {
    if (!app.canvas) return;
    app.sizeCanvas();
    if (app.renderer) {
      app.renderer.resize(app.canvas.width, app.canvas.height);
    }
  });
});
