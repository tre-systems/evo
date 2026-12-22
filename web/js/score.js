// The score: pure musical decisions with no Web Audio dependency.
//
// Lineages play their own tunes (`motifs.js`) over a shared harmony (`harmony.js`), and the piece
// moves through long sections with different players (`form.js`). Tunes are steps on a ladder of
// notes from the current harmonic field, so every lineage follows the harmony together.
//
// The writing follows Multivibrator's ambient pieces: long fields with close upper voices over
// a slow foundation, one running sequence at most, and everything else in augmentation.

import { Form } from "./form.js?v=dev";
import { HABITAT_MUSIC, ladderNote, transpose } from "./harmony.js?v=dev";
import { createMotif, mutateMotif } from "./motifs.js?v=dev";

export const SINGER_STRIDE = 9;
export const ROLE_NAMES = ["grazer", "producer", "swimmer", "sighted", "hunter", "armored"];
const MAX_PARTS = 4;
export const STEPS_PER_BAR = 8;
const BARS_PER_PHRASE = 4;
const STEPS_PER_PHRASE = STEPS_PER_BAR * BARS_PER_PHRASE;
// The cast changes only between phrases, and a seated lineage must be clearly outgrown to lose
// its place, so a tune is heard long enough to be recognized.
const PHRASES_PER_CAST = 2;
const INCUMBENT_BONUS = 0.12;
// At night the music thins without changing key: fewer lineages play, over a quieter pad.
const NIGHTFALL = 0.6;
const NIGHT_PARTS = 2;
const NIGHT_PAD_LEVEL = 0.7;
// Tension and the leading lineage's share are averaged over most of a minute, at about six
// readings a second, so a single hunt does not turn the harmony.
const SLOW = 0.0036;
const TENSE_ABOVE = 0.42;
const BRIGHT_BELOW = 0.3;
// A branch is told at most this often: the parent's tune for half a phrase, then the daughter's.
const BRANCH_EVERY_SEC = 120;
const BRANCH_INSTRUMENT = 0;

// How each instrument carries a tune, in the order of `INSTRUMENTS`: `stride` stretches the motif
// to that many eighth notes per step, `base` is its register, and `rest` is how often it falls
// silent, as one phrase in every `rest`.
const MANNERS = [
  { stride: 4, base: 57, rest: 2 }, // tape flute
  { stride: 4, base: 53, rest: 3 }, // tape choir
  { stride: 1, base: 48, rest: 4 }, // sequencer
  { stride: 3, base: 60, rest: 3 }, // vibraphone
  { stride: 6, base: 43, rest: 3 }, // tape cello
  { stride: 4, base: 52, rest: 2 }, // resonator
];

// What each role plays when its own instrument is taken, or is sitting this section out. Numbers
// are instrument indices, in `ROLE_NAMES` order. The sequence is handed out last.
const UNDERSTUDIES = [[3, 5, 1], [0, 3, 4], [1, 3, 5], [5, 0, 1], [5, 1, 0], [3, 4, 1]];

/** Summarise the living chorus into one entry per lineage, largest first. */
export function gatherLineages(chorus) {
  const byClade = new Map();
  const count = Math.floor((chorus?.length ?? 0) / SINGER_STRIDE);
  for (let i = 0; i < count; i++) {
    const o = i * SINGER_STRIDE;
    const id = chorus[o + 1];
    let c = byClade.get(id);
    if (!c) {
      c = { id, parent: chorus[o + 2], hue: chorus[o + 5], cells: 0, roles: new Array(6).fill(0), singers: [] };
      byClade.set(id, c);
    }
    c.cells += chorus[o + 7];
    c.roles[Math.max(0, Math.min(5, chorus[o + 6]))] += 1;
    c.singers.push({ id: chorus[o], x: chorus[o + 3], y: chorus[o + 4], activity: chorus[o + 8] });
  }
  return [...byClade.values()]
    .map((c) => ({
      ...c,
      share: c.singers.length / count,
      meanCells: c.cells / c.singers.length,
      role: c.roles.indexOf(Math.max(...c.roles)),
    }))
    .sort((a, b) => b.singers.length - a.singers.length || a.id - b.id);
}

