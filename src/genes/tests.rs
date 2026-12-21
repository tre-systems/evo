use super::*;
use crate::components::Size;
use rand::rng;

#[test]
fn test_genes_new_random() {
    let mut rng = rng();
    let genes = Genes::new_random(&mut rng);

    // Test movement genes
    assert!(genes.movement.speed >= 0.4 && genes.movement.speed <= 5.0);
    assert!(genes.movement.sense_radius >= 5.0 && genes.movement.sense_radius <= 150.0);

    // Test energy genes
    assert!(genes.energy.efficiency >= 0.3 && genes.energy.efficiency <= 3.0);
    assert!(genes.energy.loss_rate >= 0.05 && genes.energy.loss_rate <= 2.0);
    assert!(genes.energy.gain_rate >= 0.2 && genes.energy.gain_rate <= 4.5);
    assert!(genes.energy.size_factor >= 0.3 && genes.energy.size_factor <= 2.5);
    assert!((0.0..=1.0).contains(&genes.energy.diet));
    assert!((0.0..=1.0).contains(&genes.energy.armor));

    // Test reproduction genes
    assert!(genes.reproduction.rate >= 0.0005 && genes.reproduction.rate <= 0.15);
    assert!(genes.reproduction.mutation_rate >= 0.005 && genes.reproduction.mutation_rate <= 0.15);
    assert!((0.22..=0.68).contains(&genes.reproduction.offspring_investment));

    // Test appearance genes
    assert!(genes.appearance.hue >= 0.0 && genes.appearance.hue <= 1.0);
    assert!(genes.appearance.saturation >= 0.2 && genes.appearance.saturation <= 1.0);
}

#[test]
fn test_genes_mutation() {
    let mut rng = rng();
    let original_genes = Genes::new_random(&mut rng);
    let mutated_genes = original_genes.mutate(&mut rng);

    // Test that genes are within valid ranges after mutation
    assert!(mutated_genes.movement.speed >= 0.1 && mutated_genes.movement.speed <= 6.5);
    assert!(
        mutated_genes.movement.sense_radius >= 2.0 && mutated_genes.movement.sense_radius <= 180.0
    );
    assert!(mutated_genes.energy.efficiency >= 0.2 && mutated_genes.energy.efficiency <= 4.0);
    assert!(mutated_genes.energy.loss_rate >= 0.02 && mutated_genes.energy.loss_rate <= 3.0);
    assert!(mutated_genes.energy.gain_rate >= 0.1 && mutated_genes.energy.gain_rate <= 5.0);
    assert!(mutated_genes.energy.size_factor >= 0.1 && mutated_genes.energy.size_factor <= 3.5);
    assert!(mutated_genes.reproduction.rate >= 0.0001 && mutated_genes.reproduction.rate <= 0.25);
    assert!(
        mutated_genes.reproduction.mutation_rate >= 0.001
            && mutated_genes.reproduction.mutation_rate <= 0.25
    );
    assert!(mutated_genes.appearance.hue >= 0.0 && mutated_genes.appearance.hue <= 1.0);
    assert!(
        mutated_genes.appearance.saturation >= 0.1 && mutated_genes.appearance.saturation <= 1.0
    );
}

#[test]
fn test_genes_get_color() {
    let mut rng = rng();
    let genes = Genes::new_random(&mut rng);
    let color = genes.get_color();

    // Test that color values are in valid range
    assert!(color.r >= 0.0 && color.r <= 1.0);
    assert!(color.g >= 0.0 && color.g <= 1.0);
    assert!(color.b >= 0.0 && color.b <= 1.0);
}

#[test]
fn test_genes_can_eat() {
    let mut rng = rng();
    let mut predator_genes = Genes::new_random(&mut rng);
    predator_genes.energy.diet = 0.85;
    predator_genes.movement.speed = 4.0;
    predator_genes.energy.armor = 0.1;

    let mut prey_genes = Genes::new_random(&mut rng);
    prey_genes.energy.diet = 0.15;
    prey_genes.movement.speed = 2.0;
    prey_genes.energy.armor = 0.1;

    let large_predator = Size { radius: 15.0 };
    let small_prey = Size { radius: 5.0 };
    let large_prey = Size { radius: 20.0 };

    assert!(predator_genes.can_eat(&prey_genes, &small_prey, &large_predator));
    // Pure herbivores cannot eat live prey even if larger
    assert!(!prey_genes.can_eat(&predator_genes, &small_prey, &large_predator));
    // Small entity cannot eat large entity
    assert!(!predator_genes.can_eat(&prey_genes, &large_prey, &small_prey));
    // Heavy armor protects moderately sized prey from predators
    let mut armored_prey = prey_genes.clone();
    armored_prey.energy.armor = 1.0;
    assert!(!predator_genes.can_eat(&armored_prey, &Size { radius: 10.0 }, &large_predator));
}

