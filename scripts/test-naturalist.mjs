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

test("a crash compares like with like", () => {
  const n = new Naturalist();
  const tank = (size) => world([{ ...lineage(1, size), share: 0.4 }]);
  for (let t = 0; t <= 14; t++) assert.equal(n.observe(t, tank(100)), null);
  assert.equal(n.observe(15, tank(50)).text, "The population has crashed from 100 to 50.");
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

test("after a leap, old headcounts are not called a crash and the leap is no longer suggested", () => {
  const n = new Naturalist();
  const tank = (size) => world([{ ...lineage(1, size), share: 0.4 }]);
  for (let t = 0; t <= 14; t++) n.observe(t, tank(100));
  n.leaptAhead();
  const notes = listen(n, 15, 400, tank(50));
  assert.ok(!notes.some((t) => /crashed|leap ahead/.test(t)), notes.join("\n"));
  assert.equal(notes.length, 4);
  n.leaptAhead();
  assert.equal(n.tips.length, 4);
});

test("every hue has a name", () => {
  for (let h = 0; h <= 1; h += 0.01) assert.ok(hueName(h));
});
