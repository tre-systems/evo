import assert from "node:assert/strict";
import test from "node:test";
import { hueName, Naturalist } from "../web/js/naturalist.js";

const lineage = (id, size, { hue = 0.7, role = 0, total = size, parent = 1 } = {}) => ({
  id, parent, hue, role, share: size / total, singers: new Array(size).fill({}),
});
const world = (lineages, payload = {}, generation = 0, snapshot = {}) => ({
  lineages,
  generation,
  payload: { snapshots: [{ mean_cells: 3, ...snapshot }], ...payload },
});

/** Run `n` once a second over a span and collect what it says. */
const listen = (n, from, to, tank) => {
  const said = [];
  for (let t = from; t < to; t++) {
    const note = n.observe(t, tank);
    if (note) said.push(note.text);
  }
  return said;
};
// Two even lineages, so that no dominance or birth note mixes with the one under test.
const quiet = [lineage(1, 50, { total: 100 }), lineage(2, 50, { total: 100 })];

test("the starting world is not news", () => {
  const tank = world([lineage(1, 30)], { predator_share: 0.6, infected_count: 10, eyed_share: 0.1, rescued_spores: 4 });
  assert.deepEqual(listen(new Naturalist(), 0, 20, tank), []);
});

test("events that arrive together are all told, one at a time", () => {
  const n = new Naturalist();
  n.observe(0, world(quiet));
  const crowded = world(quiet, {
    eyed_share: 0.01, predator_share: 0.01, armored_share: 0.01, symbiont_pairs: 1, active_matings: 1, rescued_spores: 2,
  });
  const said = listen(n, 1, 50, crowded);
  assert.equal(said.length, 6);
  for (const word of [/nearly died out/, /eyesight/, /jaws/, /armor/, /different lineages/, /courting/]) {
    assert.ok(said.some((s) => word.test(s)), `missing ${word}`);
  }
});

test("one mutant is a mutation, and only a lasting share counts as spread", () => {
  const n = new Naturalist();
  n.observe(0, world(quiet));
  assert.match(n.observe(1, world(quiet, { eyed_share: 0.01 })).text, /^A mutation has given a creature eyesight/);
  assert.deepEqual(listen(n, 2, 20, world(quiet, { eyed_share: 0.4 })), []);
  assert.deepEqual(listen(n, 20, 24, world(quiet, { eyed_share: 0.2 })), []);
  assert.ok(listen(n, 24, 60, world(quiet, { eyed_share: 0.4 })).includes("Eyes have spread to 40% of creatures."));
});

test("an organ that stays rare is reported with its true headcount", () => {
  const n = new Naturalist();
  n.observe(0, world(quiet));
  const said = listen(n, 1, 130, world(quiet, { armored_share: 0.01 }));
  assert.ok(said.includes("Armor has not caught on so far. Only 1 of 100 creatures has it."), said.join("\n"));
  const eyes = new Naturalist();
  eyes.observe(0, world(quiet));
  eyes.observe(1, world(quiet, { eyed_share: 0.01 }));
  assert.ok(listen(eyes, 2, 130, world(quiet)).includes("Eyes have not caught on so far. No creature has them now."));
});

test("an organ that rose briefly is not said to have failed from the start", () => {
  const n = new Naturalist();
  n.observe(0, world(quiet));
  listen(n, 1, 20, world(quiet, { predator_share: 0.32 }));
  const said = listen(n, 20, 130, world(quiet));
  assert.ok(said.includes("Jaws once reached 32% of creatures, then faded. No creature has them now."), said.join("\n"));
});

test("an organ that spread and then faded is reported once", () => {
  const n = new Naturalist();
  n.observe(0, world(quiet, { predator_share: 0.5 }));
  const said = listen(n, 1, 100, world(quiet, { predator_share: 0.03 }));
  assert.deepEqual(said.filter((s) => /Jaws/.test(s)), ["Jaws have become rare again. Only 3 of 100 creatures have them."]);
});

test("an organ already common after a leap ahead is not announced as a lone mutant", () => {
  const n = new Naturalist();
  n.observe(0, world(quiet));
  const said = listen(n, 1, 60, world(quiet, { predator_share: 0.5 }));
  assert.ok(said.includes("Jaws have spread to 50% of creatures."));
  assert.ok(!said.some((s) => /mutation/.test(s)));
});

test("a rescue is told once per episode", () => {
  const n = new Naturalist();
  n.observe(0, world(quiet));
  let hatched = 0;
  const said = [];
  for (let t = 1; t < 60; t++) {
    const note = n.observe(t, world(quiet, { rescued_spores: (hatched += 2) }));
    if (note) said.push(note.text);
  }
  assert.equal(said.filter((s) => /Dormant spores/.test(s)).length, 1);
});

test("returning founders and seeded clusters are not called new branches", () => {
  const n = new Naturalist();
  n.observe(0, world([lineage(1, 20, { total: 60, parent: 0 }), lineage(5, 40, { total: 60 })]));
  n.observe(1, world([lineage(5, 60, { total: 60 })]));
  const back = n.observe(20, world([lineage(5, 40, { total: 60 }), lineage(1, 14, { total: 60, parent: 0, hue: 0.6 })]));
  assert.equal(back.text, "The first creatures are back: a founding line of blue grazers, now 14 strong.");
  const seeded = n.observe(40, world([lineage(5, 40, { total: 60 }), lineage(9, 8, { total: 60, parent: 0, hue: 0.2 })]));
  assert.ok(!/branched/.test(seeded.text));
  assert.match(n.observe(50, world([lineage(5, 40, { total: 60 }), lineage(12, 8, { total: 60, parent: 0, hue: 0.2 })])).text, /freshly seeded|died out/);
});

