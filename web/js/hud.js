// The fossil record, the ribbon of lineages through time, and the specimen inspector with its live brain.

const ORGAN_META = [
  { key: "core", label: "Core", short: "Core", color: "#67d2eb" },
  { key: "photo", label: "Photo", short: "Photo", color: "#2bf08a" },
  { key: "flagellum", label: "Flagella", short: "Flag", color: "#42dcff" },
  { key: "eye", label: "Eyes", short: "Eyes", color: "#ffd248" },
  { key: "jaw", label: "Jaws", short: "Jaws", color: "#ff4e56" },
  { key: "armor", label: "Armor", short: "Armor", color: "#8ec6cf" },
];

const INPUT_LABELS = ["Food", "Ahead", "Prey", "Threat", "Kin", "Rock", "Light", "Energy", "Plume", "CPG"];
const OUTPUT_LABELS = ["Drive", "Turn", "Burst"];

const NEURON_INFO = {
  0: [
    "Food — lateral scent gradient toward nearest plankton or mineral",
    "Ahead — forward scent concentration straight ahead",
    "Prey — bearing toward smaller vulnerable organisms",
    "Threat — bearing toward larger jawed predators",
    "Kin — how crowded it is with members of the same clade",
    "Rock — repulsion signal from reef walls & obstacles",
    "Light — ambient solar irradiance at organism depth",
    "Energy — internal metabolic reserve fraction",
    "Plume — which side the scent of wounded creatures comes from",
    "CPG — rhythmic central pattern generator oscillator",
  ],
  1: Array.from({ length: 6 }, (_, i) => `Hidden H${i + 1} — hidden neuron that can hold a short memory`),
  2: [
    "Drive — forward flagellar thrust output",
    "Turn — left/right steering torque output",
    "Burst — high-energy lunge & evasion impulse",
  ],
};

const SHOCK_MAX_TICKS = {
  0: 420, // Solar Dim: 14 s @ 30 TPS
  2: 360, // Mutagen: 12 s @ 30 TPS
};

function hueToCss(h, s = 82, l = 58, a = 1) {
  const deg = (((h % 1) + 1) % 1) * 360;
  return `hsla(${deg.toFixed(1)}, ${s}%, ${l}%, ${a})`;
}

function syncCanvasSize(canvas, cachedSize, fallbackW, fallbackH) {
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const w = Math.max(48, Math.round(cachedSize?.w || Number(canvas.getAttribute("width")) || fallbackW));
  const h = Math.max(36, Math.round(cachedSize?.h || Number(canvas.getAttribute("height")) || fallbackH));
  const pw = Math.round(w * dpr);
  const ph = Math.round(h * dpr);
  if (canvas.width !== pw || canvas.height !== ph) {
    canvas.width = pw;
    canvas.height = ph;
  }
  const ctx = canvas.getContext("2d");
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, w, h);
  return { ctx, w, h };
}

/**
 * Draw the cells of a living creature or of a
 * preserved fossil onto a HiDPI 2D canvas.
 */
export function drawSpecimenAnatomy(canvas, { cells, bonds, hue, bounding_radius }, { showAxes = false, size = null } = {}) {
  if (!canvas || !cells || cells.length === 0) return;
  const { ctx, w, h } = syncCanvasSize(canvas, size, 116, 148);

  const cx = w * 0.5;
  const cy = h * 0.52;
  const bound = Math.max(bounding_radius || 14, 11);
  const scale = (Math.min(w, h) * 0.36) / bound;

  if (showAxes) {
    ctx.strokeStyle = "rgba(154, 212, 240, 0.08)";
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(cx, 13);
    ctx.lineTo(cx, h - 6);
    ctx.moveTo(6, cy);
    ctx.lineTo(w - 6, cy);
    ctx.stroke();

    // Subtle anterior direction tick (▲) pointing toward organism forward (+lx → up)
    ctx.fillStyle = "rgba(86, 224, 200, 0.72)";
    ctx.beginPath();
    ctx.moveTo(cx, 5);
    ctx.lineTo(cx - 4, 11.5);
    ctx.lineTo(cx + 4, 11.5);
    ctx.closePath();
    ctx.fill();
  }

  // Rotate anterior (+x in organism frame) upward (-y on canvas), so every drawing faces the same way.
  const toCanvas = (lx, ly) => [cx + ly * scale, cy - lx * scale];

  // 1. Cytoplasmic bridges
  ctx.strokeStyle = hueToCss(hue, 72, 62, 0.58);
  ctx.lineCap = "round";
  for (const [pIdx, cIdx] of bonds || []) {
    const a = cells[pIdx];
    const b = cells[cIdx];
    if (!a || !b) continue;
    const [x0, y0] = toCanvas(a.lx, a.ly);
    const [x1, y1] = toCanvas(b.lx, b.ly);
    ctx.lineWidth = Math.max(2, Math.min(a.r, b.r) * scale * 0.72);
    ctx.beginPath();
    ctx.moveTo(x0, y0);
    ctx.lineTo(x1, y1);
    ctx.stroke();
  }

  // 2. Specialized cells
  for (const c of cells) {
    const [x, y] = toCanvas(c.lx, c.ly);
    const r = Math.max(2.6, c.r * scale);
    const meta = ORGAN_META[c.cell_type] || ORGAN_META[0];
    // Outward organ direction in canvas coords (since +lx maps to -cy, angle rotates by -PI/2)
    const dirX = Math.sin(c.angle || 0);
    const dirY = -Math.cos(c.angle || 0);

    // Flagellum undulating tail
    if (c.cell_type === 2) {
      ctx.strokeStyle = "#5ee7ff";
      ctx.lineWidth = Math.max(1.3, r * 0.32);
      ctx.beginPath();
      ctx.moveTo(x, y);
      const midX = x + dirX * r * 1.4 - dirY * r * 0.45;
      const midY = y + dirY * r * 1.4 + dirX * r * 0.45;
      const tipX = x + dirX * r * 2.55;
      const tipY = y + dirY * r * 2.55;
      ctx.quadraticCurveTo(midX, midY, tipX, tipY);
      ctx.stroke();
    }

    // Jaw twin pincers
    if (c.cell_type === 4) {
      ctx.strokeStyle = "#ff6870";
      ctx.lineWidth = Math.max(1.4, r * 0.30);
      for (const s of [-1, 1]) {
        const px = -dirY * s;
        const py = dirX * s;
        ctx.beginPath();
        ctx.moveTo(x + px * r * 0.35, y + py * r * 0.35);
        ctx.quadraticCurveTo(
          x + dirX * r * 1.15 + px * r * 0.75,
          y + dirY * r * 1.15 + py * r * 0.75,
          x + dirX * r * 1.65 + px * r * 0.22,
          y + dirY * r * 1.65 + py * r * 0.22
        );
        ctx.stroke();
      }
    }

    // Cell body
    ctx.beginPath();
    if (c.cell_type === 5) {
      // Hexagonal armor plate
      for (let k = 0; k < 6; k++) {
        const a = (k * Math.PI) / 3;
        const hx = x + Math.cos(a) * r * 1.08;
        const hy = y + Math.sin(a) * r * 1.08;
        if (k === 0) ctx.moveTo(hx, hy);
        else ctx.lineTo(hx, hy);
      }
      ctx.closePath();
    } else {
      ctx.arc(x, y, r, 0, Math.PI * 2);
    }

    ctx.fillStyle = c.cell_type === 0 ? hueToCss(hue, 78, 56, 0.85) : meta.color;
    ctx.globalAlpha = c.cell_type === 0 ? 0.92 : 0.82;
    ctx.fill();
    ctx.globalAlpha = 1;
    ctx.strokeStyle = "rgba(255, 255, 255, 0.55)";
    ctx.lineWidth = 0.9;
    ctx.stroke();

    // Inner nucleus or eye pupil
    if (c.cell_type === 0) {
      ctx.beginPath();
      ctx.arc(x, y, r * 0.34, 0, Math.PI * 2);
      ctx.fillStyle = "rgba(255, 255, 255, 0.85)";
      ctx.fill();
    } else if (c.cell_type === 3) {
      ctx.beginPath();
      ctx.arc(x + dirX * r * 0.32, y + dirY * r * 0.32, r * 0.36, 0, Math.PI * 2);
      ctx.fillStyle = "#080c16";
      ctx.fill();
    }
  }
}

