// Keyboard shortcuts. The shortcuts popover in index.html lists the same keys.

const TYPING = ["INPUT", "SELECT", "TEXTAREA"];
const DRAWERS = "#controls, #fossil-drawer, #inspector-card, #shortcuts-popover, #then-now, #trace";
const VOLUME_STEP = 0.05;

const shortcuts = () => document.getElementById("shortcuts-popover");

/** What each key does. Those in `openWater` leave the key alone while focus is in a drawer. */
function bindings(app) {
  return {
    anywhere: {
      h: () => app.setPanelOpen(!app.isPanelOpen(), { restoreFocus: true }),
      l: () => app.setPanelOpen(!app.isPanelOpen(), { restoreFocus: true }),
      "?": () => shortcuts()?.togglePopover?.(),
      e: () => app.toggleFossils(),
      g: () => app.startJump(),
      b: () => app.dropAncestors(),
      1: () => app.setWarp(1),
      4: () => app.setWarp(4),
      a: () => app.setAutoCamera(!app.autoCamera),
      f: () => app.frameHabitat(),
      n: () => app.newRandomSeed(),
      r: () => app.restartWorld(),
      m: () => app.sound.toggle(),
      escape: () => app.closeTopmost(),
    },
    openWater: {
      " ": () => app.togglePause(),
      arrowup: () => app.sound.setVolume(app.sound.volume + VOLUME_STEP),
      arrowdown: () => app.sound.setVolume(app.sound.volume - VOLUME_STEP),
    },
  };
}

export function listenForKeys(app) {
  const { anywhere, openWater } = bindings(app);
  window.addEventListener("keydown", (e) => {
    if (e.metaKey || e.ctrlKey || e.altKey || TYPING.includes(e.target?.tagName)) return;
    const key = e.key?.toLowerCase();
    if (app.jump) {
      if (key !== "escape" && key !== " ") return;
      e.preventDefault();
      app.jump.stop();
      return;
    }
    if (key === "escape" && shortcuts()?.matches(":popover-open")) return;
    const inDrawer = e.target instanceof Element && e.target.closest(DRAWERS);
    if (openWater[key] && !inDrawer) {
      e.preventDefault();
      openWater[key]();
    } else if (anywhere[key]) {
      if (key === "?") e.preventDefault();
      anywhere[key]();
    }
  });
}
