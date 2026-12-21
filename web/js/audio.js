// Evo v2 Generative Aquatic Soundscape — built directly on the synthesis craft
// of geno-2 & cymion (zero sample files, 100% Web Audio synthesis):
//   - Master chain: fixed pre-FX bus → 34 Hz HP → 680 Hz (-3.2 dB) warmth
//     mid-carve → breathing dynamic LP (950–4400 Hz, 0.10 Hz breath LFO) →
//     parallel tanh(2.1x) tape saturator (16% wet / 84% dry) → glue comp
//     (-18 dB, 2.8:1, ~1.09 makeup / -1 dB trimmed) → soft-knee limiter
//     (-2.5 dB, knee 6 dB, 20:1) → 4x-oversampled C² cubic soft ceiling
//     shaper (0.950 peak, slope 0 at ±1.0, odd length 2049) → post-limiter
//     user outputGain.
//   - Crystalline clarity bus: high-passed (1200 Hz) + +3 dB 3.2 kHz high-shelf
//     bypass around masterLp/saturator feeding straight into comp so division
//     plucks and armor deflection ticks sparkle cleanly even in dark habitats.
//   - Space buses:
//       1. 24 ms pre-delayed, 12-tap decorrelated early-reflection (2.7–4.7 ms
//          balanced L/R jitter, 0.34 amp), 6.0 s -60 dB darkening stereo hall
//          convolver (0.6 s cosine tail fade, 3.4 kHz post-LP) with subtle
//          0.07 Hz hydrophone swell on air and reverb wet return.
//       2. Habitat-adaptive asymmetric stereo ping-pong dub delay
//          (0.375/0.25 s Tidal, 0.535/0.357 s Abyssal, 0.66/0.44 s Pelagic,
//          0.48/0.32 s Primordial; 160 Hz HP, 1950/1650 Hz tone LPs,
//          cross-coupled feedback).
//   - Evolutionary orchestration: per-habitat roots & timbres (setHabitat 0..3:
//     TidalPool D/G, AbyssalGradient C/F, OpenPelagic D/A/G, PrimordialSoup
//     F/C), steepened Lydian↔Dorian dual-voicing S-curve (0.38..0.62), smooth
//     #4 gating (out by dorianWeight ≥ 0.40 and suppressed 4 s across root
//     shifts), 3–4 note phraseMotif call-and-response echoes, sinusoidal phrase
//     velocity arcs, strict register separation (pad LP ≤ 700 Hz), and a
//     consonant root/5th/9th inspected-organism breath.

const A4_HZ = 440.0;
const LOOKAHEAD_SEC = 0.25;
const NOTE_MIN_LEAD_SEC = 0.002;
const NOTE_SUSTAIN_FRAC = 0.62;
const NOTE_SUSTAIN_GUARD_SEC = 0.03;
const NOTE_VOICE_END_PAD_SEC = 0.08;
const CHORUS_START_OFFSET_SEC = 0.0012;
const VOICE_STEAL_FADE_SEC = 0.022;
const MAX_POLYPHONY = 14;
const RESERVED_CUE_SLOTS = 3;
const PRE_FX_NOMINAL_GAIN = 0.85;
const SHARP4_ROOT_SHIFT_SUPPRESS_SEC = 4.0;
const SOLAR_DIP_SEC = 2.6;

// Lydian (sunlit, photosynthetic, thriving) ↔ Dorian (deep, predatory, tense)
const LYDIAN_SCALE = [0, 2, 4, 6, 7, 9, 11];
const DORIAN_SCALE = [0, 2, 3, 5, 7, 9, 10];
// Pad intervals relative to rootMidi (D2 = 38): voices 3 (3rd) and 5 (7th) are dual-voiced
const PAD_INTERVALS_LYDIAN = [0, 7, 12, 16, 19, 23]; // root, 5th, root+8, M3, 5th+8, M7
const PAD_INTERVALS_DORIAN = [0, 7, 12, 15, 19, 22]; // root, 5th, root+8, m3, 5th+8, m7
const PAD_SHARP4_INTERVAL = 30; // #4 two octaves + tritone above root (G#4 over D2)
const PAD_PAN_BASE = [-0.66, -0.38, -0.12, 0.12, 0.38, 0.66];
const BASE_ROOT_MIDI = 38; // D2

// Per-habitat sonic signatures (0=TidalPool, 1=AbyssalGradient, 2=OpenPelagic, 3=PrimordialSoup)
const HABITATS = [
  {
    name: "TidalPool",
    roots: [
      { offset: 0, subMidi: 26 }, // D1 (36.7 Hz)
      { offset: 5, subMidi: 31 }, // G1 (49.0 Hz)
    ],
    dorianBias: -0.14,
    padCutMul: 1.18,
    masterCutMul: 1.15,
    padQ: 0.72,
    masterQ: 0.50,
    delayL: 0.375,
    delayR: 0.25,
    delayWetBase: 0.24,
    delayFb: 0.40,
    reverbWetBase: 0.34,
    shimmerMul: 1.25,
    airMul: 1.35,
    benthicMul: 0.55,
    panSpread: 0.68,
    restMul: 0.95,
    stepMul: 0.96,
    bellOctaveBoost: 0,
    fifthBias: 0.10,
    bubbleChance: 0.0,
    swellDepth: 0.34,
  },
  {
    name: "AbyssalGradient",
    roots: [
      { offset: -2, subMidi: 24 }, // C1 (32.7 Hz)
      { offset: 3, subMidi: 29 },  // F1 (43.65 Hz)
    ],
    dorianBias: 0.18,
    padCutMul: 0.75,
    masterCutMul: 0.75,
    padQ: 0.88,
    masterQ: 0.58,
    delayL: 0.535,
    delayR: 0.357,
    delayWetBase: 0.22,
    delayFb: 0.42,
    reverbWetBase: 0.46,
    shimmerMul: 0.65,
    airMul: 0.75,
    benthicMul: 2.15,
    panSpread: 0.72,
    restMul: 1.22,
    stepMul: 1.18,
    bellOctaveBoost: 12,
    fifthBias: 0.20,
    bubbleChance: 0.0,
    swellDepth: 0.20,
  },
  {
    name: "OpenPelagic",
    roots: [
      { offset: 0, subMidi: 26 }, // D1
      { offset: 7, subMidi: 33 }, // A1
      { offset: 5, subMidi: 31 }, // G1
    ],
    dorianBias: -0.02,
    padCutMul: 1.04,
    masterCutMul: 1.06,
    padQ: 0.70,
    masterQ: 0.52,
    delayL: 0.66,
    delayR: 0.44,
    delayWetBase: 0.28,
    delayFb: 0.44,
    reverbWetBase: 0.40,
    shimmerMul: 1.08,
    airMul: 1.12,
    benthicMul: 0.70,
    panSpread: 0.88,
    restMul: 1.40,
    stepMul: 1.22,
    bellOctaveBoost: 0,
    fifthBias: 0.55,
    bubbleChance: 0.0,
    swellDepth: 0.28,
  },
  {
    name: "PrimordialSoup",
    roots: [
      { offset: 3, subMidi: 29 },  // F1 (43.65 Hz)
      { offset: -2, subMidi: 24 }, // C1 (32.7 Hz)
    ],
    dorianBias: -0.05,
    padCutMul: 0.92,
    masterCutMul: 0.90,
    padQ: 0.48,
    masterQ: 0.38,
    delayL: 0.48,
    delayR: 0.32,
    delayWetBase: 0.21,
    delayFb: 0.36,
    reverbWetBase: 0.37,
    shimmerMul: 0.88,
    airMul: 1.05,
    benthicMul: 1.25,
    panSpread: 0.62,
    restMul: 1.28,
    stepMul: 1.32,
    bellOctaveBoost: 0,
    fifthBias: 0.25,
    bubbleChance: 0.28,
    swellDepth: 0.24,
  },
];

// Expressive geno-2 / cymion voice profiles
const PROFILES = {
  // Cymion-style luminous bell bloom decaying into warm pure sine (eyes / speciation)
  bell: {
    wave: "sine",
    glideMul: 1.0,
    glideSec: 0.04,
    chorusCents: 4.5,
    chorusGain: 0.42,
    overtoneMult: 2.0,
    overtoneGain: 0.30,
    overtoneFast: true,
    filterBase: 4.0,
    filterEnv: 3.2,
    filterFloor: 2.2,
    filterQ: 0.72,
    attack: 0.015,
    sustain: 0.68,
    release: 1.15,
  },
  // Warm analog triangle glide with subtle upper sheen (flagella / neural curiosity)
  tri: {
    wave: "triangle",
    glideMul: 0.992,
    glideSec: 0.055,
    chorusCents: -6.0,
    chorusGain: 0.54,
    overtoneMult: 2.0,
    overtoneGain: 0.20,
    overtoneFast: true,
    filterBase: 3.2,
    filterEnv: 4.2,
    filterFloor: 1.9,
    filterQ: 1.12,
    attack: 0.014,
    sustain: 0.60,
    release: 0.85,
  },
  // Deep filtered resonant saw with sub-octave reinforcement (predatory jaws / tension)
  saw: {
    wave: "sawtooth",
    glideMul: 1.014,
    glideSec: 0.048,
    chorusCents: 7.0,
    chorusGain: 0.50,
    overtoneMult: 0.5,
    overtoneGain: 0.24,
    overtoneFast: false,
    filterBase: 2.6,
    filterEnv: 4.6,
    filterFloor: 1.5,
    filterQ: 1.65,
    attack: 0.012,
    sustain: 0.48,
    release: 0.65,
  },
};

function clamp(v, lo, hi) {
  return v < lo ? lo : v > hi ? hi : v;
}

function clamp01(v) {
  return Number.isFinite(v) ? clamp(v, 0, 1) : 0;
}

function smoothstep(edge0, edge1, x) {
  if (edge1 === edge0) return x < edge0 ? 0 : 1;
  const t = clamp01((x - edge0) / (edge1 - edge0));
  return t * t * (3 - 2 * t);
}

function midiToHz(midi) {
  return A4_HZ * Math.pow(2, (midi - 69) / 12);
}

function scaleMidi(scale, baseMidi, degree) {
  const n = scale.length;
  const idx = ((degree % n) + n) % n;
  const oct = Math.floor(degree / n);
  return baseMidi + scale[idx] + oct * 12;
}

function makeRng(seed) {
  let s = seed >>> 0;
  return () => {
    s ^= s << 13;
    s ^= s >>> 17;
    s ^= s << 5;
    return ((s >>> 0) / 0xffffffff) * 2 - 1;
  };
}

function biquad(ctx, type, freq, q, gainDb = 0) {
  const f = ctx.createBiquadFilter();
  f.type = type;
  f.frequency.value = freq;
  f.Q.value = q;
  if (gainDb !== 0) f.gain.value = gainDb;
  return f;
}

function smoothSetTarget(param, target, now, tau) {
  try {
    if (typeof param.cancelAndHoldAtTime === "function") {
      param.cancelAndHoldAtTime(now);
    } else {
      param.cancelScheduledValues(now);
      param.setValueAtTime(param.value, now);
    }
    param.setTargetAtTime(target, now, tau);
  } catch {}
}

// Tracked-gain envelope estimate fallback for browsers without cancelAndHoldAtTime (e.g. Firefox)
function estimateVoiceGain(voice, now) {
  const peak = Math.max(0, Number.isFinite(voice.peakGain) ? voice.peakGain : 0);
  if (peak <= 0 || !Number.isFinite(voice.t0) || now <= voice.t0) return 0;
  const atkT = Number.isFinite(voice.atkT) ? voice.atkT : voice.t0 + 0.015;
  const susT = Number.isFinite(voice.sustainT) ? voice.sustainT : atkT;
  const relEndT = Number.isFinite(voice.releaseEndT) ? voice.releaseEndT : voice.end;
  const susLevel = peak * clamp(Number.isFinite(voice.sustainFrac) ? voice.sustainFrac : 0.65, 0, 1);

  if (now <= atkT) {
    return peak * clamp01((now - voice.t0) / Math.max(1e-4, atkT - voice.t0));
  }
  if (now <= susT) {
    const u = clamp01((now - atkT) / Math.max(1e-4, susT - atkT));
    return peak + (susLevel - peak) * u;
  }
  if (now <= relEndT) {
    const u = clamp01((now - susT) / Math.max(1e-4, relEndT - susT));
    return susLevel * Math.exp(-5.0 * u);
  }
  return 0;
}

function makeTanhCurve(drive = 2.1, len = 2049) {
  const curve = new Float32Array(len);
  const norm = Math.tanh(drive);
  for (let i = 0; i < len; i++) {
    const x = -1 + (2 * i) / (len - 1);
    curve[i] = Math.tanh(drive * x) / norm;
  }
  return curve;
}

// Transparent C²-knee soft ceiling curve (odd length 2049 -> exact x = 0):
//   - |x| <= 0.85: exact unity y = x (slope = 1, curvature = 0)
//   - 0.85 < |x| <= 1.0: cubic soft knee g(u) = u - u³/3 matching slope 1 &
//     curvature 0 at knee=0.85 and tapering cleanly to slope 0 at |x|=1.0
//     (peak 0.950 / -0.45 dBFS, zero flat-top kink against WaveShaper clamp).
function makeCeilingCurve(len = 2049) {
  const curve = new Float32Array(len);
  const knee = 0.85;
  const span = 1 - knee; // 0.15; cubic headroom = span * 2/3 = 0.10 -> ceiling 0.950
  for (let i = 0; i < len; i++) {
    const x = -1 + (2 * i) / (len - 1);
    const a = Math.abs(x);
    if (a <= knee) {
      curve[i] = x;
    } else {
      const u = clamp01((a - knee) / span);
      curve[i] = Math.sign(x) * (knee + span * (u - (u * u * u) / 3));
    }
  }
  return curve;
}

