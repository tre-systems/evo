// Generative, fully-synthesised deep-sea ecosystem soundscape — no sample files.
// Draws on the synthesis craft from galacto & geno-2:
//   - Master chain: subsonic HP → 4× oversampled tanh tape saturator →
//     breathing master LP → compressor → ~0.1 Hz coherent breath swell.
//   - Space buses: 7.5 s damped stereo hall convolver (decorrelated early
//     reflections + time-darkening tail) + warm low-passed feedback delay.
//   - Layered voices:
//       1. 6-voice stereo analog-drifting lineage pad (hue sectors → chord,
//          smoothly shifting between D Lydian and D Dorian with diversity/tension)
//       2. Octave-up waveshaper shimmer (2x² − 1, 4× oversampled → BP → reverb)
//       3. Mono deep-sea sub-bass foundation (D1/A1)
//       4. Cascaded low-passed stereo ocean-current noise bed
//       5. 5-voice upper-harmonic "plankton sparkle" with independent slow LFOs
//       6. Audio-clock look-ahead melodic note scheduler with chorus glide
//       7. Musical gesture chords for food drops, life blooms, and culls

const A4_HZ = 440.0;
const BREATH_RATE = (Math.PI * 2) / 10.0; // ~0.1 Hz calm breathing swell
const LOOKAHEAD_SEC = 0.25;
const MAX_STEPS_PER_UPDATE = 6;
const MAX_POLYPHONY = 14;

// Two complementary modal worlds centred on D (MIDI 50 / 38):
//   Lydian (luminous, thriving, diverse ecosystem)
//   Dorian (deeper, contemplative, high predation/crowding tension)
const LYDIAN_SCALE = [0, 2, 4, 6, 7, 9, 11];
const DORIAN_SCALE = [0, 2, 3, 5, 7, 9, 10];

// Six hue-sector pad voices (two octaves below melodic register so the pad
// sits warm and lush under the notes without low-mid mud).
const PAD_MIDI_LYDIAN = [38, 45, 50, 54, 57, 61]; // D2 A2 D3 F#3 A3 C#4 (Dmaj9)
const PAD_MIDI_DORIAN = [38, 45, 50, 53, 57, 60]; // D2 A2 D3 F3  A3 C4  (Dm9)
const PAD_PAN = [-0.68, -0.40, -0.14, 0.14, 0.40, 0.68];

// Five upper-harmonic "plankton sparkle" multipliers over D2 (73.42 Hz),
// clamped below 2.1 kHz to stay silky and non-fatiguing.
const SPARKLE_MULT = [6.0, 8.0, 12.0, 16.0, 24.0];

function midiToHz(midi) {
  return A4_HZ * Math.pow(2, (midi - 69) / 12);
}

// Deterministic xorshift32 PRNG for decorrelated stereo noise & hall IR.
function makeRng(seed) {
  let s = seed >>> 0;
  return () => {
    s ^= s << 13;
    s ^= s >>> 17;
    s ^= s << 5;
    return ((s >>> 0) / 0xffffffff) * 2 - 1;
  };
}

function makeTapeSaturator(ctx) {
  const shaper = ctx.createWaveShaper();
  const n = 1024;
  const drive = 2.4;
  const curve = new Float32Array(n);
  for (let i = 0; i < n; i++) {
    const x = -1 + (2 * i) / (n - 1);
    curve[i] = Math.tanh(drive * x) / drive;
  }
  shaper.curve = curve;
  shaper.oversample = "4x";
  return shaper;
}

// Frequency-doubling waveshaper (y = 2x² - 1) for gossamer octave-up shimmer.
function makeOctaveShaper(ctx) {
  const shaper = ctx.createWaveShaper();
  const n = 1024;
  const curve = new Float32Array(n);
  for (let i = 0; i < n; i++) {
    const x = -1 + (2 * i) / (n - 1);
    curve[i] = 2 * x * x - 1;
  }
  shaper.curve = curve;
  shaper.oversample = "4x";
  return shaper;
}

