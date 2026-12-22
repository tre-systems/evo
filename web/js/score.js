// The score: pure musical decisions with no Web Audio dependency.
//
// Every lineage (clade) owns a short looping motif. A daughter lineage inherits its
// parent's motif with one or two mutations, so related creatures sing related tunes.
// Motifs are stored as steps on a ladder of notes from the current harmonic field, so every
// lineage follows the harmony together.
//
// The writing follows Multivibrator's ambient pieces: long fields with close upper voices over
// a slow foundation, one running sequence at most, and everything else in augmentation.

export const SINGER_STRIDE = 9;
export const ROLE_NAMES = ["grazer", "producer", "swimmer", "sighted", "hunter", "armored"];
const MAX_PARTS = 4;
const STEPS_PER_BAR = 8;
const BARS_PER_PHRASE = 4;
const PHRASES_PER_FIELD = 2;
// The foundation drops out and the pad recedes in one phrase of every four.
const PHRASES_PER_BREATH = 4;
// The cast changes only between phrases, and a seated lineage must be clearly outgrown to lose
// its place, so a tune is heard long enough to be recognized.
const PHRASES_PER_CAST = 2;
const INCUMBENT_BONUS = 0.12;
// At night the music thins without changing key: fewer lineages play, over a quieter pad.
const NIGHTFALL = 0.6;
const NIGHT_PARTS = 2;
const NIGHT_PAD_LEVEL = 0.7;

// A harmonic field is [bass, pad voices, notes the lineages may sing], all in MIDI. `bright` is
// heard while the ecosystem photosynthesizes in peace, `tense` while hunters are common or the
// sun is blotted out. Each habitat takes its harmony and pace from one or two released pieces.
export const HABITAT_MUSIC = [
  {
    name: "Tidal Pool", // The Lost Signal
    bpm: 72,
    bright: [
      [38, [57, 62, 65], [50, 57, 60, 62, 65]],
      [38, [58, 62, 65], [50, 53, 58, 62, 65]],
      [43, [58, 62, 67], [50, 55, 58, 62, 65]],
      [41, [57, 60, 65], [48, 53, 57, 60, 65]],
      [36, [55, 60, 64], [48, 55, 57, 60, 64]],
      [38, [57, 62, 64], [50, 57, 60, 62, 64]],
    ],
    tense: [
      [45, [57, 60, 64], [52, 57, 60, 64, 67]],
      [40, [55, 58, 62], [50, 52, 55, 58, 62]],
      [45, [58, 62, 64], [52, 57, 58, 62, 64]],
      [38, [58, 62, 65], [50, 53, 58, 62, 65]],
    ],
  },
  {
    name: "Abyssal Gradient", // Occlusion's open D, then Membrane's semitone and fifth
    bpm: 60,
    bright: [
      [38, [50, 57, 64], [50, 57, 62, 64]],
      [40, [52, 59, 62], [50, 52, 59, 62]],
      [38, [50, 57, 61], [50, 57, 61, 64]],
    ],
    tense: [
      [42, [54, 55, 61], [54, 55, 61]],
      [38, [50, 55, 61], [50, 55, 61]],
      [37, [49, 50, 56], [49, 50, 56]],
      [40, [52, 53, 59], [52, 53, 59]],
    ],
  },
  {
    name: "Open Pelagic", // Ship in Transit
    bpm: 54,
    bright: [
      [38, [50, 57, 64], [50, 52, 57, 62, 64]],
      [34, [50, 57, 65], [50, 53, 57, 62, 65]],
      [40, [55, 59, 66], [52, 55, 59, 62, 66]],
    ],
    tense: [
      [43, [58, 62, 69], [50, 55, 58, 62, 69]],
      [34, [57, 62, 65], [50, 53, 57, 62, 65]],
      [40, [55, 58, 62], [50, 52, 55, 58, 62]],
    ],
  },
  {
    name: "Primordial Soup", // Concentric Vibrations, then Valley's Phrygian shadow
    bpm: 60,
    bright: [
      [38, [53, 57, 60, 64], [50, 53, 57, 60, 64]],
      [41, [55, 57, 60, 64], [48, 53, 55, 57, 60]],
      [34, [53, 57, 60, 65], [50, 53, 57, 60, 65]],
      [43, [53, 57, 58, 62], [50, 55, 57, 58, 62]],
    ],
    tense: [
      [40, [52, 55, 59], [52, 55, 57, 59]],
      [41, [53, 57, 60], [52, 53, 57, 60]],
      [45, [52, 55, 59], [52, 55, 57, 59]],
      [47, [54, 57, 60], [52, 54, 57, 60]],
    ],
  },
];

