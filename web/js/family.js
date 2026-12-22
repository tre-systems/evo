// Following a family: what became of it, and the line its members came down.
//
// Pure logic, no DOM. Every sentence states something the simulation measured.

import { tankTime } from "./jump.js?v=dev";

const FATES = {
  eaten: "was eaten",
  aged: "died of old age",
  sick: "died of an infection",
  starved: "starved",
  culled: "was swept away in the bottleneck",
};
// Cell types as the simulation numbers them; 0 is plain tissue.
const ORGANS = [
  null,
  ["photosynthetic cell", "photosynthetic cells"],
  ["flagellum", "flagella"],
  ["eye", "eyes"],
  ["jaw", "jaws"],
  ["armor plate", "armor plates"],
];
const TICKS_PER_SECOND = 30;
const MOST_CHANGES = 2;

const plural = (n, one, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
const fateOf = (cause) => FATES[cause] ?? "died";

/** Tank time as spoken, such as `41 seconds`. */
export function spokenTime(ticks) {
  const seconds = Math.max(1, Math.round(ticks / TICKS_PER_SECOND));
  return seconds < 60 ? plural(seconds, "second") : tankTime(ticks);
}

/** The standing line about a family that is still going. */
export const describeFamily = ({ living }) => `Your family: ${living} alive`;

/** Said when the selected creature dies and a relative takes its place. */
export function describeHandover({ selected_fate: fate, direct_heir: direct, living }) {
  if (direct) return `It ${fateOf(fate)}. This is its youngest living descendant.`;
  const rest = living === 1 ? "the last of its family" : `the youngest of ${living} left in its family`;
  return `It ${fateOf(fate)} with no living descendants. This is ${rest}.`;
}

/** The same family in the inspector, with more room to speak. */
export const describeFamilyFully = ({ living, born }) => `Family: ${living} alive, ${born} born`;

/** Said when the selected creature was the last of its family. */
export const describeLastDeath = ({ last_fate: fate }) => `It ${fateOf(fate)}, the last of your family.`;

function describeYoung({ chosen, born, last_fate: fate }) {
  if (born === 0 && chosen > 1) return `None of its ${chosen} members had young in that time. The last one ${fateOf(fate)}.`;
  if (born === 0) return `It ${fateOf(fate)}, and no young were born to it in that time.`;
  return `${plural(born, "creature was", "creatures were")} born into it. The last one ${fateOf(fate)}.`;
}

/** What became of a family that has died out. `report` is `family_json()`, parsed. */
export function describeEnd(report) {
  const { ticks, elders, surviving } = report;
  const others = surviving === 0
    ? `None of the ${elders} creatures alive when you chose it is here now, and none has living descendants.`
    : `Of the ${elders} creatures alive when you chose it, ${surviving} ${
        surviving === 1 ? "is still here or has" : "are still here or have"
      } living descendants.`;
  return { title: `Your family lasted ${spokenTime(ticks)}`, story: describeYoung(report), others };
}

const organCounts = ({ cells }) => {
  const counts = new Array(ORGANS.length).fill(0);
  for (const { cell_type: type } of cells) if (ORGANS[type]) counts[type] += 1;
  return counts;
};

/** The largest differences in organs between a body and the one it came from. */
export function describeChange(body, before) {
  const [now, then] = [organCounts(body), organCounts(before)];
  const changes = now
    .map((n, type) => ({ type, n, by: n - then[type] }))
    .filter(({ by }) => by !== 0)
    .sort((a, b) => Math.abs(b.by) - Math.abs(a.by))
    .slice(0, MOST_CHANGES)
    .map(({ type, n, by }) => {
      const [one, many] = ORGANS[type];
      if (n === 0) return `no ${many}`;
      return `${Math.abs(by)} ${by > 0 ? "more" : "fewer"} ${Math.abs(by) === 1 ? one : many}`;
    });
  return changes.length ? changes.join(", ") : "same organs";
}

/**
 * The steps from a living creature back to its founder, and the lineages whose tunes go with them.
 * `ancestry` is `ancestry_json()`, parsed. Each step's `tune` is an index into `lineages`.
 */
export function describeLine({ creature, line }) {
  const isFounder = creature.generation === 0;
  // The creature stands for its own lineage, unless that lineage is also the founder's.
  const older = isFounder ? [] : line.length > 1 ? line.slice(1) : line;
  const bodies = [creature, ...older];
  const steps = bodies.map((body, i) => ({
    body,
    tune: i === 0 || line.length === 1 ? 0 : i,
    generation: `Generation ${body.generation}`,
    when: i === 0 ? "Now" : `${tankTime(creature.step - body.step)} ago`,
    change: i < bodies.length - 1 ? describeChange(body, bodies[i + 1]) : "The founder",
  }));
  return { ...describeDescent(creature, line), steps, lineages: line.map((e) => e.clade_id) };
}

function describeDescent(creature, line) {
  if (creature.generation === 0) {
    return { title: "This one is a founder", lead: "Its line begins with itself." };
  }
  const branches = line.length - 1;
  const how = [
    "Its line has never branched into a new lineage, so its founder had the same tune.",
    "Its line branched into a new lineage once, and the tune changed a little.",
  ][branches] ?? `Its line branched into a new lineage ${branches} times, and the tune changed a little each time.`;
  return { title: `${plural(creature.generation, "generation")} back to its founder`, lead: how };
}
