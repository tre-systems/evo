// Live Evolution HUD: HiDPI Muller plot (clade streamgraph), trait-drift
// sparklines, biome divergence readout, and interactive organism inspector.

function hueToCss(hue, sat = 82, light = 58, alpha = 1) {
  if (hue < 0) return `rgba(148, 163, 198, ${alpha})`;
  const deg = Math.round((((hue % 1) + 1) % 1) * 360);
  return `hsla(${deg}, ${sat}%, ${light}%, ${alpha})`;
}

function fmtPctDelta(pct) {
  if (!Number.isFinite(pct)) return "0%";
  const rounded = Math.round(pct);
  return `${rounded >= 0 ? "+" : ""}${rounded}%`;
}

function dietRole(diet) {
  if (diet < 0.36) return { label: "Grazer", cls: "role-herb" };
  if (diet < 0.64) return { label: "Omnivore", cls: "role-omni" };
  return { label: "Hunter", cls: "role-carn" };
}

export class EvolutionHud {
  constructor({ onSelectClade, onClearInspect, onToggleFollow }) {
    this.onSelectClade = onSelectClade;
    this.onClearInspect = onClearInspect;
    this.onToggleFollow = onToggleFollow;

    this.root = document.getElementById("evo-hud");
    this.toggleBtn = document.getElementById("hud-collapse-btn");
    this.mullerCanvas = document.getElementById("muller-canvas");
    this.traitCanvas = document.getElementById("trait-canvas");

    this.genEl = document.getElementById("hud-gen");
    this.popEl = document.getElementById("hud-pop");
    this.cladesEl = document.getElementById("hud-clades");
    this.shockBadge = document.getElementById("hud-shock-badge");
    this.traitLegendEl = document.getElementById("hud-trait-delta");
    this.biomeDeltaEl = document.getElementById("hud-biome-delta");
    this.mullerHintEl = document.getElementById("muller-hover-label");

    // Organism inspector elements
    this.inspectorCard = document.getElementById("inspector-card");
    this.inspectSwatch = document.getElementById("inspect-swatch");
    this.inspectTitle = document.getElementById("inspect-title");
    this.inspectRole = document.getElementById("inspect-role");
    this.inspectCladeMeta = document.getElementById("inspect-clade-meta");
    this.inspectDrift = document.getElementById("inspect-drift");
    this.inspectFollowBtn = document.getElementById("inspect-follow-btn");
    this.inspectCloseBtn = document.getElementById("inspect-close-btn");
    this.inspectBars = {
      speed: document.getElementById("bar-speed"),
      size: document.getElementById("bar-size"),
      sense: document.getElementById("bar-sense"),
      diet: document.getElementById("bar-diet"),
      armor: document.getElementById("bar-armor"),
      invest: document.getElementById("bar-invest"),
    };
    this.inspectVals = {
      speed: document.getElementById("val-speed"),
      size: document.getElementById("val-size"),
      sense: document.getElementById("val-sense"),
      diet: document.getElementById("val-diet"),
      armor: document.getElementById("val-armor"),
      invest: document.getElementById("val-invest"),
      energy: document.getElementById("inspect-energy"),
      age: document.getElementById("inspect-age"),
      offspring: document.getElementById("inspect-offspring"),
      kills: document.getElementById("inspect-kills"),
    };

    this.collapsed = false;
    this.history = null;
    this.highlightedClade = 0;
    this.hoveredClade = null;
    this.lastColumnBands = []; // [{ x, bands: [{ id, hue, y0, y1, share }] }]

    this.setupEvents();
  }

  setupEvents() {
    if (this.toggleBtn && this.root) {
      this.toggleBtn.addEventListener("click", () => this.setCollapsed(!this.collapsed));
    }

    if (this.inspectCloseBtn) {
      this.inspectCloseBtn.addEventListener("click", () => this.onClearInspect?.());
    }

    if (this.inspectFollowBtn) {
      this.inspectFollowBtn.addEventListener("click", () => this.onToggleFollow?.());
    }

    if (this.mullerCanvas) {
      this.mullerCanvas.addEventListener("pointermove", (e) => {
        const hit = this.hitTestMuller(e.clientX, e.clientY);
        this.hoveredClade = hit;
        if (this.mullerHintEl) {
          if (hit && hit.id > 0) {
            this.mullerHintEl.textContent = `Clade #${hit.id} · ${Math.round(hit.share * 100)}%`;
            this.mullerCanvas.style.cursor = "pointer";
          } else {
            this.mullerHintEl.textContent = "Clades over time (click to highlight)";
            this.mullerCanvas.style.cursor = "default";
          }
        }
      });
      this.mullerCanvas.addEventListener("pointerleave", () => {
        this.hoveredClade = null;
        if (this.mullerHintEl) {
          this.mullerHintEl.textContent =
            this.highlightedClade > 0
              ? `Highlighting Clade #${this.highlightedClade} (click to clear)`
              : "Clades over time (click to highlight)";
        }
      });
      this.mullerCanvas.addEventListener("click", (e) => {
        const hit = this.hitTestMuller(e.clientX, e.clientY);
        if (hit && hit.id > 0) {
          const next = this.highlightedClade === hit.id ? 0 : hit.id;
          this.onSelectClade?.(next);
        } else if (this.highlightedClade > 0) {
          this.onSelectClade?.(0);
        }
      });
    }
  }