// Wet-only Chebyshev T2 octave shimmer (2x^2 - 1 shifted +1 so silent input x=0 emits 0,
// followed by a 520 Hz HPF to clear squaring DC & low intermodulation mud)
function makeChebyshevOctave(ctx) {
  const shaper = ctx.createWaveShaper();
  const len = 1025;
  const curve = new Float32Array(len);
  for (let i = 0; i < len; i++) {
    const x = -1 + (2 * i) / (len - 1);
    curve[i] = 2 * x * x;
  }
  shaper.curve = curve;
  shaper.oversample = "4x";
  return shaper;
}

// geno-2 procedural stereo hall IR: 12 decorrelated prime-spaced early taps
// (0.34 amp, balanced 2.7–4.7 ms stereo jitter) + time-darkening -60 dB tail
// with a smooth 0.6 s raised-cosine fade-out and multiplicative decay recurrence.
function makeHallImpulse(ctx, seconds = 6.0) {
  const sr = ctx.sampleRate;
  const len = Math.floor(sr * seconds);
  const dt = 1 / sr;
  const ir = ctx.createBuffer(2, len, sr);
  const earlyMs = [7, 14, 23, 34, 47, 61, 79, 96, 114, 131, 148, 165];
  const seeds = [0x1234abcd, 0x7890fedc];

  // True RT60: e^(-seconds / tau) = 0.001 (-60 dB) => tau = seconds / ln(1000)
  const decayTau = seconds / 6.907755278982137;
  const dampMul = Math.exp(-dt / 1.15);
  const decayMul = Math.exp(-dt / decayTau);
  const onsetMul = Math.exp(-dt / 0.015);
  const fadeLen = Math.max(1, Math.min(len, Math.floor(0.6 * sr)));
  const fadeStart = len - fadeLen;

  // Precompute symmetric decorrelated stereo offsets (2.7–4.7 ms total L/R spread, zero net skew)
  const jitterRng = makeRng(0x517cc1b7);
  const tapSpreadSec = earlyMs.map(() => 0.0027 + (jitterRng() * 0.5 + 0.5) * 0.0020);
  const tapGains = earlyMs.map((_, k) => 0.34 * Math.exp(-k * 0.11) * (k % 2 === 0 ? 1 : -1));

  for (let ch = 0; ch < 2; ch++) {
    const data = ir.getChannelData(ch);
    const rand = makeRng(seeds[ch]);
    let lp = 0;
    let damp = 1.0;
    let decay = 1.0;
    let onsetRem = 1.0;

    for (let i = 0; i < len; i++) {
      const cutoff = 0.032 + 0.44 * damp;
      lp += cutoff * (rand() - lp);
      let env = decay * (1 - onsetRem);
      if (i >= fadeStart) {
        const u = (i - fadeStart) / fadeLen;
        env *= 0.5 * (1 + Math.cos(Math.PI * u));
      }
      data[i] = lp * env;
      damp *= dampMul;
      decay *= decayMul;
      onsetRem *= onsetMul;
    }

    for (let k = 0; k < earlyMs.length; k++) {
      const leadSign = k % 2 === 0 ? 1 : -1;
      const chOffset = (ch === 0 ? -0.5 : 0.5) * leadSign * tapSpreadSec[k];
      const tSec = Math.max(0.001, earlyMs[k] * 0.001 + chOffset);
      const idx = Math.floor(tSec * sr);
      if (idx >= 0 && idx < len) {
        data[idx] += tapGains[k];
      }
    }
  }
  return ir;
}

// Brown-weighted stereo aquatic air noise buffer (seamless 40 ms equal-power loop,
// zero DC offset, peak-normalized to 0.55)
function makeBrownAirBuffer(ctx, seconds = 4.0) {
  const sr = ctx.sampleRate;
  const len = Math.floor(sr * seconds);
  const xfadeLen = Math.min(Math.floor(sr * 0.040), Math.floor(len / 4));
  const buf = ctx.createBuffer(2, len, sr);
  const seeds = [0x2545f491, 0x9e3779b9];

  for (let ch = 0; ch < 2; ch++) {
    const data = buf.getChannelData(ch);
    const rand = makeRng(seeds[ch]);
    let b = 0;
    for (let i = 0; i < len; i++) {
      b = (b + 0.035 * rand()) / 1.035;
      data[i] = b;
    }

    // Generate 40 ms tail continuation and equal-power crossfade into buffer head
    for (let i = 0; i < xfadeLen; i++) {
      b = (b + 0.035 * rand()) / 1.035;
      const angle = (i / xfadeLen) * (Math.PI * 0.5);
      data[i] = b * Math.cos(angle) + data[i] * Math.sin(angle);
    }

    // Remove mean DC offset (preserves loop seam continuity)
    let sum = 0;
    for (let i = 0; i < len; i++) sum += data[i];
    const mean = sum / len;
    let peak = 0;
    for (let i = 0; i < len; i++) {
      const v = data[i] - mean;
      data[i] = v;
      const a = Math.abs(v);
      if (a > peak) peak = a;
    }

    // Peak-normalize to 0.55 (preserves loop seam continuity)
    if (peak > 1e-6) {
      const scale = 0.55 / peak;
      for (let i = 0; i < len; i++) data[i] *= scale;
    }
  }
  return buf;
}

