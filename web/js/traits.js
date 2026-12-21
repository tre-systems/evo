// The story of each new organ: a mutation, then a verdict on whether it spread.
//
// Pure logic, no DOM. One mutant is not yet evolution, so a birth and its outcome are separate notes.

const SPREAD_SHARE = 0.25;
const SPREAD_HOLD_SEC = 30;
const TRIAL_SEC = 90;
const RARE_SHARE = 0.05;
const DECLINED_SHARE = 0.1;
const DECLINE_HOLD_SEC = 8;

const TRAITS = [
  {
    key: "eyed_share",
    name: "Eyes",
    plural: true,
    born: "A mutation has given a creature eyesight. It can spot food and danger from a distance.",
  },
  {
    key: "predator_share",
    name: "Jaws",
    plural: true,
    born: "A mutation has given a creature jaws. It can bite others and feed on them.",
  },
  {
    key: "armored_share",
    name: "Armor",
    plural: false,
    born: "A mutation has given a creature armor. Hard plates soften a bite.",
  },
];

const startingPhase = (share) => (share >= SPREAD_SHARE ? "spread" : share > 0 ? "rare" : "absent");

/** The phase that a trait's current share argues for, or null if nothing has changed. */
function verdictOn({ phase, bornAt }, share, now) {
  if (phase === "spread") return share < DECLINED_SHARE ? "rare" : null;
  if (share >= SPREAD_SHARE) return "spread";
  if (phase === "trial" && share < RARE_SHARE && now - bornAt >= TRIAL_SEC) return "rare";
  return null;
}

function outcome({ trait: { name, plural }, phase, peak }, after, share, population) {
  const have = plural ? "have" : "has";
  if (after === "spread") return `${name} ${have} spread to ${Math.round(share * 100)}% of creatures.`;
  const story =
    phase === "spread"
      ? `${have} become rare again`
      : peak >= DECLINED_SHARE
        ? `once reached ${Math.round(peak * 100)}% of creatures, then faded`
        : `${have} not caught on so far`;
  const it = plural ? "them" : "it";
  const carriers = Math.round(share * population);
  const count =
    carriers === 0
      ? `No creature has ${it} now.`
      : `Only ${carriers} of ${population} creatures ${carriers === 1 ? "has" : "have"} ${it}.`;
  return `${name} ${story}. ${count}`;
}

export class TraitWatch {
  /** Take the organs already present as given. */
  settleIn(payload) {
    this.stories = TRAITS.map((trait) => ({ trait, phase: startingPhase(payload?.[trait.key] ?? 0) }));
  }

  /** Announce organs that no creature had before. */
  births(now, payload) {
    const notes = [];
    for (const story of this.stories) {
      const share = payload?.[story.trait.key] ?? 0;
      if (story.phase !== "absent" || share === 0) continue;
      story.phase = "trial";
      story.bornAt = now;
      // After a leap ahead the organ may already be common; its verdict will say so.
      if (share < SPREAD_SHARE) notes.push({ text: story.trait.born });
    }
    return notes;
  }

  /** One outcome that has held long enough to report, or null. It waits until `canShow` is true. */
  verdict(now, payload, population, canShow) {
    let note = null;
    for (const story of this.stories) {
      if (story.phase === "absent") continue;
      const share = payload?.[story.trait.key] ?? 0;
      story.peak = Math.max(story.peak ?? 0, share);
      const next = verdictOn(story, share, now);
      if (next !== story.next) {
        story.next = next;
        story.since = now;
      }
      const hold = next === "spread" ? SPREAD_HOLD_SEC : DECLINE_HOLD_SEC;
      if (!next || !canShow || note || now - story.since < hold) continue;
      note = { text: outcome(story, next, share, population) };
      story.phase = next;
      story.next = null;
    }
    return note;
  }
}