/**
 * Draw the brain as it fires: 10 senses, 6 hidden neurons, 3 outputs and the direct links between them,
 * with boosted hidden→hidden recurrent arcs, self-loops, and node hit targets for hover tooltips.
 */
function drawLiveBrain(canvas, brain, { size = null, hoveredNode = null } = {}) {
  if (!canvas || !brain) return [];
  const { ctx, w, h } = syncCanvasSize(canvas, size, 216, 148);

  const inputs = brain.inputs || [];
  const hidden = brain.hidden || [];
  const outputs = brain.outputs || [];

  const padY = 12;
  const xCols = [48, w * 0.54, w - 42];
  const layerPos = (count, col) => {
    const out = [];
    const span = h - padY * 2;
    for (let i = 0; i < count; i++) {
      const y = count === 1 ? h * 0.5 : padY + (i / (count - 1)) * span;
      out.push([xCols[col], y]);
    }
    return out;
  };

  const pos = [
    layerPos(inputs.length, 0),
    layerPos(hidden.length, 1),
    layerPos(outputs.length, 2),
  ];
  const acts = [inputs, hidden, outputs];

  // 1a. Feedforward & Braitenberg skip synapses underneath recurrent highlights
  const synapses = brain.synapses || [];
  for (const [fl, fi, tl, ti, weight] of synapses) {
    if (fl === 1 && tl === 1) continue;
    const p0 = pos[fl]?.[fi];
    const p1 = pos[tl]?.[ti];
    if (!p0 || !p1) continue;
    const preAct = Math.abs(acts[fl]?.[fi] ?? 0);
    const strength = Math.min(1, Math.abs(weight) / 2.2);
    const isHovEdge =
      hoveredNode &&
      ((hoveredNode.l === fl && hoveredNode.i === fi) ||
        (hoveredNode.l === tl && hoveredNode.i === ti));
    const dimOther = hoveredNode && !isHovEdge;
    const alpha = dimOther
      ? 0.06
      : isHovEdge
        ? 0.55 + strength * 0.42
        : 0.16 + strength * 0.32 + preAct * strength * 0.38;
    ctx.strokeStyle =
      weight >= 0
        ? `rgba(86, 224, 200, ${alpha.toFixed(2)})`
        : `rgba(255, 102, 114, ${alpha.toFixed(2)})`;
    ctx.lineWidth = (isHovEdge ? 1.15 : 0.65) + strength * (isHovEdge ? 1.65 : 1.35);
    ctx.beginPath();
    ctx.moveTo(p0[0], p0[1]);
    if (fl === 0 && tl === 2) {
      ctx.quadraticCurveTo(w * 0.56, (p0[1] + p1[1]) * 0.5 - 12, p1[0], p1[1]);
    } else {
      ctx.lineTo(p1[0], p1[1]);
    }
    ctx.stroke();
  }

  // 1b. Boosted hidden→hidden curved recurrent arcs & self-loops for clear memory topology
  for (const [fl, fi, tl, ti, weight] of synapses) {
    if (fl !== 1 || tl !== 1) continue;
    const p0 = pos[1]?.[fi];
    const p1 = pos[1]?.[ti];
    if (!p0 || !p1) continue;
    const preAct = Math.abs(hidden[fi] ?? 0);
    const strength = Math.min(1, Math.abs(weight) / 1.9);
    const isHovEdge =
      hoveredNode &&
      hoveredNode.l === 1 &&
      (hoveredNode.i === fi || hoveredNode.i === ti);
    const dimOther = hoveredNode && !isHovEdge;
    const alpha = dimOther
      ? 0.09
      : isHovEdge
        ? 0.72 + strength * 0.28
        : 0.34 + strength * 0.36 + preAct * 0.26;
    ctx.save();
    ctx.strokeStyle =
      weight >= 0
        ? `rgba(104, 244, 222, ${Math.min(1, alpha).toFixed(2)})`
        : `rgba(255, 118, 130, ${Math.min(1, alpha).toFixed(2)})`;
    ctx.lineWidth = (isHovEdge ? 1.45 : 0.95) + strength * 1.25;
    ctx.beginPath();
    if (fi === ti) {
      const side = fi % 2 === 0 ? -1 : 1;
      const lr = 8.2;
      ctx.setLineDash([2.5, 1.5]);
      ctx.arc(p0[0] + side * lr, p0[1], lr * 0.78, 0, Math.PI * 2);
    } else {
      const dy = p1[1] - p0[1];
      const dir = fi < ti ? -1 : 1;
      const bulge = (16 + Math.min(26, Math.abs(dy) * 0.34)) * dir;
      ctx.moveTo(p0[0], p0[1]);
      ctx.quadraticCurveTo(p0[0] + bulge, (p0[1] + p1[1]) * 0.5, p1[0], p1[1]);
    }
    ctx.stroke();
    ctx.restore();
  }

  // 2. Neurons and labels, noting where each one is for hovering
  const targets = [];
  ctx.font = '9.5px "JetBrains Mono", monospace';
  ctx.textBaseline = "middle";
  for (let l = 0; l < 3; l++) {
    for (let i = 0; i < pos[l].length; i++) {
      const [x, y] = pos[l][i];
      const v = acts[l][i] ?? 0;
      const mag = Math.min(1, Math.abs(v));
      const isHov = hoveredNode && hoveredNode.l === l && hoveredNode.i === i;
      const r = (l === 2 ? 4.6 : l === 1 ? 4.0 : 3.5) + (isHov ? 1.5 : 0);

      if (isHov) {
        ctx.beginPath();
        ctx.arc(x, y, r + 3.2, 0, Math.PI * 2);
        ctx.strokeStyle = "rgba(255, 255, 255, 0.75)";
        ctx.lineWidth = 1.2;
        ctx.stroke();
      }

      ctx.beginPath();
      ctx.arc(x, y, r, 0, Math.PI * 2);
      ctx.fillStyle =
        v >= 0
          ? `rgba(98, 238, 214, ${(0.24 + mag * 0.76).toFixed(2)})`
          : `rgba(255, 112, 122, ${(0.24 + mag * 0.76).toFixed(2)})`;
      ctx.fill();
      ctx.strokeStyle = isHov ? "#ffffff" : "rgba(255, 255, 255, 0.48)";
      ctx.lineWidth = isHov ? 1.2 : 0.85;
      ctx.stroke();

      if (l === 0) {
        ctx.fillStyle = isHov ? "#ffffff" : "rgba(210, 228, 245, 0.76)";
        ctx.textAlign = "right";
        ctx.fillText(INPUT_LABELS[i] || `S${i}`, x - 7, y);
      } else if (l === 2) {
        ctx.fillStyle = isHov ? "#ffffff" : "rgba(218, 236, 250, 0.88)";
        ctx.textAlign = "left";
        ctx.fillText(OUTPUT_LABELS[i] || `M${i}`, x + 7, y);
      }

      targets.push({ l, i, x, y, v });
    }
  }
  return targets;
}

