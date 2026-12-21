// Evo v2 Generative Aquatic Soundscape — built directly on the synthesis craft
// of geno-2 & cymion (zero sample files, 100% Web Audio synthesis):
//   - Master chain: fixed pre-FX bus → 34 Hz HP → 680 Hz (-3.2 dB) warmth
//     mid-carve → breathing dynamic LP (1850–4000 Hz, 0.10 Hz breath LFO) →
//     parallel tanh(2.1x) tape saturator (16% wet / 84% dry) → glue comp
//     (-18 dB, 2.8:1) → soft-knee limiter (-2.5 dB, knee 6 dB, 20:1) →
//     soft ceiling shaper (0.985 peak safety) → post-limiter user outputGain.
//   - Space buses:
//       1. 24 ms pre-delayed, 12-tap decorrelated early-reflection (2.7–4.7 ms
//          balanced L/R jitter, 0.34 amp), 6.0 s -60 dB darkening stereo hall
//          convolver (0.6 s cosine tail fade, 3.4 kHz post-LP)
//       2. Asymmetric stereo ping-pong dub delay (0.535 s L / 0.357 s R,
//          160 Hz HP, 1950/1650 Hz tone LPs, cross-coupled feedback panned ±0.70)
//   - Evolutionary orchestration: the musical ensemble evolves with living body
//     plans, ecological depth, solar irradiance, and mutagen pulses — dual-voiced
//     D/G/A Lydian↔Dorian harmony (zero quarter-tone pitch bending), optional
//     sunlit #4 shimmer whisper, organ-weighted voices, micro-cues for division,
//     lysis, and armor deflection, natural phrase rests, and a subtle inspected
//     organism pulse.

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

// Lydian (sunlit, photosynthetic, thriving) ↔ Dorian (deep, predatory, tense)
const LYDIAN_SCALE = [0, 2, 4, 6, 7, 9, 11];
const DORIAN_SCALE = [0, 2, 3, 5, 7, 9, 10];
// Pad intervals relative to rootMidi (D2 = 38): voices 3 (3rd) and 5 (7th) are dual-voiced
const PAD_INTERVALS_LYDIAN = [0, 7, 12, 16, 19, 23]; // root, 5th, root+8, M3, 5th+8, M7
const PAD_INTERVALS_DORIAN = [0, 7, 12, 15, 19, 22]; // root, 5th, root+8, m3, 5th+8, m7
const PAD_SHARP4_INTERVAL = 30; // #4 two octaves + tritone above root (G#4 over D2)
const PAD_PAN = [-0.66, -0.38, -0.12, 0.12, 0.38, 0.66];
const BASE_ROOT_MIDI = 38; // D2