// How each instrument carries a tune, in the order of `INSTRUMENTS`: `stride` stretches the motif
// to that many eighth notes per step, `base` is its register, and `rest` is how often it falls
// silent, as one phrase in every `rest`.
const MANNERS = [
  { stride: 4, base: 57, rest: 2 }, // tape flute
  { stride: 8, base: 53, rest: 3 }, // tape choir
  { stride: 1, base: 48, rest: 4 }, // sequencer
  { stride: 3, base: 60, rest: 3 }, // vibraphone
  { stride: 8, base: 43, rest: 3 }, // tape cello
  { stride: 4, base: 52, rest: 2 }, // resonator
];

// What each role plays when its own instrument is already taken, so lineages that live alike
// still sound apart. Numbers are instrument indices, in `ROLE_NAMES` order. Nobody stands in for
// the sequencer, so at most one sequence runs at a time.
const UNDERSTUDIES = [[3, 5, 1], [0, 3, 4], [1, 3, 5], [5, 0, 1], [5, 1, 0], [3, 4, 1]];

export function midiToHz(midi) {
  return 440 * Math.pow(2, (midi - 69) / 12);
}

/** Small deterministic generator so a lineage always sings the same tune. */
export function seededRandom(seed) {
  let s = (Math.imul(seed | 0, 0x9e3779b1) ^ 0x5bd1e995) >>> 0 || 1;
  return () => {
    s ^= s << 13;
    s >>>= 0;
    s ^= s >>> 17;
    s ^= s << 5;
    s >>>= 0;
    return s / 4294967296;
  };
}

/** A fresh motif: `null` is a rest, numbers are ladder steps. */
export function createMotif(seed) {
  const rnd = seededRandom(seed);
  const length = [6, 7, 8, 10, 12][Math.floor(rnd() * 5)];
  const steps = new Array(length).fill(null);
  let degree = Math.floor(rnd() * 5);
  steps[0] = degree;
  for (let i = 1; i < length; i++) {
    if (rnd() > (i % 2 === 0 ? 0.62 : 0.3)) continue;
    const leap = rnd() < 0.2 ? 3 : rnd() < 0.55 ? 1 : 2;
    degree += rnd() < (degree > 4 ? 0.25 : degree < 1 ? 0.8 : 0.5) ? leap : -leap;
    degree = Math.max(-2, Math.min(8, degree));
    steps[i] = degree;
  }
  if (steps.filter((s) => s !== null).length < 3) {
    steps[2] = steps[0] + 2;
    steps[4] = steps[0] + 1;
  }
  return steps;
}

/** The parent's motif with one or two audible changes. */
export function mutateMotif(parent, seed) {
  const rnd = seededRandom(seed ^ 0x3c6ef372);
  const steps = parent.slice();
  const edits = rnd() < 0.4 ? 2 : 1;
  for (let e = 0; e < edits; e++) {
    const i = 1 + Math.floor(rnd() * (steps.length - 1));
    if (steps[i] === null) {
      steps[i] = Math.max(-2, Math.min(8, (steps[0] ?? 0) + Math.floor(rnd() * 5) - 1));
    } else if (rnd() < 0.3 && steps.filter((s) => s !== null).length > 3) {
      steps[i] = null;
    } else {
      steps[i] = Math.max(-2, Math.min(8, steps[i] + (rnd() < 0.5 ? 1 : -1) * (rnd() < 0.6 ? 1 : 2)));
    }
  }
  if (rnd() < 0.22 && steps.length < 12) steps.push(null);
  return steps;
}