export class EvolutionHud {
  constructor({
    onSelectClade,
    onClearInspection,
    onToggleFollow,
    onFossilsOpened,
    onFossilsClosed,
    onInspectorOpened,
    onSpecimenDied,
  }) {
    this.onSelectClade = onSelectClade;
    this.onClearInspection = onClearInspection;
    this.onToggleFollow = onToggleFollow;
    this.onFossilsOpened = onFossilsOpened;
    this.onFossilsClosed = onFossilsClosed;
    this.onInspectorOpened = onInspectorOpened;
    this.onSpecimenDied = onSpecimenDied;

    this.dockGen = document.getElementById("hud-gen");
    this.dockPop = document.getElementById("hud-pop");
    this.dockCells = document.getElementById("hud-cells");

    this.fossilDrawer = document.getElementById("fossil-drawer");
    this.fossilSummary = document.getElementById("fossil-summary");
    this.fossilMetrics = document.getElementById("fossil-metrics");
    this.fossilStrip = document.getElementById("fossil-strip");
    this.organPills = document.getElementById("organ-mix-pills");
    this.mullerCanvas = document.getElementById("muller-canvas");
    this.mullerTooltip = document.getElementById("muller-tooltip");
    this.mullerStartAxis = document.getElementById("muller-start-axis");
    this.mullerNowAxis = document.getElementById("muller-now-axis");
    this.mullerCaption = document.getElementById("muller-caption");
    this.fossilsBtn = document.getElementById("fossils-btn");
    this.dockStatusBtn = document.getElementById("dock-status-btn");

    this.inspectorCard = document.getElementById("inspector-card");
    this.inspectSwatch = document.getElementById("inspect-swatch");
    this.inspectTitle = document.getElementById("inspect-title");
    this.inspectRole = document.getElementById("inspect-role");
    this.inspectMeta = document.getElementById("inspect-meta");
    this.inspectParentBtn = document.getElementById("inspect-parent-btn");
    this.inspectIsolateBtn = document.getElementById("inspect-isolate-btn");
    this.inspectSynCount = document.getElementById("inspect-syn-count");
    this.inspectOrgans = document.getElementById("inspect-organs");
    this.inspectEnergy = document.getElementById("inspect-energy");
    this.inspectEnergyFill = document.getElementById("inspect-energy-fill");
    this.inspectAge = document.getElementById("inspect-age");
    this.inspectAgeFill = document.getElementById("inspect-age-fill");
    this.inspectOffspring = document.getElementById("inspect-offspring");
    this.inspectKills = document.getElementById("inspect-kills");
    this.inspectToxin = document.getElementById("inspect-toxin");
    this.inspectToxinFill = document.getElementById("inspect-toxin-fill");
    this.inspectResist = document.getElementById("inspect-resist");
    this.inspectResistFill = document.getElementById("inspect-resist-fill");
    this.inspectCamo = document.getElementById("inspect-camo");
    this.inspectCamoFill = document.getElementById("inspect-camo-fill");
    this.inspectImmunity = document.getElementById("inspect-immunity");
    this.inspectImmunityFill = document.getElementById("inspect-immunity-fill");
    this.inspectDisplay = document.getElementById("inspect-display");
    this.inspectDisplayFill = document.getElementById("inspect-display-fill");
    this.inspectAggression = document.getElementById("inspect-aggression");
    this.inspectAggressionFill = document.getElementById("inspect-aggression-fill");
    this.inspectSymbiosis = document.getElementById("inspect-symbiosis");
    this.inspectSymbiosisFill = document.getElementById("inspect-symbiosis-fill");
    this.inspectLife = document.getElementById("inspect-life");
    this.inspectLifeFill = document.getElementById("inspect-life-fill");
    this.inspectEcoBadges = document.getElementById("inspect-ecology-badges");
    this.inspectFollowBtn = document.getElementById("inspect-follow-btn");
    this.inspectFollowLabel = document.getElementById("inspect-follow-label");
    this.anatomyCanvas = document.getElementById("anatomy-canvas");
    this.brainCanvas = document.getElementById("brain-canvas");
    this.brainTooltip = document.getElementById("brain-tooltip");

    this.highlightedClade = 0;
    this.lastColumnBands = [];
    this.mullerHover = null;
    this.mullerKeyIdx = -1;
    this.brainTargets = [];
    this.hoveredBrainNode = null;
    this.lastFossilSig = "";
    this.lastOrganSig = "";
    this.lastMixSig = "";
    this.lastMetricsSig = "";
    this.lastAnatomyId = -1;
    this.lastInspected = null;
    this.lastPayload = null;
    this.suppressDeathNotice = false;
    this.canvasSizes = new Map();

    this.installResizeObserver();
    this.bindEvents();
  }

  installResizeObserver() {
    if (typeof ResizeObserver !== "function") return;
    this.resizeObserver = new ResizeObserver((entries) => {
      for (const entry of entries) {
        const { width, height } = entry.contentRect;
        if (width <= 0 || height <= 0) continue;
        const target = entry.target;
        this.canvasSizes.set(target, { w: width, h: height });
        if (target === this.mullerCanvas && this.isFossilsOpen() && this.lastPayload) {
          this.drawMuller(this.lastPayload.snapshots || []);
        } else if (target === this.anatomyCanvas && this.lastInspected?.alive) {
          drawSpecimenAnatomy(this.anatomyCanvas, this.lastInspected, {
            showAxes: true,
            size: { w: width, h: height },
          });
        } else if (target === this.brainCanvas && this.lastInspected?.alive) {
          this.brainTargets = drawLiveBrain(this.brainCanvas, this.lastInspected.brain, {
            size: { w: width, h: height },
            hoveredNode: this.hoveredBrainNode,
          });
        }
      }
    });
    for (const cv of [this.anatomyCanvas, this.brainCanvas, this.mullerCanvas]) {
      if (cv) this.resizeObserver.observe(cv);
    }
  }

