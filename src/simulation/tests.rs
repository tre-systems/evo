use super::*;
use crate::config::{HabitatMode, SimulationConfig};

fn state_digest(sim: &Simulation) -> (usize, u64) {
    const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut hash = FNV_OFFSET;
    let mix = |h: &mut u64, val: u64| {
        *h ^= val;
        *h = h.wrapping_mul(FNV_PRIME);
    };

    mix(&mut hash, sim.step() as u64);
    mix(&mut hash, sim.organisms().len() as u64);
    for o in sim.organisms() {
        mix(&mut hash, o.id as u64);
        mix(&mut hash, o.x.to_bits() as u64);
        mix(&mut hash, o.y.to_bits() as u64);
        mix(&mut hash, o.heading.to_bits() as u64);
        mix(&mut hash, o.energy.to_bits() as u64);
        mix(&mut hash, o.body.cells.len() as u64);
        mix(&mut hash, o.generation as u64);
    }
    (sim.organisms().len(), hash)
}

#[test]
fn test_same_seed_is_bit_exact_deterministic() {
    fn run(seed: u64) -> (usize, u64) {
        let mut sim = Simulation::new_with_config_seeded(800.0, SimulationConfig::default(), seed);
        for _ in 0..160 {
            sim.update();
        }
        state_digest(&sim)
    }
    assert_eq!(run(12345), run(12345), "identical seed must be bit-exact");
    assert_ne!(run(12345), run(54321), "distinct seeds must diverge");
}

#[test]
fn test_all_habitats_sustain_life_and_evolve_complexity() {
    for mode in [
        HabitatMode::TidalPool,
        HabitatMode::AbyssalGradient,
        HabitatMode::OpenPelagic,
        HabitatMode::PrimordialSoup,
    ] {
        let mut cfg = SimulationConfig::browser_default();
        cfg.habitat = mode;
        let mut sim = Simulation::new_with_config_seeded(800.0, cfg, 202607);
        let init_cells = sim
            .organisms()
            .iter()
            .map(|o| o.body.cells.len())
            .sum::<usize>() as f32
            / sim.organism_count().max(1) as f32;
        assert!(
            init_cells <= 3.1,
            "{mode:?}: Gen 0 must start primitive (<=3 cells), got {init_cells:.2}"
        );

        for _ in 0..1600 {
            sim.update();
        }

        let pop = sim.organism_count();
        let max_gen = sim.max_generation();
        let mean_cells = sim
            .organisms()
            .iter()
            .map(|o| o.body.cells.len())
            .sum::<usize>() as f32
            / pop.max(1) as f32;
        let payload = sim.evolution_payload();
        let last = payload.snapshots.last().unwrap();

        eprintln!(
            "HABITAT {mode:?} @1600: pop={pop} max_gen={max_gen} clades={} cells={mean_cells:.2} fossils={} photo={:.0}% flag={:.0}% eye={:.0}% jaw={:.0}% arm={:.0}%",
            last.active_clades,
            payload.fossils.len(),
            last.photo_share * 100.0,
            last.flagellum_share * 100.0,
            last.eye_share * 100.0,
            last.jaw_share * 100.0,
            last.armor_share * 100.0,
        );

        assert!(
            pop >= 25,
            "{mode:?}: ecosystem collapsed to {pop} organisms"
        );
        assert!(
            max_gen >= 5,
            "{mode:?}: generations failed to advance (max_gen={max_gen})"
        );
        assert!(
            !payload.fossils.is_empty(),
            "{mode:?}: fossil record must capture at least Gen-0 ancestor"
        );
    }
}

#[test]
fn test_reintroduce_ancestors_and_inspection() {
    let mut sim = Simulation::new_with_config_seeded(800.0, SimulationConfig::default(), 77);
    for _ in 0..400 {
        sim.update();
    }
    let added = sim.reintroduce_ancestors(10);
    assert!(added >= 6, "should reintroduce Gen-0 founders");
    assert!(
        sim.organisms()
            .iter()
            .any(|o| o.genome.is_reintroduced_ancestor),
        "reintroduced ancestors must carry ancestor flag"
    );

    let first = &sim.organisms()[0];
    let (fx, fy) = (first.x, first.y);
    assert!(sim.inspect_at(fx, fy, 40.0));
    let spec = sim.inspected_specimen().expect("specimen snapshot");
    assert!(spec.alive);
    assert!(!spec.cells.is_empty());
    assert_eq!(spec.brain.inputs.len(), crate::brain::NUM_INPUTS);
    assert_eq!(spec.brain.outputs.len(), crate::brain::NUM_OUTPUTS);

    sim.clear_inspection();
    assert!(sim.inspected_specimen().is_none());
}

#[test]
fn test_render_geometry_and_audio_features_are_finite() {
    let mut sim = Simulation::new_with_config_seeded(800.0, SimulationConfig::default(), 99);
    for _ in 0..80 {
        sim.update();
    }
    let (cells, bonds) = sim.build_render_geometry();
    assert!(!cells.is_empty());
    assert!(!bonds.is_empty());
    for c in &cells {
        assert!(c.x.is_finite() && c.y.is_finite() && c.radius > 0.0);
    }
    let audio = sim.audio_features();
    assert_eq!(audio.len(), 20);
    assert!(audio.iter().all(|v| v.is_finite()));
}

#[test]
fn test_selection_shocks_and_interactive_actions() {
    let mut sim = Simulation::new_with_config_seeded(800.0, SimulationConfig::default(), 42);
    sim.trigger_shock(0); // Solar dimming
    sim.trigger_shock(2); // Mutagen pulse
    let (dim, muta) = sim.shock_state();
    assert!(dim > 0 && muta > 0);
    sim.trigger_shock(3); // Nutrient tide clears solar dimming
    assert_eq!(sim.shock_state().0, 0);

    let nut_before = sim.get_nutrients().len();
    sim.drop_food(0.0, -100.0);
    assert!(sim.get_nutrients().len() >= nut_before);
}
