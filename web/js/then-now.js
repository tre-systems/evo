// The leap ahead on screen: a dimmed tank with a running count, then a card that sets the
// founder beside its typical descendant today.

import { drawSpecimenAnatomy } from "./hud.js?v=dev";

const SPECIMEN_SIZE = { w: 180, h: 168 };
// Tails reach beyond the body, so leave room for them.
const TAIL_ROOM = 1.35;

const el = (id) => document.getElementById(id);

export class ThenNow {
  /** @param {{onStop: ()=>void, onHear: ()=>void, onHistory: ()=>void, onClose: ()=>void}} actions */
  constructor({ onStop, onHear, onHistory, onClose }) {
    this.veil = el("jump-veil");
    this.count = el("jump-count");
    this.card = el("then-now");
    this.sides = [el("then-side"), el("now-side")];
    this.timers = [];
    this.onClose = onClose;
    el("jump-stop")?.addEventListener("click", onStop);
    el("then-now-hear")?.addEventListener("click", onHear);
    el("then-now-close")?.addEventListener("click", () => this.close());
    el("then-now-history")?.addEventListener("click", () => {
      this.close();
      onHistory();
    });
  }

  get isOpen() {
    return Boolean(this.card && !this.card.hidden);
  }

  /** Dim the tank and start counting. */
  depart(generation) {
    this.close();
    this.returnFocus = document.activeElement;
    this.veil.hidden = false;
    this.showGeneration(generation);
    el("jump-stop").focus({ preventScroll: true });
  }

  showGeneration(generation) {
    const text = String(generation);
    if (this.count.textContent !== text) this.count.textContent = text;
  }

  /** Lift the veil without a card, as when the world is replaced. */
  cancel() {
    if (this.veil) this.veil.hidden = true;
    this.close();
  }

  /** @param {object} words from `describeJump` @param {object|null} summary */
  arrive(words, summary) {
    this.veil.hidden = true;
    this.card.hidden = false;
    el("then-now-title").textContent = words.title;
    el("then-now-lead").textContent = words.lead;
    el("then-now-fact").textContent = words.fact;
    el("then-now-pair").hidden = !summary;
    el("then-now-hear").hidden = !summary;
    if (summary) this.showPair(words, summary);
    el("then-now-close").focus({ preventScroll: true });
  }

  /** Both bodies are drawn to one scale, so growth is visible. */
  showPair(words, { founder, typical }) {
    const bounding_radius = TAIL_ROOM * Math.max(founder.bounding_radius, typical.bounding_radius);
    [[words.then, founder], [words.now, typical]].forEach(([text, body], i) => {
      const side = this.sides[i];
      side.querySelector(".specimen-generation").textContent = text.generation;
      side.querySelector(".specimen-body").textContent = text.body;
      side.querySelector(".specimen-role").textContent = text.role;
      drawSpecimenAnatomy(side.querySelector("canvas"), { ...body, bounding_radius }, { size: SPECIMEN_SIZE });
    });
  }

  /** Light each side while its tune plays. `spans` holds `[startMs, endMs]` for then and now. */
  followTunes(spans) {
    this.stopFollowing();
    spans.forEach(([start, end], i) => {
      const light = (on) => () => this.sides[i].classList.toggle("is-sounding", on);
      this.timers.push(setTimeout(light(true), start), setTimeout(light(false), end));
    });
  }

  stopFollowing() {
    this.timers.forEach(clearTimeout);
    this.timers = [];
    for (const side of this.sides) side?.classList.remove("is-sounding");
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
