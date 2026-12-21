// Evo soundscape engine: turns the score into sound, entirely in Web Audio.
//
// Signal path:
//   instruments ─┬─ dry ───────────────┐
//                ├─ echo (tempo-synced)┤
//                └─ hall (convolver) ──┴─ tone ─ glue compressor ─ limiter ─ ceiling ─ volume
//   water bed (filtered noise + bubbles) ─ tone
//
// The engine owns timing (a look-ahead scheduler on the score's eighth-note grid), space and
// loudness. `score.js` decides what is played; `instruments.js` decides how it sounds.

import { Score, seededRandom } from "./score.js?v=dev";
import { bass, bubble, clack, collapse, INSTRUMENTS, pad, sting } from "./instruments.js?v=dev";

const LOOKAHEAD_SEC = 0.4;
const START_DELAY_SEC = 0.12;
const MAX_VOICES = 26;
const CUE_HEADROOM = 6;
const HALL_SEC = 4.2;

// Colour of the water in each habitat: bed level, pad brightness, hall wetness, echo share.
const WATER = [
  { bed: 0.9, light: 1.0, hall: 0.8, echo: 0.24, bubbles: 0.8 },
  { bed: 1.25, light: 0.42, hall: 1.15, echo: 0.3, bubbles: 0.35 },
  { bed: 0.75, light: 0.8, hall: 1.05, echo: 0.34, bubbles: 0.4 },
  { bed: 1.05, light: 0.62, hall: 0.7, echo: 0.22, bubbles: 1.8 },
];

// Positions in the 35-float vector from `WebSimulation::audio_features()`.
const F = {
  population: 0, speed: 8, bites: 9, photo: 12, jaw: 15, eventPan: 18, speciationHue: 19,
  divisions: 20, lysis: 21, deflect: 22, depth: 23, solar: 24, mutagen: 25, venom: 28,
  mating: 30, spores: 33,
};

const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
const clamp01 = (v) => (Number.isFinite(v) ? clamp(v, 0, 1) : 0);

/** Glide a parameter to a target from wherever it is now. */
function glide(param, target, now, tau) {
  param.cancelScheduledValues(now);
  param.setValueAtTime(param.value, now);
  param.setTargetAtTime(target, now, tau);
}

function noiseBuffer(ctx, seconds, brown) {
  const buffer = ctx.createBuffer(1, Math.floor(ctx.sampleRate * seconds), ctx.sampleRate);
  const data = buffer.getChannelData(0);
  const rnd = seededRandom(brown ? 11 : 23);
  let last = 0;
  for (let i = 0; i < data.length; i++) {
    const white = rnd() * 2 - 1;
    last = brown ? (last + 0.02 * white) / 1.02 : white;
    data[i] = brown ? last * 3.2 : white * 0.7;
  }
  if (brown) {
    // Blend the tail into the head so the loop has no seam.
    const fade = Math.floor(ctx.sampleRate * 0.25);
    for (let i = 0; i < fade; i++) {
      const k = i / fade;
      const tail = data.length - fade + i;
      data[tail] = data[tail] * (1 - k) + data[i] * k;
    }
  }
  return buffer;
}

/** Decorrelated stereo tail that darkens as it decays, like a flooded cavern. */
function hallImpulse(ctx) {
  const length = Math.floor(ctx.sampleRate * HALL_SEC);
  const buffer = ctx.createBuffer(2, length, ctx.sampleRate);
  for (let ch = 0; ch < 2; ch++) {
    const data = buffer.getChannelData(ch);
    const rnd = seededRandom(101 + ch * 37);
    let low = 0;
    for (let i = 0; i < length; i++) {
      const t = i / length;
      const damping = 0.62 - 0.52 * Math.sqrt(t);
      low += (rnd() * 2 - 1 - low) * damping;
      data[i] = low * Math.exp(-6.6 * t) * Math.min(1, i / (ctx.sampleRate * 0.012));
    }
  }
  return buffer;
}

/** Unity below 0.8, then a smooth bend that never exceeds 0.95. */
function ceilingCurve() {
  const curve = new Float32Array(2049);
  for (let i = 0; i < curve.length; i++) {
    const x = i / 1024 - 1;
    const a = Math.abs(x);
    curve[i] = Math.sign(x) * (a < 0.8 ? a : 0.8 + 0.15 * Math.tanh((a - 0.8) / 0.15));
  }
  return curve;
}

