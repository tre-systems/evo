//! Parallel sensory evaluation, directional eye vision with rock occlusion,
//! chemical plume chemotaxis, CTRNN step, propulsion, and energy budget.

use crate::brain::{BrainState, NUM_INPUTS, NUM_OUTPUTS};
use crate::config::SimulationConfig;
use crate::genes::{CellType, MAX_EXPRESSED_CELLS};
use crate::habitat::Habitat;
use crate::simulation::organism::Organism;

/// Half-angle cosine for each directional `Eye` organ (`~52°` half-angle / `~104°` cone).
const EYE_CONE_COS: f32 = 0.62;
/// Short tactile / chemical sensing reach for blind cells or out-of-cone cues.
const BLIND_SENSE_RANGE: f32 = 48.0;
/// How far ahead a wall is felt.
const WALL_PROBE: f32 = 58.0;

/// Read-only per-organism spatial summary for parallel sensing & brain compute.
#[derive(Clone, Copy)]
pub(crate) struct OrgSenseProxy {
    pub id: u32,
    pub clade_id: u32,
    pub x: f32,
    pub y: f32,
    pub mass: f32,
    pub bounding_radius: f32,
    pub photo_count: u8,
    pub has_jaw: bool,
    pub speed: f32,
    pub camouflage: f32,
    pub display_trait: f32,
    pub sunlight: f32,
}

/// Per-organism result computed in parallel via Rayon and applied deterministically.
#[derive(Clone)]
pub(crate) struct ParallelEval {
    pub next_brain: BrainState,
    pub fx: f32,
    pub fy: f32,
    pub torque: f32,
    pub energy_delta: f32,
    pub photo_gain: f32,
}

/// Smooth obstacle lateral cue avoiding the discontinuous `signum()` jump at `ly == 0`.
#[inline]
fn smooth_side_cue(ly: f32, tie_id: u32) -> f32 {
    if ly.abs() < 1e-4 {
        if tie_id & 1 == 0 {
            0.35
        } else {
            -0.35
        }
    } else {
        ly / (ly.abs() + 0.22)
    }
}

/// A live eye: where it is and which way it faces.
#[derive(Clone, Copy)]
struct Eye {
    x: f32,
    y: f32,
    dx: f32,
    dy: f32,
}

/// Something within range, placed relative to the way the body faces.
struct Bearing {
    /// Distance in world units.
    d: f32,
    /// +1 straight ahead, -1 behind.
    ahead: f32,
    /// +1 to the right, -1 to the left.
    side: f32,
    /// Whether it is close enough to feel without seeing it.
    tactile: bool,
}

/// Cues added up separately on the left and right of the body.
#[derive(Default)]
struct Sides {
    left: f32,
    right: f32,
}

impl Sides {
    fn add(&mut self, side: f32, strength: f32) {
        if side >= 0.0 {
            self.right += strength * side;
        } else {
            self.left += strength * (-side);
        }
    }

    /// Which side is stronger, from -1 (left) to 1 (right). `floor` quiets faint cues.
    fn balance(&self, floor: f32) -> f32 {
        (self.right - self.left) / (self.right + self.left + floor)
    }
}

/// What the senses report about other bodies.
struct Neighbours {
    prey_lr: f32,
    threat_lr: f32,
    kin: f32,
    /// Share of sunlight left after the shade of phototrophs overhead.
    canopy_shade: f32,
}

/// Forces and cost of one tick of swimming, in the body's own frame.
#[derive(Default)]
struct Swim {
    fx: f32,
    fy: f32,
    torque: f32,
    burn: f32,
}

/// One creature's view of the world for one tick. Reads everything, changes nothing.
struct Senses<'a> {
    org: &'a Organism,
    habitat: &'a Habitat,
    ch: f32,
    sh: f32,
    range: f32,
    eyes: [Eye; MAX_EXPRESSED_CELLS],
    eye_count: usize,
}

impl<'a> Senses<'a> {
    fn new(org: &'a Organism, habitat: &'a Habitat) -> Self {
        let (ch, sh) = (org.heading.cos(), org.heading.sin());
        let blank = Eye {
            x: org.x,
            y: org.y,
            dx: ch,
            dy: sh,
        };
        let mut senses = Self {
            org,
            habitat,
            ch,
            sh,
            range: org.body.sense_range,
            eyes: [blank; MAX_EXPRESSED_CELLS],
            eye_count: 0,
        };
        for (ci, cell) in org.body.cells.iter().enumerate() {
            let room = senses.eye_count < MAX_EXPRESSED_CELLS;
            if cell.cell_type == CellType::Eye && org.is_cell_alive(ci) && room {
                let unplaced = (org.x, org.y, cell.radius, org.heading + cell.local_angle);
                let (x, y, _, facing) = org.world_cells.get(ci).copied().unwrap_or(unplaced);
                senses.eyes[senses.eye_count] = Eye {
                    x,
                    y,
                    dx: facing.cos(),
                    dy: facing.sin(),
                };
                senses.eye_count += 1;
            }
        }
        senses
    }

