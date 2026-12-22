// Evo soundscape engine: turns the score into sound, entirely in Web Audio.
//
// Signal path:
//   stage (band, pad, cues) ─┬─ dry ────────────────┐
//                            ├─ echo (tempo-synced) ┤
//                            └─ hall (convolver) ───┴─ tone ─ glue compressor ─ limiter ─ ceiling ─ volume
//   water bed (filtered noise + bubbles) ─ tone
//
// The engine owns timing (a look-ahead scheduler on the score's eighth-note grid), space and
// loudness. `score.js` decides what is played; `instruments.js` decides how it sounds.

import { seededRandom } from "./motifs.js?v=dev";
import { Score, STEPS_PER_BAR } from "./score.js?v=dev";
import { Stage } from "./stage.js?v=dev";
import { bass, bubble, clack, collapse, INSTRUMENTS, pad, sting } from "./instruments.js?v=dev";

const LOOKAHEAD_SEC = 0.4;
const START_DELAY_SEC = 0.12;
const MAX_VOICES = 26;
const CUE_HEADROOM = 6;
// A family's tune before and after a leap is played on the vibraphone, with a breath between.
const TUNE_INSTRUMENT = 3;
const TUNE_GAP_STEPS = 3;
const ECHO_CLEAR_SEC = 3;
const HALL_SEC = 7.5;

// Colour of the water in each habitat: bed level, pad brightness, hall wetness, echo share.
const WATER = [
  { bed: 0.8, light: 1.0, hall: 0.8, echo: 0.34, bubbles: 0.3 },
  { bed: 1.2, light: 0.35, hall: 1.1, echo: 0.26, bubbles: 0.12 },
  { bed: 0.7, light: 0.75, hall: 1.0, echo: 0.34, bubbles: 0.16 },
  { bed: 1.0, light: 0.6, hall: 0.85, echo: 0.24, bubbles: 0.7 },
];

