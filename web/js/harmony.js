// Harmony: each habitat's fields, the key each section moves them to, and the notes they offer.

// A harmonic field is [bass, pad voices, notes the lineages may sing], all in MIDI. `bright` is
// heard while the ecosystem photosynthesizes in peace, `tense` while hunters are common or the
// sun is blotted out. Each habitat takes its harmony and pace from one or two released pieces.
// `keys` moves the whole harmony by that many semitones for the length of a section, so each
// section has a home of its own.
export const HABITAT_MUSIC = [
  {
    name: "Tidal Pool", // The Lost Signal
    bpm: 72,
    keys: { current: 0, open: -2, deep: -5, alone: 3 },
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
    keys: { current: 0, open: 5, deep: 2, alone: 3 },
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
    keys: { current: 0, open: 3, deep: -2, alone: 2 },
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
    keys: { current: 0, open: 3, deep: -2, alone: 5 },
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

// The foundation stays within this octave or so, whatever the key.
const DEEPEST_BASS = 34;
const HIGHEST_BASS = 47;

/** A harmonic field moved by `semitones`, with the foundation kept in its register. */
export function transpose([bass, pad, notes], semitones) {
  let low = bass + semitones;
  if (low > HIGHEST_BASS) low -= 12;
  if (low < DEEPEST_BASS) low += 12;
  return [low, pad.map((p) => p + semitones), notes.map((p) => p + semitones)];
}

export function midiToHz(midi) {
  return 440 * Math.pow(2, (midi - 69) / 12);
}

/** Note `step` rungs up a ladder built from `pitches`, starting near `baseMidi`. */
export function ladderNote(pitches, baseMidi, step) {
  const pcs = [...new Set(pitches.map((p) => (((p - baseMidi) % 12) + 12) % 12))].sort((a, b) => a - b);
  const n = pcs.length;
  return baseMidi + pcs[((step % n) + n) % n] + Math.floor(step / n) * 12;
}