export class AudioEngine {
  constructor() {
    const Ctx = window.AudioContext || window.webkitAudioContext;
    this.ctx = new Ctx();
    const ctx = this.ctx;
    this.volume = 0.50;
    this.enabled = false;
    this.suspended = false;
    this.suspendSeq = 0;

    this.habitatMode = 0;
    this.cameraX = 0;
    this.halfWorld = 400;
    this.zoom = 1.2;

    this.nextNoteTime = ctx.currentTime + 0.3;
    this.degreeWalk = 2;
    this.noteStep = 0;
    this.phraseTotalNotes = 5;
    this.phraseNotesLeft = 5;
    this.phraseMotif = [];
    this.motifReplayQueue = [];
    this.motifSide = 1;
    this.rootIndex = 0;
    this.nextRootShiftTime = ctx.currentTime + 110;
    this.sharp4SuppressUntil = -10;
    this.solarDipUntil = -10;
    this.lastPadCut = 440;
    this.lastMasterCut = 3400;
    this.currentScale = LYDIAN_SCALE;
    this.inspectedActive = false;

    this.activeVoices = [];
    this.drainingVoices = [];
    this.lastSpeciationTime = -10;
    this.lastBiteCueTime = -10;
    this.lastDivisionCueTime = -10;
    this.lastLysisCueTime = -10;
    this.lastDeflectCueTime = -10;
    this.lastVenomCueTime = -10;
    this.lastMatingCueTime = -10;
    this.lastTerritoryCueTime = -10;
    this.lastSporeCueTime = -10;
    this.lastBubbleCueTime = -10;

    this.lastFeatures = {
      pop: 40,
      health: 0.7,
      bins: [1 / 6, 1 / 6, 1 / 6, 1 / 6, 1 / 6, 1 / 6],
      activity: 0.3,
      bites: 0.0,
      diversity: 0.5,
      complexity: 0.1,
      photo: 0.5,
      flagellum: 0.4,
      eye: 0.0,
      jaw: 0.0,
      armor: 0.0,
      neural: 0.25,
      pan: 0.0,
      divisions: 0.0,
      lysis: 0.0,
      deflect: 0.0,
      toxin: 0.0,
      camo: 0.0,
      venom: 0.0,
      depth: 0.35,
      solar: 0.85,
      mutagen: 0.0,
      zoom: 0.5,
      paused: false,
      rateScale: 1,
    };

    // Recover gracefully from iOS/Safari "interrupted" AudioContext state
    ctx.onstatechange = () => {
      if (ctx.state === "closed") return;
      if (this.enabled && !this.suspended && (ctx.state === "interrupted" || ctx.state === "suspended")) {
        try {
          const p = ctx.resume();
          if (p && typeof p.catch === "function") p.catch(() => {});
        } catch {}
      }
    };

    // --- Master Chain (fixed-drive preFxGain → LP → parallel tanh sat → comp → soft limiter → ceiling → outputGain) ---
    this.master = ctx.createGain();
    this.master.gain.value = 1.0;

    this.preFxGain = ctx.createGain();
    this.preFxGain.gain.value = PRE_FX_NOMINAL_GAIN;

    const masterHp = biquad(ctx, "highpass", 34, 0.65);

    // Signature geno-2 warm mid-dip at 680 Hz (-3.2 dB) + breathing dynamic LP before saturation
    const masterMidDip = biquad(ctx, "peaking", 680, 0.80, -3.2);
    this.masterLp = biquad(ctx, "lowpass", 3400, 0.50);

    // Parallel warm tanh saturation (16% wet / 84% dry), post-LP so highs stay silky
    const satPre = ctx.createGain();
    satPre.gain.value = 0.62;
    const satShaper = ctx.createWaveShaper();
    satShaper.curve = makeTanhCurve(2.1, 2049);
    satShaper.oversample = "4x";
    const satWet = ctx.createGain();
    satWet.gain.value = 0.16;
    const satDry = ctx.createGain();
    satDry.gain.value = 0.84;
    const satSum = ctx.createGain();

    // Crystalline clarity bus: bypasses deep masterLp & saturator, enters comp -> limiter -> ceiling
    this.clarityBus = ctx.createGain();
    this.clarityBus.gain.value = 1.0;
    const clarityHp = biquad(ctx, "highpass", 1200, 0.707);
    const clarityShelf = biquad(ctx, "highshelf", 3200, 0.707, 3.0);

    const comp = ctx.createDynamicsCompressor();
    comp.threshold.value = -18;
    comp.knee.value = 18;
    comp.ratio.value = 2.8;
    comp.attack.value = 0.005;
    comp.release.value = 0.26;

    // Trimmed ~1 dB from 1.22 -> 1.09 for cleaner headroom into limiter/ceiling
    const compMakeup = ctx.createGain();
    compMakeup.gain.value = 1.09;

    // Clean soft-knee limiter + 4x oversampled C² cubic ceiling shaper
    const limiter = ctx.createDynamicsCompressor();
    limiter.threshold.value = -2.5;
    limiter.knee.value = 6.0;
    limiter.ratio.value = 20.0;
    limiter.attack.value = 0.002;
    limiter.release.value = 0.10;

    const ceiling = ctx.createWaveShaper();
    ceiling.curve = makeCeilingCurve(2049);
    ceiling.oversample = "4x";
    this.ceiling = ceiling;

    // Post-limiter user output gain (volume slider never changes saturation or comp character)
    this.outputGain = ctx.createGain();
    this.outputGain.gain.value = 0.0;

    this.master.connect(this.preFxGain);
    this.preFxGain.connect(masterHp);
    masterHp.connect(masterMidDip);
    masterMidDip.connect(this.masterLp);
    this.masterLp.connect(satDry);
    satDry.connect(satSum);
    this.masterLp.connect(satPre);
    satPre.connect(satShaper);
    satShaper.connect(satWet);
    satWet.connect(satSum);
    satSum.connect(comp);
    this.clarityBus.connect(clarityHp);
    clarityHp.connect(clarityShelf);
    clarityShelf.connect(comp);
    comp.connect(compMakeup);
    compMakeup.connect(limiter);
    limiter.connect(ceiling);
    ceiling.connect(this.outputGain);
    this.outputGain.connect(ctx.destination);

    // --- Space Bus 1: Pre-delayed 6.0 s darkening stereo hall reverb -------
    this.reverbIn = ctx.createGain();
    const preDelay = ctx.createDelay(0.2);
    preDelay.delayTime.value = 0.024;
    const convolver = ctx.createConvolver();
    convolver.normalize = true;
    convolver.buffer = makeHallImpulse(ctx, 6.0);
    const reverbLp = biquad(ctx, "lowpass", 3400, 0.55);
    const hydroRevMod = ctx.createGain();
    hydroRevMod.gain.value = 1.0;
    this.reverbWet = ctx.createGain();
    this.reverbWet.gain.value = HABITATS[0].reverbWetBase;

    this.reverbIn.connect(preDelay);
    preDelay.connect(convolver);
    convolver.connect(reverbLp);
    reverbLp.connect(hydroRevMod);
    hydroRevMod.connect(this.reverbWet);
    this.reverbWet.connect(this.master);

    // --- Space Bus 2: Habitat-adaptive asymmetric stereo ping-pong dub delay -
    this.delayIn = ctx.createGain();
    const delayHp = biquad(ctx, "highpass", 160, 0.70);
    this.delayL = ctx.createDelay(2.0);
    this.delayL.delayTime.value = HABITATS[0].delayL;
    this.delayR = ctx.createDelay(2.0);
    this.delayR.delayTime.value = HABITATS[0].delayR;
    const toneL = biquad(ctx, "lowpass", 1950, 0.65);
    const toneR = biquad(ctx, "lowpass", 1650, 0.65);
    this.fbLR = ctx.createGain();
    this.fbLR.gain.value = HABITATS[0].delayFb;
    this.fbRL = ctx.createGain();
    this.fbRL.gain.value = HABITATS[0].delayFb;
    this.panL = ctx.createStereoPanner();
    this.panL.pan.value = -HABITATS[0].panSpread;
    this.panR = ctx.createStereoPanner();
    this.panR.pan.value = HABITATS[0].panSpread;
    this.delayWet = ctx.createGain();
    this.delayWet.gain.value = HABITATS[0].delayWetBase;

    this.delayIn.connect(delayHp);
    delayHp.connect(this.delayL);
    this.delayL.connect(toneL);
    toneL.connect(this.fbLR);
    this.fbLR.connect(this.delayR);
    this.delayR.connect(toneR);
    toneR.connect(this.fbRL);
    this.fbRL.connect(this.delayL);
    toneL.connect(this.panL);
    toneR.connect(this.panR);
    this.panL.connect(this.delayWet);
    this.panR.connect(this.delayWet);
    this.delayWet.connect(this.master);
    this.delayWet.connect(this.reverbIn);

    // --- Layer 1: Living 6-voice dual-modal lineage pad (LP ≤ 700 Hz) ------
    this.padBus = ctx.createGain();
    this.padBus.gain.value = 0.68;
    this.padLp = biquad(ctx, "lowpass", 440, HABITATS[0].padQ);
    const padMidDip = biquad(ctx, "peaking", 760, 0.75, -5.5);
    const padRevSend = ctx.createGain();
    padRevSend.gain.value = 0.42;

    this.padBus.connect(this.padLp);
    this.padLp.connect(padMidDip);
    padMidDip.connect(this.master);
    padMidDip.connect(padRevSend);
    padRevSend.connect(this.reverbIn);

    this.padVoices = [];
    this.padPanners = [];
    this.padDriftDepths = [];
    for (let i = 0; i < 6; i++) {
      const pan = ctx.createStereoPanner();
      pan.pan.value = clamp(PAD_PAN_BASE[i] * (HABITATS[0].panSpread / 0.66), -0.9, 0.9);
      pan.connect(this.padBus);
      this.padPanners.push(pan);

      const vg = ctx.createGain();
      vg.gain.value = 0.0;
      vg.connect(pan);

      const drift = ctx.createOscillator();
      drift.type = "sine";
      drift.frequency.value = 0.023 + 0.015 * i;
      const driftDepth = ctx.createGain();
      driftDepth.gain.value = 3.8;
      drift.connect(driftDepth);
      drift.start();
      this.padDriftDepths.push(driftDepth);

      const isDual = PAD_INTERVALS_LYDIAN[i] !== PAD_INTERVALS_DORIAN[i];
      if (!isDual) {
        const hz = midiToHz(BASE_ROOT_MIDI + PAD_INTERVALS_LYDIAN[i]);
        const o1 = ctx.createOscillator();
        o1.type = "sine";
        o1.frequency.value = hz;
        o1.detune.value = -3.8;
        const o2 = ctx.createOscillator();
        o2.type = "triangle";
        o2.frequency.value = hz;
        o2.detune.value = 4.2;
        const o2Gain = ctx.createGain();
        o2Gain.gain.value = 0.42;

        driftDepth.connect(o1.detune);
        driftDepth.connect(o2.detune);
        o1.connect(vg);
        o2.connect(o2Gain);
        o2Gain.connect(vg);
        o1.start();
        o2.start();
        this.padVoices.push({ dual: false, i, o1, o2, gain: vg });
      } else {
        // Equal-power dual oscillators for 3rd (F#/F) and 7th (C#/C)
        const hzL = midiToHz(BASE_ROOT_MIDI + PAD_INTERVALS_LYDIAN[i]);
        const hzD = midiToHz(BASE_ROOT_MIDI + PAD_INTERVALS_DORIAN[i]);

        const gainL = ctx.createGain();
        gainL.gain.value = 1.0;
        const o1L = ctx.createOscillator();
        o1L.type = "sine";
        o1L.frequency.value = hzL;
        o1L.detune.value = -3.8;
        const o2L = ctx.createOscillator();
        o2L.type = "triangle";
        o2L.frequency.value = hzL;
        o2L.detune.value = 4.2;
        const o2LGain = ctx.createGain();
        o2LGain.gain.value = 0.42;
        driftDepth.connect(o1L.detune);
        driftDepth.connect(o2L.detune);
        o1L.connect(gainL);
        o2L.connect(o2LGain);
        o2LGain.connect(gainL);
        gainL.connect(vg);

        const gainD = ctx.createGain();
        gainD.gain.value = 0.0;
        const o1D = ctx.createOscillator();
        o1D.type = "sine";
        o1D.frequency.value = hzD;
        o1D.detune.value = -3.8;
        const o2D = ctx.createOscillator();
        o2D.type = "triangle";
        o2D.frequency.value = hzD;
        o2D.detune.value = 4.2;
        const o2DGain = ctx.createGain();
        o2DGain.gain.value = 0.42;
        driftDepth.connect(o1D.detune);
        driftDepth.connect(o2D.detune);
        o1D.connect(gainD);
        o2D.connect(o2DGain);
        o2DGain.connect(gainD);
        gainD.connect(vg);

        o1L.start();
        o2L.start();
        o1D.start();
        o2D.start();
        this.padVoices.push({ dual: true, i, o1L, o2L, gainL, o1D, o2D, gainD, gain: vg });
      }
    }

    // Subtle sunlit Lydian #4 whisper oscillator (gated out when dorianWeight ≥ 0.40 or across root shifts)
    this.sharp4Osc = ctx.createOscillator();
    this.sharp4Osc.type = "sine";
    this.sharp4Osc.frequency.value = midiToHz(BASE_ROOT_MIDI + PAD_SHARP4_INTERVAL);
    this.sharp4Osc.detune.value = 2.0;
    const sharp4Pan = ctx.createStereoPanner();
    sharp4Pan.pan.value = 0.28;
    this.sharp4Gain = ctx.createGain();
    this.sharp4Gain.gain.value = 0.0;
    this.sharp4Osc.connect(this.sharp4Gain);
    this.sharp4Gain.connect(sharp4Pan);
    sharp4Pan.connect(padRevSend);
    this.sharp4Osc.start();

    // --- Layer 2: Wet-only Chebyshev T2 shimmer (post-padMidDip, 520 Hz HPF) ---
    const shimmerPreHp = biquad(ctx, "highpass", 280, 0.707);
    const shimmerShaper = makeChebyshevOctave(ctx);
    const shimmerHp = biquad(ctx, "highpass", 520, 0.707);
    this.shimmerBp = biquad(ctx, "bandpass", 1750, 1.15);
    this.shimmerGain = ctx.createGain();
    this.shimmerGain.gain.value = 0.0;
    padMidDip.connect(shimmerPreHp);
    shimmerPreHp.connect(shimmerShaper);
    shimmerShaper.connect(shimmerHp);
    shimmerHp.connect(this.shimmerBp);
    this.shimmerBp.connect(this.shimmerGain);
    this.shimmerGain.connect(this.reverbIn);

    // --- Layer 3: Mono deep-water sub-bass foundation (root - 24/-12) -------
    this.subOsc = ctx.createOscillator();
    this.subOsc.type = "sine";
    this.subOsc.frequency.value = midiToHz(HABITATS[0].roots[0].subMidi);
    const subLp = biquad(ctx, "lowpass", 110, 0.55);
    this.subGain = ctx.createGain();
    this.subGain.gain.value = 0.0;
    this.subOsc.connect(subLp);
    subLp.connect(this.subGain);
    this.subGain.connect(this.master);
    this.subOsc.start();

    // --- Layer 4: Dark brown-weighted stereo aquatic air bed + benthic rumble ---
    this.brownBuf = makeBrownAirBuffer(ctx, 4.0);
    const airSrc = ctx.createBufferSource();
    airSrc.buffer = this.brownBuf;
    airSrc.loop = true;
    const airLp = biquad(ctx, "lowpass", 300, 0.50);
    this.airGain = ctx.createGain();
    this.airGain.gain.value = 0.0;
    const hydroAirMod = ctx.createGain();
    hydroAirMod.gain.value = 1.0;
    airSrc.connect(airLp);
    airLp.connect(this.airGain);
    this.airGain.connect(hydroAirMod);
    hydroAirMod.connect(this.master);
    airSrc.start();

    // Hydrothermal vent / benthic deep rumble scaled by avg_depth and habitat
    const benthicSrc = ctx.createBufferSource();
    benthicSrc.buffer = this.brownBuf;
    benthicSrc.loop = true;
    benthicSrc.playbackRate.value = 0.58;
    this.benthicLp = biquad(ctx, "lowpass", 105, 0.72);
    this.benthicGain = ctx.createGain();
    this.benthicGain.gain.value = 0.0;
    benthicSrc.connect(this.benthicLp);
    this.benthicLp.connect(this.benthicGain);
    this.benthicGain.connect(this.master);
    benthicSrc.start();

    // --- Layer 5: Subtle inspected-organism harmonic breath (root/5th/9th only) ---
    this.inspectedOsc = ctx.createOscillator();
    this.inspectedOsc.type = "sine";
    this.inspectedOsc.frequency.value = midiToHz(62);
    this.inspectedHarm = ctx.createOscillator();
    this.inspectedHarm.type = "triangle";
    this.inspectedHarm.frequency.value = midiToHz(74);
    const inspectedHarmGain = ctx.createGain();
    inspectedHarmGain.gain.value = 0.14;
    this.inspectedVibLfo = ctx.createOscillator();
    this.inspectedVibLfo.type = "sine";
    this.inspectedVibLfo.frequency.value = 1.6;
    this.inspectedVibDepth = ctx.createGain();
    this.inspectedVibDepth.gain.value = 0.0;
    this.inspectedFilter = biquad(ctx, "lowpass", 820, 1.25);
    this.inspectedGain = ctx.createGain();
    this.inspectedGain.gain.value = 0.0;
    this.inspectedPan = ctx.createStereoPanner();
    this.inspectedPan.pan.value = 0.0;
    const inspectedDelSend = ctx.createGain();
    inspectedDelSend.gain.value = 0.20;
    const inspectedRevSend = ctx.createGain();
    inspectedRevSend.gain.value = 0.36;

    this.inspectedVibLfo.connect(this.inspectedVibDepth);
    this.inspectedVibDepth.connect(this.inspectedOsc.detune);
    this.inspectedVibDepth.connect(this.inspectedHarm.detune);
    this.inspectedOsc.connect(this.inspectedFilter);
    this.inspectedHarm.connect(inspectedHarmGain);
    inspectedHarmGain.connect(this.inspectedFilter);
    this.inspectedFilter.connect(this.inspectedGain);
    this.inspectedGain.connect(this.inspectedPan);
    this.inspectedPan.connect(this.master);
    this.inspectedPan.connect(inspectedDelSend);
    inspectedDelSend.connect(this.delayIn);
    this.inspectedPan.connect(inspectedRevSend);
    inspectedRevSend.connect(this.reverbIn);
    this.inspectedOsc.start();
    this.inspectedHarm.start();
    this.inspectedVibLfo.start();

    // --- Slow 0.10 Hz organic breath LFO modulating pad & master LPs -------
    const breathLfo = ctx.createOscillator();
    breathLfo.type = "sine";
    breathLfo.frequency.value = 0.10;
    const breathPadDepth = ctx.createGain();
    breathPadDepth.gain.value = 48;
    const breathMasterDepth = ctx.createGain();
    breathMasterDepth.gain.value = 160;
    breathLfo.connect(breathPadDepth);
    breathLfo.connect(breathMasterDepth);
    breathPadDepth.connect(this.padLp.frequency);
    breathMasterDepth.connect(this.masterLp.frequency);
    breathLfo.start();

    // --- Slow 0.07 Hz hydrophone swell breathing on air & reverb wet return -
    // Uses post-gain multiplicative modulators centered at 1.0 so silence stays exact 0.0.
    const hydroLfo = ctx.createOscillator();
    hydroLfo.type = "sine";
    hydroLfo.frequency.value = 0.07;
    this.hydroAirDepth = ctx.createGain();
    this.hydroAirDepth.gain.value = HABITATS[0].swellDepth;
    this.hydroRevDepth = ctx.createGain();
    this.hydroRevDepth.gain.value = 0.10;
    hydroLfo.connect(this.hydroAirDepth);
    hydroLfo.connect(this.hydroRevDepth);
    this.hydroAirDepth.connect(hydroAirMod.gain);
    this.hydroRevDepth.connect(hydroRevMod.gain);
    hydroLfo.start();
  }

  getHabitat() {
    return HABITATS[this.habitatMode] || HABITATS[0];
  }

  getCurrentRootCenter() {
    const roots = this.getHabitat().roots;
    return roots[this.rootIndex % roots.length];
  }

  getRootOffset() {
    return this.getCurrentRootCenter().offset;
  }

