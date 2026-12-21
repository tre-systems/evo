// Synthesized instruments: every voice is built from oscillators and noise at note time.
//
// Each instrument returns the time its last source stops, which the engine uses for
// polyphony accounting. Sources free themselves once stopped.

import { midiToHz } from "./score.js?v=dev";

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

/** Thumb piano: warm fundamental, bright detuned tine, a touch of thumb noise. */
function kalimba({ ctx, noise }, out, time, midi, vel) {
  const hz = midiToHz(midi);
  const end = partial(ctx, out, "sine", hz, time, 0.004, vel * 0.5, 1.9);
  partial(ctx, out, "sine", hz * 2.0, time, 0.003, vel * 0.11, 0.7);
  partial(ctx, out, "sine", hz * 5.42, time, 0.002, vel * 0.05, 0.16);
  noiseBurst(ctx, noise, out, time, "bandpass", 1800, 1.2, 0.002, vel * 0.05, 0.03);
  return end;
}

/** Struck glass: two-operator FM whose brightness fades faster than its body. */
function glass({ ctx }, out, time, midi, vel) {
  const hz = midiToHz(midi);
  const stop = time + 2.8;
  const carrier = osc(ctx, "sine", hz, time, stop);
  const modulator = osc(ctx, "sine", hz * 3.0, time, stop, 3);
  const index = ctx.createGain();
  index.gain.setValueAtTime(hz * (0.5 + vel * 1.0), time);
  index.gain.exponentialRampToValueAtTime(hz * 0.02, time + 0.9);
  modulator.connect(index).connect(carrier.frequency);
  carrier.connect(envelope(ctx, time, 0.006, vel * 0.36, 2.7)).connect(out);
  return stop;
}

/** Breath through a tube: soft attack, late vibrato, a halo of air. */
function flute({ ctx, noise }, out, time, midi, vel, seconds) {
  const hz = midiToHz(midi);
  const hold = Math.min(Math.max(seconds, 0.5), 2.4);
  const stop = time + hold + 0.75;
  const env = ctx.createGain();
  env.gain.setValueAtTime(0, time);
  env.gain.linearRampToValueAtTime(vel * 0.34, time + 0.09);
  env.gain.linearRampToValueAtTime(vel * 0.27, time + hold);
  env.gain.setTargetAtTime(0, time + hold, 0.14);
  const tone = osc(ctx, "triangle", hz, time, stop);
  const vibrato = osc(ctx, "sine", 4.6 + Math.random() * 0.8, time, stop);
  const depth = ctx.createGain();
  depth.gain.setValueAtTime(0, time);
  depth.gain.linearRampToValueAtTime(hz * 0.0055, time + 0.6);
  vibrato.connect(depth).connect(tone.frequency);
  tone.connect(filter(ctx, "lowpass", hz * 3.2 + 500)).connect(env);
  env.connect(out);
  noiseBurst(ctx, noise, out, time, "bandpass", hz * 2.0, 5, 0.05, vel * 0.09, hold * 0.8);
  return stop;
}

/** Celesta: pure high partials that sparkle and vanish. */
function celesta({ ctx }, out, time, midi, vel) {
  const hz = midiToHz(midi);
  const end = partial(ctx, out, "sine", hz, time, 0.003, vel * 0.32, 2.2);
  partial(ctx, out, "sine", hz * 2.005, time, 0.003, vel * 0.13, 1.2);
  partial(ctx, out, "sine", hz * 4.02, time, 0.002, vel * 0.07, 0.35);
  return end;
}

/** Bowed low string: the hunter's voice. */
function cello({ ctx }, out, time, midi, vel, seconds) {
  const hz = midiToHz(midi);
  const hold = Math.min(Math.max(seconds, 0.7), 2.8);
  const stop = time + hold + 1.0;
  const body = filter(ctx, "lowpass", 420 + vel * 900, 0.9);
  body.frequency.setValueAtTime(300, time);
  body.frequency.linearRampToValueAtTime(520 + vel * 1100, time + 0.28);
  body.frequency.linearRampToValueAtTime(380, time + hold + 0.5);
  const env = ctx.createGain();
  env.gain.setValueAtTime(0, time);
  env.gain.linearRampToValueAtTime(vel * 0.2, time + 0.16);
  env.gain.setTargetAtTime(0, time + hold, 0.2);
  const vibrato = osc(ctx, "sine", 5.1, time, stop);
  const depth = ctx.createGain();
  depth.gain.setValueAtTime(0, time);
  depth.gain.linearRampToValueAtTime(7, time + 0.7);
  vibrato.connect(depth);
  for (const cents of [-6, 5]) {
    const o = osc(ctx, "sawtooth", hz, time, stop, cents);
    depth.connect(o.detune);
    o.connect(body);
  }
  body.connect(env).connect(out);
  return stop;
}