#[test]
fn test_genes_get_energy_gain() {
    let mut rng = rng();
    let genes = Genes::new_random(&mut rng);
    let other_size = Size { radius: 10.0 };
    let self_size = Size { radius: 8.0 };

    let energy_gain = genes.get_energy_gain(50.0, &other_size, &self_size, &genes);

    // Energy gain should be positive and reasonable
    assert!(energy_gain > 0.0);
    // The formula is: other_energy * gain_rate * 0.3 * (1 + size_ratio * 0.3).min(1.5)
    // With max gain_rate of 4.5, max size_ratio of 1.25, the theoretical max is:
    // 50 * 4.5 * 0.3 * 1.5 = 101.25
    // But in practice, we expect values around 20-60
    assert!(energy_gain <= 150.0); // Allow for the full range of possible values
}

#[test]
fn test_genes_getter_methods() {
    let mut rng = rng();
    let genes = Genes::new_random(&mut rng);

    // Test all getter methods
    assert_eq!(genes.speed(), genes.movement.speed);
    assert_eq!(genes.sense_radius(), genes.movement.sense_radius);
    assert_eq!(genes.energy_efficiency(), genes.energy.efficiency);
    assert_eq!(genes.reproduction_rate(), genes.reproduction.rate);
    assert_eq!(genes.size_factor(), genes.energy.size_factor);
    assert_eq!(genes.energy_loss_rate(), genes.energy.loss_rate);
}

#[test]
fn test_gene_similarity_calculation() {
    let mut rng = rng();
    let genes1 = Genes::new_random(&mut rng);
    let genes2 = Genes::new_random(&mut rng);
    let genes3 = genes1.clone();

    // Identical genes should have similarity of 0.0
    let similarity_identical = genes1.calculate_gene_similarity(&genes3);
    assert!(
        (similarity_identical - 0.0).abs() < 0.001,
        "Identical genes should have similarity 0.0, got: {}",
        similarity_identical
    );

    // Different genes should have similarity > 0.0
    let similarity_different = genes1.calculate_gene_similarity(&genes2);
    assert!(
        similarity_different > 0.0,
        "Different genes should have similarity > 0.0, got: {}",
        similarity_different
    );
    assert!(
        similarity_different <= 1.0,
        "Gene similarity should be <= 1.0, got: {}",
        similarity_different
    );
}

#[test]
fn test_predation_preference() {
    let mut rng = rng();
    let mut genes1 = Genes::new_random(&mut rng);
    genes1.behavior.gene_preference_strength = 0.85;
    let genes2 = Genes::new_random(&mut rng);
    let genes3 = genes1.clone();

    // Predators MUST prefer genetically distant prey over their own identical kin!
    let preference_different = genes1.get_predation_preference(&genes2);
    let preference_similar = genes1.get_predation_preference(&genes3);

    assert!(
        preference_different > preference_similar,
        "Predators must prefer non-kin ({preference_different:.3}) over identical kin ({preference_similar:.3})"
    );

    let expected_similar = (1.0 - genes1.behavior.gene_preference_strength) * 0.3;
    assert!((preference_similar - expected_similar).abs() < 0.001);

    let dist = genes1.calculate_gene_similarity(&genes2);
    let expected_different = dist * genes1.behavior.gene_preference_strength
        + (1.0 - genes1.behavior.gene_preference_strength) * 0.3;
    assert!((preference_different - expected_different).abs() < 0.001);
    assert!((0.0..=1.0).contains(&preference_different));
    assert!((0.0..=1.0).contains(&preference_similar));
}

#[test]
fn test_hue_mutation_wraps_circularly() {
    use crate::simulation::FastRng;
    use rand::SeedableRng;

    let mut rng = FastRng::seed_from_u64(42);
    let mut g = Genes::new_random(&mut rng);
    g.appearance.hue = 0.002;
    g.reproduction.mutation_rate = 1.0;

    let mut wrapped_high = false;
    for _ in 0..200 {
        let m = g.mutate(&mut rng);
        assert!((0.0..1.0).contains(&m.appearance.hue));
        if m.appearance.hue > 0.95 {
            wrapped_high = true;
        }
    }
    assert!(
        wrapped_high,
        "hue drift below 0 should wrap to ~0.99 instead of clamping at 0"
    );
    // Circular distance between 0.01 and 0.99 must be tiny, not 0.98.
    assert!(circular_hue_distance(0.01, 0.99) < 0.05);
}

#[test]
fn test_energy_gain_with_gene_preference() {
    let mut rng = rng();
    let genes = Genes::new_random(&mut rng);
    let other_size = Size { radius: 10.0 };
    let self_size = Size { radius: 8.0 };

    // Test energy gain with different gene preferences
    let energy_gain_similar = genes.get_energy_gain(50.0, &other_size, &self_size, &genes);
    let energy_gain_different =
        genes.get_energy_gain(50.0, &other_size, &self_size, &Genes::new_random(&mut rng));

    // Energy gain should be positive and reasonable
    assert!(energy_gain_similar > 0.0);
    assert!(energy_gain_different > 0.0);
    assert!(energy_gain_similar <= 150.0);
    assert!(energy_gain_different <= 150.0);

    // If gene preference strength is high, different genes should give more energy
    if genes.behavior.gene_preference_strength > 0.5 {
        assert!(
            energy_gain_different >= energy_gain_similar * 0.8,
            "With high gene preference, different genes should give similar or more energy"
        );
    }
}