  reset() {
    this.highlightedClade = 0;
    this.lastColumnBands = [];
    this.mullerHover = null;
    this.mullerKeyIdx = -1;
    this.brainTargets = [];
    this.hoveredBrainNode = null;
    this.lastFossilSig = "";
    this.lastOrganSig = "";
    this.lastMixSig = "";
    this.lastMetricsSig = "";
    this.lastAnatomyId = -1;
    this.lastInspected = null;
    this.lastPayload = null;
    this.suppressDeathNotice = true;
    if (this.inspectorCard) this.inspectorCard.hidden = true;
    if (this.fossilMetrics) this.fossilMetrics.hidden = true;
    if (this.mullerTooltip) this.mullerTooltip.hidden = true;
    if (this.brainTooltip) this.brainTooltip.hidden = true;
    this.updateShockButtons([0, 0]);
  }

  bindEvents() {
    const toggleDrawer = () => this.toggleFossils();
    this.fossilsBtn?.addEventListener("click", toggleDrawer);
    this.dockStatusBtn?.addEventListener("click", toggleDrawer);
    document.getElementById("fossil-close-btn")?.addEventListener("click", () => this.setFossilsOpen(false));

    document.getElementById("inspect-close-btn")?.addEventListener("click", () => {
      this.onClearInspection?.();
    });
    this.inspectFollowBtn?.addEventListener("click", () => {
      this.onToggleFollow?.();
    });
    this.inspectIsolateBtn?.addEventListener("click", () => {
      if (!this.lastInspected?.clade_id) return;
      const cid = this.lastInspected.clade_id;
      const next = this.highlightedClade === cid ? 0 : cid;
      this.onSelectClade?.(next);
    });
    this.inspectParentBtn?.addEventListener("click", () => {
      const pid = this.lastInspected?.parent_clade || 0;
      if (pid <= 0 || this.inspectParentBtn.getAttribute("aria-disabled") === "true") return;
      const next = this.highlightedClade === pid ? 0 : pid;
      this.onSelectClade?.(next);
    });

    // Muller plot hover crosshair + click + keyboard cycling
    this.mullerCanvas?.addEventListener("pointermove", (e) => {
      const hit = this.hitTestMuller(e.clientX, e.clientY);
      if (hit) {
        this.mullerHover = hit;
        this.positionMullerTooltip(hit);
      } else {
        this.mullerHover = null;
        if (this.mullerTooltip) this.mullerTooltip.hidden = true;
      }
      if (this.lastPayload?.snapshots) {
        this.drawMuller(this.lastPayload.snapshots);
      }
    });
    this.mullerCanvas?.addEventListener("pointerleave", () => {
      this.mullerHover = null;
      if (this.mullerTooltip) this.mullerTooltip.hidden = true;
      if (this.lastPayload?.snapshots) {
        this.drawMuller(this.lastPayload.snapshots);
      }
    });
    this.mullerCanvas?.addEventListener("click", (e) => {
      const hit = this.hitTestMuller(e.clientX, e.clientY);
      if (!hit || hit.id === 0) {
        this.onSelectClade?.(0);
      } else {
        const next = hit.id === this.highlightedClade ? 0 : hit.id;
        this.onSelectClade?.(next);
      }
    });
    this.mullerCanvas?.addEventListener("keydown", (e) => {
      const ids = this.livingClades();
      if (ids.length === 0) return;
      if (e.key === "ArrowRight" || e.key === "ArrowDown") {
        e.preventDefault();
        this.mullerKeyIdx = (this.mullerKeyIdx + 1) % ids.length;
        this.onSelectClade?.(ids[this.mullerKeyIdx]);
      } else if (e.key === "ArrowLeft" || e.key === "ArrowUp") {
        e.preventDefault();
        this.mullerKeyIdx = (this.mullerKeyIdx - 1 + ids.length) % ids.length;
        this.onSelectClade?.(ids[this.mullerKeyIdx]);
      } else if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        if (this.mullerKeyIdx >= 0 && this.mullerKeyIdx < ids.length) {
          const cid = ids[this.mullerKeyIdx];
          this.onSelectClade?.(cid === this.highlightedClade ? 0 : cid);
        }
      } else if (e.key === "Escape" && this.highlightedClade > 0) {
        e.preventDefault();
        e.stopPropagation();
        this.onSelectClade?.(0);
      }
    });

