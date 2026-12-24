// Evo's page: boots the simulation, runs the frame loop, and joins the parts together.

import init, { initThreadPool, WebSimulation, WebGpuRenderer, init_panic_hook } from "../pkg/evo.js";
import { Camera, PACE } from "./camera.js";
import { Drawer, IdleChrome, setupDock, syncDockOverflow } from "./chrome.js";
import { describeHandover, describeLastDeath, describeLine } from "./family.js";
import { FamilyNotice } from "./family-notice.js";
import { FieldNotes } from "./field-notes.js";
import { EvolutionHud } from "./hud.js";
import { describeJump, Jump } from "./jump.js";
import { listenForKeys } from "./keys.js";
import { Lab } from "./lab.js";
import {
  hideToast,
  isNoWebGpuAdapter,
  messageOf,
  NEWS_TOAST_MS,
  NOTICES,
  showNotice,
  showToast,
  startupNotice,
} from "./notice.js";
import { Pointer } from "./pointer.js";
import { Score } from "./score.js";
import { Screen } from "./screen.js";
import { Snapshots } from "./snapshots.js";
import { SoundSwitch } from "./sound-switch.js";
import { ThenNow } from "./then-now.js";
import { TraceCard } from "./trace-card.js";
import { simulationThreads } from "./threads.js";
import { PHONE_QUERY, Sharpness } from "./viewport.js";
import { WakeLock } from "./wake-lock.js";
import { HABITATS, habitatKeyOf, randomSeed, urlForWorld, worldFromQuery, WORLD_SIZE } from "./worlds.js";

const TICKS_PER_SECOND = 30;
const MAX_WARP = 8;
const MAX_STEPS_PER_FRAME = 8;
const SIDE_BY_SIDE_MIN_WIDTH = 1360;
const MOBILE_DRAWER_MAX_WIDTH = 740;
const VEIL_MS = 210;
const FADE_OUT_MS = 290;
const AUTO_CUT_MS = 8000;
const WATCH_MS = 250;

// How often each part of the page is brought up to date, in milliseconds.
const EVERY = { sound: 160, tuning: 250, family: 500, news: 1000, peek: 120, shocks: 140, hud: 280, inspector: 90 };

const el = (id) => document.getElementById(id);
const parsed = (json) => (json ? JSON.parse(json) : null);

class EvoApp {
  constructor() {
    this.simulation = null;
    this.canvas = el("simulation-canvas");
    this.camera = new Camera();
    this.screen = new Screen({ create: () => WebGpuRenderer.create(this.canvas) });
    this.sharpness = new Sharpness();
    // The score outlives the audio engine, so it knows each lineage's ancestry when sound starts late.
    this.score = new Score();
    this.phone = window.matchMedia(PHONE_QUERY);
    this.reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");

    this.paused = false;
    this.warp = 1;
    this.simAccumulator = 0;
    this.startTime = performance.now();
    this.lastFrameTime = 0;
    this.lastRun = {};
    this.renderLoopId = null;

    // The leap ahead in progress (`+25 Gen`), if any
    this.jump = null;
    this.jumpNeedsFrame = false;
    this.jumpTunes = null;

    this.autoCamera = false;
    this.autoCameraIndex = 0;
    this.nextAutoCutTime = 0;
    this.followInspected = false;
    this.viewBeforeFollow = null;

    this.family = null;
    this.inspectedId = 0;
    this.hoverPoint = null;
    this.transitionSeq = 0;
    this.clearInspectionSeq = 0;
    this.clearingInspection = false;
    this.lastFocusBeforeOverlay = null;
  }

  /** The sound engine, once sound has been turned on. */
  get audio() {
    return this.sound?.engine ?? null;
  }

  get habitat() {
    return HABITATS[this.habitatKey];
  }

  get rect() {
    return this.canvas.getBoundingClientRect();
  }