    /// Where a point lies, or `None` if it is out of range or exactly here.
    fn bearing(&self, x: f32, y: f32) -> Option<Bearing> {
        let (dx, dy) = (x - self.org.x, y - self.org.y);
        let d2 = dx * dx + dy * dy;
        if d2 > self.range * self.range || d2 < 1e-4 {
            return None;
        }
        let d = d2.sqrt();
        let (ux, uy) = (dx / d, dy / d);
        Some(Bearing {
            d,
            ahead: ux * self.ch + uy * self.sh,
            side: -ux * self.sh + uy * self.ch,
            tactile: d2 <= BLIND_SENSE_RANGE * BLIND_SENSE_RANGE,
        })
    }

    /// How well the best-placed eye sees a point, in `[0.35, 1.0]`, or zero if none does.
    fn visibility(&self, x: f32, y: f32) -> f32 {
        let mut best = -1.0f32;
        for eye in &self.eyes[..self.eye_count] {
            let (ex, ey) = (x - eye.x, y - eye.y);
            let d2 = ex * ex + ey * ey;
            if d2 <= 1e-4 {
                continue;
            }
            let inv_d = 1.0 / d2.sqrt();
            let align = (ex * eye.dx + ey * eye.dy) * inv_d;
            if align >= EYE_CONE_COS
                && align > best
                && !self.habitat.line_occluded_by_rock(eye.x, eye.y, x, y)
            {
                best = align;
            }
        }
        if best < EYE_CONE_COS {
            return 0.0;
        }
        0.35 + 0.65 * ((best - EYE_CONE_COS) / (1.0 - EYE_CONE_COS)).clamp(0.0, 1.0)
    }

    /// Strength of a cue: `sight` scales what is seen, `touch` what is only felt nearby.
    fn cue(&self, at: &Bearing, seen: f32, sight: f32, touch: f32) -> Option<f32> {
        if seen > 0.0 {
            Some((1.0 - at.d / self.range).powi(2) * sight * seen)
        } else if at.tactile {
            Some((1.0 - at.d / BLIND_SENSE_RANGE).powi(2) * touch)
        } else {
            None
        }
    }

    /// How much stronger a scent gets toward the right, and straight ahead.
    fn turn_gradient(&self, gx: f32, gy: f32) -> (f32, f32) {
        (-gx * self.sh + gy * self.ch, gx * self.ch + gy * self.sh)
    }

    /// Food to the left or right, and ahead: morsels in reach, plus the scent drifting from
    /// distant blooms, which leads around rocks.
    fn food(&self) -> (f32, f32) {
        let mut sides = Sides::default();
        let mut ahead = 0.0f32;
        for morsel in &self.habitat.nutrients {
            let Some(at) = self.bearing(morsel.x, morsel.y) else {
                continue;
            };
            let seen = self.visibility(morsel.x, morsel.y);
            let Some(strength) = self.cue(&at, seen, 1.45, 0.42) else {
                continue;
            };
            sides.add(at.side, strength);
            if at.ahead > 0.0 {
                ahead += strength * at.ahead;
            }
        }
        let (gx, gy, scent) = self.habitat.sample_food_plume(self.org.x, self.org.y);
        let (scent_side, scent_ahead) = self.turn_gradient(gx, gy);
        let side = (sides.balance(0.35) + (scent_side * 2.2).tanh() * 0.45).clamp(-1.0, 1.0);
        let front = (ahead * 0.85 + scent * 0.35 + scent_ahead.max(0.0) * 1.2).tanh();
        (side, front)
    }

    /// How well another body is seen. Camouflage hides it; moving, bright light and courtship
    /// colours give it away.
    fn sighting(&self, other: &OrgSenseProxy, d: f32) -> f32 {
        if self.eye_count == 0 {
            return 0.0;
        }
        let motion = (other.speed / 2.8).clamp(0.0, 1.0) * 0.65;
        let shade = 1.0 + (1.0 - other.sunlight.clamp(0.0, 1.0)) * 0.30;
        let display = other.display_trait.clamp(0.0, 1.0) * 0.45;
        let hidden = (other.camouflage * (1.0 - motion) * shade - display).clamp(0.0, 0.82);
        if d > self.range * (1.0 - hidden * 0.62) {
            return 0.0;
        }
        self.visibility(other.x, other.y) * (1.0 - hidden * 0.52)
    }

