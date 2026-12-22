import assert from "node:assert/strict";
import { test } from "node:test";
import { Screen } from "../web/js/screen.js";

/** A renderer that writes down what it is told. */
function fakeRenderer(log = []) {
  const renderer = { lost: false, freed: false, log, is_device_lost: () => renderer.lost, free: () => (renderer.freed = true) };
  for (const name of ["set_habitat_mode", "set_color_mode", "set_vents", "set_focus_active", "set_visual_params", "set_shock_visuals", "set_night", "resize", "reset_trails", "render"]) {
    renderer[name] = (...args) => log.push([name, ...args]);
  }
  return renderer;
}

function setup(results) {
  const waits = [];
  const made = [];
  let time = 0;
  const create = async () => {
    const next = results.length ? results.shift() : true;
    if (!next) throw new Error("no adapter");
    made.push(fakeRenderer());
    return made.at(-1);
  };
  const screen = new Screen({ create, wait: async (ms) => waits.push(ms), clock: () => time });
  return { screen, made, waits, advance: (ms) => (time += ms) };
}

const quietly = async (act) => {
  const { warn } = console;
  console.warn = () => {};
  try {
    return await act();
  } finally {
    console.warn = warn;
  }
};

test("a new renderer is told everything the old one knew", async () => {
  const { screen, made } = setup([]);
  await screen.build();
  screen.setHabitat(2, [1, 2, 3]);
  screen.setLens(3);
  screen.setFocus(true);
  screen.setVisual({ glow: 0.4, trails: 0.8, brightness: 0.9, size: 1.2 });
  made[0].lost = true;
  assert.equal(screen.isLost(), true);
  assert.equal(await screen.recover(), true);
  assert.equal(made[0].freed, true);
  assert.equal(screen.isLost(), false);
  assert.deepEqual(made[1].log, [
    ["set_habitat_mode", 2],
    ["set_color_mode", 3],
    ["set_vents", [1, 2, 3]],
    ["set_focus_active", true],
    ["set_visual_params", 0.4, 0.8, 0.9, 1.2],
  ]);
});

test("a device that is slow to return is asked again, waiting longer each time", async () => {
  const { screen, waits } = setup([true, false, false, true]);
  await screen.build();
  assert.equal(await quietly(() => screen.recover()), true);
  assert.equal(waits.length, 3);
  assert.ok(waits[1] < waits[2]);
});

test("while there is no renderer, settings are kept and drawing does nothing", async () => {
  const { screen } = setup([true, false, false, false, false]);
  await screen.build();
  assert.equal(await quietly(() => screen.recover()), false);
  assert.equal(screen.isReady, false);
  assert.equal(screen.isLost(), false);
  screen.setLens(1);
  screen.resize(10, 10);
  screen.draw(null, null, {});
  assert.equal(screen.lens, 1);
});

test("a device that keeps failing is given up on, but old losses are forgiven", async () => {
  const often = setup([]);
  await often.screen.build();
  const outcomes = [];
  for (let i = 0; i < 4; i++) outcomes.push(await often.screen.recover());
  assert.deepEqual(outcomes, [true, true, true, false]);

  const rarely = setup([]);
  await rarely.screen.build();
  for (let i = 0; i < 10; i++) {
    rarely.advance(120_000);
    assert.equal(await rarely.screen.recover(), true);
  }
});