  setHabitat(mode) {
    const ctx = this.ctx;
    if (!ctx || ctx.state === "closed") return;
    const idx = clamp(Math.floor(Number(mode) || 0), 0, HABITATS.length - 1);
    if (this.habitatMode === idx) return;

    this.habitatMode = idx;
    const h = HABITATS[idx];
    const t = ctx.currentTime;

    this.rootIndex = 0;
    this.nextRootShiftTime = t + 95 + Math.random() * 45;
    this.phraseMotif = [];
    this.motifReplayQueue = [];
    this.sharp4SuppressUntil = t + SHARP4_ROOT_SHIFT_SUPPRESS_SEC;

    smoothSetTarget(this.sharp4Gain.gain, 0.0, t, 0.25);
    smoothSetTarget(this.delayL.delayTime, h.delayL, t, 1.1);
    smoothSetTarget(this.delayR.delayTime, h.delayR, t, 1.1);
    smoothSetTarget(this.fbLR.gain, h.delayFb, t, 0.9);
    smoothSetTarget(this.fbRL.gain, h.delayFb, t, 0.9);
    smoothSetTarget(this.panL.pan, -clamp(h.panSpread, 0.5, 0.9), t, 0.9);
    smoothSetTarget(this.panR.pan, clamp(h.panSpread, 0.5, 0.9), t, 0.9);
    smoothSetTarget(this.padLp.Q, h.padQ, t, 0.85);
    smoothSetTarget(this.masterLp.Q, h.masterQ, t, 0.85);
    smoothSetTarget(this.hydroAirDepth.gain, h.swellDepth, t, 1.0);
    smoothSetTarget(this.reverbWet.gain, h.reverbWetBase, t, 1.1);
    smoothSetTarget(this.delayWet.gain, h.delayWetBase, t, 0.95);

    const spreadScale = h.panSpread / 0.66;
    for (let i = 0; i < this.padPanners.length; i++) {
      smoothSetTarget(this.padPanners[i].pan, clamp(PAD_PAN_BASE[i] * spreadScale, -0.9, 0.9), t, 1.1);
    }

    this.applyRootFrequencies(t, 2.2);
  }

  worldToPan(wx) {
    const visibleHalfSpan = Math.max(40, this.halfWorld / Math.max(0.25, this.zoom));
    return clamp((wx - this.cameraX) / visibleHalfSpan, -0.9, 0.9);
  }

  async setEnabled(on) {
    const ctx = this.ctx;
    if (!ctx || ctx.state === "closed") return;
    const wantEnabled = !!on;
    this.enabled = wantEnabled;

    if (!wantEnabled) {
      // Invalidate any in-flight resume without cancelling a pending hardware suspend.
      if (!this.suspended) this.suspendSeq++;
      const t = ctx.currentTime;
      smoothSetTarget(this.outputGain.gain, 0.0, t, 0.16);
      smoothSetTarget(this.inspectedGain.gain, 0.0, t, 0.10);
      smoothSetTarget(this.inspectedVibDepth.gain, 0.0, t, 0.10);
      this.inspectedActive = false;
      this.pruneVoices(t);
      return;
    }

    if (this.suspended) return;

    if (ctx.state !== "running") {
      const seq = this.suspendSeq;
      try {
        await ctx.resume();
      } catch {}
      if (this.suspendSeq !== seq || this.suspended || !this.enabled || ctx.state !== "running") {
        return;
      }
    }

    const t = ctx.currentTime;
    if (!this.suspended && this.enabled && ctx.state === "running") {
      smoothSetTarget(this.outputGain.gain, this.volume, t, 0.35);
      this.nextNoteTime = Math.max(t + 0.22, this.nextNoteTime);
    }
  }

  setVolume(level) {
    const ctx = this.ctx;
    this.volume = clamp01(level);
    if (!ctx || ctx.state === "closed") return;
    if (this.enabled && !this.suspended) {
      const t = ctx.currentTime;
      smoothSetTarget(this.outputGain.gain, this.volume, t, 0.08);
    }
  }

  async setSuspended(suspended) {
    const ctx = this.ctx;
    if (!ctx || ctx.state === "closed") return;
    const wantSuspend = !!suspended;
    if (this.suspended === wantSuspend) return;
    this.suspended = wantSuspend;
    const seq = ++this.suspendSeq;
    const t = ctx.currentTime;

    if (wantSuspend) {
      smoothSetTarget(this.outputGain.gain, 0.0, t, 0.06);
      smoothSetTarget(this.inspectedGain.gain, 0.0, t, 0.06);
      smoothSetTarget(this.inspectedVibDepth.gain, 0.0, t, 0.06);
      this.inspectedActive = false;
      this.pruneVoices(t);
      setTimeout(() => {
        if (this.suspendSeq === seq && this.suspended && ctx.state === "running") {
          try {
            const p = ctx.suspend();
            if (p && typeof p.catch === "function") p.catch(() => {});
          } catch {}
        }
      }, 200);
    } else if (this.enabled) {
      try {
        await ctx.resume();
      } catch {}
      if (this.suspendSeq !== seq || this.suspended || !this.enabled || ctx.state !== "running") {
        return;
      }
      const rt = ctx.currentTime;
      this.nextNoteTime = rt + 0.18;
      this.pruneVoices(rt);
      smoothSetTarget(this.outputGain.gain, this.volume, rt, 0.22);
    }
  }

  reset() {
    const ctx = this.ctx;
    if (!ctx || ctx.state === "closed") return;
    const t = ctx.currentTime;
    this.degreeWalk = 2;
    this.noteStep = 0;
    this.phraseTotalNotes = 5;
    this.phraseNotesLeft = 5;
    this.phraseMotif = [];
    this.motifReplayQueue = [];
    this.motifSide = 1;
    this.rootIndex = 0;
    this.nextRootShiftTime = t + 110;
    this.sharp4SuppressUntil = t + SHARP4_ROOT_SHIFT_SUPPRESS_SEC;
    this.solarDipUntil = -10;
    this.currentScale = LYDIAN_SCALE;
    this.nextNoteTime = t + 0.35;

    this.lastSpeciationTime = -10;
    this.lastBiteCueTime = -10;
    this.lastDivisionCueTime = -10;
    this.lastLysisCueTime = -10;
    this.lastDeflectCueTime = -10;
    this.lastVenomCueTime = -10;
    this.lastMatingCueTime = -10;
    this.lastTerritoryCueTime = -10;
    this.lastSporeCueTime = -10;
    this.lastBubbleCueTime = -10;

    // Fade out any ringing voices cleanly without cutting or leaking nodes
    const snapshot = this.activeVoices.slice();
    for (let i = 0; i < snapshot.length; i++) {
      this.stealVoice(snapshot[i], t);
    }
    this.pruneVoices(t);
    smoothSetTarget(this.sharp4Gain.gain, 0.0, t, 0.18);
    smoothSetTarget(this.inspectedGain.gain, 0.0, t, 0.12);
    smoothSetTarget(this.inspectedVibDepth.gain, 0.0, t, 0.12);
    this.inspectedActive = false;
    this.applyRootFrequencies(t, 1.2);
  }

  applyRootFrequencies(now, tau = 2.6) {
    const rc = this.getCurrentRootCenter();
    const rootMidi = BASE_ROOT_MIDI + rc.offset;
    for (let i = 0; i < this.padVoices.length; i++) {
      const pv = this.padVoices[i];
      if (!pv.dual) {
        const hz = midiToHz(rootMidi + PAD_INTERVALS_LYDIAN[pv.i]);
        smoothSetTarget(pv.o1.frequency, hz, now, tau);
        smoothSetTarget(pv.o2.frequency, hz, now, tau);
      } else {
        const hzL = midiToHz(rootMidi + PAD_INTERVALS_LYDIAN[pv.i]);
        const hzD = midiToHz(rootMidi + PAD_INTERVALS_DORIAN[pv.i]);
        smoothSetTarget(pv.o1L.frequency, hzL, now, tau);
        smoothSetTarget(pv.o2L.frequency, hzL, now, tau);
        smoothSetTarget(pv.o1D.frequency, hzD, now, tau);
        smoothSetTarget(pv.o2D.frequency, hzD, now, tau);
      }
    }
    smoothSetTarget(this.sharp4Osc.frequency, midiToHz(rootMidi + PAD_SHARP4_INTERVAL), now, tau);
    smoothSetTarget(this.subOsc.frequency, midiToHz(rc.subMidi), now, tau);
  }

  /**
   * Subtle quiet harmonic breath tucked at root / 5th / 9th of active scale (no #4),
   * following the currently inspected organism's live CTRNN activity.
   */
  setInspectedPulse(active, { activity = 0, pan = 0, hue = 0 } = {}) {
    const ctx = this.ctx;
    if (!ctx || ctx.state === "closed") return;
    const t = ctx.currentTime;
    if (!active || !this.enabled || this.suspended) {
      if (this.inspectedActive) {
        this.inspectedActive = false;
      }
      smoothSetTarget(this.inspectedGain.gain, 0.0, t, 0.14);
      smoothSetTarget(this.inspectedVibDepth.gain, 0.0, t, 0.14);
      return;
    }
    this.inspectedActive = true;
    const act = clamp01(activity);
    const scale = this.currentScale;
    // Root (deg 0), 5th (deg 4 -> +7 st), or 9th (deg 8 -> +14 st) in both Lydian & Dorian
    const degChoices = [0, 4, 8];
    const deg = degChoices[Math.floor((((hue % 1) + 1) % 1) * degChoices.length)];
    let midi = scaleMidi(scale, 62 + this.getRootOffset(), deg);
    while (midi > 81) midi -= 12;
    while (midi < 50) midi += 12;
    const hz = midiToHz(midi);
    const calm = this.lastFeatures.paused ? 0.36 : 1.0;

    smoothSetTarget(this.inspectedOsc.frequency, hz, t, 0.16);
    smoothSetTarget(this.inspectedHarm.frequency, hz * 2.0, t, 0.16);
    smoothSetTarget(this.inspectedVibLfo.frequency, 0.65 + act * 3.2, t, 0.22);
    smoothSetTarget(this.inspectedVibDepth.gain, 1.5 + act * 3.8, t, 0.22);
    smoothSetTarget(this.inspectedFilter.frequency, 520 + act * 860, t, 0.18);
    smoothSetTarget(this.inspectedPan.pan, clamp(pan, -0.9, 0.9), t, 0.14);
    smoothSetTarget(this.inspectedGain.gain, calm * (0.006 + act * 0.020), t, 0.18);
  }