    /// Light that a phototroph higher in the water takes from this body.
    fn shade_from(&self, other: &OrgSenseProxy) -> f32 {
        let org = self.org;
        if other.photo_count == 0 || other.y >= org.y - 4.0 {
            return 0.0;
        }
        let above = org.y - other.y;
        let aside = (other.x - org.x).abs();
        let span = other.bounding_radius + org.body.bounding_radius + 26.0;
        if above >= 240.0 || aside >= span {
            return 0.0;
        }
        let depth = 1.0 - above / 240.0;
        other.photo_count as f32 * (1.0 - aside / span) * (0.45 + 0.55 * depth) * 0.08
    }

    fn neighbours(&self, proxies: &[OrgSenseProxy]) -> Neighbours {
        let org = self.org;
        let (mut prey, mut threat) = (Sides::default(), Sides::default());
        let (mut kin, mut shaded) = (0.0f32, 0.0f32);
        for other in proxies.iter().filter(|o| o.id != org.id) {
            shaded += self.shade_from(other);
            let Some(at) = self.bearing(other.x, other.y) else {
                continue;
            };
            let seen = self.sighting(other, at.d);
            let Some(strength) = self.cue(&at, seen, 1.35, 0.38) else {
                continue;
            };
            // Only an eye can tell a large jawed body from a harmless one.
            let dangerous = seen > 0.0 && other.has_jaw && other.mass >= org.body.total_mass * 0.85;
            if other.clade_id == org.clade_id {
                kin += strength;
            } else if dangerous {
                threat.add(at.side, strength);
            } else {
                prey.add(at.side, strength);
            }
        }
        Neighbours {
            prey_lr: prey.balance(0.30).clamp(-1.0, 1.0),
            threat_lr: threat.balance(0.25).clamp(-1.0, 1.0),
            kin: (kin * 0.65).tanh(),
            canopy_shade: (1.0 - shaded).clamp(0.45, 1.0),
        }
    }

    /// Rocks and walls to the left or right.
    fn obstacles(&self) -> f32 {
        let (org, ch, sh) = (self.org, self.ch, self.sh);
        let reach = (self.range * 0.62).clamp(42.0, 130.0);
        let mut cue = 0.0f32;
        for rock in &self.habitat.rocks {
            let (dx, dy) = (rock.x - org.x, rock.y - org.y);
            let centre = (dx * dx + dy * dy).sqrt();
            let d = centre - rock.radius;
            if d >= reach || d <= -rock.radius {
                continue;
            }
            let inv_d = 1.0 / centre.max(1.0);
            let ahead = (dx * ch + dy * sh) * inv_d;
            let side = (-dx * sh + dy * ch) * inv_d;
            if ahead > -0.15 {
                cue += smooth_side_cue(side, org.id) * (1.0 - d.max(0.0) / reach).powi(2);
            }
        }
        let half = self.habitat.world_size * 0.5;
        let (probe_x, probe_y) = (org.x + ch * WALL_PROBE, org.y + sh * WALL_PROBE);
        if probe_x.abs() > half - 26.0 || probe_y.abs() > half - 26.0 {
            let to_centre = org.x * sh - org.y * ch;
            cue -= smooth_side_cue(to_centre / half.max(1.0), org.id) * 0.65;
        }
        cue.clamp(-1.0, 1.0)
    }

    /// Which side the scent of wounded creatures comes from.
    fn alarm(&self) -> f32 {
        let (gx, gy, _) = self.habitat.sample_alarm_plume(self.org.x, self.org.y);
        (self.turn_gradient(gx, gy).0 * 3.0).tanh()
    }
}

/// Turn the brain's commands into force. Only tail cells push; a body without one barely drifts.
fn swim(org: &Organism, brain: &BrainState, [thrust, turn, burst]: [f32; NUM_OUTPUTS]) -> Swim {
    let mut swim = Swim::default();
    if org.body.flagellum_count == 0 {
        swim.fx += thrust * 0.04;
        swim.torque += turn * 0.08;
        swim.burn += 0.008 * thrust;
        return swim;
    }
    let burst_mul = 1.0 + burst * 0.80;
    for tail in &org.body.cells {
        if tail.cell_type != CellType::Flagellum {
            continue;
        }
        let size = (tail.radius / 3.8).clamp(0.65, 1.75);
        let steer = match tail.side {
            -1 => (1.0 + turn * 0.80).clamp(0.10, 1.85),
            1 => (1.0 - turn * 0.80).clamp(0.10, 1.85),
            _ => 1.0,
        };
        let beat = 0.82 + 0.18 * (brain.cpg_phase + tail.phase).sin();
        let drive = thrust * steer * burst_mul * beat;
        let push = 0.54 * size * drive;
        let fx = -tail.local_angle.cos() * push;
        let fy = -tail.local_angle.sin() * push;
        swim.fx += fx;
        swim.fy += fy;
        swim.torque += (tail.lx * fy - tail.ly * fx) * 0.56;
        if tail.side == 0 {
            swim.torque += turn * size * 1.25 * (0.35 + 0.65 * thrust);
        }
        swim.burn += (0.015 * drive + 0.026 * drive * drive) * size;
    }
    swim
}

