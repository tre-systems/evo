import assert from "node:assert/strict";
import test from "node:test";
import {
  describeChange,
  describeEnd,
  describeFamily,
  describeHandover,
  describeLine,
  spokenTime,
} from "../web/js/family.js";

const reportOf = (over) => ({
  hue: 0.4, chosen: 1, living: 0, born: 6, ticks: 1230, ended: true, elders: 42, surviving: 3,
  last_fate: "starved", selected_fate: "starved", ...over,
});
const cells = (...types) => types.map((cell_type) => ({ lx: 0, ly: 0, r: 3, cell_type, angle: 0 }));
const bodyOf = (clade_id, generation, step, ...types) =>
  ({ clade_id, generation, step, bounding_radius: 10, cells: cells(0, ...types) });

test("a family that ended reports its life and who outlasted it", () => {
  const end = describeEnd(reportOf());
  assert.equal(end.title, "Your family lasted 41 seconds");
  assert.equal(end.story, "6 creatures were born into it. The last one starved.");
  assert.match(end.others, /^Of the 42 creatures alive when you chose it, 3 are still here or have/);
});

test("the end is told truthfully at its edges", () => {
  const alone = describeEnd(reportOf({ born: 0, ticks: 4, surviving: 1, last_fate: "eaten" }));
  assert.equal(alone.title, "Your family lasted 1 second");
  assert.equal(alone.story, "It was eaten, and no young were born to it in that time.");
  assert.match(alone.others, /, 1 is still here or has living descendants\.$/);
  assert.match(describeEnd(reportOf({ surviving: 0 })).others, /^None of the 42/);
  assert.match(describeEnd(reportOf({ born: 0, chosen: 3 })).story, /^None of its 3 members had young/);
  assert.match(describeEnd(reportOf({ born: 1 })).story, /^1 creature was born into it\./);
  assert.equal(spokenTime(30 * 95), "1 min 35 s");
});

test("every cause of death has words of its own", () => {
  const said = ["eaten", "aged", "sick", "starved", "culled"].map((fate) =>
    describeHandover(reportOf({ selected_fate: fate, living: 2 })));
  assert.equal(new Set(said).size, 5);
  assert.match(said[0], /^It was eaten with no living descendants\. This is the youngest of 2 left/);
  const direct = describeHandover(reportOf({ direct_heir: true, living: 2 }));
  assert.equal(direct, "It starved. This is its youngest living descendant.");
  for (const words of said) assert.doesNotMatch(words, /undefined|It died\./);
  assert.equal(describeFamily({ living: 5 }), "Your family: 5 alive");
});

test("a change between bodies names the organs that differ most", () => {
  const before = bodyOf(1, 0, 0, 1, 1, 2);
  assert.equal(describeChange(bodyOf(2, 3, 9, 1, 1, 2, 3, 3), before), "2 more eyes");
  assert.equal(describeChange(bodyOf(2, 3, 9, 2, 2), before), "no photosynthetic cells, 1 more flagellum");
  assert.equal(describeChange(bodyOf(2, 3, 9, 1, 1, 2), before), "same organs");
});

test("a line runs from the creature back to its founder, one tune per lineage", () => {
  const creature = bodyOf(9, 14, 3000, 1, 2, 3);
  const line = [bodyOf(9, 11, 2400, 1, 2), bodyOf(5, 6, 1200, 1), bodyOf(1, 0, 0, 1)];
  const words = describeLine({ creature, line });
  assert.deepEqual(words.lineages, [9, 5, 1]);
  assert.deepEqual(words.steps.map((s) => s.generation), ["Generation 14", "Generation 6", "Generation 0"]);
  assert.deepEqual(words.steps.map((s) => s.tune), [0, 1, 2]);
  assert.deepEqual(words.steps.map((s) => s.when), ["Now", "1 min ago", "1 min 40 s ago"]);
  assert.equal(words.steps.at(-1).change, "The founder");
  assert.equal(words.title, "14 generations back to its founder");
  assert.match(words.lead, /branched into a new lineage 2 times/);
});

test("a line that never branched has one tune, and a founder stands alone", () => {
  const founder = bodyOf(1, 0, 0, 1);
  const near = describeLine({ creature: bodyOf(1, 2, 600, 1, 1), line: [founder] });
  assert.deepEqual(near.steps.map((s) => s.tune), [0, 0]);
  assert.match(near.lead, /never branched/);
  const alone = describeLine({ creature: { ...founder, step: 90 }, line: [founder] });
  assert.equal(alone.steps.length, 1);
  assert.equal(alone.title, "This one is a founder");
});