/** Note `step` rungs up a ladder built from `pitches`, starting near `baseMidi`. */
export function ladderNote(pitches, baseMidi, step) {
  const pcs = [...new Set(pitches.map((p) => (((p - baseMidi) % 12) + 12) % 12))].sort((a, b) => a - b);
  const n = pcs.length;
  return baseMidi + pcs[((step % n) + n) % n] + Math.floor(step / n) * 12;
}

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
    this.tension = 0;
    this.night = 0;
    this.resting = new Set();
    this.mode = "bright";
    this.setHabitat(0);
  }

  setHabitat(mode) {
    this.habitat = HABITAT_MUSIC[mode] ?? HABITAT_MUSIC[0];
    this.stepSec = 60 / this.habitat.bpm / 2;
    this.restart();
  }

  restart() {
    this.step = 0;
    this.phrase = 0;
    this.phrasesInMode = 0;
    this.field = this.habitat[this.mode][0];
  }

  /** Forget every lineage, as when a new world is seeded. */
  reset() {
    this.motifs.clear();
    this.lineages = [];
    this.parts = [];
    this.featured = null;
    this.tension = 0;
    this.night = 0;
    this.resting = new Set();
    this.mode = "bright";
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
    this.tension += (Math.max(0, Math.min(1, tension)) - this.tension) * 0.08;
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
    const seated = new Map(this.parts.map((p) => [p.id, p]));
    const rank = (l) =>
      l.share + (seated.has(l.id) ? INCUMBENT_BONUS : 0) + (l.id === this.featured?.cladeId ? 9 : 0);
    const chosen = [...this.lineages].sort((a, b) => rank(b) - rank(a)).slice(0, MAX_PARTS);
    const staying = chosen.filter((l) => seated.has(l.id)).map((l) => seated.get(l.id));
    const freeSeats = Array.from({ length: MAX_PARTS }, (_, i) => i).filter((i) => !staying.some((p) => p.seat === i));
    const taken = new Set(staying.map((p) => p.instrument));
    this.parts = chosen.map((l) => {
      if (seated.has(l.id)) return seated.get(l.id);
      const instrument = this.castInstrument(l.role, taken);
      taken.add(instrument);
      return { ...l, seat: freeSeats.shift(), instrument };
    });
  }

  /** A lineage plays its role's own instrument, or an understudy's if that is taken. */
  castInstrument(role, taken) {
    return [role, ...UNDERSTUDIES[role]].find((i) => !taken.has(i)) ?? role;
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
    const stepsPerPhrase = STEPS_PER_BAR * BARS_PER_PHRASE;
    if (this.step % stepsPerPhrase === 0) events.push(...this.nextPhrase(this.step / stepsPerPhrase));
    for (const part of this.parts) {
      const note = this.partNote(part);
      if (note) events.push(note);
    }
    this.step += 1;
    return events;
  }

  /** Breathe the pad and foundation again, moving to a new field when one is due. */
  nextPhrase(phrase) {
    this.phrase = phrase;
    if (phrase % PHRASES_PER_CAST === 0 || this.parts.length < MAX_PARTS) this.arrange();
    const isNight = this.night > NIGHTFALL;
    const bySeat = [...this.parts].sort((a, b) => a.seat - b.seat);
    this.resting = new Set(isNight ? bySeat.slice(NIGHT_PARTS).map((p) => p.id) : []);
    const before = this.mode;
    if (this.tension > 0.52) this.mode = "tense";
    else if (this.tension < 0.38) this.mode = "bright";
    this.phrasesInMode = this.mode === before && phrase > 0 ? this.phrasesInMode + 1 : 0;
    const fields = this.habitat[this.mode];
    this.field = fields[Math.floor(this.phrasesInMode / PHRASES_PER_FIELD) % fields.length];
    const seconds = this.stepSec * STEPS_PER_BAR * BARS_PER_PHRASE;
    const exposed = phrase % PHRASES_PER_BREATH === PHRASES_PER_BREATH - 1;
    const level = (exposed ? 0.4 : 1) * (isNight ? NIGHT_PAD_LEVEL : 1);
    const events = [{ type: "pad", midis: this.field[1], mode: this.mode, seconds, level }];
    if (!exposed) events.push({ type: "bass", midi: this.field[0], seconds });
    return events;
  }

  partNote(part) {
    const solo = part.id === this.featured?.cladeId;
    const { stride, base, rest } = MANNERS[part.instrument];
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
