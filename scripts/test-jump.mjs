import assert from "node:assert/strict";
import test from "node:test";
import { describeJump, Jump, tankTime } from "../web/js/jump.js";

/** A stand-in world that gains a generation every `ticksPerGeneration` ticks. */
class World {
  constructor({ ticksPerGeneration = 40, generation = 10 } = {}) {
    Object.assign(this, { ticksPerGeneration, start: generation, ticks: 0, watching: 0 });
  }
  get_max_generation() {
    return this.start + Math.floor(this.ticks / this.ticksPerGeneration);
  }
  step_many(n) {
    this.ticks += n;
  }
  watch_families() {
    this.watching += 1;
  }
}

/** A clock that moves on by `ms` each time it is read. */
const clockOf = (ms) => {
  let now = 0;
  return () => (now += ms);
};

function run(world, clock = clockOf(1)) {
  const jump = new Jump(world);
  let frames = 0;
  while (!jump.advance(clock)) assert.ok(++frames < 100_000, "the leap must end");
  return { jump, frames };
}

const body = (over) => ({ generation: 0, cell_count: 3, role: "Protocell", clade_id: 1, bounding_radius: 10, ...over });
const summaryOf = (over) => ({
  elders: 97,
  surviving: 6,
  population: 88,
  family_size: 31,
  founder: body(),
  typical: body({ generation: 34, cell_count: 6, role: "Apex Hunter" }),
  ...over,
});

test("a leap stops at 25 generations and watches families from the start", () => {
  const world = new World();
  const { jump } = run(world);
  assert.equal(jump.generation, 35);
  assert.equal(jump.ticks, 1000);
  assert.equal(world.watching, 1);
  assert.match(describeJump(jump, summaryOf()).title, /^25 generations later$/);
});

test("each frame does a short slice of work", () => {
  const world = new World();
  const jump = new Jump(world);
  jump.advance(clockOf(1));
  assert.ok(world.ticks > 0 && world.ticks <= 48, `${world.ticks} ticks in one 12 ms slice`);
  assert.ok(run(new World()).frames > 5);
});

test("a slow world ends the leap early and the card says so", () => {
  const { jump } = run(new World({ ticksPerGeneration: 600 }));
  assert.equal(jump.reached, false);
  const { title, lead } = describeJump(jump, summaryOf());
  assert.equal(title, "15 generations later");
  assert.equal(lead, "The jump stopped early. The longest family line has reached generation 25, after 5 min of tank time.");
});

test("a slow device or the viewer can end it too", () => {
  // A viewer never waits much over 20 s, however little of each frame goes to evolving.
  const clock = clockOf(100);
  const slow = run(new World({ ticksPerGeneration: 600 }), clock).jump;
  assert.ok(slow.ticks < 9000 && clock() <= 21_000, `waited ${clock()} ms`);

  // Time in a hidden tab does not count as waiting.
  const hidden = new Jump(new World());
  hidden.advance(() => 0 + hidden.ticks);
  assert.equal(hidden.advance(() => 3_600_000 + hidden.ticks), false);
  const world = new World();
  const jump = new Jump(world);
  jump.stop();
  assert.equal(jump.advance(clockOf(1)), true);
  assert.equal(world.ticks, 0);
});

test("losing generations is never called progress", () => {
  const jump = { from: 43, generation: 40, reached: false, ticks: 9000 };
  const { title, lead } = describeJump(jump, summaryOf());
  assert.equal(title, "The jump stopped early");
  assert.equal(lead, "The longest family line went from generation 43 back to generation 40, after 5 min of tank time.");
  const still = describeJump({ ...jump, generation: 43, ticks: 0 }, summaryOf()).lead;
  assert.equal(still, "The longest family line is still at generation 43, after 0 s of tank time.");
});

test("the fact counts families, in the right number", () => {
  const jump = { from: 10, generation: 35, reached: true, ticks: 4650 };
  const fact = (over) => describeJump(jump, summaryOf(over)).fact;
  assert.equal(fact(), "Only 6 of the 97 creatures alive when you jumped still have family here.");
  assert.equal(fact({ surviving: 1 }), "Only 1 of the 97 creatures alive when you jumped still has family here.");
  assert.equal(fact({ surviving: 40 }), "40 of the 97 creatures alive when you jumped still have family here.");
  assert.equal(fact({ surviving: 0 }), "None of the 97 creatures alive when you jumped still has family here.");
  assert.equal(describeJump(jump, null).fact, "Nothing is alive here now.");
});

test("then is the founder and now is the typical descendant", () => {
  const { then, now } = describeJump({ from: 10, generation: 35, reached: true, ticks: 4650 }, summaryOf());
  assert.deepEqual(then, { generation: "Generation 0", body: "3 cells, protocell", role: "The founder" });
  assert.equal(now.generation, "Generation 34");
  assert.equal(now.body, "6 cells, apex hunter");
  assert.equal(now.role, "Typical of the largest lineage, 31 of 88 creatures");
});

test("tank time reads naturally", () => {
  assert.deepEqual([600, 1800, 4650].map(tankTime), ["20 s", "1 min", "2 min 35 s"]);
});
