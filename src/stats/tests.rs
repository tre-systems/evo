use super::*;
use crate::components::{Energy, Position, Size};
use crate::genes::Genes;
use crate::simulation::FastRng;
use hecs::World;
use rand::SeedableRng;

fn create_test_world() -> World {
    let mut world = World::new();
    let mut rng = FastRng::seed_from_u64(42);

    for i in 0..10 {
        let genes = Genes::new_random(&mut rng);
        world.spawn((
            Position {
                x: i as f32 * 10.0,
                y: i as f32 * 10.0,
            },
            Energy {
                current: 50.0 + i as f32,
                max: 100.0,
            },
            Size {
                radius: 5.0 + i as f32 * 0.5,
            },
            genes,
        ));
    }

    world
}

#[test]
fn test_simulation_stats_creation() {
    let world = create_test_world();
    let stats = SimulationStats::from_world(&world, 1000.0, 1.0);

    assert_eq!(stats.total_entities, 10);
    assert!((stats.population_density - 0.01).abs() < 1e-6);
}

#[test]
fn test_average_metrics_calculation() {
    let world = create_test_world();
    let stats = SimulationStats::from_world(&world, 1000.0, 1.0);
    let metrics = &stats.average_metrics;

    assert!((metrics.average_energy - 54.5).abs() < 1e-4);
    assert!(metrics.average_speed > 0.0 && metrics.average_speed <= 5.0);
    assert!(metrics.average_size > 0.0 && metrics.average_size <= 20.0);
    assert!(metrics.average_reproduction_rate > 0.0);
    assert!(metrics.average_sense_radius > 0.0);
    assert!(metrics.average_energy_efficiency > 0.0);
}

#[test]
fn test_world_center_drift_calculation() {
    let world = create_test_world();
    let stats = SimulationStats::from_world(&world, 1000.0, 1.0);

    assert!((stats.world_center_drift.0 - 45.0).abs() < 1e-4);
    assert!((stats.world_center_drift.1 - 45.0).abs() < 1e-4);
}

#[test]
fn test_format_detailed() {
    let world = create_test_world();
    let stats = SimulationStats::from_world(&world, 1000.0, 1.0);
    let detailed = stats.format_detailed(42);

    assert!(detailed.contains("Step 42:"));
    assert!(detailed.contains("Total=10"));
    assert!(detailed.contains("AvgEnergy"));
    assert!(detailed.contains("AvgSpeed"));
    assert!(detailed.contains("AvgSense"));
}

#[test]
fn test_simulation_stats_clone() {
    let world = create_test_world();
    let stats = SimulationStats::from_world(&world, 1000.0, 1.0);
    let cloned = stats.clone();

    assert_eq!(stats.total_entities, cloned.total_entities);
    assert_eq!(stats.population_density, cloned.population_density);
    assert_eq!(stats.world_center_drift, cloned.world_center_drift);
    assert_eq!(
        stats.average_metrics.average_energy,
        cloned.average_metrics.average_energy
    );
}

#[test]
fn test_empty_world_stats() {
    let world = World::new();
    let stats = SimulationStats::from_world(&world, 1000.0, 1.0);

    assert_eq!(stats.total_entities, 0);
    assert_eq!(stats.population_density, 0.0);
    assert_eq!(stats.world_center_drift, (0.0, 0.0));
    assert_eq!(stats.average_metrics.average_energy, 0.0);
}