    // Live Neural Net neuron hover tooltips
    this.brainCanvas?.addEventListener("pointermove", (e) => {
      const rect = this.brainCanvas.getBoundingClientRect();
      const px = e.clientX - rect.left;
      const py = e.clientY - rect.top;
      let best = null;
      let bestDist = 14;
      for (const t of this.brainTargets) {
        const d = Math.hypot(px - t.x, py - t.y);
        if (d < bestDist) {
          bestDist = d;
          best = t;
        }
      }
      this.hoveredBrainNode = best;
      if (best && this.brainTooltip) {
        const desc = NEURON_INFO[best.l]?.[best.i] || `Node ${best.i}`;
        const sign = best.v >= 0 ? "+" : "";
        this.brainTooltip.textContent = `${sign}${best.v.toFixed(2)} · ${desc}`;
        this.brainTooltip.hidden = false;
        const left = best.x < rect.width * 0.55 ? Math.min(rect.width - 120, best.x + 12) : Math.max(4, best.x - 170);
        const top = Math.max(4, Math.min(rect.height - 46, best.y - 18));
        this.brainTooltip.style.left = `${left}px`;
        this.brainTooltip.style.top = `${top}px`;
      } else if (this.brainTooltip) {
        this.brainTooltip.hidden = true;
      }
      if (this.lastInspected?.alive) {
        this.brainTargets = drawLiveBrain(this.brainCanvas, this.lastInspected.brain, {
          size: this.canvasSizes.get(this.brainCanvas) || null,
          hoveredNode: this.hoveredBrainNode,
        });
      }
    });
    this.brainCanvas?.addEventListener("pointerleave", () => {
      this.hoveredBrainNode = null;
      if (this.brainTooltip) this.brainTooltip.hidden = true;
      if (this.lastInspected?.alive) {
        this.brainTargets = drawLiveBrain(this.brainCanvas, this.lastInspected.brain, {
          size: this.canvasSizes.get(this.brainCanvas) || null,
          hoveredNode: null,
        });
      }
    });
  }

  updateShockButtons(shocks) {
    const dimTicks = shocks?.[0] ?? 0;
    const mutTicks = shocks?.[1] ?? 0;
    const entries = [
      [0, dimTicks, SHOCK_MAX_TICKS[0]],
      [2, mutTicks, SHOCK_MAX_TICKS[2]],
    ];
    for (const [kind, rem, maxTicks] of entries) {
      const btn = document.querySelector(`.shock-btn[data-shock="${kind}"]`);
      if (!btn) continue;
      const active = rem > 0;
      const frac = active ? Math.max(0, Math.min(1, rem / maxTicks)) : 0;
      btn.classList.toggle("is-active", active);
      btn.setAttribute("aria-pressed", String(active));
      btn.style.setProperty("--shock-progress", frac.toFixed(3));
      const timerEl = btn.querySelector(".shock-time");
      if (timerEl) {
        timerEl.textContent = active ? `${Math.max(1, Math.ceil(rem / 30))}s` : "";
      }
    }
  }

  isFossilsOpen() {
    return Boolean(this.fossilDrawer && !this.fossilDrawer.hidden);
  }

  isInspectorOpen() {
    return Boolean(this.inspectorCard && !this.inspectorCard.hidden);
  }

  toggleFossils() {
    this.setFossilsOpen(!this.isFossilsOpen());
  }

  setFossilsOpen(open) {
    if (!this.fossilDrawer) return;
    const wasOpen = this.isFossilsOpen();
    this.fossilDrawer.hidden = !open;
    this.fossilsBtn?.setAttribute("aria-expanded", String(open));
    this.dockStatusBtn?.setAttribute("aria-expanded", String(open));
    if (open) {
      if (!wasOpen) this.onFossilsOpened?.();
      if (this.lastPayload) {
        this.renderFossilStrip(this.lastPayload);
        this.drawMuller(this.lastPayload.snapshots || []);
      }
    } else if (wasOpen) {
      this.mullerHover = null;
      if (this.mullerTooltip) this.mullerTooltip.hidden = true;
      this.onFossilsClosed?.();
    }
  }

  setFollowState(following) {
    const on = Boolean(following);
    this.inspectFollowBtn?.setAttribute("aria-pressed", String(on));
    if (this.inspectFollowLabel) {
      this.inspectFollowLabel.textContent = on ? "Following" : "Follow";
    }
  }

  update({ payload, highlightedClade, inspected }) {
    this.highlightedClade = highlightedClade || 0;
    this.lastPayload = payload;

    const snaps = payload?.snapshots || [];
    if (snaps.length > 0) {
      const latest = snaps[snaps.length - 1];
      if (this.dockGen) this.dockGen.textContent = `Gen ${latest.max_gen}`;
      if (this.dockPop) this.dockPop.textContent = `${latest.pop}`;
      if (this.dockCells) this.dockCells.textContent = `${latest.mean_cells.toFixed(1)} cells`;

      if (this.isFossilsOpen()) {
        if (this.fossilSummary) {
          const cladeN = latest.active_clades;
          const cladeWord = cladeN === 1 ? "clade" : "clades";
          const anc = payload.ancestor_alive > 0 ? ` · ${payload.ancestor_alive} Gen-0 alive` : "";
          this.fossilSummary.innerHTML =
            `${cladeN} ${cladeWord} · ` +
            `<span title="Mean active synaptic weights per living neural network">${latest.mean_synapses.toFixed(0)} syn</span>` +
            anc;
        }
        if (this.mullerStartAxis) {
          this.mullerStartAxis.textContent = `Gen ${snaps[0].max_gen}`;
        }
        if (this.mullerNowAxis) {
          this.mullerNowAxis.textContent = `Gen ${latest.max_gen}`;
        }
        if (this.fossilMetrics) {
          const chips = [];
          if (typeof payload.shannon_diversity === "number" && Number.isFinite(payload.shannon_diversity)) {
            chips.push(
              `<span class="metric-chip" title="Shannon diversity index H′ (in nats): higher means more evenly balanced living clades">H′ <b>${payload.shannon_diversity.toFixed(2)}</b></span>`,
            );
          }
          if (typeof payload.extinction_count === "number" && Number.isFinite(payload.extinction_count)) {
            chips.push(
              `<span class="metric-chip" title="Cumulative established clades that have gone extinct"><b>${payload.extinction_count}</b> extinct</span>`,
            );
          }
          if (typeof payload.mean_hunting_score === "number" && Number.isFinite(payload.mean_hunting_score)) {
            const predHunt =
              typeof payload.mean_predator_hunting_score === "number" &&
              Number.isFinite(payload.mean_predator_hunting_score)
                ? ` · predators only: ${payload.mean_predator_hunting_score.toFixed(2)}`
                : "";
            chips.push(
              `<span class="metric-chip" title="Mean predation hunting index (0–1) across living organisms${predHunt}">hunt <b>${payload.mean_hunting_score.toFixed(2)}</b></span>`,
            );
          }
          if (typeof payload.predator_share === "number" && Number.isFinite(payload.predator_share)) {
            chips.push(
              `<span class="metric-chip" title="Share of living organisms carrying at least one jaw cell">pred <b>${Math.round(payload.predator_share * 100)}%</b></span>`,
            );
          }
          if (typeof latest.mean_toxin === "number" && Number.isFinite(latest.mean_toxin)) {
            chips.push(
              `<span class="metric-chip" title="Mean population venom potency (aposematic chemical defense)">tox <b>${Math.round(latest.mean_toxin * 100)}%</b></span>`,
            );
          }
          if (typeof latest.mean_resist === "number" && Number.isFinite(latest.mean_resist)) {
            chips.push(
              `<span class="metric-chip" title="Mean population venom resistance (predator detoxification)">res <b>${Math.round(latest.mean_resist * 100)}%</b></span>`,
            );
          }
          if (typeof latest.mean_camo === "number" && Number.isFinite(latest.mean_camo)) {
            chips.push(
              `<span class="metric-chip" title="Mean population cryptic camouflage (reduces eye detection range)">cam <b>${Math.round(latest.mean_camo * 100)}%</b></span>`,
            );
          }
          if (typeof payload.producer_share === "number" && Number.isFinite(payload.producer_share)) {
            chips.push(
              `<span class="metric-chip" title="Food web: share deriving dominant energy from sunlight">prod <b>${Math.round(payload.producer_share * 100)}%</b></span>`,
            );
          }
          if (typeof payload.grazer_share === "number" && Number.isFinite(payload.grazer_share)) {
            chips.push(
              `<span class="metric-chip" title="Food web: share acting mainly as plankton/mineral grazers">grz <b>${Math.round(payload.grazer_share * 100)}%</b></span>`,
            );
          }
          if (typeof payload.symbiont_pairs === "number" && payload.symbiont_pairs > 0) {
            chips.push(
              `<span class="metric-chip" title="Pairs from different lineages sharing energy">sym <b>${payload.symbiont_pairs}</b></span>`,
            );
          }
          if (typeof payload.active_matings === "number" && payload.active_matings > 0) {
            chips.push(
              `<span class="metric-chip" title="Active courting biparental pairs">mate <b>${payload.active_matings}</b></span>`,
            );
          }
          if (typeof payload.infected_count === "number" && payload.infected_count > 0) {
            chips.push(
              `<span class="metric-chip" title="Organisms currently carrying an active pathogen strain">inf <b>${payload.infected_count}</b></span>`,
            );
          }
          if (typeof latest.mean_immunity === "number" && Number.isFinite(latest.mean_immunity)) {
            chips.push(
              `<span class="metric-chip" title="Mean population immune resistance against pathogens">imm <b>${Math.round(latest.mean_immunity * 100)}%</b></span>`,
            );
          }
          if (chips.length > 0) {
            const sig = chips.join("|");
            if (sig !== this.lastMetricsSig) {
              this.lastMetricsSig = sig;
              this.fossilMetrics.innerHTML = chips.join("");
            }
            this.fossilMetrics.hidden = false;
          } else {
            this.fossilMetrics.hidden = true;
          }
        }
        if (this.organPills) {
          const mixItems = [
            [ORGAN_META[1], Math.round(latest.photo_share * 100)],
            [ORGAN_META[2], Math.round(latest.flagellum_share * 100)],
            [ORGAN_META[3], Math.round(latest.eye_share * 100)],
            [ORGAN_META[4], Math.round(latest.jaw_share * 100)],
            [ORGAN_META[5], Math.round(latest.armor_share * 100)],
          ];
          const mixSig = mixItems.map(([, pct]) => pct).join(",");
          if (mixSig !== this.lastMixSig) {
            this.lastMixSig = mixSig;
            this.organPills.innerHTML = mixItems
              .map(
                ([m, pct]) =>
                  `<span class="organ-dot" title="${m.label}: ${pct}% of organ cells, not counting cores"><i style="background:${m.color}" aria-hidden="true"></i>${m.short} <strong>${pct}%</strong></span>`,
              )
              .join("");
          }
        }
        this.renderFossilStrip(payload);
        this.syncFossilCardPressed();
        this.drawMuller(snaps);
      }
    }

    if (this.mullerCaption) {
      this.mullerCaption.textContent =
        this.highlightedClade > 0
          ? `Isolating Clade #${this.highlightedClade} · choose it again to clear`
          : "Lineages over time. Choose a band to see it alone.";
    }

    this.renderInspector(inspected, snaps);
  }

  renderFossilStrip(payload) {
    if (!this.fossilStrip) return;
    const items = [...(payload.fossils || [])];
    const live = payload.current_dominant;
    const sig =
      items.map((f) => `${f.generation}:${f.clade_id}:${f.cell_count}`).join("|") +
      "#" +
      (live ? `${live.generation}:${live.clade_id}:${live.cell_count}` : "");
    if (sig === this.lastFossilSig) return;
    this.lastFossilSig = sig;

    this.fossilStrip.innerHTML = "";
    const list = items.map((f, idx) => ({
      ...f,
      isLive: false,
      label: idx === 0 ? "Gen 0" : `Gen ${f.generation}`,
      tooltip: `${f.role} · ${f.cell_count} cells · Clade #${f.clade_id} (Gen ${f.generation}) · tox ${Math.round((f.toxin || 0) * 100)}% / cam ${Math.round((f.camouflage || 0) * 100)}%`,
    }));
    if (
      live &&
      (list.length === 0 ||
        list[list.length - 1].generation !== live.generation ||
        list[list.length - 1].clade_id !== live.clade_id)
    ) {
      list.push({
        ...live,
        isLive: true,
        label: `Now · Gen ${live.generation}`,
        tooltip: `Current dominant lineage: ${live.role} · ${live.cell_count} cells · Clade #${live.clade_id} (Gen ${live.generation})`,
      });
    }

    this.fossilStrip.classList.toggle("is-sparse", list.length <= 2);

    list.forEach((f, idx) => {
      if (idx > 0) {
        const conn = document.createElement("span");
        conn.className = "fossil-connector";
        conn.setAttribute("aria-hidden", "true");
        this.fossilStrip.appendChild(conn);
      }

      const card = document.createElement("button");
      card.type = "button";
      card.className = "fossil-card" + (f.isLive ? " is-live" : "");
      card.dataset.cladeId = String(f.clade_id);
      card.setAttribute("aria-pressed", String(f.clade_id === this.highlightedClade));
      card.title = f.tooltip;
      card.addEventListener("click", () => {
        const next = f.clade_id === this.highlightedClade ? 0 : f.clade_id;
        this.onSelectClade?.(next);
      });

      const cv = document.createElement("canvas");
      cv.width = 58;
      cv.height = 58;
      const genEl = document.createElement("span");
      genEl.className = "fossil-gen";
      genEl.textContent = f.label;
      const roleEl = document.createElement("span");
      roleEl.className = "fossil-role";
      roleEl.textContent = `${f.cell_count}c · ${f.role}`;

      card.append(cv, genEl, roleEl);
      this.fossilStrip.appendChild(card);
      drawSpecimenAnatomy(cv, f, { size: { w: 58, h: 58 } });
    });
  }

  syncFossilCardPressed() {
    if (!this.fossilStrip) return;
    for (const card of this.fossilStrip.querySelectorAll(".fossil-card")) {
      const cid = Number.parseInt(card.dataset.cladeId || "0", 10);
      card.setAttribute("aria-pressed", String(cid > 0 && cid === this.highlightedClade));
    }
  }

  positionMullerTooltip(hit) {
    if (!this.mullerTooltip || !this.mullerCanvas) return;
    const rect = this.mullerCanvas.getBoundingClientRect();
    const label = hit.id === 0 ? "Other minor clades" : `Clade #${hit.id}`;
    this.mullerTooltip.textContent = `${label} · ${Math.round(hit.share * 100)}% (${hit.count}) · Gen ${hit.maxGen}`;
    this.mullerTooltip.hidden = false;
    const tipX = Math.max(4, Math.min(rect.width - 190, hit.x + 10));
    const tipY = Math.max(4, Math.min(rect.height - 26, hit.y - 24));
    this.mullerTooltip.style.left = `${tipX}px`;
    this.mullerTooltip.style.top = `${tipY}px`;
  }

  /** Lineages in the newest column of the ribbon, oldest first. */
  livingClades() {
    return (this.lastColumnBands.at(-1)?.bands ?? []).map((b) => b.id).filter((id) => id > 0);
  }

  drawMuller(snapshots) {
    if (!this.mullerCanvas) return;
    const { ctx, w, h } = syncCanvasSize(
      this.mullerCanvas,
      this.canvasSizes.get(this.mullerCanvas),
      520,
      72,
    );
    if (snapshots.length < 2) {
      this.lastColumnBands = [];
      ctx.font = '11px "JetBrains Mono", monospace';
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillStyle = "rgba(218, 234, 248, 0.72)";
      ctx.fillText("Collecting lineage history…", w * 0.5, h * 0.5);
      return;
    }

    const cladeMeta = new Map();
    const cladeOrder = [];
    for (const s of snapshots) {
      for (const c of s.clades || []) {
        if (!cladeMeta.has(c.id)) {
          cladeMeta.set(c.id, { hue: c.hue });
          cladeOrder.push(c.id);
        }
      }
    }
    cladeOrder.sort((a, b) => (a === 0 ? 1 : b === 0 ? -1 : a - b));

    const colCount = snapshots.length;
    const firstStep = snapshots[0].step;
    const span = Math.max(1, snapshots[colCount - 1].step - firstStep);
    const along = (i) => (snapshots[i].step - firstStep) / span;
    const series = new Map();
    for (const id of cladeOrder) {
      series.set(id, { y0: new Float32Array(colCount), y1: new Float32Array(colCount), first: colCount, last: 0 });
    }
    this.lastColumnBands = [];

    for (let i = 0; i < colCount; i++) {
      const snap = snapshots[i];
      const total = Math.max(1, snap.pop);
      const map = new Map();
      for (const c of snap.clades || []) map.set(c.id, c.count);
      let cursor = 0;
      const bands = [];
      for (const id of cladeOrder) {
        const count = map.get(id) || 0;
        const share = count / total;
        const y0 = cursor * h;
        const y1 = (cursor + share) * h;
        cursor += share;
        const s = series.get(id);
        s.y0[i] = y0;
        s.y1[i] = y1;
        if (count > 0) {
          s.first = Math.min(s.first, i);
          s.last = i;
        }
        if (share > 0.004) bands.push({ id, y0, y1, share, count, maxGen: snap.max_gen });
      }
      this.lastColumnBands.push({ bands, maxGen: snap.max_gen, along: along(i) });
    }

    const xAt = (i) => along(i) * w;
    for (const id of cladeOrder) {
      const meta = cladeMeta.get(id);
      const s = series.get(id);
      const isHi = this.highlightedClade > 0 && id === this.highlightedClade;
      const isHov = this.mullerHover && this.mullerHover.id === id;
      const isDim = this.highlightedClade > 0 && id !== this.highlightedClade && !isHov;
      const alpha = id === 0 ? 0.28 : isHi ? 0.96 : isHov ? 0.90 : isDim ? 0.18 : 0.78;

      ctx.beginPath();
      // Most lineages in a long history were brief, so trace each only while it lived.
      const from = Math.max(0, s.first - 1);
      const to = Math.min(colCount - 1, s.last + 1);
      ctx.moveTo(xAt(from), s.y0[from]);
      for (let i = from + 1; i <= to; i++) ctx.lineTo(xAt(i), s.y0[i]);
      for (let i = to; i >= from; i--) ctx.lineTo(xAt(i), s.y1[i]);
      ctx.closePath();

      ctx.fillStyle = hueToCss(meta.hue, 80, isHi || isHov ? 62 : 52, alpha);
      ctx.fill();
      if (isHi || isHov) {
        ctx.strokeStyle = isHi ? "rgba(255, 255, 255, 0.90)" : "rgba(255, 255, 255, 0.50)";
        ctx.lineWidth = isHi ? 1.3 : 0.9;
        ctx.stroke();
      }
    }

    // Subtle horizontal 25 / 50 / 75% axis guides
    ctx.save();
    ctx.strokeStyle = "rgba(218, 234, 248, 0.10)";
    ctx.lineWidth = 1;
    ctx.setLineDash([2, 3]);
    for (const frac of [0.25, 0.5, 0.75]) {
      const gy = Math.round(h * frac) + 0.5;
      ctx.beginPath();
      ctx.moveTo(0, gy);
      ctx.lineTo(w, gy);
      ctx.stroke();
    }
    ctx.restore();

    // Hover crosshair
    if (this.mullerHover) {
      const cx = Math.max(0.5, Math.min(w - 0.5, this.mullerHover.x));
      ctx.strokeStyle = "rgba(238, 246, 252, 0.65)";
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(cx, 0);
      ctx.lineTo(cx, h);
      ctx.stroke();
    }
  }

  hitTestMuller(clientX, clientY) {
    if (!this.mullerCanvas || this.lastColumnBands.length === 0) return null;
    const rect = this.mullerCanvas.getBoundingClientRect();
    const x = clientX - rect.left;
    const y = clientY - rect.top;
    if (x < 0 || x > rect.width || y < 0 || y > rect.height) return null;
    const along = x / Math.max(rect.width, 1);
    const distance = (column) => Math.abs(column.along - along);
    const idx = this.lastColumnBands.reduce(
      (best, column, i, all) => (distance(column) < distance(all[best]) ? i : best),
      0,
    );
    const scaleY = (this.canvasSizes.get(this.mullerCanvas)?.h || rect.height || 72) / Math.max(rect.height, 1);
    const ly = y * scaleY;
    for (const b of this.lastColumnBands[idx].bands) {
      if (ly >= b.y0 && ly <= b.y1) return { ...b, x, y, idx };
    }
    return null;
  }

  suppressNextDeathNotice() {
    this.suppressDeathNotice = true;
  }

  renderInspector(spec, snaps = []) {
    if (!this.inspectorCard) return;
    const wasOpen = this.isInspectorOpen();
    if (!spec || !spec.alive) {
      this.inspectorCard.hidden = true;
      this.hoveredBrainNode = null;
      if (this.brainTooltip) this.brainTooltip.hidden = true;
      this.lastAnatomyId = -1;
      this.lastOrganSig = "";
      this.lastInspected = null;
      const died = wasOpen && !this.suppressDeathNotice;
      this.suppressDeathNotice = false;
      if (died) this.onSpecimenDied?.();
      return;
    }
    this.suppressDeathNotice = false;
    this.inspectorCard.hidden = false;
    this.lastInspected = spec;
    if (!wasOpen) this.onInspectorOpened?.();

    const cssCol = hueToCss(spec.hue, 84, 60);
    if (this.inspectSwatch) {
      this.inspectSwatch.style.background = cssCol;
      this.inspectSwatch.style.color = cssCol;
    }
    if (this.inspectTitle) {
      this.inspectTitle.textContent = spec.is_ancestor
        ? `Gen-0 Ancestor · Clade #${spec.clade_id}`
        : `Clade #${spec.clade_id} · Gen ${spec.generation}`;
    }
    if (this.inspectIsolateBtn) {
      const isolated = this.highlightedClade === spec.clade_id;
      this.inspectIsolateBtn.setAttribute("aria-pressed", String(isolated));
      this.inspectIsolateBtn.textContent = isolated ? "Isolated" : "Isolate";
    }
    if (this.inspectRole) {
      this.inspectRole.textContent = spec.is_ancestor ? "Gen-0 Founder" : spec.role;
      this.inspectRole.className =
        "inspect-role" +
        (spec.is_ancestor ? " is-ancestor" : spec.jaw_count > 0 ? " is-predator" : "");
    }
    if (this.inspectMeta) {
      const share = Math.round(spec.clade_share * 100);
      this.inspectMeta.textContent = `${spec.cell_count} cells · ${spec.clade_pop} alive (${share}%)`;
    }
    if (this.inspectParentBtn) {
      if (spec.parent_clade > 0) {
        const latest = snaps.length > 0 ? snaps[snaps.length - 1] : null;
        const parentAlive = !latest || (latest.clades || []).some((c) => c.id === spec.parent_clade && c.count > 0);
        this.inspectParentBtn.hidden = false;
        this.inspectParentBtn.setAttribute("aria-disabled", String(!parentAlive));
        this.inspectParentBtn.textContent = parentAlive
          ? `from #${spec.parent_clade}`
          : `from #${spec.parent_clade} (extinct)`;
        this.inspectParentBtn.title = parentAlive
          ? `Isolate parent Clade #${spec.parent_clade}`
          : `Parent Clade #${spec.parent_clade} has no living members`;
      } else {
        this.inspectParentBtn.hidden = true;
      }
    }
    if (this.inspectSynCount) {
      this.inspectSynCount.textContent = `${spec.brain?.active_synapses ?? 0} syn`;
    }

    // Re-draw magnified anatomy when organism changes
    if (this.lastAnatomyId !== spec.id) {
      this.lastAnatomyId = spec.id;
      drawSpecimenAnatomy(this.anatomyCanvas, spec, {
        showAxes: true,
        size: this.canvasSizes.get(this.anatomyCanvas) || null,
      });
    }
    // The brain fires every tick, so its diagram is redrawn every time.
    this.brainTargets = drawLiveBrain(this.brainCanvas, spec.brain, {
      size: this.canvasSizes.get(this.brainCanvas) || null,
      hoveredNode: this.hoveredBrainNode,
    });

    if (this.inspectOrgans) {
      const counts = [
        [1, spec.photo_count],
        [2, spec.flagellum_count],
        [3, spec.eye_count],
        [4, spec.jaw_count],
        [5, spec.armor_count],
      ].filter(([, c]) => c > 0);
      const organSig = counts.map(([idx, cnt]) => `${idx}:${cnt}`).join(",");
      if (organSig !== this.lastOrganSig) {
        this.lastOrganSig = organSig;
        this.inspectOrgans.innerHTML = counts
          .map(([idx, cnt]) => {
            const m = ORGAN_META[idx];
            return `<span class="organ-chip"><i style="background:${m.color}" aria-hidden="true"></i>${cnt} ${m.label}</span>`;
          })
          .join("");
      }
    }

    const energyPct = Math.max(0, Math.min(100, Math.round((spec.energy / Math.max(1, spec.max_energy)) * 100)));
    if (this.inspectEnergy) {
      this.inspectEnergy.textContent = `${energyPct}%`;
    }
    if (this.inspectEnergyFill) {
      this.inspectEnergyFill.style.width = `${energyPct}%`;
      this.inspectEnergyFill.classList.toggle("is-starving", energyPct < 18);
      this.inspectEnergyFill.classList.toggle("is-ready", energyPct >= 56);
    }

    const agePct = Math.max(0, Math.min(100, Math.round((spec.age / Math.max(1, spec.max_age)) * 100)));
    if (this.inspectAge) {
      this.inspectAge.textContent = `${spec.age}/${spec.max_age}`;
    }
    if (this.inspectAgeFill) {
      this.inspectAgeFill.style.width = `${agePct}%`;
    }

    if (this.inspectOffspring) {
      this.inspectOffspring.textContent = `${spec.offspring_count}`;
    }
    if (this.inspectKills) {
      this.inspectKills.textContent = `${spec.kills}`;
    }

    const toxPct = Math.max(0, Math.min(100, Math.round((spec.toxin || 0) * 100)));
    const resPct = Math.max(0, Math.min(100, Math.round((spec.toxin_resist || 0) * 100)));
    const camPct = Math.max(0, Math.min(100, Math.round((spec.camouflage || 0) * 100)));
    if (this.inspectToxin) this.inspectToxin.textContent = `${toxPct}%`;
    if (this.inspectToxinFill) this.inspectToxinFill.style.width = `${toxPct}%`;
    if (this.inspectResist) this.inspectResist.textContent = `${resPct}%`;
    if (this.inspectResistFill) this.inspectResistFill.style.width = `${resPct}%`;
    if (this.inspectCamo) this.inspectCamo.textContent = `${camPct}%`;
    if (this.inspectCamoFill) this.inspectCamoFill.style.width = `${camPct}%`;

    const immPct = Math.max(0, Math.min(100, Math.round((spec.immunity || 0) * 100)));
    const dispPct = Math.max(0, Math.min(100, Math.round((spec.display_trait || 0) * 100)));
    const aggPct = Math.max(0, Math.min(100, Math.round((spec.aggression || 0) * 100)));
    const symPct = Math.max(0, Math.min(100, Math.round((spec.symbiosis || 0) * 100)));
    const lifeMul = Number.isFinite(spec.lifespan_gene) ? spec.lifespan_gene : 1.0;
    const lifePct = Math.max(0, Math.min(100, Math.round(((lifeMul - 0.75) / 0.70) * 100)));
    if (this.inspectImmunity) this.inspectImmunity.textContent = `${immPct}%`;
    if (this.inspectImmunityFill) this.inspectImmunityFill.style.width = `${immPct}%`;
    if (this.inspectDisplay) this.inspectDisplay.textContent = `${dispPct}%`;
    if (this.inspectDisplayFill) this.inspectDisplayFill.style.width = `${dispPct}%`;
    if (this.inspectAggression) this.inspectAggression.textContent = `${aggPct}%`;
    if (this.inspectAggressionFill) this.inspectAggressionFill.style.width = `${aggPct}%`;
    if (this.inspectSymbiosis) this.inspectSymbiosis.textContent = `${symPct}%`;
    if (this.inspectSymbiosisFill) this.inspectSymbiosisFill.style.width = `${symPct}%`;
    if (this.inspectLife) this.inspectLife.textContent = `${lifeMul.toFixed(2)}×`;
    if (this.inspectLifeFill) this.inspectLifeFill.style.width = `${lifePct}%`;

    if (this.inspectEcoBadges) {
      const badges = [];
      if ((spec.infection || 0) > 0.08) {
        const sTag = spec.infection_strain ? ` S${spec.infection_strain}` : "";
        badges.push(`<span class="eco-badge eco-infected">Infected${sTag} ${Math.round(spec.infection * 100)}%</span>`);
      }
      if (spec.mate_partner_id > 0) {
        badges.push(`<span class="eco-badge eco-mating">Courting #${spec.mate_partner_id}</span>`);
      } else if ((spec.mating_display || 0) > 0.35) {
        badges.push(`<span class="eco-badge eco-mating">Display</span>`);
      }
      if ((spec.territory_intensity || 0) > 0.22) {
        badges.push(`<span class="eco-badge eco-territory">Territorial</span>`);
      }
      if (spec.symbiont_id > 0) {
        badges.push(`<span class="eco-badge eco-symbiont">Symbiont #${spec.symbiont_id}</span>`);
      }
      this.inspectEcoBadges.hidden = badges.length === 0;
      const sig = badges.join("");
      if (this.inspectEcoBadges.innerHTML !== sig) {
        this.inspectEcoBadges.innerHTML = sig;
      }
    }
  }
}
