use super::*;
use crate::components::{Position, Size};
use crate::config::SimulationConfig;
use crate::genes::Genes;
use crate::simulation::{FastRng, Simulation};
use crate::systems::NeighborCache;
use rand::SeedableRng;

type EntityTuple = (f32, f32, f32, f32, f32, f32, f32, f32, f32, f32, f32, f32);

fn centroid(entities: &[EntityTuple]) -> (f32, f32) {
    let n = entities.len().max(1) as f32;
    let (sx, sy) = entities
        .iter()
        .fold((0.0f32, 0.0f32), |(ax, ay), e| (ax + e.2, ay + e.3));
    (sx / n, sy / n)
}

#[test]
fn test_interaction_system_handle_interactions() {
    let system = InteractionSystem;
    let mut new_energy = 50.0;
    let new_pos = Position { x: 0.0, y: 0.0 };
    let size = Size { radius: 10.0 };
    let mut rng = FastRng::seed_from_u64(7);
    let genes = Genes::new_random(&mut rng);
    let nearby_entities = vec![];
    let cache = NeighborCache::new();
    let config = SimulationConfig::default();

    let eaten = system.handle_interactions(InteractionParams {
        new_energy: &mut new_energy,
        new_pos: &new_pos,
        size: &size,
        genes: &genes,
        nearby_entities: &nearby_entities,
        cache: &cache,
        config: &config,
    });

    assert_eq!(new_energy, 50.0);
    assert!(eaten.is_none());
}

#[test]
fn test_interaction_system_drift() {
    let mut config = SimulationConfig::default();
    config.reproduction.reproduction_energy_threshold = 2.0; // disable reproduction
    config.reproduction.min_reproduction_chance = 0.0;

    let mut simulation = Simulation::new_with_config(100.0, config);
    let start = centroid(&simulation.get_entities());

    for _ in 0..100 {
        simulation.update();
    }

    let end_entities = simulation.get_entities();
    assert!(!end_entities.is_empty(), "population should survive");
    let end = centroid(&end_entities);
    let drift_x = (end.0 - start.0).abs();
    let drift_y = (end.1 - start.1).abs();
    assert!(
        drift_x < 15.0 && drift_y < 15.0,
        "interaction system drifted off-centre: ({drift_x:.1}, {drift_y:.1})"
    );
}

#[test]
fn test_interaction_processing_order() {
    let mut config = SimulationConfig::default();
    config.physics.interaction_radius_offset = 25.0;

    let mut simulation = Simulation::new_with_config(100.0, config);
    let mut samples: Vec<(f32, f32)> = Vec::new();

    for step in 0..50 {
        simulation.update();
        if step % 10 == 0 {
            for e in simulation.get_entities() {
                samples.push((e.2, e.3));
            }
        }
    }

    assert!(!samples.is_empty(), "expected surviving entities");
    let n = samples.len() as f32;
    let avg_x = samples.iter().map(|p| p.0).sum::<f32>() / n;
    let avg_y = samples.iter().map(|p| p.1).sum::<f32>() / n;
    assert!(
        avg_x.abs() < 15.0 && avg_y.abs() < 15.0,
        "average position biased: ({avg_x:.1}, {avg_y:.1})"
    );

    let mut quadrants = [0i32; 4];
    for &(x, y) in &samples {
        let idx = match (x >= 0.0, y >= 0.0) {
            (false, true) => 0,
            (true, true) => 1,
            (false, false) => 2,
            (true, false) => 3,
        };
        quadrants[idx] += 1;
    }
    let expected = n / 4.0;
    for (i, &count) in quadrants.iter().enumerate() {
        let bias = (count as f32 - expected).abs() / n;
        assert!(
            bias < 0.2,
            "quadrant {i} bias too large: {:.1}% (counts={quadrants:?})",
            bias * 100.0
        );
    }
}

#[test]
fn test_interaction_order_bias() {
    let mut config = SimulationConfig::default();
    config.physics.interaction_radius_offset = 30.0;

    let mut simulation = Simulation::new_with_config(100.0, config);
    let start = centroid(&simulation.get_entities());

    for _ in 0..20 {
        simulation.update();
    }

    let survivors = simulation.get_entities();
    assert!(!survivors.is_empty(), "survivors should remain");
    let end = centroid(&survivors);
    let drift_x = (end.0 - start.0).abs();
    let drift_y = (end.1 - start.1).abs();
    assert!(
        drift_x < 15.0 && drift_y < 15.0,
        "survivor centroid drifted under heavy predation: ({drift_x:.1}, {drift_y:.1})"
    );
}