export class AudioEngine {
  constructor() {
    this.score = new Score();
    this.volume = 0.5;
    this.enabled = false;
    this.suspended = false;
    this.transition = 0;
    this.habitatMode = 0;
    this.view = { zoom: 1.2, cameraX: 0, halfWorld: 400 };
    this.voiceEnds = [];
    this.sung = [];
    this.cueAt = {};
    this.solo = null;
    this.nextStepTime = 0;
    this.nextBubbleTime = 0;
    this.buildGraph();
    this.setHabitat(0);
  }

  buildGraph() {
    const Ctx = window.AudioContext || window.webkitAudioContext;
    const ctx = new Ctx({ latencyHint: "interactive" });
    this.ctx = ctx;
    this.noise = noiseBuffer(ctx, 2, false);
    const gain = (value) => {
      const g = ctx.createGain();
      g.gain.value = value;
      return g;
    };
    const biquad = (type, hz, q, db = 0) => {
      const f = ctx.createBiquadFilter();
      f.type = type;
      f.frequency.value = hz;
      f.Q.value = q;
      f.gain.value = db;
      return f;
    };

    this.mix = gain(1.0);
    this.padBus = gain(1.0);
    this.hallSend = gain(0.9);
    this.echoSend = gain(0.25);

    const hall = ctx.createConvolver();
    hall.buffer = hallImpulse(ctx);
    const preDelay = ctx.createDelay(0.1);
    preDelay.delayTime.value = 0.028;
    this.hallSend.connect(preDelay).connect(biquad("highpass", 180, 0.6)).connect(hall).connect(this.mix);

    // Two cross-fed delays bounce each note across the stereo field on the beat.
    this.echoL = ctx.createDelay(2);
    this.echoR = ctx.createDelay(2);
    const merger = ctx.createChannelMerger(2);
    const toneL = biquad("lowpass", 2400, 0.4);
    const toneR = biquad("lowpass", 1900, 0.4);
    this.echoSend.connect(biquad("highpass", 260, 0.5)).connect(this.echoL);
    this.echoL.connect(toneL).connect(gain(0.46)).connect(this.echoR);
    this.echoR.connect(toneR).connect(gain(0.42)).connect(this.echoL);
    toneL.connect(merger, 0, 0);
    toneR.connect(merger, 0, 1);
    merger.connect(this.mix);
    merger.connect(gain(0.3)).connect(this.hallSend);

    this.padBus.connect(this.mix);
    this.padBus.connect(gain(0.55)).connect(this.hallSend);
    this.buildWater(gain, biquad);

    const glue = ctx.createDynamicsCompressor();
    glue.threshold.value = -20;
    glue.knee.value = 14;
    glue.ratio.value = 2.4;
    glue.attack.value = 0.03;
    glue.release.value = 0.35;
    const limiter = ctx.createDynamicsCompressor();
    limiter.threshold.value = -4;
    limiter.knee.value = 3;
    limiter.ratio.value = 20;
    limiter.attack.value = 0.002;
    limiter.release.value = 0.12;
    const ceiling = ctx.createWaveShaper();
    ceiling.curve = ceilingCurve();
    this.output = gain(0);
    this.mix
      .connect(biquad("highpass", 28, 0.6))
      .connect(biquad("peaking", 320, 0.8, -2))
      .connect(biquad("highshelf", 5200, 0.6, 2.5))
      .connect(glue)
      .connect(limiter)
      .connect(ceiling)
      .connect(this.output)
      .connect(ctx.destination);
  }

  /** Endless water: a dark brown-noise bed that swells slowly and brightens with movement. */
  buildWater(gain, biquad) {
    const ctx = this.ctx;
    const source = ctx.createBufferSource();
    source.buffer = noiseBuffer(ctx, 9, true);
    source.loop = true;
    this.bedTone = biquad("lowpass", 420, 0.5);
    this.bedLevel = gain(0.05);
    const swell = ctx.createOscillator();
    swell.frequency.value = 0.07;
    const swellDepth = gain(120);
    swell.connect(swellDepth).connect(this.bedTone.frequency);
    source.connect(this.bedTone).connect(this.bedLevel).connect(this.mix);
    source.start();
    swell.start();
  }