// 7.5 s stereo hall impulse: 12 decorrelated early reflections over a diffuse
// noise tail whose one-pole lowpass darkens over time like real water/stone.
function makeHallImpulse(ctx, seconds = 7.5) {
  const sr = ctx.sampleRate;
  const len = Math.floor(sr * seconds);
  const dt = 1 / sr;
  const ir = ctx.createBuffer(2, len, sr);
  const early = [
    [0.008, 0.68], [0.015, 0.54], [0.022, 0.60], [0.031, 0.44],
    [0.043, 0.48], [0.057, 0.36], [0.073, 0.40], [0.091, 0.29],
    [0.112, 0.32], [0.137, 0.23], [0.165, 0.24], [0.194, 0.17],
  ];
  const seeds = [0x1234abcd, 0x7890fedc];
  for (let ch = 0; ch < 2; ch++) {
    const data = ir.getChannelData(ch);
    const rand = makeRng(seeds[ch]);
    let lp = 0;
    for (let i = 0; i < len; i++) {
      const t = i * dt;
      const cutoff = 0.035 + 0.48 * Math.exp(-t / 1.05);
      lp += cutoff * (rand() - lp);
      const decay = Math.exp(-t / 3.0);
      const onset = 1 - Math.exp(-t / 0.018);
      data[i] = lp * decay * onset;
    }
    for (let k = 0; k < early.length; k++) {
      const [time, gain] = early[k];
      const idx = Math.floor((time + ch * 0.0019 * (k + 1)) * sr);
      if (idx < len) data[idx] += gain * (k % 2 === 0 ? 1 : -1);
    }
  }
  return ir;
}

function makeNoiseBuffer(ctx, seconds = 4.0) {
  const sr = ctx.sampleRate;
  const len = Math.floor(sr * seconds);
  const buf = ctx.createBuffer(2, len, sr);
  const seeds = [0x2545f491, 0x9e3779b9];
  for (let ch = 0; ch < 2; ch++) {
    const data = buf.getChannelData(ch);
    const rand = makeRng(seeds[ch]);
    for (let i = 0; i < len; i++) data[i] = rand();
  }
  return buf;
}

function biquad(ctx, type, freq, q) {
  const f = ctx.createBiquadFilter();
  f.type = type;
  f.frequency.value = freq;
  f.Q.value = q;
  return f;
}

