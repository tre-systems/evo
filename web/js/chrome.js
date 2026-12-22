// The controls around the tank: when they hide, the Lab drawer, and the dock.

import { setupToolbarKeys } from "./tabs.js";

const IDLE_MS = 3000;
const PINNING = ["#dock", "#controls", "#fossil-drawer", "#inspector-card"];

const el = (id) => document.getElementById(id);

/** Hides the controls when the viewer is only watching. */
export class IdleChrome {
  /** @param {() => boolean} isBusy whether something open should keep the controls up */
  constructor(isBusy) {
    this.isBusy = isBusy;
    this.isHeld = false;
    this.wokeByTouch = false;
    this.timer = null;
    for (const type of ["pointermove", "pointerdown", "wheel", "keydown"]) {
      window.addEventListener(type, (e) => this.reveal(e), { capture: true, passive: true });
    }
    for (const area of PINNING.map((s) => document.querySelector(s)).filter(Boolean)) {
      area.addEventListener("pointerenter", () => this.hold());
      area.addEventListener("pointerleave", () => this.letGo());
    }
  }

  get isIdle() {
    return document.body.classList.contains("ui-idle");
  }

  /** Whether the touch now down is the one that brought the controls back. Asked once per touch. */
  takeWake() {
    const woke = this.wokeByTouch;
    this.wokeByTouch = false;
    return woke;
  }

  reveal(e) {
    if (e?.type === "pointerdown") this.wokeByTouch = e.pointerType === "touch" && this.isIdle;
    document.body.classList.remove("ui-idle");
    this.scheduleHide();
  }

  scheduleHide() {
    clearTimeout(this.timer);
    this.timer = setTimeout(() => {
      if (!this.isHeld && !this.isBusy()) document.body.classList.add("ui-idle");
    }, IDLE_MS);
  }

  hold() {
    this.isHeld = true;
    clearTimeout(this.timer);
    document.body.classList.remove("ui-idle");
  }

  letGo() {
    this.isHeld = false;
    this.scheduleHide();
  }
}

/** The Lab drawer's opening and closing. */
export class Drawer {
  /** @param {{onOpen: () => void, onClose: () => void}} actions */
  constructor({ onOpen, onClose }) {
    this.onOpen = onOpen;
    this.onClose = onClose;
    this.panel = el("controls");
    this.button = el("controls-toggle");
    this.button.addEventListener("click", () => this.set(!this.isOpen));
    el("controls-close")?.addEventListener("click", () => this.set(false, { restoreFocus: true }));
    document.addEventListener("pointerdown", (e) => {
      if (this.isOpen && !this.panel.contains(e.target) && !this.button.contains(e.target)) this.set(false);
    });
  }

  get isOpen() {
    return !this.panel.classList.contains("collapsed");
  }

  set(open, { restoreFocus = false } = {}) {
    const wasInside = this.panel.contains(document.activeElement);
    this.panel.classList.toggle("collapsed", !open);
    this.button.setAttribute("aria-expanded", String(open));
    if (open) {
      this.onOpen();
      return;
    }
    if (restoreFocus && wasInside) this.button.focus({ preventScroll: true });
    this.onClose();
  }
}

/** Mark the dock when more of it lies off to the right. */
export function syncDockOverflow() {
  const dock = el("dock");
  if (!dock) return;
  const atEnd = dock.scrollLeft + dock.clientWidth >= dock.scrollWidth - 2;
  dock.classList.toggle("is-overflowing", dock.scrollWidth > dock.clientWidth + 1 && !atEnd);
}

/** @param {{jump: () => void, ancestors: () => void, warp: (times:number) => void, pause: () => void}} actions */
export function setupDock({ jump, ancestors, warp, pause }) {
  const dock = el("dock");
  // A mouse click should not leave focus behind, which would keep the dock up. Keyboard focus stays.
  dock?.addEventListener("click", (e) => {
    if (e.detail > 0) e.target.closest?.("button")?.blur();
  });
  dock?.addEventListener("scroll", syncDockOverflow, { passive: true });
  syncDockOverflow();
  const warpBar = el("warp-toolbar");
  setupToolbarKeys(warpBar);
  for (const button of warpBar?.querySelectorAll("button[data-warp]") ?? []) {
    button.addEventListener("click", () => warp(Number.parseInt(button.dataset.warp || "1", 10)));
  }
  el("burst-evolve-btn")?.addEventListener("click", jump);
  el("ancestors-btn")?.addEventListener("click", ancestors);
  el("pause")?.addEventListener("click", pause);
}