  setCollapsed(collapsed) {
    this.collapsed = collapsed;
    if (!this.root) return;
    this.root.classList.toggle("hud-collapsed", collapsed);
    if (this.toggleBtn) {
      this.toggleBtn.setAttribute("aria-expanded", String(!collapsed));
      this.toggleBtn.setAttribute(
        "aria-label",
        collapsed ? "Expand evolution monitor" : "Collapse evolution monitor"
      );
    }
  }

  toggle() {
    this.setCollapsed(!this.collapsed);
  }

  setHiddenInert(hidden) {
    if (this.root) {
      this.root.hidden = hidden;
      this.root.inert = hidden;
    }
    if (this.inspectorCard && hidden) {
      this.inspectorCard.hidden = true;
      this.inspectorCard.inert = true;
    }
  }

  setFollowState(following) {
    if (!this.inspectFollowBtn) return;
    this.inspectFollowBtn.setAttribute("aria-pressed", String(Boolean(following)));
  }

  update({ history, highlightedClade, inspected, biomeMode, shocks }) {
    this.history = history;
    this.highlightedClade = highlightedClade || 0;

    if (history && history.snapshots && history.snapshots.length > 0) {
      const latest = history.snapshots[history.snapshots.length - 1];
      const base = history.baseline || { speed: 2.3, size: 1.15, sense: 68, diet: 0.3 };

      if (this.genEl) this.genEl.textContent = `Gen ${latest.max_gen}`;
      if (this.popEl) this.popEl.textContent = `${latest.pop}`;
      if (this.cladesEl) {
        const n = latest.active_clades;
        this.cladesEl.textContent = `${n} ${n === 1 ? "clade" : "clades"}`;
      }

      if (this.shockBadge) {
        const famineTicks = shocks ? shocks[0] : 0;
        const mutagenTicks = shocks ? shocks[1] : 0;
        if (famineTicks > 0) {
          this.shockBadge.textContent = `Famine · ${Math.ceil(famineTicks / 30)}s`;
          this.shockBadge.dataset.shock = "famine";
          this.shockBadge.hidden = false;
        } else if (mutagenTicks > 0) {
          this.shockBadge.textContent = `Mutagen · ${Math.ceil(mutagenTicks / 30)}s`;
          this.shockBadge.dataset.shock = "mutagen";
          this.shockBadge.hidden = false;
        } else {
          this.shockBadge.hidden = true;
        }
      }

      if (this.traitLegendEl) {
        const spdDelta = base.speed > 0.01 ? ((latest.mean_speed - base.speed) / base.speed) * 100 : 0;
        const szDelta = base.size > 0.01 ? ((latest.mean_size - base.size) / base.size) * 100 : 0;
        const hunterPct = Math.round(((latest.carn_frac || 0) + (latest.omni_frac || 0)) * 100);
        this.traitLegendEl.innerHTML =
          `<span class="td-speed">Spd ${fmtPctDelta(spdDelta)}</span>` +
          `<span class="td-size">Size ${fmtPctDelta(szDelta)}</span>` +
          `<span class="td-diet">Hunters ${hunterPct}%</span>`;
      }

      if (this.biomeDeltaEl) {
        if (biomeMode === 1 && latest.left_speed > 0.01 && latest.left_size > 0.01) {
          const spdGap = ((latest.right_speed - latest.left_speed) / latest.left_speed) * 100;
          const szGap = ((latest.right_size - latest.left_size) / latest.left_size) * 100;
          this.biomeDeltaEl.textContent = `Abyss vs Lagoon: Spd ${fmtPctDelta(spdGap)} · Size ${fmtPctDelta(szGap)}`;
          this.biomeDeltaEl.hidden = false;
        } else {
          this.biomeDeltaEl.hidden = true;
        }
      }

      if (!this.collapsed) {
        this.drawMuller(history.snapshots);
        this.drawTraitSparklines(history.snapshots, base);
      }
    }

    if (this.mullerHintEl && !this.hoveredClade) {
      this.mullerHintEl.textContent =
        this.highlightedClade > 0
          ? `Highlighting Clade #${this.highlightedClade} (click to clear)`
          : "Clades over time (click to highlight)";
    }

    this.renderInspector(inspected);
  }

