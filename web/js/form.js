// Long form: the piece moves through sections of three to six minutes, each with its own players.
//
// The ecosystem decides when a section ends and what follows. After three minutes, a section
// lasts as long as the lineage then leading it survives. The next one is chosen from slow facts:
// how far one lineage outnumbers the rest, and how tense the water has been.

const SHORTEST_SEC = 180;
const LONGEST_SEC = 330;
// The opening is short, so a new listener soon hears the music change.
const OPENING_SEC = 225;
// Near-silence follows any section that ends at least this long after the last one.
const STILL_EVERY_SEC = 480;
const STILL_SEC = 45;
// The foundation drops out and the pad recedes in one phrase of every four.
const PHRASES_PER_BREATH = 4;
// Phrases each harmonic field is held for, in turn. Unequal, so changes are never predictable.
const HOLDS = [4, 3, 5, 2, 6];
// How strongly a section is preferred for each section played since it was last heard.
const FRESHNESS = 0.3;
const LONG_AGO = 6;

// `players` are instrument indices in the order of `INSTRUMENTS`, and `parts` is how many play at
// once. Only the current has a sequence. A `pace` of 2 plays tunes twice as fast. `suits` scores how well a section fits the ecosystem.
export const SECTIONS = {
  current: { players: [2, 3, 4, 0], parts: 4, bass: true, pad: 0.9, suits: ({ lead }) => 1 - lead },
  open: { players: [0, 3, 1, 5], parts: 3, bass: true, pad: 1, suits: ({ tension }) => 1 - 1.6 * tension },
  deep: { players: [4, 1, 5], parts: 3, bass: true, pad: 1, suits: ({ tension }) => 1.8 * tension },
  alone: { players: [0, 4, 3], parts: 1, bass: false, pad: 1, pace: 2, suits: ({ lead }) => 1.4 * lead },
};
const STILLNESS = { players: [0], parts: 0, bass: false, pad: 0.3 };

export class Form {
  constructor(phraseSec) {
    this.phraseSec = phraseSec;
    this.restart();
  }

  /** Every world opens with the current, whose players enter one phrase at a time. */
  restart() {
    this.name = "current";
    this.phase = "open";
    this.age = 0;
    this.sinceStill = 0;
    this.leader = null;
    this.played = ["current"];
    this.holds = 0;
    this.holdLeft = HOLDS[0];
  }

  get section() {
    return this.phase === "still" ? STILLNESS : SECTIONS[this.name];
  }

  phrases(seconds) {
    return Math.round(seconds / this.phraseSec);
  }

  /**
   * Move on one phrase.
   * @param {{lead:number, tension:number, leader:number, living:Set<number>}} world slow facts
   * @returns {boolean} whether a new group of players takes over
   */
  advance(world) {
    this.age += 1;
    this.sinceStill += 1;
    if (this.phase === "open") {
      if (this.isOver(world)) this.phase = "closing";
      return false;
    }
    if (this.phase === "closing" && this.sinceStill >= this.phrases(STILL_EVERY_SEC)) {
      this.phase = "still";
      this.age = 0;
      return true;
    }
    if (this.phase === "still" && this.age < this.phrases(STILL_SEC)) return false;
    if (this.phase === "still") this.sinceStill = 0;
    this.begin(this.choose(world));
    return true;
  }

  isOver({ leader, living }) {
    const longest = this.played.length === 1 ? OPENING_SEC : LONGEST_SEC;
    if (this.age >= this.phrases(longest)) return true;
    if (this.age < this.phrases(SHORTEST_SEC)) return false;
    this.leader ??= leader;
    return !living.has(this.leader);
  }

  begin(name) {
    this.name = name;
    this.phase = "open";
    this.age = 0;
    this.leader = null;
    this.played.push(name);
  }

  /** The section that suits the ecosystem best, favoring those not heard for longest. */
  choose(world) {
    const ago = (name) => Math.min(LONG_AGO, this.played.slice().reverse().indexOf(name) + 1 || LONG_AGO);
    const fit = (name) => SECTIONS[name].suits(world) + FRESHNESS * ago(name);
    return Object.keys(SECTIONS)
      .filter((name) => name !== this.name)
      .reduce((best, name) => (fit(name) > fit(best) ? name : best));
  }

  /** How many of the section's players have entered. They join one phrase at a time. */
  entered() {
    if (this.phase === "closing") return 1;
    return Math.min(this.section.parts, this.age + 1);
  }

  /** Whether the pad stands alone, without the foundation beneath it. */
  isExposed() {
    if (this.phase !== "open" || !this.section.bass) return true;
    return this.age % PHRASES_PER_BREATH === PHRASES_PER_BREATH - 1;
  }

  padLevel() {
    const receding = this.phase === "closing" || (this.section.bass && this.isExposed());
    return this.section.pad * (receding && this.phase !== "still" ? 0.45 : 1);
  }

  /** Count down the current field. True when the harmony should move. */
  harmonyIsDue() {
    this.holdLeft -= 1;
    if (this.holdLeft > 0) return false;
    this.holds += 1;
    this.holdLeft = HOLDS[this.holds % HOLDS.length];
    return true;
  }
}
