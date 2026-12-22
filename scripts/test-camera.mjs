import assert from "node:assert/strict";
import { test } from "node:test";
import { Camera, PACE, REST_ZOOM } from "../web/js/camera.js";

const WIDE = { left: 0, top: 0, width: 1600, height: 900 };
const TALL = { left: 0, top: 0, width: 390, height: 844 };
const near = (a, b, message) => assert.ok(Math.abs(a - b) < 1e-6, `${message ?? ""} ${a} is not ${b}`);

/** A camera that has finished gliding to wherever it was told to go. */
function settled(rect, prepare = () => {}, panel = null) {
  const camera = new Camera();
  prepare(camera);
  camera.glide(1, PACE.hand, { rect, panel, reducedMotion: true });
  return camera;
}

test("the middle of a wide screen is the middle of the world", () => {
  const { worldX, worldY } = settled(WIDE).toWorld(WIDE, 800, 450);
  near(worldX, 0);
  near(worldY, 0);
});

test("what is looked at lands in the middle, and up is up", () => {
  const camera = settled(WIDE, (c) => c.lookAt(120, -80));
  const { worldX, worldY } = camera.toWorld(WIDE, 800, 450);
  near(worldX, 120);
  near(worldY, -80);
});

for (const rect of [WIDE, TALL]) {
  test(`a place put under the pointer stays there on a ${rect.width} px screen`, () => {
    const camera = settled(rect, (c) => c.lookAt(50, 30));
    const held = camera.toWorld(rect, 300, 200);
    camera.zoomBy(1.7);
    camera.put(held, rect, 340, 260);
    const { worldX, worldY } = camera.toWorld(rect, 340, 260);
    near(worldX, held.worldX);
    near(worldY, held.worldY);
    near(camera.target.x, camera.x, "the target follows");
  });

  test(`dragging carries the water with the finger on a ${rect.width} px screen`, () => {
    const camera = settled(rect);
    const held = camera.toWorld(rect, 200, 300);
    camera.panBy(rect, 40, -25);
    const { worldX, worldY } = camera.toWorld(rect, 240, 275);
    near(worldX, held.worldX);
    near(worldY, held.worldY);
  });
}

test("zoom stops at both ends", () => {
  const camera = new Camera();
  camera.zoomBy(1000);
  assert.equal(camera.zoom, 8);
  camera.zoomBy(0.00001);
  assert.equal(camera.zoom, 0.55);
});

test("following is slower than the hand, and reduced motion arrives at once", () => {
  const after = (pace, reducedMotion) => {
    const camera = new Camera();
    camera.lookAt(200, 0);
    camera.glide(0.1, pace, { rect: WIDE, panel: null, reducedMotion });
    return camera.x / camera.target.x;
  };
  assert.ok(after(PACE.auto) < after(PACE.follow));
  assert.ok(after(PACE.follow) < after(PACE.hand));
  assert.equal(after(PACE.auto, true), 1);
});

test("coming close leaves a view that is already close alone", () => {
  const camera = new Camera();
  camera.comeClose();
  assert.ok(camera.target.zoom > REST_ZOOM);
  camera.target.zoom = 5;
  camera.comeClose();
  assert.equal(camera.target.zoom, 5);
});
