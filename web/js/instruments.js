// Synthesized instruments: every voice is built from oscillators and noise at note time.
//
// Each instrument returns the time its last source stops, which the engine uses for
// polyphony accounting. Sources free themselves once stopped.

import { midiToHz } from "./harmony.js?v=dev";

const SILENCE = 0.0001;

function envelope(ctx, time, attack, peak, decay, sustain = SILENCE) {
  const g = ctx.createGain();
  g.gain.setValueAtTime(SILENCE, time);
  g.gain.exponentialRampToValueAtTime(Math.max(peak, SILENCE), time + attack);
  g.gain.exponentialRampToValueAtTime(Math.max(sustain, SILENCE), time + attack + decay);
  return g;
}

function osc(ctx, type, hz, time, stop, detune = 0) {
  const o = ctx.createOscillator();
  o.type = type;
  o.frequency.setValueAtTime(hz, time);
  if (detune) o.detune.setValueAtTime(detune, time);
  o.start(time);
  o.stop(stop);
  return o;
}

function filter(ctx, type, hz, q = 0.7) {
  const f = ctx.createBiquadFilter();
  f.type = type;
  f.frequency.value = Math.min(hz, ctx.sampleRate * 0.45);
  f.Q.value = q;
  return f;
}

function partial(ctx, out, type, hz, time, attack, peak, decay) {
  if (hz > ctx.sampleRate * 0.42) return time;
  const stop = time + attack + decay + 0.03;
  osc(ctx, type, hz, time, stop).connect(envelope(ctx, time, attack, peak, decay)).connect(out);
  return stop;
}

function noiseBurst(ctx, noise, out, time, type, hz, q, attack, peak, decay) {
  const src = ctx.createBufferSource();
  src.buffer = noise;
  src.loop = true;
  const stop = time + attack + decay + 0.03;
  src.connect(filter(ctx, type, hz, q)).connect(envelope(ctx, time, attack, peak, decay)).connect(out);
  src.start(time, Math.random());
  src.stop(stop);
  return stop;
}

/** The unsteady speed of a tape transport: slow wow, light flutter. Returns a cents signal. */
function tapeDrift(ctx, time, stop) {
  const drift = ctx.createGain();
  for (const [hz, cents] of [[0.55 + Math.random() * 0.3, 5], [6.1, 1.4]]) {
    const depth = ctx.createGain();
    depth.gain.value = cents;
    osc(ctx, "sine", hz, time, stop).connect(depth).connect(drift);
  }
  return drift;
}

/** Attack, gentle fade and release for held voices. A tape runs out after seven seconds. */
function heldEnvelope(ctx, time, seconds, attack, peak, release) {
  const hold = Math.min(Math.max(seconds * 0.92, attack + 0.3), 7);
  const env = ctx.createGain();
  env.gain.setValueAtTime(0, time);
  env.gain.linearRampToValueAtTime(peak, time + attack);
  env.gain.linearRampToValueAtTime(peak * 0.72, time + hold);
  env.gain.setTargetAtTime(0, time + hold, release / 4);
  return { env, stop: time + hold + release * 1.6 };
}

/** Filtered sequence voice: short soft gates under a low-resonance filter that never sits still. */
function sequencer({ ctx }, out, time, midi, vel) {
  const hz = midiToHz(midi);
  const gate = 0.17 + vel * 0.08;
  const stop = time + gate + 0.5;
  const cutoff = 520 * (1 + 0.32 * Math.sin(time / 9.3) + 0.12 * Math.sin(time / 3.7)) + vel * 260;
  const body = filter(ctx, "lowpass", cutoff, 0.8);
  body.frequency.setValueAtTime(cutoff * 1.7, time);
  body.frequency.setTargetAtTime(cutoff * 0.8, time + 0.02, 0.09);
  const env = ctx.createGain();
  env.gain.setValueAtTime(0, time);
  env.gain.linearRampToValueAtTime(vel * 0.42, time + 0.018);
  env.gain.setTargetAtTime(0, time + gate, 0.07);
  osc(ctx, "triangle", hz, time, stop).connect(body);
  const edge = ctx.createGain();
  edge.gain.value = 0.2;
  osc(ctx, "sawtooth", hz, time, stop, 4).connect(edge).connect(body);
  body.connect(env).connect(out);
  return stop;
}