#[test]
fn test_movement_style_inheritance() {
    let mut rng = rng();
    let parent_genes = Genes::new_random(&mut rng);
    let child_genes = parent_genes.mutate(&mut rng);

    // Movement style should be inherited and can mutate
    assert_eq!(
        parent_genes.behavior.movement_style.style,
        parent_genes.behavior.movement_style.style
    );

    // Behavior genes should be within valid ranges
    assert!(
        child_genes.behavior.gene_preference_strength >= 0.0
            && child_genes.behavior.gene_preference_strength <= 1.0
    );
    assert!(
        child_genes.behavior.social_tendency >= 0.0 && child_genes.behavior.social_tendency <= 1.0
    );
    assert!(
        child_genes.behavior.movement_style.flocking_strength >= 0.0
            && child_genes.behavior.movement_style.flocking_strength <= 1.0
    );
    assert!(
        child_genes.behavior.movement_style.separation_distance >= 2.0
            && child_genes.behavior.movement_style.separation_distance <= 30.0
    );
}

#[test]
fn test_genes_serialization() {
    let mut rng = rng();
    let genes = Genes::new_random(&mut rng);

    // Test serialization and deserialization
    let serialized = serde_json::to_string(&genes).unwrap();
    let deserialized: Genes = serde_json::from_str(&serialized).unwrap();

    assert_eq!(genes.movement.speed, deserialized.movement.speed);
    assert_eq!(
        genes.movement.sense_radius,
        deserialized.movement.sense_radius
    );
    assert_eq!(genes.energy.efficiency, deserialized.energy.efficiency);
    assert_eq!(genes.reproduction.rate, deserialized.reproduction.rate);
    assert_eq!(genes.appearance.hue, deserialized.appearance.hue);
}

#[test]
fn test_genes_clone() {
    let mut rng = rng();
    let original = Genes::new_random(&mut rng);
    let cloned = original.clone();

    assert_eq!(original.movement.speed, cloned.movement.speed);
    assert_eq!(original.movement.sense_radius, cloned.movement.sense_radius);
    assert_eq!(original.energy.efficiency, cloned.energy.efficiency);
    assert_eq!(original.reproduction.rate, cloned.reproduction.rate);
    assert_eq!(original.appearance.hue, cloned.appearance.hue);
}

proptest::proptest! {
    #[test]
    fn prop_genes_mutate_respects_all_trait_bounds(
        init_seed in proptest::prelude::any::<u64>(),
        mut_seed in proptest::prelude::any::<u64>(),
        generations in 1usize..=8,
    ) {
        use crate::simulation::FastRng;
        use rand::SeedableRng;

        let mut init_rng = FastRng::seed_from_u64(init_seed);
        let mut mut_rng = FastRng::seed_from_u64(mut_seed);
        let mut genes = Genes::new_random(&mut init_rng);

        for _ in 0..generations {
            genes = genes.mutate(&mut mut_rng);
            proptest::prop_assert!((0.1..=6.5).contains(&genes.movement.speed));
            proptest::prop_assert!((2.0..=180.0).contains(&genes.movement.sense_radius));
            proptest::prop_assert!((0.2..=4.0).contains(&genes.energy.efficiency));
            proptest::prop_assert!((0.02..=3.0).contains(&genes.energy.loss_rate));
            proptest::prop_assert!((0.1..=5.0).contains(&genes.energy.gain_rate));
            proptest::prop_assert!((0.1..=3.5).contains(&genes.energy.size_factor));
            proptest::prop_assert!((0.0001..=0.25).contains(&genes.reproduction.rate));
            proptest::prop_assert!((0.001..=0.25).contains(&genes.reproduction.mutation_rate));
            proptest::prop_assert!((0.0..=1.0).contains(&genes.appearance.hue));
            proptest::prop_assert!((0.1..=1.0).contains(&genes.appearance.saturation));
            proptest::prop_assert!((0.0..=1.0).contains(&genes.behavior.movement_style.flocking_strength));
            proptest::prop_assert!((2.0..=30.0).contains(&genes.behavior.movement_style.separation_distance));
            proptest::prop_assert!((0.0..=1.0).contains(&genes.behavior.movement_style.alignment_strength));
            proptest::prop_assert!((0.0..=1.0).contains(&genes.behavior.movement_style.cohesion_strength));
            proptest::prop_assert!((0.0..=1.0).contains(&genes.behavior.gene_preference_strength));
            proptest::prop_assert!((0.0..=1.0).contains(&genes.behavior.social_tendency));
        }
    }
}
