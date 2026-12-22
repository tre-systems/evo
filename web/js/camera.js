// Where the microscope points, and how it moves. Pure logic, no DOM.
//
// Positions are fractions of half the world, negated in x, as the shader expects. `rect` is the
// canvas on the page, in CSS pixels.

import { viewCentre } from "./viewport.js";
import { WORLD_SIZE } from "./worlds.js";

export const REST_ZOOM = 1.25;
const FOLLOW_ZOOM = 2.45;
const NEAR_ENOUGH = 2.2;
const MIN_ZOOM = 0.55;
const MAX_ZOOM = 8;
const HALF = WORLD_SIZE / 2;

// How quickly each way of moving closes the distance, per second.
export const PACE = {
  hand: { pan: 7.2, zoom: 6.8 },
  follow: { pan: 5.2, zoom: 3.8 },
  auto: { pan: 1.45, zoom: 1.15 },
};

const atRest = () => ({ zoom: REST_ZOOM, x: 0, y: 0 });
const clampZoom = (zoom) => Math.min(Math.max(zoom, MIN_ZOOM), MAX_ZOOM);

/** The world is square, so the longer side of the canvas shows water beyond it. */
function aspectScale(rect) {
  const aspect = rect.width / Math.max(rect.height, 1);
  return { x: Math.min(1, 1 / aspect), y: Math.min(1, aspect) };
}

export class Camera {
  constructor() {
    this.centre = null;
    this.reset();
  }

  /** Jump to the whole tank. */
  reset() {
    Object.assign(this, atRest());
    this.target = atRest();
  }

  /** Glide back to the whole tank. */
  goHome() {
    this.target = atRest();
  }

  /** Stop where it is. */
  hold() {
    this.target = { zoom: this.zoom, x: this.x, y: this.y };
  }

  comeClose() {
    if (this.target.zoom < NEAR_ENOUGH) this.target.zoom = FOLLOW_ZOOM;
  }

  lookAt(worldX, worldY) {
    this.target.x = -worldX / HALF;
    this.target.y = worldY / HALF;
  }

  /** Frame a crowd of the given radius. */
  frame(worldX, worldY, radius) {
    this.target.zoom = Math.min(Math.max((0.72 * HALF) / Math.max(radius, 1), 1.5), 3.4);
    this.lookAt(worldX, worldY);
  }

  toWorld(rect, clientX, clientY) {
    const { x, y } = this.toView(rect, clientX, clientY);
    return { worldX: (x - this.x) * HALF, worldY: -(y - this.y) * HALF };
  }

  /** A point on the page, as the camera position that would put the world's centre there. */
  toView(rect, clientX, clientY) {
    const scale = aspectScale(rect);
    const centre = this.centre ?? { x: 0, y: 0 };
    const ndcX = ((clientX - rect.left) / Math.max(rect.width, 1)) * 2 - 1 - centre.x;
    const ndcY = 1 - ((clientY - rect.top) / Math.max(rect.height, 1)) * 2 - centre.y;
    return { x: ndcX / (this.zoom * scale.x), y: ndcY / (this.zoom * scale.y) };
  }

  zoomBy(factor) {
    this.zoom = clampZoom(this.zoom * factor);
    this.target.zoom = this.zoom;
  }

  /** Move so that a place in the world lies under a point on the page. */
  put({ worldX, worldY }, rect, clientX, clientY) {
    const { x, y } = this.toView(rect, clientX, clientY);
    this.x = x - worldX / HALF;
    this.y = y + worldY / HALF;
    this.hold();
  }

  panBy(rect, dx, dy) {
    const scale = aspectScale(rect);
    this.x += dx / Math.max(rect.width / 2, 1) / (this.zoom * scale.x);
    this.y -= dy / Math.max(rect.height / 2, 1) / (this.zoom * scale.y);
    this.hold();
  }

  /** Close some of the distance to the target. With reduced motion it arrives at once. */
  glide(dt, pace, { rect, panel, reducedMotion = false }) {
    const seconds = Math.max(0.001, Math.min(dt, 0.1));
    const share = (rate) => (reducedMotion ? 1 : 1 - Math.exp(-seconds * rate));
    this.zoom += (this.target.zoom - this.zoom) * share(pace.zoom);
    this.x += (this.target.x - this.x) * share(pace.pan);
    this.y += (this.target.y - this.y) * share(pace.pan);
    this.recentre(rect, panel, share(pace.pan));
  }

  recentre({ width, height }, panel, share) {
    const target = viewCentre({ width, height, zoom: this.target.zoom, restZoom: REST_ZOOM, panel });
    this.centre ??= target;
    this.centre.x += (target.x - this.centre.x) * share;
    this.centre.y += (target.y - this.centre.y) * share;
  }

  /** What the renderer needs: the view with its centre moved to the free part of the screen. */
  view(rect) {
    const scale = aspectScale(rect);
    const centre = this.centre ?? { x: 0, y: 0 };
    return {
      zoom: this.zoom,
      x: this.x + centre.x / (this.zoom * scale.x),
      y: this.y + centre.y / (this.zoom * scale.y),
    };
  }
}
