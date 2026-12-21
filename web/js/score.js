// The score: pure musical decisions with no Web Audio dependency.
//
// Every lineage (clade) owns a short looping motif. A daughter lineage inherits its
// parent's motif with one or two mutations, so related creatures sing related tunes.
// Motifs are stored as steps on a ladder of chord-safe notes, which keeps any number of
// lineages consonant with each other whatever chord is sounding.

export const SINGER_STRIDE = 9;
export const ROLE_NAMES = ["grazer", "producer", "swimmer", "sighted", "hunter", "armored"];
const MAX_PARTS = 4;
const STEPS_PER_BAR = 8;
const BARS_PER_CHORD = 4;

// Chords are semitone offsets above the habitat tonic: [bass, ...voicing pitch classes].
// `bright` is heard while the ecosystem photosynthesizes in peace, `tense` while hunters
// are common or the light fails.
export const HABITAT_MUSIC = [
  {
    name: "Tidal Pool",
    bpm: 66,
    tonic: 50, // D
    bright: [[0, 4, 7, 11, 2], [9, 0, 4, 7, 11], [5, 9, 0, 4, 7], [7, 0, 2, 7, 9]],
    tense: [[0, 3, 7, 10, 2], [8, 0, 3, 7, 10], [5, 8, 0, 3, 7], [10, 2, 5, 8, 0]],
  },
  {
    name: "Abyssal Gradient",
    bpm: 54,
    tonic: 48, // C
    bright: [[0, 3, 7, 10, 2], [8, 0, 3, 7, 10], [3, 7, 10, 2, 5], [10, 2, 5, 0, 3]],
    tense: [[0, 3, 7, 8, 0], [1, 5, 8, 0, 3], [5, 8, 0, 3, 7], [8, 0, 3, 5, 10]],
  },
  {
    name: "Open Pelagic",
    bpm: 60,
    tonic: 45, // A
    bright: [[0, 4, 7, 11, 2], [5, 9, 0, 4, 7], [9, 0, 4, 7, 2], [7, 0, 2, 7, 11]],
    tense: [[0, 3, 7, 10, 2], [8, 0, 3, 7, 2], [5, 8, 0, 3, 7], [3, 7, 10, 2, 5]],
  },
  {
    name: "Primordial Soup",
    bpm: 72,
    tonic: 53, // F
    bright: [[0, 4, 7, 9, 2], [2, 5, 9, 0, 4], [10, 2, 5, 9, 0], [5, 9, 0, 4, 7]],
    tense: [[0, 3, 7, 10, 2], [1, 5, 8, 0, 3], [8, 0, 3, 7, 10], [10, 1, 5, 8, 0]],
  },
];

// What each role plays when its own instrument is already taken, so lineages that live alike
// still sound apart. Numbers are instrument indices, in `ROLE_NAMES` order.
const UNDERSTUDIES = [[3, 5, 1], [5, 0, 3], [0, 3, 1], [0, 1, 2], [2, 5, 1], [1, 0, 2]];

// Octave centre of each instrument relative to the tonic register.
const ROLE_REGISTER = [24, 12, 24, 36, 0, 12];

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

/** Move each chord tone to the octave nearest the previous voicing, so pads glide. */
export function voiceLead(previous, pitchClasses, low = 52, high = 74) {
  const used = new Set();
  return pitchClasses
    .map((pc, i) => {
      const target = previous?.[i] ?? low + 4 + i * 4;
      let best = null;
      for (let midi = low; midi <= high; midi++) {
        if ((midi - pc) % 12 !== 0 || used.has(midi)) continue;
        if (best === null || Math.abs(midi - target) < Math.abs(best - target)) best = midi;
      }
      const chosen = best ?? low + ((((pc - low) % 12) + 12) % 12);
      used.add(chosen);
      return chosen;
    })
    .sort((a, b) => a - b);
}

