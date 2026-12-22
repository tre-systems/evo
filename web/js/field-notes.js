// On-screen narration: the opening line, the naturalist's running notes, the band now
// playing, and the label that follows the pointer.

import { Naturalist } from "./naturalist.js?v=dev";
import { gatherLineages } from "./score.js?v=dev";

const NOTE_VISIBLE_MS = 11_000;
const INTRO_MS = 16_000;
// News waits until there has been time to read the opening line.
const INTRO_READING_MS = 9_000;
// The leap ahead is offered on screen early on, while the dock may still be undiscovered.
const OFFER_FROM_MS = 22_000;
const OFFER_UNTIL_MS = 120_000;

const el = (id) => document.getElementById(id);
const hueCss = (hue) => `hsl(${(hue * 360).toFixed(0)} 82% 64%)`;

export class FieldNotes {
  /** @param {{onSelectClade: (id:number)=>void, onListen: ()=>void, onJump: ()=>void}} actions */
  constructor({ onSelectClade, onListen, onJump }) {
    this.naturalist = new Naturalist({ touch: window.matchMedia?.("(pointer: coarse)")?.matches });
    this.onSelectClade = onSelectClade;
    this.region = el("field-notes");
    this.intro = el("field-intro");
    this.note = el("field-note");
    this.noteText = el("field-note-text");
    this.band = el("field-band");
    this.label = el("creature-label");
    this.offer = el("jump-offer");
    this.offer?.addEventListener("click", onJump);
    this.chips = new Map();
    el("intro-listen")?.addEventListener("click", () => {
      onListen();
      this.dismissIntro();
    });
    this.note?.addEventListener("click", () => {
      if (this.noteClade) this.onSelectClade(this.noteClade);
    });
  }

  /** Show the opening line once the tank is alive. */
  begin() {
    if (!this.region) return;
    this.region.hidden = false;
    this.introUntil = performance.now() + INTRO_READING_MS;
    this.introTimer = setTimeout(() => this.dismissIntro(), INTRO_MS);
    this.offerTimers = [
      setTimeout(() => this.showOffer(true), OFFER_FROM_MS),
      setTimeout(() => this.showOffer(false), OFFER_UNTIL_MS),
    ];
  }

  showOffer(visible) {
    if (this.offer) this.offer.hidden = !visible;
  }

  /** The viewer has found the leap, so stop offering it. */
  jumpStarted() {
    this.offerTimers?.forEach(clearTimeout);
    this.showOffer(false);
    this.dismissIntro();
    this.note?.classList.remove("is-visible");
    this.naturalist.leaptAhead();
  }

  dismissIntro() {
    clearTimeout(this.introTimer);
    this.introUntil = 0;
    this.intro?.classList.add("is-gone");
    if (this.intro) this.intro.inert = true;
  }

  reset() {
    this.naturalist.reset();
    this.note?.classList.remove("is-visible");
  }

  /** Called about once a second with the current world. */
  observe(now, chorus, payload, generation, tick) {
    if (this.naturalist.known && now < Math.max(this.introUntil ?? 0, this.quietUntil ?? 0)) return;
    const lineages = gatherLineages(chorus);
    const note = this.naturalist.observe(now / 1000, { lineages, payload, generation, tick });
    if (note) this.show(note);
  }

  show({ text, hue, cladeId }) {
    if (!this.note) return;
    this.dismissIntro();
    this.noteClade = cladeId ?? 0;
    this.note.disabled = !cladeId;
    this.note.title = cladeId ? "Highlight this lineage" : "";
    this.note.classList.toggle("has-hue", hue !== undefined);
    if (hue !== undefined) this.note.style.setProperty("--note-hue", hueCss(hue));
    this.noteText.textContent = text;
    this.note.classList.add("is-visible");
    clearTimeout(this.noteTimer);
    this.noteTimer = setTimeout(() => this.note.classList.remove("is-visible"), NOTE_VISIBLE_MS);
  }

  /** Say what the two tunes now playing are, and leave the words up while they sound. */
  tellBranch({ daughter, hue }, now) {
    this.show({ text: "A lineage has branched. First its parent's tune, then its own.", hue, cladeId: daughter });
    this.quietUntil = now + NOTE_VISIBLE_MS;
  }

  /** List the lineages now playing, one chip each. */
  showBand(parts) {
    if (!this.band) return;
    this.band.hidden = parts.length === 0;
    const wanted = new Set(parts.map((p) => p.cladeId));
    for (const [id, chip] of this.chips) {
      if (wanted.has(id)) continue;
      chip.remove();
      this.chips.delete(id);
    }
    for (const { cladeId, hue, instrument } of parts) {
      let chip = this.chips.get(cladeId);
      if (!chip) {
        chip = document.createElement("button");
        chip.type = "button";
        chip.className = "band-chip";
        chip.title = "Highlight the lineage playing this part";
        chip.addEventListener("click", () => this.onSelectClade(cladeId));
        this.band.append(chip);
        this.chips.set(cladeId, chip);
      }
      chip.style.setProperty("--note-hue", hueCss(hue));
      if (chip.textContent !== instrument) chip.textContent = instrument;
    }
  }

  /** Flash a lineage's chip as one of its notes sounds. */
  pulse(cladeId, strength) {
    const chip = this.chips.get(cladeId);
    chip?.animate?.([{ "--beat": strength }, { "--beat": 0 }], { duration: 700, easing: "ease-out" });
  }

  /** Label the creature under the pointer, or hide the label when `peek` is empty. */
  showLabel(peek, x, y) {
    if (!this.label) return;
    if (!peek) {
      this.label.hidden = true;
      return;
    }
    this.label.hidden = false;
    this.label.style.setProperty("--note-hue", hueCss(peek.hue));
    el("creature-label-role").textContent = peek.role;
    el("creature-label-gen").textContent = `gen ${peek.generation}`;
    el("creature-label-doing").textContent = `${peek.doing} · ${peek.diet}`;
    const { offsetWidth: w, offsetHeight: h } = this.label;
    const left = x + 18 + w > window.innerWidth ? x - 18 - w : x + 18;
    const top = y + 18 + h > window.innerHeight ? y - 18 - h : y + 18;
    this.label.style.transform = `translate(${Math.max(8, left)}px, ${Math.max(8, top)}px)`;
  }
}