test("lineages are born, dominate and die with correct numbers", () => {
  const n = new Naturalist();
  n.observe(0, world([lineage(1, 20, { hue: 0.48, total: 40 })]));
  const born = n.observe(1, world([lineage(1, 20, { hue: 0.48, total: 40 }), lineage(5, 6, { role: 4, total: 40 })]));
  assert.equal(born.text, "A new lineage of violet hunters has branched off, now 6 strong.");
  assert.equal(born.cladeId, 5);
  const top = n.observe(10, world([lineage(5, 30, { role: 4, total: 40 }), lineage(1, 10, { hue: 0.48, total: 40 })]));
  assert.equal(top.text, "One violet lineage now makes up 75% of all life here.");
  const gone = n.observe(20, world([lineage(5, 30, { role: 4, total: 40 })]));
  assert.equal(gone.text, "A teal lineage of grazers has died out. It once had 20 members.");
});

test("an outbreak is reported once until it subsides", () => {
  const n = new Naturalist();
  const tank = [lineage(1, 10, { total: 40 }), lineage(2, 30, { total: 40 })].map((l) => ({ ...l, share: 0.4 }));
  n.observe(0, world(tank));
  assert.match(n.observe(1, world(tank, { infected_count: 12 })).text, /12 of 40/);
  assert.equal(n.observe(10, world(tank, { infected_count: 14 })), null);
});

/** The days as a tank lives them: `size(tick)` creatures, and sunlight feeders starved so far. */
const days = (n, until, { size = () => 100, starved = () => 0, from = 0 }) => {
  const said = [];
  for (let tick = from; tick <= until; tick += 30) {
    const deaths = { starved_producers: starved(tick) };
    const tank = { ...world([{ ...lineage(1, size(tick)), share: 0.4 }], { deaths }), tick };
    const note = n.observe(tick / 30, tank);
    if (note && /night|crashed/.test(note.text)) said.push([tick, note.text]);
  }
  return said;
};
const isDark = (tick) => (tick + 1350) % 1800 < 900;
/** One death every 60 ticks by night, and one every 300 by day. */
const starvedBy = (tick) => {
  let n = 0;
  for (let t = 30; t <= tick; t += 30) n += isDark(t) ? 0.5 : 0.1;
  return Math.floor(n);
};

test("the night is explained once, with its measured toll", () => {
  const said = days(new Naturalist(), 9000, { starved: starvedBy });
  assert.equal(said.length, 1);
  const [tick, text] = said[0];
  assert.ok(isDark(tick));
  assert.match(text, /^It is night\. \d+ sunlight feeders have starved since dusk, against 1 in the daylight before\./);
});

test("a night that costs no more than the day goes unexplained", () => {
  assert.deepEqual(days(new Naturalist(), 9000, { starved: (tick) => Math.floor(tick / 60) }), []);
  assert.deepEqual(days(new Naturalist(), 9000, {}), []);
});

test("a hard night is recalled at dawn, long after the explanation", () => {
  const nightly = (tick) => {
    const sinceDusk = (tick + 1350) % 1800;
    return Math.round(sinceDusk <= 900 ? 100 - sinceDusk / 20 : Math.min(100, 55 + (sinceDusk - 900) / 10));
  };
  const said = days(new Naturalist(), 18000, { starved: starvedBy, size: nightly }).map(([, text]) => text);
  assert.equal(said.length, 2);
  assert.match(said[1], /^Dawn after a hard night\. 100 creatures were alive at dusk, and \d+ are now\.$/);
});

test("the usual fall at night is not a crash, but a fall since yesterday is", () => {
  const nightly = (tick) => (isDark(tick) ? 50 : 100);
  assert.deepEqual(days(new Naturalist(), 7200, { size: nightly }), []);
  const said = days(new Naturalist(), 4000, { size: (tick) => (tick < 2700 ? 100 : 45) });
  assert.deepEqual(said.map(([, text]) => text), ["The population has crashed to 45. At this hour yesterday it was 100."]);
});

test("quiet stretches offer each tip once", () => {
  const n = new Naturalist();
  const tank = world([{ ...lineage(1, 30), share: 0.4 }]);
  const seen = [];
  for (let t = 0; t < 400; t++) {
    const note = n.observe(t, tank);
    if (note) seen.push(note.text);
  }
  assert.equal(seen.length, 5);
  assert.equal(new Set(seen).size, 5);
});

test("tips on a touchscreen never name a key, a click or a scroll wheel", () => {
  const tank = world([{ ...lineage(1, 30), share: 0.4 }]);
  const tips = listen(new Naturalist({ touch: true }), 0, 400, tank);
  assert.equal(tips.length, 5);
  assert.ok(!tips.some((t) => /press|click|scroll/i.test(t)), tips.join("\n"));
});

test("a leap clears yesterday's headcounts", () => {
  const n = new Naturalist();
  days(n, 1500, {});
  n.leaptAhead();
  assert.deepEqual(days(n, 4000, { from: 3000, size: () => 40 }), []);
});

test("after a leap, the leap is no longer suggested", () => {
  const n = new Naturalist();
  const tank = (size) => world([{ ...lineage(1, size), share: 0.4 }]);
  for (let t = 0; t <= 14; t++) n.observe(t, tank(100));
  n.leaptAhead();
  const notes = listen(n, 15, 400, tank(50));
  assert.ok(!notes.some((t) => /leap ahead/.test(t)), notes.join("\n"));
  assert.equal(notes.length, 4);
  n.leaptAhead();
  assert.equal(n.tips.length, 4);
});

test("every hue has a name", () => {
  for (let h = 0; h <= 1; h += 0.01) assert.ok(hueName(h));
});
