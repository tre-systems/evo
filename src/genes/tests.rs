use super::*;
use crate::brain::BrainState;
use crate::simulation::FastRng;
use rand::SeedableRng;

#[test]
fn test_primitive_protocell_starts_simple() {
    let mut rng = FastRng::seed_from_u64(42);
    let soup = BodyPlan::primitive_protocell(true, &mut rng).express();
    assert_eq!(
        soup.cells.len(),
        2,
        "pure soup founder must start as 2 cells"
    );
    assert_eq!(soup.eye_count, 0);
    assert_eq!(soup.jaw_count, 0);
    assert_eq!(soup.armor_count, 0);

    let reef = BodyPlan::primitive_protocell(false, &mut rng).express();
    assert_eq!(
        reef.cells.len(),
        3,
        "tidal pool founder must start as 3 cells"
    );
    assert_eq!(reef.flagellum_count, 1);
    assert_eq!(reef.photo_count, 1);
}

#[test]
fn test_bilateral_mirror_expression_is_symmetric() {
    let plan = BodyPlan {
        core_radius: 6.0,
        modules: vec![
            CellModule {
                parent: 0,
                angle: 1.9,
                radius: 4.0,
                cell_type: CellType::Flagellum,
                mirror: true,
                phase: 0.0,
            },
            CellModule {
                parent: 0,
                angle: 0.65,
                radius: 3.5,
                cell_type: CellType::Eye,
                mirror: true,
                phase: 0.0,
            },
        ],
    };
    let body = plan.express();
    assert_eq!(body.cells.len(), 5, "core + 2 paired fins + 2 paired eyes");
    assert_eq!(body.flagellum_count, 2);
    assert_eq!(body.eye_count, 2);
    assert_eq!(body.bonds.len(), 4);
    assert!(
        body.sense_range > 180.0,
        "paired eyes must extend visual sense range"
    );

    // Left/right pairs must sit symmetrically across y = 0.
    assert!((body.cells[1].ly + body.cells[2].ly).abs() < 1e-3);
    assert!((body.cells[1].lx - body.cells[2].lx).abs() < 1e-3);
    assert!((body.cells[3].ly + body.cells[4].ly).abs() < 1e-3);
}

#[test]
fn test_structural_mutation_evolves_diverse_bodies_and_respects_bounds() {
    let mut rng = FastRng::seed_from_u64(12345);
    let mut g = Genome::primitive_founder(0.5, false, &mut rng);
    let mut saw_growth = false;
    let mut saw_new_organ = false;

    for _ in 0..80 {
        let (child, _) = g.mutate(&mut rng, 1.5);
        let body = child.body.express();
        assert!(!body.cells.is_empty() && body.cells.len() <= MAX_EXPRESSED_CELLS);
        assert!(body.total_mass.is_finite() && body.total_mass > 0.0);
        assert!(body.inertia.is_finite() && body.inertia > 0.0);
        assert!((0.0..1.0).contains(&child.hue));
        if body.cells.len() >= 5 {
            saw_growth = true;
        }
        if body.eye_count > 0 || body.jaw_count > 0 || body.armor_count > 0 {
            saw_new_organ = true;
        }
        g = child;
    }

    assert!(
        saw_growth,
        "repeated Evo-Devo mutations should grow multi-cell bodies"
    );
    assert!(
        saw_new_organ,
        "mutations should differentiate new functional organs"
    );
}

#[test]
fn test_brain_step_is_deterministic_and_bounded() {
    let mut rng = FastRng::seed_from_u64(77);
    let g = BrainGenome::primitive_random(&mut rng);
    let mut s1 = BrainState::new_with_phase(0.4);
    let mut s2 = BrainState::new_with_phase(0.4);

    for step in 0..30 {
        let senses = [
            (step as f32 * 0.1).sin(),
            0.5,
            -0.3,
            0.2,
            0.0,
            0.8,
            0.1,
            0.0,
        ];
        let o1 = s1.step(&g, senses);
        let o2 = s2.step(&g, senses);
        assert_eq!(o1, o2, "CTRNN must be bit-exact deterministic");
        assert!((0.0..=1.0).contains(&o1[0]));
        assert!((-1.0..=1.0).contains(&o1[1]));
        assert!((0.0..=1.0).contains(&o1[2]));
    }
}

#[test]
fn test_circular_hue_distance_wraps_cleanly() {
    assert!(Genome::circular_hue_distance(0.01, 0.99) < 0.05);
    assert!(Genome::circular_hue_distance(0.0, 0.5) > 0.95);
}
