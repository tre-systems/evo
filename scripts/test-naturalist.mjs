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

test("the starting world is not news", () => {
  const n = new Naturalist();
  const tank = world([lineage(1, 30)], { predator_share: 0.6, infected_count: 10 }, 0, { jaw_share: 0.2 });
  for (let t = 0; t < 20; t++) assert.equal(n.observe(t, tank), null);
});

test("a first is announced once, even if it arrives while another note is showing", () => {
  const n = new Naturalist();
  n.observe(0, world([lineage(1, 10, { total: 40 })]));
  const eyes = n.observe(1, world([lineage(1, 10, { total: 40 })], {}, 1, { eye_share: 0.1 }));
  assert.match(eyes.text, /first eyes/);
  const both = world([lineage(1, 10, { total: 40 })], {}, 1, { eye_share: 0.1, jaw_share: 0.1 });
  assert.equal(n.observe(2, both), null);
  assert.match(n.observe(9, both).text, /Jaws/);
  assert.equal(n.observe(17, both), null);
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

test("every hue has a name", () => {
  for (let h = 0; h <= 1; h += 0.01) assert.ok(hueName(h));
});
