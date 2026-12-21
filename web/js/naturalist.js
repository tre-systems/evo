// The naturalist: watches the living population and says, in plain words, what just changed.
//
// Pure logic, no DOM. Each `observe` call compares the world with what was last seen and may
// return one note `{ text, hue?, cladeId? }`. Notes only ever state measured facts.

const MIN_GAP_SEC = 7;
const TIP_AFTER_SEC = 24;
const LINEAGE_ESTABLISHED = 5;
const EXTINCTION_PEAK = 8;

const HUE_NAMES = [
  [0.035, "red"], [0.1, "orange"], [0.17, "gold"], [0.26, "lime"], [0.42, "green"], [0.53, "teal"],
  [0.67, "blue"], [0.78, "violet"], [0.9, "magenta"], [0.97, "rose"], [1.01, "red"],
];
const ROLE_PLURALS = ["grazers", "sunlight feeders", "swimmers", "sighted foragers", "hunters", "armored grazers"];

const TIPS = [
  "Click any creature to see its body, its brain and what it senses.",
  "Each color is a family line. Related creatures share a hue.",
  "The bright spot in each body is its nucleus. It glows with brain activity.",
  "Press G to leap ahead 25 generations.",
  "Scroll to zoom in. Tails, eyes and jaws are working parts, not decoration.",
];

export const hueName = (hue) => HUE_NAMES.find(([limit]) => hue < limit)[1];
const article = (word) => (/^[aeiou]/.test(word) ? "an" : "a");
const percent = (share) => `${Math.round(share * 100)}%`;

export class Naturalist {
  constructor() {
    this.reset();
  }

  /** Start fresh for a new or restored world. */
  reset() {
    this.known = null;
    this.firsts = new Set();
    this.dominant = 0;
    this.outbreak = false;
    this.hunted = false;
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
    const notes = [
      ...this.watchFirsts(latest, payload),
      ...this.watchLineages(lineages, population),
      ...this.watchBalance(now, lineages, payload, population),
      ...this.watchGenerations(latest, generation),
    ];
    if (now - this.lastNoteAt < MIN_GAP_SEC) {
      // Rare firsts wait their turn; everything else is stale by the time the line is free.
      this.held = notes.find((n) => n.keep) ?? this.held;
      return null;
    }
    const note = this.held ?? notes[0] ?? this.offerTip(now);
    if (note === this.held) this.held = null;
    if (note) this.lastNoteAt = this.quietSince = now;
    return note ?? null;
  }

  /** Take the first look at a world as given, so only later changes count as news. */
  settleIn(lineages, latest, payload, generation) {
    this.known = new Map(lineages.map((l) => [l.id, { ...this.describe(l), announced: true }]));
    for (const [key, present] of this.presence(latest, payload)) if (present) this.firsts.add(key);
    this.milestone = Math.floor(generation / 25);
    this.founderCells = generation < 2 ? latest?.mean_cells ?? 0 : 0;
    this.held = null;
    // Whatever already dominates, sickens or hunts here is the starting state, not news.
    const population = lineages.reduce((n, l) => n + l.singers.length, 0);
    this.dominant = lineages[0].share > 0.6 ? lineages[0].id : 0;
    this.outbreak = (payload?.infected_count ?? 0) / population > 0.15;
    this.hunted = (payload?.predator_share ?? 0) > 0.4;
  }

  describe(l) {
    return { peak: l.singers.length, hue: l.hue, role: l.role, parent: l.parent };
  }

  presence(latest, payload) {
    return [
      ["eyes", latest?.eye_share > 0],
      ["jaws", latest?.jaw_share > 0],
      ["armor", latest?.armor_share > 0],
      ["symbiosis", payload?.symbiont_pairs > 0],
      ["courtship", payload?.active_matings > 0],
    ];
  }

  watchFirsts(latest, payload) {
    const words = {
      eyes: "The first eyes have evolved. Their owners can see food and danger from a distance.",
      jaws: "Jaws have evolved. Creatures can now eat each other.",
      armor: "The first armor has evolved. Hard plates can turn a bite aside.",
      symbiosis: "Two different species have formed a partnership and are sharing energy.",
      courtship: "Two creatures are courting. Their young will mix genes from both parents.",
    };
    const notes = [];
    for (const [key, present] of this.presence(latest, payload)) {
      if (!present || this.firsts.has(key)) continue;
      this.firsts.add(key);
      notes.push({ text: words[key], keep: true });
    }
    return notes;
  }

  watchLineages(lineages, population) {
    const notes = [];
    const alive = new Set();
    for (const l of lineages) {
      alive.add(l.id);
      const size = l.singers.length;
      const seen = this.known.get(l.id) ?? { ...this.describe(l), announced: false };
      this.known.set(l.id, { ...seen, peak: Math.max(seen.peak, size), role: l.role });
      if (!seen.announced && size >= LINEAGE_ESTABLISHED) {
        this.known.get(l.id).announced = true;
        const color = hueName(l.hue);
        notes.push({
          text: `A new lineage of ${color} ${ROLE_PLURALS[l.role]} has branched off, now ${size} strong.`,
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

  watchBalance(now, lineages, payload, population) {
    const notes = [];
    const sick = payload?.infected_count ?? 0;
    if (!this.outbreak && sick >= 6 && sick / population > 0.15) {
      this.outbreak = true;
      notes.push({ text: `An infection is spreading: ${sick} of ${population} creatures are sick.` });
    } else if (sick / population < 0.05) {
      this.outbreak = false;
    }
    const hunters = payload?.predator_share ?? 0;
    if (!this.hunted && hunters > 0.4 && population >= 20) {
      this.hunted = true;
      notes.push({ text: `${percent(hunters)} of creatures now have jaws. Slow or soft bodies are at risk.` });
    } else if (hunters < 0.25) {
      this.hunted = false;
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
    if (now - this.quietSince < TIP_AFTER_SEC || this.tip >= TIPS.length) return null;
    return { text: TIPS[this.tip++] };
  }
}
