// Microscope Fossil Record, Muller Ribbon, and Live CTRNN Neural + Anatomy Inspector.

const ORGAN_META = [
  { key: "core", label: "Core", color: "#67d2eb" },
  { key: "photo", label: "Photo", color: "#2bf08a" },
  { key: "flagellum", label: "Flagella", color: "#42dcff" },
  { key: "eye", label: "Eyes", color: "#ffd248" },
  { key: "jaw", label: "Jaws", color: "#ff4e56" },
  { key: "armor", label: "Armor", color: "#8ec6cf" },
];

const INPUT_LABELS = ["Food", "Ahead", "Prey", "Threat", "Kin", "Rock", "Light", "Energy", "Plume", "CPG"];
const OUTPUT_LABELS = ["Drive", "Turn", "Burst"];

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
 * Render a crisp vector cellular anatomy miniature of any expressed organism or
 * preserved fossil onto a HiDPI 2D canvas.
 */
function drawSpecimenAnatomy(canvas, { cells, bonds, hue, bounding_radius }, { showAxes = false, size = null } = {}) {
  if (!canvas || !cells || cells.length === 0) return;
  const { ctx, w, h } = syncCanvasSize(canvas, size, 116, 130);

  const cx = w * 0.5;
  const cy = h * 0.5;
  const bound = Math.max(bounding_radius || 14, 11);
  const scale = (Math.min(w, h) * 0.36) / bound;

  if (showAxes) {
    ctx.strokeStyle = "rgba(154, 212, 240, 0.08)";
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(cx, 6);
    ctx.lineTo(cx, h - 6);
    ctx.moveTo(6, cy);
    ctx.lineTo(w - 6, cy);
    ctx.stroke();
  }

  // Rotate anterior (+x in organism frame) upward (-y on canvas) for clean textbook orientation!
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
    ctx.globalAlpha = c.cell_type === 0 ? 0.92 : 0.78;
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
 * Draw the live firing 10→6→3 CTRNN + Braitenberg skip-connection neural network,
 * including hidden→hidden recurrent arcs and self-loops.
 */
function drawLiveBrain(canvas, brain, { size = null } = {}) {
  if (!canvas || !brain) return;
  const { ctx, w, h } = syncCanvasSize(canvas, size, 172, 130);

  const inputs = brain.inputs || [];
  const hidden = brain.hidden || [];
  const outputs = brain.outputs || [];

  const padY = 12;
  const xCols = [44, w * 0.54, w - 38];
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

  // 1a. Delicate hidden→hidden recurrent edges & self-loops drawn underneath feedforward edges
  const synapses = brain.synapses || [];
  for (const [fl, fi, tl, ti, weight] of synapses) {
    if (fl !== 1 || tl !== 1) continue;
    const p0 = pos[1]?.[fi];
    const p1 = pos[1]?.[ti];
    if (!p0 || !p1) continue;
    const preAct = Math.abs(hidden[fi] ?? 0);
    const strength = Math.min(1, Math.abs(weight) / 2.2);
    const alpha = 0.14 + strength * 0.28 + preAct * strength * 0.34;
    ctx.strokeStyle =
      weight >= 0
        ? `rgba(86, 224, 200, ${alpha.toFixed(2)})`
        : `rgba(255, 102, 114, ${alpha.toFixed(2)})`;
    ctx.lineWidth = 0.55 + strength * 0.95;
    ctx.beginPath();
    if (fi === ti) {
      const side = fi % 2 === 0 ? -1 : 1;
      const lr = 6.5;
      ctx.arc(p0[0] + side * lr, p0[1], lr * 0.82, 0, Math.PI * 2);
    } else {
      const dy = p1[1] - p0[1];
      const dir = fi < ti ? -1 : 1;
      const bulge = (10 + Math.min(18, Math.abs(dy) * 0.28)) * dir;
      ctx.moveTo(p0[0], p0[1]);
      ctx.quadraticCurveTo(p0[0] + bulge, (p0[1] + p1[1]) * 0.5, p1[0], p1[1]);
    }
    ctx.stroke();
  }

  // 1b. Feedforward & Braitenberg skip synapses (green = excitatory +, coral = inhibitory -)
  for (const [fl, fi, tl, ti, weight] of synapses) {
    if (fl === 1 && tl === 1) continue;
    const p0 = pos[fl]?.[fi];
    const p1 = pos[tl]?.[ti];
    if (!p0 || !p1) continue;
    const preAct = Math.abs(acts[fl]?.[fi] ?? 0);
    const strength = Math.min(1, Math.abs(weight) / 2.2);
    const alpha = 0.14 + strength * 0.34 + preAct * strength * 0.45;
    ctx.strokeStyle =
      weight >= 0
        ? `rgba(86, 224, 200, ${alpha.toFixed(2)})`
        : `rgba(255, 102, 114, ${alpha.toFixed(2)})`;
    ctx.lineWidth = 0.65 + strength * 1.45;
    ctx.beginPath();
    ctx.moveTo(p0[0], p0[1]);
    if (fl === 0 && tl === 2) {
      // Subtle curve for direct Braitenberg skip links so they don't hide behind hidden nodes
      ctx.quadraticCurveTo(w * 0.56, (p0[1] + p1[1]) * 0.5 - 10, p1[0], p1[1]);
    } else {
      ctx.lineTo(p1[0], p1[1]);
    }
    ctx.stroke();
  }

  // 2. Neuron nodes + compact labels
  ctx.font = '9px "JetBrains Mono", monospace';
  ctx.textBaseline = "middle";
  for (let l = 0; l < 3; l++) {
    for (let i = 0; i < pos[l].length; i++) {
      const [x, y] = pos[l][i];
      const v = acts[l][i] ?? 0;
      const mag = Math.min(1, Math.abs(v));
      const r = l === 2 ? 4.2 : 3.3;

      ctx.beginPath();
      ctx.arc(x, y, r, 0, Math.PI * 2);
      ctx.fillStyle =
        v >= 0
          ? `rgba(98, 238, 214, ${(0.22 + mag * 0.78).toFixed(2)})`
          : `rgba(255, 112, 122, ${(0.22 + mag * 0.78).toFixed(2)})`;
      ctx.fill();
      ctx.strokeStyle = "rgba(255, 255, 255, 0.45)";
      ctx.lineWidth = 0.8;
      ctx.stroke();

      if (l === 0) {
        ctx.fillStyle = "rgba(206, 226, 244, 0.68)";
        ctx.textAlign = "right";
        ctx.fillText(INPUT_LABELS[i] || `S${i}`, x - 6, y);
      } else if (l === 2) {
        ctx.fillStyle = "rgba(206, 226, 244, 0.82)";
        ctx.textAlign = "left";
        ctx.fillText(OUTPUT_LABELS[i] || `M${i}`, x + 6, y);
      }
    }
  }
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
    this.mullerCaption = document.getElementById("muller-caption");
    this.fossilsBtn = document.getElementById("fossils-btn");
    this.dockStatusBtn = document.getElementById("dock-status-btn");

    this.inspectorCard = document.getElementById("inspector-card");
    this.inspectSwatch = document.getElementById("inspect-swatch");
    this.inspectTitle = document.getElementById("inspect-title");
    this.inspectRole = document.getElementById("inspect-role");
    this.inspectMeta = document.getElementById("inspect-meta");
    this.inspectSynCount = document.getElementById("inspect-syn-count");
    this.inspectOrgans = document.getElementById("inspect-organs");
    this.inspectEnergy = document.getElementById("inspect-energy");
    this.inspectAge = document.getElementById("inspect-age");
    this.inspectOffspring = document.getElementById("inspect-offspring");
    this.inspectKills = document.getElementById("inspect-kills");
    this.inspectFollowBtn = document.getElementById("inspect-follow-btn");
    this.anatomyCanvas = document.getElementById("anatomy-canvas");
    this.brainCanvas = document.getElementById("brain-canvas");

    this.highlightedClade = 0;
    this.lastColumnBands = [];
    this.lastFossilSig = "";
    this.lastOrganSig = "";
    this.lastMixSig = "";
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
          drawLiveBrain(this.brainCanvas, this.lastInspected.brain, {
            size: { w: width, h: height },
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
    this.lastFossilSig = "";
    this.lastOrganSig = "";
    this.lastMixSig = "";
    this.lastAnatomyId = -1;
    this.lastInspected = null;
    this.lastPayload = null;
    this.suppressDeathNotice = true;
    if (this.inspectorCard) this.inspectorCard.hidden = true;
    if (this.fossilMetrics) this.fossilMetrics.hidden = true;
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

    this.mullerCanvas?.addEventListener("click", (e) => {
      const hit = this.hitTestMuller(e.clientX, e.clientY);
      if (!hit || hit.id === 0) {
        this.onSelectClade?.(0);
      } else {
        const next = hit.id === this.highlightedClade ? 0 : hit.id;
        this.onSelectClade?.(next);
      }
    });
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
      this.onFossilsClosed?.();
    }
  }

  setFollowState(following) {
    this.inspectFollowBtn?.setAttribute("aria-pressed", String(Boolean(following)));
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
          const anc = payload.ancestor_alive > 0 ? ` · ${payload.ancestor_alive} Gen-0 alive` : "";
          this.fossilSummary.textContent = `${latest.active_clades} clades · ${latest.mean_synapses.toFixed(0)} syn${anc}`;
        }
        if (this.fossilMetrics) {
          const parts = [];
          if (typeof payload.shannon_diversity === "number" && Number.isFinite(payload.shannon_diversity)) {
            parts.push(`H′ ${payload.shannon_diversity.toFixed(2)}`);
          }
          if (typeof payload.extinction_count === "number" && Number.isFinite(payload.extinction_count)) {
            parts.push(`${payload.extinction_count} extinct`);
          }
          if (typeof payload.mean_hunting_score === "number" && Number.isFinite(payload.mean_hunting_score)) {
            parts.push(`hunt ${payload.mean_hunting_score.toFixed(2)}`);
          }
          if (parts.length > 0) {
            this.fossilMetrics.textContent = parts.join(" · ");
            this.fossilMetrics.hidden = false;
          } else {
            this.fossilMetrics.hidden = true;
          }
        }
        if (this.organPills) {
          const mixItems = [
            ["Photo", "#2bf08a", Math.round(latest.photo_share * 100)],
            ["Flagella", "#42dcff", Math.round(latest.flagellum_share * 100)],
            ["Eyes", "#ffd248", Math.round(latest.eye_share * 100)],
            ["Jaws", "#ff4e56", Math.round(latest.jaw_share * 100)],
            ["Armor", "#c2adf9", Math.round(latest.armor_share * 100)],
          ];
          const mixSig = mixItems.map(([, , pct]) => pct).join(",");
          if (mixSig !== this.lastMixSig) {
            this.lastMixSig = mixSig;
            this.organPills.innerHTML = mixItems
              .map(
                ([label, color, pct]) =>
                  `<span class="organ-dot" title="${label}: ${pct}%"><i style="background:${color}" aria-hidden="true"></i>${pct}%<span class="sr-only"> ${label}</span></span>`,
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
          ? `Isolating Clade #${this.highlightedClade} · click to clear`
          : "Lineages over time · click any band to isolate";
    }

    this.renderInspector(inspected);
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
    const list = items.map((f, idx) => ({ ...f, isLive: false, label: idx === 0 ? "Gen 0" : `Gen ${f.generation}` }));
    if (live && (list.length === 0 || list[list.length - 1].generation !== live.generation || list[list.length - 1].clade_id !== live.clade_id)) {
      list.push({ ...live, isLive: true, label: `Now · G${live.generation}` });
    }

    for (const f of list) {
      const card = document.createElement("button");
      card.type = "button";
      card.className = "fossil-card" + (f.isLive ? " is-live" : "");
      card.dataset.cladeId = String(f.clade_id);
      card.setAttribute("aria-pressed", String(f.clade_id === this.highlightedClade));
      card.title = `${f.role} · ${f.cell_count} cells · Clade #${f.clade_id}`;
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
    }
  }

  syncFossilCardPressed() {
    if (!this.fossilStrip) return;
    for (const card of this.fossilStrip.querySelectorAll(".fossil-card")) {
      const cid = Number.parseInt(card.dataset.cladeId || "0", 10);
      card.setAttribute("aria-pressed", String(cid > 0 && cid === this.highlightedClade));
    }
  }

  drawMuller(snapshots) {
    if (!this.mullerCanvas) return;
    const { ctx, w, h } = syncCanvasSize(
      this.mullerCanvas,
      this.canvasSizes.get(this.mullerCanvas),
      520,
      44,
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
    const series = new Map();
    for (const id of cladeOrder) {
      series.set(id, { y0: new Float32Array(colCount), y1: new Float32Array(colCount) });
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
        const share = (map.get(id) || 0) / total;
        const y0 = cursor * h;
        const y1 = (cursor + share) * h;
        cursor += share;
        const s = series.get(id);
        s.y0[i] = y0;
        s.y1[i] = y1;
        if (share > 0.004) bands.push({ id, y0, y1 });
      }
      this.lastColumnBands.push({ bands });
    }

    const xAt = (i) => (i / (colCount - 1)) * w;
    for (const id of cladeOrder) {
      const meta = cladeMeta.get(id);
      const s = series.get(id);
      const isHi = this.highlightedClade > 0 && id === this.highlightedClade;
      const isDim = this.highlightedClade > 0 && id !== this.highlightedClade;
      const alpha = id === 0 ? 0.28 : isHi ? 0.95 : isDim ? 0.20 : 0.78;

      ctx.beginPath();
      ctx.moveTo(xAt(0), s.y0[0]);
      for (let i = 1; i < colCount; i++) ctx.lineTo(xAt(i), s.y0[i]);
      for (let i = colCount - 1; i >= 0; i--) ctx.lineTo(xAt(i), s.y1[i]);
      ctx.closePath();

      ctx.fillStyle = hueToCss(meta.hue, 80, isHi ? 62 : 52, alpha);
      ctx.fill();
      if (isHi) {
        ctx.strokeStyle = "rgba(255, 255, 255, 0.85)";
        ctx.lineWidth = 1.2;
        ctx.stroke();
      }
    }
  }

  hitTestMuller(clientX, clientY) {
    if (!this.mullerCanvas || this.lastColumnBands.length === 0) return null;
    const rect = this.mullerCanvas.getBoundingClientRect();
    const x = clientX - rect.left;
    const y = clientY - rect.top;
    if (x < 0 || x > rect.width || y < 0 || y > rect.height) return null;
    const idx = Math.min(
      this.lastColumnBands.length - 1,
      Math.max(0, Math.round((x / Math.max(rect.width, 1)) * (this.lastColumnBands.length - 1)))
    );
    for (const b of this.lastColumnBands[idx].bands) {
      if (y >= b.y0 && y <= b.y1) return b;
    }
    return null;
  }

  suppressNextDeathNotice() {
    this.suppressDeathNotice = true;
  }

  renderInspector(spec) {
    if (!this.inspectorCard) return;
    const wasOpen = this.isInspectorOpen();
    if (!spec || !spec.alive) {
      this.inspectorCard.hidden = true;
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
    if (this.inspectRole) {
      this.inspectRole.textContent = spec.is_ancestor ? "Gen-0 Founder" : spec.role;
      this.inspectRole.className =
        "inspect-role" +
        (spec.is_ancestor ? " is-ancestor" : spec.jaw_count > 0 ? " is-predator" : "");
    }
    if (this.inspectMeta) {
      const share = Math.round(spec.clade_share * 100);
      const branch = spec.parent_clade > 0 ? ` · from #${spec.parent_clade}` : "";
      this.inspectMeta.textContent = `${spec.cell_count} cells · ${spec.clade_pop} alive (${share}%)${branch}`;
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
    // Always update the live firing neural network diagram!
    drawLiveBrain(this.brainCanvas, spec.brain, {
      size: this.canvasSizes.get(this.brainCanvas) || null,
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

    if (this.inspectEnergy) {
      this.inspectEnergy.textContent = `${Math.round((spec.energy / Math.max(1, spec.max_energy)) * 100)}%`;
    }
    if (this.inspectAge) {
      this.inspectAge.textContent = `${spec.age}/${spec.max_age}`;
    }
    if (this.inspectOffspring) {
      this.inspectOffspring.textContent = `${spec.offspring_count}`;
    }
    if (this.inspectKills) {
      this.inspectKills.textContent = `${spec.kills}`;
    }
  }
}
