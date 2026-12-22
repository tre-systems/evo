// Turning sound on and off, and its volume. The engine is built the first time it is wanted.

import { AudioEngine } from "./audio.js";
import { Slider } from "./sliders.js";

const DEFAULT_VOLUME = 0.5;
// Keys that browsers do not count as a gesture that may start sound.
const NON_UNLOCKING_KEYS = new Set([
  "Escape", "Shift", "Control", "Alt", "Meta", "Tab", "CapsLock", "NumLock", "ScrollLock",
  "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight",
]);

const el = (id) => document.getElementById(id);

export class SoundSwitch {
  /** @param {{score: object, habitat: () => number, beforeOn: () => void, onOff: () => void, toast: (text:string) => void}} app */
  constructor({ score, habitat, beforeOn, onOff, toast }) {
    Object.assign(this, { score, habitat, beforeOn, onOff, toast });
    this.engine = null;
    this.on = false;
    this.volume = DEFAULT_VOLUME;
    this.slider = new Slider({
      id: "volume-slider",
      readout: "volume-value",
      label: "Volume",
      percent: true,
      onInput: (percent) => this.setVolume(percent / 100),
      onReset: toast,
    });
    for (const id of ["dock-sound-btn", "lab-sound-btn"]) el(id)?.addEventListener("click", () => this.toggle());
    this.show();
    this.resumeOnGesture();
  }

  show() {
    const dock = el("dock-sound-btn");
    dock?.setAttribute("aria-pressed", String(this.on));
    dock?.setAttribute("title", this.on ? "Mute generative sound (M)" : "Enable generative sound (M)");
    const lab = el("lab-sound-btn");
    lab?.setAttribute("aria-pressed", String(this.on));
    if (lab) lab.textContent = this.on ? "On · Mute" : "Muted · Enable";
    el("volume-row")?.classList.toggle("is-muted", !this.on);
  }

  /** If the browser holds sound back, the next touch or key press lets it go. */
  resumeOnGesture() {
    const listening = new AbortController();
    const resume = async (e) => {
      if (e.type === "keydown" && (e.repeat || NON_UNLOCKING_KEYS.has(e.key))) return;
      if (!this.on || !this.engine) return;
      await this.engine.setEnabled(true).catch(() => {});
      if (this.engine.ctx.state === "running") listening.abort();
    };
    for (const type of ["pointerdown", "keydown"]) {
      window.addEventListener(type, resume, { passive: true, signal: listening.signal });
    }
  }

  async toggle() {
    if (this.on) return this.turnOff();
    try {
      const blocked = !(await this.turnOn());
      this.toast(blocked ? "Sound blocked by browser — tap again" : "Sound on");
    } catch {
      this.on = false;
      this.toast("Audio unavailable");
    }
    this.show();
  }

  /** @returns {Promise<boolean>} whether the browser let it start */
  async turnOn() {
    if (!this.engine) {
      this.engine = new AudioEngine(this.score);
      this.engine.setVolume(this.volume);
      this.engine.setHabitat(this.habitat());
    }
    this.beforeOn();
    await this.engine.setEnabled(true);
    this.on = this.engine.ctx.state === "running";
    return this.on;
  }

  async turnOff() {
    this.on = false;
    this.engine?.setSolo(null);
    await this.engine?.setEnabled(false).catch(() => {});
    this.onOff();
    this.show();
    this.toast("Sound muted");
  }

  setVolume(level) {
    this.volume = Math.min(Math.max(level, 0), 1);
    this.slider.show(Math.round(this.volume * 100));
    this.engine?.setVolume(this.volume);
  }
}