export class Score {
  constructor(random = Math.random) {
    this.random = random;
    this.motifs = new Map();
    this.lineages = [];
    this.parts = [];
    this.featured = null;
    this.setHabitat(0);
  }

  setHabitat(mode) {
    this.habitat = HABITAT_MUSIC[mode] ?? HABITAT_MUSIC[0];
    this.stepSec = 60 / this.habitat.bpm / 2;
    this.form = new Form(this.stepSec * STEPS_PER_PHRASE);
    this.restart();
  }

  /** Begin the piece again, from its first section and its first chord. */
  restart() {
    this.step = 0;
    this.phrase = 0;
    this.form.restart();
    this.tension = null;
    this.lead = null;
    this.night = 0;
    this.resting = new Set();
    this.mode = "bright";
    // Each mood keeps its place, so returning to one carries on from where it stopped.
    this.places = { bright: 0, tense: 0 };
    this.field = this.fieldHere();
    this.met = new Set();
    this.branch = null;
    this.lastBranch = -Infinity;
  }

  /** The field at the current mood's place, in the section's key. */
  fieldHere() {
    const fields = this.habitat[this.mode];
    return transpose(fields[this.places[this.mode] % fields.length], this.habitat.keys[this.form.name]);
  }

  /** Forget every lineage, as when a new world is seeded. */
  reset() {
    this.motifs.clear();
    this.lineages = [];
    this.parts = [];
    this.featured = null;
    this.restart();
  }

  /** Founders have no parent (0) and compose afresh; everyone else varies what they inherit. */
  motifFor(clade, parent) {
    let motif = this.motifs.get(clade);
    if (!motif) {
      motif = !parent || parent === clade ? createMotif(clade) : mutateMotif(this.motifFor(parent, parent), clade);
      this.motifs.set(clade, motif);
    }
    return motif;
  }

  /** Learn each lineage's tune as it appears, so ancestry is known even if nobody is listening yet. */
  learn(chorus) {
    this.lineages = gatherLineages(chorus);
    // Clade ids grow over time, so ascending order tunes parents before their daughters.
    for (const l of [...this.lineages].sort((a, b) => a.id - b.id)) this.motifFor(l.id, l.parent);
  }

  /**
   * @param {ArrayLike<number>} chorus flat singer records from `get_chorus()`
   * @param {number} tension 0 (peace) to 1 (predators, a blotted-out sun)
   * @param {{cladeId:number, singerId:number}|null} featured inspected creature, given the solo
   * @param {number} night 0 (noon) to 1 (midnight)
   */
  listen(chorus, tension, featured = null, night = 0) {
    this.learn(chorus);
    this.night = night;
    const felt = Math.max(0, Math.min(1, tension));
    const lead = this.lineages[0]?.share ?? 0;
    this.tension = this.tension === null ? felt : this.tension + (felt - this.tension) * SLOW;
    this.lead = this.lead === null ? lead : this.lead + (lead - this.lead) * SLOW;
    const soloist = this.featured?.cladeId;
    this.featured = featured && this.lineages.some((l) => l.id === featured.cladeId) ? featured : null;
    this.refresh();
    if (this.parts.length === 0 || this.featured?.cladeId !== soloist) this.arrange();
  }

  /** Bring the seated parts up to date. A lineage that has died out falls silent. */
  refresh() {
    const living = new Map(this.lineages.map((l) => [l.id, l]));
    this.parts = this.parts
      .filter((p) => living.has(p.id))
      .map(({ id, seat, instrument, meanCells }) => ({ ...living.get(id), seat, instrument, meanCells }));
  }

  /** Choose which lineages are heard. A part that stays keeps its seat, instrument and register. */
  arrange() {
    const size = Math.max(this.form.section.parts, this.featured ? 1 : 0);
    const seated = new Map(this.parts.map((p) => [p.id, p]));
    const rank = (l) =>
      l.share + (seated.has(l.id) ? INCUMBENT_BONUS : 0) + (l.id === this.featured?.cladeId ? 9 : 0);
    const chosen = [...this.lineages].sort((a, b) => rank(b) - rank(a)).slice(0, size);
    const staying = chosen.filter((l) => seated.has(l.id)).map((l) => seated.get(l.id));
    const freeSeats = Array.from({ length: size }, (_, i) => i).filter((i) => !staying.some((p) => p.seat === i));
    const cast = this.castInstruments(chosen, staying);
    this.parts = chosen.map((l) => seated.get(l.id) ?? { ...l, seat: freeSeats.shift(), instrument: cast.get(l.id) });
  }