  // -------------------------------------------------------------------------
  // Boot
  // -------------------------------------------------------------------------
  async init() {
    this.chrome = new IdleChrome(() => this.isBusy());
    this.createOverlays();
    Object.assign(this, worldFromQuery(window.location.search));
    if (!navigator.gpu) return showNotice(NOTICES.noWebGpu);
    if (!window.crossOriginIsolated || typeof SharedArrayBuffer !== "function") {
      return showNotice(NOTICES.notIsolated);
    }
    if (typeof navigator.gpu.requestAdapter === "function") {
      const adapter = await navigator.gpu.requestAdapter().catch(() => null);
      if (!adapter) return showNotice(NOTICES.noWebGpuAdapter);
    }
    try {
      await init();
      init_panic_hook();
      await initThreadPool(simulationThreads(navigator.hardwareConcurrency));
      this.resizeCanvas();
      this.createSimulation();
      await this.screen.build();
      this.createControls();
      this.dressWorld();
      this.lab.applyHabitat(this.habitat);
      this.refreshHud(true);
      this.startRenderLoop();
      this.liftCurtain();
    } catch (error) {
      if (await window.evoFetchMissing()) return;
      if (isNoWebGpuAdapter(error)) {
        console.warn("WebGPU adapter unavailable:", error);
        return this.halt(NOTICES.noWebGpuAdapter);
      }
      console.error("Failed to initialize:", error);
      window.evoReport?.(error);
      this.halt(startupNotice(error));
    }
  }

  liftCurtain() {
    const loading = el("loading");
    loading.classList.add("done");
    setTimeout(() => (loading.hidden = true), 480);
    this.notes.begin();
    document.body.dataset.evoReady = "1";
    sessionStorage.removeItem("evo:boot-attempts");
  }