  hitTestMuller(clientX, clientY) {
    if (!this.mullerCanvas || this.lastColumnBands.length === 0) return null;
    const rect = this.mullerCanvas.getBoundingClientRect();
    const x = clientX - rect.left;
    const y = clientY - rect.top;
    if (x < 0 || x > rect.width || y < 0 || y > rect.height) return null;

    const cols = this.lastColumnBands;
    const idx = Math.min(
      cols.length - 1,
      Math.max(0, Math.round((x / Math.max(rect.width, 1)) * (cols.length - 1)))
    );
    const col = cols[idx];
    for (const band of col.bands) {
      if (y >= band.y0 && y <= band.y1) return band;
    }
    return null;
  }

  prepareCanvas(canvas) {
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const rect = canvas.getBoundingClientRect();
    const cssW = Math.max(1, Math.round(rect.width || canvas.width));
    const cssH = Math.max(1, Math.round(rect.height || canvas.height));
    const targetW = Math.round(cssW * dpr);
    const targetH = Math.round(cssH * dpr);
    if (canvas.width !== targetW || canvas.height !== targetH) {
      canvas.width = targetW;
      canvas.height = targetH;
    }
    const ctx = canvas.getContext("2d");
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    return { ctx, w: cssW, h: cssH };
  }

  drawMuller(snapshots) {
    if (!this.mullerCanvas || snapshots.length === 0) return;
    const { ctx, w, h } = this.prepareCanvas(this.mullerCanvas);
    ctx.clearRect(0, 0, w, h);

    // Collect ordered clade IDs (ordered by first appearance so bands flow smoothly
    // like a classic phylogenetic Muller plot without jittering vertically!).
    const cladeMeta = new Map();
    const cladeOrder = [];
    for (const snap of snapshots) {
      for (const c of snap.clades) {
        if (!cladeMeta.has(c.id)) {
          cladeMeta.set(c.id, { hue: c.hue, parent: c.parent });
          // Insert child clade right beside its parent band for authentic nested branching!
          if (c.id !== 0 && c.parent > 0) {
            const pIdx = cladeOrder.indexOf(c.parent);
            if (pIdx >= 0) {
              cladeOrder.splice(pIdx + 1, 0, c.id);
              continue;
            }
          }
          if (c.id === 0) {
            cladeOrder.push(0);
          } else {
            const otherIdx = cladeOrder.indexOf(0);
            if (otherIdx >= 0) cladeOrder.splice(otherIdx, 0, c.id);
            else cladeOrder.push(c.id);
          }
        }
      }
    }

    const n = snapshots.length;
    const colCount = Math.max(n, 2);
    const series = new Map();
    for (const id of cladeOrder) {
      series.set(id, { y0: new Float32Array(colCount), y1: new Float32Array(colCount) });
    }

    this.lastColumnBands = [];
    for (let i = 0; i < colCount; i++) {
      const snap = snapshots[Math.min(i, n - 1)];
      const total = Math.max(snap.pop, 1);
      const map = new Map();
      for (const c of snap.clades) map.set(c.id, c.count);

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
        if (share > 0.004) {
          bands.push({ id, hue: cladeMeta.get(id).hue, y0, y1, share });
        }
      }
      this.lastColumnBands.push({ bands });
    }

