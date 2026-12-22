// What a day does to the tank: who starves at night, and how today compares with yesterday.
//
// Pure logic, no DOM. Time is counted in simulation ticks, so speed and pauses change nothing.

const DAY = 1800;
const HALF = DAY / 2;
// The light passes its midpoint a quarter of a day after noon, at tick 0.
const FIRST_DUSK = DAY / 4;
// A half counts as watched from its start if the first look came at most this late.
const PROMPT = 150;
// Daylight watched for less than this says too little to compare a night with.
const MIN_DAYLIGHT = 300;
// Long enough into the night for hunger to show.
const NIGHT_VERDICT_AFTER = 600;
const MIN_STARVED = 6;
const CLEARLY_MORE = 1.5;
const DAYS_BETWEEN_REMINDERS = 6;
const HARD_NIGHT = 0.7;
const CRASH = 0.6;
const CRASH_MIN_SIZE = 40;

/** Which half-day a tick falls in. Even halves are nights. */
const halfOf = (tick) => Math.floor((tick - FIRST_DUSK) / HALF);
const isNight = (half) => half % 2 === 0;

export class DayWatch {
  constructor() {
    this.reset();
  }

  reset() {
    this.sizes = [];
    this.half = null;
    this.dayBefore = null;
    this.explained = false;
    this.lastNightNote = -Infinity;
    this.lastCrash = -Infinity;
  }

  /** @returns {string|null} a sentence, only when `mayReport` and something measured supports it */
  observe({ tick, deaths, population }, mayReport) {
    if (!Number.isFinite(tick) || !deaths) return null;
    const ended = this.turnHalf(tick, deaths, population);
    const crash = this.watchCrash(tick, population, mayReport);
    if (crash || !mayReport) return crash;
    return this.explained ? this.recallHardNight(tick, ended, population) : this.explainNight(tick, deaths);
  }

  /** Start a new half-day when one begins. Returns the half that just ended, if it was watched throughout. */
  turnHalf(tick, deaths, population) {
    const index = halfOf(tick);
    const before = this.half;
    if (before?.index === index) return null;
    const lateness = tick - (index * HALF + FIRST_DUSK);
    this.half = { index, from: tick, deaths, population, whole: lateness <= PROMPT };
    const followsOn = before?.index === index - 1 && this.half.whole;
    const daylight = followsOn && isNight(index) ? tick - before.from : 0;
    this.dayBefore = daylight >= MIN_DAYLIGHT ? { starved: starvedSince(before.deaths, deaths), daylight } : null;
    return followsOn && before.whole ? before : null;
  }

  /** The full account, given once: sunlight feeders starve faster tonight than they did by day. */
  explainNight(tick, deaths) {
    const elapsed = tick - this.half.from;
    if (!this.dayBefore || elapsed < NIGHT_VERDICT_AFTER) return null;
    const { starved, daylight } = this.dayBefore;
    const tonight = starvedSince(this.half.deaths, deaths);
    // Judged by whichever is stricter: the count, or the rate when the night has run longer.
    const expected = starved * Math.max(1, elapsed / daylight);
    if (tonight < MIN_STARVED || tonight < expected * CLEARLY_MORE) return null;
    this.explained = true;
    this.lastNightNote = tick;
    return `It is night. ${tonight} sunlight feeders have starved since dusk, against ${starved} in the daylight before. Their green cells make little energy in the dark.`;
  }

  /** Now and then, at dawn after a costly night. */
  recallHardNight(tick, ended, population) {
    if (!ended || !isNight(ended.index) || tick - this.lastNightNote < DAYS_BETWEEN_REMINDERS * DAY) return null;
    if (population > ended.population * HARD_NIGHT) return null;
    this.lastNightNote = tick;
    return `Dawn after a hard night. ${ended.population} creatures were alive at dusk, and ${population} are now.`;
  }

  /** The headcount taken closest to a tick, or 0 if none was taken around then. */
  sizeNear(tick) {
    const off = (s) => Math.abs(s.tick - tick);
    const nearest = this.sizes.reduce((best, s) => (off(s) < off(best) ? s : best));
    return off(nearest) <= PROMPT ? nearest.size : 0;
  }

  /** Numbers fall every night, so a crash is a fall against the same hour yesterday. */
  watchCrash(tick, population, mayReport) {
    this.sizes = this.sizes.filter((s) => tick - s.tick <= DAY + PROMPT);
    this.sizes.push({ tick, size: population });
    const yesterday = this.sizeNear(tick - DAY);
    const crashed = yesterday >= CRASH_MIN_SIZE && population < yesterday * CRASH;
    if (!crashed || !mayReport || tick - this.lastCrash < DAY) return null;
    this.lastCrash = tick;
    return `The population has crashed to ${population}. At this hour yesterday it was ${yesterday}.`;
  }
}

const starvedSince = (before, now) => now.starved_producers - before.starved_producers;