// Positions in the 35-float vector from `WebSimulation::audio_features()`.
const F = {
  population: 0, speed: 8, bites: 9, photo: 12, jaw: 15, eventPan: 18, lysis: 21, deflect: 22, depth: 23, solar: 24, mutagen: 25, venom: 28,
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

/** Gentle tape-style rounding, near unity for quiet signals. */
function tapeCurve() {
  const drive = 1.5;
  return Float32Array.from({ length: 2049 }, (_, i) => Math.tanh(drive * (i / 1024 - 1)) / drive);
}

export class AudioEngine {
  /** @param {Score} [score] the score to perform, shared so it can learn tunes before sound is on */
  constructor(score = new Score()) {
    this.score = score;
    this.volume = 0.5;
    this.enabled = false;
    this.suspended = false;
    this.transition = 0;
    this.habitatMode = 0;
    this.view = { zoom: 1.2, cameraX: 0, halfWorld: 400 };
    this.voiceEnds = [];
    this.sung = [];
    this.tunesUntil = 0;
    this.tuneStrip = null;
    this.branch = null;
    this.cueAt = {};
    this.solo = null;
    this.nextStepTime = 0;
    this.nextBubbleTime = 0;
    this.buildGraph();
    this.setHabitat(0);
  }

  buildGraph() {
    // An iPhone's silent switch mutes web audio unless the page says it is playing music.
    if (navigator.audioSession) navigator.audioSession.type = "playback";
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

    this.mix = gain(0.8);
    this.hallSend = gain(0.9);
    this.echoSend = gain(0.25);

    const hall = ctx.createConvolver();
    hall.buffer = hallImpulse(ctx);
    const preDelay = ctx.createDelay(0.1);
    preDelay.delayTime.value = 0.028;
    this.hallSend.connect(preDelay).connect(biquad("highpass", 140, 0.6)).connect(hall).connect(biquad("lowpass", 1900, 0.5)).connect(this.mix);

    // Two cross-fed delays bounce each note across the stereo field on the beat.
    this.echoL = ctx.createDelay(2);
    this.echoR = ctx.createDelay(2);
    const merger = ctx.createChannelMerger(2);
    const toneL = biquad("lowpass", 1600, 0.4);
    const toneR = biquad("lowpass", 1350, 0.4);
    this.echoSend.connect(biquad("highpass", 260, 0.5)).connect(this.echoL);
    this.echoL.connect(toneL).connect(gain(0.42)).connect(this.echoR);
    this.echoR.connect(toneR).connect(gain(0.36)).connect(this.echoL);
    toneL.connect(merger, 0, 0);
    toneR.connect(merger, 0, 1);
    merger.connect(this.mix);
    merger.connect(gain(0.3)).connect(this.hallSend);

    this.stage = this.newStage();
    this.buildWater(gain, biquad);

    const tape = ctx.createWaveShaper();
    tape.curve = tapeCurve();
    tape.oversample = "2x";
    // The whole mix opens and closes about six times a minute.
    const tone = biquad("lowpass", 2600, 0.4);
    const breath = ctx.createOscillator();
    breath.frequency.value = 0.1;
    breath.connect(gain(220)).connect(tone.frequency);
    breath.start();
    const glue = ctx.createDynamicsCompressor();
    glue.threshold.value = -20;
    glue.knee.value = 14;
    glue.ratio.value = 1.8;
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
      .connect(tape)
      .connect(biquad("peaking", 950, 0.85, -3))
      .connect(tone)
      .connect(glue)
      .connect(limiter)
      .connect(ceiling)
      .connect(this.output)
      .connect(ctx.destination);
  }

  newStage() {
    return new Stage(this.ctx, { mix: this.mix, hall: this.hallSend, echo: this.echoSend });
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
    const swellDepth = gain(60);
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

  /** The band bows out over the old water, and the new music begins a bar later. */
  setHabitat(mode) {
    this.habitatMode = WATER[mode] ? mode : 0;
    this.water = WATER[this.habitatMode];
    this.score.setHabitat(this.habitatMode);
    const now = this.ctx.currentTime;
    this.stage.bow();
    this.stage = this.newStage();
    this.voiceEnds = [];
    this.sung = [];
    this.tunesUntil = 0;
    // The very first music has nothing to follow, so it starts at once.
    this.nextStepTime = now && now + STEPS_PER_BAR * this.score.stepSec;
    // Retune the echo once it has emptied, or the old notes would slide in pitch.
    for (const echo of [this.echoL, this.echoR]) {
      echo.delayTime.cancelScheduledValues(now);
      echo.delayTime.setValueAtTime(this.score.stepSec * 1.5, now && now + ECHO_CLEAR_SEC);
    }
    glide(this.hallSend.gain, this.water.hall, now, 0.6);
    glide(this.echoSend.gain, this.water.echo, now, 0.6);
  }

  /** A new world: forget its lineages and their tunes. */
  reset() {
    this.score.reset();
    this.branch = null;
    this.stopTunes();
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
  update(features, chorus, { zoom = 1.2, paused = false, cameraX = 0, halfWorld = 400, night = 0, dimmed = false } = {}) {
    this.view = { zoom, cameraX, halfWorld };
    const ctx = this.ctx;
    if (!this.enabled || this.suspended || ctx.state !== "running") return;
    const f = (i) => (Number.isFinite(features?.[i]) ? features[i] : 0);
    const now = ctx.currentTime;

    const tension = clamp01(
      f(F.jaw) * 2.4 + f(F.bites) * 0.25 + f(F.mutagen) * 0.4 + (dimmed ? 0.25 : 0.1) - f(F.photo) * 0.35
    );
    this.score.listen(chorus, tension, this.solo, night);
    this.light = this.water.light * (0.45 + 0.55 * f(F.solar)) * (1 - 0.35 * f(F.depth));

    glide(this.bedLevel.gain, 0.052 * this.water.bed, now, 1.2);
    glide(this.bedTone.frequency, 170 + 260 * this.light + 220 * f(F.speed), now, 1.2);

    this.voiceEnds = this.voiceEnds.filter((end) => end > now);
    if (!paused && now >= this.tunesUntil && !this.score.isHushed()) this.answerEvents(f, now);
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

  /** Play tunes one after another while the lineages hold back. Returns when each starts and ends, in ms. */
  playTunes(motifs) {
    if (!this.ready("tunes", 0)) return null;
    this.stopTunes();
    const { play, space } = INSTRUMENTS[TUNE_INSTRUMENT];
    const step = this.score.stepSec;
    const begin = this.ctx.currentTime;
    this.tuneStrip = this.place(0, space, 0.8);
    let at = this.nextBeat();
    const spans = motifs.map((motif) => {
      const start = at;
      motif.forEach((degree, i) => {
        if (degree === null) return;
        const midi = this.score.cueMidi(degree);
        this.track(play(this.kit(), this.tuneStrip, start + i * step, midi, i ? 0.52 : 0.66, step * 1.4));
      });
      at += (motif.length + TUNE_GAP_STEPS) * step;
      return [start, at - step].map((t) => (t - begin) * 1000);
    });
    this.tunesUntil = at;
    this.stage.lean(this.nextStepTime, at - this.nextStepTime);
    return spans;
  }

  /** Let the lineages play again, fading any tune still sounding. */
  stopTunes() {
    this.tunesUntil = 0;
    if (this.tuneStrip) glide(this.tuneStrip.gain, 0, this.ctx.currentTime, 0.12);
    this.tuneStrip = null;
  }

  perform(event, time, paused) {
    const isOpen = !paused && time >= this.tunesUntil;
    if (event.type === "pad") {
      if (isOpen && this.score.branch) this.branch = { time, ...this.score.branch };
      pad(this.kit(), this.stage.pad, time, event.midis, event.seconds, this.light ?? 0.6, event.level);
    } else if (event.type === "bass") {
      bass(this.kit(), this.stage.dry, time, event.midi, event.seconds, 0.14);
    } else if (isOpen && this.voiceEnds.length < MAX_VOICES - CUE_HEADROOM) {
      this.performNote(event, time + Math.random() * 0.014);
    }
  }

  performNote(event, time) {
    const instrument = INSTRUMENTS[event.instrument];
    const out = this.place(event.x === null ? 0 : this.worldToPan(event.x) * 0.6, instrument.space, 0.62);
    this.track(instrument.play(this.kit(), out, time, event.midi, event.velocity, event.seconds));
    if (event.lead) this.stage.lean(time, event.seconds);
    this.sung.push({ time, id: event.singerId, cladeId: event.cladeId, strength: event.velocity });
  }

  /** The branch whose tunes have just begun to sound, once, so the page can say so. */
  takeBranch() {
    if (!this.branch || this.branch.time > this.ctx.currentTime) return null;
    const { branch } = this;
    this.branch = null;
    return branch;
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
    panner.connect(this.stage.dry);
    panner.connect(wet);
    wet.connect(this.stage.wet);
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

  playCue(instrument, steps, { pan = 0, velocity = 0.5, base = 60, spacing = 1, when = this.nextBeat() } = {}) {
    const { play, space } = INSTRUMENTS[instrument];
    const gap = spacing * this.score.stepSec;
    steps.forEach((step, i) => {
      const out = this.place(pan, space, 0.6);
      const strength = velocity * (1 - i * 0.06);
      this.track(play(this.kit(), out, when + i * gap, this.score.cueMidi(step, base), strength, gap * 1.4));
    });
  }

  answerEvents(f, now) {
    const pan = f(F.eventPan) * 0.8;
    const cue = (name, index, gap, play) => {
      if (f(index) > 0.02 && this.ready(name, gap)) play(clamp01(f(index)));
    };
    cue("death", F.lysis, 9, (v) =>
      this.track(collapse(this.kit(), this.place(pan, 0.4), now + 0.01, 0.24 + 0.24 * v))
    );
    cue("deflect", F.deflect, 3, (v) =>
      this.track(clack(this.kit(), this.place(pan, 0.25), now + 0.01, 0.4 + 0.4 * v))
    );
    cue("venom", F.venom, 5, (v) =>
      this.track(sting(this.kit(), this.place(pan, 0.5), now + 0.01, this.score.cueMidi(3), 0.4 + 0.4 * v))
    );
    cue("courtship", F.mating, 90, () => {
      const when = this.nextBeat();
      this.playCue(1, [2, 3], { pan: pan - 0.2, velocity: 0.42, spacing: 6, when });
      this.playCue(1, [0, 1], { pan: pan + 0.2, velocity: 0.36, spacing: 6, when });
    });
    cue("spores", F.spores, 4, () => {
      for (let i = 0; i < 4; i++) this.oneBubble(now + 0.02 + i * 0.05, pan, 360 + Math.random() * 340, 0.03);
    });
  }

  oneBubble(time, pan, hz, velocity) {
    this.track(bubble(this.kit(), this.place(pan, 0.3), time, hz, velocity));
  }

  scatterBubbles(time) {
    const pan = Math.random() * 1.6 - 0.8;
    const count = 1 + Math.floor(Math.random() * 4);
    let t = time;
    for (let i = 0; i < count; i++) {
      this.oneBubble(t, pan, 240 + Math.random() * 380, 0.014 + Math.random() * 0.014);
      t += 0.04 + Math.random() * 0.12;
    }
  }

  // --- Cues for the viewer's own actions ------------------------------------------------------

  /** Scattering food: single vibraphone notes. */
  feedChime(pan = 0) {
    if (this.ready("feed", 0.14)) this.playCue(3, [Math.floor(Math.random() * 5)], { pan, velocity: 0.4, when: this.ctx.currentTime + 0.01 });
  }

  /** A plankton bloom: an opening vibraphone arpeggio. */
  bloomChime(pan = 0) {
    if (this.ready("bloom", 0.8)) this.playCue(3, [0, 2, 3, 5], { pan, velocity: 0.44 });
  }

  /** Leaping ahead generations: the sequencer climbs. */
  burstChime() {
    if (this.ready("burst", 1)) this.playCue(2, [0, 1, 3, 2, 4, 3, 5, 7], { velocity: 0.6, base: 50, spacing: 0.5 });
  }

  /** Ancestors return: a slow, low flute call. */
  ancestorChime() {
    if (this.ready("ancestor", 1)) this.playCue(0, [0, 2, 1], { velocity: 0.7, base: 50, spacing: 4 });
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
      this.playCue(4, [2, 1, 0], { velocity: 0.8, base: 45, spacing: 4 });
    } else {
      this.playCue(3, [0, 2, 3, 5], { velocity: 0.46 });
    }
  }

  /** A selection pressure sweeps the tank. */
  cullPulse() {
    if (!this.ready("cull", 1)) return;
    this.track(collapse(this.kit(), this.place(0, 0.6), this.ctx.currentTime + 0.01, 1));
    this.playCue(4, [1, 0], { velocity: 0.8, base: 38, spacing: 4 });
  }
}
