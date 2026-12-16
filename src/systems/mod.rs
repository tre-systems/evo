pub mod energy;
pub mod interaction;
pub mod movement;
pub mod reproduction;

pub use energy::*;
pub use interaction::*;
pub use movement::*;
pub use reproduction::*;

use crate::components::{Color, Energy, MovementStyle, Position, Size, Velocity};
use crate::config::SimulationConfig;
use crate::genes::Genes;
use crate::simulation::food::FoodField;
use crate::simulation::FastRng;
use hecs::Entity;

/// Dense slot index into [`NeighborCache`] (4 bytes, zero hashing).
pub type NeighborId = u32;

/// A read-only snapshot of a neighbour's hot fields, used by unit tests when
/// populating [`NeighborCache`] directly.
pub struct NeighborSnapshot {
    pub pos: Position,
    pub genes: Genes,
    pub energy: Energy,
    pub size: Size,
    pub velocity: Velocity,
}

/// Per-tick Structure-of-Arrays (SoA) neighbour cache, rebuilt each tick
/// alongside the spatial grid so hot-loop reads hit flat contiguous slices
/// instead of scattered `world.get` or `HashMap` lookups.
#[derive(Default)]
pub struct NeighborCache {
    pub entities: Vec<Entity>,
    pub entity_bits: Vec<u64>,
    pub pos_x: Vec<f32>,
    pub pos_y: Vec<f32>,
    pub vel_x: Vec<f32>,
    pub vel_y: Vec<f32>,
    pub energy_current: Vec<f32>,
    pub energy_max: Vec<f32>,
    pub size_radius: Vec<f32>,
    pub genes: Vec<Genes>,
}

impl NeighborCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.entities.clear();
        self.entity_bits.clear();
        self.pos_x.clear();
        self.pos_y.clear();
        self.vel_x.clear();
        self.vel_y.clear();
        self.energy_current.clear();
        self.energy_max.clear();
        self.size_radius.clear();
        self.genes.clear();
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.entities.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
    }

    pub fn push(
        &mut self,
        entity: Entity,
        pos: &Position,
        genes: &Genes,
        energy: &Energy,
        size: &Size,
        velocity: &Velocity,
    ) -> NeighborId {
        let id = self.entities.len() as NeighborId;
        self.entities.push(entity);
        self.entity_bits.push(entity.to_bits().get());
        self.pos_x.push(pos.x);
        self.pos_y.push(pos.y);
        self.vel_x.push(velocity.x);
        self.vel_y.push(velocity.y);
        self.energy_current.push(energy.current);
        self.energy_max.push(energy.max);
        self.size_radius.push(size.radius);
        self.genes.push(genes.clone());
        id
    }

    pub fn insert(&mut self, entity: Entity, snap: NeighborSnapshot) -> NeighborId {
        self.push(
            entity,
            &snap.pos,
            &snap.genes,
            &snap.energy,
            &snap.size,
            &snap.velocity,
        )
    }
}

/// Per-entity working state shared by every system during the compute phase.
/// Systems read the immutable inputs and mutate the `new_*` fields in turn; the
/// orchestrator then reads the result into an `EntityUpdate`.
pub struct EntityContext<'a> {
    pub genes: &'a Genes,
    pub pos: &'a Position,
    pub size: &'a Size,
    pub nearby_entities: &'a [NeighborId],
    pub cache: &'a NeighborCache,
    /// Global particle-life interaction matrix, indexed `[self_sector][other_sector]`.
    pub particle_matrix: &'a [[f32; 6]; 6],
    /// Read-only snapshot of the food field for this tick — drives both the
    /// primary-production gain (energy) and the food-seeking force (movement).
    pub food_field: &'a FoodField,
    pub config: &'a SimulationConfig,
    pub world_size: f32,
    /// Slowly advancing phase for the deterministic ocean-current flow field.
    pub flow_phase: f32,
    pub population_density: f32,
    /// Slow-moving (lagged) crowding pressure — the death rate reads this instead
    /// of `population_density` so mortality lags the population (boom/bust). See
    /// `Simulation::crowding_pressure`.
    pub crowding_pressure: f32,
    pub energy_max: f32,

    pub new_pos: Position,
    pub new_velocity: Velocity,
    pub new_energy: f32,
    /// Energy grazed from the food field this tick; the serial apply phase uses
    /// it to deplete the patches the creature fed on.
    pub grazed: f32,
    pub should_reproduce: bool,
    pub eaten_entity: Option<Entity>,
    /// Per-entity, per-tick RNG (seeded from the world seed + entity id + tick),
    /// so randomness is reproducible and independent of thread scheduling.
    pub rng: FastRng,
}

/// Uniform interface for the per-entity systems. Each system reads from and
/// mutates the shared [`EntityContext`]; the orchestrator runs them in order.
pub trait System {
    fn run(&self, ctx: &mut EntityContext);
}

/// The standard creature component bundle. Centralizes the archetype so the
/// initial spawn and reproduction cannot drift out of sync.
pub type CreatureBundle = (
    Position,
    Energy,
    Size,
    Genes,
    Color,
    Velocity,
    MovementStyle,
);

/// Energy needed per unit of body radius; radius scales with current energy and
/// the size-factor gene.
const ENERGY_PER_RADIUS_UNIT: f32 = 15.0;

/// Body radius derived from current energy and the size-factor gene, clamped to
/// `[min, max]`. The single source of truth for sizing — used by both the
/// creature bundle (spawn/reproduction) and the per-tick size update.
pub fn derive_radius(energy: f32, size_factor: f32, min: f32, max: f32) -> f32 {
    (energy / ENERGY_PER_RADIUS_UNIT * size_factor).clamp(min, max)
}

/// Build a creature from its genes and energy, deriving size, color, and
/// movement style. `max_radius` / `min_radius` bound the size clamp (offspring
/// and the initial population use different upper clamps).
pub fn creature_bundle(
    pos: Position,
    energy_current: f32,
    energy_max: f32,
    genes: Genes,
    max_radius: f32,
    min_radius: f32,
) -> CreatureBundle {
    let radius = derive_radius(energy_current, genes.size_factor(), min_radius, max_radius);
    let color = genes.get_color();
    let movement_style = genes.behavior.movement_style.clone();
    (
        pos,
        Energy {
            current: energy_current,
            max: energy_max,
        },
        Size { radius },
        genes,
        color,
        Velocity { x: 0.0, y: 0.0 },
        movement_style,
    )
}