  // --- Lifecycle -------------------------------------------------------------------------

  async setEnabled(on) {
    this.enabled = !!on;
    await this.settle(on ? 0.5 : 0.12);
  }

  async setSuspended(suspended) {
    if (this.suspended === !!suspended) return;
    this.suspended = !!suspended;
    await this.settle(suspended ? 0.05 : 0.25);
  }

  /** Bring the hardware and master volume in line with `enabled` and `suspended`. */
  async settle(tau) {
    const ctx = this.ctx;
    if (ctx.state === "closed") return;
    const turn = ++this.transition;
    if (this.enabled && !this.suspended) {
      if (ctx.state !== "running") await ctx.resume().catch(() => {});
      if (turn !== this.transition || ctx.state !== "running") return;
      this.nextStepTime = Math.max(this.nextStepTime, ctx.currentTime + START_DELAY_SEC);
      glide(this.output.gain, this.volume, ctx.currentTime, tau);
      return;
    }
    glide(this.output.gain, 0, ctx.currentTime, tau);
    setTimeout(() => {
      if (turn === this.transition && ctx.state === "running") ctx.suspend().catch(() => {});
    }, tau * 5000);
  }

  setVolume(level) {
    this.volume = clamp01(level);
    if (this.enabled && !this.suspended) glide(this.output.gain, this.volume, this.ctx.currentTime, 0.08);
  }

  setHabitat(mode) {
    this.habitatMode = WATER[mode] ? mode : 0;
    this.water = WATER[this.habitatMode];
    this.score.setHabitat(this.habitatMode);
    const now = this.ctx.currentTime;
    const eighth = this.score.stepSec;
    this.echoL.delayTime.setTargetAtTime(eighth * 1.5, now, 0.05);
    this.echoR.delayTime.setTargetAtTime(eighth, now, 0.05);
    glide(this.hallSend.gain, this.water.hall, now, 0.6);
    glide(this.echoSend.gain, this.water.echo, now, 0.6);
  }

  /** A new world: forget its lineages and their tunes. */
  reset() {
    this.score.reset();
    this.sung.length = 0;
    this.solo = null;
  }

  // --- Listening to the world --------------------------------------------------------------

  worldToPan(worldX) {
    const halfSpan = Math.max(40, this.view.halfWorld / Math.max(0.25, this.view.zoom));
    return clamp((worldX - this.view.cameraX) / halfSpan, -0.9, 0.9);
  }

  /** The inspected creature takes the solo while everyone else plays more quietly. */
  setSolo(creature) {
    this.solo = creature;
  }

  /** Poll the world: retune the water and score, answer events, and schedule ahead. */
  update(features, chorus, { zoom = 1.2, paused = false, cameraX = 0, halfWorld = 400 } = {}) {
    this.view = { zoom, cameraX, halfWorld };
    const ctx = this.ctx;
    if (!this.enabled || this.suspended || ctx.state !== "running") return;
    const f = (i) => (Number.isFinite(features?.[i]) ? features[i] : 0);
    const now = ctx.currentTime;

    const tension = clamp01(
      f(F.jaw) * 2.4 + f(F.bites) * 0.25 + f(F.mutagen) * 0.4 + (1 - f(F.solar)) * 0.25 - f(F.photo) * 0.35
    );
    this.score.listen(chorus, tension, this.solo);
    this.light = this.water.light * (0.45 + 0.55 * f(F.solar)) * (1 - 0.35 * f(F.depth));

    glide(this.bedLevel.gain, 0.052 * this.water.bed, now, 1.2);
    glide(this.bedTone.frequency, 260 + 420 * this.light + 380 * f(F.speed), now, 1.2);

    this.voiceEnds = this.voiceEnds.filter((end) => end > now);
    if (!paused) this.answerEvents(f, now);
    this.schedule(now, paused, f(F.population));
  }

