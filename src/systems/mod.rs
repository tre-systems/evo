pub mod energy;
pub mod interaction;
pub mod movement;
pub mod reproduction;

pub use energy::*;
pub use interaction::*;
pub use movement::*;
pub use reproduction::*;

use crate::components::{Color, Energy, LifeHistory, MovementStyle, Position, Size, Velocity};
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
    pub clade_id: Vec<u32>,
    pub age: Vec<u32>,
    pub max_age: Vec<u32>,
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
        self.clade_id.clear();
        self.age.clear();
        self.max_age.clear();
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.entities.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn push(
        &mut self,
        entity: Entity,
        pos: &Position,
        genes: &Genes,
        energy: &Energy,
        size: &Size,
        velocity: &Velocity,
        life: &LifeHistory,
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
        self.clade_id.push(life.clade_id);
        self.age.push(life.age);
        self.max_age.push(life.max_age);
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
            &LifeHistory::default(),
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
    /// of `population_density` so mortality lags the population (boom/bust).
    pub crowding_pressure: f32,
    pub energy_max: f32,
    pub age: u32,
    pub max_age: u32,
    pub clade_id: u32,
    /// Primary-production multiplier (1.0 normally, lowered during a Famine shock).
    pub famine_scale: f32,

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
    LifeHistory,
);

/// Body radius derived primarily from genetic `size_factor`, modulated smoothly
/// by nutritional state so hungry organisms grow visibly leaner without shrinking
/// to a fraction of their skeleton (and predators can still hunt when hungry).
pub fn derive_radius(energy: f32, size_factor: f32, min: f32, max: f32) -> f32 {
    let plump = (energy.max(0.0) / 85.0).sqrt().clamp(0.45, 1.35);
    (3.8 * size_factor * (0.58 + 0.42 * plump)).clamp(min, max)
}

/// Build a creature from its genes, energy, and lineage state, deriving size,
/// color, and movement style.
#[allow(clippy::too_many_arguments)]
pub fn creature_bundle_with_life(
    pos: Position,
    energy_current: f32,
    energy_max: f32,
    genes: Genes,
    max_radius: f32,
    min_radius: f32,
    life: LifeHistory,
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
        life,
    )
}

/// Convenience helper for spawning a Gen 0 founder creature with default lineage.
pub fn creature_bundle(
    pos: Position,
    energy_current: f32,
    energy_max: f32,
    genes: Genes,
    max_radius: f32,
    min_radius: f32,
) -> CreatureBundle {
    let max_age = genes.expected_lifespan();
    let life = LifeHistory {
        max_age,
        parent_x: pos.x,
        parent_y: pos.y,
        ..LifeHistory::default()
    };
    creature_bundle_with_life(
        pos,
        energy_current,
        energy_max,
        genes,
        max_radius,
        min_radius,
        life,
    )
}
