// The naturalist: watches the living population and says, in plain words, what just changed.
//
// Pure logic, no DOM. Each `observe` call compares the world with what was last seen and may
// return one note `{ text, hue?, cladeId? }`. Notes only ever state measured facts.

import { TraitWatch } from "./traits.js?v=dev";

const MIN_GAP_SEC = 7;
const TIP_AFTER_SEC = 24;
const LINEAGE_ESTABLISHED = 5;
const EXTINCTION_PEAK = 8;
const RESCUE_QUIET_SEC = 120;

const HUE_NAMES = [
  [0.035, "red"], [0.1, "orange"], [0.17, "gold"], [0.26, "lime"], [0.42, "green"], [0.53, "teal"],
  [0.67, "blue"], [0.78, "violet"], [0.9, "magenta"], [0.97, "rose"], [1.01, "red"],
];
const ROLE_PLURALS = ["grazers", "sunlight feeders", "swimmers", "sighted foragers", "hunters", "armored grazers"];

const tipsFor = (touch) => [
  `${touch ? "Tap" : "Click"} any creature to see its body, its brain and what it senses.`,
  "Each color is a family line. Related creatures share a hue.",
  "The bright spot in each body is its nucleus. It glows with brain activity.",
  `${touch ? "Tap +25 Gen" : "Press G"} to leap ahead 25 generations.`,
  `${touch ? "Pinch" : "Scroll"} to zoom in. Tails, eyes and jaws are working parts, not decoration.`,
];

export const hueName = (hue) => HUE_NAMES.find(([limit]) => hue < limit)[1];
const article = (word) => (/^[aeiou]/.test(word) ? "an" : "a");
const percent = (share) => `${Math.round(share * 100)}%`;

export class Naturalist {
  /** @param {{touch?: boolean}} [viewer] whether tips should speak of tapping rather than clicking */
  constructor({ touch = false } = {}) {
    this.tips = tipsFor(touch);
    this.reset();
  }

  /** After a leap, earlier headcounts are minutes old, and the viewer knows how to leap. */
  leaptAhead() {
    this.populations = [];
    const leapTip = this.tips.findIndex((tip) => tip.includes("leap ahead"));
    if (leapTip < this.tip) return;
    this.tips = this.tips.toSpliced(leapTip, 1);
  }

  /** Start fresh for a new or restored world. */
  reset() {
    this.known = null;
    this.firsts = new Set();
    this.dominant = 0;
    this.outbreak = false;
    this.traits = new TraitWatch();
    this.newestLineage = 0;
    this.rescued = 0;
    this.lastRescueAt = -Infinity;
    this.queue = [];
    this.milestone = 0;
    this.populations = [];
    this.lastNoteAt = -Infinity;
    this.quietSince = 0;
    this.tip = 0;
    this.founderCells = 0;
  }

  /**
   * @param {number} now seconds on any steady clock
   * @param {{lineages: Array, payload: object, generation: number}} world
   */
  observe(now, { lineages, payload, generation }) {
    const population = lineages.reduce((n, l) => n + l.singers.length, 0);
    if (population === 0) return null;
    const latest = payload?.snapshots?.at(-1);
    if (!this.known) {
      this.settleIn(lineages, latest, payload, generation);
      this.quietSince = now;
      return null;
    }
    // One-off events wait their turn. Everything else is stale by the time the line is free.
    this.queue.push(
      ...this.watchRescues(now, payload),
      ...this.traits.births(now, payload),
      ...this.watchFirsts(payload)
    );
    const lineIsFree = now - this.lastNoteAt >= MIN_GAP_SEC;
    const verdict = this.traits.verdict(now, payload, population, lineIsFree && this.queue.length === 0);
    const notes = [
      ...(verdict ? [verdict] : []),
      ...this.watchLineages(lineages, population),
      ...this.watchBalance(now, lineages, payload, population),
      ...this.watchGenerations(latest, generation),
    ];
    if (!lineIsFree) return null;
    const note = this.queue.shift() ?? notes[0] ?? this.offerTip(now);
    if (note) this.lastNoteAt = this.quietSince = now;
    return note ?? null;
  }

  /** Take the first look at a world as given, so only later changes count as news. */
  settleIn(lineages, latest, payload, generation) {
    this.known = new Map(lineages.map((l) => [l.id, { ...this.describe(l), announced: true }]));
    for (const [key, present] of this.presence(payload)) if (present) this.firsts.add(key);
    this.milestone = Math.floor(generation / 25);
    this.founderCells = generation < 2 ? latest?.mean_cells ?? 0 : 0;
    this.newestLineage = Math.max(...lineages.map((l) => l.id));
    this.rescued = payload?.rescued_spores ?? 0;
    this.traits.settleIn(payload);
    // Whatever already dominates or sickens here is the starting state, not news.
    const population = lineages.reduce((n, l) => n + l.singers.length, 0);
    this.dominant = lineages[0].share > 0.6 ? lineages[0].id : 0;
    this.outbreak = (payload?.infected_count ?? 0) / population > 0.15;
  }