  /**
   * Update acoustic parameters from Rust's evolutionary telemetry vector
   * (26 floats preferred; backward-compatible with legacy 20-float vectors).
   */
  update(features, { zoom = 1.2, paused = false, rateScale = 1, cameraX = 0, halfWorld = 400 } = {}) {
    const ctx = this.ctx;
    if (!ctx || ctx.state === "closed") return;
    const now = ctx.currentTime;
    // Prune active & draining voices consistently even while paused, disabled, or empty
    this.pruneVoices(now);

    if (!features || features.length < 20) return;

    this.cameraX = Number.isFinite(cameraX) ? cameraX : 0;
    this.halfWorld = Number.isFinite(halfWorld) && halfWorld > 1 ? halfWorld : 400;
    this.zoom = Number.isFinite(zoom) ? Math.max(0.25, zoom) : 1.2;
    const effRate = Number.isFinite(rateScale) ? Math.max(1, rateScale) : 1;

    const zoomNorm = clamp((Math.log2(this.zoom) + 2) / 5, 0, 1);
    const hasExt = features.length >= 26;
    const hasTraits = features.length >= 29;
    const hasEcology = features.length >= 35;
    const rawPan = Number.isFinite(features[18]) ? features[18] : 0;
    const camPan = this.worldToPan(rawPan * this.halfWorld);

    const f = {
      pop: features[0],
      health: clamp01(features[1]),
      bins: [features[2], features[3], features[4], features[5], features[6], features[7]],
      activity: clamp01(features[8]),
      bites: clamp01(features[9]),
      diversity: clamp01(features[10]),
      complexity: clamp01(features[11]), // 0 = primitive 2-cell Gen 0 → 1 = rich multicellular reef
      photo: clamp01(features[12]),
      flagellum: clamp01(features[13]),
      eye: clamp01(features[14]),
      jaw: clamp01(features[15]),
      armor: clamp01(features[16]),
      neural: clamp01(features[17]),
      pan: camPan,
      divisions: hasExt ? clamp01(features[20]) : 0,
      lysis: hasExt ? clamp01(features[21]) : 0,
      deflect: hasExt ? clamp01(features[22]) : 0,
      depth: hasExt ? clamp01(features[23]) : 0.35,
      solar: hasExt ? clamp01(features[24]) : 0.85,
      mutagen: hasExt ? clamp01(features[25]) : 0.0,
      toxin: hasTraits ? clamp01(features[26]) : 0.0,
      camo: hasTraits ? clamp01(features[27]) : 0.0,
      venom: hasTraits ? clamp01(features[28]) : 0.0,
      infected: hasEcology ? clamp01(features[29]) : 0.0,
      mating: hasEcology ? clamp01(features[30]) : 0.0,
      symbiont: hasEcology ? clamp01(features[31]) : 0.0,
      territory: hasEcology ? clamp01(features[32]) : 0.0,
      spore: hasEcology ? clamp01(features[33]) : 0.0,
      immunity: hasEcology ? clamp01(features[34]) : 0.0,
      zoom: zoomNorm,
      paused,
      rateScale: effRate,
    };
    this.lastFeatures = f;

    const h = this.getHabitat();

    // Harmonic gravity: sunlit photosynthetic life leans luminous Lydian;
    // jawed predators & bites crossfade sharply toward contemplative Dorian.
    const dorianWeight = clamp(
      f.jaw * 1.15 + f.bites * 0.65 - f.photo * 0.35 - (f.solar - 0.5) * 0.18 + h.dorianBias,
      0,
      1
    );
    // Gentle scale hysteresis around 0.50 prevents melodic chatter at crossover
    if (this.currentScale === LYDIAN_SCALE && dorianWeight > 0.53) {
      this.currentScale = DORIAN_SCALE;
    } else if (this.currentScale === DORIAN_SCALE && dorianWeight < 0.47) {
      this.currentScale = LYDIAN_SCALE;
    }

    const specHue = features[19];
    if (this.enabled && !this.suspended && !paused && specHue >= 0.0) {
      this.speciationChime(specHue, f.pan, effRate);
    }

    if (!this.enabled || this.suspended) return;

    const t = now;
    const alive = Math.min(1, f.pop / 35);
    const calm = paused ? 0.35 : 1.0;
    const burstSlow = Math.sqrt(effRate);
    const burstAtten = 1 / (1 + (effRate - 1) * 0.12);

    // Steepened equal-power S-curve crossfade across [0.38..0.62] so dual
    // thirds/sevenths never linger simultaneously at -3 dB.
    const cross = smoothstep(0.38, 0.62, dorianWeight);
    const angle = cross * (Math.PI * 0.5);
    const lydianMix = cross >= 1 ? 0.0 : Math.cos(angle);
    const dorianMix = cross <= 0 ? 0.0 : Math.sin(angle);

    // 1. Update 6 lineage pad voices + subtle drift restlessness under mutagen or infection
    const driftCents = 3.8 + f.mutagen * 11.0 + f.infected * 6.5;
    for (let i = 0; i < this.padDriftDepths.length; i++) {
      this.padDriftDepths[i].gain.setTargetAtTime(driftCents, t, 0.7);
    }
    for (let i = 0; i < 6; i++) {
      const pv = this.padVoices[i];
      const share = Math.max(0.05, f.bins[i]);
      const level = alive * calm * (0.042 + share * 0.175 + f.photo * 0.045) * (i < 2 ? 0.90 : 0.72);
      pv.gain.gain.setTargetAtTime(level, t, 0.9);
      if (pv.dual) {
        pv.gainL.gain.setTargetAtTime(lydianMix, t, 0.45);
        pv.gainD.gain.setTargetAtTime(dorianMix, t, 0.45);
      }
    }

    // Sunlit Lydian #4 whisper: gated smoothly to 0 by dorianWeight >= 0.40
    // AND suppressed for 4 s across root shifts so D#5 never rubs a D hall tail.
    const sharp4DorianGate = 1 - smoothstep(0.18, 0.40, dorianWeight);
    const sharp4ShiftGate = t < this.sharp4SuppressUntil
      ? 0.0
      : smoothstep(0.0, 1.5, t - this.sharp4SuppressUntil);
    const sharp4Level = alive * calm * lydianMix * sharp4DorianGate * sharp4ShiftGate
      * f.photo * f.solar * 0.028 * (0.45 + f.diversity * 0.55);
    const sharp4Tau = (sharp4DorianGate === 0 || sharp4ShiftGate === 0) ? 0.22 : 1.3;
    this.sharp4Gain.gain.setTargetAtTime(sharp4Level, t, sharp4Tau);

    // Pad & master brightness respond to habitat, complexity, sunlight, depth, zoom & solar dip
    const depthDark = 1 - f.depth * 0.24;
    const solarScale = 0.58 + f.solar * 0.42;
    const dipRem = t < this.solarDipUntil ? clamp01((this.solarDipUntil - t) / SOLAR_DIP_SEC) : 0;
    const dipCurve = dipRem > 0 ? smoothstep(0.0, 0.42, dipRem) : 0;

    // Pad LP strictly <= 700 Hz (clamp base <= 650 to leave headroom for ±48 Hz breath LFO)
    const rawPadCut = (210 + f.photo * 120 + f.complexity * 120 + f.zoom * 80 + f.solar * 70)
      * depthDark * h.padCutMul * (1 - 0.38 * dipCurve);
    const padCut = clamp(rawPadCut, 160, 650);
    this.lastPadCut = padCut;
    this.padLp.frequency.setTargetAtTime(padCut, t, dipCurve > 0 ? 0.28 : 0.8);

    const rawMasterCut = (1750 + f.complexity * 980 + f.eye * 600 + f.zoom * 420)
      * solarScale * (1 - f.depth * 0.14) * (1 - f.camo * 0.14) * h.masterCutMul * (1 - 0.44 * dipCurve);
    const masterCut = clamp(rawMasterCut, 950, 4400);
    this.lastMasterCut = masterCut;
    this.masterLp.frequency.setTargetAtTime(masterCut, t, dipCurve > 0 ? 0.24 : 0.6);

    // 2. Chebyshev T2 octave shimmer blooms with sunlight, photosynthesis & complexity
    const shimmer = alive * calm * (0.012 + f.photo * 0.040 + f.complexity * 0.036 + f.mutagen * 0.025 + f.toxin * 0.014 + f.symbiont * 0.022)
      * (0.35 + f.solar * 0.65)
      * (1 - dorianWeight * 0.52)
      * h.shimmerMul;
    this.shimmerGain.gain.setTargetAtTime(shimmer, t, 1.1);
    this.shimmerBp.frequency.setTargetAtTime(1680 + f.solar * 220 + f.mutagen * 420 + f.toxin * 280, t, 0.9);

    // Space depth adapts gently to habitat, depth & mutagen restlessness
    this.reverbWet.gain.setTargetAtTime(clamp(h.reverbWetBase + f.depth * 0.06, 0.22, 0.54), t, 1.0);
    this.delayWet.gain.setTargetAtTime(clamp(h.delayWetBase + f.mutagen * 0.08, 0.12, 0.38), t, 0.8);

    // 3. Deep sub foundation, aquatic air & depth/habitat-scaled benthic rumble
    this.subGain.gain.setTargetAtTime(alive * calm * (0.13 + f.jaw * 0.055 + f.depth * 0.035), t, 0.9);
    this.airGain.gain.setTargetAtTime(calm * (0.028 + f.activity * 0.022) * (1 - f.depth * 0.22) * h.airMul, t, 0.8);
    this.benthicLp.frequency.setTargetAtTime(86 + f.depth * 48, t, 1.2);
    this.benthicGain.gain.setTargetAtTime(calm * (0.004 + f.depth * f.depth * 0.068) * h.benthicMul, t, 1.2);

    // 4. Rate-throttled ecological micro-cues
    if (!paused) {
      if (f.bites > 0.35 && t - this.lastBiteCueTime > 1.8 * burstSlow) {
        this.lastBiteCueTime = t;
        const biteMidi = 38 + this.getRootOffset() + (Math.random() < 0.5 ? 0 : 7);
        this.triggerNote(t + 0.02, biteMidi, 0.13 * burstAtten, 0.9, f.pan * 0.7, PROFILES.saw, 0.16, 0.38, false);
      }

      if (f.divisions > 0.18 && t - this.lastDivisionCueTime > 0.75 * burstSlow) {
        this.lastDivisionCueTime = t;
        this.triggerDivisionPluck(t + 0.01, f.divisions, f.pan, burstAtten);
      }

      if (f.lysis > 0.20 && t - this.lastLysisCueTime > 1.4 * burstSlow) {
        this.lastLysisCueTime = t;
        this.triggerLysisSwell(t + 0.015, f.lysis, f.pan, burstAtten);
      }

      if (f.deflect > 0.15 && t - this.lastDeflectCueTime > 0.55 * burstSlow) {
        this.lastDeflectCueTime = t;
        this.triggerDeflectTick(t + 0.008, f.deflect, f.pan, burstAtten);
      }

      if (f.venom > 0.14 && t - this.lastVenomCueTime > 0.9 * burstSlow) {
        this.lastVenomCueTime = t;
        this.triggerVenomSting(t + 0.01, f.venom, f.pan, burstAtten);
      }

      if (f.mating > 0.16 && t - this.lastMatingCueTime > 1.3 * burstSlow) {
        this.lastMatingCueTime = t;
        const base = scaleMidi(this.currentScale, 62 + this.getRootOffset(), Math.floor(Math.random() * 5));
        this.triggerNote(t + 0.01, base, 0.036 * burstAtten, 1.05, f.pan * 0.65, PROFILES.bell, 0.36, 0.56, false);
        this.triggerNote(t + 0.065, base + 7, 0.030 * burstAtten, 1.15, clamp(f.pan * 0.65 + 0.12, -0.9, 0.9), PROFILES.bell, 0.38, 0.60, false);
      }

      if (f.territory > 0.18 && t - this.lastTerritoryCueTime > 1.5 * burstSlow) {
        this.lastTerritoryCueTime = t;
        const terrMidi = 38 + this.getRootOffset() + (Math.random() < 0.5 ? 0 : 7);
        this.triggerNote(t + 0.01, terrMidi + 12, 0.032 * burstAtten, 0.42, f.pan * 0.72, PROFILES.tri, 0.22, 0.42, false);
      }

      if (f.spore > 0.18 && t - this.lastSporeCueTime > 1.6 * burstSlow) {
        this.lastSporeCueTime = t;
        const sporeMidi = scaleMidi(DORIAN_SCALE, 69 + this.getRootOffset(), Math.floor(Math.random() * 6));
        this.triggerNote(t + 0.012, sporeMidi, 0.022 * burstAtten, 0.36, f.pan * 0.80, PROFILES.tri, 0.30, 0.52, false);
      }

      if (h.bubbleChance > 0 && alive > 0.15 && t - this.lastBubbleCueTime > 3.2 * burstSlow) {
        if (Math.random() < h.bubbleChance) {
          this.lastBubbleCueTime = t;
          const bPan = (Math.random() * 2 - 1) * h.panSpread;
          this.triggerBubblePluck(t + 0.02, bPan, burstAtten);
        }
      }
    }

    // 5. Look-ahead melodic scheduler with stale-clock clamp, motif echoes, phrase rests & root drift
    if (!paused && alive > 0.1) {
      if (this.nextNoteTime < t) {
        this.nextNoteTime = t + 0.02;
      }
      const horizon = t + LOOKAHEAD_SEC;
      let guard = 0;
      while (this.nextNoteTime < horizon && guard++ < 5) {
        // Breathe quietly at phrase boundaries and seed occasional motif call-and-response
        if (this.phraseNotesLeft <= 0) {
          const nextTotal = 4 + Math.floor(Math.random() * 4);
          this.phraseTotalNotes = nextTotal;
          this.phraseNotesLeft = nextTotal;

          // Only drift macro root center during a natural quiet phrase boundary
          if (this.nextNoteTime >= this.nextRootShiftTime) {
            const roots = h.roots;
            this.rootIndex = (this.rootIndex + 1) % roots.length;
            this.nextRootShiftTime = this.nextNoteTime + 95 + Math.random() * 45;
            this.sharp4SuppressUntil = Math.max(t, this.nextNoteTime) + SHARP4_ROOT_SHIFT_SUPPRESS_SEC;
            this.phraseMotif = [];
            this.motifReplayQueue = [];
            smoothSetTarget(this.sharp4Gain.gain, 0.0, t, 0.22);
            this.applyRootFrequencies(this.nextNoteTime, 3.0);
          } else if (this.phraseMotif.length >= 3 && Math.random() < 0.42) {
            // Build inverted or transposed call-and-response fragment across L/R delay
            const anchor = this.phraseMotif[0];
            const invert = Math.random() < 0.5;
            const transpose = invert ? 0 : (Math.random() < 0.5 ? 2 : -2);
            const fragLen = Math.min(this.phraseMotif.length, 3 + (Math.random() < 0.5 ? 1 : 0));
            this.motifSide = -this.motifSide;
            this.motifReplayQueue = this.phraseMotif.slice(0, fragLen).map((d) => ({
              deg: clamp(invert ? anchor - (d - anchor) : d + transpose, -2, 8),
              side: this.motifSide,
            }));
          }

          const restSec = (1.15 + Math.random() * 1.15 + (1 - f.activity) * 0.45) * h.restMul;
          this.nextNoteTime += restSec;
          continue;
        }

        if (this.motifReplayQueue.length > 0 || Math.random() > 0.12) {
          this.scheduleEvolutionNote(this.nextNoteTime, f, dorianWeight, effRate);
        }
        this.phraseNotesLeft--;

        // Primitive Gen 0 is spacious; complex sighted reefs weave faster; habitat scales pacing
        const baseStep = 1.95 - f.complexity * 0.85 - f.neural * 0.45 - f.activity * 0.28;
        const burstRelax = 1 + Math.min(0.45, (effRate - 1) * 0.14);
        const stepSec = Math.max(0.40, baseStep) * h.stepMul * burstRelax * (0.72 + Math.random() * 0.58);
        this.nextNoteTime += stepSec;
      }
    } else if (this.nextNoteTime < t) {
      this.nextNoteTime = t + 0.02;
    }
  }

