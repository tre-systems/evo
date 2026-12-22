// The Lab drawer: physics and optics sliders, lens, selection events and the habitat menu.

import { SimParam } from "../pkg/evo.js";
import { Slider } from "./sliders.js";
import { setupLabTabs } from "./tabs.js";

// `config` is the name of the same setting inside a saved world.
const PHYSICS = [
  { key: "sunlight", label: "Sunlight", param: SimParam.Sunlight, config: "sunlight" },
  { key: "nutrients", label: "Nutrients", param: SimParam.Nutrients, config: "nutrients" },
  { key: "mutation", label: "Mutation", param: SimParam.MutationScale, config: "mutation_scale" },
  { key: "predation", label: "Jaw Power", param: SimParam.Predation, config: "predation" },
  { key: "currents", label: "Currents", param: SimParam.CurrentStrength, config: "current_strength" },
];
const OPTICS = [
  { key: "glow", id: "glow", readout: "glow-value", label: "Bioluminescence" },
  { key: "trails", id: "trails", readout: "trails-value", label: "Fluid Wakes" },
  { key: "size", id: "creature-size", readout: "size-value", label: "Magnification" },
  { key: "brightness", id: "brightness", readout: "brightness-value", label: "Exposure" },
];
const LENS_NAMES = ["Anatomy", "Lineage", "Neural", "Energy"];
const SHOCK_LABELS = ["Solar dimming", "Dropped Gen-0 ancestors", "Mutagen pulse", "Feed plume released"];

const el = (id) => document.getElementById(id);
const onClick = (id, act) => el(id)?.addEventListener("click", act);

export class Lab {
  /** @param {object} app what the Lab can do: `setParam`, `setVisual`, `setLens`, `shock`, `cull`, `toast`, … */
  constructor(app) {
    this.app = app;
    this.lens = 0;
    this.visual = {};
    this.physics = PHYSICS.map((spec) => ({ ...spec, slider: this.physicsSlider(spec) }));
    this.optics = OPTICS.map((spec) => ({ ...spec, slider: this.opticsSlider(spec) }));
    setupLabTabs();
    this.wireButtons();
  }

  physicsSlider({ key, label, param }) {
    return new Slider({
      id: `param-${key}`,
      readout: `val-${key}`,
      label,
      onInput: (value) => this.app.setParam(param, value),
      onReset: this.app.toast,
    });
  }

  opticsSlider({ key, id, readout, label }) {
    const onInput = (value) => {
      this.visual[key] = value;
      this.app.setVisual(this.visual);
    };
    return new Slider({ id, readout, label, onInput, onReset: this.app.toast });
  }

  wireButtons() {
    const { app } = this;
    onClick("new-seed", app.newRandomSeed);
    onClick("reset", app.restartWorld);
    onClick("cull", app.cull);
    onClick("color-mode", () => this.nextLens());
    onClick("share-seed-btn", app.share);
    onClick("save-poster-btn", app.savePoster);
    el("scenario-select")?.addEventListener("change", (e) => app.switchHabitat(e.target.value));
    el("autopilot-toggle")?.addEventListener("change", (e) => app.setAutoCamera(e.target.checked));
    for (const button of document.querySelectorAll(".shock-btn")) {
      const kind = Number.parseInt(button.dataset.shock || "0", 10);
      button.addEventListener("click", () => app.shock(kind, SHOCK_LABELS[kind] ?? "Selection event"));
    }
  }

  nextLens() {
    this.lens = (this.lens + 1) % LENS_NAMES.length;
    el("color-mode-badge").textContent = LENS_NAMES[this.lens];
    this.app.setLens(this.lens);
  }

  showHabitat(key) {
    if (el("scenario-select")) el("scenario-select").value = key;
  }

  /** Set every slider to a habitat's own values, and make those the defaults. */
  applyHabitat({ params, visual }) {
    for (const { key, param, slider } of this.physics) {
      slider.setDefault(params[key]);
      this.app.setParam(param, params[key]);
    }
    this.visual = { ...visual };
    for (const { key, slider } of this.optics) slider.setDefault(visual[key]);
    this.app.setVisual(this.visual);
  }

  /** Show the physics a saved world was using. */
  showConfig(config) {
    for (const { config: name, slider } of this.physics) {
      if (Number.isFinite(config[name])) slider.show(config[name]);
    }
  }
}