export class AudioEngine {
  constructor() {
    const Ctx = window.AudioContext || window.webkitAudioContext;
    this.ctx = new Ctx();
    const ctx = this.ctx;
    this.volume = 0.48;
    this.enabled = false;
    this.nextNoteTime = ctx.currentTime + 0.25;
    this.degreeWalk = 0;
    this.noteStep = 0;
    this.activeEnds = [];
    this.lastFeatures = {
      pop: 200,
      health: 0.6,
      bins: [1 / 6, 1 / 6, 1 / 6, 1 / 6, 1 / 6, 1 / 6],
      activity: 0.4,
      predation: 0.0,
      diversity: 0.7,
      crowding: 0.2,
      meanSpeed: 0.4,
      meanSize: 0.4,
      meanDiet: 0.3,
      zoom: 0.5,
      paused: false,
    };
    this.lastSpeciationSoundTime = -10;

    // --- Master chain: gain → subsonic HP → tape saturator → master LP → comp → breath → out
    this.master = ctx.createGain();
    this.master.gain.value = 0.0;
    const masterHp = biquad(ctx, "highpass", 32, 0.707);
    const saturator = makeTapeSaturator(ctx);
    this.masterLp = biquad(ctx, "lowpass", 1800, 0.65);
    const comp = ctx.createDynamicsCompressor();
    comp.threshold.value = -20;
    comp.knee.value = 18;
    comp.ratio.value = 3.0;
    comp.attack.value = 0.004;
    comp.release.value = 0.3;
    this.breathGain = ctx.createGain();
    this.breathGain.gain.value = 1.0;

    this.master.connect(masterHp);
    masterHp.connect(saturator);
    saturator.connect(this.masterLp);
    this.masterLp.connect(comp);
    comp.connect(this.breathGain);
    this.breathGain.connect(ctx.destination);

    // --- Space buses: cavernous damped hall reverb + warm feedback delay
    this.reverbIn = ctx.createGain();
    const convolver = ctx.createConvolver();
    convolver.normalize = true;
    convolver.buffer = makeHallImpulse(ctx, 7.5);
    const reverbLp = biquad(ctx, "lowpass", 1850, 0.5);
    this.reverbWet = ctx.createGain();
    this.reverbWet.gain.value = 0.58;
    this.reverbIn.connect(convolver);
    convolver.connect(reverbLp);
    reverbLp.connect(this.reverbWet);
    this.reverbWet.connect(this.master);

    this.delayIn = ctx.createGain();
    const delay = ctx.createDelay(2.0);
    delay.delayTime.value = 0.54;
    const delayTone = biquad(ctx, "lowpass", 1550, 0.7);
    this.delayFeedback = ctx.createGain();
    this.delayFeedback.gain.value = 0.42;
    this.delayWet = ctx.createGain();
    this.delayWet.gain.value = 0.24;
    this.delayIn.connect(delay);
    delay.connect(delayTone);
    delayTone.connect(this.delayFeedback);
    this.delayFeedback.connect(delay);
    delayTone.connect(this.delayWet);
    this.delayWet.connect(this.master);

    // --- Layer 1: 6-voice stereo analog-drifting lineage pad
    this.padBus = ctx.createGain();
    this.padBus.gain.value = 0.75;
    this.padLp = biquad(ctx, "lowpass", 720, 0.85);
    this.padBus.connect(this.padLp);
    this.padLp.connect(this.master);
    this.padLp.connect(this.reverbIn);

    this.padVoices = [];
    for (let i = 0; i < 6; i++) {
      const vg = ctx.createGain();
      vg.gain.value = 0.0;
      const pan = ctx.createStereoPanner();
      pan.pan.value = PAD_PAN[i];

      const o1 = ctx.createOscillator();
      o1.type = "sine";
      o1.frequency.value = midiToHz(PAD_MIDI_LYDIAN[i]);
      o1.detune.value = -4.5;

      const o2 = ctx.createOscillator();
      o2.type = "triangle";
      o2.frequency.value = midiToHz(PAD_MIDI_LYDIAN[i]);
      o2.detune.value = 5.0;

      // Slow per-voice analog detune drift so the pad stays organically alive.
      const drift = ctx.createOscillator();
      drift.type = "sine";
      drift.frequency.value = 0.023 + 0.017 * i;
      const driftDepth = ctx.createGain();
      driftDepth.gain.value = 4.2;
      drift.connect(driftDepth);
      driftDepth.connect(o1.detune);
      driftDepth.connect(o2.detune);

      const o2Gain = ctx.createGain();
      o2Gain.gain.value = 0.45;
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

    // --- Layer 2: Octave-up bioluminescent shimmer into reverb
    const shimmerShaper = makeOctaveShaper(ctx);
    const shimmerBp = biquad(ctx, "bandpass", 1750, 0.5);
    this.shimmerGain = ctx.createGain();
    this.shimmerGain.gain.value = 0.04;
    this.padLp.connect(shimmerShaper);
    shimmerShaper.connect(shimmerBp);
    shimmerBp.connect(this.shimmerGain);
    this.shimmerGain.connect(this.reverbIn);

    // --- Layer 3: Mono deep-sea sub-bass foundation
    this.subOsc = ctx.createOscillator();
    this.subOsc.type = "sine";
    this.subOsc.frequency.value = midiToHz(26); // D1 (36.7 Hz)
    const subLp = biquad(ctx, "lowpass", 110, 0.5);
    this.subGain = ctx.createGain();
    this.subGain.gain.value = 0.0;
    this.subOsc.connect(subLp);
    subLp.connect(this.subGain);
    this.subGain.connect(this.master);
    this.subOsc.start();

    // --- Layer 4: Abyssal ocean-current noise bed (cascaded LP, hiss-free)
    const noiseSrc = ctx.createBufferSource();
    noiseSrc.buffer = makeNoiseBuffer(ctx, 4.0);
    noiseSrc.loop = true;
    const noiseLp1 = biquad(ctx, "lowpass", 210, 0.45);
    const noiseLp2 = biquad(ctx, "lowpass", 420, 0.45);
    this.noiseGain = ctx.createGain();
    this.noiseGain.gain.value = 0.0;
    noiseSrc.connect(noiseLp1);
    noiseLp1.connect(noiseLp2);
    noiseLp2.connect(this.noiseGain);
    this.noiseGain.connect(this.master);
    noiseSrc.start();

    // --- Layer 5: 5-voice upper-harmonic bioluminescent plankton sparkle
    this.sparkleLp = biquad(ctx, "lowpass", 1750, 0.5);
    this.sparkleGain = ctx.createGain();
    this.sparkleGain.gain.value = 0.0;
    this.sparkleLp.connect(this.sparkleGain);
    this.sparkleGain.connect(this.master);
    this.sparkleGain.connect(this.reverbIn);

    const baseHz = midiToHz(38); // D2
    for (let i = 0; i < SPARKLE_MULT.length; i++) {
      const osc = ctx.createOscillator();
      osc.type = "sine";
      osc.frequency.value = Math.min(baseHz * SPARKLE_MULT[i], 2100);
      osc.detune.value = (i - 2) * 3.5;

      const vg = ctx.createGain();
      vg.gain.value = 0.35;
      const pan = ctx.createStereoPanner();
      pan.pan.value = (i - 2) * 0.32;
      const lfo = ctx.createOscillator();
      lfo.type = "sine";
      lfo.frequency.value = 0.045 + 0.029 * i;
      const depth = ctx.createGain();
      depth.gain.value = 0.35;
      lfo.connect(depth);
      depth.connect(vg.gain);

      osc.connect(vg);
      vg.connect(pan);
      pan.connect(this.sparkleLp);
      osc.start();
      lfo.start();
    }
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
    this.master.gain.setTargetAtTime(on ? this.volume : 0.0, t, 0.6);
    if (on) {
      this.nextNoteTime = Math.max(this.nextNoteTime, t + 0.25);
    }
  }

  setVolume(level) {
    this.volume = Math.min(Math.max(level, 0), 1);
    if (this.enabled) {
      this.master.gain.setTargetAtTime(this.volume, this.ctx.currentTime, 0.12);
    }
    return this.volume;
  }

  adjustVolume(delta) {
    return this.setVolume(this.volume + delta);
  }

  // Update the continuous layers and schedule look-ahead melodic notes.
  // `features` = [pop, avgHealth, bin0..5, activity, predation, diversity, crowding]
  update(features, { zoom = 1.65, paused = false } = {}) {
    if (!features || features.length < 8) return;
    const t = this.ctx.currentTime;
    const pop = features[0];
    const health = Math.min(Math.max(features[1], 0), 1);
    const activity = features.length > 8 ? features[8] : 0.4;
    const predation = features.length > 9 ? features[9] : 0.0;
    const diversity = features.length > 10 ? features[10] : 0.6;
    const crowding = features.length > 11 ? features[11] : 0.2;
    const meanSpeed = features.length > 12 ? features[12] : 0.4;
    const meanSize = features.length > 13 ? features[13] : 0.4;
    const meanDiet = features.length > 14 ? features[14] : 0.3;
    const speciationHue = features.length > 15 ? features[15] : -1.0;
    const zoomNorm = Math.min(Math.max((Math.log2(Math.max(zoom, 0.2)) + 1) / 4, 0), 1);
    const popLevel = Math.min(pop / 480, 1);

    this.lastFeatures = {
      pop,
      health,
      bins: features.slice(2, 8),
      activity,
      predation,
      diversity,
      crowding,
      meanSpeed,
      meanSize,
      meanDiet,
      zoom: zoomNorm,
      paused,
    };

    // Delicate speciation harmonic chord when a newly branched clade establishes itself.
    if (
      speciationHue >= 0 &&
      this.enabled &&
      !paused &&
      this.ctx.state === "running" &&
      t - this.lastSpeciationSoundTime > 4.5
    ) {
      this.lastSpeciationSoundTime = t;
      this.speciationChime(speciationHue);
    }

    // Slow autonomous LFOs (~70 s and ~125 s) + ~0.1 Hz calm breathing swell.
    const lfoA = 0.5 + 0.5 * Math.sin(t * 0.089);
    const lfoB = 0.5 + 0.5 * Math.sin(t * 0.051 + 1.7);
    const breath = 0.5 + 0.5 * Math.sin(t * BREATH_RATE);
    const padBreath = 0.86 + 0.14 * breath;

    // Harmonic mood blend: high diversity + health leans luminous D Lydian;
    // high predation or crowding leans deeper D Dorian.
    const dorianTilt = Math.min(Math.max(predation * 0.6 + crowding * 0.5 - diversity * 0.35, 0), 1);
    const useDorian = dorianTilt > 0.42;
    const padMidi = useDorian ? PAD_MIDI_DORIAN : PAD_MIDI_LYDIAN;

    // Lineage pad voices track the on-screen colour palette.
    const activeScale = paused ? 0.32 : 1.0;
    for (let i = 0; i < 6; i++) {
      const share = features[2 + i] || 0;
      const targetFreq = midiToHz(padMidi[i]);
      this.padVoices[i].o1.frequency.setTargetAtTime(targetFreq, t, 1.4);
      this.padVoices[i].o2.frequency.setTargetAtTime(targetFreq, t, 1.4);
      const voiceLevel = 0.085 * popLevel * Math.pow(share, 0.72) * padBreath * activeScale;
      this.padVoices[i].gain.gain.setTargetAtTime(voiceLevel, t, 0.45);
    }

    // Pad warmth filter & gentle vocal resonance.
    const padCutoff = Math.min(Math.max(260 + 1350 * health * (0.35 + 0.65 * zoomNorm) + 320 * lfoA, 180), 2200);
    this.padLp.frequency.setTargetAtTime(padCutoff, t, 0.55);
    this.padLp.Q.setTargetAtTime(0.75 + 1.3 * lfoA + 0.9 * crowding, t, 0.6);

    // Whole-mix brightness tracks zoom + health, breathing gently.
    const masterCutoff = Math.min(Math.max(680 + 2800 * (0.4 * health + 0.45 * zoomNorm + 0.15 * activity), 450), 4200);
    this.masterLp.frequency.setTargetAtTime(masterCutoff * (0.93 + 0.07 * breath), t, 0.45);
    this.breathGain.gain.setTargetAtTime(0.91 + 0.09 * breath, t, 0.35);

    // Sub-bass body, ocean-current bed, shimmer, and plankton sparkle.
    this.subGain.gain.setTargetAtTime((paused ? 0.04 : 0.14 * popLevel) * padBreath, t, 0.5);
    this.noiseGain.gain.setTargetAtTime(
      paused ? 0.012 : Math.min(0.022 + 0.045 * activity + 0.015 * lfoB, 0.095),
      t,
      0.55,
    );
    this.shimmerGain.gain.setTargetAtTime(
      paused ? 0.0 : Math.min(0.02 + 0.075 * diversity + 0.045 * zoomNorm + 0.02 * lfoB, 0.15),
      t,
      0.6,
    );
    this.sparkleGain.gain.setTargetAtTime(
      paused ? 0.0 : Math.min((0.01 + 0.045 * popLevel + 0.03 * health + 0.015 * lfoA) * (0.5 + 0.5 * zoomNorm), 0.10),
      t,
      0.6,
    );

    // Space sends breathe slowly over minutes.
    this.reverbWet.gain.setTargetAtTime(0.46 + 0.22 * (1 - zoomNorm) + 0.16 * lfoB, t, 0.7);
    this.delayWet.gain.setTargetAtTime(0.16 + 0.14 * activity + 0.06 * lfoA, t, 0.7);
    this.delayFeedback.gain.setTargetAtTime(0.36 + 0.18 * (1 - crowding) + 0.08 * lfoA, t, 0.7);

    // Look-ahead generative note scheduling on the audio clock.
    if (this.enabled && !paused && this.ctx.state === "running") {
      this._scheduleAhead(t, useDorian);
    } else if (this.nextNoteTime < t) {
      this.nextNoteTime = t + 0.2;
    }
  }

  _scheduleAhead(now, useDorian) {
    if (this.nextNoteTime < now) {
      this.nextNoteTime = now + 0.08;
    }
    const horizon = now + LOOKAHEAD_SEC;
    const f = this.lastFeatures;
    const scale = useDorian ? DORIAN_SCALE : LYDIAN_SCALE;
    const stepSec = Math.max(0.75, 1.38 - 0.55 * f.activity);

    let steps = 0;
    while (this.nextNoteTime < horizon && steps < MAX_STEPS_PER_UPDATE) {
      const when = this.nextNoteTime;
      const density = Math.min(0.08 + 0.26 * f.activity + 0.14 * Math.min(f.pop / 500, 1) + 0.12 * f.predation + 0.08 * f.diversity, 0.56);
      if (Math.random() < density) {
        this._spawnGenerativeNote(when, scale, f);
      }
      this.nextNoteTime = when + stepSec;
      steps++;
    }
  }

  _spawnGenerativeNote(when, scale, f) {
    const now = this.ctx.currentTime;
    this.activeEnds = this.activeEnds.filter((end) => end > now);
    if (this.activeEnds.length >= MAX_POLYPHONY) return;

    this.noteStep++;
    const stepDelta = Math.floor(Math.random() * 5) - 2; // -2..+2
    this.degreeWalk = Math.max(-scale.length, Math.min(scale.length * 2, this.degreeWalk + stepDelta));
    const within = ((this.degreeWalk % scale.length) + scale.length) % scale.length;
    const octave = Math.floor(this.degreeWalk / scale.length);

    // Zooming in + evolved small/fast swarms lift register; larger evolved
    // leviathans resonate slightly deeper.
    const evoShift = Math.round((f.meanSpeed - f.meanSize) * 6);
    const registerShift = Math.round(12 * f.zoom - 4) + evoShift;
    let midi = Math.max(45, Math.min(86, 50 + scale[within] + octave * 12 + registerShift));
    let velocity = Math.min(0.10 + 0.16 * f.activity + 0.10 * f.health + 0.08 * Math.random(), 0.38);
    let duration = 2.4 + 2.6 * (1 - f.activity) + Math.random() * 1.4;
    let pan = (Math.random() * 2 - 1) * 0.72;

    // Occasional high bioluminescent octave sparkle on lively predation/diversity.
    if (Math.random() < 0.12 + 0.25 * f.predation + 0.14 * f.diversity) {
      midi = Math.min(midi + 12, 91);
      velocity *= 0.6;
      duration *= 0.68;
      pan = -pan;
    }

    const wave = this.noteStep % 3 === 0 ? "triangle" : "sine";
    this._triggerChorusNote(when, midiToHz(midi), velocity, duration, wave, pan);
  }

  // Dual-oscillator chorus tone with gentle pitch settle and legato attack/release.
  _triggerChorusNote(when, freq, velocity, duration, wave, panPos) {
    const ctx = this.ctx;
    const t0 = Math.max(when, ctx.currentTime + 0.008);
    const o1 = ctx.createOscillator();
    const o2 = ctx.createOscillator();
    o1.type = wave;
    o2.type = "sine";
    o1.frequency.setValueAtTime(freq * 0.996, t0);
    o1.frequency.linearRampToValueAtTime(freq, t0 + 0.16);
    o2.frequency.setValueAtTime(freq * 1.004, t0);
    o2.frequency.linearRampToValueAtTime(freq, t0 + 0.18);
    o2.detune.value = 6.5;

    const env = ctx.createGain();
    const attack = Math.min(duration * 0.42, 0.55);
    const peak = Math.max(velocity, 0.001);
    env.gain.setValueAtTime(0.0001, t0);
    env.gain.linearRampToValueAtTime(peak, t0 + attack);
    env.gain.exponentialRampToValueAtTime(0.0005, t0 + duration);

    const pan = ctx.createStereoPanner();
    pan.pan.value = Math.max(-0.9, Math.min(0.9, panPos));

    const o2Mix = ctx.createGain();
    o2Mix.gain.value = 0.5;
    o1.connect(env);
    o2.connect(o2Mix);
    o2Mix.connect(env);
    env.connect(pan);
    pan.connect(this.master);
    pan.connect(this.reverbIn);
    pan.connect(this.delayIn);

    const stopAt = t0 + duration + 0.08;
    this.activeEnds.push(stopAt);
    o1.start(t0);
    o2.start(t0 + 0.002);
    o1.stop(stopAt);
    o2.stop(stopAt);
  }

  // Water-drop harmonic chime when food is dropped at normalised (nx, ny).
  ping(nx, ny) {
    if (!this.enabled || this.ctx.state !== "running") return;
    const now = this.ctx.currentTime;
    const scale = [62, 66, 69, 73, 74, 78, 81]; // D4 F#4 A4 C#5 D5 F#5 A5 (D Lydian)
    const idx = Math.min(scale.length - 1, Math.max(0, Math.floor((1 - ny) * scale.length)));
    const pan = Math.max(-0.85, Math.min(0.85, nx * 2 - 1));
    this._triggerChorusNote(now + 0.008, midiToHz(scale[idx]), 0.22, 1.35, "triangle", pan);
    // Soft fifth shimmer echo slightly delayed
    this._triggerChorusNote(now + 0.09, midiToHz(scale[idx] + 7), 0.11, 1.65, "sine", pan * 0.7);
  }

  // Shimmering ascending Lydian bloom chord when seeding life (`bloom_at` / Bloom).
  bloomChime(nx = 0.5, ny = 0.5) {
    if (!this.enabled || this.ctx.state !== "running") return;
    const now = this.ctx.currentTime;
    const base = 57 + Math.round((1 - ny) * 7);
    const intervals = [0, 4, 7, 11, 14];
    const basePan = Math.max(-0.6, Math.min(0.6, nx * 2 - 1));
    intervals.forEach((semi, i) => {
      const spreadPan = Math.max(-0.85, Math.min(0.85, basePan + (i - 2) * 0.18));
      this._triggerChorusNote(
        now + 0.01 + i * 0.065,
        midiToHz(base + semi),
        0.16 - i * 0.015,
        2.1 + i * 0.2,
        i % 2 === 0 ? "sine" : "triangle",
        spreadPan,
      );
    });
  }

  // Crystalline harmonic triad when a newly branched clade crosses viability.
  speciationChime(hue = 0.5) {
    if (!this.enabled || this.ctx.state !== "running") return;
    const now = this.ctx.currentTime;
    const sector = Math.min(5, Math.max(0, Math.floor(hue * 6)));
    const roots = [62, 64, 66, 69, 71, 73]; // D4 E4 F#4 A4 B4 C#5
    const root = roots[sector];
    const pan = (sector / 5) * 1.1 - 0.55;
    [0, 7, 14].forEach((semi, i) => {
      this._triggerChorusNote(
        now + 0.02 + i * 0.09,
        midiToHz(root + semi),
        0.13 - i * 0.02,
        2.6,
        i === 0 ? "triangle" : "sine",
        pan + (i - 1) * 0.16,
      );
    });
  }

  // Distinct musical cues for ecological selection shocks (0=Famine, 1=Predators, 2=Mutagen, 3=Bloom).
  shockCue(kind) {
    if (!this.enabled || this.ctx.state !== "running") return;
    const now = this.ctx.currentTime;
    if (kind === 0) {
      // Famine: hollow descending fifth
      this._triggerChorusNote(now + 0.01, midiToHz(57), 0.18, 2.4, "sine", -0.25);
      this._triggerChorusNote(now + 0.16, midiToHz(50), 0.20, 2.8, "sine", 0.25);
    } else if (kind === 1) {
      // Predator wave: low Dorian fifth pulse
      this._triggerChorusNote(now + 0.01, midiToHz(45), 0.22, 1.9, "triangle", -0.3);
      this._triggerChorusNote(now + 0.08, midiToHz(53), 0.16, 2.1, "triangle", 0.3);
    } else if (kind === 2) {
      // Mutagen pulse: shimmering Lydian #4 arpeggio
      [62, 68, 73, 78].forEach((m, i) => {
        this._triggerChorusNote(now + 0.01 + i * 0.07, midiToHz(m), 0.14, 1.9, "sine", (i - 1.5) * 0.35);
      });
    } else {
      this.bloomChime(0.5, 0.5);
    }
  }

  // Deep gentle tidal sigh on Cull (non-startling, dissolves into reverb).
  cullSigh() {
    if (!this.enabled || this.ctx.state !== "running") return;
    const ctx = this.ctx;
    const t0 = ctx.currentTime + 0.01;
    const osc = ctx.createOscillator();
    osc.type = "sine";
    osc.frequency.setValueAtTime(midiToHz(45), t0);
    osc.frequency.exponentialRampToValueAtTime(midiToHz(33), t0 + 1.4);
    const env = ctx.createGain();
    env.gain.setValueAtTime(0.0001, t0);
    env.gain.linearRampToValueAtTime(0.24, t0 + 0.25);
    env.gain.exponentialRampToValueAtTime(0.0005, t0 + 1.8);
    osc.connect(env);
    env.connect(this.master);
    env.connect(this.reverbIn);
    osc.start(t0);
    osc.stop(t0 + 1.9);
  }
}
