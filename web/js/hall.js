// The sound of the hall the band plays in: how a single clap would ring there. Pure DSP.

import { seededRandom } from "./motifs.js";

const HALL_SEC = 7.5;
const ONSET_SEC = 0.012;

/** One ear's response: noise that swells in, then fades and darkens as it does. */
export function hallChannel(sampleRate, ear) {
  const length = Math.floor(sampleRate * HALL_SEC);
  const data = new Float32Array(length);
  const rnd = seededRandom(101 + ear * 37);
  let low = 0;
  for (let i = 0; i < length; i++) {
    const t = i / length;
    const damping = 0.62 - 0.52 * Math.sqrt(t);
    low += (rnd() * 2 - 1 - low) * damping;
    data[i] = low * Math.exp(-6.6 * t) * Math.min(1, i / (sampleRate * ONSET_SEC));
  }
  return data;
}

const bothEars = (sampleRate) => [0, 1].map((ear) => hallChannel(sampleRate, ear));

/** Work the response out in a worker, so the picture never waits for it. */
export function ringHall(sampleRate) {
  return new Promise((resolve) => {
    const worker = new Worker(new URL("./hall-worker.js", import.meta.url), { type: "module" });
    const finish = (channels) => {
      worker.terminate();
      resolve(channels);
    };
    worker.onmessage = ({ data }) => finish(data);
    // A hall that arrives with a stutter is better than no hall.
    worker.onerror = () => finish(bothEars(sampleRate));
    worker.postMessage(sampleRate);
  });
}
