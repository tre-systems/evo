// Evo v2 Generative Aquatic Soundscape — built directly on the synthesis craft
// of geno-2 & cymion (zero sample files, 100% Web Audio synthesis):
//   - Master chain: 34 Hz HP → parallel tanh(2.1x) tape saturator (16% wet) →
//     680 Hz (-3.2 dB) warmth mid-carve → breathing 3.8 kHz LP → glue comp
//     (-18 dB, 2.8:1) → -2 dB safety limiter.
//   - Space buses:
//       1. 24 ms pre-delayed, 12-tap early-reflection, 6.0 s time-darkening
//          stereo hall convolver (3.6 kHz post-LP)
//       2. Asymmetric stereo ping-pong dub delay (0.535 s L / 0.357 s R,
//          160 Hz HP, 1950/1650 Hz tone LPs, cross-coupled feedback panned ±0.70)
//   - Evolutionary orchestration: the musical ensemble literally evolves as
//     living body plans and neural networks grow in complexity — from sparse
//     primordial sub-ocean minimalism at Gen 0 to sunlit Lydian shimmer
//     (chloroplasts), stereo Cymion bell melodies (eyes & neural activity),
//     and dark Dorian filtered bass swells (jaw predation).

const A4_HZ = 440.0;
const LOOKAHEAD_SEC = 0.25;
const MAX_POLYPHONY = 14;

// D Lydian (sunlit, photosynthetic, thriving) ↔ D Dorian (deep, predatory, tense)
const LYDIAN_SCALE = [0, 2, 4, 6, 7, 9, 11];
const DORIAN_SCALE = [0, 2, 3, 5, 7, 9, 10];
const PAD_MIDI_LYDIAN = [38, 45, 50, 54, 57, 61]; // D2 A2 D3 F#3 A3 C#4
const PAD_MIDI_DORIAN = [38, 45, 50, 53, 57, 60]; // D2 A2 D3 F3  A3 C4
const PAD_PAN = [-0.66, -0.38, -0.12, 0.12, 0.38, 0.66];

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