  describe(l) {
    return { peak: l.singers.length, hue: l.hue, role: l.role, parent: l.parent };
  }

  presence(payload) {
    return [
      ["symbiosis", payload?.symbiont_pairs > 0],
      ["courtship", payload?.active_matings > 0],
    ];
  }

  watchFirsts(payload) {
    const words = {
      symbiosis: "Two creatures from different lineages have formed a partnership and are sharing energy.",
      courtship: "Two creatures are courting. Any young will mix genes from both parents.",
    };
    const notes = [];
    for (const [key, present] of this.presence(payload)) {
      if (!present || this.firsts.has(key)) continue;
      this.firsts.add(key);
      notes.push({ text: words[key] });
    }
    return notes;
  }

  /** Spores that hatch because the tank nearly emptied are a rescue, not evolution. */
  watchRescues(now, payload) {
    const total = payload?.rescued_spores ?? 0;
    const hatched = total > this.rescued;
    this.rescued = total;
    if (!hatched) return [];
    const isNews = now - this.lastRescueAt > RESCUE_QUIET_SEC;
    this.lastRescueAt = now;
    return isNews ? [{ text: "Life nearly died out here. Dormant spores of the first creatures have hatched." }] : [];
  }

  watchLineages(lineages, population) {
    const notes = [];
    const alive = new Set();
    const newestBefore = this.newestLineage;
    for (const l of lineages) {
      alive.add(l.id);
      this.newestLineage = Math.max(this.newestLineage, l.id);
      const size = l.singers.length;
      const seen = this.known.get(l.id) ?? {
        ...this.describe(l),
        announced: false,
        origin: l.parent ? "branch" : l.id <= newestBefore ? "return" : "seed",
      };
      this.known.set(l.id, { ...seen, peak: Math.max(seen.peak, size), role: l.role });
      if (!seen.announced && size >= LINEAGE_ESTABLISHED) {
        this.known.get(l.id).announced = true;
        notes.push({
          text: this.arrival(seen.origin, `${hueName(l.hue)} ${ROLE_PLURALS[l.role]}`, size),
          hue: l.hue,
          cladeId: l.id,
        });
      }
    }
    for (const [id, seen] of this.known) {
      if (alive.has(id)) continue;
      this.known.delete(id);
      if (seen.peak < EXTINCTION_PEAK) continue;
      const color = hueName(seen.hue);
      notes.unshift({
        text: `${article(color) === "an" ? "An" : "A"} ${color} lineage of ${ROLE_PLURALS[seen.role]} has died out. It once had ${seen.peak} members.`,
        hue: seen.hue,
      });
    }
    const top = lineages[0];
    if (top.share > 0.6 && population >= 20 && this.dominant !== top.id) {
      this.dominant = top.id;
      notes.push({
        text: `One ${hueName(top.hue)} lineage now makes up ${percent(top.share)} of all life here.`,
        hue: top.hue,
        cladeId: top.id,
      });
    } else if (top.share < 0.45) {
      this.dominant = 0;
    }
    return notes;
  }

  /** Only a daughter lineage is news of evolution. Founders come back when spores hatch or the viewer adds them. */
  arrival(origin, creatures, size) {
    if (origin === "branch") return `A new lineage of ${creatures} has branched off, now ${size} strong.`;
    if (origin === "return") return `The first creatures are back: a founding line of ${creatures}, now ${size} strong.`;
    return `A freshly seeded line of ${creatures} has taken hold, now ${size} strong.`;
  }

  watchBalance(now, lineages, payload, population) {
    const notes = [];
    const sick = payload?.infected_count ?? 0;
    if (!this.outbreak && sick >= 6 && sick / population > 0.15) {
      this.outbreak = true;
      notes.push({ text: `An infection is spreading: ${sick} of ${population} creatures are sick.` });
    } else if (sick / population < 0.05) {
      this.outbreak = false;
    }
    this.populations = this.populations.filter((p) => now - p.at < 30);
    const before = this.populations[0];
    if (before && now - before.at > 12 && before.size >= 40 && population < before.size * 0.6) {
      this.populations = [];
      notes.push({ text: `The population has crashed from ${before.size} to ${population}.` });
    }
    this.populations.push({ at: now, size: population });
    return notes;
  }

  watchGenerations(latest, generation) {
    const reached = Math.floor(generation / 25);
    if (reached <= this.milestone) return [];
    this.milestone = reached;
    const cells = latest?.mean_cells ?? 0;
    const growth =
      this.founderCells && Math.abs(cells - this.founderCells) >= 0.4
        ? ` Bodies average ${cells.toFixed(1)} cells; the founders had ${this.founderCells.toFixed(1)}.`
        : "";
    return [{ text: `Generation ${generation}.${growth}` }];
  }

  offerTip(now) {
    if (now - this.quietSince < TIP_AFTER_SEC || this.tip >= this.tips.length) return null;
    return { text: this.tips[this.tip++] };
  }
}