    const xAt = (i) => (i / (colCount - 1)) * w;
    for (const id of cladeOrder) {
      const meta = cladeMeta.get(id);
      const s = series.get(id);
      const isHighlight = this.highlightedClade > 0 && id === this.highlightedClade;
      const isDimmed = this.highlightedClade > 0 && id !== this.highlightedClade;
      const alpha = id === 0 ? 0.32 : isHighlight ? 0.96 : isDimmed ? 0.24 : 0.78;
      const light = isHighlight ? 64 : 52;

      ctx.beginPath();
      ctx.moveTo(xAt(0), s.y0[0]);
      for (let i = 1; i < colCount; i++) ctx.lineTo(xAt(i), s.y0[i]);
      for (let i = colCount - 1; i >= 0; i--) ctx.lineTo(xAt(i), s.y1[i]);
      ctx.closePath();

      ctx.fillStyle = hueToCss(meta.hue, 82, light, alpha);
      ctx.fill();

      if (isHighlight) {
        ctx.strokeStyle = "rgba(255, 255, 255, 0.85)";
        ctx.lineWidth = 1.25;
        ctx.stroke();
      } else if (id !== 0) {
        ctx.strokeStyle = hueToCss(meta.hue, 90, 74, isDimmed ? 0.14 : 0.36);
        ctx.lineWidth = 0.65;
        ctx.stroke();
      }
    }
  }

  drawTraitSparklines(snapshots, base) {
    if (!this.traitCanvas || snapshots.length < 2) return;
    const { ctx, w, h } = this.prepareCanvas(this.traitCanvas);
    ctx.clearRect(0, 0, w, h);

    // Subtle Gen-0 reference midline.
    ctx.strokeStyle = "rgba(199, 210, 254, 0.14)";
    ctx.setLineDash([2, 3]);
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(0, h * 0.5);
    ctx.lineTo(w, h * 0.5);
    ctx.stroke();
    ctx.setLineDash([]);

    const n = snapshots.length;
    const padY = 4;
    const spanY = h - padY * 2;
    const drawCurve = (vals, color) => {
      ctx.beginPath();
      for (let i = 0; i < n; i++) {
        const x = (i / (n - 1)) * w;
        const y = padY + (1 - Math.max(0, Math.min(1, vals[i]))) * spanY;
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.strokeStyle = color;
      ctx.lineWidth = 1.6;
      ctx.lineJoin = "round";
      ctx.stroke();
    };

    // Normalise Speed & Size around Gen-0 baseline (0.5 = Gen 0, ±65% fills height);
    // Diet directly shows 0..1 active hunter share (diet >= 0.36).
    const speedVals = snapshots.map(
      (s) => 0.5 + ((s.mean_speed - base.speed) / Math.max(base.speed * 0.75, 0.4)) * 0.45
    );
    const sizeVals = snapshots.map(
      (s) => 0.5 + ((s.mean_size - base.size) / Math.max(base.size * 0.75, 0.3)) * 0.45
    );
    const dietVals = snapshots.map((s) => (s.carn_frac || 0) + (s.omni_frac || 0));

    drawCurve(speedVals, "#56d4ff");
    drawCurve(sizeVals, "#f7c96e");
    drawCurve(dietVals, "#ff6b7a");
  }

  renderInspector(data) {
    if (!this.inspectorCard) return;
    if (!data || !data.alive) {
      this.inspectorCard.hidden = true;
      return;
    }
    this.inspectorCard.hidden = false;
    this.inspectorCard.inert = false;

    const deg = Math.round((((data.hue % 1) + 1) % 1) * 360);
    if (this.inspectSwatch) {
      this.inspectSwatch.style.setProperty("--clade-hue", String(deg));
    }
    if (this.inspectTitle) {
      this.inspectTitle.textContent = `Clade #${data.clade_id} · Gen ${data.generation}`;
    }
    if (this.inspectRole) {
      const role = dietRole(data.diet);
      this.inspectRole.textContent = role.label;
      this.inspectRole.className = `inspect-role ${role.cls}`;
    }
    if (this.inspectCladeMeta) {
      const sharePct = Math.max(1, Math.round(data.clade_share * 100));
      const parentTxt = data.parent_clade > 0 ? ` · branched from #${data.parent_clade}` : " · founder";
      this.inspectCladeMeta.textContent = `${data.clade_pop} living (${sharePct}%)${parentTxt}`;
    }
    if (this.inspectDrift) {
      this.inspectDrift.textContent =
        `vs Gen 0: Spd ${fmtPctDelta(data.speed_delta_pct)} · Size ${fmtPctDelta(data.size_delta_pct)} · Sense ${fmtPctDelta(data.sense_delta_pct)}`;
    }

    const setBar = (key, norm, text) => {
      const bar = this.inspectBars[key];
      const val = this.inspectVals[key];
      if (bar) bar.style.setProperty("--pct", `${Math.round(Math.max(0, Math.min(1, norm)) * 100)}%`);
      if (val) val.textContent = text;
    };

    setBar("speed", (data.speed - 0.25) / 6.25, data.speed.toFixed(1));
    setBar("size", (data.size_factor - 0.25) / 2.95, `${data.size_factor.toFixed(2)}×`);
    setBar("sense", (data.sense - 10) / 170, `${Math.round(data.sense)}`);
    setBar("diet", data.diet, `${Math.round(data.diet * 100)}%`);
    setBar("armor", data.armor, `${Math.round(data.armor * 100)}%`);
    setBar("invest", (data.offspring_investment - 0.22) / 0.46, `${Math.round(data.offspring_investment * 100)}%`);

    if (this.inspectVals.energy) {
      const pct = data.energy_max > 0 ? Math.round((data.energy / data.energy_max) * 100) : 0;
      this.inspectVals.energy.textContent = `${pct}%`;
    }
    if (this.inspectVals.age) {
      this.inspectVals.age.textContent = `${data.age}/${data.max_age}`;
    }
    if (this.inspectVals.offspring) {
      this.inspectVals.offspring.textContent = String(data.offspring_count);
    }
    if (this.inspectVals.kills) {
      this.inspectVals.kills.textContent = String(data.kills);
    }
  }
}
