import assert from "node:assert/strict";
import { test } from "node:test";
import { hallChannel } from "../web/js/hall.js";
import { simulationThreads } from "../web/js/threads.js";
import { HABITATS, habitatKeyOf, urlForWorld, worldFromQuery } from "../web/js/worlds.js";

test("a bare address opens the tidal pool with its own seed", () => {
  assert.deepEqual(worldFromQuery(""), { habitatKey: "tidal", seed: HABITATS.tidal.seed });
});

test("a link names a habitat and a seed", () => {
  assert.deepEqual(worldFromQuery("?habitat=abyss&seed=77"), { habitatKey: "abyss", seed: 77 });
  assert.deepEqual(worldFromQuery("?scenario=soup"), { habitatKey: "soup", seed: HABITATS.soup.seed });
  assert.equal(worldFromQuery("?habitat=pelagic&seed=0").seed, 0);
});

test("nonsense in a link falls back to a real world", () => {
  for (const search of ["?habitat=constructor", "?habitat=mars", "?seed=-4", "?seed=1e9", "?seed=99999999999999999999"]) {
    assert.deepEqual(worldFromQuery(search), worldFromQuery(""), search);
  }
});

test("asking for a random world gives a new seed", () => {
  const { habitatKey, seed } = worldFromQuery("?habitat=random");
  assert.equal(habitatKey, "tidal");
  assert.ok(Number.isSafeInteger(seed) && seed > 0);
});

test("a world's address opens the same world, and keeps the rest of the address", () => {
  const world = { habitatKey: "pelagic", seed: 1234 };
  const url = new URL(urlForWorld("https://example.test/?scenario=soup&keep=1", world));
  assert.deepEqual(worldFromQuery(url.search), world);
  assert.equal(url.searchParams.get("keep"), "1");
  assert.equal(url.searchParams.has("scenario"), false);
});

test("habitat numbers and names agree", () => {
  for (const [key, { habitat }] of Object.entries(HABITATS)) assert.equal(habitatKeyOf(habitat), key);
});

test("the simulation takes from two to four threads", () => {
  assert.deepEqual([undefined, 0, 1, 2, 4, 6, 8, 10, 32].map((cores) => simulationThreads(cores)), [2, 2, 2, 2, 2, 3, 4, 4, 4]);
});

test("the hall starts silent, fades away, and differs between the ears", () => {
  const rate = 8000;
  const [left, right] = [hallChannel(rate, 0), hallChannel(rate, 1)];
  const level = (from, to) => Math.sqrt(left.slice(from * rate, to * rate).reduce((sum, v) => sum + v * v, 0) / ((to - from) * rate));
  assert.equal(left[0], 0);
  assert.equal(left.length, rate * 7.5);
  assert.ok(level(0.1, 0.6) > 20 * level(5, 5.5));
  assert.notDeepEqual(left.slice(0, 500), right.slice(0, 500));
});