/** Tape choir: detuned voices through two vowel resonances. */
function choir({ ctx }, out, time, midi, vel, seconds) {
  const hz = midiToHz(midi);
  const { env, stop } = heldEnvelope(ctx, time, seconds, 0.7, vel * 0.5, 1.6);
  const drift = tapeDrift(ctx, time, stop);
  const mouth = ctx.createGain();
  for (const [formant, q, level] of [[430, 1.6, 1], [860, 3, 0.34]]) {
    const vowel = filter(ctx, "bandpass", formant, q);
    const amount = ctx.createGain();
    amount.gain.value = level;
    mouth.connect(vowel).connect(amount).connect(env);
  }
  for (const cents of [-9, 1, 8]) {
    const voice = osc(ctx, "sawtooth", hz, time, stop, cents);
    drift.connect(voice.detune);
    const level = ctx.createGain();
    level.gain.value = 0.3;
    voice.connect(level).connect(mouth);
  }
  env.connect(filter(ctx, "lowpass", 1500, 0.5)).connect(out);
  return stop;
}

/** Tape flute: hollow and close, with breath at the front of the note. */
function flute({ ctx, noise }, out, time, midi, vel, seconds) {
  const hz = midiToHz(midi);
  const { env, stop } = heldEnvelope(ctx, time, seconds, 0.16, vel * 0.3, 0.7);
  const drift = tapeDrift(ctx, time, stop);
  const body = filter(ctx, "lowpass", hz * 1.8 + 380, 0.5);
  for (const [type, ratio, level] of [["triangle", 1, 1], ["sine", 2, 0.16]]) {
    const voice = osc(ctx, type, hz * ratio, time, stop);
    drift.connect(voice.detune);
    const amount = ctx.createGain();
    amount.gain.value = level;
    voice.connect(amount).connect(body);
  }
  body.connect(env).connect(out);
  noiseBurst(ctx, noise, out, time, "bandpass", hz * 1.5, 3, 0.07, vel * 0.035, 0.5);
  return stop;
}

/** Vibraphone: soft mallet, long bar, slow motor. */
function vibraphone({ ctx }, out, time, midi, vel) {
  const hz = midiToHz(midi);
  const stop = time + 4.2;
  const motor = ctx.createGain();
  motor.gain.value = 0.84;
  const depth = ctx.createGain();
  depth.gain.value = 0.16;
  osc(ctx, "sine", 3.6, time, stop).connect(depth).connect(motor.gain);
  partial(ctx, motor, "sine", hz, time, 0.009, vel * 0.3, 4);
  partial(ctx, motor, "sine", hz * 4, time, 0.006, vel * 0.03, 0.6);
  motor.connect(out);
  return stop;
}

/** Tape cello: two dark strings, slow to speak. */
function cello({ ctx }, out, time, midi, vel, seconds) {
  const hz = midiToHz(midi);
  const { env, stop } = heldEnvelope(ctx, time, seconds, 0.42, vel * 0.24, 1.3);
  const drift = tapeDrift(ctx, time, stop);
  const body = filter(ctx, "lowpass", 300 + vel * 260, 0.6);
  for (const cents of [-6, 5]) {
    const string = osc(ctx, "sawtooth", hz, time, stop, cents);
    drift.connect(string.detune);
    string.connect(body);
  }
  body.connect(env).connect(out);
  return stop;
}

/** Struck resonator: a few damped modes, the upper ones gone almost at once. */
function resonator({ ctx, noise }, out, time, midi, vel) {
  const hz = midiToHz(midi);
  const end = partial(ctx, out, "sine", hz, time, 0.012, vel * 0.36, 3.2);
  partial(ctx, out, "sine", hz * 2.01, time, 0.01, vel * 0.1, 1.5);
  partial(ctx, out, "sine", hz * 3.03, time, 0.008, vel * 0.035, 0.7);
  noiseBurst(ctx, noise, out, time, "lowpass", 420, 0.6, 0.008, vel * 0.07, 0.08);
  return end;
}

/** Instrument for each singer role, in `ROLE_NAMES` order, with its reverb share. */
export const INSTRUMENTS = [
  { name: "tape flute", play: flute, space: 0.7 },
  { name: "tape choir", play: choir, space: 0.8 },
  { name: "sequencer", play: sequencer, space: 0.34 },
  { name: "vibraphone", play: vibraphone, space: 0.7 },
  { name: "tape cello", play: cello, space: 0.55 },
  { name: "resonator", play: resonator, space: 0.7 },
];

