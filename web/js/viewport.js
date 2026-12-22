// Framing for small screens, and how sharply to draw on a device that cannot keep up.
//
// Pure logic, no DOM.

/** Phones, upright or on their side. Matches the media queries in css/phone.css. */
export const PHONE_QUERY = "(max-width: 680px), (max-height: 480px)";

/**
 * Where to put the centre of the view, in clip space (-1 to 1, up is positive).
 *
 * An upright phone is taller than the tank, so the tank sits at the top and the notes get the
 * empty water below it. When a panel covers part of the screen, the centre moves to what is left.
 */
export function viewCentre({ width, height, zoom, restZoom, panel = null }) {
  if (panel && panel.width > width * 0.6) return { x: 0, y: 1 - panel.top / height };
  if (panel) return { x: panel.left / width - 1, y: 0 };
  const tank = Math.min(width, height) * Math.max(zoom, restZoom);
  return { x: 0, y: Math.max(0, height - tank) / height };
}

const SCALES = [1, 0.8, 0.65];
// Frames slower than this feel heavy; longer gaps mean the page was in the background.
const SLOW_FRAME = 1 / 38;
const PAUSED_FRAME = 0.4;
const FRAMES_PER_VERDICT = 90;
// Drawing fewer pixels must buy at least this much, or the drawing was not what is slow.
const WORTHWHILE = 0.92;

/** Lowers the drawing resolution when frames run late, and only if that helps. */
export class Sharpness {
  constructor() {
    this.level = 0;
    this.settled = false;
    this.before = null;
    this.restart();
  }

  get scale() {
    return SCALES[this.level];
  }

  restart() {
    this.frames = 0;
    this.seconds = 0;
  }

  /** @returns {boolean} true when the scale has changed */
  frame(seconds) {
    if (this.settled || seconds > PAUSED_FRAME) return false;
    this.seconds += seconds;
    if (++this.frames < FRAMES_PER_VERDICT) return false;
    const mean = this.seconds / this.frames;
    this.restart();
    if (this.before !== null && mean > this.before * WORTHWHILE) {
      this.level -= 1;
      this.settled = true;
      return true;
    }
    if (mean < SLOW_FRAME) return false;
    if (this.level === SCALES.length - 1) {
      this.settled = true;
      return false;
    }
    this.before = mean;
    this.level += 1;
    return true;
  }
}
