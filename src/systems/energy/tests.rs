use super::*;
use crate::components::Size;
use crate::config::SimulationConfig;
use crate::genes::Genes;
use rand::rng;

#[test]
fn test_energy_system_update_energy() {
    let system = EnergySystem;
    let mut new_energy = 50.0;
    let size = Size { radius: 10.0 };
    let mut rng = rng();
    let genes = Genes::new_random(&mut rng);
    let config = SimulationConfig::default();

    system.update_energy(&mut new_energy, &size, &genes, &config, 0.5);

    // Energy should have changed due to loss and gain
    assert_ne!(new_energy, 50.0);
}

#[test]
fn test_energy_system_calculate_new_size() {
    let system = EnergySystem;
    let energy = 80.0;
    let mut rng = rng();
    let genes = Genes::new_random(&mut rng);
    let config = SimulationConfig::default();

    let new_size = system.calculate_new_size(energy, &genes, &config);

    // Size should be positive and reasonable
    assert!(new_size > 0.0);
    assert!(new_size <= config.physics.max_entity_radius);
}

#[test]
fn test_energy_system_energy_bounds() {
    let system = EnergySystem;
    let mut new_energy = 0.0; // Start with no energy
    let size = Size { radius: 10.0 };
    let mut rng = rng();
    let genes = Genes::new_random(&mut rng);
    let config = SimulationConfig::default();

    system.update_energy(&mut new_energy, &size, &genes, &config, 0.5);

    // Energy can go below 0 due to energy loss, but should be finite
    assert!(new_energy.is_finite());
}

proptest::proptest! {
    #[test]
    fn prop_derive_radius_always_clamped_and_finite(
        energy in -1_000.0f32..10_000.0f32,
        size_factor in 0.1f32..3.5f32,
        min_radius in 0.5f32..5.0f32,
        span in 0.5f32..25.0f32,
    ) {
        let max_radius = min_radius + span;
        let r = crate::systems::derive_radius(energy, size_factor, min_radius, max_radius);
        proptest::prop_assert!(r.is_finite());
        proptest::prop_assert!(r >= min_radius && r <= max_radius);
    }

    #[test]
    fn prop_energy_update_remains_finite(
        start_energy in -100.0f32..500.0f32,
        radius in 1.0f32..20.0f32,
        density in 0.0f32..2.0f32,
        gene_seed in proptest::prelude::any::<u64>(),
    ) {
        use crate::simulation::FastRng;
        use rand::SeedableRng;

        let system = EnergySystem;
        let mut rng = FastRng::seed_from_u64(gene_seed);
        let genes = Genes::new_random(&mut rng);
        let config = SimulationConfig::default();
        let mut energy = start_energy;

        system.update_energy(&mut energy, &Size { radius }, &genes, &config, density);
        proptest::prop_assert!(energy.is_finite());
    }
}
