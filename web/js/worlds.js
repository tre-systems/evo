// The four habitats as they ship, and how a world is named in the address bar. Pure logic, no DOM.

export const WORLD_SIZE = 800;

export const HABITATS = {
  tidal: {
    label: "Tidal Pool · Sun & Reef",
    shortName: "Tidal Pool",
    seed: 21,
    habitat: 0,
    params: { sunlight: 1.0, nutrients: 1.0, mutation: 1.0, predation: 1.0, currents: 0.75 },
    visual: { glow: 0.42, trails: 0.84, brightness: 0.96, size: 1.15 },
  },
  abyss: {
    label: "Abyssal Gradient · Split Basin",
    shortName: "Abyssal",
    seed: 24,
    habitat: 1,
    params: { sunlight: 1.05, nutrients: 1.10, mutation: 1.10, predation: 1.05, currents: 0.80 },
    visual: { glow: 0.44, trails: 0.85, brightness: 0.98, size: 1.15 },
  },
  pelagic: {
    label: "Open Pelagic · Current Arena",
    shortName: "Open Pelagic",
    seed: 4,
    habitat: 2,
    params: { sunlight: 1.0, nutrients: 1.15, mutation: 1.05, predation: 1.15, currents: 1.40 },
    visual: { glow: 0.42, trails: 0.87, brightness: 0.96, size: 1.15 },
  },
  soup: {
    label: "Primordial Soup · Single Ancestor",
    shortName: "Soup",
    seed: 29,
    habitat: 3,
    params: { sunlight: 1.15, nutrients: 1.25, mutation: 1.25, predation: 0.95, currents: 1.10 },
    visual: { glow: 0.44, trails: 0.84, brightness: 0.96, size: 1.18 },
  },
};

export const DEFAULT_HABITAT = "tidal";

const isHabitat = (key) => Object.hasOwn(HABITATS, key);

/** The habitat with this number, as the simulation counts them. */
export const habitatKeyOf = (mode) =>
  Object.keys(HABITATS).find((key) => HABITATS[key].habitat === mode) ?? DEFAULT_HABITAT;

export const randomSeed = () => Math.floor(Math.random() * 1_000_000_000) + 1;

/** The world a link asks for: a habitat, and a seed or that habitat's own. */
export function worldFromQuery(search) {
  const params = new URLSearchParams(search);
  const asked = params.get("habitat") || params.get("scenario") || "";
  const habitatKey = isHabitat(asked) ? asked : DEFAULT_HABITAT;
  const raw = params.get("seed")?.trim() ?? "";
  const seed = /^\d+$/.test(raw) ? Number.parseInt(raw, 10) : NaN;
  if (Number.isSafeInteger(seed)) return { habitatKey, seed };
  return { habitatKey, seed: asked === "random" ? randomSeed() : HABITATS[habitatKey].seed };
}

/** The address of a world, keeping whatever else the current address holds. */
export function urlForWorld(href, { habitatKey, seed }) {
  const url = new URL(href);
  url.searchParams.set("habitat", habitatKey);
  url.searchParams.set("seed", String(seed));
  url.searchParams.delete("scenario");
  return url.toString();
}