const PAD_PLACES = [-0.42, 0.36, -0.16, 0.5];

/** One breath of the pad: nearly pure voices that arrive in turn, each beating against its twin. */
export function pad({ ctx }, out, time, midis, seconds, brightness, level) {
  const peak = (0.13 * level) / Math.sqrt(midis.length);
  const attack = seconds * 0.24;
  const release = seconds * 0.42;
  const stop = time + seconds + release + 1;
  const body = filter(ctx, "lowpass", 480 + brightness * 700, 0.4);
  body.connect(out);
  midis.forEach((midi, i) => {
    const start = time + i * 0.35;
    const env = ctx.createGain();
    env.gain.setValueAtTime(0, time);
    env.gain.setValueAtTime(0, start);
    env.gain.linearRampToValueAtTime(peak, start + attack);
    env.gain.setValueAtTime(peak, start + seconds * 0.72);
    env.gain.linearRampToValueAtTime(0, start + seconds * 0.72 + release);
    const hz = midiToHz(midi);
    for (const [ratio, share] of [[1, 1], [2, 0.18], [3, 0.1], [6, 0.02]]) {
      for (const cents of [0, 3 + i * 1.3]) {
        const amount = ctx.createGain();
        amount.gain.value = share;
        osc(ctx, "sine", hz * ratio, time, stop, cents).connect(amount).connect(env);
      }
    }
    const place = ctx.createStereoPanner();
    place.pan.value = PAD_PLACES[i % PAD_PLACES.length];
    env.connect(place).connect(body);
  });
  return stop;
}

/** The foundation: one centred low tone per phrase, with a trace of octave for small speakers. */
export function bass({ ctx }, out, time, midi, seconds, level) {
  const hz = midiToHz(midi);
  const stop = time + seconds + 3;
  const env = ctx.createGain();
  env.gain.setValueAtTime(0, time);
  env.gain.linearRampToValueAtTime(level, time + 1.6);
  env.gain.setValueAtTime(level, time + seconds * 0.74);
  env.gain.linearRampToValueAtTime(0, time + seconds + 2.5);
  for (const [ratio, amount] of [[1, 1], [2, 0.16], [3, 0.04]]) {
    const trim = ctx.createGain();
    trim.gain.value = amount;
    osc(ctx, "sine", hz * ratio, time, stop).connect(trim).connect(env);
  }
  env.connect(out);
  return stop;
}

/** Rising bubble. */
export function bubble({ ctx }, out, time, hz, vel) {
  const length = 0.05 + Math.random() * 0.09;
  const o = osc(ctx, "sine", hz, time, time + length + 0.05);
  o.frequency.exponentialRampToValueAtTime(hz * (1.5 + Math.random()), time + length);
  o.connect(envelope(ctx, time, 0.006, vel, length)).connect(out);
  return time + length + 0.05;
}

/** Soft falling thud with a breath of silt: a body coming apart. */
export function collapse({ ctx, noise }, out, time, vel) {
  const o = osc(ctx, "sine", 132, time, time + 0.95);
  o.frequency.exponentialRampToValueAtTime(44, time + 0.5);
  o.connect(envelope(ctx, time, 0.008, vel * 0.42, 0.85)).connect(out);
  noiseBurst(ctx, noise, out, time, "lowpass", 520, 0.6, 0.02, vel * 0.16, 0.7);
  return time + 0.95;
}

/** Muted knock: a bite glancing off armor. */
export function clack({ ctx, noise }, out, time, vel) {
  partial(ctx, out, "sine", 420 + Math.random() * 90, time, 0.002, vel * 0.14, 0.12);
  return noiseBurst(ctx, noise, out, time, "bandpass", 900, 2, 0.002, vel * 0.16, 0.07);
}

/** Sour wavering tone: venom in the water. */
export function sting({ ctx }, out, time, midi, vel) {
  const hz = midiToHz(midi);
  const stop = time + 1.1;
  const carrier = osc(ctx, "sine", hz, time, stop);
  const modulator = osc(ctx, "sine", hz * 1.41, time, stop);
  const index = ctx.createGain();
  index.gain.setValueAtTime(hz * 0.9, time);
  index.gain.exponentialRampToValueAtTime(hz * 0.05, time + 0.8);
  modulator.connect(index).connect(carrier.frequency);
  carrier.connect(envelope(ctx, time, 0.01, vel * 0.12, 1.0)).connect(out);
  return stop;
}
