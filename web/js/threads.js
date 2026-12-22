// How many threads to simulate with. Pure logic, no DOM.

const FEWEST = 2;
const MOST = 4;

/** Half the cores, from two to four: the tank is small, and the page needs the rest. */
export function simulationThreads(cores = MOST) {
  return Math.min(MOST, Math.max(FEWEST, Math.floor((cores || MOST) / 2)));
}
