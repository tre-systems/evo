// The tank's window: draws the simulation, and rebuilds itself if the graphics device is lost.
//
// Everything it has been told is remembered, so a new renderer picks up where the old one was.
// The world lives in the simulation and never notices.

import { WORLD_SIZE } from "./worlds.js";

// A driver reset takes a moment, so later attempts wait longer.
const RETRY_DELAYS_MS = [0, 400, 1200, 3000];
// A device that keeps failing is not worth fighting.
const MAX_LOSSES = 3;
const LOSS_WINDOW_MS = 60_000;
const SHOCK_FADE_TICKS = 40;

const shockLevel = (ticks) => (ticks > 0 ? Math.min(1, ticks / SHOCK_FADE_TICKS) : 0);

export class Screen {
  /** @param {{create: () => Promise<object>, wait?: (ms:number) => Promise<void>, clock?: () => number}} parts */
  constructor({ create, wait = (ms) => new Promise((r) => setTimeout(r, ms)), clock = () => performance.now() }) {
    this.create = create;
    this.wait = wait;
    this.clock = clock;
    this.renderer = null;
    this.losses = [];
    this.lens = 0;
    this.focus = false;
    this.habitat = 0;
    this.vents = null;
    this.visual = null;
    this.night = 0;
    this.clearShocks();
  }

  get isReady() {
    return this.renderer !== null;
  }

  isLost() {
    return this.isReady && this.renderer.is_device_lost();
  }

  async build() {
    const renderer = await this.create();
    renderer.set_habitat_mode(this.habitat);
    renderer.set_color_mode(this.lens);
    if (this.vents) renderer.set_vents(this.vents);
    if (this.focus) renderer.set_focus_active(true);
    this.renderer = renderer;
    if (this.visual) this.setVisual(this.visual);
  }

  /** Replace a lost renderer. Returns false when the device will not come back. */
  async recover() {
    const now = this.clock();
    this.losses = [...this.losses.filter((at) => now - at < LOSS_WINDOW_MS), now];
    this.renderer.free();
    this.renderer = null;
    if (this.losses.length > MAX_LOSSES) return false;
    for (const delay of RETRY_DELAYS_MS) {
      await this.wait(delay);
      try {
        await this.build();
        return true;
      } catch (error) {
        console.warn("The graphics device is not back yet:", error);
      }
    }
    return false;
  }

  setHabitat(mode, vents) {
    this.habitat = mode;
    this.vents = vents;
    this.renderer?.set_habitat_mode(mode);
    this.renderer?.set_vents(vents);
  }

  setLens(lens) {
    this.lens = lens;
    this.renderer?.set_color_mode(lens);
  }

  /** Dim the tank around the selection, or stop. */
  setFocus(on) {
    this.focus = on;
    this.renderer?.set_focus_active(on);
  }

  setVisual(visual) {
    this.visual = visual;
    this.renderer?.set_visual_params(visual.glow, visual.trails, visual.brightness, visual.size);
  }

  resize(width, height) {
    this.renderer?.resize(width, height);
  }

  resetTrails() {
    this.renderer?.reset_trails();
  }

  clearShocks() {
    this.dim = 0;
    this.mutagen = 0;
  }

  /** Ease the light, so it never jumps when a leap or a new world lands at another hour. */
  easeLight(simulation, dt) {
    const [dimTicks, mutagenTicks] = simulation.get_shock_state();
    const share = 1 - Math.exp(-Math.max(0.001, dt) * 2.4);
    const ease = (now, target) => {
      const next = now + (target - now) * share;
      return target === 0 && next < 0.001 ? 0 : next;
    };
    this.dim = ease(this.dim, shockLevel(dimTicks));
    this.mutagen = ease(this.mutagen, shockLevel(mutagenTicks));
    this.night = ease(this.night, simulation.get_night());
  }

  /** @param {{zoom:number, x:number, y:number}} view from `Camera.view` */
  draw(simulation, view, { interpolation, seconds, dt }) {
    if (!this.isReady) return;
    this.easeLight(simulation, dt);
    this.renderer.set_shock_visuals(this.dim, this.mutagen);
    this.renderer.set_night(this.night);
    simulation.sync_render_buffers();
    this.renderer.render(
      simulation.cell_buffer_ptr(),
      simulation.cell_count(),
      simulation.body_buffer_ptr(),
      simulation.body_count(),
      simulation.bond_buffer_ptr(),
      simulation.bond_count(),
      simulation.rock_buffer_ptr(),
      simulation.rock_count(),
      simulation.nutrient_buffer_ptr(),
      simulation.nutrient_count(),
      simulation.effect_buffer_ptr(),
      simulation.effect_count(),
      WORLD_SIZE,
      interpolation,
      view.zoom,
      view.x,
      view.y,
      seconds
    );
  }
}