  /** Everything laid over the tank that reports on it. */
  createOverlays() {
    this.hud = new EvolutionHud({
      onSelectClade: (cid) => this.selectClade(cid),
      onClearInspection: () => this.clearInspection(),
      onToggleFollow: () => this.setFollowInspected(!this.followInspected),
      onFossilsOpened: () => this.fossilsOpened(),
      onFossilsClosed: () => this.overlayClosed("fossil-drawer"),
      onInspectorOpened: () => this.inspectorOpened(),
      onSpecimenDied: () => this.specimenDied(),
    });
    this.notes = new FieldNotes({
      onSelectClade: (cid) => this.toggleClade(cid),
      onListen: () => this.sound && !this.sound.on && this.sound.toggle(),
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
    el("inspect-trace-btn")?.addEventListener("click", () => this.traceBack());
  }

  /** Everything the viewer can press, drag or type. */
  createControls() {
    this.sound = new SoundSwitch({
      score: this.score,
      habitat: () => this.habitat.habitat,
      // Drop the events that piled up in silence, so sound never opens with a burst of old news.
      beforeOn: () => this.simulation.audio_features(),
      onOff: () => this.notes.showBand([]),
      toast: showToast,
    });
    this.drawer = new Drawer({ onOpen: () => this.drawerOpened(), onClose: () => this.overlayClosed() });
    setupDock({
      jump: () => this.startJump(),
      ancestors: () => this.dropAncestors(),
      warp: (times) => this.setWarp(times),
      pause: () => this.togglePause(),
    });
    this.lab = new Lab(this.labActions());
    this.lab.showHabitat(this.habitatKey);
    this.snapshots = new Snapshots({
      simulation: () => this.simulation,
      seed: () => this.seed,
      restore: (json, label) => this.restoreWorld(json, label),
      toast: showToast,
    });
    new WakeLock();
    new Pointer(this.canvas, this.camera, this.pointerActions());
    listenForKeys(this);
    this.listenToWindow();
  }

  labActions() {
    return {
      toast: showToast,
      setParam: (param, value) => this.simulation.update_param(param, value),
      setVisual: (visual) => this.screen.setVisual(visual),
      setLens: (lens) => this.screen.setLens(lens),
      setAutoCamera: (on) => this.setAutoCamera(on),
      switchHabitat: (key) => this.switchHabitat(key),
      newRandomSeed: () => this.newRandomSeed(),
      restartWorld: () => this.restartWorld(),
      shock: (kind, label) => this.shock(kind, label),
      cull: () => this.cull(),
      share: () => this.shareSeed(),
      savePoster: () => this.savePoster(),
    };
  }

  pointerActions() {
    return {
      hover: (point) => {
        this.hoverPoint = point;
        this.refreshPeek();
      },
      takeOver: () => this.setAutoCamera(false, true),
      grab: () => {
        this.setAutoCamera(false, true);
        this.setFollowInspected(false);
      },
      isFollowing: () => this.followInspected,
      hasSelection: () => Boolean(this.highlightedClade()),
      deselect: () => this.clearInspection({ restoreFocus: false }),
      wokeByTouch: () => this.chrome.takeWake(),
      dismiss: () => this.dismissForTouch(),
      pick: (worldX, worldY, radius) => this.pick(worldX, worldY, radius),
      feed: (worldX, worldY) => {
        this.simulation.drop_food(worldX, worldY);
        this.audio?.feedChime(this.audio.worldToPan(worldX));
      },
      bloom: (worldX, worldY, size) => {
        this.simulation.bloom_at(worldX, worldY, size);
        this.audio?.bloomChime(this.audio.worldToPan(worldX));
        showToast("Added a cluster of simple cells");
        this.refreshHud(true);
      },
    };
  }

  listenToWindow() {
    window.addEventListener("resize", () => {
      this.resizeCanvas();
      if (window.innerWidth < SIDE_BY_SIDE_MIN_WIDTH && this.hud.isFossilsOpen() && this.hud.isInspectorOpen()) {
        this.hud.setFossilsOpen(false);
      }
    });
    document.addEventListener("visibilitychange", () => {
      this.audio?.setSuspended(document.hidden);
      if (!document.hidden) this.lastFrameTime = performance.now();
    });
  }

  resizeCanvas() {
    const scale = Math.min(window.devicePixelRatio || 1, 2) * this.sharpness.scale;
    const width = Math.max(1, Math.floor(window.innerWidth * scale));
    const height = Math.max(1, Math.floor(window.innerHeight * scale));
    if (this.canvas.width !== width || this.canvas.height !== height) {
      Object.assign(this.canvas, { width, height });
      this.screen.resize(width, height);
      this.jumpNeedsFrame = true;
    }
    syncDockOverflow();
  }

  // -------------------------------------------------------------------------
  // Worlds
  // -------------------------------------------------------------------------
  createSimulation() {
    this.simulation?.free();
    this.simulation = WebSimulation.with_seed_and_habitat(WORLD_SIZE, "", this.seed, this.habitat.habitat);
  }

  /** Draw and score the current habitat. */
  dressWorld() {
    this.screen.setHabitat(this.habitat.habitat, this.simulation.get_vents());
    this.audio?.setHabitat(this.habitat.habitat);
  }

  switchHabitat(key) {
    if (key === "random") return this.newRandomSeed();
    this.habitatKey = Object.hasOwn(HABITATS, key) ? key : habitatKeyOf(0);
    this.seed = this.habitat.seed;
    this.resetWorld();
    showToast(this.habitat.label);
  }

  newRandomSeed() {
    this.seed = randomSeed();
    this.lab.showHabitat(this.habitatKey);
    this.resetWorld();
    showToast(`New seed · ${this.seed}`);
  }

  restartWorld() {
    this.resetWorld();
    showToast("Restarted habitat");
  }

  resetWorld() {
    this.syncUrl();
    this.behindVeil(() => {
      this.leaveWorld();
      this.createSimulation();
      this.lab.applyHabitat(this.habitat);
      this.arriveInWorld();
    });
  }

  /** Replace the world with a saved one. */
  restoreWorld(json, label) {
    let restored;
    try {
      restored = WebSimulation.from_snapshot_json(json);
    } catch (err) {
      showToast(`Invalid snapshot: ${err}`);
      return;
    }
    this.pendingRestore?.free();
    this.pendingRestore = restored;
    this.behindVeil(() => {
      if (!this.pendingRestore) return;
      this.leaveWorld();
      this.simulation.free();
      this.simulation = this.pendingRestore;
      this.pendingRestore = null;
      this.habitatKey = habitatKeyOf(this.simulation.get_habitat_mode());
      this.seed = Number(this.simulation.get_seed()) || this.habitat.seed;
      this.lab.showHabitat(this.habitatKey);
      this.lab.showConfig(JSON.parse(this.simulation.get_config_json()));
      this.syncUrl();
      this.arriveInWorld();
      showToast(`Restored ${label}`);
    });
  }

  /** Let go of everything that belongs to the world now ending. */
  leaveWorld() {
    this.cancelJump();
    this.followInspected = false;
    this.chrome.isHeld = false;
    this.hud.setFollowState(false);
    this.hud.reset();
    this.score.reset();
    this.audio?.reset();
    this.notes.reset();
  }

  arriveInWorld() {
    this.dressWorld();
    this.camera.reset();
    this.screen.resetTrails();
    this.screen.clearShocks();
    this.clearInspectionSeq++;
    this.clearingInspection = false;
    this.screen.setFocus(false);
    this.refreshHud(true);
  }

  /** Change the world while the tank is briefly covered. */
  behindVeil(change) {
    if (this.reducedMotion.matches) return change();
    const veil = el("transition-veil");
    const seq = ++this.transitionSeq;
    veil.classList.add("is-active");
    setTimeout(() => {
      if (seq !== this.transitionSeq) return;
      change();
      requestAnimationFrame(() => {
        if (seq === this.transitionSeq) veil.classList.remove("is-active");
      });
    }, VEIL_MS);
  }

  syncUrl() {
    window.history.replaceState(null, "", urlForWorld(window.location.href, this));
  }

  async shareSeed() {
    this.syncUrl();
    try {
      await navigator.clipboard.writeText(window.location.href);
      showToast("Link copied. It starts this world from the beginning.");
    } catch {
      showToast(`Seed ${this.seed}`);
    }
  }

  savePoster() {
    try {
      this.draw(performance.now());
      const link = document.createElement("a");
      link.download = `evo-${this.habitatKey}-${this.seed}.png`;
      link.href = this.canvas.toDataURL("image/png");
      link.click();
      showToast("Saved microscopy poster");
    } catch {
      showToast("Poster export unavailable");
    }
  }

  // -------------------------------------------------------------------------
  // Pressures and time
  // -------------------------------------------------------------------------
  shock(kind, label) {
    this.simulation.trigger_shock(kind);
    this.audio?.shockCue(kind);
    this.hud.updateShockButtons(this.simulation.get_shock_state());
    showToast(label);
    this.refreshHud(true);
  }

  cull() {
    this.simulation.cull(0.5);
    this.audio?.cullPulse();
    showToast("Population bottleneck");
    this.refreshHud(true);
  }

  dropAncestors() {
    const added = this.simulation.reintroduce_ancestors(14);
    this.audio?.ancestorChime();
    showToast(`Dropped ${added} Gen-0 ancestors (gold ring)`);
    this.refreshHud(true);
  }

  setWarp(times) {
    this.warp = Math.max(1, Math.min(MAX_WARP, times));
    for (const button of document.querySelectorAll("#warp-toolbar button[data-warp]")) {
      button.setAttribute("aria-pressed", String(Number(button.dataset.warp) === this.warp));
    }
    showToast(this.warp === 1 ? "Real-time 1×" : `Evolution warp ${this.warp}×`);
  }

  togglePause() {
    this.paused = !this.paused;
    el("pause").setAttribute("aria-pressed", String(this.paused));
    el("pause").classList.toggle("active", this.paused);
    if (el("pause-label")) el("pause-label").textContent = this.paused ? "Resume" : "Pause";
    showToast(this.paused ? "Paused" : "Resumed");
  }

  // -------------------------------------------------------------------------
  // The leap ahead
  // -------------------------------------------------------------------------
  startJump() {
    if (this.jump) return;
    this.trace.close();
    if (this.paused) this.togglePause();
    this.drawer.set(false);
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
      this.draw(now);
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
    this.screen.resetTrails();
    this.refreshHud(true);
    const summary = parsed(this.simulation.jump_summary_json());
    this.jumpTunes = summary && this.score.tunesOf([summary.founder.clade_id, summary.typical.clade_id]);
    this.thenNow.arrive(describeJump(jump, summary), summary);
    if (this.sound.on) this.hearJumpTunes();
  }

  /** The family's tune as its founder had it, then as it is now. */
  async hearJumpTunes() {
    if (!this.sound.on) await this.sound.toggle();
    if (!this.sound.on || !this.jumpTunes || !this.thenNow.isOpen) return;
    const spans = this.audio.playTunes(this.jumpTunes);
    if (spans) this.thenNow.followTunes(spans);
  }

  /** Abandon a leap, or any card, because the world is being replaced. */
  cancelJump() {
    this.jump = null;
    this.thenNow.cancel();
    this.trace.close();
  }

  // -------------------------------------------------------------------------
  // Choosing a creature, and following its family
  // -------------------------------------------------------------------------
  /** Choose the creature under a tap, if there is one. */
  pick(worldX, worldY, radius) {
    if (!this.simulation.inspect_at(worldX, worldY, radius)) return false;
    this.simulation.follow_family();
    this.focusSelection();
    if (window.innerWidth < SIDE_BY_SIDE_MIN_WIDTH) this.hud.setFossilsOpen(false);
    if (this.hasRoomForOnePanel()) this.drawer.set(false);
    this.refreshHud(true);
    this.chrome.reveal();
    return true;
  }

  /** Dim the tank around a creature the viewer has just chosen. */
  focusSelection() {
    this.clearInspectionSeq++;
    this.clearingInspection = false;
    this.inspectedId = 0;
    this.screen.setFocus(true);
  }

  /** Go to a creature that was chosen from the family notice, wherever it is in the tank. */
  goToChosen(found) {
    if (!found) return;
    this.closeCards();
    hideToast();
    this.focusSelection();
    this.followForNow();
    this.refreshHud(true);
    this.chrome.reveal();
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
    this.hud.suppressNextDeathNotice();
    this.simulation.set_highlighted_clade(cid);
    this.screen.setFocus(true);
    this.refreshHud(true);
  }

  clearInspection({ restoreFocus = true } = {}) {
    if (!this.simulation) return;
    this.hud.suppressNextDeathNotice();
    if (this.followInspected && this.viewBeforeFollow) this.camera.target = this.viewBeforeFollow;
    this.viewBeforeFollow = null;
    this.setFollowInspected(false);
    this.chrome.isHeld = false;
    this.audio?.setSolo(null);
    this.screen.setFocus(false);
    this.fadeSelection();
    if (restoreFocus) this.restoreFocusIfInside("inspector-card");
    this.refreshHud(true);
    this.chrome.scheduleHide();
  }

  /** Let the dimming lift before the simulation forgets the selection. */
  fadeSelection() {
    const seq = ++this.clearInspectionSeq;
    if (this.reducedMotion.matches) {
      this.clearingInspection = false;
      this.simulation.clear_inspection();
      return;
    }
    this.clearingInspection = true;
    setTimeout(() => {
      if (seq !== this.clearInspectionSeq) return;
      this.simulation.clear_inspection();
      this.clearingInspection = false;
    }, FADE_OUT_MS);
  }

  specimenDied() {
    this.chrome.isHeld = false;
    this.restoreFocusIfInside("inspector-card");
    this.clearInspection({ restoreFocus: false });
    showToast(this.family?.ended ? describeLastDeath(this.family) : "Specimen died", NEWS_TOAST_MS);
  }

  stopFollowingFamily() {
    this.simulation?.stop_following();
    this.refreshFamily();
  }

  refreshFamily() {
    if (this.jump) return;
    this.family = JSON.parse(this.simulation.family_json());
    this.familyNotice.show(this.family);
  }

  /** When the selected creature dies, a relative takes its place: say so. */
  noticeHandover(inspected) {
    const id = inspected?.alive ? inspected.id : 0;
    if (id && this.inspectedId && id !== this.inspectedId && this.family) {
      showToast(describeHandover(this.family), NEWS_TOAST_MS);
    }
    this.inspectedId = id;
  }

  /** Lay out the selected creature's line, back to its founder. */
  traceBack() {
    const ancestry = this.simulation && parsed(this.simulation.ancestry_json());
    if (!ancestry) return;
    const words = describeLine(ancestry);
    this.lineTunes = this.score.tunesAlong(words.lineages);
    hideToast();
    this.trace.open(words);
    if (this.sound.on) this.trace.hearAll();
  }

  /** Play some of the traced line's tunes, given by their place in it. */
  async hearLine(tunes) {
    if (!this.sound.on) await this.sound.toggle();
    if (!this.sound.on || !this.trace.isOpen) return;
    const spans = this.audio.playTunes(tunes.map((i) => this.lineTunes[i]));
    if (spans) this.trace.followTunes(tunes, spans);
  }

  // -------------------------------------------------------------------------
  // The microscope
  // -------------------------------------------------------------------------
  /** A phone shows a creature from close by, then goes back to where the viewer was. */
  followForNow() {
    if (!this.followInspected) this.viewBeforeFollow = { ...this.camera.target };
    this.setFollowInspected(true);
  }

  setFollowInspected(on) {
    this.followInspected = Boolean(on);
    if (this.followInspected) {
      this.setAutoCamera(false, true);
      this.camera.comeClose();
    }
    this.hud.setFollowState(this.followInspected);
  }

  setAutoCamera(on, silent = false) {
    const changed = this.autoCamera !== on;
    this.autoCamera = on;
    if (on) this.setFollowInspected(false);
    const toggle = el("autopilot-toggle");
    if (toggle) toggle.checked = on;
    if (on) this.advanceAutoCamera(performance.now());
    if (!silent && changed) showToast(on ? "Autopilot microscope on" : "Autopilot off");
  }

  advanceAutoCamera(now) {
    this.camera.frame(...this.simulation.get_hotspot_focus(this.autoCameraIndex++));
    this.nextAutoCutTime = now + AUTO_CUT_MS;
  }

  frameHabitat() {
    this.setAutoCamera(false, true);
    this.setFollowInspected(false);
    this.camera.goHome();
  }

  updateCamera(now, dt) {
    if (this.followInspected) {
      const at = this.simulation.get_selected_position();
      if (at?.length === 2) this.camera.lookAt(at[0], at[1]);
      else this.setFollowInspected(false);
    } else if (this.autoCamera && now >= this.nextAutoCutTime) {
      this.advanceAutoCamera(now);
    }
    const pace = this.followInspected ? PACE.follow : this.autoCamera ? PACE.auto : PACE.hand;
    const card = this.phone.matches && this.hud.isInspectorOpen() ? el("inspector-card") : null;
    const panel = card?.getBoundingClientRect() ?? null;
    this.camera.glide(dt, pace, { rect: this.rect, panel, reducedMotion: this.reducedMotion.matches });
  }

  /** Describe the creature under a resting mouse pointer. */
  refreshPeek() {
    const p = this.hoverPoint;
    let peek = null;
    if (p && !this.chrome.isIdle && !this.jump) {
      const { worldX, worldY } = this.camera.toWorld(this.rect, p.x, p.y);
      peek = parsed(this.simulation.peek_at(worldX, worldY, 10 / Math.max(this.camera.zoom, 0.6)));
    }
    this.canvas.classList.toggle("is-over-creature", Boolean(peek));
    this.notes.showLabel(peek, p?.x, p?.y);
  }

  // -------------------------------------------------------------------------
  // Panels
  // -------------------------------------------------------------------------
  hasRoomForOnePanel() {
    return window.innerWidth < MOBILE_DRAWER_MAX_WIDTH || this.phone.matches;
  }

  isBusy() {
    return Boolean(
      this.jump ||
        this.drawer?.isOpen ||
        this.hud.isFossilsOpen() ||
        this.hud.isInspectorOpen() ||
        el("shortcuts-popover")?.matches(":popover-open")
    );
  }

  isPanelOpen() {
    return this.drawer.isOpen;
  }

  setPanelOpen(open, options) {
    this.drawer.set(open, options);
  }

  drawerOpened() {
    this.hud.setFossilsOpen(false);
    if (this.hasRoomForOnePanel() && this.hud.isInspectorOpen()) this.clearInspection({ restoreFocus: false });
    this.hud.updateShockButtons(this.simulation.get_shock_state());
    this.chrome.reveal();
  }

  toggleFossils() {
    this.hud.toggleFossils();
    this.chrome.reveal();
  }

  fossilsOpened() {
    if (window.innerWidth < SIDE_BY_SIDE_MIN_WIDTH && this.hud.isInspectorOpen()) {
      this.clearInspection({ restoreFocus: false });
    }
    this.chrome.reveal();
  }

  overlayClosed(id = null) {
    this.chrome.isHeld = false;
    if (id) this.restoreFocusIfInside(id);
    this.chrome.scheduleHide();
  }

  inspectorOpened() {
    const active = document.activeElement;
    if (active instanceof HTMLElement && !el("inspector-card").contains(active)) {
      this.lastFocusBeforeOverlay = active;
    }
    if (window.innerWidth < SIDE_BY_SIDE_MIN_WIDTH) this.hud.setFossilsOpen(false);
    if (this.hasRoomForOnePanel()) this.drawer?.set(false);
    if (this.phone.matches) this.followForNow();
  }

  isCardOpen() {
    return this.thenNow.isOpen || this.trace.isOpen;
  }

  closeCards() {
    this.thenNow.close();
    this.trace.close();
  }

  /** Close what a touch on the water closes. Returns whether there was anything. */
  dismissForTouch() {
    const dismissed = this.drawer.isOpen || this.isCardOpen();
    this.closeCards();
    if (dismissed) this.drawer.set(false);
    return dismissed;
  }

  closeTopmost() {
    if (this.isCardOpen()) this.closeCards();
    else if (this.drawer.isOpen) this.drawer.set(false, { restoreFocus: true });
    else if (this.hud.isFossilsOpen()) this.hud.setFossilsOpen(false);
    else this.clearInspection();
  }

  /** Send keyboard focus back to where it was before a panel that is closing took it. */
  restoreFocusIfInside(id) {
    if (!el(id)?.contains(document.activeElement)) return;
    const before = this.lastFocusBeforeOverlay;
    const usable = before?.isConnected && !before.closest("[hidden]") ? before : el("dock-status-btn");
    if (usable && !usable.closest("[hidden]")) usable.focus({ preventScroll: true });
  }

  // -------------------------------------------------------------------------
  // The frame loop
  // -------------------------------------------------------------------------
  startRenderLoop() {
    this.lastFrameTime = performance.now();
    const tick = (now) => {
      this.renderLoopId = requestAnimationFrame(tick);
      try {
        if (this.screen.isReady && !this.screen.isLost()) this.frame(now);
      } catch (error) {
        console.error("Fatal simulation error:", error);
        window.evoReport?.(error);
        this.halt({ ...NOTICES.halted, detail: messageOf(error) });
      }
    };
    this.renderLoopId = requestAnimationFrame(tick);
    // A browser may stop giving out frames once the device behind the canvas is gone, so a timer looks.
    this.watchdog = setInterval(() => this.screen.isLost() && this.recoverScreen(), WATCH_MS);
  }

  frame(now) {
    const sinceLast = (now - this.lastFrameTime) / 1000;
    const dt = Math.min(sinceLast, 0.1);
    this.lastFrameTime = now;
    if (this.jump) {
      this.advanceJump(now);
    } else {
      if (!this.paused) this.step(dt);
      if (this.sharpness.frame(sinceLast)) this.resizeCanvas();
      this.updateCamera(now, dt);
      this.draw(now, dt, this.paused ? 1 : Math.min(1, this.simAccumulator * TICKS_PER_SECOND * this.warp));
      this.refreshPanels(now);
    }
    this.refreshSound(now, dt);
    this.refreshNotes(now);
  }

  /** Run the ticks that are due, letting time slip rather than falling ever further behind. */
  step(dt) {
    const tick = 1 / (TICKS_PER_SECOND * this.warp);
    this.simAccumulator = Math.min(this.simAccumulator + dt, tick * MAX_STEPS_PER_FRAME);
    let steps = 0;
    while (this.simAccumulator >= tick && steps < MAX_STEPS_PER_FRAME) {
      this.simAccumulator -= tick;
      steps++;
    }
    if (steps > 0) this.simulation.step_many(steps);
  }

  draw(now, dt = 0.016, interpolation = 1) {
    const seconds = (now - this.startTime) / 1000;
    this.screen.draw(this.simulation, this.camera.view(this.rect), { interpolation, seconds, dt });
  }

  /** Whether a part of the page is due for an update. */
  isDue(part, now, every = EVERY[part]) {
    if (now - (this.lastRun[part] ?? 0) < every) return false;
    this.lastRun[part] = now;
    return true;
  }

  refreshPanels(now) {
    if (this.drawer.isOpen && this.isDue("shocks", now)) {
      this.hud.updateShockButtons(this.simulation.get_shock_state());
    }
    if (this.isDue("hud", now, this.hud.isInspectorOpen() ? EVERY.inspector : EVERY.hud)) this.refreshHud(false);
  }

  refreshHud(force) {
    if (!force && this.chrome.isIdle && !this.hud.isInspectorOpen()) return;
    const inspected = this.clearingInspection ? null : parsed(this.simulation.get_inspected_json());
    this.refreshFamily();
    this.noticeHandover(inspected);
    const highlightedClade = this.highlightedClade();
    this.hud.update({ payload: parsed(this.simulation.get_evolution_json()), highlightedClade, inspected });
    const singerId = inspected?.alive ? inspected.id : 0;
    // `hud.update` may have cleared the selection, if its creature died.
    const solo = this.highlightedClade();
    this.audio?.setSolo(solo ? { cladeId: solo, singerId } : null);
  }

  /** Keep the soundscape listening, and light up whoever is singing. */
  refreshSound(now, dt) {
    if (this.sound.on) {
      if (this.isDue("sound", now)) this.updateScore(now);
      for (const { id, cladeId, strength } of this.audio.takeSung()) {
        this.simulation.sing(id, strength);
        this.notes.pulse(cladeId, strength);
      }
    }
    if (this.isDue("tuning", now)) this.score.learn(this.simulation.get_chorus());
    this.simulation.fade_voices(dt);
  }

  updateScore(now) {
    const halfWorld = WORLD_SIZE / 2;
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

  /** Narrate what changes. */
  refreshNotes(now) {
    if (this.isDue("family", now)) this.refreshFamily();
    if (!this.paused && !this.jump && !this.isCardOpen() && this.isDue("news", now)) {
      this.notes.observe(
        now,
        this.simulation.get_chorus(),
        parsed(this.simulation.get_evolution_json()),
        this.simulation.get_max_generation(),
        this.simulation.get_step()
      );
    }
    if (this.isDue("peek", now)) this.refreshPeek();
  }

  /** The graphics device is gone. The world is not: draw it again on a new one. */
  async recoverScreen() {
    console.warn("The graphics device was lost. Restarting it.");
    if (await this.screen.recover()) {
      this.lastFrameTime = performance.now();
      this.jumpNeedsFrame = true;
      showToast("Graphics restarted. Your world is intact.", NEWS_TOAST_MS);
    } else {
      window.evoReport?.(new Error("The graphics device could not be restarted"));
      this.halt(NOTICES.deviceGone);
    }
  }

  /** Stop for good, and say why. */
  halt(notice) {
    cancelAnimationFrame(this.renderLoopId);
    clearInterval(this.watchdog);
    this.cancelJump();
    this.audio?.setSuspended(true);
    showNotice(notice);
  }
}

if ("serviceWorker" in navigator) {
  window.addEventListener("load", () => {
    navigator.serviceWorker.register("/sw.js").catch(() => {});
  });
}

new EvoApp().init();