function midiToHz(midi) {
  return A4_HZ * Math.pow(2, (midi - 69) / 12);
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

function makeTanhCurve(drive = 2.1, len = 2048) {
  const curve = new Float32Array(len);
  const norm = Math.tanh(drive);
  for (let i = 0; i < len; i++) {
    const x = -1 + (2 * i) / (len - 1);
    curve[i] = Math.tanh(drive * x) / norm;
  }
  return curve;
}

// Wet-only Chebyshev second harmonic (2x^2 - 1) for gossamer octave shimmer
function makeChebyshevOctave(ctx) {
  const shaper = ctx.createWaveShaper();
  const len = 1024;
  const curve = new Float32Array(len);
  for (let i = 0; i < len; i++) {
    const x = -1 + (2 * i) / (len - 1);
    curve[i] = 2 * x * x - 1;
  }
  shaper.curve = curve;
  shaper.oversample = "4x";
  return shaper;
}

// geno-2 procedural stereo hall IR: 12 prime-spaced early taps + time-darkening diffuse tail
function makeHallImpulse(ctx, seconds = 6.0) {
  const sr = ctx.sampleRate;
  const len = Math.floor(sr * seconds);
  const dt = 1 / sr;
  const ir = ctx.createBuffer(2, len, sr);
  const earlyMs = [7, 14, 23, 34, 47, 61, 79, 96, 114, 131, 148, 165];
  const seeds = [0x1234abcd, 0x7890fedc];

  for (let ch = 0; ch < 2; ch++) {
    const data = ir.getChannelData(ch);
    const rand = makeRng(seeds[ch]);
    let lp = 0;
    for (let i = 0; i < len; i++) {
      const t = i * dt;
      const cutoff = 0.032 + 0.44 * Math.exp(-t / 1.15);
      lp += cutoff * (rand() - lp);
      const decay = Math.exp(-t / 2.45);
      const onset = 1 - Math.exp(-t / 0.015);
      data[i] = lp * decay * onset;
    }
    for (let k = 0; k < earlyMs.length; k++) {
      const tSec = earlyMs[k] * 0.001 + ch * 0.0018 * (k + 1);
      const idx = Math.floor(tSec * sr);
      const gain = 0.62 * Math.exp(-k * 0.11) * (k % 2 === 0 ? 1 : -1);
      if (idx < len) data[idx] += gain;
    }
  }
  return ir;
}

// Brown-weighted stereo aquatic air noise buffer (hiss-free)
function makeBrownAirBuffer(ctx, seconds = 4.0) {
  const sr = ctx.sampleRate;
  const len = Math.floor(sr * seconds);
  const buf = ctx.createBuffer(2, len, sr);
  const seeds = [0x2545f491, 0x9e3779b9];
  for (let ch = 0; ch < 2; ch++) {
    const data = buf.getChannelData(ch);
    const rand = makeRng(seeds[ch]);
    let b = 0;
    for (let i = 0; i < len; i++) {
      b = (b + 0.035 * rand()) / 1.035;
      data[i] = Math.max(-1, Math.min(1, b * 3.2));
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
    this.nextNoteTime = ctx.currentTime + 0.3;
    this.degreeWalk = 0;
    this.noteStep = 0;
    this.activeEnds = [];
    this.lastSpeciationTime = -10;
    this.lastBiteCueTime = -10;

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
      zoom: 0.5,
      paused: false,
    };

    // --- Master Chain (geno-2 architecture) --------------------------------
    this.master = ctx.createGain();
    this.master.gain.value = 0.0;
    const masterHp = biquad(ctx, "highpass", 34, 0.65);

    // Parallel warm tanh saturation (16% wet / 84% dry)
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

    // Signature geno-2 warm mid-dip at 680 Hz (-3.2 dB) + breathing 3.8 kHz LP
    const masterMidDip = biquad(ctx, "peaking", 680, 0.80, -3.2);
    this.masterLp = biquad(ctx, "lowpass", 3400, 0.55);

    const comp = ctx.createDynamicsCompressor();
    comp.threshold.value = -18;
    comp.knee.value = 18;
    comp.ratio.value = 2.8;
    comp.attack.value = 0.005;
    comp.release.value = 0.26;

    const compMakeup = ctx.createGain();
    compMakeup.gain.value = 1.22;

    const limiter = ctx.createDynamicsCompressor();
    limiter.threshold.value = -2.0;
    limiter.knee.value = 0.0;
    limiter.ratio.value = 20.0;
    limiter.attack.value = 0.002;
    limiter.release.value = 0.10;

    this.master.connect(masterHp);
    masterHp.connect(satDry);
    satDry.connect(satSum);
    masterHp.connect(satPre);
    satPre.connect(satShaper);
    satShaper.connect(satWet);
    satWet.connect(satSum);
    satSum.connect(masterMidDip);
    masterMidDip.connect(this.masterLp);
    this.masterLp.connect(comp);
    comp.connect(compMakeup);
    compMakeup.connect(limiter);
    limiter.connect(ctx.destination);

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

    // --- Layer 1: Living 6-voice analog-drifting lineage pad ---------------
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
    for (let i = 0; i < 6; i++) {
      const vg = ctx.createGain();
      vg.gain.value = 0.0;
      const pan = ctx.createStereoPanner();
      pan.pan.value = PAD_PAN[i];

      const o1 = ctx.createOscillator();
      o1.type = "sine";
      o1.frequency.value = midiToHz(PAD_MIDI_LYDIAN[i]);
      o1.detune.value = -3.8;

      const o2 = ctx.createOscillator();
      o2.type = "triangle";
      o2.frequency.value = midiToHz(PAD_MIDI_LYDIAN[i]);
      o2.detune.value = 4.2;

      const drift = ctx.createOscillator();
      drift.type = "sine";
      drift.frequency.value = 0.023 + 0.015 * i;
      const driftDepth = ctx.createGain();
      driftDepth.gain.value = 3.8;
      drift.connect(driftDepth);
      driftDepth.connect(o1.detune);
      driftDepth.connect(o2.detune);

      const o2Gain = ctx.createGain();
      o2Gain.gain.value = 0.42;
      o1.connect(vg);
      o2.connect(o2Gain);
      o2Gain.connect(vg);
      vg.connect(pan);
      pan.connect(this.padBus);

      o1.start();
      o2.start();
      drift.start();
      this.padVoices.push({ o1, o2, gain: vg });
    }

    // --- Layer 2: Wet-only Chebyshev octave shimmer into hall reverb -------
    const shimmerShaper = makeChebyshevOctave(ctx);
    const shimmerBp = biquad(ctx, "bandpass", 1650, 0.50);
    this.shimmerGain = ctx.createGain();
    this.shimmerGain.gain.value = 0.0;
    this.padLp.connect(shimmerShaper);
    shimmerShaper.connect(shimmerBp);
    shimmerBp.connect(this.shimmerGain);
    this.shimmerGain.connect(this.reverbIn);

    // --- Layer 3: Mono deep-water sub-bass foundation (D1 = 36.7 Hz) -------
    this.subOsc = ctx.createOscillator();
    this.subOsc.type = "sine";
    this.subOsc.frequency.value = midiToHz(26);
    const subLp = biquad(ctx, "lowpass", 110, 0.55);
    this.subGain = ctx.createGain();
    this.subGain.gain.value = 0.0;
    this.subOsc.connect(subLp);
    subLp.connect(this.subGain);
    this.subGain.connect(this.master);
    this.subOsc.start();

    // --- Layer 4: Dark brown-weighted stereo aquatic air bed ---------------
    const airSrc = ctx.createBufferSource();
    airSrc.buffer = makeBrownAirBuffer(ctx, 4.0);
    airSrc.loop = true;
    const airLp = biquad(ctx, "lowpass", 300, 0.50);
    this.airGain = ctx.createGain();
    this.airGain.gain.value = 0.0;
    airSrc.connect(airLp);
    airLp.connect(this.airGain);
    this.airGain.connect(this.master);
    airSrc.start();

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

  async setEnabled(on) {
    this.enabled = on;
    if (on && this.ctx.state !== "running") {
      try {
        await this.ctx.resume();
      } catch {}
    }
    const t = this.ctx.currentTime;
    this.master.gain.cancelScheduledValues(t);
    this.master.gain.setTargetAtTime(on ? this.volume * 0.85 : 0.0, t, 0.55);
    if (on) {
      this.nextNoteTime = Math.max(this.nextNoteTime, t + 0.22);
    }
  }

  setVolume(level) {
    this.volume = Math.min(Math.max(level, 0), 1);
    if (this.enabled) {
      const t = this.ctx.currentTime;
      this.master.gain.cancelScheduledValues(t);
      this.master.gain.setTargetAtTime(this.volume * 0.85, t, 0.12);
    }
  }

  /**
   * Update acoustic parameters from Rust's 20-float evolutionary telemetry vector.
   */
  update(features, { zoom = 1.2, paused = false } = {}) {
    if (!features || features.length < 20) return;

    const zoomNorm = Math.min(Math.max((Math.log2(Math.max(zoom, 0.25)) + 2) / 5, 0), 1);
    const f = {
      pop: features[0],
      health: features[1],
      bins: [features[2], features[3], features[4], features[5], features[6], features[7]],
      activity: features[8],
      bites: features[9],
      diversity: features[10],
      complexity: features[11], // 0 = primitive 2-cell Gen 0 → 1 = rich multicellular reef
      photo: features[12],
      flagellum: features[13],
      eye: features[14],
      jaw: features[15],
      armor: features[16],
      neural: features[17],
      pan: features[18],
      zoom: zoomNorm,
      paused,
    };
    this.lastFeatures = f;

    const specHue = features[19];
    if (this.enabled && !paused && specHue >= 0.0) {
      this.speciationChime(specHue, f.pan);
    }

    if (!this.enabled) return;
    const t = this.ctx.currentTime;
    const alive = Math.min(1, f.pop / 35);
    const calm = paused ? 0.35 : 1.0;

    // Harmonic gravity: sunlit photosynthetic life leans luminous D Lydian;
    // jawed predators & bites shift smoothly toward contemplative D Dorian!
    const dorianWeight = Math.min(1, Math.max(0, f.jaw * 1.15 + f.bites * 0.65 - f.photo * 0.35));

    // 1. Update 6 lineage pad voices
    for (let i = 0; i < 6; i++) {
      const midi = PAD_MIDI_LYDIAN[i] * (1 - dorianWeight) + PAD_MIDI_DORIAN[i] * dorianWeight;
      const hz = midiToHz(midi);
      const share = Math.max(0.05, f.bins[i]);
      const level = alive * calm * (0.045 + share * 0.18 + f.photo * 0.05) * (i < 2 ? 0.9 : 0.72);
      this.padVoices[i].o1.frequency.setTargetAtTime(hz, t, 1.4);
      this.padVoices[i].o2.frequency.setTargetAtTime(hz, t, 1.4);
      this.padVoices[i].gain.gain.setTargetAtTime(level, t, 0.9);
    }

    // Pad & master brightness open organically with multicellular complexity, sunlight & zoom!
    const padCut = 260 + f.photo * 260 + f.complexity * 240 + f.zoom * 160;
    this.padLp.frequency.setTargetAtTime(padCut, t, 0.8);

    const masterCut = 1850 + f.complexity * 1100 + f.eye * 650 + f.zoom * 450;
    this.masterLp.frequency.setTargetAtTime(Math.min(4200, masterCut), t, 0.6);

    // 2. Chebyshev octave shimmer blooms with photosynthetic diversity & neural clarity
    const shimmer = alive * calm * (0.015 + f.photo * 0.045 + f.complexity * 0.04) * (1 - dorianWeight * 0.45);
    this.shimmerGain.gain.setTargetAtTime(shimmer, t, 1.1);

    // 3. Deep sub foundation & aquatic air
    this.subGain.gain.setTargetAtTime(alive * calm * (0.14 + f.jaw * 0.06), t, 0.9);
    this.airGain.gain.setTargetAtTime(calm * (0.032 + f.activity * 0.025), t, 0.8);

    // 4. Subtle resonant bass swell on active predation strikes
    if (!paused && f.bites > 0.35 && t - this.lastBiteCueTime > 1.8) {
      this.lastBiteCueTime = t;
      this.triggerNote(t + 0.02, 38 + (Math.random() < 0.5 ? 0 : 7), 0.14, 0.9, f.pan * 0.7, PROFILES.saw, 0.18, 0.38);
    }

    // 5. Look-ahead melodic scheduler (density & voice palette evolve with life!)
    if (!paused && alive > 0.1) {
      const horizon = t + LOOKAHEAD_SEC;
      let guard = 0;
      while (this.nextNoteTime < horizon && guard++ < 5) {
        this.scheduleEvolutionNote(this.nextNoteTime, f, dorianWeight);
        // Primitive Gen 0 is spacious & slow (~2.4 s); complex sighted reefs play fluid polyrhythms (~0.45-1.1 s)!
        const baseStep = 1.95 - f.complexity * 0.85 - f.neural * 0.45 - f.activity * 0.28;
        const stepSec = Math.max(0.38, baseStep) * (0.72 + Math.random() * 0.58);
        this.nextNoteTime += stepSec;
      }
    } else if (this.nextNoteTime < t) {
      this.nextNoteTime = t + 0.3;
    }
  }

  scheduleEvolutionNote(time, f, dorianWeight) {
    this.pruneVoices(time);
    if (this.activeEnds.length >= MAX_POLYPHONY) return;

    const scale = dorianWeight > 0.52 ? DORIAN_SCALE : LYDIAN_SCALE;
    const stepDelta = Math.random() < 0.72 ? (Math.random() < 0.5 ? 1 : -1) : (Math.random() < 0.5 ? 2 : -2);
    this.degreeWalk = Math.max(-3, Math.min(10, this.degreeWalk + stepDelta));
    this.noteStep++;

    const idx = ((this.degreeWalk % scale.length) + scale.length) % scale.length;
    const oct = Math.floor(this.degreeWalk / scale.length);

    // Choose timbre directly from the ecosystem's evolved organ composition!
    let profile = PROFILES.bell;
    let baseMidi = 62; // D4
    let delaySend = 0.28;
    let revSend = 0.42;

    const r = Math.random();
    if (f.jaw > 0.22 && r < f.jaw * 0.85) {
      profile = PROFILES.saw;
      baseMidi = 50; // D3 deeper predator register
      delaySend = 0.16;
      revSend = 0.34;
    } else if (f.flagellum > 0.20 && r < 0.55) {
      profile = PROFILES.tri;
      baseMidi = 62;
      delaySend = 0.32;
      revSend = 0.38;
    } else {
      profile = PROFILES.bell;
      baseMidi = f.eye > 0.08 ? 74 : 62; // Eyes unlock shimmering upper bell harmonics!
      delaySend = 0.34;
      revSend = 0.48;
    }

    const midi = Math.max(38, Math.min(86, baseMidi + scale[idx] + oct * 12));
    const vel = (0.065 + f.complexity * 0.055 + f.neural * 0.04) * (0.75 + Math.random() * 0.35);
    const dur = 0.65 + (1 - f.activity) * 0.95;
    const pan = (Math.random() * 2 - 1) * 0.62;

    this.triggerNote(time, midi, vel, dur, pan, profile, delaySend, revSend);
  }

  /**
   * Core geno-2 / cymion expressive synth voice:
   * pitch onset glide + chorus detune pair + harmonic overtone bloom + resonant filter envelope.
   */
  triggerNote(time, midi, velocity, duration, panVal, profile, delaySendGain = 0.26, revSendGain = 0.38) {
    const ctx = this.ctx;
    const hz = midiToHz(midi);
    const end = time + duration + profile.release + 0.08;
    this.activeEnds.push(end);

    const filter = biquad(ctx, "lowpass", Math.min(5400, hz * profile.filterBase), profile.filterQ);
    const peakCut = Math.min(5600, Math.max(240, hz * (profile.filterBase + profile.filterEnv * (0.5 + velocity * 3.0))));
    const floorCut = Math.min(4800, Math.max(180, hz * profile.filterFloor));
    filter.frequency.setValueAtTime(floorCut, time);
    filter.frequency.exponentialRampToValueAtTime(peakCut, time + profile.attack * 1.4);
    filter.frequency.exponentialRampToValueAtTime(floorCut, time + duration + profile.release * 0.6);

    const env = ctx.createGain();
    env.gain.setValueAtTime(0.0001, time);
    env.gain.exponentialRampToValueAtTime(Math.max(0.001, velocity), time + profile.attack);
    env.gain.exponentialRampToValueAtTime(Math.max(0.0008, velocity * profile.sustain), time + duration * 0.62);
    env.gain.exponentialRampToValueAtTime(0.0001, time + duration + profile.release);

    const pan = ctx.createStereoPanner();
    pan.pan.value = Math.max(-0.9, Math.min(0.9, panVal));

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
    o1.frequency.setValueAtTime(hz * profile.glideMul, time);
    o1.frequency.exponentialRampToValueAtTime(hz, time + profile.glideSec);
    o1.connect(filter);

    // Detuned chorus companion oscillator
    const o2 = ctx.createOscillator();
    o2.type = profile.wave;
    o2.frequency.setValueAtTime(hz, time + 0.0012);
    o2.detune.value = profile.chorusCents;
    const o2g = ctx.createGain();
    o2g.gain.value = profile.chorusGain;
    o2.connect(o2g);
    o2g.connect(filter);

    // Cymion harmonic overtone bloom (fast-decaying 2x bell or sustained 0.5x sub)
    const ov = ctx.createOscillator();
    ov.type = "sine";
    ov.frequency.setValueAtTime(hz * profile.overtoneMult, time);
    const ovg = ctx.createGain();
    ovg.gain.setValueAtTime(0.0001, time);
    ovg.gain.exponentialRampToValueAtTime(profile.overtoneGain, time + profile.attack);
    if (profile.overtoneFast) {
      ovg.gain.exponentialRampToValueAtTime(0.0001, time + Math.min(0.45, duration * 0.55));
    } else {
      ovg.gain.exponentialRampToValueAtTime(0.0001, time + duration + profile.release * 0.8);
    }
    ov.connect(ovg);
    ovg.connect(filter);

    o1.start(time);
    o2.start(time + 0.0012);
    ov.start(time);
    o1.stop(end);
    o2.stop(end);
    ov.stop(end);
  }

  speciationChime(hue, pan = 0) {
    const t = this.ctx.currentTime;
    if (t - this.lastSpeciationTime < 3.2) return;
    this.lastSpeciationTime = t;
    const degree = Math.floor((((hue % 1) + 1) % 1) * LYDIAN_SCALE.length);
    const root = 62 + LYDIAN_SCALE[degree];
    const chord = [root, root + 7, root + 14];
    chord.forEach((m, i) => {
      this.triggerNote(t + i * 0.065, m, 0.095 - i * 0.014, 0.95, pan * 0.6 + (i - 1) * 0.25, PROFILES.bell, 0.36, 0.58);
    });
  }

  // Interactive gesture chords
  feedChime(pan = 0) {
    if (!this.enabled) return;
    const t = this.ctx.currentTime;
    [62, 69, 74].forEach((m, i) => {
      this.triggerNote(t + i * 0.045, m, 0.08, 0.55, pan * 0.7, PROFILES.bell, 0.30, 0.44);
    });
  }

  bloomChime(pan = 0) {
    if (!this.enabled) return;
    const t = this.ctx.currentTime;
    [50, 57, 62, 66, 69].forEach((m, i) => {
      this.triggerNote(t + i * 0.05, m, 0.085, 0.95, pan * 0.5 + (i - 2) * 0.16, PROFILES.bell, 0.34, 0.56);
    });
  }

  ancestorChime() {
    if (!this.enabled) return;
    const t = this.ctx.currentTime;
    [38, 50, 57, 62].forEach((m, i) => {
      this.triggerNote(t + i * 0.075, m, 0.11, 1.35, (i - 1.5) * 0.28, PROFILES.tri, 0.28, 0.58);
    });
  }

  burstChime() {
    if (!this.enabled) return;
    const t = this.ctx.currentTime;
    [50, 54, 57, 62, 66, 74].forEach((m, i) => {
      this.triggerNote(t + i * 0.042, m, 0.075, 0.72, (i - 2.5) * 0.22, PROFILES.bell, 0.38, 0.54);
    });
  }

  shockCue(kind) {
    if (!this.enabled) return;
    const t = this.ctx.currentTime;
    if (kind === 0) {
      // Solar dimming: deep cooling Dorian fifth
      this.triggerNote(t, 38, 0.13, 1.6, -0.25, PROFILES.saw, 0.18, 0.55);
      this.triggerNote(t + 0.09, 45, 0.10, 1.4, 0.25, PROFILES.tri, 0.22, 0.55);
    } else if (kind === 1) {
      this.ancestorChime();
    } else if (kind === 2) {
      // Mutagen: sparkling Lydian #4 cluster
      [66, 68, 73, 78].forEach((m, i) => {
        this.triggerNote(t + i * 0.055, m, 0.085, 0.95, (i - 1.5) * 0.32, PROFILES.bell, 0.42, 0.58);
      });
    } else {
      this.bloomChime(0);
    }
  }

  cullPulse() {
    if (!this.enabled) return;
    const t = this.ctx.currentTime;
    this.triggerNote(t, 38, 0.14, 1.1, 0, PROFILES.saw, 0.15, 0.45);
  }

  pruneVoices(now) {
    this.activeEnds = this.activeEnds.filter((e) => e > now);
  }
}