  scheduleEvolutionNote(time, f, dorianWeight, rateScale = 1) {
    const h = this.getHabitat();
    const scale = this.currentScale;

    let deg;
    let pan;
    if (this.motifReplayQueue.length > 0) {
      const echoed = this.motifReplayQueue.shift();
      deg = echoed.deg;
      this.degreeWalk = deg;
      pan = echoed.side * clamp(h.panSpread * (0.68 + Math.random() * 0.26), 0.30, 0.88);
    } else {
      // Gentle mean-reverting contour walk (wider leaps under mutagen, drifting fifths in Pelagic)
      let stepDelta;
      if (h.fifthBias > 0 && Math.random() < h.fifthBias * 0.45) {
        stepDelta = Math.random() < 0.5 ? 4 : -4; // drifting fifths
      } else {
        const leapChance = 0.26 + f.mutagen * 0.22;
        stepDelta = Math.random() < leapChance
          ? (Math.random() < 0.5 ? 2 : -2)
          : (Math.random() < 0.5 ? 1 : -1);
        if (f.mutagen > 0.35 && Math.random() < f.mutagen * 0.25) {
          stepDelta = Math.random() < 0.5 ? 3 : -3;
        }
      }
      const centerPull = this.degreeWalk > 6 ? -1 : this.degreeWalk < 0 ? 1 : 0;
      this.degreeWalk = clamp(this.degreeWalk + stepDelta + (Math.random() < 0.35 ? centerPull : 0), -2, 8);
      deg = this.degreeWalk;
      pan = (Math.random() * 2 - 1) * h.panSpread;

      this.phraseMotif.push(deg);
      if (this.phraseMotif.length > 4) this.phraseMotif.shift();
    }

    // Avoid melodic #4 during root-shift suppression window or Dorian crossover
    if (scale === LYDIAN_SCALE && (((deg % 7) + 7) % 7) === 3) {
      if (time < this.sharp4SuppressUntil || dorianWeight >= 0.40) {
        deg = Math.random() < 0.5 ? deg + 1 : deg - 1;
      }
    }
    this.noteStep++;

    // Normalized organ timbre weights so no organ shadows another
    const wSaw = f.jaw > 0.05 ? f.jaw * 1.15 + f.bites * 0.35 : 0.0;
    const wTri = 0.14 + f.flagellum * 0.95 + f.neural * 0.25;
    const wBell = 0.22 + f.eye * 1.35 + f.photo * 0.55 + f.armor * 0.25;
    const wSum = wSaw + wTri + wBell;
    const r = Math.random() * wSum;

    let profile = PROFILES.bell;
    let baseMidi = 62;
    let minFold = 62;
    let maxFold = 86;
    let delaySend = 0.34;
    let revSend = 0.48;

    if (r < wSaw) {
      // Saw predator accent: kept cleanly below upper bell sparkle
      profile = PROFILES.saw;
      baseMidi = 50;
      minFold = 42;
      maxFold = 66;
      delaySend = 0.16;
      revSend = 0.34;
    } else if (r < wSaw + wTri) {
      // Tri/Lead register: +0 / +12 above root center
      profile = PROFILES.tri;
      baseMidi = 50 + (Math.random() < 0.55 ? 12 : 0);
      minFold = 50;
      maxFold = 74;
      delaySend = 0.32;
      revSend = 0.38;
    } else {
      // Bell/Eyes register: +12 / +24 (glassy high bell boost in Abyssal Gradient)
      profile = PROFILES.bell;
      baseMidi = (f.eye > 0.08 ? 74 : 62) + h.bellOctaveBoost;
      minFold = h.bellOctaveBoost > 0 ? 74 : 62;
      maxFold = h.bellOctaveBoost > 0 ? 93 : 86;
      delaySend = 0.36;
      revSend = h.reverbWetBase + 0.14;
    }

    // Soft octave-fold within each voice's assigned register band
    let midi = scaleMidi(scale, baseMidi + this.getRootOffset(), deg);
    while (midi > maxFold) midi -= 12;
    while (midi < minFold) midi += 12;

    // Sinusoidal phrase arc peaking mid-phrase before tapering gently into rests
    const totalN = Math.max(1, this.phraseTotalNotes);
    const posIdx = clamp(totalN - this.phraseNotesLeft, 0, totalN - 1);
    const phrasePhase = (posIdx + 0.5) / totalN;
    const phraseArc = 0.62 + 0.52 * Math.sin(Math.PI * phrasePhase);

    const burstAtten = 1 / (1 + (Math.max(1, rateScale) - 1) * 0.12);
    const vel = (0.062 + f.complexity * 0.052 + f.neural * 0.036)
      * phraseArc
      * (0.82 + Math.random() * 0.28)
      * burstAtten;
    const dur = (0.65 + (1 - f.activity) * 0.95) * (h.stepMul > 1.15 ? 1.15 : 1.0);

    this.triggerNote(time, midi, vel, dur, pan, profile, delaySend, revSend, false);
  }

  registerVoice(voice, isCue, now) {
    const cap = isCue ? MAX_POLYPHONY : MAX_POLYPHONY - RESERVED_CUE_SLOTS;
    const total = this.activeVoices.length + this.drainingVoices.length;
    if (total >= cap) {
      let victimIdx = -1;
      for (let i = 0; i < this.activeVoices.length; i++) {
        if (!this.activeVoices[i].isCue) {
          victimIdx = i;
          break;
        }
      }
      if (victimIdx === -1 && isCue && this.activeVoices.length > 0) {
        victimIdx = 0;
      }
      if (victimIdx !== -1) {
        this.stealVoice(this.activeVoices[victimIdx], now);
      } else if (this.drainingVoices.length > 0) {
        this.cleanupVoice(this.drainingVoices[0]);
      } else {
        return false;
      }
      // Enforce strict ceiling counting draining voices against polyphony cap
      while (
        this.activeVoices.length + this.drainingVoices.length >= MAX_POLYPHONY
        && this.drainingVoices.length > 0
      ) {
        this.cleanupVoice(this.drainingVoices[0]);
      }
      if (this.activeVoices.length + this.drainingVoices.length >= MAX_POLYPHONY) {
        return false;
      }
    }
    this.activeVoices.push(voice);
    return true;
  }

  stealVoice(voice, now) {
    if (!voice || voice.stolen) return;
    voice.stolen = true;
    const idx = this.activeVoices.indexOf(voice);
    if (idx !== -1) this.activeVoices.splice(idx, 1);
    this.drainingVoices.push(voice);
    const g = voice.env.gain;
    try {
      if (typeof g.cancelAndHoldAtTime === "function") {
        g.cancelAndHoldAtTime(now);
      } else {
        // Firefox fallback: use tracked envelope gain instead of unreliable g.value
        const holdGain = estimateVoiceGain(voice, now);
        g.cancelScheduledValues(now);
        g.setValueAtTime(holdGain, now);
      }
      g.linearRampToValueAtTime(0.0, now + VOICE_STEAL_FADE_SEC);
    } catch {}

    // Guarded timeout ensures draining voices never pile up when currentTime is frozen
    if (voice.cleanupTimer === null || voice.cleanupTimer === undefined) {
      voice.cleanupTimer = setTimeout(() => {
        voice.cleanupTimer = null;
        this.cleanupVoice(voice);
      }, 60);
      if (voice.cleanupTimer && typeof voice.cleanupTimer.unref === "function") {
        voice.cleanupTimer.unref();
      }
    }
  }

  cleanupVoice(voice) {
    if (!voice || voice.cleaned) return;
    voice.cleaned = true;
    if (voice.cleanupTimer !== null && voice.cleanupTimer !== undefined) {
      clearTimeout(voice.cleanupTimer);
      voice.cleanupTimer = null;
    }
    if (voice.mainOsc) {
      try {
        voice.mainOsc.onended = null;
      } catch {}
    }
    const nodes = voice.nodes;
    for (let i = 0; i < nodes.length; i++) {
      try {
        nodes[i].disconnect();
      } catch {}
    }
    const ai = this.activeVoices.indexOf(voice);
    if (ai !== -1) this.activeVoices.splice(ai, 1);
    const di = this.drainingVoices.indexOf(voice);
    if (di !== -1) this.drainingVoices.splice(di, 1);
  }

  /**
   * Core geno-2 / cymion expressive synth voice:
   * pitch onset glide + chorus detune pair + harmonic overtone bloom +
   * resonant filter envelope + click-free linear attack + onended node cleanup.
   */
  triggerNote(
    time,
    midi,
    velocity,
    duration,
    panVal,
    profile,
    delaySendGain = 0.26,
    revSendGain = 0.38,
    isCue = false,
    claritySendGain = 0.0
  ) {
    const ctx = this.ctx;
    if (!ctx || ctx.state === "closed") return;
    const now = ctx.currentTime;
    this.pruneVoices(now);

    const t0 = Math.max(time, now + NOTE_MIN_LEAD_SEC);
    const dur = Math.max(0.06, duration);
    const atkT = t0 + profile.attack;
    const sustainT = Math.max(
      atkT + 0.005,
      Math.min(t0 + dur - NOTE_SUSTAIN_GUARD_SEC, t0 + dur * NOTE_SUSTAIN_FRAC)
    );
    const releaseEndT = Math.max(sustainT + 0.02, t0 + dur + profile.release);
    const zeroEndT = releaseEndT + 0.015;
    const stopT = zeroEndT + NOTE_VOICE_END_PAD_SEC;

    const vel = clamp(velocity, 0.002, 0.85);
    const hz = clamp(midiToHz(midi), 28, 4200);

    const filter = biquad(ctx, "lowpass", Math.min(5400, hz * profile.filterBase), profile.filterQ);
    const floorCut = Math.min(4800, Math.max(180, hz * profile.filterFloor));
    const peakCut = Math.min(
      5600,
      Math.max(floorCut + 1, hz * (profile.filterBase + profile.filterEnv * (0.5 + vel * 3.0)))
    );
    const fAtkT = Math.min(sustainT, t0 + profile.attack * 1.4);
    const fDecT = Math.max(fAtkT + 0.02, t0 + dur + profile.release * 0.6);
    filter.frequency.setValueAtTime(floorCut, t0);
    filter.frequency.exponentialRampToValueAtTime(peakCut, fAtkT);
    filter.frequency.exponentialRampToValueAtTime(floorCut, fDecT);

    // Click-free linear attack/sustain, exponential decay, final linear ramp to true 0
    const env = ctx.createGain();
    env.gain.setValueAtTime(0.0, t0);
    env.gain.linearRampToValueAtTime(vel, atkT);
    env.gain.linearRampToValueAtTime(vel * profile.sustain, sustainT);
    env.gain.exponentialRampToValueAtTime(0.0001, releaseEndT);
    env.gain.linearRampToValueAtTime(0.0, zeroEndT);

    const pan = ctx.createStereoPanner();
    pan.pan.value = clamp(panVal, -0.9, 0.9);

    const dSend = ctx.createGain();
    dSend.gain.value = delaySendGain;
    const rSend = ctx.createGain();
    rSend.gain.value = revSendGain;

    filter.connect(env);
    env.connect(pan);
    pan.connect(this.master);
    pan.connect(dSend);
    dSend.connect(this.delayIn);
    pan.connect(rSend);
    rSend.connect(this.reverbIn);

    const nodes = [filter, env, pan, dSend, rSend];
    if (claritySendGain > 0) {
      const cSend = ctx.createGain();
      cSend.gain.value = claritySendGain;
      pan.connect(cSend);
      cSend.connect(this.clarityBus);
      nodes.push(cSend);
    }

    // Main oscillator with onset glide
    const o1 = ctx.createOscillator();
    o1.type = profile.wave;
    o1.frequency.setValueAtTime(Math.max(20, hz * profile.glideMul), t0);
    o1.frequency.exponentialRampToValueAtTime(hz, t0 + profile.glideSec);
    o1.connect(filter);

    // Detuned chorus companion oscillator
    const o2 = ctx.createOscillator();
    o2.type = profile.wave;
    o2.frequency.setValueAtTime(hz, t0 + CHORUS_START_OFFSET_SEC);
    o2.detune.value = profile.chorusCents;
    const o2g = ctx.createGain();
    o2g.gain.value = profile.chorusGain;
    o2.connect(o2g);
    o2g.connect(filter);

    // Cymion harmonic overtone bloom (linear attack, exponential fade)
    const ov = ctx.createOscillator();
    ov.type = "sine";
    ov.frequency.setValueAtTime(clamp(hz * profile.overtoneMult, 28, 5200), t0);
    const ovg = ctx.createGain();
    const ovEndT = profile.overtoneFast
      ? Math.max(atkT + 0.02, t0 + Math.min(0.45, dur * 0.55))
      : Math.max(atkT + 0.02, t0 + dur + profile.release * 0.8);
    ovg.gain.setValueAtTime(0.0, t0);
    ovg.gain.linearRampToValueAtTime(profile.overtoneGain, atkT);
    ovg.gain.exponentialRampToValueAtTime(0.0001, ovEndT);
    ovg.gain.linearRampToValueAtTime(0.0, ovEndT + 0.01);
    ov.connect(ovg);
    ovg.connect(filter);

    nodes.push(o1, o2, o2g, ov, ovg);

    const voice = {
      env,
      mainOsc: o1,
      peakGain: vel,
      atkT,
      sustainT,
      releaseEndT,
      sustainFrac: profile.sustain,
      end: stopT,
      t0,
      isCue,
      stolen: false,
      cleaned: false,
      cleanupTimer: null,
      nodes,
    };

    if (!this.registerVoice(voice, isCue, now)) {
      this.cleanupVoice(voice);
      return;
    }

    o1.onended = () => this.cleanupVoice(voice);
    o1.start(t0);
    o2.start(t0 + CHORUS_START_OFFSET_SEC);
    ov.start(t0);
    o1.stop(stopT);
    o2.stop(stopT);
    ov.stop(stopT);
  }