/** Note `step` rungs up a ladder of chord tones starting at `baseMidi`. */
export function ladderNote(chord, tonic, baseMidi, step) {
  const pcs = [...new Set(chord.slice(1).map((o) => (tonic + o) % 12))]
    .map((pc) => (((pc - baseMidi) % 12) + 12) % 12)
    .sort((a, b) => a - b);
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
    this.cast = new Map();
    this.lineages = [];
    this.parts = [];
    this.featured = null;
    this.tension = 0;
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
    this.chordIndex = 0;
    this.voicing = null;
    this.chord = this.habitat[this.mode][0];
  }

  /** Forget every lineage, as when a new world is seeded. */
  reset() {
    this.motifs.clear();
    this.cast.clear();
    this.lineages = [];
    this.parts = [];
    this.featured = null;
    this.tension = 0;
    this.mode = "bright";
    this.restart();
  }

  motifFor(clade, parent) {
    let motif = this.motifs.get(clade);
    if (!motif) {
      motif = parent === clade ? createMotif(clade) : mutateMotif(this.motifFor(parent, parent), clade);
      this.motifs.set(clade, motif);
    }
    return motif;
  }

  /**
   * @param {ArrayLike<number>} chorus flat singer records from `get_chorus()`
   * @param {number} tension 0 (sunlit peace) to 1 (predators, darkness)
   * @param {{cladeId:number, singerId:number}|null} featured inspected creature, given the solo
   */
  listen(chorus, tension, featured = null) {
    this.lineages = gatherLineages(chorus);
    // Clade ids grow over time, so ascending order tunes parents before their daughters.
    for (const l of [...this.lineages].sort((a, b) => a.id - b.id)) this.motifFor(l.id, l.parent);
    this.tension += (Math.max(0, Math.min(1, tension)) - this.tension) * 0.08;
    this.featured = featured && this.lineages.some((l) => l.id === featured.cladeId) ? featured : null;
    this.arrange();
  }

  /** Choose which lineages are heard. Existing parts keep their seat unless clearly outgrown. */
  arrange() {
    const rank = (l) =>
      l.share + (this.parts.some((p) => p.id === l.id) ? 0.04 : 0) + (l.id === this.featured?.cladeId ? 9 : 0);
    this.parts = [...this.lineages]
      .sort((a, b) => rank(b) - rank(a))
      .slice(0, MAX_PARTS)
      .map((l, seat) => ({ ...l, seat }));
    this.castInstruments();
  }

  /** Give each part an instrument by role; a part keeps its instrument while it keeps its seat. */
  castInstruments() {
    const taken = new Set();
    const cast = new Map();
    for (const { id } of this.parts) {
      const current = this.cast.get(id);
      if (current === undefined) continue;
      cast.set(id, current);
      taken.add(current);
    }
    for (const part of this.parts) {
      if (!cast.has(part.id)) {
        const options = [part.role, ...UNDERSTUDIES[part.role]];
        const choice = options.find((i) => !taken.has(i)) ?? part.role;
        cast.set(part.id, choice);
        taken.add(choice);
      }
      part.instrument = cast.get(part.id);
    }
    this.cast = cast;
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
    const bar = Math.floor(this.step / STEPS_PER_BAR);
    const beat = this.step % STEPS_PER_BAR;
    if (beat === 0 && bar % BARS_PER_CHORD === 0) events.push(this.nextChord(bar));
    if (beat === 0 && bar % 2 === 0) events.push({ type: "bass", midi: this.bassMidi() });
    for (const part of this.parts) {
      const note = this.partNote(part, bar);
      if (note) events.push(note);
    }
    this.step += 1;
    return events;
  }

  nextChord(bar) {
    if (this.tension > 0.52) this.mode = "tense";
    else if (this.tension < 0.38) this.mode = "bright";
    const chords = this.habitat[this.mode];
    this.chordIndex = Math.floor(bar / BARS_PER_CHORD) % chords.length;
    this.chord = chords[this.chordIndex];
    this.voicing = voiceLead(
      this.voicing,
      this.chord.slice(1).map((o) => (this.habitat.tonic + o) % 12)
    );
    return {
      type: "chord",
      midis: this.voicing,
      mode: this.mode,
      seconds: this.stepSec * STEPS_PER_BAR * BARS_PER_CHORD,
    };
  }

  bassMidi() {
    let midi = this.habitat.tonic + this.chord[0] - 12;
    while (midi > 43) midi -= 12;
    while (midi < 31) midi += 12;
    return midi;
  }

  partNote(part, bar) {
    const solo = part.id === this.featured?.cladeId;
    // Lineages take turns: four bars singing, then a rest that lets others through.
    const phrase = Math.floor(bar / 2) + part.seat * 2;
    if (!solo && part.seat > 0 && phrase % 4 === 3) return null;
    if (!solo && part.seat > 1 && phrase % 2 === 1) return null;

    const motif = this.motifs.get(part.id);
    const index = (this.step + part.seat * 3) % motif.length;
    const degree = motif[index];
    if (degree === null || degree === undefined) return null;
    if (!solo && index !== 0 && this.random() < 0.12) return null;

    const singer = this.chooseSinger(part, solo);
    // Bigger bodies sing lower, as in nature.
    const bodyShift = part.meanCells > 7 ? -12 : 0;
    const base = Math.max(38, this.habitat.tonic + ROLE_REGISTER[part.role] + bodyShift);
    const presence = solo ? 1 : 0.5 + 0.5 * Math.min(1, part.share * 2.2);
    const duck = this.featured && !solo ? 0.45 : 1;
    const accent = index === 0 ? 1 : 0.72 + 0.16 * this.random();
    return {
      type: "note",
      cladeId: part.id,
      singerId: singer.id,
      x: singer.x,
      instrument: part.instrument,
      midi: ladderNote(this.chord, this.habitat.tonic, base, degree),
      velocity: Math.min(1, presence * accent * duck * (1 - part.seat * 0.09)),
      beats: this.gapAfter(motif, index) / 2,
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

  /** A chord-safe note for a cue, `step` rungs above the melody register. */
  cueMidi(step, octave = 24) {
    return ladderNote(this.chord, this.habitat.tonic, this.habitat.tonic + octave, step);
  }
}