  /** Give newcomers instruments: their role's own if it is free, then a relative of it, then any. */
  castInstruments(chosen, staying) {
    const { players } = this.form.section;
    const taken = new Set(staying.map((p) => p.instrument));
    const cast = new Map(staying.map((p) => [p.id, p.instrument]));
    const choices = [(l) => [l.role], (l) => UNDERSTUDIES[l.role], () => [...players].reverse()];
    for (const choose of choices) {
      for (const l of chosen) {
        if (cast.has(l.id)) continue;
        const instrument = choose(l).find((i) => players.includes(i) && !taken.has(i));
        if (instrument === undefined) continue;
        cast.set(l.id, instrument);
        taken.add(instrument);
      }
    }
    return cast;
  }

  /** The tunes along one line of descent, given newest first, each varied from the one after it. */
  tunesAlong(line) {
    [...line].reverse().forEach((id, i, oldestFirst) => this.motifFor(id, oldestFirst[i - 1] ?? 0));
    return this.tunesOf(line);
  }

  /** The tunes of lineages already met. A founder composes its own if it was never heard. */
  tunesOf(clades) {
    return clades.map((id) => this.motifFor(id, 0));
  }

  /** What is sounding, for display. */
  ensemble() {
    return this.parts.map(({ id, hue, role, share, instrument }) => ({
      cladeId: id,
      hue,
      role: ROLE_NAMES[role],
      share,
      instrument,
    }));
  }

  /** Advance one eighth-note and return the musical events that fall on it. */
  advance() {
    const events = [];
    if (this.step % STEPS_PER_PHRASE === 0) events.push(...this.nextPhrase(this.step / STEPS_PER_PHRASE));
    for (const note of this.branch ? [this.branchNote()] : this.parts.map((p) => this.partNote(p))) {
      if (note) events.push(note);
    }
    this.step += 1;
    return events;
  }

  /** Breathe the pad and foundation again, moving the form, cast and harmony when they are due. */
  nextPhrase(phrase) {
    this.phrase = phrase;
    const isNewSection = phrase > 0 && this.form.advance(this.slowFacts());
    if (isNewSection) this.parts = [];
    if (isNewSection || phrase % PHRASES_PER_CAST === 0 || this.parts.length < this.form.section.parts) this.arrange();
    const isNight = this.night > NIGHTFALL;
    const heard = Math.min(this.form.entered(), isNight ? NIGHT_PARTS : MAX_PARTS);
    const bySeat = [...this.parts].sort((a, b) => a.seat - b.seat);
    this.resting = new Set(bySeat.slice(heard).map((p) => p.id));
    this.branch = this.findBranch();
    for (const p of this.parts) this.met.add(p.id);
    this.moveHarmony(phrase > 0, isNewSection);

    const seconds = this.stepSec * STEPS_PER_PHRASE;
    const level = this.form.padLevel() * (isNight ? NIGHT_PAD_LEVEL : 1);
    const events = [{ type: "pad", midis: this.field[1], mode: this.mode, seconds, level }];
    if (!this.form.isExposed()) events.push({ type: "bass", midi: this.field[0], seconds });
    return events;
  }

  slowFacts() {
    const bySeat = [...this.parts].sort((a, b) => a.seat - b.seat);
    return {
      lead: this.lead ?? 0,
      tension: this.tension ?? 0,
      leader: bySeat[0]?.id ?? null,
      living: new Set(this.lineages.map((l) => l.id)),
    };
  }

  /** Settle the mood, and move to its next field when this one has been held long enough. */
  moveHarmony(started, isNewSection) {
    const before = this.mode;
    if (this.tension > TENSE_ABOVE) this.mode = "tense";
    else if (this.tension < BRIGHT_BELOW) this.mode = "bright";
    // A branch compares two tunes, so the chord holds still beneath them.
    if (started && !this.branch && this.form.harmonyIsDue()) this.places[before] += 1;
    if (isNewSection || !this.branch) this.field = this.fieldHere();
  }

