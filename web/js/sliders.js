// The Lab's sliders: their fill, their readout, and a double-click back to the habitat's default.

const el = (id) => document.getElementById(id);

const PERCENT = (value) => `${Math.round(value)}%`;
const TWO_PLACES = (value) => value.toFixed(2);

export class Slider {
  /** @param {{id:string, readout:string, label:string, percent?:boolean, onInput:(value:number)=>void, onReset:(text:string)=>void}} spec */
  constructor({ id, readout, label, percent = false, onInput, onReset }) {
    this.input = el(id);
    this.readout = el(readout);
    this.format = percent ? PERCENT : TWO_PLACES;
    if (!this.input) return;
    this.paint();
    this.input.addEventListener("input", () => {
      this.show(this.value);
      onInput(this.value);
    });
    this.input.addEventListener("dblclick", () => {
      // The input rounds to its step, so the default itself is what is passed on.
      const value = Number.parseFloat(this.input.dataset.default ?? this.input.value);
      this.show(value);
      onInput(value);
      onReset(`${label} reset to ${this.format(value)}`);
    });
  }

  get value() {
    return Number.parseFloat(this.input.value);
  }

  show(value) {
    if (this.readout) this.readout.textContent = this.format(value);
    if (!this.input) return;
    this.input.value = String(value);
    this.paint();
  }

  setDefault(value) {
    if (this.input) {
      this.input.dataset.default = String(value);
      this.input.title = `Double-click to reset to ${this.format(value)}`;
    }
    this.show(value);
  }

  /** Tell the stylesheet how full the track is and where the default lies. */
  paint() {
    const { input } = this;
    const min = Number.parseFloat(input.min || "0");
    const max = Number.parseFloat(input.max || "100");
    input.style.setProperty("--attr-min", String(min));
    input.style.setProperty("--attr-max", String(max));
    input.style.setProperty("--control-value", String(this.value));
    const tick = input.closest(".slider-wrap")?.querySelector(".slider-tick");
    if (!tick || input.dataset.default === undefined) return;
    const share = (Number.parseFloat(input.dataset.default) - min) / Math.max(0.0001, max - min);
    tick.style.setProperty("--default-pct", `${(Math.max(0, Math.min(1, share)) * 100).toFixed(2)}%`);
  }
}