  schedule(now, paused, population) {
    // After a stall, skip the missed beats rather than rushing to catch up.
    if (this.nextStepTime < now) this.nextStepTime = now + 0.05;
    while (this.nextStepTime < now + LOOKAHEAD_SEC) {
      for (const event of this.score.advance()) this.perform(event, this.nextStepTime, paused);
      this.nextStepTime += this.score.stepSec;
    }
    if (this.nextBubbleTime < now) {
      const rate = this.water.bubbles * (0.3 + Math.min(1, population / 120));
      this.nextBubbleTime = now + (0.4 + Math.random() * 2.2) / rate;
      if (!paused) this.scatterBubbles(now + 0.02);
    }
  }

  perform(event, time, paused) {
    if (event.type === "chord") {
      pad(this.kit(), this.padBus, time, event.midis, event.seconds, this.light ?? 0.6);
    } else if (event.type === "bass") {
      bass(this.kit(), this.mix, time, event.midi, 0.5);
    } else if (!paused && this.voiceEnds.length < MAX_VOICES - CUE_HEADROOM) {
      const instrument = INSTRUMENTS[event.instrument];
      const human = time + Math.random() * 0.014;
      const seconds = event.beats * this.score.stepSec * 2;
      const out = this.place(this.worldToPan(event.x) * 0.8, instrument.space, 0.62);
      this.track(instrument.play(this.kit(), out, human, event.midi, event.velocity, seconds));
      this.sung.push({ time: human, id: event.singerId, cladeId: event.cladeId, strength: event.velocity });
    }
  }

  /** Creatures whose notes have sounded since the last call, for lighting them up. */
  takeSung() {
    const now = this.ctx.currentTime;
    const heard = this.sung.filter((s) => s.time <= now);
    if (heard.length) this.sung = this.sung.filter((s) => s.time > now);
    return heard;
  }

  /** Lineages currently playing, with the instrument each one has. */
  ensemble() {
    return this.score.ensemble().map((part) => ({
      ...part,
      instrument: INSTRUMENTS[part.instrument].name,
    }));
  }

  // --- Voices ------------------------------------------------------------------------------

  kit() {
    return { ctx: this.ctx, noise: this.noise };
  }

  track(end) {
    this.voiceEnds.push(end);
    return end;
  }

  /** A panned strip feeding the dry mix, hall and echo. */
  place(pan, space, level = 1) {
    const ctx = this.ctx;
    const strip = ctx.createGain();
    strip.gain.value = level;
    const panner = ctx.createStereoPanner();
    panner.pan.value = clamp(pan, -1, 1);
    const wet = ctx.createGain();
    wet.gain.value = space;
    strip.connect(panner);
    panner.connect(this.mix);
    panner.connect(wet);
    wet.connect(this.hallSend);
    wet.connect(this.echoSend);
    return strip;
  }

  /** Time of the next eighth-note at least a moment away, so cues land on the beat. */
  nextBeat() {
    const now = this.ctx.currentTime + 0.02;
    const step = this.score.stepSec;
    const steps = Math.floor((this.nextStepTime - now) / step);
    return Math.max(now, this.nextStepTime - Math.max(0, steps) * step);
  }

  /** Allow a cue at most once per `gap` seconds, and only while voices are free. */
  ready(name, gap) {
    const ctx = this.ctx;
    if (!this.enabled || this.suspended || ctx.state !== "running") return false;
    if (this.voiceEnds.length >= MAX_VOICES) return false;
    if (ctx.currentTime < (this.cueAt[name] ?? 0)) return false;
    this.cueAt[name] = ctx.currentTime + gap;
    return true;
  }

  playCue(instrument, steps, { pan = 0, velocity = 0.5, octave = 24, spacing = 1, when = this.nextBeat() } = {}) {
    const { play, space } = INSTRUMENTS[instrument];
    steps.forEach((step, i) => {
      const out = this.place(pan, space, 0.6);
      const time = when + i * spacing * this.score.stepSec;
      this.track(play(this.kit(), out, time, this.score.cueMidi(step, octave), velocity * (1 - i * 0.06), 0.5));
    });
  }

