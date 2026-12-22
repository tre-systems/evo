// The trace card: a creature's line laid out from itself back to its founder. Each step can be
// heard alone, or the whole line in order.

import { drawSpecimenAnatomy } from "./hud.js?v=dev";

const SPECIMEN_SIZE = { w: 116, h: 108 };
// Tails reach beyond the body, so leave room for them.
const TAIL_ROOM = 1.35;

const el = (id) => document.getElementById(id);

function textRow(className, text) {
  const row = document.createElement("span");
  row.className = className;
  row.textContent = text;
  return row;
}

export class TraceCard {
  /** @param {{onHear: (tunes: number[])=>void, onClose: ()=>void}} actions */
  constructor({ onHear, onClose }) {
    this.card = el("trace");
    this.line = el("trace-line");
    this.onHear = onHear;
    this.onClose = onClose;
    this.steps = [];
    this.timers = [];
    el("trace-close")?.addEventListener("click", () => this.close());
    el("trace-hear")?.addEventListener("click", () => this.hearAll());
  }

  get isOpen() {
    return Boolean(this.card && !this.card.hidden);
  }

  /** @param {object} words from `describeLine` */
  open(words) {
    this.returnFocus = document.activeElement;
    el("trace-title").textContent = words.title;
    el("trace-lead").textContent = words.lead;
    this.tuneCount = words.lineages.length;
    el("trace-hear").textContent = this.tuneCount > 1 ? "Hear the tune change" : "Hear its tune";
    const reach = TAIL_ROOM * Math.max(...words.steps.map(({ body }) => body.bounding_radius));
    this.steps = words.steps.map((step) => this.buildStep(step, reach));
    this.line.replaceChildren(...this.steps.map(({ item }) => item));
    this.card.hidden = false;
    this.line.scrollLeft = 0;
    el("trace-close").focus({ preventScroll: true });
  }

  /** Every body is drawn to one scale, so growth along the line is visible. */
  buildStep({ body, tune, generation, when, change }, reach) {
    const item = document.createElement("li");
    const button = document.createElement("button");
    button.type = "button";
    button.className = "trace-step";
    button.title = "Hear this lineage's tune";
    const canvas = document.createElement("canvas");
    canvas.setAttribute("aria-hidden", "true");
    button.append(canvas, textRow("trace-generation", generation), textRow("trace-when", when), textRow("trace-change", change));
    button.addEventListener("click", () => this.onHear([tune]));
    item.append(button);
    drawSpecimenAnatomy(canvas, { ...body, bounding_radius: reach }, { size: SPECIMEN_SIZE });
    return { item, button, tune };
  }

  hearAll() {
    this.onHear(Array.from({ length: this.tuneCount }, (_, i) => i));
  }

  /** Light the steps of each tune while it plays. `spans[i]` is `[startMs, endMs]` of `tunes[i]`. */
  followTunes(tunes, spans) {
    this.stopFollowing();
    tunes.forEach((tune, i) => {
      const sounding = this.steps.filter((step) => step.tune === tune);
      const light = (on) => () => {
        for (const { button } of sounding) button.classList.toggle("is-sounding", on);
        if (on) this.bringIntoView(sounding[0]?.item);
      };
      this.timers.push(setTimeout(light(true), spans[i][0]), setTimeout(light(false), spans[i][1]));
    });
  }

  bringIntoView(item) {
    if (!item) return;
    const left = item.offsetLeft - (this.line.clientWidth - item.offsetWidth) / 2;
    const still = window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches;
    this.line.scrollTo({ left, behavior: still ? "auto" : "smooth" });
  }

  stopFollowing() {
    this.timers.forEach(clearTimeout);
    this.timers = [];
    for (const { button } of this.steps) button.classList.remove("is-sounding");
  }

  close() {
    if (!this.isOpen) return;
    const hadFocus = this.card.contains(document.activeElement);
    this.stopFollowing();
    this.card.hidden = true;
    if (hadFocus && this.returnFocus?.isConnected) this.returnFocus.focus?.({ preventScroll: true });
    this.onClose();
  }
}