/// Energy per tick from sunlight cells. `light` is the strength of sun reaching this depth.
fn photosynthesis(org: &Organism, light: impl Fn(f32, f32) -> f32, crowding: f32) -> f32 {
    let camouflage = 1.0 - org.genome.camouflage.clamp(0.0, 1.0) * 0.28;
    let mut gain = 0.0f32;
    for (ci, cell) in org.body.cells.iter().enumerate() {
        if cell.cell_type == CellType::Photo {
            let (x, y, _, _) = org.world_cells[ci];
            let area = (cell.radius / 4.0).powf(1.12);
            let sun = light(x, y).clamp(0.0, 1.6);
            gain += 0.56 * area * cell.exposure * sun * crowding * camouflage;
        }
    }
    gain
}

/// What inherited traits cost to keep, every tick, whether or not they help.
fn trait_upkeep(org: &Organism) -> f32 {
    let genome = &org.genome;
    let toxin = genome.toxin.clamp(0.0, 1.0);
    let resist = genome.toxin_resist.clamp(0.0, 1.0);
    let camo = genome.camouflage.clamp(0.0, 1.0);
    let immunity = genome.immunity.clamp(0.0, 1.0);
    let long_life = (genome.lifespan_gene - 1.0).max(0.0);
    let display = genome.display_trait.clamp(0.0, 1.0);
    let aggression = genome.aggression.clamp(0.0, 1.0);
    let symbiosis = genome.symbiosis.clamp(0.0, 1.0);
    toxin * (0.026 + 0.012 * toxin)
        + resist * (0.020 + 0.008 * resist)
        + camo * (0.022 + 0.010 * camo)
        + (toxin * camo) * 0.030
        + immunity * immunity * 0.018
        + long_life * 0.010
        + display * display * 0.014 * (0.25 + 0.75 * org.mating_display)
        + aggression * aggression * 0.010 * org.territory_intensity
        + symbiosis * symbiosis * 0.004
}

/// Work out one creature's senses, thoughts, movement and energy for this tick.
///
/// It reads the world without changing it, so every creature can be evaluated in parallel.
/// No steering is written here: the brain alone decides what the senses mean.
pub(crate) fn evaluate_organism(
    org: &Organism,
    proxies: &[OrgSenseProxy],
    habitat: &Habitat,
    config: &SimulationConfig,
    flow_phase: f32,
    solar_scale: f32,
    pop_density: f32,
) -> ParallelEval {
    let senses = Senses::new(org, habitat);
    let (food_lr, food_ahead) = senses.food();
    let near = senses.neighbours(proxies);
    let light = |x, y| habitat.sunlight_at(x, y, flow_phase) * solar_scale * near.canopy_shade;
    let inputs: [f32; NUM_INPUTS] = [
        food_lr,
        food_ahead,
        near.prey_lr,
        near.threat_lr,
        near.kin,
        senses.obstacles(),
        light(org.x, org.y).clamp(0.0, 1.0),
        ((org.energy / org.body.max_energy.max(1.0)) * 2.0 - 1.0).clamp(-1.0, 1.0),
        senses.alarm(),
        0.0, // `BrainState::step` fills in the body clock
    ];
    let mut next_brain = org.brain.clone();
    let commands = next_brain.step(&org.genome.brain, inputs);
    let swim = swim(org, &next_brain, commands);

    let crowding = (1.0 - pop_density * 0.44).clamp(0.35, 1.0);
    let photo_gain = photosynthesis(org, light, crowding);
    let osmosis = 0.015 * crowding * config.nutrients.clamp(0.2, 2.0);
    let upkeep = (org.body.base_upkeep + trait_upkeep(org) + swim.burn) * config.metabolism;
    let vigour = 1.0 - org.infection.clamp(0.0, 1.0) * 0.16;
    let (ch, sh) = (senses.ch, senses.sh);
    ParallelEval {
        next_brain,
        fx: (swim.fx * ch - swim.fy * sh) * vigour,
        fy: (swim.fx * sh + swim.fy * ch) * vigour,
        torque: swim.torque,
        energy_delta: photo_gain + osmosis - upkeep,
        photo_gain,
    }
}