  // Boosted clear bubble/pluck for cell division telemetry [20] (+4.6 dB + clarity bus)
  triggerDivisionPluck(time, intensity, panVal, atten = 1) {
    const ctx = this.ctx;
    if (!ctx || ctx.state === "closed") return;
    const now = ctx.currentTime;
    const t0 = Math.max(time, now + NOTE_MIN_LEAD_SEC);
    const scale = this.currentScale;
    const deg = [0, 2, 4, 7, 9][Math.floor(Math.random() * 5)];
    const hz = midiToHz(clamp(scaleMidi(scale, 69 + this.getRootOffset(), deg), 64, 84));
    const end = t0 + 0.34;
    const stopT = end + 0.05;

    const osc = ctx.createOscillator();
    osc.type = "sine";
    osc.frequency.setValueAtTime(hz * 0.90, t0);
    osc.frequency.exponentialRampToValueAtTime(hz * 1.12, t0 + 0.085);

    const env = ctx.createGain();
    const peak = (0.034 + intensity * 0.040) * atten;
    const atkT = t0 + 0.008;
    env.gain.setValueAtTime(0.0, t0);
    env.gain.linearRampToValueAtTime(peak, atkT);
    env.gain.exponentialRampToValueAtTime(0.0001, end - 0.02);
    env.gain.linearRampToValueAtTime(0.0, end);

    const pan = ctx.createStereoPanner();
    pan.pan.value = clamp(panVal, -0.88, 0.88);
    const dSend = ctx.createGain();
    dSend.gain.value = 0.32;
    const rSend = ctx.createGain();
    rSend.gain.value = 0.50;
    const cSend = ctx.createGain();
    cSend.gain.value = 0.65;

    osc.connect(env);
    env.connect(pan);
    pan.connect(this.master);
    pan.connect(cSend);
    cSend.connect(this.clarityBus);
    pan.connect(dSend);
    dSend.connect(this.delayIn);
    pan.connect(rSend);
    rSend.connect(this.reverbIn);

    const voice = {
      env,
      mainOsc: osc,
      peakGain: peak,
      atkT,
      sustainT: atkT,
      releaseEndT: end - 0.02,
      sustainFrac: 1.0,
      end: stopT,
      t0,
      isCue: false,
      stolen: false,
      cleaned: false,
      cleanupTimer: null,
      nodes: [osc, env, pan, dSend, rSend, cSend],
    };
    if (!this.registerVoice(voice, false, now)) {
      this.cleanupVoice(voice);
      return;
    }
    osc.onended = () => this.cleanupVoice(voice);
    osc.start(t0);
    osc.stop(stopT);
  }

  // Subtle resonant bubble pluck for Primordial Soup ambiance
  triggerBubblePluck(time, panVal, atten = 1) {
    const ctx = this.ctx;
    if (!ctx || ctx.state === "closed") return;
    const now = ctx.currentTime;
    const t0 = Math.max(time, now + NOTE_MIN_LEAD_SEC);
    const deg = [0, 4, 7][Math.floor(Math.random() * 3)];
    const hz = midiToHz(clamp(scaleMidi(this.currentScale, 62 + this.getRootOffset(), deg), 58, 79));
    const end = t0 + 0.24;
    const stopT = end + 0.05;

    const osc = ctx.createOscillator();
    osc.type = "sine";
    osc.frequency.setValueAtTime(hz * 0.72, t0);
    osc.frequency.exponentialRampToValueAtTime(hz * 1.18, t0 + 0.09);

    const bp = biquad(ctx, "bandpass", hz, 5.2);
    bp.frequency.setValueAtTime(hz * 0.80, t0);
    bp.frequency.exponentialRampToValueAtTime(hz * 1.25, t0 + 0.11);

    const env = ctx.createGain();
    const peak = 0.026 * atten;
    const atkT = t0 + 0.008;
    env.gain.setValueAtTime(0.0, t0);
    env.gain.linearRampToValueAtTime(peak, atkT);
    env.gain.exponentialRampToValueAtTime(0.0001, end - 0.02);
    env.gain.linearRampToValueAtTime(0.0, end);

    const pan = ctx.createStereoPanner();
    pan.pan.value = clamp(panVal, -0.88, 0.88);
    const dSend = ctx.createGain();
    dSend.gain.value = 0.28;
    const rSend = ctx.createGain();
    rSend.gain.value = 0.52;

    osc.connect(bp);
    bp.connect(env);
    env.connect(pan);
    pan.connect(this.master);
    pan.connect(dSend);
    dSend.connect(this.delayIn);
    pan.connect(rSend);
    rSend.connect(this.reverbIn);

    const voice = {
      env,
      mainOsc: osc,
      peakGain: peak,
      atkT,
      sustainT: atkT,
      releaseEndT: end - 0.02,
      sustainFrac: 1.0,
      end: stopT,
      t0,
      isCue: false,
      stolen: false,
      cleaned: false,
      cleanupTimer: null,
      nodes: [osc, bp, env, pan, dSend, rSend],
    };
    if (!this.registerVoice(voice, false, now)) {
      this.cleanupVoice(voice);
      return;
    }
    osc.onended = () => this.cleanupVoice(voice);
    osc.start(t0);
    osc.stop(stopT);
  }

  // Low descending muffled breath for organism lysis telemetry [21]
  triggerLysisSwell(time, intensity, panVal, atten = 1) {
    const ctx = this.ctx;
    if (!ctx || ctx.state === "closed") return;
    const now = ctx.currentTime;
    const t0 = Math.max(time, now + NOTE_MIN_LEAD_SEC);
    const midi = 38 + this.getRootOffset() + (Math.random() < 0.5 ? 0 : 7);
    const hz = midiToHz(midi);
    const end = t0 + 1.45;
    const stopT = end + 0.06;

    const osc = ctx.createOscillator();
    osc.type = "triangle";
    osc.frequency.setValueAtTime(hz, t0);
    osc.frequency.exponentialRampToValueAtTime(hz * 0.84, t0 + 1.25);

    const oscGain = ctx.createGain();
    oscGain.gain.value = 0.55;

    const breath = ctx.createBufferSource();
    breath.buffer = this.brownBuf;
    const breathGain = ctx.createGain();
    breathGain.gain.value = 0.85;

    const lp = biquad(ctx, "lowpass", 440 + intensity * 120, 0.82);
    lp.frequency.setValueAtTime(440 + intensity * 120, t0);
    lp.frequency.exponentialRampToValueAtTime(140, end - 0.1);

    const env = ctx.createGain();
    const peak = (0.032 + intensity * 0.030) * atten;
    const atkT = t0 + 0.18;
    env.gain.setValueAtTime(0.0, t0);
    env.gain.linearRampToValueAtTime(peak, atkT);
    env.gain.exponentialRampToValueAtTime(0.0001, end - 0.02);
    env.gain.linearRampToValueAtTime(0.0, end);

    const pan = ctx.createStereoPanner();
    pan.pan.value = clamp(panVal * 0.6, -0.8, 0.8);
    const rSend = ctx.createGain();
    rSend.gain.value = 0.62;

    osc.connect(oscGain);
    oscGain.connect(lp);
    breath.connect(breathGain);
    breathGain.connect(lp);
    lp.connect(env);
    env.connect(pan);
    pan.connect(this.master);
    pan.connect(rSend);
    rSend.connect(this.reverbIn);

    const voice = {
      env,
      mainOsc: osc,
      peakGain: peak,
      atkT,
      sustainT: atkT,
      releaseEndT: end - 0.02,
      sustainFrac: 1.0,
      end: stopT,
      t0,
      isCue: false,
      stolen: false,
      cleaned: false,
      cleanupTimer: null,
      nodes: [osc, oscGain, breath, breathGain, lp, env, pan, rSend],
    };
    if (!this.registerVoice(voice, false, now)) {
      this.cleanupVoice(voice);
      return;
    }
    osc.onended = () => this.cleanupVoice(voice);
    osc.start(t0);
    breath.start(t0, Math.random() * 2.0);
    osc.stop(stopT);
    breath.stop(stopT);
  }

  // Boosted crystalline tick for armor deflection telemetry [22] (+5.4 dB + clarity bus)
  triggerDeflectTick(time, intensity, panVal, atten = 1) {
    const ctx = this.ctx;
    if (!ctx || ctx.state === "closed") return;
    const now = ctx.currentTime;
    const t0 = Math.max(time, now + NOTE_MIN_LEAD_SEC);
    const deg = [4, 7, 11, 14][Math.floor(Math.random() * 4)];
    const hz = midiToHz(clamp(scaleMidi(this.currentScale, 81 + this.getRootOffset(), deg % 7), 78, 98));
    const end = t0 + 0.14;
    const stopT = end + 0.04;

    const osc = ctx.createOscillator();
    osc.type = "sine";
    osc.frequency.setValueAtTime(hz, t0);

    const bp = biquad(ctx, "bandpass", Math.min(4200, hz), 2.2);
    const env = ctx.createGain();
    const peak = (0.028 + intensity * 0.034) * atten;
    const atkT = t0 + 0.003;
    env.gain.setValueAtTime(0.0, t0);
    env.gain.linearRampToValueAtTime(peak, atkT);
    env.gain.exponentialRampToValueAtTime(0.0001, end - 0.015);
    env.gain.linearRampToValueAtTime(0.0, end);

    const pan = ctx.createStereoPanner();
    pan.pan.value = clamp(panVal, -0.88, 0.88);
    const dSend = ctx.createGain();
    dSend.gain.value = 0.26;
    const rSend = ctx.createGain();
    rSend.gain.value = 0.42;
    const cSend = ctx.createGain();
    cSend.gain.value = 0.95;

    osc.connect(bp);
    bp.connect(env);
    env.connect(pan);
    pan.connect(this.master);
    pan.connect(cSend);
    cSend.connect(this.clarityBus);
    pan.connect(dSend);
    dSend.connect(this.delayIn);
    pan.connect(rSend);
    rSend.connect(this.reverbIn);

    const voice = {
      env,
      mainOsc: osc,
      peakGain: peak,
      atkT,
      sustainT: atkT,
      releaseEndT: end - 0.015,
      sustainFrac: 1.0,
      end: stopT,
      t0,
      isCue: false,
      stolen: false,
      cleaned: false,
      cleanupTimer: null,
      nodes: [osc, bp, env, pan, dSend, rSend, cSend],
    };
    if (!this.registerVoice(voice, false, now)) {
      this.cleanupVoice(voice);
      return;
    }
    osc.onended = () => this.cleanupVoice(voice);
    osc.start(t0);
    osc.stop(stopT);
  }

  // Glassy FM recoil sting for aposematic venom discharge telemetry [28] (routed to clarityBus)
  triggerVenomSting(time, intensity, panVal, atten = 1) {
    const ctx = this.ctx;
    if (!ctx || ctx.state === "closed") return;
    const now = ctx.currentTime;
    const t0 = Math.max(time, now + NOTE_MIN_LEAD_SEC);
    const deg = [1, 4, 6, 8][Math.floor(Math.random() * 4)];
    const hz = midiToHz(clamp(scaleMidi(this.currentScale, 69 + this.getRootOffset(), deg % 7), 66, 92));
    const end = t0 + 0.19;
    const stopT = end + 0.05;

    const carrier = ctx.createOscillator();
    carrier.type = "sine";
    carrier.frequency.setValueAtTime(hz, t0);
    carrier.frequency.exponentialRampToValueAtTime(hz * 0.92, end);

    const mod = ctx.createOscillator();
    mod.type = "triangle";
    mod.frequency.setValueAtTime(hz * 2.41, t0);
    const modGain = ctx.createGain();
    modGain.gain.setValueAtTime(hz * (0.45 + intensity * 0.55), t0);
    modGain.gain.exponentialRampToValueAtTime(1.0, end);

    const bp = biquad(ctx, "bandpass", Math.min(3600, hz * 1.45), 1.6);
    const env = ctx.createGain();
    const peak = (0.020 + intensity * 0.022) * atten;
    const atkT = t0 + 0.004;
    env.gain.setValueAtTime(0.0, t0);
    env.gain.linearRampToValueAtTime(peak, atkT);
    env.gain.exponentialRampToValueAtTime(0.0001, end - 0.02);
    env.gain.linearRampToValueAtTime(0.0, end);

    const pan = ctx.createStereoPanner();
    pan.pan.value = clamp(panVal, -0.88, 0.88);
    const dSend = ctx.createGain();
    dSend.gain.value = 0.34;
    const rSend = ctx.createGain();
    rSend.gain.value = 0.46;
    const cSend = ctx.createGain();
    cSend.gain.value = 0.80;

    mod.connect(modGain);
    modGain.connect(carrier.frequency);
    carrier.connect(bp);
    bp.connect(env);
    env.connect(pan);
    pan.connect(this.master);
    pan.connect(cSend);
    cSend.connect(this.clarityBus);
    pan.connect(dSend);
    dSend.connect(this.delayIn);
    pan.connect(rSend);
    rSend.connect(this.reverbIn);

    const voice = {
      env,
      mainOsc: carrier,
      peakGain: peak,
      atkT,
      sustainT: atkT,
      releaseEndT: end - 0.02,
      sustainFrac: 1.0,
      end: stopT,
      t0,
      isCue: false,
      stolen: false,
      cleaned: false,
      cleanupTimer: null,
      nodes: [carrier, mod, modGain, bp, env, pan, dSend, rSend, cSend],
    };
    if (!this.registerVoice(voice, false, now)) {
      this.cleanupVoice(voice);
      return;
    }
    carrier.onended = () => this.cleanupVoice(voice);
    mod.start(t0);
    carrier.start(t0);
    mod.stop(stopT);
    carrier.stop(stopT);
  }

