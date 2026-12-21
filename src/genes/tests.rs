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
            0.1,
            0.0,
            0.8,
            0.1,
            -0.15,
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
fn test_brain_snapshot_emits_recurrent_edges() {
    let mut rng = FastRng::seed_from_u64(77);
    let mut g = BrainGenome::primitive_random(&mut rng);
    g.w_hh[2][1] = 1.15;
    let s = BrainState::default();
    let snap = s.snapshot(&g);
    assert!(
        snap.synapses.iter().any(|&(fl, fi, tl, ti, w)| fl == 1
            && fi == 1
            && tl == 1
            && ti == 2
            && w > 1.0),
        "BrainState::snapshot must emit strong w_hh recurrent edges"
    );
}

#[test]
fn test_posterior_chain_angle_wraps_without_flipping() {
    let plan = BodyPlan {
        core_radius: 6.0,
        modules: vec![
            CellModule {
                parent: 0,
                angle: PI - 0.05,
                radius: 4.0,
                cell_type: CellType::Flagellum,
                mirror: false,
                phase: 0.0,
            },
            CellModule {
                parent: 1,
                angle: PI - 0.05,
                radius: 3.5,
                cell_type: CellType::Flagellum,
                mirror: false,
                phase: 0.0,
            },
        ],
    };
    let body = plan.express();
    assert_eq!(body.cells.len(), 3);
    assert!(
        body.cells[2].lx < body.cells[1].lx,
        "posterior chain must extend backward rather than flipping forward through ±PI"
    );
}

#[test]
fn test_lineage_rgb_converts_srgb_to_linear() {
    let mut rng = FastRng::seed_from_u64(11);
    let g = Genome::primitive_founder(0.5, false, &mut rng);
    let srgb = g.lineage_srgb();
    let lin = g.lineage_linear_rgb();
    assert_eq!(lin, g.lineage_rgb());
    for i in 0..3 {
        assert!(lin[i].is_finite() && (0.0..=1.0).contains(&lin[i]));
        assert!(lin[i] <= srgb[i] + 1e-6);
    }
    assert!((srgb_to_linear(0.5) - 0.214_041_14).abs() < 1e-4);
}

#[test]
fn test_circular_hue_distance_wraps_cleanly() {
    assert!(Genome::circular_hue_distance(0.01, 0.99) < 0.05);
    assert!(Genome::circular_hue_distance(0.0, 0.5) > 0.95);
}

#[test]
fn test_coevolutionary_trait_bounds_distance_and_serde_defaults() {
    let mut rng = FastRng::seed_from_u64(4242);
    let g0 = Genome::primitive_founder(0.35, false, &mut rng);
    assert!((0.02..=0.10).contains(&g0.toxin));
    assert!((0.02..=0.10).contains(&g0.toxin_resist));
    assert!((0.02..=0.10).contains(&g0.camouflage));

    let mut cur = g0.clone();
    for _ in 0..80 {
        let (next, _) = cur.mutate(&mut rng, 1.5);
        assert!(next.toxin.is_finite() && (0.0..=1.0).contains(&next.toxin));
        assert!(next.toxin_resist.is_finite() && (0.0..=1.0).contains(&next.toxin_resist));
        assert!(next.camouflage.is_finite() && (0.0..=1.0).contains(&next.camouflage));
        cur = next;
    }

    let mut g_diff = g0.clone();
    g_diff.toxin = 1.0;
    g_diff.camouflage = 1.0;
    g_diff.toxin_resist = 1.0;
    assert!(g0.evolutionary_distance(&g_diff) > 0.12);

    let mut val = serde_json::to_value(&g0).unwrap();
    let obj = val.as_object_mut().unwrap();
    obj.remove("toxin");
    obj.remove("toxin_resist");
    obj.remove("camouflage");
    let decoded: Genome = serde_json::from_value(val).unwrap();
    assert_eq!(decoded.toxin, 0.0);
    assert_eq!(decoded.toxin_resist, 0.0);
    assert_eq!(decoded.camouflage, 0.0);
}

mod prop_invariants {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn repeated_mutations_preserve_structural_invariants(
            seed in any::<u64>(),
            steps in 1usize..40,
            scale in 0.25f32..3.5,
            pure_soup in any::<bool>(),
        ) {
            let mut rng = FastRng::seed_from_u64(seed);
            let mut g = Genome::primitive_founder(0.42, pure_soup, &mut rng);
            for _ in 0..steps {
                let (next, _) = g.mutate(&mut rng, scale);
                for (idx, m) in next.body.modules.iter().enumerate() {
                    prop_assert!((m.parent as usize) <= idx, "invalid parent slot {} at module {}", m.parent, idx);
                    prop_assert!(m.radius.is_finite() && m.radius > 0.0);
                    prop_assert!(m.angle.is_finite() && m.angle >= 0.0 && m.angle <= PI);
                }
                let body = next.body.express();
                prop_assert!(!body.cells.is_empty());
                prop_assert!(body.cells.len() <= MAX_EXPRESSED_CELLS);
                prop_assert!(body.total_mass.is_finite() && body.total_mass > 0.0);
                prop_assert!(body.inertia.is_finite() && body.inertia > 0.0);
                prop_assert!(body.repro_cost.is_finite() && body.repro_cost > 0.0);
                prop_assert!(body.max_energy.is_finite() && body.max_energy > 0.0);
                for &(p, c) in &body.bonds {
                    prop_assert!((p as usize) < body.cells.len());
                    prop_assert!((c as usize) < body.cells.len());
                }
                for cell in &body.cells {
                    prop_assert!(cell.lx.is_finite() && cell.ly.is_finite());
                    prop_assert!(cell.local_angle.is_finite());
                    prop_assert!(cell.exposure.is_finite() && cell.exposure > 0.0 && cell.exposure <= 1.0);
                }
                g = next;
            }
        }
    }
}
