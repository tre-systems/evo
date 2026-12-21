use super::*;
use crate::components::Position;
use crate::config::SimulationConfig;
use crate::genes::Genes;
use crate::simulation::{FastRng, Simulation};
use rand::SeedableRng;

#[test]
fn test_reproduction_system_check_reproduction() {
    let system = ReproductionSystem;
    let mut rng = FastRng::seed_from_u64(11);
    let mut genes = Genes::new_random(&mut rng);
    genes.reproduction.rate = 0.2;
    let config = SimulationConfig::default();

    let births = (0..500)
        .filter(|_| system.check_reproduction(90.0, 100.0, &genes, 0.1, &config, &mut rng))
        .count();
    assert!(
        births > 0 && births < 500,
        "expected probabilistic reproduction above threshold, got {births}/500"
    );
}

#[test]
fn test_reproduction_system_create_offspring() {
    let system = ReproductionSystem;
    let mut rng = FastRng::seed_from_u64(12);
    let parent_genes = Genes::new_random(&mut rng);
    let parent_energy_max = 100.0;
    let parent_pos = Position { x: 0.0, y: 0.0 };
    let config = SimulationConfig::default();

    let (pos, energy, size, _genes, color, velocity, _movement_style, _life) = system
        .create_offspring(
            &parent_genes,
            parent_energy_max,
            &parent_pos,
            &config,
            &mut rng,
        );

    let distance = ((pos.x - parent_pos.x).powi(2) + (pos.y - parent_pos.y).powi(2)).sqrt();
    assert!(distance <= config.reproduction.child_spawn_radius);
    assert!(energy.current > 0.0 && energy.current <= energy.max);
    assert!(size.radius > 0.0 && size.radius <= config.physics.max_entity_radius);
    assert!((0.0..=1.0).contains(&color.r));
    assert!((0.0..=1.0).contains(&color.g));
    assert!((0.0..=1.0).contains(&color.b));
    assert!(velocity.x.abs() <= config.physics.max_velocity);
    assert!(velocity.y.abs() <= config.physics.max_velocity);
}

#[test]
fn test_reproduction_system_check_death() {
    let system = ReproductionSystem;
    let config = SimulationConfig::default();
    let mut rng = FastRng::seed_from_u64(13);

    let deaths = (0..1000)
        .filter(|_| system.check_death(0.9, 0.9, &config, &mut rng))
        .count();
    assert!(
        deaths > 0 && deaths < 1000,
        "expected probabilistic mortality at high crowding pressure, got {deaths}/1000"
    );
}

#[test]
fn test_death_floor_blocks_extinction() {
    let system = ReproductionSystem;
    let config = SimulationConfig::default();
    let mut rng = FastRng::seed_from_u64(14);
    let below = config.reproduction.death_floor_density * 0.5;
    for _ in 0..10_000 {
        assert!(
            !system.check_death(1.0, below, &config, &mut rng),
            "density-death must be gated off below the safety floor"
        );
    }
    let deaths = (0..10_000)
        .filter(|_| system.check_death(1.0, 1.0, &config, &mut rng))
        .count();
    assert!(deaths > 0, "density-death should fire above the floor");
}

#[test]
fn test_reproduction_system_low_energy() {
    let system = ReproductionSystem;
    let mut rng = FastRng::seed_from_u64(15);
    let genes = Genes::new_random(&mut rng);
    let config = SimulationConfig::default();

    assert!(!system.check_reproduction(10.0, 100.0, &genes, 0.1, &config, &mut rng));
}

#[test]
fn test_reproduction_system_drift() {
    let mut config = SimulationConfig::default();
    config.physics.interaction_radius_offset = 0.0;

    let mut simulation = Simulation::new_with_config(100.0, config);
    let start_entities = simulation.get_entities();
    let start_n = start_entities.len() as f32;
    let start_x = start_entities.iter().map(|e| e.x).sum::<f32>() / start_n;
    let start_y = start_entities.iter().map(|e| e.y).sum::<f32>() / start_n;

    for _ in 0..100 {
        simulation.update();
    }

    let end_entities = simulation.get_entities();
    assert!(!end_entities.is_empty(), "population should remain alive");
    let end_n = end_entities.len() as f32;
    let end_x = end_entities.iter().map(|e| e.x).sum::<f32>() / end_n;
    let end_y = end_entities.iter().map(|e| e.y).sum::<f32>() / end_n;

    let drift_x = (end_x - start_x).abs();
    let drift_y = (end_y - start_y).abs();
    assert!(
        drift_x < 15.0 && drift_y < 15.0,
        "reproduction system drifted off-centre: ({drift_x:.1}, {drift_y:.1})"
    );
}