  // Strictly diatonic speciation chime (never introduces non-scale clashes against pedal)
  speciationChime(hue, pan = 0, rateScale = 1) {
    const ctx = this.ctx;
    if (!this.enabled || this.suspended || !ctx || ctx.state === "closed") return;
    const t = ctx.currentTime;
    const cooldown = 3.2 * Math.sqrt(Math.max(1, rateScale));
    if (t - this.lastSpeciationTime < cooldown) return;
    this.lastSpeciationTime = t;

    const scale = this.currentScale;
    const degree = Math.floor((((hue % 1) + 1) % 1) * scale.length);
    const baseMidi = 62 + this.getRootOffset();
    const chord = [
      scaleMidi(scale, baseMidi, degree),
      scaleMidi(scale, baseMidi, degree + 4),
      scaleMidi(scale, baseMidi, degree + 7),
    ];
    const atten = 1 / (1 + (Math.max(1, rateScale) - 1) * 0.12);
    chord.forEach((m, i) => {
      this.triggerNote(
        t + i * 0.065,
        m,
        (0.090 - i * 0.012) * atten,
        0.95,
        pan * 0.6 + (i - 1) * 0.25,
        PROFILES.bell,
        0.36,
        0.58,
        true
      );
    });
  }

  // Interactive gesture: randomized pentatonic water-droplet chime
  feedChime(pan = 0) {
    const ctx = this.ctx;
    if (!this.enabled || this.suspended || !ctx || ctx.state === "closed") return;
    const t = ctx.currentTime;
    const off = this.getRootOffset();
    const pent = this.currentScale === DORIAN_SCALE
      ? [0, 3, 5, 7, 10, 12]
      : [0, 2, 4, 7, 9, 12];
    const count = 2 + (Math.random() < 0.65 ? 1 : 0);
    let offsetT = 0;

    for (let i = 0; i < count; i++) {
      const interval = pent[Math.floor(Math.random() * pent.length)];
      const hz = midiToHz(clamp(62 + off + interval, 58, 86));
      const t0 = t + offsetT + NOTE_MIN_LEAD_SEC;
      offsetT += 0.048 + Math.random() * 0.045;
      const end = t0 + 0.36;
      const stopT = end + 0.05;

      const osc = ctx.createOscillator();
      osc.type = "sine";
      osc.frequency.setValueAtTime(hz * 0.90, t0);
      osc.frequency.exponentialRampToValueAtTime(hz * 1.14, t0 + 0.075);

      const ov = ctx.createOscillator();
      ov.type = "sine";
      ov.frequency.setValueAtTime(hz * 2.0, t0);
      const ovg = ctx.createGain();
      ovg.gain.value = 0.20;

      const env = ctx.createGain();
      const peak = 0.078 - i * 0.010;
      const atkT = t0 + 0.008;
      env.gain.setValueAtTime(0.0, t0);
      env.gain.linearRampToValueAtTime(peak, atkT);
      env.gain.exponentialRampToValueAtTime(0.0001, end - 0.02);
      env.gain.linearRampToValueAtTime(0.0, end);

      const panNode = ctx.createStereoPanner();
      panNode.pan.value = clamp(pan * 0.7 + (Math.random() * 2 - 1) * 0.24, -0.9, 0.9);
      const dSend = ctx.createGain();
      dSend.gain.value = 0.32;
      const rSend = ctx.createGain();
      rSend.gain.value = 0.48;
      const cSend = ctx.createGain();
      cSend.gain.value = 0.35;

      osc.connect(env);
      ov.connect(ovg);
      ovg.connect(env);
      env.connect(panNode);
      panNode.connect(this.master);
      panNode.connect(cSend);
      cSend.connect(this.clarityBus);
      panNode.connect(dSend);
      dSend.connect(this.delayIn);
      panNode.connect(rSend);
      rSend.connect(this.reverbIn);

      const voice = {
        env,
        mainOsc: osc,
        peakGain: peak,
        atkT,
        sustainT: atkT,
        releaseEndT: end - 0.02,
        sustainFrac: 1.0,
        end: stopT,
        t0,
        isCue: true,
        stolen: false,
        cleaned: false,
        cleanupTimer: null,
        nodes: [osc, ov, ovg, env, panNode, dSend, rSend, cSend],
      };
      if (!this.registerVoice(voice, true, t)) {
        this.cleanupVoice(voice);
        break;
      }
      osc.onended = () => this.cleanupVoice(voice);
      osc.start(t0);
      ov.start(t0);
      osc.stop(stopT);
      ov.stop(stopT);
    }
  }

  bloomChime(pan = 0) {
    const ctx = this.ctx;
    if (!this.enabled || this.suspended || !ctx || ctx.state === "closed") return;
    const t = ctx.currentTime;
    const off = this.getRootOffset();
    const third = this.currentScale === DORIAN_SCALE ? 65 : 66;
    [50, 57, 62, third, 69].forEach((m, i) => {
      this.triggerNote(t + i * 0.05, m + off, 0.082, 0.95, pan * 0.5 + (i - 2) * 0.16, PROFILES.bell, 0.34, 0.56, true);
    });
  }

  ancestorChime() {
    const ctx = this.ctx;
    if (!this.enabled || this.suspended || !ctx || ctx.state === "closed") return;
    const t = ctx.currentTime;
    const off = this.getRootOffset();
    [38, 50, 57, 62].forEach((m, i) => {
      this.triggerNote(t + i * 0.075, m + off, 0.105, 1.35, (i - 1.5) * 0.28, PROFILES.tri, 0.28, 0.58, true);
    });
  }

  // Rising bandpass sweep + shimmering chord swell (distinct from bloomChime arpeggio)
  burstChime() {
    const ctx = this.ctx;
    if (!this.enabled || this.suspended || !ctx || ctx.state === "closed") return;
    const t = ctx.currentTime;
    const t0 = t + NOTE_MIN_LEAD_SEC;
    const off = this.getRootOffset();

    // Filtered noise rising bandpass sweep
    const sweepEnd = t0 + 1.05;
    const stopT = sweepEnd + 0.08;
    const src = ctx.createBufferSource();
    src.buffer = this.brownBuf;
    const bp = biquad(ctx, "bandpass", 280, 1.85);
    bp.frequency.setValueAtTime(280, t0);
    bp.frequency.exponentialRampToValueAtTime(2600, t0 + 0.90);

    const env = ctx.createGain();
    const peak = 0.095;
    const atkT = t0 + 0.34;
    env.gain.setValueAtTime(0.0, t0);
    env.gain.linearRampToValueAtTime(peak, atkT);
    env.gain.exponentialRampToValueAtTime(0.0001, sweepEnd);
    env.gain.linearRampToValueAtTime(0.0, sweepEnd + 0.02);

    const pan = ctx.createStereoPanner();
    pan.pan.value = 0.0;
    const dSend = ctx.createGain();
    dSend.gain.value = 0.36;
    const rSend = ctx.createGain();
    rSend.gain.value = 0.60;
    const cSend = ctx.createGain();
    cSend.gain.value = 0.28;

    src.connect(bp);
    bp.connect(env);
    env.connect(pan);
    pan.connect(this.master);
    pan.connect(cSend);
    cSend.connect(this.clarityBus);
    pan.connect(dSend);
    dSend.connect(this.delayIn);
    pan.connect(rSend);
    rSend.connect(this.reverbIn);

    const sweepVoice = {
      env,
      mainOsc: src,
      peakGain: peak,
      atkT,
      sustainT: atkT,
      releaseEndT: sweepEnd,
      sustainFrac: 1.0,
      end: stopT,
      t0,
      isCue: true,
      stolen: false,
      cleaned: false,
      cleanupTimer: null,
      nodes: [src, bp, env, pan, dSend, rSend, cSend],
    };
    if (this.registerVoice(sweepVoice, true, t)) {
      src.onended = () => this.cleanupVoice(sweepVoice);
      src.start(t0, Math.random() * 1.5);
      src.stop(stopT);
    } else {
      this.cleanupVoice(sweepVoice);
    }

    // Soft shimmering open fifth + octave swell
    [50, 57, 62, 69].forEach((m, i) => {
      this.triggerNote(
        t + 0.14 + i * 0.03,
        m + off,
        0.056,
        1.05,
        (i - 1.5) * 0.32,
        PROFILES.bell,
        0.38,
        0.62,
        true,
        0.22
      );
    });
  }

  shockCue(kind) {
    const ctx = this.ctx;
    if (!this.enabled || this.suspended || !ctx || ctx.state === "closed") return;
    const t = ctx.currentTime;
    const off = this.getRootOffset();
    if (kind === 0) {
      // Solar dimming: deep cooling fifth + brief masterLp/padLp cooling dip
      this.solarDipUntil = t + SOLAR_DIP_SEC;
      smoothSetTarget(this.masterLp.frequency, Math.max(850, this.lastMasterCut * 0.56), t, 0.22);
      smoothSetTarget(this.padLp.frequency, Math.max(160, this.lastPadCut * 0.62), t, 0.22);
      this.triggerNote(t, 38 + off, 0.125, 1.6, -0.25, PROFILES.saw, 0.18, 0.55, true);
      this.triggerNote(t + 0.09, 45 + off, 0.095, 1.4, 0.25, PROFILES.tri, 0.22, 0.55, true);
    } else if (kind === 1) {
      this.ancestorChime();
    } else if (kind === 2) {
      // Mutagen: scale-aware quartal/suspended [0, 5, 7, 14] transposed to active root
      // (briefly ducks sunlit #4 whisper so P4 never rubs against #4 in Lydian).
      this.sharp4SuppressUntil = Math.max(this.sharp4SuppressUntil, t + 3.0);
      smoothSetTarget(this.sharp4Gain.gain, 0.0, t, 0.18);
      const base = 62 + off;
      [0, 5, 7, 14].forEach((interval, i) => {
        this.triggerNote(
          t + i * 0.055,
          base + interval,
          0.082,
          0.95,
          (i - 1.5) * 0.32,
          PROFILES.bell,
          0.42,
          0.58,
          true
        );
      });
    } else {
      this.bloomChime(0);
    }
  }

  // Downward sub-drop sweep + closing LP thud for population cull
  cullPulse() {
    const ctx = this.ctx;
    if (!this.enabled || this.suspended || !ctx || ctx.state === "closed") return;
    const t = ctx.currentTime;
    const t0 = t + NOTE_MIN_LEAD_SEC;
    const off = this.getRootOffset();
    const startHz = midiToHz(50 + off);
    const endHz = midiToHz(26 + off);
    const end = t0 + 0.72;
    const stopT = end + 0.08;

    const sub = ctx.createOscillator();
    sub.type = "sine";
    sub.frequency.setValueAtTime(startHz, t0);
    sub.frequency.exponentialRampToValueAtTime(endHz, t0 + 0.55);

    const body = ctx.createOscillator();
    body.type = "triangle";
    body.frequency.setValueAtTime(startHz, t0);
    body.frequency.exponentialRampToValueAtTime(endHz, t0 + 0.55);
    const bodyGain = ctx.createGain();
    bodyGain.gain.value = 0.42;

    const thud = ctx.createBufferSource();
    thud.buffer = this.brownBuf;
    const thudGain = ctx.createGain();
    thudGain.gain.setValueAtTime(0.55, t0);
    thudGain.gain.exponentialRampToValueAtTime(0.0001, t0 + 0.24);
    thudGain.gain.linearRampToValueAtTime(0.0, t0 + 0.26);

    const lp = biquad(ctx, "lowpass", 920, 1.4);
    lp.frequency.setValueAtTime(920, t0);
    lp.frequency.exponentialRampToValueAtTime(95, t0 + 0.52);

    const env = ctx.createGain();
    const peak = 0.165;
    const atkT = t0 + 0.012;
    env.gain.setValueAtTime(0.0, t0);
    env.gain.linearRampToValueAtTime(peak, atkT);
    env.gain.exponentialRampToValueAtTime(0.0001, end);
    env.gain.linearRampToValueAtTime(0.0, end + 0.02);

    const pan = ctx.createStereoPanner();
    pan.pan.value = 0.0;
    const rSend = ctx.createGain();
    rSend.gain.value = 0.38;

    sub.connect(lp);
    body.connect(bodyGain);
    bodyGain.connect(lp);
    thud.connect(thudGain);
    thudGain.connect(lp);
    lp.connect(env);
    env.connect(pan);
    pan.connect(this.master);
    pan.connect(rSend);
    rSend.connect(this.reverbIn);

    const voice = {
      env,
      mainOsc: sub,
      peakGain: peak,
      atkT,
      sustainT: atkT,
      releaseEndT: end,
      sustainFrac: 1.0,
      end: stopT,
      t0,
      isCue: true,
      stolen: false,
      cleaned: false,
      cleanupTimer: null,
      nodes: [sub, body, bodyGain, thud, thudGain, lp, env, pan, rSend],
    };
    if (!this.registerVoice(voice, true, t)) {
      this.cleanupVoice(voice);
      return;
    }
    sub.onended = () => this.cleanupVoice(voice);
    sub.start(t0);
    body.start(t0);
    thud.start(t0, 0.25);
    sub.stop(stopT);
    body.stop(stopT);
    thud.stop(stopT);
  }

  pruneVoices(now) {
    for (let i = this.activeVoices.length - 1; i >= 0; i--) {
      const v = this.activeVoices[i];
      if (v.end <= now) {
        this.cleanupVoice(v);
      }
    }
    for (let i = this.drainingVoices.length - 1; i >= 0; i--) {
      const v = this.drainingVoices[i];
      if (v.end <= now) {
        this.cleanupVoice(v);
      }
    }
  }
}
