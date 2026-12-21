// The leap ahead: runs many generations in short slices, then says what came of it.
//
// Pure logic, no DOM. Every sentence states something the simulation measured.

const TICKS_PER_SECOND = 30;
const MAX_TICKS = 9000;
const MAX_WAIT_MS = 20_000;
// A longer gap between frames means the tab was hidden, not that the viewer was waiting.
const LONGEST_FRAME_MS = 500;
const SLICE_MS = 12;
const TICKS_PER_STEP = 4;
const FEW = 0.25;

export class Jump {
  constructor(simulation, generations = 25) {
    this.simulation = simulation;
    this.from = simulation.get_max_generation();
    this.target = this.from + generations;
    this.generation = this.from;
    this.ticks = 0;
    this.waitedMs = 0;
    this.lastFrameAt = null;
    this.stopped = false;
    simulation.watch_families();
  }

  get reached() {
    return this.generation >= this.target;
  }

  /** End the leap early, at the next slice. */
  stop() {
    this.stopped = true;
  }

  /** Run for one slice of a frame. Returns whether the leap is over. */
  advance(clock = () => performance.now()) {
    const start = clock();
    this.waitedMs += Math.min(start - (this.lastFrameAt ?? start), LONGEST_FRAME_MS);
    this.lastFrameAt = start;
    let now = start;
    while (now - start < SLICE_MS && !this.isOver()) {
      this.simulation.step_many(TICKS_PER_STEP);
      this.ticks += TICKS_PER_STEP;
      this.generation = this.simulation.get_max_generation();
      now = clock();
    }
    return this.isOver();
  }

  isOver() {
    return this.reached || this.stopped || this.ticks >= MAX_TICKS || this.waitedMs >= MAX_WAIT_MS;
  }
}

/** Tank time in words, such as `2 min 35 s`. */
export function tankTime(ticks) {
  const seconds = Math.round(ticks / TICKS_PER_SECOND);
  const minutes = Math.floor(seconds / 60);
  if (!minutes) return `${seconds} s`;
  return seconds % 60 ? `${minutes} min ${seconds % 60} s` : `${minutes} min`;
}

/** Generations are counted along the longest family line, which most creatures are well short of. */
function describeArrival({ from, generation, reached, ticks }) {
  const gained = generation - from;
  const after = `after ${tankTime(ticks)} of tank time`;
  if (gained < 1) {
    const change = gained === 0 ? "is still at" : `went from generation ${from} back to`;
    return { title: "The jump stopped early", lead: `The longest family line ${change} generation ${generation}, ${after}.` };
  }
  return {
    title: gained === 1 ? "1 generation later" : `${gained} generations later`,
    lead: `${reached ? "" : "The jump stopped early. "}The longest family line has reached generation ${generation}, ${after}.`,
  };
}

function describeSurvivors({ elders, surviving }) {
  const crowd = `${elders} creatures alive when you jumped`;
  if (surviving === 0) return `None of the ${crowd} still has family here.`;
  const only = surviving / elders < FEW ? "Only " : "";
  return `${only}${surviving} of the ${crowd} still ${surviving === 1 ? "has" : "have"} family here.`;
}

const anatomy = ({ cell_count: cells, role }) => `${cells} ${cells === 1 ? "cell" : "cells"}, ${role.toLowerCase()}`;

/** The words on the card shown after a leap. `summary` is `jump_summary_json()`, parsed. */
export function describeJump(jump, summary) {
  const arrival = describeArrival(jump);
  if (!summary) return { ...arrival, fact: "Nothing is alive here now." };
  const { founder, typical, family_size: size, population } = summary;
  return {
    ...arrival,
    fact: describeSurvivors(summary),
    then: { generation: `Generation ${founder.generation}`, body: anatomy(founder), role: "The founder" },
    now: {
      generation: `Generation ${typical.generation}`,
      body: anatomy(typical),
      role: `Typical of the largest lineage, ${size} of ${population} creatures`,
    },
  };
}