// Slow macro-harmonic root drift cycle over minutes (prevents tonal fatigue while keeping pedal coherent)
const ROOT_CENTERS = [
  { offset: 0, subMidi: 26 }, // D1 (36.7 Hz), pad D2..C#4
  { offset: 5, subMidi: 31 }, // G1 (49.0 Hz), pad G2..F#4
  { offset: 0, subMidi: 26 }, // D1
  { offset: 7, subMidi: 33 }, // A1 (55.0 Hz), pad A2..G#4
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

function makeTanhCurve(drive = 2.1, len = 2048) {
  const curve = new Float32Array(len);
  const norm = Math.tanh(drive);
  for (let i = 0; i < len; i++) {
    const x = -1 + (2 * i) / (len - 1);
    curve[i] = Math.tanh(drive * x) / norm;
  }
  return curve;
}

// Transparent soft ceiling safety curve: unity up to 0.85, smooth tanh knee into ~0.985
function makeCeilingCurve(len = 2048) {
  const curve = new Float32Array(len);
  const knee = 0.85;
  const headroom = 0.135; // 0.85 + 0.135 = 0.985 asymptotic ceiling
  for (let i = 0; i < len; i++) {
    const x = -1 + (2 * i) / (len - 1);
    const a = Math.abs(x);
    if (a <= knee) {
      curve[i] = x;
    } else {
      const over = (a - knee) / (1 - knee);
      curve[i] = Math.sign(x) * (knee + headroom * Math.tanh(over * 1.15));
    }
  }
  return curve;
}

// Wet-only Chebyshev T2 octave shimmer (2x^2 - 1 shifted +1 so silent input x=0 emits 0,
// followed by a 500 Hz HPF to clear squaring DC & low intermodulation mud)
function makeChebyshevOctave(ctx) {
  const shaper = ctx.createWaveShaper();
  const len = 1024;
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

    this.cameraX = 0;
    this.halfWorld = 400;
    this.zoom = 1.2;

    this.nextNoteTime = ctx.currentTime + 0.3;
    this.degreeWalk = 2;
    this.noteStep = 0;
    this.phraseNotesLeft = 5;
    this.rootIndex = 0;
    this.nextRootShiftTime = ctx.currentTime + 110;
    this.currentScale = LYDIAN_SCALE;

    this.activeVoices = [];
    this.drainingVoices = [];
    this.lastSpeciationTime = -10;
    this.lastBiteCueTime = -10;
    this.lastDivisionCueTime = -10;
    this.lastLysisCueTime = -10;
    this.lastDeflectCueTime = -10;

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
      depth: 0.35,
      solar: 0.85,
      mutagen: 0.0,
      zoom: 0.5,
      paused: false,
      rateScale: 1,
    };

    // Recover gracefully from iOS/Safari "interrupted" AudioContext state
    ctx.onstatechange = () => {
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
    this.masterLp = biquad(ctx, "lowpass", 3400, 0.55);

    // Parallel warm tanh saturation (16% wet / 84% dry), post-LP so highs stay silky
    const satPre = ctx.createGain();
    satPre.gain.value = 0.62;
    const satShaper = ctx.createWaveShaper();
    satShaper.curve = makeTanhCurve(2.1, 2048);
    satShaper.oversample = "4x";
    const satWet = ctx.createGain();
    satWet.gain.value = 0.16;
    const satDry = ctx.createGain();
    satDry.gain.value = 0.84;
    const satSum = ctx.createGain();

    const comp = ctx.createDynamicsCompressor();
    comp.threshold.value = -18;
    comp.knee.value = 18;
    comp.ratio.value = 2.8;
    comp.attack.value = 0.005;
    comp.release.value = 0.26;

    const compMakeup = ctx.createGain();
    compMakeup.gain.value = 1.22;

    // Clean soft-knee limiter + oversampled ceiling shaper
    const limiter = ctx.createDynamicsCompressor();
    limiter.threshold.value = -2.5;
    limiter.knee.value = 6.0;
    limiter.ratio.value = 20.0;
    limiter.attack.value = 0.002;
    limiter.release.value = 0.10;

    const ceiling = ctx.createWaveShaper();
    ceiling.curve = makeCeilingCurve(2048);
    ceiling.oversample = "2x";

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
    this.reverbWet = ctx.createGain();
    this.reverbWet.gain.value = 0.34;

    this.reverbIn.connect(preDelay);
    preDelay.connect(convolver);
    convolver.connect(reverbLp);
    reverbLp.connect(this.reverbWet);
    this.reverbWet.connect(this.master);

    // --- Space Bus 2: Asymmetric stereo ping-pong dub delay (geno-2) -------
    this.delayIn = ctx.createGain();
    const delayHp = biquad(ctx, "highpass", 160, 0.70);
    const delayL = ctx.createDelay(2.0);
    delayL.delayTime.value = 0.535; // dotted eighth @ 84 BPM
    const delayR = ctx.createDelay(2.0);
    delayR.delayTime.value = 0.357; // eighth @ 84 BPM
    const toneL = biquad(ctx, "lowpass", 1950, 0.65);
    const toneR = biquad(ctx, "lowpass", 1650, 0.65);
    const fbLR = ctx.createGain();
    fbLR.gain.value = 0.38;
    const fbRL = ctx.createGain();
    fbRL.gain.value = 0.38;
    const panL = ctx.createStereoPanner();
    panL.pan.value = -0.70;
    const panR = ctx.createStereoPanner();
    panR.pan.value = 0.70;
    this.delayWet = ctx.createGain();
    this.delayWet.gain.value = 0.22;

    this.delayIn.connect(delayHp);
    delayHp.connect(delayL);
    delayL.connect(toneL);
    toneL.connect(fbLR);
    fbLR.connect(delayR);
    delayR.connect(toneR);
    toneR.connect(fbRL);
    fbRL.connect(delayL);
    toneL.connect(panL);
    toneR.connect(panR);
    panL.connect(this.delayWet);
    panR.connect(this.delayWet);
    this.delayWet.connect(this.master);
    this.delayWet.connect(this.reverbIn);

    // --- Layer 1: Living 6-voice dual-modal lineage pad (no quarter-tone bending) ---
    this.padBus = ctx.createGain();
    this.padBus.gain.value = 0.68;
    this.padLp = biquad(ctx, "lowpass", 440, 0.85);
    const padMidDip = biquad(ctx, "peaking", 760, 0.75, -5.5);
    const padRevSend = ctx.createGain();
    padRevSend.gain.value = 0.42;

    this.padBus.connect(this.padLp);
    this.padLp.connect(padMidDip);
    padMidDip.connect(this.master);
    padMidDip.connect(padRevSend);
    padRevSend.connect(this.reverbIn);

    this.padVoices = [];
    this.padDriftDepths = [];
    for (let i = 0; i < 6; i++) {
      const pan = ctx.createStereoPanner();
      pan.pan.value = PAD_PAN[i];
      pan.connect(this.padBus);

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

    // Subtle sunlit Lydian #4 whisper oscillator (G#4 over D2)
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

    // --- Layer 2: Wet-only Chebyshev T2 shimmer (post-padMidDip, 500 Hz HPF) ---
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

    // --- Layer 3: Mono deep-water sub-bass foundation (D1 = 36.7 Hz) -------
    this.subOsc = ctx.createOscillator();
    this.subOsc.type = "sine";
    this.subOsc.frequency.value = midiToHz(ROOT_CENTERS[0].subMidi);
    const subLp = biquad(ctx, "lowpass", 110, 0.55);
    this.subGain = ctx.createGain();
    this.subGain.gain.value = 0.0;
    this.subOsc.connect(subLp);
    subLp.connect(this.subGain);
    this.subGain.connect(this.master);
    this.subOsc.start();

    // --- Layer 4: Dark brown-weighted stereo aquatic air bed + benthic rumble ---
    const brownBuf = makeBrownAirBuffer(ctx, 4.0);
    const airSrc = ctx.createBufferSource();
    airSrc.buffer = brownBuf;
    airSrc.loop = true;
    const airLp = biquad(ctx, "lowpass", 300, 0.50);
    this.airGain = ctx.createGain();
    this.airGain.gain.value = 0.0;
    airSrc.connect(airLp);
    airLp.connect(this.airGain);
    this.airGain.connect(this.master);
    airSrc.start();

    // Hydrothermal vent / benthic deep rumble scaled by avg_depth
    const benthicSrc = ctx.createBufferSource();
    benthicSrc.buffer = brownBuf;
    benthicSrc.loop = true;
    benthicSrc.playbackRate.value = 0.58;
    this.benthicLp = biquad(ctx, "lowpass", 105, 0.72);
    this.benthicGain = ctx.createGain();
    this.benthicGain.gain.value = 0.0;
    benthicSrc.connect(this.benthicLp);
    this.benthicLp.connect(this.benthicGain);
    this.benthicGain.connect(this.master);
    benthicSrc.start();

    // --- Layer 5: Subtle inspected-organism harmonic breath (geno-2 inspired) ---
    this.inspectedOsc = ctx.createOscillator();
    this.inspectedOsc.type = "sine";
    this.inspectedOsc.frequency.value = midiToHz(62);
    this.inspectedHarm = ctx.createOscillator();
    this.inspectedHarm.type = "triangle";
    this.inspectedHarm.frequency.value = midiToHz(74);
    const inspectedHarmGain = ctx.createGain();
    inspectedHarmGain.gain.value = 0.16;
    this.inspectedVibLfo = ctx.createOscillator();
    this.inspectedVibLfo.type = "sine";
    this.inspectedVibLfo.frequency.value = 1.6;
    this.inspectedVibDepth = ctx.createGain();
    this.inspectedVibDepth.gain.value = 3.2;
    this.inspectedFilter = biquad(ctx, "lowpass", 920, 1.35);
    this.inspectedGain = ctx.createGain();
    this.inspectedGain.gain.value = 0.0;
    this.inspectedPan = ctx.createStereoPanner();
    this.inspectedPan.pan.value = 0.0;
    const inspectedDelSend = ctx.createGain();
    inspectedDelSend.gain.value = 0.22;
    const inspectedRevSend = ctx.createGain();
    inspectedRevSend.gain.value = 0.38;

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
  }

  getRootOffset() {
    return ROOT_CENTERS[this.rootIndex].offset;
  }

  worldToPan(wx) {
    const visibleHalfSpan = Math.max(40, this.halfWorld / Math.max(0.25, this.zoom));
    return clamp((wx - this.cameraX) / visibleHalfSpan, -0.9, 0.9);
  }

  async setEnabled(on) {
    this.enabled = !!on;
    const ctx = this.ctx;
    if (this.enabled && !this.suspended && ctx.state !== "running") {
      try {
        await ctx.resume();
      } catch {}
    }
    const t = ctx.currentTime;
    const target = this.enabled && !this.suspended ? this.volume : 0.0;
    smoothSetTarget(this.outputGain.gain, target, t, this.enabled ? 0.35 : 0.16);
    if (this.enabled) {
      this.nextNoteTime = Math.max(t + 0.22, this.nextNoteTime);
    } else {
      smoothSetTarget(this.inspectedGain.gain, 0.0, t, 0.10);
      this.pruneVoices(t);
    }
  }

  setVolume(level) {
    this.volume = clamp01(level);
    if (this.enabled && !this.suspended) {
      const t = this.ctx.currentTime;
      smoothSetTarget(this.outputGain.gain, this.volume, t, 0.08);
    }
  }

  async setSuspended(suspended) {
    const wantSuspend = !!suspended;
    if (this.suspended === wantSuspend) return;
    this.suspended = wantSuspend;
    const seq = ++this.suspendSeq;
    const ctx = this.ctx;
    const t = ctx.currentTime;

    if (wantSuspend) {
      smoothSetTarget(this.outputGain.gain, 0.0, t, 0.06);
      smoothSetTarget(this.inspectedGain.gain, 0.0, t, 0.06);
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
      const rt = ctx.currentTime;
      this.nextNoteTime = rt + 0.18;
      this.pruneVoices(rt);
      smoothSetTarget(this.outputGain.gain, this.volume, rt, 0.22);
    }
  }

  reset() {
    const t = this.ctx.currentTime;
    this.degreeWalk = 2;
    this.noteStep = 0;
    this.phraseNotesLeft = 5;
    this.rootIndex = 0;
    this.nextRootShiftTime = t + 110;
    this.currentScale = LYDIAN_SCALE;
    this.nextNoteTime = t + 0.35;

    this.lastSpeciationTime = -10;
    this.lastBiteCueTime = -10;
    this.lastDivisionCueTime = -10;
    this.lastLysisCueTime = -10;
    this.lastDeflectCueTime = -10;

    // Fade out any ringing voices cleanly without cutting or leaking nodes
    const snapshot = this.activeVoices.slice();
    for (let i = 0; i < snapshot.length; i++) {
      this.stealVoice(snapshot[i], t);
    }
    this.pruneVoices(t);
    smoothSetTarget(this.inspectedGain.gain, 0.0, t, 0.12);
    this.applyRootFrequencies(t, 1.2);
  }

  applyRootFrequencies(now, tau = 2.6) {
    const rc = ROOT_CENTERS[this.rootIndex];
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
   * Subtle quiet harmonic breath following the currently inspected organism's live CTRNN activity.
   */
  setInspectedPulse(active, { activity = 0, pan = 0, hue = 0 } = {}) {
    const t = this.ctx.currentTime;
    if (!active || !this.enabled || this.suspended) {
      smoothSetTarget(this.inspectedGain.gain, 0.0, t, 0.12);
      return;
    }
    const act = clamp01(activity);
    const scale = this.currentScale;
    const deg = Math.floor((((hue % 1) + 1) % 1) * scale.length);
    const midi = scaleMidi(scale, 62 + this.getRootOffset(), deg);
    const hz = midiToHz(clamp(midi, 50, 81));
    const calm = this.lastFeatures.paused ? 0.40 : 1.0;

    smoothSetTarget(this.inspectedOsc.frequency, hz, t, 0.16);
    smoothSetTarget(this.inspectedHarm.frequency, hz * 2.0, t, 0.16);
    smoothSetTarget(this.inspectedVibLfo.frequency, 0.65 + act * 3.6, t, 0.22);
    smoothSetTarget(this.inspectedVibDepth.gain, 1.8 + act * 4.5, t, 0.22);
    smoothSetTarget(this.inspectedFilter.frequency, 620 + act * 1150, t, 0.18);
    smoothSetTarget(this.inspectedPan.pan, clamp(pan, -0.9, 0.9), t, 0.14);
    smoothSetTarget(this.inspectedGain.gain, calm * (0.008 + act * 0.026), t, 0.18);
  }

  /**
   * Update acoustic parameters from Rust's evolutionary telemetry vector
   * (26 floats preferred; backward-compatible with legacy 20-float vectors).
   */
  update(features, { zoom = 1.2, paused = false, rateScale = 1, cameraX = 0, halfWorld = 400 } = {}) {
    const now = this.ctx.currentTime;
    // Prune active & draining voices consistently even while paused, disabled, or empty
    this.pruneVoices(now);

    if (!features || features.length < 20) return;

    this.cameraX = Number.isFinite(cameraX) ? cameraX : 0;
    this.halfWorld = Number.isFinite(halfWorld) && halfWorld > 1 ? halfWorld : 400;
    this.zoom = Number.isFinite(zoom) ? Math.max(0.25, zoom) : 1.2;
    const effRate = Number.isFinite(rateScale) ? Math.max(1, rateScale) : 1;

    const zoomNorm = clamp((Math.log2(this.zoom) + 2) / 5, 0, 1);
    const hasExt = features.length >= 26;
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
      zoom: zoomNorm,
      paused,
      rateScale: effRate,
    };
    this.lastFeatures = f;

    // Harmonic gravity: sunlit photosynthetic life leans luminous Lydian;
    // jawed predators & bites crossfade smoothly toward contemplative Dorian.
    const dorianWeight = clamp(f.jaw * 1.15 + f.bites * 0.65 - f.photo * 0.35 - (f.solar - 0.5) * 0.18, 0, 1);
    this.currentScale = dorianWeight > 0.52 ? DORIAN_SCALE : LYDIAN_SCALE;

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

    // Equal-power dual-voicing crossfade factors (zero quarter-tone limbo)
    const angle = dorianWeight * (Math.PI * 0.5);
    const lydianMix = Math.cos(angle);
    const dorianMix = Math.sin(angle);

    // 1. Update 6 lineage pad voices + subtle drift restlessness under mutagen_level
    const driftCents = 3.8 + f.mutagen * 11.0;
    for (let i = 0; i < this.padDriftDepths.length; i++) {
      this.padDriftDepths[i].gain.setTargetAtTime(driftCents, t, 0.7);
    }
    for (let i = 0; i < 6; i++) {
      const pv = this.padVoices[i];
      const share = Math.max(0.05, f.bins[i]);
      const level = alive * calm * (0.042 + share * 0.175 + f.photo * 0.045) * (i < 2 ? 0.90 : 0.72);
      pv.gain.gain.setTargetAtTime(level, t, 0.9);
      if (pv.dual) {
        pv.gainL.gain.setTargetAtTime(lydianMix, t, 0.65);
        pv.gainD.gain.setTargetAtTime(dorianMix, t, 0.65);
      }
    }

    // Optional sunlit Lydian #4 whisper (G# over D)
    const sharp4Level = alive * calm * lydianMix * f.photo * f.solar * 0.028 * (0.45 + f.diversity * 0.55);
    this.sharp4Gain.gain.setTargetAtTime(sharp4Level, t, 1.3);

    // Pad & master brightness respond to multicellular complexity, sunlight, depth & zoom
    const depthDark = 1 - f.depth * 0.24;
    const solarScale = 0.58 + f.solar * 0.42;
    const padCut = (230 + f.photo * 220 + f.complexity * 230 + f.zoom * 150 + f.solar * 140) * depthDark;
    this.padLp.frequency.setTargetAtTime(clamp(padCut, 180, 1200), t, 0.8);

    const masterCut = (1750 + f.complexity * 980 + f.eye * 600 + f.zoom * 420) * solarScale * (1 - f.depth * 0.14);
    this.masterLp.frequency.setTargetAtTime(clamp(masterCut, 1200, 4000), t, 0.6);

    // 2. Chebyshev T2 octave shimmer blooms with sunlight, photosynthesis & complexity
    const shimmer = alive * calm * (0.012 + f.photo * 0.040 + f.complexity * 0.036 + f.mutagen * 0.025)
      * (0.35 + f.solar * 0.65)
      * (1 - dorianWeight * 0.48);
    this.shimmerGain.gain.setTargetAtTime(shimmer, t, 1.1);
    this.shimmerBp.frequency.setTargetAtTime(1680 + f.solar * 220 + f.mutagen * 420, t, 0.9);

    // Space depth adapts gently to habitat depth & mutagen restlessness
    this.reverbWet.gain.setTargetAtTime(0.32 + f.depth * 0.09, t, 1.0);
    this.delayWet.gain.setTargetAtTime(0.20 + f.mutagen * 0.09, t, 0.8);

    // 3. Deep sub foundation, aquatic air & depth-scaled hydrothermal benthic rumble
    this.subGain.gain.setTargetAtTime(alive * calm * (0.13 + f.jaw * 0.055 + f.depth * 0.035), t, 0.9);
    this.airGain.gain.setTargetAtTime(calm * (0.028 + f.activity * 0.022) * (1 - f.depth * 0.25), t, 0.8);
    this.benthicLp.frequency.setTargetAtTime(86 + f.depth * 48, t, 1.2);
    this.benthicGain.gain.setTargetAtTime(calm * (0.004 + f.depth * f.depth * 0.068), t, 1.2);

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
    }

    // 5. Look-ahead melodic scheduler with stale-clock clamp, phrase rests & root drift
    if (!paused && alive > 0.1) {
      if (this.nextNoteTime < t) {
        this.nextNoteTime = t + 0.02;
      }
      const horizon = t + LOOKAHEAD_SEC;
      let guard = 0;
      while (this.nextNoteTime < horizon && guard++ < 5) {
        // Occasionally breathe quietly inside or at the end of a phrase (15–25% rests)
        if (this.phraseNotesLeft <= 0) {
          this.phraseNotesLeft = 4 + Math.floor(Math.random() * 4);
          // Only drift macro root center during a natural quiet phrase boundary
          if (this.nextNoteTime >= this.nextRootShiftTime) {
            this.rootIndex = (this.rootIndex + 1) % ROOT_CENTERS.length;
            this.nextRootShiftTime = this.nextNoteTime + 95 + Math.random() * 45;
            this.applyRootFrequencies(this.nextNoteTime, 3.0);
          }
          const restSec = 1.15 + Math.random() * 1.15 + (1 - f.activity) * 0.45;
          this.nextNoteTime += restSec;
          continue;
        }

        if (Math.random() > 0.12) {
          this.scheduleEvolutionNote(this.nextNoteTime, f, dorianWeight, effRate);
        }
        this.phraseNotesLeft--;

        // Primitive Gen 0 is spacious (~2.4 s); complex sighted reefs weave (~0.45–1.1 s),
        // gently relaxed during high-rate bursts so 4×/+25 Gen stays lush.
        const baseStep = 1.95 - f.complexity * 0.85 - f.neural * 0.45 - f.activity * 0.28;
        const burstRelax = 1 + Math.min(0.45, (effRate - 1) * 0.14);
        const stepSec = Math.max(0.40, baseStep) * burstRelax * (0.72 + Math.random() * 0.58);
        this.nextNoteTime += stepSec;
      }
    } else if (this.nextNoteTime < t) {
      this.nextNoteTime = t + 0.02;
    }
  }

  scheduleEvolutionNote(time, f, dorianWeight, rateScale = 1) {
    const scale = dorianWeight > 0.52 ? DORIAN_SCALE : LYDIAN_SCALE;

    // Gentle mean-reverting contour walk (wider leaps under mutagen restlessness)
    const leapChance = 0.26 + f.mutagen * 0.22;
    let stepDelta = Math.random() < leapChance
      ? (Math.random() < 0.5 ? 2 : -2)
      : (Math.random() < 0.5 ? 1 : -1);
    if (f.mutagen > 0.35 && Math.random() < f.mutagen * 0.25) {
      stepDelta = Math.random() < 0.5 ? 3 : -3;
    }
    const centerPull = this.degreeWalk > 6 ? -1 : this.degreeWalk < 0 ? 1 : 0;
    this.degreeWalk = clamp(this.degreeWalk + stepDelta + (Math.random() < 0.35 ? centerPull : 0), -2, 8);
    this.noteStep++;

    // Normalized organ timbre weights so no organ shadows another
    const wSaw = f.jaw > 0.05 ? f.jaw * 1.15 + f.bites * 0.35 : 0.0;
    const wTri = 0.14 + f.flagellum * 0.95 + f.neural * 0.25;
    const wBell = 0.22 + f.eye * 1.35 + f.photo * 0.55 + f.armor * 0.25;
    const wSum = wSaw + wTri + wBell;
    const r = Math.random() * wSum;

    let profile = PROFILES.bell;
    let baseMidi = 62;
    let delaySend = 0.34;
    let revSend = 0.48;

    if (r < wSaw) {
      profile = PROFILES.saw;
      baseMidi = 50; // D3 deeper predator register
      delaySend = 0.16;
      revSend = 0.34;
    } else if (r < wSaw + wTri) {
      profile = PROFILES.tri;
      baseMidi = 62;
      delaySend = 0.32;
      revSend = 0.38;
    } else {
      profile = PROFILES.bell;
      baseMidi = f.eye > 0.08 ? 74 : 62; // Eyes unlock shimmering upper bell harmonics
      delaySend = 0.34;
      revSend = 0.48;
    }

    // Soft octave-fold instead of pegging flat at MIDI 86
    let midi = scaleMidi(scale, baseMidi + this.getRootOffset(), this.degreeWalk);
    while (midi > 81) midi -= 12;
    while (midi < 40) midi += 12;

    const burstAtten = 1 / (1 + (Math.max(1, rateScale) - 1) * 0.12);
    const vel = (0.062 + f.complexity * 0.052 + f.neural * 0.036)
      * (0.75 + Math.random() * 0.35)
      * burstAtten;
    const dur = 0.65 + (1 - f.activity) * 0.95;
    const pan = (Math.random() * 2 - 1) * 0.62;

    this.triggerNote(time, midi, vel, dur, pan, profile, delaySend, revSend, false);
  }

  registerVoice(voice, isCue, now) {
    const cap = isCue ? MAX_POLYPHONY : MAX_POLYPHONY - RESERVED_CUE_SLOTS;
    if (this.activeVoices.length >= cap) {
      // Prefer stealing the oldest non-cue voice so cues and fresh notes remain intact
      let victimIdx = -1;
      for (let i = 0; i < this.activeVoices.length; i++) {
        if (!this.activeVoices[i].isCue) {
          victimIdx = i;
          break;
        }
      }
      if (victimIdx === -1 && isCue) victimIdx = 0;
      if (victimIdx === -1) return false;
      this.stealVoice(this.activeVoices[victimIdx], now);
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
        g.cancelScheduledValues(now);
        g.setValueAtTime(Math.max(0, g.value), now);
      }
      g.linearRampToValueAtTime(0.0, now + VOICE_STEAL_FADE_SEC);
    } catch {}
  }

  cleanupVoice(voice) {
    if (!voice || voice.cleaned) return;
    voice.cleaned = true;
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
    isCue = false
  ) {
    const ctx = this.ctx;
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

    const voice = {
      env,
      end: stopT,
      t0,
      isCue,
      stolen: false,
      cleaned: false,
      nodes: [o1, o2, o2g, ov, ovg, filter, env, pan, dSend, rSend],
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

  // Soft delicate bubble/pluck for cell division telemetry [20]
  triggerDivisionPluck(time, intensity, panVal, atten = 1) {
    const ctx = this.ctx;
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
    const peak = (0.020 + intensity * 0.024) * atten;
    env.gain.setValueAtTime(0.0, t0);
    env.gain.linearRampToValueAtTime(peak, t0 + 0.009);
    env.gain.exponentialRampToValueAtTime(0.0001, end - 0.02);
    env.gain.linearRampToValueAtTime(0.0, end);

    const pan = ctx.createStereoPanner();
    pan.pan.value = clamp(panVal, -0.88, 0.88);
    const dSend = ctx.createGain();
    dSend.gain.value = 0.32;
    const rSend = ctx.createGain();
    rSend.gain.value = 0.52;

    osc.connect(env);
    env.connect(pan);
    pan.connect(this.master);
    pan.connect(dSend);
    dSend.connect(this.delayIn);
    pan.connect(rSend);
    rSend.connect(this.reverbIn);

    const voice = {
      env,
      end: stopT,
      t0,
      isCue: false,
      stolen: false,
      cleaned: false,
      nodes: [osc, env, pan, dSend, rSend],
    };
    if (!this.registerVoice(voice, false, now)) {
      this.cleanupVoice(voice);
      return;
    }
    osc.onended = () => this.cleanupVoice(voice);
    osc.start(t0);
    osc.stop(stopT);
  }

  // Low warm organic swell for organism lysis telemetry [21]
  triggerLysisSwell(time, intensity, panVal, atten = 1) {
    const ctx = this.ctx;
    const now = ctx.currentTime;
    const t0 = Math.max(time, now + NOTE_MIN_LEAD_SEC);
    const midi = 38 + this.getRootOffset() + (Math.random() < 0.5 ? 0 : 7);
    const hz = midiToHz(midi);
    const end = t0 + 1.35;
    const stopT = end + 0.06;

    const osc = ctx.createOscillator();
    osc.type = "triangle";
    osc.frequency.setValueAtTime(hz, t0);
    osc.frequency.exponentialRampToValueAtTime(hz * 0.96, t0 + 1.1);

    const lp = biquad(ctx, "lowpass", 310 + intensity * 120, 0.65);
    const env = ctx.createGain();
    const peak = (0.026 + intensity * 0.026) * atten;
    env.gain.setValueAtTime(0.0, t0);
    env.gain.linearRampToValueAtTime(peak, t0 + 0.22);
    env.gain.exponentialRampToValueAtTime(0.0001, end - 0.02);
    env.gain.linearRampToValueAtTime(0.0, end);

    const pan = ctx.createStereoPanner();
    pan.pan.value = clamp(panVal * 0.6, -0.8, 0.8);
    const rSend = ctx.createGain();
    rSend.gain.value = 0.58;

    osc.connect(lp);
    lp.connect(env);
    env.connect(pan);
    pan.connect(this.master);
    pan.connect(rSend);
    rSend.connect(this.reverbIn);

    const voice = {
      env,
      end: stopT,
      t0,
      isCue: false,
      stolen: false,
      cleaned: false,
      nodes: [osc, lp, env, pan, rSend],
    };
    if (!this.registerVoice(voice, false, now)) {
      this.cleanupVoice(voice);
      return;
    }
    osc.onended = () => this.cleanupVoice(voice);
    osc.start(t0);
    osc.stop(stopT);
  }

  // Subtle crystalline tick for armor deflection telemetry [22]
  triggerDeflectTick(time, intensity, panVal, atten = 1) {
    const ctx = this.ctx;
    const now = ctx.currentTime;
    const t0 = Math.max(time, now + NOTE_MIN_LEAD_SEC);
    const deg = [4, 7, 11, 14][Math.floor(Math.random() * 4)];
    const hz = midiToHz(clamp(scaleMidi(this.currentScale, 81 + this.getRootOffset(), deg % 7), 78, 98));
    const end = t0 + 0.14;
    const stopT = end + 0.04;

    const osc = ctx.createOscillator();
    osc.type = "sine";
    osc.frequency.setValueAtTime(hz, t0);

    const bp = biquad(ctx, "bandpass", Math.min(3600, hz), 2.4);
    const env = ctx.createGain();
    const peak = (0.015 + intensity * 0.018) * atten;
    env.gain.setValueAtTime(0.0, t0);
    env.gain.linearRampToValueAtTime(peak, t0 + 0.004);
    env.gain.exponentialRampToValueAtTime(0.0001, end - 0.015);
    env.gain.linearRampToValueAtTime(0.0, end);

    const pan = ctx.createStereoPanner();
    pan.pan.value = clamp(panVal, -0.88, 0.88);
    const dSend = ctx.createGain();
    dSend.gain.value = 0.26;
    const rSend = ctx.createGain();
    rSend.gain.value = 0.42;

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
      end: stopT,
      t0,
      isCue: false,
      stolen: false,
      cleaned: false,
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

  // Strictly diatonic speciation chime (never introduces non-scale clashes against pedal)
  speciationChime(hue, pan = 0, rateScale = 1) {
    if (!this.enabled || this.suspended) return;
    const t = this.ctx.currentTime;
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

  // Interactive gesture chords
  feedChime(pan = 0) {
    if (!this.enabled || this.suspended) return;
    const t = this.ctx.currentTime;
    const off = this.getRootOffset();
    [62, 69, 74].forEach((m, i) => {
      this.triggerNote(t + i * 0.045, m + off, 0.08, 0.55, pan * 0.7, PROFILES.bell, 0.30, 0.44, true);
    });
  }

  bloomChime(pan = 0) {
    if (!this.enabled || this.suspended) return;
    const t = this.ctx.currentTime;
    const off = this.getRootOffset();
    const third = this.currentScale === DORIAN_SCALE ? 65 : 66;
    [50, 57, 62, third, 69].forEach((m, i) => {
      this.triggerNote(t + i * 0.05, m + off, 0.082, 0.95, pan * 0.5 + (i - 2) * 0.16, PROFILES.bell, 0.34, 0.56, true);
    });
  }

  ancestorChime() {
    if (!this.enabled || this.suspended) return;
    const t = this.ctx.currentTime;
    const off = this.getRootOffset();
    [38, 50, 57, 62].forEach((m, i) => {
      this.triggerNote(t + i * 0.075, m + off, 0.105, 1.35, (i - 1.5) * 0.28, PROFILES.tri, 0.28, 0.58, true);
    });
  }

  burstChime() {
    if (!this.enabled || this.suspended) return;
    const t = this.ctx.currentTime;
    const off = this.getRootOffset();
    const lowThird = this.currentScale === DORIAN_SCALE ? 53 : 54;
    const highThird = this.currentScale === DORIAN_SCALE ? 65 : 66;
    [50, lowThird, 57, 62, highThird, 74].forEach((m, i) => {
      this.triggerNote(t + i * 0.042, m + off, 0.072, 0.72, (i - 2.5) * 0.22, PROFILES.bell, 0.38, 0.54, true);
    });
  }

  shockCue(kind) {
    if (!this.enabled || this.suspended) return;
    const t = this.ctx.currentTime;
    const off = this.getRootOffset();
    if (kind === 0) {
      // Solar dimming: deep cooling fifth
      this.triggerNote(t, 38 + off, 0.125, 1.6, -0.25, PROFILES.saw, 0.18, 0.55, true);
      this.triggerNote(t + 0.09, 45 + off, 0.095, 1.4, 0.25, PROFILES.tri, 0.22, 0.55, true);
    } else if (kind === 1) {
      this.ancestorChime();
    } else if (kind === 2) {
      // Mutagen: sparkling Lydian #4 cluster (root-relative)
      [66, 68, 73, 78].forEach((m, i) => {
        this.triggerNote(t + i * 0.055, m + off, 0.082, 0.95, (i - 1.5) * 0.32, PROFILES.bell, 0.42, 0.58, true);
      });
    } else {
      this.bloomChime(0);
    }
  }

  cullPulse() {
    if (!this.enabled || this.suspended) return;
    const t = this.ctx.currentTime;
    this.triggerNote(t, 38 + this.getRootOffset(), 0.13, 1.1, 0, PROFILES.saw, 0.15, 0.45, true);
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