/** Hollow wooden bar with a deep resonator. */
function marimba({ ctx, noise }, out, time, midi, vel) {
  const hz = midiToHz(midi);
  const end = partial(ctx, out, "sine", hz, time, 0.003, vel * 0.56, 0.95);
  partial(ctx, out, "sine", hz * 3.93, time, 0.002, vel * 0.13, 0.2);
  partial(ctx, out, "sine", hz * 9.2, time, 0.001, vel * 0.035, 0.06);
  noiseBurst(ctx, noise, out, time, "lowpass", 700, 0.7, 0.002, vel * 0.1, 0.04);
  return end;
}

/** Instrument for each singer role, in `ROLE_NAMES` order, with its reverb share. */
export const INSTRUMENTS = [
  { name: "glass bells", play: glass, space: 0.5 },
  { name: "kalimba", play: kalimba, space: 0.34 },
  { name: "flute", play: flute, space: 0.46 },
  { name: "celesta", play: celesta, space: 0.55 },
  { name: "cello", play: cello, space: 0.36 },
  { name: "marimba", play: marimba, space: 0.3 },
];

/** Sustained chord: soft detuned pairs opening and closing like slow light. */
export function pad({ ctx }, out, time, midis, seconds, brightness) {
  const attack = Math.min(4, seconds * 0.35);
  const release = 5;
  const stop = time + seconds + release;
  const body = filter(ctx, "lowpass", 380, 0.5);
  body.frequency.setValueAtTime(320 + brightness * 260, time);
  body.frequency.linearRampToValueAtTime(620 + brightness * 1500, time + seconds * 0.55);
  body.frequency.linearRampToValueAtTime(360 + brightness * 420, stop);
  const env = ctx.createGain();
  env.gain.setValueAtTime(0, time);
  env.gain.linearRampToValueAtTime(1, time + attack);
  env.gain.setValueAtTime(1, time + seconds);
  env.gain.linearRampToValueAtTime(0, stop);
  body.connect(env).connect(out);
  midis.forEach((midi, i) => {
    const place = ctx.createStereoPanner();
    place.pan.value = midis.length > 1 ? (i / (midis.length - 1) - 0.5) * 1.3 : 0;
    const level = ctx.createGain();
    level.gain.value = 0.15 / Math.sqrt(midis.length);
    for (const [type, cents] of [["triangle", -5], ["sawtooth", 6]]) {
      const trim = ctx.createGain();
      trim.gain.value = type === "sawtooth" ? 0.42 : 1;
      osc(ctx, type, midiToHz(midi), time, stop, cents + (i - 1.5) * 0.8).connect(trim).connect(level);
    }
    level.connect(place).connect(body);
  });
  return stop;
}

/** Round low root under each half-phrase, with a second harmonic for small speakers. */
export function bass({ ctx }, out, time, midi, vel) {
  const hz = midiToHz(midi);
  partial(ctx, out, "triangle", hz * 2, time, 0.05, vel * 0.1, 2.8);
  return partial(ctx, out, "sine", hz, time, 0.06, vel * 0.42, 4.6);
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

/** Dry shell click: a bite glancing off armor. */
export function clack({ ctx, noise }, out, time, vel) {
  partial(ctx, out, "sine", 1480 + Math.random() * 300, time, 0.001, vel * 0.09, 0.07);
  return noiseBurst(ctx, noise, out, time, "bandpass", 3300, 4, 0.001, vel * 0.16, 0.05);
}

/** Sour wavering glass: venom in the water. */
export function sting({ ctx }, out, time, midi, vel) {
  const hz = midiToHz(midi);
  const stop = time + 1.1;
  const carrier = osc(ctx, "sine", hz, time, stop);
  const modulator = osc(ctx, "sine", hz * 1.41, time, stop);
  const index = ctx.createGain();
  index.gain.setValueAtTime(hz * 1.8, time);
  index.gain.exponentialRampToValueAtTime(hz * 0.05, time + 0.8);
  modulator.connect(index).connect(carrier.frequency);
  carrier.connect(envelope(ctx, time, 0.01, vel * 0.12, 1.0)).connect(out);
  return stop;
}
