import init, {
  initThreadPool,
  WebSimulation,
  WebGpuRenderer,
  init_panic_hook,
  SimParam,
} from "../pkg/evo.js?v=dev";
import { AudioEngine } from "./audio.js?v=dev";
import { Score } from "./score.js?v=dev";
import { FieldNotes } from "./field-notes.js?v=dev";
import { EvolutionHud } from "./hud.js?v=dev";
import { describeJump, Jump } from "./jump.js?v=dev";
import { ThenNow } from "./then-now.js?v=dev";
import { describeHandover, describeLastDeath, describeLine } from "./family.js?v=dev";
import { FamilyNotice } from "./family-notice.js?v=dev";
import { TraceCard } from "./trace-card.js?v=dev";
import { PHONE_QUERY, Sharpness, viewCentre } from "./viewport.js?v=dev";

const WORLD_SIZE = 800.0;
const DEFAULT_SEED = 21;
const DEFAULT_VOLUME = 0.50;
const DEFAULT_ZOOM = 1.25;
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
    seed: 24,
    habitat: 1,
    params: { sunlight: 1.05, nutrients: 1.10, mutation: 1.10, predation: 1.05, currents: 0.80 },
    visual: { glow: 0.44, trails: 0.85, brightness: 0.98, size: 1.15 },
  },
  pelagic: {
    label: "Open Pelagic · Current Arena",
    seed: 4,
    habitat: 2,
    params: { sunlight: 1.0, nutrients: 1.15, mutation: 1.05, predation: 1.15, currents: 1.40 },
    visual: { glow: 0.42, trails: 0.87, brightness: 0.96, size: 1.15 },
  },
  soup: {
    label: "Primordial Soup · Single Ancestor",
    seed: 29,
    habitat: 3,
    params: { sunlight: 1.15, nutrients: 1.25, mutation: 1.25, predation: 0.95, currents: 1.10 },
    visual: { glow: 0.44, trails: 0.84, brightness: 0.96, size: 1.18 },
  },
};

const randomSeed = () => Math.floor(Math.random() * 1_000_000_000) + 1;

const PARAM_SLIDERS = [
  { id: "param-sunlight", valId: "val-sunlight", key: "sunlight", label: "Sunlight", param: SimParam.Sunlight, decimals: 2 },
  { id: "param-nutrients", valId: "val-nutrients", key: "nutrients", label: "Nutrients", param: SimParam.Nutrients, decimals: 2 },
  { id: "param-mutation", valId: "val-mutation", key: "mutation", label: "Mutation", param: SimParam.MutationScale, decimals: 2 },
  { id: "param-predation", valId: "val-predation", key: "predation", label: "Jaw Power", param: SimParam.Predation, decimals: 2 },
  { id: "param-currents", valId: "val-currents", key: "currents", label: "Currents", param: SimParam.CurrentStrength, decimals: 2 },
];

const VISUAL_SLIDERS = [
  { id: "glow", valId: "glow-value", key: "glow", label: "Bioluminescence", decimals: 2 },
  { id: "trails", valId: "trails-value", key: "trails", label: "Fluid Wakes", decimals: 2 },
  { id: "creature-size", valId: "size-value", key: "size", label: "Magnification", decimals: 2 },
  { id: "brightness", valId: "brightness-value", key: "brightness", label: "Exposure", decimals: 2 },
];

const LENS_NAMES = ["Anatomy", "Lineage", "Neural", "Energy"];
const SHOCK_LABELS = ["Solar dimming", "Dropped Gen-0 ancestors", "Mutagen pulse", "Feed plume released"];
const SIDE_BY_SIDE_MIN_WIDTH = 1360;
const MOBILE_DRAWER_MAX_WIDTH = 740;
const FOLLOW_ZOOM = 2.45;
const TOAST_MS = 2200;
// News of a death takes longer to read than a button's echo.
const NEWS_TOAST_MS = 5000;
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

