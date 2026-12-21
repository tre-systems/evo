use crate::components::{MovementType, Position, Size};
use crate::genes::Genes;
use crate::systems::{NeighborCache, NeighborId};

/// Per-entity neighbour force and target accumulators gathered in a single pass
/// over `nearby_entities`.
#[derive(Default)]
pub(super) struct NeighborAccumulators {
    pub target_x: f32,
    pub target_y: f32,
    pub found_target: bool,
    pub flock_center_x: f32,
    pub flock_center_y: f32,
    pub flock_velocity_x: f32,
    pub flock_velocity_y: f32,
    pub flock_count: i32,
    pub separation_x: f32,
    pub separation_y: f32,
    pub avoidance_x: f32,
    pub avoidance_y: f32,
    pub flee_x: f32,
    pub flee_y: f32,
    pub particle_force_x: f32,
    pub particle_force_y: f32,
}

/// Accumulate particle-life forces, best predation target, and style-specific
/// neighbour signals in one pass over the per-tick SoA cache.
pub(super) fn accumulate_neighbors(
    genes: &Genes,
    size: &Size,
    pos: &Position,
    self_clade_id: u32,
    nearby_entities: &[NeighborId],
    cache: &NeighborCache,
    particle_matrix: &[[f32; 6]; 6],
) -> NeighborAccumulators {
    let mut acc = NeighborAccumulators::default();
    let mut best_preference = 0.0;
    let interaction_radius = genes.sense_radius();
    let separation_dist = genes.behavior.movement_style.separation_distance;
    let self_sector = ((genes.appearance.hue * 6.0).floor() as usize).min(5);

    for &id in nearby_entities {
        let idx = id as usize;
        let (Some(&nx), Some(&ny), Some(n_genes), Some(&n_energy), Some(&n_radius)) = (
            cache.pos_x.get(idx),
            cache.pos_y.get(idx),
            cache.genes.get(idx),
            cache.energy_current.get(idx),
            cache.size_radius.get(idx),
        ) else {
            continue;
        };

        let dx = nx - pos.x;
        let dy = ny - pos.y;
        let distance_sq = dx * dx + dy * dy;

        if distance_sq > 0.001 && distance_sq < interaction_radius * interaction_radius {
            let distance = distance_sq.sqrt();

            // 1. Particle-life physics: coherent attraction/repulsion via the
            // shared matrix, indexed by both creatures' hue sectors.
            let other_sector = ((n_genes.appearance.hue * 6.0).floor() as usize).min(5);
            let force = particle_matrix[self_sector][other_sector];
            let strength = (1.0 - distance / interaction_radius) * force;
            acc.particle_force_x += (dx / distance) * strength;
            acc.particle_force_y += (dy / distance) * strength;

            // 2. Predatory pursuit + prey evasion (sparing own clade when kin-preferring).
            let n_size = Size { radius: n_radius };
            let same_clade = cache.clade_id.get(idx).copied() == Some(self_clade_id);
            let spare_kin = same_clade && genes.behavior.gene_preference_strength > 0.45;
            if n_energy > 0.0 && !spare_kin && genes.can_eat(n_genes, &n_size, size) {
                let preference = genes.get_predation_preference(n_genes)
                    * (1.15 - 0.35 * (distance / interaction_radius));
                if preference > best_preference {
                    acc.target_x = nx;
                    acc.target_y = ny;
                    best_preference = preference;
                    acc.found_target = true;
                }
            } else if n_energy > 0.0 && n_genes.can_eat(genes, size, &n_size) {
                let danger_radius = (interaction_radius * 0.55).min(52.0);
                if distance < danger_radius {
                    let urgency = (1.0 - distance / danger_radius).powi(2);
                    acc.flee_x -= (dx / distance) * urgency;
                    acc.flee_y -= (dy / distance) * urgency;
                }
            }

            // 3. Movement Styles (flocking with kin / solitary avoidance)
            accumulate_style_signal(
                &mut acc,
                genes,
                cache,
                idx,
                nx,
                ny,
                n_genes,
                same_clade,
                dx,
                dy,
                distance,
                interaction_radius,
                separation_dist,
            );
        }
    }

    acc
}

#[allow(clippy::too_many_arguments)]
fn accumulate_style_signal(
    acc: &mut NeighborAccumulators,
    genes: &Genes,
    cache: &NeighborCache,
    idx: usize,
    nx: f32,
    ny: f32,
    n_genes: &Genes,
    same_clade: bool,
    dx: f32,
    dy: f32,
    distance: f32,
    interaction_radius: f32,
    separation_dist: f32,
) {
    // Allow any social creature (or explicit Flocking style) to school with kin.
    let is_social = matches!(genes.behavior.movement_style.style, MovementType::Flocking)
        || genes.behavior.social_tendency > 0.62;
    if is_social {
        let gene_similarity = genes.calculate_gene_similarity(n_genes);
        if same_clade || gene_similarity < 0.42 {
            let (Some(&vx), Some(&vy)) = (cache.vel_x.get(idx), cache.vel_y.get(idx)) else {
                return;
            };
            acc.flock_center_x += nx;
            acc.flock_center_y += ny;
            acc.flock_velocity_x += vx;
            acc.flock_velocity_y += vy;

            if distance < separation_dist {
                let sep_force = (separation_dist - distance) / distance;
                acc.separation_x -= dx * sep_force;
                acc.separation_y -= dy * sep_force;
            }
            acc.flock_count += 1;
        }
    } else if matches!(genes.behavior.movement_style.style, MovementType::Solitary) {
        let avoid_force = interaction_radius / (distance + 1.0);
        acc.avoidance_x -= dx * avoid_force;
        acc.avoidance_y -= dy * avoid_force;
    }
}