  answerEvents(f, now) {
    const pan = f(F.eventPan) * 0.8;
    const cue = (name, index, gap, play) => {
      if (f(index) > 0.02 && this.ready(name, gap)) play(clamp01(f(index)));
    };
    cue("birth", F.divisions, 1.4, (v) =>
      this.playCue(1, [4, 6], { pan, velocity: 0.2 + 0.2 * v, spacing: 0.5 })
    );
    cue("death", F.lysis, 4.5, (v) =>
      this.track(collapse(this.kit(), this.place(pan, 0.4), now + 0.01, 0.24 + 0.24 * v))
    );
    cue("deflect", F.deflect, 0.9, (v) =>
      this.track(clack(this.kit(), this.place(pan, 0.25), now + 0.01, 0.4 + 0.4 * v))
    );
    cue("venom", F.venom, 1.6, (v) =>
      this.track(sting(this.kit(), this.place(pan, 0.5), now + 0.01, this.score.cueMidi(3), 0.4 + 0.4 * v))
    );
    cue("courtship", F.mating, 3.2, () => {
      const when = this.nextBeat();
      this.playCue(3, [5, 7, 9], { pan: pan - 0.2, velocity: 0.3, when });
      this.playCue(3, [3, 5, 7], { pan: pan + 0.2, velocity: 0.24, when });
    });
    cue("spores", F.spores, 1.2, () => {
      for (let i = 0; i < 4; i++) this.oneBubble(now + 0.02 + i * 0.05, pan, 900 + Math.random() * 900, 0.04);
    });
    if (f(F.speciationHue) >= 0 && this.ready("speciation", 3)) {
      this.playCue(3, [0, 2, 4, 5, 7, 9], { pan, velocity: 0.42, spacing: 0.5 });
    }
  }

  oneBubble(time, pan, hz, velocity) {
    this.track(bubble(this.kit(), this.place(pan, 0.3), time, hz, velocity));
  }

  scatterBubbles(time) {
    const pan = Math.random() * 1.6 - 0.8;
    const count = 1 + Math.floor(Math.random() * 4);
    let t = time;
    for (let i = 0; i < count; i++) {
      this.oneBubble(t, pan, 320 + Math.random() * 900, 0.035 + Math.random() * 0.03);
      t += 0.04 + Math.random() * 0.12;
    }
  }

  // --- Cues for the viewer's own actions ------------------------------------------------------

  /** Scattering food: falling droplets. */
  feedChime(pan = 0) {
    if (this.ready("feed", 0.09)) this.playCue(1, [Math.floor(Math.random() * 6)], { pan, velocity: 0.34, when: this.ctx.currentTime + 0.01 });
  }

  /** A plankton bloom: an opening arpeggio. */
  bloomChime(pan = 0) {
    if (this.ready("bloom", 0.8)) this.playCue(1, [0, 2, 4, 5, 7], { pan, velocity: 0.44, spacing: 0.5 });
  }

  /** Leaping ahead generations: a long climb. */
  burstChime() {
    if (this.ready("burst", 1)) this.playCue(0, [-2, 0, 2, 4, 6, 8, 10], { velocity: 0.42, octave: 12, spacing: 0.5 });
  }

  /** Ancestors return: an old, low, open call. */
  ancestorChime() {
    if (this.ready("ancestor", 1)) this.playCue(2, [0, 2, 4], { velocity: 0.55, octave: 0, spacing: 2 });
  }

  /** Lab interventions, numbered as in `trigger_shock`: 0 dims the sun, 1 returns ancestors, 2 mutagen, 3 food. */
  shockCue(kind) {
    if (kind === 1) {
      this.ancestorChime();
      return;
    }
    if (!this.ready("shock", 0.8)) return;
    if (kind === 2) {
      const now = this.ctx.currentTime + 0.01;
      [0, 0.12, 0.27].forEach((d, i) =>
        this.track(sting(this.kit(), this.place(i * 0.5 - 0.5, 0.7), now + d, this.score.cueMidi(2 + i * 2), 0.8))
      );
    } else if (kind === 0) {
      this.playCue(4, [2, 1, 0], { velocity: 0.7, octave: 0, spacing: 2 });
    } else {
      this.playCue(1, [0, 2, 4, 5, 7], { velocity: 0.46, spacing: 0.5 });
    }
  }

  /** A selection pressure sweeps the tank. */
  cullPulse() {
    if (!this.ready("cull", 1)) return;
    this.track(collapse(this.kit(), this.place(0, 0.6), this.ctx.currentTime + 0.01, 1));
    this.playCue(4, [1, 0], { velocity: 0.6, octave: -12, spacing: 2 });
  }
}
