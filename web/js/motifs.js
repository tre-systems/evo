// Tunes and how they are inherited, with no Web Audio dependency.
//
// Every lineage owns a short looping motif, stored as steps on a ladder of notes. A daughter
// lineage inherits its parent's motif with one or two mutations, so relatives sing related tunes.

/** Small deterministic generator so a lineage always sings the same tune. */
export function seededRandom(seed) {
  let s = (Math.imul(seed | 0, 0x9e3779b1) ^ 0x5bd1e995) >>> 0 || 1;
  return () => {
    s ^= s << 13;
    s >>>= 0;
    s ^= s >>> 17;
    s ^= s << 5;
    s >>>= 0;
    return s / 4294967296;
  };
}

/** A fresh motif: `null` is a rest, numbers are ladder steps. */
export function createMotif(seed) {
  const rnd = seededRandom(seed);
  const length = [6, 7, 8, 10, 12][Math.floor(rnd() * 5)];
  const steps = new Array(length).fill(null);
  let degree = Math.floor(rnd() * 5);
  steps[0] = degree;
  for (let i = 1; i < length; i++) {
    if (rnd() > (i % 2 === 0 ? 0.62 : 0.3)) continue;
    const leap = rnd() < 0.2 ? 3 : rnd() < 0.55 ? 1 : 2;
    degree += rnd() < (degree > 4 ? 0.25 : degree < 1 ? 0.8 : 0.5) ? leap : -leap;
    degree = Math.max(-2, Math.min(8, degree));
    steps[i] = degree;
  }
  if (steps.filter((s) => s !== null).length < 3) {
    steps[2] = steps[0] + 2;
    steps[4] = steps[0] + 1;
  }
  return steps;
}

/** The parent's motif with one or two audible changes. */
export function mutateMotif(parent, seed) {
  const rnd = seededRandom(seed ^ 0x3c6ef372);
  const steps = parent.slice();
  const edits = rnd() < 0.4 ? 2 : 1;
  for (let e = 0; e < edits; e++) {
    const i = 1 + Math.floor(rnd() * (steps.length - 1));
    if (steps[i] === null) {
      steps[i] = Math.max(-2, Math.min(8, (steps[0] ?? 0) + Math.floor(rnd() * 5) - 1));
    } else if (rnd() < 0.3 && steps.filter((s) => s !== null).length > 3) {
      steps[i] = null;
    } else {
      steps[i] = Math.max(-2, Math.min(8, steps[i] + (rnd() < 0.5 ? 1 : -1) * (rnd() < 0.6 ? 1 : 2)));
    }
  }
  if (rnd() < 0.22 && steps.length < 12) steps.push(null);
  return steps;
}