  /** A lineage that has just joined, whose parent has been heard, if one is due to be introduced. */
  findBranch() {
    if (this.form.phase !== "open" || this.featured) return null;
    if ((this.phrase - this.lastBranch) * STEPS_PER_PHRASE * this.stepSec < BRANCH_EVERY_SEC) return null;
    const daughter = this.parts.find((p) => !this.met.has(p.id) && p.parent !== p.id && this.met.has(p.parent));
    if (!daughter) return null;
    this.lastBranch = this.phrase;
    return { parent: daughter.parent, daughter: daughter.id, hue: daughter.hue };
  }

  /** The parent's tune, then the daughter's, on one instrument at one speed over one chord. */
  branchNote() {
    const half = STEPS_PER_PHRASE / 2;
    const at = this.step % STEPS_PER_PHRASE;
    const cladeId = at < half ? this.branch.parent : this.branch.daughter;
    const motif = this.motifs.get(cladeId);
    const degree = motif[at % half];
    if (degree === null || degree === undefined) return null;
    const lineage = this.lineages.find((l) => l.id === cladeId);
    const singer = lineage?.singers[at % lineage.singers.length];
    return {
      type: "note",
      lead: true,
      branch: at < half ? "parent" : "daughter",
      cladeId,
      singerId: singer?.id ?? 0,
      x: singer?.x ?? null,
      instrument: BRANCH_INSTRUMENT,
      midi: ladderNote(this.field[2], MANNERS[BRANCH_INSTRUMENT].base, degree),
      velocity: at % half === 0 ? 0.85 : 0.72,
      seconds: this.gapAfter(motif, at % half) * this.stepSec,
    };
  }

  /** Whether events in the tank should keep quiet, for a near-silence or a branch. */
  isHushed() {
    return this.form.phase === "still" || this.branch !== null;
  }

  partNote(part) {
    const solo = part.id === this.featured?.cladeId;
    const { base, rest, ...manner } = MANNERS[part.instrument];
    const stride = Math.max(1, manner.stride / (this.form.section.pace ?? 1));
    if (!solo && this.resting.has(part.id)) return null;
    // Each lineage withdraws for a phrase now and then, at a different time from the others.
    if (!solo && (this.phrase + part.seat + 1) % (rest + 1) === 0) return null;
    // Seats enter on different eighths, so slow voices overlap instead of striking together.
    const at = this.step - part.seat;
    if (at < 0 || at % stride !== 0) return null;

    const motif = this.motifs.get(part.id);
    const index = (at / stride) % motif.length;
    const degree = motif[index];
    if (degree === null || degree === undefined) return null;
    if (!solo && index !== 0 && this.random() < 0.1) return null;

    const singer = this.chooseSinger(part, solo);
    // Bigger bodies sing lower, as in nature.
    const register = Math.max(41, base + (part.meanCells > 7 ? -12 : 0));
    const presence = solo ? 1 : 0.5 + 0.5 * Math.min(1, part.share * 2.2);
    const duck = this.featured && !solo ? 0.45 : 1;
    const accent = index === 0 ? 1 : 0.76 + 0.12 * this.random();
    return {
      type: "note",
      lead: solo || (!this.featured && part.seat === 0),
      cladeId: part.id,
      singerId: singer.id,
      x: singer.x,
      instrument: part.instrument,
      midi: ladderNote(this.field[2], register, degree),
      velocity: Math.min(1, presence * accent * duck * (1 - part.seat * 0.07)),
      seconds: this.gapAfter(motif, index) * stride * this.stepSec,
    };
  }

  chooseSinger(part, solo) {
    if (solo) {
      const own = part.singers.find((s) => s.id === this.featured.singerId);
      if (own) return own;
    }
    return part.singers[Math.floor(this.random() * part.singers.length) % part.singers.length];
  }

  gapAfter(motif, index) {
    for (let g = 1; g <= motif.length; g++) {
      if (motif[(index + g) % motif.length] !== null) return g;
    }
    return motif.length;
  }

  /** A note of the current field for a cue, `step` rungs above `base`. */
  cueMidi(step, base = 60) {
    return ladderNote(this.field[2], base, step);
  }
}
