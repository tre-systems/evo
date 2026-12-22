// The hand on the glass: dragging, pinching, zooming, and what a tap in the water means.

const WHEEL_ZOOM = 0.0012;
// A press that moves less than this is a tap.
const DRAG_PIXELS = 6;
// A click waits this long to see whether it is the first half of a double-click.
const FEED_DELAY_MS = 220;
// After a tap that did something else, a double-click is not meant for the water.
const QUIET_MS = 450;
const BLOOM_SIZE = 8;

const isMinorButton = (e) => e.pointerType === "mouse" && e.button !== 0;

/** How far from a creature a tap still picks it, in world units. Fingers are blunter. */
function pickRadius(e, zoom) {
  const coarse = e.pointerType === "touch" || window.matchMedia("(pointer: coarse)").matches;
  return Math.max(coarse ? 30 : 18, (coarse ? 52 : 34) / Math.max(zoom, 0.6));
}

export class Pointer {
  /**
   * @param {HTMLCanvasElement} canvas
   * @param {import("./camera.js").Camera} camera
   * @param {object} app what taps lead to: `grab`, `takeOver`, `pick`, `feed`, `bloom`, `hover`,
   *   `isFollowing`, `hasSelection`, `deselect`, `dismiss` and `wokeByTouch`
   */
  constructor(canvas, camera, app) {
    Object.assign(this, { canvas, camera, app });
    this.down = new Map();
    this.start = null;
    this.pinch = null;
    this.isTap = false;
    this.feedTimer = null;
    this.quietUntil = 0;
    const on = (type, act, passive = true) => canvas.addEventListener(type, act, { passive });
    on("wheel", (e) => this.wheel(e), false);
    on("pointerdown", (e) => this.press(e));
    on("pointermove", (e) => this.move(e));
    on("pointerup", (e) => this.release(e));
    on("pointercancel", (e) => this.release(e));
    on("pointerleave", () => app.hover(null));
    on("dblclick", (e) => this.doubleClick(e));
  }

  get rect() {
    return this.canvas.getBoundingClientRect();
  }

  worldAt(e) {
    return this.camera.toWorld(this.rect, e.clientX, e.clientY);
  }

  wheel(e) {
    e.preventDefault();
    this.app.takeOver();
    const under = this.worldAt(e);
    this.camera.zoomBy(Math.exp(-e.deltaY * WHEEL_ZOOM));
    // Keep the point under the pointer fixed while zooming, unless a creature is held in view.
    if (!this.app.isFollowing()) this.camera.put(under, this.rect, e.clientX, e.clientY);
  }

  press(e) {
    this.app.hover(null);
    if (isMinorButton(e)) return;
    clearTimeout(this.feedTimer);
    this.canvas.setPointerCapture(e.pointerId);
    this.down.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (this.down.size === 1) this.pressFirst(e);
    if (this.down.size === 2) {
      this.isTap = false;
      this.pinch = this.span();
    }
  }

  pressFirst(e) {
    this.start = { x: e.clientX, y: e.clientY };
    this.isDragging = false;
    this.wokeUi = e.pointerType === "touch" && this.app.wokeByTouch();
    // A press that closes something is spent on that.
    const dismissed = this.app.dismiss();
    this.isTap = !dismissed;
    if (dismissed || this.wokeUi) this.hush();
  }

  move(e) {
    if (e.pointerType === "mouse" && e.buttons === 0) this.app.hover({ x: e.clientX, y: e.clientY });
    const last = this.down.get(e.pointerId);
    if (!last) return;
    const [dx, dy] = [e.clientX - last.x, e.clientY - last.y];
    this.down.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (this.down.size === 2) this.pinchTo(this.span());
    else this.drag(e, dx, dy);
  }

  drag(e, dx, dy) {
    if (!this.isDragging && Math.hypot(e.clientX - this.start.x, e.clientY - this.start.y) > DRAG_PIXELS) {
      this.isDragging = true;
      this.isTap = false;
      this.app.grab();
    }
    if (this.isDragging) this.camera.panBy(this.rect, dx, dy);
  }

  /** The distance between two fingers, and the point between them. */
  span() {
    const [a, b] = [...this.down.values()];
    return { distance: Math.max(Math.hypot(b.x - a.x, b.y - a.y), 1), x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
  }

  /** Two fingers carry the water between them, so it zooms and moves at once. */
  pinchTo(next) {
    this.app.grab();
    this.isDragging = true;
    const { rect, pinch } = this;
    const held = this.camera.toWorld(rect, pinch.x, pinch.y);
    this.camera.zoomBy(next.distance / pinch.distance);
    this.camera.put(held, rect, next.x, next.y);
    this.pinch = next;
  }

  release(e) {
    if (isMinorButton(e)) return;
    const wasDown = this.down.delete(e.pointerId);
    if (!wasDown || this.down.size > 0 || !this.isTap || e.type === "pointercancel") return;
    this.tap(e);
  }

  tap(e) {
    const { worldX, worldY } = this.worldAt(e);
    if (e.shiftKey) {
      this.app.bloom(worldX, worldY, BLOOM_SIZE);
    } else if (this.app.pick(worldX, worldY, pickRadius(e, this.camera.zoom))) {
      this.hush();
    } else if (this.app.hasSelection()) {
      this.hush();
      this.app.deselect();
    } else if (this.wokeUi) {
      // The tap that brings the controls back never also feeds.
    } else if (e.pointerType === "touch") {
      this.app.feed(worldX, worldY);
    } else {
      this.feedTimer = setTimeout(() => this.app.feed(worldX, worldY), FEED_DELAY_MS);
    }
  }

  doubleClick(e) {
    clearTimeout(this.feedTimer);
    if (e.button !== 0 || Date.now() < this.quietUntil) return;
    const { worldX, worldY } = this.worldAt(e);
    this.app.bloom(worldX, worldY, BLOOM_SIZE);
  }

  hush() {
    this.quietUntil = Date.now() + QUIET_MS;
  }
}