function syncSliderVisual(el) {
  if (!el) return;
  const min = Number.parseFloat(el.min || "0");
  const max = Number.parseFloat(el.max || "100");
  const val = Number.parseFloat(el.value || String(min));
  el.style.setProperty("--attr-min", String(min));
  el.style.setProperty("--attr-max", String(max));
  el.style.setProperty("--control-value", String(val));

  const defRaw = el.dataset.default;
  const wrap = el.closest(".slider-wrap");
  const tick = wrap?.querySelector(".slider-tick");
  if (tick && defRaw !== undefined) {
    const defVal = Number.parseFloat(defRaw);
    const pct = Math.max(0, Math.min(100, ((defVal - min) / Math.max(0.0001, max - min)) * 100));
    tick.style.setProperty("--default-pct", `${pct.toFixed(2)}%`);
  }
}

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
    // The score outlives the audio engine, so it knows each lineage's ancestry when sound starts late.
    this.score = new Score();
    this.lastTuning = 0;
    this.lastNarration = 0;
    this.lastFamily = 0;
    this.family = null;
    this.inspectedId = 0;
    this.lastPeek = 0;
    this.hoverPoint = null;
    this.lastHudUpdate = 0;
    this.lastShockUiUpdate = 0;
    this.renderLoopId = null;

    // The leap ahead in progress (`+25 Gen`), if any
    this.jump = null;
    this.jumpNeedsFrame = false;
    this.jumpTunes = null;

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
    this.nightVisual = 0;
    this.shockDimVisual = 0;
    this.shockMutagenVisual = 0;
    this.transitionSeq = 0;
    this.clearInspectionSeq = 0;
    this.clearingInspection = false;

    this.volume = DEFAULT_VOLUME;
    this.soundOn = false;
    this.audioStarted = false;
    this.audioUnlockCleanup = null;
    this.wakeLock = null;
    this.toastTimer = null;
    this.pendingFeedTimer = null;
    this.fatalError = false;
    this.phone = window.matchMedia(PHONE_QUERY);
    this.centre = null;
    this.viewBeforeFollow = null;
    this.sharpness = new Sharpness();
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
        if (this.hasRoomForOnePanel()) {
          this.setPanelOpen?.(false);
        }
        if (this.phone.matches) this.followForNow();
      },
      onSpecimenDied: () => {
        this.pointerOverChrome = false;
        this.restoreFocusIfInside(document.getElementById("inspector-card"));
        this.clearInspection({ restoreFocus: false });
        this.showToast(this.family?.ended ? describeLastDeath(this.family) : "Specimen died", NEWS_TOAST_MS);
      },
    });

    this.notes = new FieldNotes({
      onSelectClade: (cid) => this.toggleClade(cid),
      onListen: () => {
        if (!this.soundOn) this.toggleSound();
      },
      onJump: () => this.startJump(),
    });

    this.thenNow = new ThenNow({
      onStop: () => this.jump?.stop(),
      onHear: () => this.hearJumpTunes(),
      onHistory: () => this.hud.setFossilsOpen(true),
      onClose: () => this.audio?.stopTunes(),
    });

    this.familyNotice = new FamilyNotice({
      onVisit: () => this.goToChosen(this.simulation?.select_kin()),
      onFollowSurvivor: () => this.goToChosen(this.simulation?.follow_survivor()),
      onStop: () => this.stopFollowingFamily(),
    });
    this.trace = new TraceCard({
      onHear: (tunes) => this.hearLine(tunes),
      onClose: () => this.audio?.stopTunes(),
    });
    document.getElementById("inspect-trace-btn")?.addEventListener("click", () => this.traceBack());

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
      this.syncVents();
      this.audio?.setHabitat(this.habitatMode);
      this.syncSoundUi();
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
      this.notes.begin();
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

  syncVents() {
    if (!this.renderer || !this.simulation) return;
    if (typeof this.renderer.set_vents === "function" && typeof this.simulation.get_vents === "function") {
      try {
        const vents = this.simulation.get_vents();
        if (vents) this.renderer.set_vents(vents);
      } catch {}
    }
  }

  getAudioPan(wx) {
    if (this.audio && typeof this.audio.worldToPan === "function") {
      return this.audio.worldToPan(wx);
    }
    return Math.max(-1, Math.min(1, wx / (WORLD_SIZE * 0.5)));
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
        Boolean(this.jump) ||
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
      if (hab === "random") explicitSeed = randomSeed();
      const raw = params.get("seed");
      if (raw !== null && /^\d+$/.test(raw.trim())) {
        const parsed = Number.parseInt(raw.trim(), 10);
        if (Number.isSafeInteger(parsed) && parsed >= 0) explicitSeed = parsed;
      }
    } catch {}
    return { habitatKey, seed: explicitSeed ?? HABITATS[habitatKey].seed };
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
    const dpr = Math.min(window.devicePixelRatio || 1, 2) * this.sharpness.scale;
    const w = Math.max(1, Math.floor(window.innerWidth * dpr));
    const h = Math.max(1, Math.floor(window.innerHeight * dpr));
    if (this.canvas.width !== w || this.canvas.height !== h) {
      this.canvas.width = w;
      this.canvas.height = h;
      if (this.renderer) this.renderer.resize(w, h);
      this.jumpNeedsFrame = true;
    }
    this.syncDockOverflow();
  }

  hasRoomForOnePanel() {
    return window.innerWidth < MOBILE_DRAWER_MAX_WIDTH || this.phone.matches;
  }

  syncDockOverflow() {
    const dock = document.getElementById("dock");
    if (!dock) return;
    const atEnd = dock.scrollLeft + dock.clientWidth >= dock.scrollWidth - 2;
    dock.classList.toggle("is-overflowing", dock.scrollWidth > dock.clientWidth + 1 && !atEnd);
  }

  setupLabTabs() {
    const tablist = document.querySelector(".lab-tabs");
    if (!tablist) return;
    const tabs = [...tablist.querySelectorAll('[role="tab"]')];
    const panels = [...document.querySelectorAll('#controls-body [role="tabpanel"]')];

    const activate = (tab, { moveFocus = false } = {}) => {
      const target = tab.dataset.tab;
      for (const t of tabs) {
        const sel = t === tab;
        t.setAttribute("aria-selected", String(sel));
        t.toggleAttribute("focusgroupstart", sel);
        if (!("focusGroup" in HTMLElement.prototype)) {
          t.tabIndex = sel ? 0 : -1;
        }
      }
      for (const p of panels) {
        const match = p.dataset.panel === target;
        if (match) {
          p.hidden = false;
        } else {
          p.hidden = "until-found";
        }
      }
      if (moveFocus) tab.focus();
    };

    for (const t of tabs) {
      t.addEventListener("click", () => activate(t));
    }

    for (const p of panels) {
      p.addEventListener("beforematch", () => {
        const matchTab = tabs.find((t) => t.dataset.tab === p.dataset.panel);
        if (matchTab) activate(matchTab);
      });
    }

    // Keyboard arrow navigation when native focusgroup isn't present (selection follows focus)
    if (!("focusGroup" in HTMLElement.prototype)) {
      tabs.forEach((t, i) => {
        t.tabIndex = i === 0 ? 0 : -1;
      });
      tablist.addEventListener("keydown", (e) => {
        const idx = tabs.indexOf(document.activeElement);
        if (idx < 0) return;
        let next = -1;
        if (e.key === "ArrowRight") next = (idx + 1) % tabs.length;
        else if (e.key === "ArrowLeft") next = (idx - 1 + tabs.length) % tabs.length;
        else if (e.key === "Home") next = 0;
        else if (e.key === "End") next = tabs.length - 1;
        if (next >= 0) {
          e.preventDefault();
          activate(tabs[next], { moveFocus: true });
        }
      });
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
      this.audio?.setSuspended(document.hidden);
      if (!document.hidden) {
        this.lastFrameTime = performance.now();
        this.syncWakeLockOnVisible();
      }
    });

    this.setupLabTabs();

    const controls = document.getElementById("controls");
    const toggleBtn = document.getElementById("controls-toggle");
    const closeBtn = document.getElementById("controls-close");
    const isPanelOpen = () => controls && !controls.classList.contains("collapsed");

    const setPanelOpen = (open, { restoreFocus = false } = {}) => {
      if (!controls || !toggleBtn) return;
      const wasInside = controls.contains(document.activeElement);
      controls.classList.toggle("collapsed", !open);
      toggleBtn.setAttribute("aria-expanded", String(open));
      if (open) {
        this.hud.setFossilsOpen(false);
        if (this.hasRoomForOnePanel() && this.hud?.isInspectorOpen()) {
          this.clearInspection({ restoreFocus: false });
        }
        if (this.simulation) {
          this.hud?.updateShockButtons?.(this.simulation.get_shock_state());
        }
        this.revealUi();
      } else {
        this.pointerOverChrome = false;
        if (restoreFocus && wasInside) {
          toggleBtn.focus({ preventScroll: true });
        }
        this.scheduleUiHide();
      }
    };
    this.setPanelOpen = setPanelOpen;

    toggleBtn?.addEventListener("click", () => setPanelOpen(!isPanelOpen()));
    closeBtn?.addEventListener("click", () => setPanelOpen(false, { restoreFocus: true }));

    // Blur dock buttons after mouse clicks so focus doesn't permanently pin the dock open,
    // while keeping keyboard focus (:focus-visible, e.detail === 0) intact.
    const dockEl = document.getElementById("dock");
    dockEl?.addEventListener("click", (e) => {
      const btn = e.target instanceof Element ? e.target.closest("button") : null;
      if (btn && e.detail > 0) btn.blur();
    });
    dockEl?.addEventListener("scroll", () => this.syncDockOverflow(), { passive: true });
    this.syncDockOverflow();

    // Close Lab drawer when clicking outside it (except on the toggle button itself)
    document.addEventListener("pointerdown", (e) => {
      if (!isPanelOpen()) return;
      if (controls.contains(e.target) || toggleBtn.contains(e.target)) return;
      setPanelOpen(false, { restoreFocus: false });
    });

    // Warp toolbar & `+25 Gen` leap
    const warpBar = document.getElementById("warp-toolbar");
    installToolbarKeyboardFallback(warpBar);
    warpBar?.querySelectorAll("button[data-warp]").forEach((btn) => {
      btn.addEventListener("click", () => {
        const w = Number.parseInt(btn.dataset.warp || "1", 10);
        this.setWarp(w);
      });
    });

    document.getElementById("burst-evolve-btn")?.addEventListener("click", () => {
      this.startJump();
    });

    document.getElementById("ancestors-btn")?.addEventListener("click", () => {
      this.dropAncestors();
    });

    document.getElementById("dock-sound-btn")?.addEventListener("click", () => {
      this.toggleSound();
    });
    document.getElementById("lab-sound-btn")?.addEventListener("click", () => {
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
      this.transitionResetWorld(() => this.resetWorld());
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
    const colorBadge = document.getElementById("color-mode-badge");
    colorBtn?.addEventListener("click", () => {
      this.colorMode = (this.colorMode + 1) % LENS_NAMES.length;
      if (colorBadge) colorBadge.textContent = LENS_NAMES[this.colorMode];
      else colorBtn.textContent = "Lens: " + LENS_NAMES[this.colorMode];
      this.renderer?.set_color_mode(this.colorMode);
    });

    document.querySelectorAll(".shock-btn").forEach((btn) => {
      btn.addEventListener("click", () => {
        const kind = Number.parseInt(btn.dataset.shock || "0", 10);
        if (!this.simulation) return;
        this.simulation.trigger_shock(kind);
        this.audio?.shockCue(kind);
        this.hud?.updateShockButtons?.(this.simulation.get_shock_state());
        this.showToast(SHOCK_LABELS[kind] || "Selection event");
        this.refreshHud(true);
      });
    });

    document.getElementById("autopilot-toggle")?.addEventListener("change", (e) => {
      this.setAutoCamera(e.target.checked);
    });

    const volSlider = document.getElementById("volume-slider");
    const volVal = document.getElementById("volume-value");
    if (volSlider) {
      syncSliderVisual(volSlider);
      volSlider.addEventListener("input", (e) => {
        const v = Number.parseInt(e.target.value, 10) / 100;
        if (volVal) volVal.textContent = `${Math.round(v * 100)}%`;
        syncSliderVisual(volSlider);
        this.setVolume(v);
      });
      volSlider.addEventListener("dblclick", () => {
        const def = Number.parseInt(volSlider.dataset.default || "50", 10);
        volSlider.value = String(def);
        if (volVal) volVal.textContent = `${def}%`;
        syncSliderVisual(volSlider);
        this.setVolume(def / 100);
        this.showToast(`Volume reset to ${def}%`);
      });
    }

    // Physics sliders with visual fill sync + double-click reset to habitat default
    for (const s of PARAM_SLIDERS) {
      const el = document.getElementById(s.id);
      const label = document.getElementById(s.valId);
      if (!el) continue;
      syncSliderVisual(el);
      el.addEventListener("input", (e) => {
        const val = Number.parseFloat(e.target.value);
        if (label) label.textContent = val.toFixed(s.decimals);
        syncSliderVisual(el);
        this.simulation?.update_param(s.param, val);
      });
      el.addEventListener("dblclick", () => {
        const def = Number.parseFloat(el.dataset.default ?? el.value);
        el.value = String(def);
        if (label) label.textContent = def.toFixed(s.decimals);
        syncSliderVisual(el);
        this.simulation?.update_param(s.param, def);
        this.showToast(`${s.label} reset to ${def.toFixed(s.decimals)}`);
      });
    }

    // Visual optics sliders with visual fill sync + double-click reset to habitat default
    for (const s of VISUAL_SLIDERS) {
      const el = document.getElementById(s.id);
      const label = document.getElementById(s.valId);
      if (!el) continue;
      syncSliderVisual(el);
      el.addEventListener("input", (e) => {
        const val = Number.parseFloat(e.target.value);
        if (label) label.textContent = val.toFixed(s.decimals);
        syncSliderVisual(el);
        this.visual[s.key] = val;
        this.applyVisualParams();
      });
      el.addEventListener("dblclick", () => {
        const def = Number.parseFloat(el.dataset.default ?? el.value);
        el.value = String(def);
        if (label) label.textContent = def.toFixed(s.decimals);
        syncSliderVisual(el);
        this.visual[s.key] = def;
        this.applyVisualParams();
        this.showToast(`${s.label} reset to ${def.toFixed(s.decimals)}`);
      });
    }

    document.getElementById("share-seed-btn")?.addEventListener("click", () => this.shareSeed());
    document.getElementById("save-poster-btn")?.addEventListener("click", () => this.savePoster());
    this.setupSnapshots();
    this.setupWakeLock();
    this.setupCanvasInteraction(isPanelOpen, setPanelOpen);

    // Keyboard shortcuts
    window.addEventListener("keydown", (e) => {
      if (e.metaKey || e.ctrlKey || e.altKey) return;
      if (e.target && ["INPUT", "SELECT", "TEXTAREA"].includes(e.target.tagName)) return;
      if (this.jump) {
        if (e.key !== "Escape" && e.key !== " ") return;
        e.preventDefault();
        this.jump.stop();
        return;
      }

      const inOpenDrawer = Boolean(
        e.target instanceof Element &&
          e.target.closest("#controls, #fossil-drawer, #inspector-card, #shortcuts-popover, #then-now, #trace")
      );

      if (e.key === "h" || e.key === "H" || e.key === "l" || e.key === "L") {
        setPanelOpen(!isPanelOpen(), { restoreFocus: true });
      } else if (e.key === "?") {
        const popover = document.getElementById("shortcuts-popover");
        if (popover && typeof popover.togglePopover === "function") {
          e.preventDefault();
          popover.togglePopover();
        }
      } else if (e.key === "e" || e.key === "E") {
        this.hud.toggleFossils();
        this.revealUi();
      } else if (e.key === "g" || e.key === "G") {
        this.startJump();
      } else if (e.key === "b" || e.key === "B") {
        this.dropAncestors();
      } else if (e.key === "1") {
        this.setWarp(1);
      } else if (e.key === "4") {
        this.setWarp(4);
      } else if ((e.code === "Space" || e.key === " ") && !inOpenDrawer) {
        e.preventDefault();
        this.togglePause();
      } else if (e.key === "a" || e.key === "A") {
        this.setAutoCamera(!this.autoCamera);
      } else if (e.key === "f" || e.key === "F") {
        this.frameHabitat();
      } else if (e.key === "n" || e.key === "N") {
        this.newRandomSeed();
      } else if (e.key === "r" || e.key === "R") {
        this.transitionResetWorld(() => this.resetWorld());
        this.showToast("Restarted habitat");
      } else if (e.key === "m" || e.key === "M") {
        this.toggleSound();
      } else if (e.key === "ArrowUp" && !inOpenDrawer) {
        e.preventDefault();
        this.setVolume(this.volume + 0.05);
      } else if (e.key === "ArrowDown" && !inOpenDrawer) {
        e.preventDefault();
        this.setVolume(this.volume - 0.05);
      } else if (e.key === "Escape") {
        const popover = document.getElementById("shortcuts-popover");
        if (popover && popover.matches(":popover-open")) return;
        if (this.isCardOpen()) this.closeCards();
        else if (isPanelOpen()) setPanelOpen(false, { restoreFocus: true });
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
        const before = this.screenToWorld(e.clientX, e.clientY);
        const factor = Math.exp(-e.deltaY * 0.0012);
        this.camera.zoom = Math.min(Math.max(this.camera.zoom * factor, 0.55), 8.0);
        this.cameraTarget.zoom = this.camera.zoom;
        if (this.followInspected) return;
        // Keep the point under the pointer fixed while zooming.
        const after = this.screenToWorld(e.clientX, e.clientY);
        const half = WORLD_SIZE * 0.5;
        this.camera.x += (after.worldX - before.worldX) / half;
        this.camera.y -= (after.worldY - before.worldY) / half;
        this.cameraTarget.x = this.camera.x;
        this.cameraTarget.y = this.camera.y;
      },
      { passive: false }
    );

    const setHover = (e) => {
      this.hoverPoint = e?.pointerType === "mouse" && e.buttons === 0 ? { x: e.clientX, y: e.clientY } : null;
      this.refreshPeek();
    };
    this.canvas.addEventListener("pointermove", setHover, { passive: true });
    this.canvas.addEventListener("pointerdown", () => setHover(null), { passive: true });
    this.canvas.addEventListener("pointerleave", () => setHover(null), { passive: true });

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
        dismissedPanel = isPanelOpen() || this.isCardOpen();
        this.closeCards();
        wokeFromIdle = e.pointerType === "touch" && this.touchWokeFromIdle;
        this.touchWokeFromIdle = false;
        if (dismissedPanel) setPanelOpen(false, { restoreFocus: false });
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
        const worldBefore = this.screenToWorld(pinchMidX, pinchMidY);
        const factor = p.dist / Math.max(pinchDist, 1);
        const newZoom = Math.min(Math.max(this.camera.zoom * factor, 0.55), 8.0);
        this.camera.zoom = newZoom;
        this.cameraTarget.zoom = newZoom;
        const { x: scaleX, y: scaleY, rect, centre } = this.getAspectScale();
        const nx = (p.midX - rect.left) / Math.max(rect.width, 1);
        const ny = (p.midY - rect.top) / Math.max(rect.height, 1);
        const ndcX = nx * 2 - 1 - centre.x;
        const ndcY = 1 - ny * 2 - centre.y;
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
      if (e.type === "pointercancel" || moved || multiTouch || dismissedPanel || !this.simulation) {
        return;
      }

      const { worldX, worldY } = this.screenToWorld(e.clientX, e.clientY);
      const pan = this.getAudioPan(worldX);

      if (e.shiftKey) {
        cancelPendingFeed();
        this.simulation.bloom_at(worldX, worldY, 8);
        this.audio?.bloomChime(pan);
        this.showToast("Seeded protocell cluster");
        this.refreshHud(true);
        return;
      }

      // Generous touch tap-to-inspect hit radius on coarse pointers / phones
      const isCoarse =
        e.pointerType === "touch" || Boolean(window.matchMedia?.("(pointer: coarse)")?.matches);
      const pickRadius = Math.max(
        isCoarse ? 30 : 18,
        (isCoarse ? 52 : 34) / Math.max(this.camera.zoom, 0.6)
      );
      if (this.simulation.inspect_at(worldX, worldY, pickRadius)) {
        cancelPendingFeed();
        suppressDblClickUntil = Date.now() + 450;
        this.simulation.follow_family();
        this.focusSelection();
        if (window.innerWidth < SIDE_BY_SIDE_MIN_WIDTH) this.hud.setFossilsOpen(false);
        if (this.hasRoomForOnePanel()) setPanelOpen(false, { restoreFocus: false });
        this.refreshHud(true);
        this.revealUi();
        return;
      }

      if (this.highlightedClade()) {
        cancelPendingFeed();
        suppressDblClickUntil = Date.now() + 450;
        this.clearInspection({ restoreFocus: false });
      } else if (wokeFromIdle) {
        // The tap that brings the controls back never also feeds.
      } else if (e.pointerType === "touch") {
        this.simulation.drop_food(worldX, worldY);
        this.audio?.feedChime(pan);
      } else {
        cancelPendingFeed();
        this.pendingFeedTimer = setTimeout(() => {
          this.pendingFeedTimer = null;
          if (!this.simulation) return;
          this.simulation.drop_food(worldX, worldY);
          this.audio?.feedChime(this.getAudioPan(worldX));
        }, 220);
      }
    };

    this.canvas.addEventListener("pointerup", endPointer);
    this.canvas.addEventListener("pointercancel", endPointer);
    this.canvas.addEventListener("dblclick", (e) => {
      cancelPendingFeed();
      if (e.button !== 0 || !this.simulation || Date.now() < suppressDblClickUntil) return;
      const { worldX, worldY } = this.screenToWorld(e.clientX, e.clientY);
      this.simulation.bloom_at(worldX, worldY, 8);
      this.audio?.bloomChime(this.getAudioPan(worldX));
      this.showToast("Seeded protocell cluster");
      this.refreshHud(true);
    });
  }

  // -------------------------------------------------------------------------
  // Actions: Leap ahead (+25 Gen), Ancestors, Warp, Habitats
  // -------------------------------------------------------------------------
  startJump() {
    if (!this.simulation || this.jump) return;
    this.trace.close();
    if (this.paused) this.togglePause();
    this.setPanelOpen?.(false);
    this.hud.setFossilsOpen(false);
    this.clearInspection({ restoreFocus: false });
    this.simulation.clear_inspection();
    this.jump = new Jump(this.simulation);
    this.jumpNeedsFrame = true;
    this.notes.jumpStarted();
    this.thenNow.depart(this.jump.from);
    this.audio?.burstChime();
  }

  /** One frame of a leap. The tank holds still, so nothing strobes and the time goes to evolving. */
  advanceJump(now) {
    if (this.jumpNeedsFrame) {
      this.jumpNeedsFrame = false;
      this.renderCurrentFrame(now);
      return;
    }
    const over = this.jump.advance();
    this.thenNow.showGeneration(this.jump.generation);
    this.score.learn(this.simulation.get_chorus());
    if (over) this.landJump();
  }

  landJump() {
    const jump = this.jump;
    this.jump = null;
    this.simAccumulator = 0;
    this.renderer?.reset_trails();
    this.refreshHud(true);
    const summary = JSON.parse(this.simulation.jump_summary_json());
    this.jumpTunes = summary && this.score.tunesOf([summary.founder.clade_id, summary.typical.clade_id]);
    this.thenNow.arrive(describeJump(jump, summary), summary);
    if (this.soundOn) this.hearJumpTunes();
  }

  /** The family's tune as its founder had it, then as it is now. */
  async hearJumpTunes() {
    if (!this.soundOn) await this.toggleSound();
    if (!this.soundOn || !this.jumpTunes || !this.thenNow.isOpen) return;
    const spans = this.audio.playTunes(this.jumpTunes);
    if (spans) this.thenNow.followTunes(spans);
  }

  /** Abandon a leap, or any card, because the world is being replaced. */
  cancelJump() {
    this.jump = null;
    this.thenNow.cancel();
    this.trace.close();
  }

  isCardOpen() {
    return this.thenNow.isOpen || this.trace.isOpen;
  }

  closeCards() {
    this.thenNow.close();
    this.trace.close();
  }

  // -------------------------------------------------------------------------
  // The followed family
  // -------------------------------------------------------------------------
  /** Dim the tank around a creature the viewer has just chosen. */
  focusSelection() {
    this.clearInspectionSeq++;
    this.clearingInspection = false;
    this.inspectedId = 0;
    this.renderer?.set_focus_active?.(true);
  }

  /** Go to a creature that was chosen from the family notice, wherever it is in the tank. */
  goToChosen(found) {
    if (!found) return;
    this.closeCards();
    this.hideToast();
    this.focusSelection();
    this.followForNow();
    this.refreshHud(true);
    this.revealUi();
  }

  stopFollowingFamily() {
    this.simulation?.stop_following();
    this.refreshFamily();
  }

  refreshFamily() {
    if (!this.simulation || this.jump) return;
    this.family = JSON.parse(this.simulation.family_json());
    this.familyNotice.show(this.family);
  }

  /** When the selected creature dies, a relative takes its place: say so. */
  noticeHandover(inspected) {
    const id = inspected?.alive ? inspected.id : 0;
    if (id && this.inspectedId && id !== this.inspectedId && this.family) {
      this.showToast(describeHandover(this.family), NEWS_TOAST_MS);
    }
    this.inspectedId = id;
  }

  /** Lay out the selected creature's line, back to its founder. */
  traceBack() {
    const ancestry = this.simulation && JSON.parse(this.simulation.ancestry_json());
    if (!ancestry) return;
    const words = describeLine(ancestry);
    this.lineTunes = this.score.tunesAlong(words.lineages);
    this.hideToast();
    this.trace.open(words);
    if (this.soundOn) this.trace.hearAll();
  }

  /** Play some of the traced line's tunes, given by their place in it. */
  async hearLine(tunes) {
    if (!this.soundOn) await this.toggleSound();
    if (!this.soundOn || !this.trace.isOpen) return;
    const spans = this.audio.playTunes(tunes.map((i) => this.lineTunes[i]));
    if (spans) this.trace.followTunes(tunes, spans);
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

  transitionResetWorld(applyFn) {
    const veil = document.getElementById("transition-veil");
    const reduced = this.reducedMotionQuery?.matches;
    if (!veil || reduced) {
      applyFn();
      return;
    }
    const seq = ++this.transitionSeq;
    veil.classList.add("is-active");
    setTimeout(() => {
      if (seq !== this.transitionSeq) return;
      applyFn();
      requestAnimationFrame(() => {
        if (seq !== this.transitionSeq) return;
        veil.classList.remove("is-active");
      });
    }, 210);
  }

  switchHabitat(key) {
    if (key === "random") {
      this.newRandomSeed();
      return;
    }
    const spec = HABITATS[key] || HABITATS.tidal;
    this.habitatKey = HABITATS[key] ? key : "tidal";
    this.habitatMode = spec.habitat;
    this.seed = spec.seed;
    this.syncUrlParams();
    this.transitionResetWorld(() => this.resetWorld());
    this.showToast(spec.label);
  }

  newRandomSeed() {
    this.seed = randomSeed();
    const select = document.getElementById("scenario-select");
    if (select) select.value = this.habitatKey;
    this.syncUrlParams();
    this.transitionResetWorld(() => this.resetWorld());
    this.showToast(`New seed · ${this.seed}`);
  }

  resetWorld() {
    this.cancelJump();
    this.followInspected = false;
    this.pointerOverChrome = false;
    this.hud.setFollowState(false);
    this.hud.reset?.();
    this.score.reset();
    this.audio?.reset();
    this.notes.reset();
    this.createSimulation();
    this.applyHabitatSettings(this.habitatKey);
    this.renderer?.set_habitat_mode(this.habitatMode);
    this.syncVents();
    this.audio?.setHabitat(this.habitatMode);
    this.renderer?.reset_trails();
    this.camera = { zoom: DEFAULT_ZOOM, x: 0, y: 0 };
    this.cameraTarget = { zoom: DEFAULT_ZOOM, x: 0, y: 0 };
    this.shockDimVisual = 0;
    this.shockMutagenVisual = 0;
    this.clearInspectionSeq++;
    this.clearingInspection = false;
    this.renderer?.set_focus_active?.(false);
    this.refreshHud(true);
  }

  setupSnapshots() {
    this.snapshotIndexKey = "evo:snapshots:v1";
    this.snapshotPrefix = "evo:snapshot:v1:";
    this.maxSnapshots = 8;
    document.getElementById("snapshot-save-btn")?.addEventListener("click", () => this.saveBookmark());
    document.getElementById("snapshot-export-btn")?.addEventListener("click", () => this.exportSnapshotFile());
    const importInput = document.getElementById("snapshot-import-input");
    document.getElementById("snapshot-import-btn")?.addEventListener("click", () => {
      importInput?.click();
    });
    importInput?.addEventListener("change", async () => {
      const file = importInput.files?.[0];
      importInput.value = "";
      if (!file) return;
      if (file.size > 8 * 1024 * 1024) {
        this.showToast("Snapshot exceeds 8 MB limit");
        return;
      }
      try {
        const text = await file.text();
        this.restoreSnapshotJson(text, file.name.replace(/\.json$/i, ""));
      } catch (err) {
        this.showToast(`Import failed: ${err?.message || err}`);
      }
    });
    this.renderSnapshotList();
  }

  readSnapshotIndex() {
    try {
      const raw = localStorage.getItem(this.snapshotIndexKey);
      const parsed = raw ? JSON.parse(raw) : [];
      return Array.isArray(parsed) ? parsed : [];
    } catch {
      return [];
    }
  }

  writeSnapshotIndex(list) {
    localStorage.setItem(this.snapshotIndexKey, JSON.stringify(list));
  }

  saveBookmark() {
    if (!this.simulation) return;
    let json = "";
    try {
      json = this.simulation.export_snapshot_json();
    } catch (err) {
      this.showToast(`Snapshot failed: ${err}`);
      return;
    }
    const id = `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`;
    const habNames = ["Tidal Pool", "Abyssal", "Open Pelagic", "Soup"];
    const habName = habNames[this.habitatMode] || "Habitat";
    const gen = this.simulation.get_max_generation();
    const pop = this.simulation.get_organism_count();
    const entry = {
      id,
      name: `${habName} · G${gen}`,
      sub: `${pop} orgs · seed ${this.seed}`,
      savedAt: Date.now(),
      bytes: json.length,
    };
    const list = this.readSnapshotIndex();
    try {
      localStorage.setItem(this.snapshotPrefix + id, json);
      list.unshift(entry);
      while (list.length > this.maxSnapshots) {
        const dropped = list.pop();
        if (dropped?.id) localStorage.removeItem(this.snapshotPrefix + dropped.id);
      }
      this.writeSnapshotIndex(list);
      this.renderSnapshotList();
      this.showToast(`Bookmarked ${entry.name}`);
    } catch {
      try {
        localStorage.removeItem(this.snapshotPrefix + id);
      } catch {}
      this.showToast("Storage full — export JSON or delete a bookmark");
    }
  }

  exportSnapshotFile() {
    if (!this.simulation) return;
    try {
      const json = this.simulation.export_snapshot_json();
      const habKeys = ["tidal", "abyss", "pelagic", "soup"];
      const hab = habKeys[this.habitatMode] || "evo";
      const gen = this.simulation.get_max_generation();
      const blob = new Blob([json], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `evo-${hab}-g${gen}-s${this.seed}.evo.json`;
      document.body.appendChild(a);
      a.click();
      a.remove();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
      this.showToast("Exported snapshot JSON");
    } catch (err) {
      this.showToast(`Export failed: ${err}`);
    }
  }

  restoreSnapshotJson(json, label = "snapshot") {
    let nextSim;
    try {
      nextSim = WebSimulation.from_snapshot_json(json);
    } catch (err) {
      this.showToast(`Invalid snapshot: ${err}`);
      return false;
    }
    if (this.pendingRestoreSim) {
      try {
        this.pendingRestoreSim.free();
      } catch {}
      this.pendingRestoreSim = null;
    }
    this.pendingRestoreSim = nextSim;
    this.transitionResetWorld(() => {
      const sim = this.pendingRestoreSim;
      this.pendingRestoreSim = null;
      if (!sim) return;
      this.cancelJump();
      if (this.simulation) this.simulation.free();
      this.simulation = sim;
      this.seed = Number(sim.get_seed()) || DEFAULT_SEED;
      this.habitatMode = sim.get_habitat_mode();
      const habKeys = ["tidal", "abyss", "pelagic", "soup"];
      this.habitatKey = habKeys[this.habitatMode] || "tidal";
      const select = document.getElementById("scenario-select");
      if (select) select.value = this.habitatKey;
      try {
        const cfg = JSON.parse(sim.get_config_json());
        const keyMap = {
          sunlight: "sunlight",
          nutrients: "nutrients",
          mutation: "mutation_scale",
          predation: "predation",
          currents: "current_strength",
        };
        for (const s of PARAM_SLIDERS) {
          const val = cfg[keyMap[s.key]];
          if (typeof val !== "number" || !Number.isFinite(val)) continue;
          const el = document.getElementById(s.id);
          const lbl = document.getElementById(s.valId);
          if (el) {
            el.value = String(val);
            syncSliderVisual(el);
          }
          if (lbl) lbl.textContent = val.toFixed(s.decimals);
        }
      } catch {}
      this.followInspected = false;
      this.hud.setFollowState(false);
      this.hud.reset?.();
      this.score.reset();
      this.audio?.reset();
      this.notes.reset();
      this.renderer?.set_habitat_mode(this.habitatMode);
      this.syncVents();
      this.audio?.setHabitat(this.habitatMode);
      this.renderer?.reset_trails();
      this.camera = { zoom: DEFAULT_ZOOM, x: 0, y: 0 };
      this.cameraTarget = { zoom: DEFAULT_ZOOM, x: 0, y: 0 };
      this.shockDimVisual = 0;
      this.shockMutagenVisual = 0;
      this.clearInspectionSeq++;
      this.clearingInspection = false;
      this.renderer?.set_focus_active?.(false);
      this.syncUrlParams();
      this.refreshHud(true);
      this.showToast(`Restored ${label}`);
    });
    return true;
  }

  renderSnapshotList() {
    const listEl = document.getElementById("snapshot-list");
    const emptyEl = document.getElementById("snapshot-empty");
    if (!listEl) return;
    const list = this.readSnapshotIndex();
    listEl.innerHTML = "";
    if (emptyEl) emptyEl.hidden = list.length > 0;
    for (const item of list) {
      const row = document.createElement("div");
      row.className = "snapshot-item";
      row.setAttribute("role", "listitem");

      const meta = document.createElement("div");
      meta.className = "snapshot-meta";
      const name = document.createElement("span");
      name.className = "snapshot-name";
      name.textContent = item.name || "Bookmark";
      const sub = document.createElement("span");
      sub.className = "snapshot-sub";
      sub.textContent = item.sub || "";
      meta.append(name, sub);

      const btns = document.createElement("div");
      btns.className = "snapshot-item-btns";
      const loadBtn = document.createElement("button");
      loadBtn.type = "button";
      loadBtn.className = "btn snapshot-load-btn";
      loadBtn.textContent = "Load";
      loadBtn.addEventListener("click", () => {
        try {
          const json = localStorage.getItem(this.snapshotPrefix + item.id);
          if (!json) {
            this.showToast("Bookmark data missing");
            return;
          }
          this.restoreSnapshotJson(json, item.name || "bookmark");
        } catch (err) {
          this.showToast(`Restore failed: ${err?.message || err}`);
        }
      });
      const delBtn = document.createElement("button");
      delBtn.type = "button";
      delBtn.className = "snapshot-del-btn";
      delBtn.setAttribute("aria-label", `Delete ${item.name || "bookmark"}`);
      delBtn.textContent = "×";
      delBtn.addEventListener("click", () => {
        try {
          localStorage.removeItem(this.snapshotPrefix + item.id);
          this.writeSnapshotIndex(this.readSnapshotIndex().filter((x) => x.id !== item.id));
        } catch {}
        this.renderSnapshotList();
      });
      btns.append(loadBtn, delBtn);
      row.append(meta, btns);
      listEl.append(row);
    }
  }

  applyHabitatSettings(key) {
    const spec = HABITATS[key] || HABITATS.tidal;
    for (const s of PARAM_SLIDERS) {
      const val = spec.params[s.key] ?? 1.0;
      const el = document.getElementById(s.id);
      const label = document.getElementById(s.valId);
      if (el) {
        el.dataset.default = String(val);
        el.value = String(val);
        el.title = `Double-click to reset to ${val.toFixed(s.decimals)}`;
        syncSliderVisual(el);
      }
      if (label) label.textContent = val.toFixed(s.decimals);
      this.simulation?.update_param(s.param, val);
    }
    if (spec.visual) {
      Object.assign(this.visual, spec.visual);
      for (const s of VISUAL_SLIDERS) {
        const el = document.getElementById(s.id);
        const label = document.getElementById(s.valId);
        const val = this.visual[s.key];
        if (el) {
          el.dataset.default = String(val);
          el.value = String(val);
          el.title = `Double-click to reset to ${val.toFixed(s.decimals)}`;
          syncSliderVisual(el);
        }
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
    const label = document.getElementById("pause-label");
    if (btn) {
      btn.setAttribute("aria-pressed", String(this.paused));
      btn.classList.toggle("active", this.paused);
    }
    if (label) label.textContent = this.paused ? "Resume" : "Pause";
    this.showToast(this.paused ? "Paused" : "Resumed");
  }

  /** Highlight a lineage, or stop highlighting it if it is already the only thing selected. */
  toggleClade(cid) {
    this.selectClade(cid === this.highlightedClade() ? 0 : cid);
  }

  /** The lineage the tank is dimmed around, or 0. A selection that is fading out no longer counts. */
  highlightedClade() {
    return this.clearingInspection || !this.simulation ? 0 : this.simulation.get_highlighted_clade();
  }

  selectClade(cid) {
    if (!this.simulation) return;
    if (!cid) {
      this.clearInspection({ restoreFocus: false });
      return;
    }
    this.clearInspectionSeq++;
    this.clearingInspection = false;
    // Looking at another lineage closes the inspector; its creature has not died.
    this.hud?.suppressNextDeathNotice?.();
    this.simulation.set_highlighted_clade(cid);
    this.renderer?.set_focus_active?.(true);
    this.refreshHud(true);
  }

  clearInspection({ restoreFocus = true } = {}) {
    if (!this.simulation) return;
    this.hud?.suppressNextDeathNotice?.();
    if (this.followInspected && this.viewBeforeFollow) this.cameraTarget = this.viewBeforeFollow;
    this.viewBeforeFollow = null;
    this.setFollowInspected(false);
    this.pointerOverChrome = false;
    this.audio?.setSolo(null);
    this.renderer?.set_focus_active?.(false);
    if (this.reducedMotionQuery?.matches) {
      this.clearInspectionSeq++;
      this.clearingInspection = false;
      this.simulation.clear_inspection();
    } else {
      const seq = ++this.clearInspectionSeq;
      this.clearingInspection = true;
      setTimeout(() => {
        if (seq !== this.clearInspectionSeq) return;
        this.simulation?.clear_inspection();
        this.clearingInspection = false;
      }, 290);
    }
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

  /** A phone shows a creature from close by, then goes back to where the viewer was. */
  followForNow() {
    if (!this.followInspected) this.viewBeforeFollow = { ...this.cameraTarget };
    this.setFollowInspected(true);
  }

  setFollowInspected(on) {
    this.followInspected = Boolean(on);
    if (this.followInspected) {
      this.setAutoCamera(false, true);
      if (this.cameraTarget.zoom < 2.2) this.cameraTarget.zoom = FOLLOW_ZOOM;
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
  syncSoundUi() {
    const dockBtn = document.getElementById("dock-sound-btn");
    const labBtn = document.getElementById("lab-sound-btn");
    const volRow = document.getElementById("volume-row");

    dockBtn?.setAttribute("aria-pressed", String(this.soundOn));
    dockBtn?.setAttribute(
      "title",
      this.soundOn ? "Mute generative sound (M)" : "Enable generative sound (M)"
    );
    if (labBtn) {
      labBtn.setAttribute("aria-pressed", String(this.soundOn));
      labBtn.textContent = this.soundOn ? "On · Mute" : "Muted · Enable";
    }
    volRow?.classList.toggle("is-muted", !this.soundOn);
  }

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
    const wantOn = !this.soundOn;
    if (!wantOn) {
      this.soundOn = false;
      this.audio?.setSolo(null);
      if (this.audio) {
        try {
          await this.audio.setEnabled(false);
        } catch {}
      }
      this.notes.showBand([]);
      this.syncSoundUi();
      this.showToast("Sound muted");
      return;
    }

    try {
      if (!this.audio) {
        this.audio = new AudioEngine(this.score);
        this.audio.setVolume(this.volume);
        this.audio.setHabitat(this.habitatMode);
        this.audioStarted = true;
      }
      // Flush accumulated simulation cues silently once before enabling sound
      // so unmuting never dumps a stale multi-cue burst fanfare!
      try {
        this.simulation?.audio_features?.();
      } catch {}
      await this.audio.setEnabled(true);
      if (this.audio.ctx && this.audio.ctx.state !== "running") {
        this.soundOn = false;
        this.syncSoundUi();
        this.showToast("Sound blocked by browser — tap again");
        return;
      }
      this.soundOn = true;
      this.syncSoundUi();
      this.audioUnlockCleanup?.();
      this.showToast("Sound on");
    } catch {
      this.soundOn = false;
      this.syncSoundUi();
      this.showToast("Audio unavailable");
    }
  }

  setVolume(level) {
    this.volume = Math.min(Math.max(level, 0), 1);
    const slider = document.getElementById("volume-slider");
    const val = document.getElementById("volume-value");
    if (slider) {
      slider.value = String(Math.round(this.volume * 100));
      syncSliderVisual(slider);
    }
    if (val) val.textContent = `${Math.round(this.volume * 100)}%`;
    this.audio?.setVolume(this.volume);
  }

  // -------------------------------------------------------------------------
  // Main Render & Simulation Loop
  // -------------------------------------------------------------------------
  renderCurrentFrame(now, interp = 1.0, dt = 0.016) {
    if (!this.simulation || !this.renderer) return;
    const shocks = this.simulation.get_shock_state();
    const targetDim = shocks[0] > 0 ? Math.min(1, shocks[0] / 40) : 0;
    const targetMutagen = shocks[1] > 0 ? Math.min(1, shocks[1] / 40) : 0;
    const damp = 1 - Math.exp(-Math.max(0.001, dt) * 2.4);
    this.shockDimVisual += (targetDim - this.shockDimVisual) * damp;
    this.shockMutagenVisual += (targetMutagen - this.shockMutagenVisual) * damp;
    if (Math.abs(this.shockDimVisual) < 0.001 && targetDim === 0) this.shockDimVisual = 0;
    if (Math.abs(this.shockMutagenVisual) < 0.001 && targetMutagen === 0) this.shockMutagenVisual = 0;
    this.renderer.set_shock_visuals(this.shockDimVisual, this.shockMutagenVisual);
    // Eased, so the light never jumps when a leap or a new world lands at another hour.
    this.nightVisual += (this.simulation.get_night() - this.nightVisual) * damp;
    this.renderer.set_night(this.nightVisual);
    this.simulation.sync_render_buffers();
    const elapsed = (now - this.startTime) / 1000;
    const { x: scaleX, y: scaleY, centre } = this.getAspectScale();
    this.renderer.render(
      this.simulation.cell_buffer_ptr(),
      this.simulation.cell_count(),
      this.simulation.body_buffer_ptr(),
      this.simulation.body_count(),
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
      this.camera.x + centre.x / (this.camera.zoom * scaleX),
      this.camera.y + centre.y / (this.camera.zoom * scaleY),
      elapsed
    );
    return shocks;
  }

  startRenderLoop() {
    this.lastFrameTime = performance.now();
    const tick = (now) => {
      if (this.fatalError) return;
      this.renderLoopId = requestAnimationFrame(tick);
      if (!this.simulation || !this.renderer) return;

      try {
        if (this.renderer.is_device_lost?.()) {
          this.fatalError = true;
          if (this.renderLoopId !== null) {
            cancelAnimationFrame(this.renderLoopId);
            this.renderLoopId = null;
          }
          this.audio?.setSuspended(true);
          this.showUnsupportedNotice({
            title: "Graphics context lost",
            body: "WebGPU reported that the graphics device was lost — often after a GPU reset, driver update, or sleep cycle.",
            hint: "Reload the page to restore the live microscopy tank.",
          });
          return;
        }

        const sinceLast = (now - this.lastFrameTime) / 1000;
        const dt = Math.min(sinceLast, 0.1);
        this.lastFrameTime = now;

        if (this.jump) {
          this.advanceJump(now);
          this.updateNarration(now, dt);
          return;
        }

        if (!this.paused) {
          const stepDt = 1 / (this.baseTPS * this.warp);
          this.simAccumulator = Math.min(this.simAccumulator + dt, stepDt * 8);
          let steps = 0;
          while (this.simAccumulator >= stepDt && steps < 8) {
            this.simAccumulator -= stepDt;
            steps++;
          }
          if (steps > 0) this.simulation.step_many(steps);
        }

        if (this.sharpness.frame(sinceLast)) this.resizeCanvas();
        this.updateCamera(now, dt);

        const interp = this.paused ? 1.0 : Math.min(1, this.simAccumulator * this.baseTPS * this.warp);
        const shocks = this.renderCurrentFrame(now, interp, dt);

        const controls = document.getElementById("controls");
        if (controls && !controls.classList.contains("collapsed") && now - this.lastShockUiUpdate >= 140) {
          this.lastShockUiUpdate = now;
          this.hud?.updateShockButtons?.(shocks);
        }

        if (now - this.lastHudUpdate >= (this.hud.isInspectorOpen() ? 90 : 280)) {
          this.lastHudUpdate = now;
          this.refreshHud(false);
        }

        this.updateNarration(now, dt);
      } catch (error) {
        this.fatalError = true;
        if (this.renderLoopId !== null) {
          cancelAnimationFrame(this.renderLoopId);
          this.renderLoopId = null;
        }
        this.audio?.setSuspended(true);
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
    if (!this.clearingInspection) {
      try {
        const raw = this.simulation.get_inspected_json();
        if (raw) inspected = JSON.parse(raw);
      } catch {}
    }
    this.refreshFamily();
    this.noticeHandover(inspected);
    this.hud.update({
      payload,
      highlightedClade: this.highlightedClade(),
      inspected,
    });
    const focus = this.highlightedClade();
    this.audio?.setSolo(focus ? { cladeId: focus, singerId: inspected?.alive ? inspected.id : 0 } : null);
  }

  /** Keep the soundscape listening, light up singers, and narrate what changes. */
  updateNarration(now, dt) {
    if (this.audio && this.soundOn) {
      if (now - this.lastAudioUpdate >= 160) {
        this.lastAudioUpdate = now;
        const halfWorld = WORLD_SIZE * 0.5;
        this.audio.update(this.simulation.audio_features(), this.simulation.get_chorus(), {
          zoom: this.camera.zoom,
          paused: this.paused || Boolean(this.jump),
          cameraX: -this.camera.x * halfWorld,
          halfWorld,
          night: this.simulation.get_night(),
          dimmed: this.simulation.get_shock_state()[0] > 0,
        });
        this.notes.showBand(this.audio.ensemble());
        const branch = this.audio.takeBranch();
        if (branch && !this.isCardOpen()) this.notes.tellBranch(branch, now);
      }
      for (const { id, cladeId, strength } of this.audio.takeSung()) {
        this.simulation.sing(id, strength);
        this.notes.pulse(cladeId, strength);
      }
    }
    if (now - this.lastTuning >= 250) {
      this.lastTuning = now;
      this.score.learn(this.simulation.get_chorus());
    }
    this.simulation.fade_voices(dt);
    if (now - this.lastFamily >= 500) {
      this.lastFamily = now;
      this.refreshFamily();
    }
    if (now - this.lastNarration >= 1000 && !this.paused && !this.jump && !this.isCardOpen()) {
      this.lastNarration = now;
      let payload = null;
      try {
        payload = JSON.parse(this.simulation.get_evolution_json());
      } catch {}
      this.notes.observe(
        now,
        this.simulation.get_chorus(),
        payload,
        this.simulation.get_max_generation(),
        this.simulation.get_step()
      );
    }
    if (now - this.lastPeek >= 120) {
      this.lastPeek = now;
      this.refreshPeek();
    }
  }

  /** Describe the creature under a resting mouse pointer. */
  refreshPeek() {
    const p = this.hoverPoint;
    let peek = null;
    if (p && !document.body.classList.contains("ui-idle") && !this.jump) {
      const { worldX, worldY } = this.screenToWorld(p.x, p.y);
      const raw = this.simulation.peek_at(worldX, worldY, 10 / Math.max(this.camera.zoom, 0.6));
      if (raw) peek = JSON.parse(raw);
    }
    this.canvas.classList.toggle("is-over-creature", Boolean(peek));
    this.notes.showLabel(peek, p?.x, p?.y);
  }

  updateCamera(now, dt = 1 / 60) {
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
    const safeDt = Math.max(0.001, Math.min(dt, 0.1));
    const panRate = this.followInspected ? 5.2 : this.autoCamera ? 1.45 : 7.2;
    const zoomRate = this.followInspected ? 3.8 : this.autoCamera ? 1.15 : 6.8;
    const kPan = reduced ? 1 : 1 - Math.exp(-safeDt * panRate);
    const kZoom = reduced ? 1 : 1 - Math.exp(-safeDt * zoomRate);
    this.camera.zoom += (this.cameraTarget.zoom - this.camera.zoom) * kZoom;
    this.camera.x += (this.cameraTarget.x - this.camera.x) * kPan;
    this.camera.y += (this.cameraTarget.y - this.camera.y) * kPan;
    this.updateCentre(kPan);
  }

  updateCentre(k) {
    const { width, height } = this.canvas.getBoundingClientRect();
    const card = this.phone.matches ? document.getElementById("inspector-card") : null;
    const panel = card && !card.hidden ? card.getBoundingClientRect() : null;
    const target = viewCentre({ width, height, zoom: this.cameraTarget.zoom, restZoom: DEFAULT_ZOOM, panel });
    if (!this.centre) this.centre = target;
    this.centre.x += (target.x - this.centre.x) * k;
    this.centre.y += (target.y - this.centre.y) * k;
  }

  getAspectScale() {
    const rect = this.canvas.getBoundingClientRect();
    const aspect = rect.width / Math.max(rect.height, 1);
    return {
      x: Math.min(1, 1 / aspect),
      y: Math.min(1, aspect),
      rect,
      centre: this.centre ?? { x: 0, y: 0 },
    };
  }

  screenToWorld(clientX, clientY) {
    const { x: scaleX, y: scaleY, rect, centre } = this.getAspectScale();
    const nx = (clientX - rect.left) / rect.width;
    const ny = (clientY - rect.top) / rect.height;
    const ndcX = nx * 2 - 1 - centre.x;
    const ndcY = 1 - ny * 2 - centre.y;
    const half = WORLD_SIZE * 0.5;
    const z = this.camera.zoom;
    return {
      worldX: (ndcX / (z * scaleX) - this.camera.x) * half,
      worldY: -(ndcY / (z * scaleY) - this.camera.y) * half,
    };
  }

  hideToast() {
    document.getElementById("status-toast")?.classList.remove("is-visible");
  }

  showToast(text, ms = TOAST_MS) {
    const el = document.getElementById("status-toast");
    if (!el || el.hidden) return;
    el.textContent = text;
    el.classList.add("is-visible");
    clearTimeout(this.toastTimer);
    this.toastTimer = setTimeout(() => {
      el.classList.remove("is-visible");
    }, ms);
  }

  async shareSeed() {
    this.syncUrlParams();
    try {
      await navigator.clipboard.writeText(window.location.href);
      this.showToast("Link copied. It starts this world from the beginning.");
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
    this.jump = null;
    this.thenNow?.cancel();
    this.trace?.close();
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
