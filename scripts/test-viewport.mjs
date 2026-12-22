import assert from "node:assert/strict";
import test from "node:test";
import { Sharpness, viewCentre } from "../web/js/viewport.js";

const rest = { zoom: 1.25, restZoom: 1.25 };

test("a wide screen keeps the tank in the middle", () => {
  assert.deepEqual(viewCentre({ width: 1440, height: 900, ...rest }), { x: 0, y: 0 });
});

test("an upright phone puts the tank at the top and leaves the space below", () => {
  const { x, y } = viewCentre({ width: 390, height: 664, ...rest });
  assert.equal(x, 0);
  const middle = (664 * (1 - y)) / 2;
  assert.ok(Math.abs(middle - (390 * 1.25) / 2) < 1, `the tank's middle is at ${middle}px`);
});

test("a close view needs no shift, and a far one shifts no further", () => {
  assert.equal(viewCentre({ width: 390, height: 664, zoom: 2.45, restZoom: 1.25 }).y, 0);
  const far = viewCentre({ width: 390, height: 664, zoom: 0.6, restZoom: 1.25 });
  assert.deepEqual(far, viewCentre({ width: 390, height: 664, ...rest }));
});

test("a followed creature sits in the middle of what the panel leaves free", () => {
  const above = viewCentre({ width: 390, height: 664, ...rest, panel: { left: 10, top: 230, width: 370 } });
  assert.ok(Math.abs((664 * (1 - above.y)) / 2 - 115) < 0.01);
  const beside = viewCentre({ width: 844, height: 340, ...rest, panel: { left: 486, top: 8, width: 350 } });
  assert.ok(Math.abs((844 * (1 + beside.x)) / 2 - 243) < 0.01);
});

/** Run frames whose length depends on the scale, and list every scale used. */
const run = (frameTime, frames = 900) => {
  const sharpness = new Sharpness();
  const scales = [sharpness.scale];
  for (let i = 0; i < frames; i++) if (sharpness.frame(frameTime(sharpness.scale))) scales.push(sharpness.scale);
  return scales;
};

test("a device that keeps up is drawn at full sharpness", () => {
  assert.deepEqual(run(() => 1 / 60), [1]);
});

test("a device held up by drawing gets fewer pixels, as few as it needs", () => {
  assert.deepEqual(run((scale) => 0.036 * scale ** 2), [1, 0.8]);
  assert.deepEqual(run((scale) => 0.08 * scale ** 2), [1, 0.8, 0.65]);
});

test("sharpness comes back when lowering it bought nothing", () => {
  assert.deepEqual(run(() => 0.05), [1, 0.8, 1]);
});

test("a page left in the background is not a slow device", () => {
  assert.deepEqual(run(() => 1), [1]);
});
