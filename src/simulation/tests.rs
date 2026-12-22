use super::clades::EvolutionSnapshot;
use super::deaths::DeathCause;
use super::kinship::Ancestry;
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
            "HABITAT {mode:?} @1600: pop={pop} max_gen={max_gen} clades={} cells={mean_cells:.2} fossils={} photo={:.0}% flag={:.0}% eye={:.0}% jaw={:.0}% arm={:.0}% H'={:.2} ext={} hunt={:.2}",
            last.active_clades,
            payload.fossils.len(),
            last.photo_share * 100.0,
            last.flagellum_share * 100.0,
            last.eye_share * 100.0,
            last.jaw_share * 100.0,
            last.armor_share * 100.0,
            payload.shannon_diversity,
            payload.extinction_count,
            payload.mean_hunting_score,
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
    // Strict max_population enforcement: when full, reintroduce/bloom add 0.
    while sim.organism_count() < sim.config().max_population {
        let added = sim.reintroduce_ancestors(10);
        if added == 0 {
            break;
        }
    }
    let full_cap = sim.config().max_population;
    assert!(sim.organism_count() <= full_cap);
    assert_eq!(sim.reintroduce_ancestors(10), 0);
    sim.bloom_at(0.0, 0.0, 8);
    assert_eq!(sim.organism_count(), full_cap);

    // After making room, reintroducing ancestors adds Gen-0 founders without off-cadence history push.
    sim.cull(0.30);
    let hist_before = sim.clades.history_len();
    let added = sim.reintroduce_ancestors(10);
    assert!(
        added >= 1,
        "should reintroduce Gen-0 founders when room exists"
    );
    assert_eq!(
        sim.clades.history_len(),
        hist_before,
        "reintroduce_ancestors must not push off-cadence telemetry snapshots"
    );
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
        assert!((0.0..=1.0).contains(&c.age_frac));
        assert!((0.0..1.0).contains(&c.org_seed));
        assert!((-1.0..=1.0).contains(&c.squash));
    }

    let mut cell_buf = Vec::new();
    let mut bond_buf = Vec::new();
    let mut rock_buf = Vec::new();
    let mut nut_buf = Vec::new();
    let mut eff_buf = Vec::new();
    sim.write_render_geometry_into(&mut cell_buf, &mut bond_buf);
    sim.write_rocks_into(&mut rock_buf);
    sim.write_nutrients_into(&mut nut_buf);
    sim.write_effects_into(&mut eff_buf);
    assert_eq!(cell_buf.len(), cells.len() * FLOATS_PER_CELL);
    assert_eq!(bond_buf.len(), bonds.len() * FLOATS_PER_BOND);
    assert_eq!(rock_buf.len(), sim.get_rocks().len() * FLOATS_PER_ROCK);
    assert_eq!(
        nut_buf.len(),
        sim.get_nutrients().len() * FLOATS_PER_NUTRIENT
    );
    assert_eq!(eff_buf.len(), sim.get_effects().len() * FLOATS_PER_EFFECT);

    let audio = sim.audio_features();
    assert_eq!(audio.len(), AUDIO_FEATURE_COUNT);
    assert!(audio.iter().all(|v| v.is_finite()));
    assert!((0.0..=1.0).contains(&audio[23])); // avg_depth
    assert!((0.0..=1.0).contains(&audio[24])); // solar_level
    assert!((0.0..=1.0).contains(&audio[25])); // mutagen_level

    // Calling audio_features again immediately without stepping resets pan & event counters.
    let audio_idle = sim.audio_features();
    assert_eq!(audio_idle[18], 0.0);
    assert_eq!(audio_idle[9], 0.0);
    assert_eq!(audio_idle[20], 0.0);
    assert_eq!(audio_idle[21], 0.0);
    assert_eq!(audio_idle[22], 0.0);
}

#[test]
fn test_selection_shocks_and_interactive_actions() {
    let mut sim = Simulation::new_with_config_seeded(800.0, SimulationConfig::default(), 42);
    sim.trigger_shock(0); // Solar dimming
    sim.trigger_shock(2); // Mutagen pulse
    let (dim, muta) = sim.shock_state();
    assert!(dim > 0 && muta > 0);
    let audio = sim.audio_features();
    assert!(audio[25] > 0.9, "mutagen_level should reflect active pulse");
    sim.trigger_shock(3); // Nutrient tide clears solar dimming
    assert_eq!(sim.shock_state().0, 0);

    let nut_before = sim.get_nutrients().len();
    sim.drop_food(0.0, -100.0);
    assert!(sim.get_nutrients().len() >= nut_before);
}

#[test]
fn test_input_validation_and_nan_safety() {
    let cfg = SimulationConfig {
        max_population: 99999,
        initial_organisms: 5000,
        rescue_floor: 4000,
        sunlight: f32::NAN,
        nutrients: f32::INFINITY,
        mutation_scale: f32::NEG_INFINITY,
        metabolism: f32::NAN,
        predation: -3.0,
        current_strength: f32::NAN,
        habitat: HabitatMode::TidalPool,
    };
    let mut sim = Simulation::new_with_config_seeded(f32::NAN, cfg, 123);
    assert!(sim.world_size().is_finite() && sim.world_size() >= 200.0);
    assert!(sim.organism_count() <= 1000);
    for _ in 0..10 {
        sim.update();
    }
    assert!(sim
        .organisms()
        .iter()
        .all(|o| o.x.is_finite() && o.y.is_finite() && o.energy.is_finite()));
}

#[test]
fn test_interactive_scenario_determinism_and_same_tick_nonce() {
    fn run() -> (usize, u64, f32) {
        let mut sim = Simulation::new_with_config_seeded(800.0, SimulationConfig::default(), 777);
        for _ in 0..40 {
            sim.update();
        }
        sim.drop_food(-50.0, -50.0);
        sim.drop_food(-50.0, -50.0);
        sim.cull(0.25);
        sim.bloom_at(80.0, -40.0, 5);
        sim.reintroduce_ancestors(4);
        sim.trigger_shock(0);
        for _ in 0..80 {
            sim.update();
        }
        let (n, h) = state_digest(&sim);
        let hue = sim.clades.take_recent_speciation_hue().unwrap_or(-1.0);
        (n, h, hue)
    }
    assert_eq!(
        run(),
        run(),
        "interactive scenario must be bit-exact deterministic"
    );

    // Verify two identical same-tick food drops produce distinct particle coordinates via action_nonce.
    let mut s = Simulation::new_with_config_seeded(800.0, SimulationConfig::default(), 888);
    let n0 = s.habitat.nutrients.len();
    s.drop_food(0.0, 0.0);
    let n1 = s.habitat.nutrients.len();
    s.drop_food(0.0, 0.0);
    let n2 = s.habitat.nutrients.len();
    if n1 > n0 && n2 > n1 {
        let p1 = s.habitat.nutrients[n0];
        let p2 = s.habitat.nutrients[n1];
        assert!(
            (p1.x - p2.x).abs() > 1e-4 || (p1.y - p2.y).abs() > 1e-4,
            "action_nonce must diversify same-tick actions"
        );
    }
}

#[test]
fn test_coincident_overlap_separation_and_containment() {
    let cfg = SimulationConfig {
        initial_organisms: 2,
        rescue_floor: 0,
        ..SimulationConfig::default()
    };
    let mut sim = Simulation::new_with_config_seeded(800.0, cfg, 321);
    let rock = sim.habitat.rocks[0];
    // Force exact coincident overlap right on top of a basalt rock center.
    for o in &mut sim.organisms {
        o.x = rock.x;
        o.y = rock.y;
        o.vx = 0.0;
        o.vy = 0.0;
        o.update_world_cells();
    }
    let mut rng = FastRng::seed_from_u64(1);
    sim.resolve_collisions_and_predation(400.0, 386.0, &mut rng);

    let a = &sim.organisms[0];
    let b = &sim.organisms[1];
    let dist = ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt();
    assert!(
        dist.is_finite() && dist > 1e-2,
        "coincident organisms must separate cleanly (dist={dist})"
    );
    for o in &sim.organisms {
        assert!(o.x.is_finite() && o.y.is_finite());
        assert!(o.x.abs() <= 400.0 && o.y.abs() <= 400.0);
        let dr = ((o.x - rock.x).powi(2) + (o.y - rock.y).powi(2)).sqrt();
        assert!(
            dr >= rock.radius - 1.0,
            "organism must be pushed out of basalt rock (dr={dr}, r={})",
            rock.radius
        );
    }
}

#[test]
fn test_ray_occlusion_by_rock() {
    let mut rng = FastRng::seed_from_u64(42);
    let habitat = crate::habitat::Habitat::new(800.0, HabitatMode::AbyssalGradient, &mut rng);
    let r = habitat.rocks[2]; // central barrier rock
    assert!(habitat.line_occluded_by_rock(r.x - 120.0, r.y, r.x + 120.0, r.y));
    assert!(!habitat.line_occluded_by_rock(
        r.x - 120.0,
        r.y + r.radius + 30.0,
        r.x - 40.0,
        r.y + r.radius + 30.0
    ));
}

#[test]
fn test_strict_mitosis_energy_conservation() {
    let cfg = SimulationConfig {
        initial_organisms: 1,
        max_population: 10,
        rescue_floor: 0,
        ..SimulationConfig::default()
    };
    let mut sim = Simulation::new_with_config_seeded(800.0, cfg, 42);
    let org = &mut sim.organisms[0];
    org.repro_cooldown = 0;
    org.energy = org.body.max_energy;
    let before = org.energy;
    let mut rng = FastRng::seed_from_u64(99);
    sim.run_reproduction(400.0, 386.0, &mut rng);
    assert_eq!(sim.organisms.len(), 2, "parent at full energy must divide");
    let parent_after = sim.organisms[0].energy;
    let child_energy = sim.organisms[1].energy;
    let child_build = sim.organisms[1].body.repro_cost;
    let sum = parent_after + child_energy + child_build;
    assert!(
        (sum - before).abs() < 1e-3,
        "mitosis must strictly conserve energy: {parent_after} + {child_energy} + {child_build} = {sum} != {before}"
    );
}

#[test]
fn test_sustained_grapple_dismemberment_and_debris() {
    use crate::genes::{CellModule, CellType, Genome};
    let cfg = SimulationConfig {
        initial_organisms: 2,
        max_population: 8,
        rescue_floor: 0,
        predation: 1.0,
        ..SimulationConfig::default()
    };
    let mut sim = Simulation::new_with_config_seeded(800.0, cfg, 909);

    // Build a jawed predator (hue 0.0) and a 3-cell photosynthetic prey (hue 0.52).
    let mut pred_g = Genome::primitive_founder(0.0, false, &mut FastRng::seed_from_u64(11));
    pred_g.body.modules.push(CellModule {
        parent: 0,
        angle: 0.0,
        radius: 6.0,
        cell_type: CellType::Jaw,
        mirror: false,
        phase: 0.0,
    });
    let mut prey_g = Genome::primitive_founder(0.52, false, &mut FastRng::seed_from_u64(22));
    prey_g.body.modules.push(CellModule {
        parent: 0,
        angle: 0.0,
        radius: 5.5,
        cell_type: CellType::Photo,
        mirror: false,
        phase: 0.0,
    });

    sim.organisms[0] = Organism::spawn(1, 1, 0, 1, 0.0, 0.0, 0.0, 0.9, pred_g, 0.0, 30);
    sim.organisms[1] = Organism::spawn(2, 2, 0, 1, 16.0, 0.0, 0.0, 0.95, prey_g, 0.0, 30);
    assert!(sim.organisms[1].body.cells.len() >= 2);

    // Step collisions & predation manually so no ambient drift pulls them apart first.
    let mut rng = FastRng::seed_from_u64(42);
    sim.resolve_collisions_and_predation(400.0, 386.0, &mut rng);

    assert!(
        sim.organisms[1].energy > 0.0,
        "prey must survive the first chomp rather than blinking out on touch"
    );
    assert!(
        sim.organisms[0].grapple.is_some(),
        "predator jaw must latch a grapple onto the prey cell"
    );
    assert!(
        sim.organisms[1].cell_hp.iter().any(|&hp| hp < 1.0),
        "first chomp must visibly crack the struck prey cell"
    );

    // Run repeated chewing ticks until the prey is dismembered and shattered into debris.
    let mut saw_debris = false;
    let mut killed = false;
    for _ in 0..80 {
        for o in &mut sim.organisms {
            for cd in &mut o.jaw_cooldowns {
                *cd = cd.saturating_sub(1);
            }
            o.vx *= 0.6;
            o.vy *= 0.6;
            o.snapshot_prev_world_cells();
            o.x += o.vx;
            o.y += o.vy;
            o.update_world_cells();
        }
        sim.resolve_collisions_and_predation(400.0, 386.0, &mut rng);
        if !sim.debris.is_empty() {
            saw_debris = true;
        }
        if sim.organisms[0].kills > 0 || sim.organisms[1].energy <= 0.0 {
            killed = true;
            break;
        }
    }
    assert!(
        saw_debris,
        "sustained chewing must rip off tumbling debris cells"
    );
    assert!(killed, "repeated chewing must eventually finish the prey");

    // Verify export emits detached debris with extra.w in (1.0, 2.0].
    let mut cell_buf = Vec::new();
    let mut bond_buf = Vec::new();
    sim.write_render_geometry_into(&mut cell_buf, &mut bond_buf);
    let has_debris_flag = cell_buf
        .chunks_exact(crate::simulation::FLOATS_PER_CELL)
        .any(|c| c[19] > 1.0 && c[19] <= 2.0);
    assert!(
        has_debris_flag,
        "exported RenderCell buffer must encode tumbling debris in extra.w"
    );
}

#[test]
#[ignore]
fn test_after_soak_metrics() {
    use rand::seq::SliceRandom;

    fn shuffle_brain(b: &mut crate::brain::BrainGenome, rng: &mut FastRng) {
        let mut flat = Vec::new();
        for row in &b.w_ih {
            flat.extend_from_slice(row);
        }
        flat.shuffle(rng);
        let mut k = 0;
        for row in &mut b.w_ih {
            for w in row {
                *w = flat[k];
                k += 1;
            }
        }
        flat.clear();
        for row in &b.w_hh {
            flat.extend_from_slice(row);
        }
        flat.shuffle(rng);
        k = 0;
        for row in &mut b.w_hh {
            for w in row {
                *w = flat[k];
                k += 1;
            }
        }
        flat.clear();
        for row in &b.w_ho {
            flat.extend_from_slice(row);
        }
        flat.shuffle(rng);
        k = 0;
        for row in &mut b.w_ho {
            for w in row {
                *w = flat[k];
                k += 1;
            }
        }
        flat.clear();
        for row in &b.w_io {
            flat.extend_from_slice(row);
        }
        flat.shuffle(rng);
        k = 0;
        for row in &mut b.w_io {
            for w in row {
                *w = flat[k];
                k += 1;
            }
        }
    }

    fn zero_whh(b: &mut crate::brain::BrainGenome) {
        for row in &mut b.w_hh {
            for w in row {
                *w = 0.0;
            }
        }
    }

    for mode in [HabitatMode::TidalPool, HabitatMode::AbyssalGradient] {
        let mut cfg = SimulationConfig::browser_default();
        cfg.habitat = mode;
        let mut sim = Simulation::new_with_config_seeded(800.0, cfg, 202607);
        let mut first_seen = std::collections::HashMap::<u32, u32>::new();
        let mut last_seen = std::collections::HashMap::<u32, u32>::new();
        let mut md_bites = 0u64;
        let mut cross_bites = 0u64;

        for t in 1..=2000 {
            sim.update();
            let orgs = sim.organisms();
            for o in orgs {
                first_seen.entry(o.clade_id).or_insert(t);
                last_seen.insert(o.clade_id, t);
            }
            for i in 0..orgs.len() {
                for j in (i + 1)..orgs.len() {
                    if orgs[i].clade_id == orgs[j].clade_id {
                        continue;
                    }
                    let is_md = orgs[i].parent_clade == orgs[j].clade_id
                        || orgs[j].parent_clade == orgs[i].clade_id;
                    let broad = orgs[i].body.bounding_radius + orgs[j].body.bounding_radius + 2.0;
                    let dx = orgs[j].x - orgs[i].x;
                    let dy = orgs[j].y - orgs[i].y;
                    if dx * dx + dy * dy > broad * broad {
                        continue;
                    }
                    for (a, &(ax, ay, ar, _)) in orgs[i].world_cells.iter().enumerate() {
                        let ta = orgs[i].body.cells[a].cell_type;
                        for (b, &(bx, by, br, _)) in orgs[j].world_cells.iter().enumerate() {
                            let tb = orgs[j].body.cells[b].cell_type;
                            if ta != crate::genes::CellType::Jaw
                                && tb != crate::genes::CellType::Jaw
                            {
                                continue;
                            }
                            let d2 = (bx - ax).powi(2) + (by - ay).powi(2);
                            let min_d = ar + br;
                            if d2 < min_d * min_d && d2 > 1e-4 {
                                if ta == crate::genes::CellType::Jaw {
                                    cross_bites += 1;
                                    if is_md {
                                        md_bites += 1;
                                    }
                                }
                                if tb == crate::genes::CellType::Jaw {
                                    cross_bites += 1;
                                    if is_md {
                                        md_bites += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        let mut lifespans: Vec<u32> = first_seen
            .iter()
            .map(|(cid, &fs)| last_seen[cid].saturating_sub(fs))
            .collect();
        lifespans.sort_unstable();
        let median_life = if lifespans.is_empty() {
            0
        } else {
            lifespans[lifespans.len() / 2]
        };
        let mean_cells = sim
            .organisms()
            .iter()
            .map(|o| o.body.cells.len() as f32)
            .sum::<f32>()
            / sim.organism_count().max(1) as f32;
        let payload = sim.evolution_payload();
        let roles: Vec<&str> = payload.fossils.iter().map(|f| f.role.as_str()).collect();
        println!(
            "AFTER {mode:?} @2000: pop={} max_gen={} mean_cells={mean_cells:.2} clades_len={} clades_created={} median_clade_span={median_life} pred_share={:.2} hunt={:.2} pred_hunt={:.2} cross_bites={cross_bites} md_bites={md_bites} fossils={roles:?}",
            sim.organism_count(),
            sim.max_generation(),
            sim.clades.clades_len(),
            sim.clades.total_clades_created(),
            payload.predator_share,
            payload.mean_hunting_score,
            payload.mean_predator_hunting_score,
        );

        if mode == HabitatMode::AbyssalGradient {
            for (label, cond_right) in [("left(x<0)", false), ("right(x>0)", true)] {
                let group: Vec<&Organism> = sim
                    .organisms()
                    .iter()
                    .filter(|o| if cond_right { o.x > 0.0 } else { o.x < 0.0 })
                    .collect();
                let n = group.len().max(1) as f32;
                let (mut p, mut f, mut e, mut j, mut a, mut sr) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
                for o in &group {
                    p += o.body.photo_count as f32;
                    f += o.body.flagellum_count as f32;
                    e += o.body.eye_count as f32;
                    j += o.body.jaw_count as f32;
                    a += o.body.armor_count as f32;
                    sr += o.body.sense_range;
                }
                let tot = (p + f + e + j + a).max(1.0);
                println!(
                    "  {label}: n={} sense_range={:.1} photo={:.1}% flag={:.1}% eye={:.1}% jaw={:.1}% armor={:.1}%",
                    group.len(),
                    sr / n,
                    p / tot * 100.0,
                    f / tot * 100.0,
                    e / tot * 100.0,
                    j / tot * 100.0,
                    a / tot * 100.0
                );
            }
        }

        if mode == HabitatMode::TidalPool {
            let cohort: Vec<Organism> = sim
                .organisms()
                .iter()
                .filter(|o| o.generation >= 20)
                .cloned()
                .collect();
            let src_cohort = if cohort.len() >= 10 {
                cohort
            } else {
                sim.organisms().to_vec()
            };
            let min_gen = src_cohort.iter().map(|o| o.generation).min().unwrap_or(0);
            let max_gen = src_cohort.iter().map(|o| o.generation).max().unwrap_or(0);
            println!(
                "  CTRNN ablation cohort: n={} gen={}..{}",
                src_cohort.len(),
                min_gen,
                max_gen
            );
            for variant in ["intact", "shuffled", "whh_zero"] {
                let mut clone = Simulation::new_with_config_seeded(
                    800.0,
                    SimulationConfig {
                        rescue_floor: 0,
                        ..SimulationConfig::default()
                    },
                    999,
                );
                clone.organisms.clear();
                let mut srng = FastRng::seed_from_u64(555);
                for mut o in src_cohort.clone() {
                    o.repro_cooldown = 99999;
                    if variant == "shuffled" {
                        shuffle_brain(&mut o.genome.brain, &mut srng);
                    } else if variant == "whh_zero" {
                        zero_whh(&mut o.genome.brain);
                    }
                    clone.organisms.push(o);
                }
                let start_e: f32 = clone.organisms.iter().map(|o| o.energy).sum();
                let start_n = clone.organisms.len();
                let mut nut_taken = 0i64;
                for _ in 0..400 {
                    let nb = clone.habitat.nutrients.len();
                    for o in &mut clone.organisms {
                        o.repro_cooldown = 99999;
                    }
                    clone.update();
                    let na = clone.habitat.nutrients.len();
                    if nb > na {
                        nut_taken += (nb - na) as i64;
                    }
                }
                let surv = clone.organisms.len();
                let mean_e =
                    clone.organisms.iter().map(|o| o.energy).sum::<f32>() / surv.max(1) as f32;
                let total_e = clone.organisms.iter().map(|o| o.energy).sum::<f32>();
                println!(
                    "  [{variant}] surv={surv}/{start_n} mean_e={mean_e:.2} total_e_delta={:.1} nut_net_drop={nut_taken}",
                    total_e - start_e
                );
            }
        }
    }

    let mut mrng = FastRng::seed_from_u64(12345);
    let mut sum_cells = 0.0f32;
    for _ in 0..200 {
        let mut g = Genome::primitive_founder(0.5, false, &mut mrng);
        for _ in 0..30 {
            let (next, _) = g.mutate(&mut mrng, 1.0);
            g = next;
        }
        sum_cells += g.body.express().cells.len() as f32;
    }
    println!(
        "AFTER neutral mutation drift (30 gens, 200 trials): mean_cells={:.2}",
        sum_cells / 200.0
    );
}

#[test]
#[ignore]
fn test_long_soak_20000_ticks() {
    let mut sim =
        Simulation::new_with_config_seeded(800.0, SimulationConfig::browser_default(), 202607);
    for t in 1..=20_000 {
        sim.update();
        if t % 2_000 == 0 {
            assert!(sim.organism_count() >= 15, "collapsed at tick {t}");
            assert!(
                sim.clades.clades_len() <= sim.config().max_population + 16,
                "clades leaked at tick {t}: {}",
                sim.clades.clades_len()
            );
            assert!(sim.effects.len() <= EFFECT_CAP);
            assert!(sim.habitat.nutrients.len() <= 380);
            assert!(sim.clades.history_len() <= 160);
            for o in sim.organisms() {
                assert!(o.x.is_finite() && o.y.is_finite() && o.energy.is_finite());
                assert!(o.heading.is_finite() && o.squash.is_finite());
            }
        }
    }
    let payload = sim.evolution_payload();
    println!(
        "SOAK @20000: pop={} max_gen={} clades_len={} clades_created={} ext={} H'={:.2} hunt={:.2} effects={} nutrients={} history={}",
        sim.organism_count(),
        sim.max_generation(),
        sim.clades.clades_len(),
        sim.clades.total_clades_created(),
        payload.extinction_count,
        payload.shannon_diversity,
        payload.mean_hunting_score,
        sim.effects.len(),
        sim.habitat.nutrients.len(),
        sim.clades.history_len(),
    );
}

#[test]
fn test_plume_bounds_nan_guards_rock_mask_and_stability() {
    let mut rng = FastRng::seed_from_u64(42);
    let mut habitat = crate::habitat::Habitat::new(800.0, HabitatMode::AbyssalGradient, &mut rng);

    // Non-finite and negative deposits must be safely ignored.
    habitat.deposit_food_plume(f32::NAN, 0.0, 2.0);
    habitat.deposit_food_plume(0.0, 0.0, f32::NAN);
    habitat.deposit_food_plume(0.0, 0.0, -5.0);
    habitat.deposit_alarm_plume(0.0, f32::INFINITY, 2.0);
    habitat.deposit_alarm_plume(0.0, 0.0, -1.0);

    // Depositing inside a rock obstacle must remain masked at zero.
    let rock = habitat.rocks[2];
    habitat.deposit_food_plume(rock.x, rock.y, 3.0);
    let (_, _, rock_val) = habitat.sample_food_plume(rock.x, rock.y);
    assert_eq!(rock_val, 0.0, "rock center must not accumulate food plume");

    // Deposit near open water + boundary, verify finite bounded bilinear gradient & non-conflated alarm plume.
    habitat.deposit_food_plume(-380.0, 0.0, 2.5);
    habitat.spawn_carrion(-150.0, -80.0, 40.0, &mut rng);
    let (_, _, alarm_from_carrion) = habitat.sample_alarm_plume(-150.0, -80.0);
    assert_eq!(
        alarm_from_carrion, 0.0,
        "carrion must not deposit into alarm_plume"
    );
    habitat.deposit_alarm_plume(-150.0, -80.0, 1.5);
    let (_, _, alarm_val) = habitat.sample_alarm_plume(-150.0, -80.0);
    assert!(alarm_val > 0.5);

    // Run 80 habitat updates and verify zero NaNs / bounds violations.
    for t in 0..80 {
        habitat.update(t as f32 * 0.01, 1.0, 1.0, 0.75, 1.0, &mut rng);
    }
    for iy in 0..crate::habitat::PLUME_N {
        for ix in 0..crate::habitat::PLUME_N {
            let x = ((ix as f32 + 0.5) / crate::habitat::PLUME_N as f32 - 0.5) * 800.0;
            let y = ((iy as f32 + 0.5) / crate::habitat::PLUME_N as f32 - 0.5) * 800.0;
            let (fgx, fgy, fv) = habitat.sample_food_plume(x, y);
            let (agx, agy, av) = habitat.sample_alarm_plume(x, y);
            assert!(fgx.is_finite() && fgy.is_finite() && fv.is_finite());
            assert!(agx.is_finite() && agy.is_finite() && av.is_finite());
            assert!((0.0..=4.0).contains(&fv) && (0.0..=4.0).contains(&av));
        }
    }
    let (ng, ngy, nv) = habitat.sample_food_plume(f32::NAN, f32::INFINITY);
    assert_eq!((ng, ngy, nv), (0.0, 0.0, 0.0));
}

#[test]
fn test_wall_avoidance_s5_sign_all_four_walls() {
    use std::f32::consts::PI;
    let mut rng = FastRng::seed_from_u64(17);
    let habitat = crate::habitat::Habitat::new(800.0, HabitatMode::OpenPelagic, &mut rng);
    let cfg = SimulationConfig::default();
    let base_g = Genome::primitive_founder(0.5, false, &mut rng);

    // (x, y, heading, expected_sign_of_s5_obs_lr)
    // Convention: s5_obs_lr > 0 means obstacle on right, < 0 means obstacle on left.
    let cases = [
        (360.0f32, 0.0f32, 0.30f32, -1.0f32), // right wall, heading down-right => wall on left
        (-360.0, 0.0, PI - 0.30, 1.0),        // left wall, heading down-left => wall on right
        (0.0, 360.0, PI * 0.5 - 0.30, 1.0),   // bottom wall, heading down-right => wall on right
        (0.0, -360.0, -PI * 0.5 + 0.30, -1.0), // top wall, heading up-right => wall on left
    ];
    for (x, y, h, expected_sign) in cases {
        let org = Organism::spawn(1, 1, 0, 0, x, y, h, 0.8, base_g.clone(), 0.0, 30);
        let eval = evaluate_organism(&org, &[], &habitat, &cfg, 0.0, 1.0, 0.2);
        let s5 = eval.next_brain.inputs[5];
        assert!(
            s5 * expected_sign > 0.2,
            "wall cue wrong sign at ({x}, {y}) h={h:.2}: got s5={s5:.3}, expected sign {expected_sign}"
        );
    }
}

#[test]
fn test_effect_fresh_tick_and_dead_endpoint_removal() {
    let mut sim = Simulation::new_with_config_seeded(800.0, SimulationConfig::default(), 55);
    let a_id = sim.organisms[0].id;
    let b_id = sim.organisms[1].id;

    // Tracked siphon (kind=6.0) and mitotic tether (kind=4.0), plus untracked burst (kind=0.0).
    sim.add_effect_tracked(0.0, 0.0, 10.0, 10.0, 12, 6.0, 0.2, a_id, 0, b_id, 0);
    sim.add_effect_tracked(0.0, 0.0, 10.0, 10.0, 12, 4.0, 0.4, a_id, 0, b_id, 0);
    sim.add_effect(5.0, 5.0, 15.0, 0.0, 12, 0.0, 0.6);

    // First update_effects tick keeps fresh effects at age 0.
    sim.update_effects();
    assert_eq!(sim.effects.len(), 3);
    assert!(sim.effects.iter().all(|e| e.age == 0));

    // Next tick increments age normally while both endpoints live.
    sim.update_effects();
    assert!(sim.effects.iter().all(|e| e.age == 1));

    // Kill endpoint `b_id`: both tracked links must be removed immediately, untracked remains.
    sim.organisms.swap_remove(1);
    sim.update_effects();
    assert_eq!(
        sim.effects.len(),
        1,
        "tracked siphon & tether must vanish once an endpoint dies"
    );
    assert_eq!(sim.effects[0].kind, 0.0);
}

#[test]
fn test_bloom_on_rock_creates_no_ghost_clade() {
    let cfg = SimulationConfig {
        max_population: 80,
        initial_organisms: 10,
        rescue_floor: 0,
        ..SimulationConfig::default()
    };
    let mut sim = Simulation::new_with_config_seeded(800.0, cfg, 77);
    let rock = sim.habitat.rocks[0]; // large basalt rock outcrop
    let pop_before = sim.organism_count();
    let clades_before = sim.clades.total_clades_created();
    let ext_before = sim.evolution_payload().extinction_count;

    sim.bloom_at(rock.x, rock.y, 4);
    assert_eq!(
        sim.organism_count(),
        pop_before,
        "bloom centered inside a large rock should spawn 0 organisms"
    );
    assert_eq!(
        sim.clades.total_clades_created(),
        clades_before,
        "bloom spawning 0 organisms must not register a ghost clade"
    );
    sim.record_telemetry();
    assert_eq!(sim.evolution_payload().extinction_count, ext_before);
}

#[test]
fn test_payload_counts_organ_carriers_and_rescues() {
    let cfg = SimulationConfig {
        initial_organisms: 24,
        rescue_floor: 18,
        ..SimulationConfig::default()
    };
    let mut sim = Simulation::new_with_config_seeded(800.0, cfg, 42);
    for _ in 0..600 {
        sim.update();
    }
    let payload = sim.evolution_payload();
    let share = |has: fn(&Organism) -> bool| {
        sim.organisms().iter().filter(|o| has(o)).count() as f32 / sim.organism_count() as f32
    };
    assert_eq!(payload.eyed_share, share(|o| o.body.eye_count > 0));
    assert_eq!(payload.armored_share, share(|o| o.body.armor_count > 0));

    let rescued = payload.rescued_spores;
    sim.organisms.truncate(4);
    sim.update();
    let after = sim.evolution_payload().rescued_spores;
    assert!(
        after > rescued,
        "spores hatched below the floor are counted"
    );
}

#[test]
fn test_founders_do_not_divide_in_step() {
    let mut sim =
        Simulation::new_with_config_seeded(800.0, SimulationConfig::browser_default(), 12345);
    let mut newest = sim.organisms().iter().map(|o| o.id).max().unwrap();
    let mut births = 0;
    for tick in 0..300 {
        sim.update();
        let born = sim.organisms().iter().filter(|o| o.id > newest).count();
        assert!(born <= 8, "{born} creatures were born on tick {tick}");
        births += born;
        newest += born as u32;
    }
    assert!(births > 40, "only {births} births in the first 10 seconds");
}

#[test]
fn test_every_creature_knows_its_parents() {
    let mut sim =
        Simulation::new_with_config_seeded(800.0, SimulationConfig::browser_default(), 12345);
    let mut generations: std::collections::BTreeMap<u32, u32> =
        sim.organisms().iter().map(|o| (o.id, 0)).collect();
    let (mut divided, mut mated) = (0, 0);
    for _ in 0..3000 {
        sim.update();
        for o in sim.organisms() {
            if generations.contains_key(&o.id) {
                continue;
            }
            generations.insert(o.id, o.generation);
            let known: Vec<u32> = (o.parents.iter().filter(|&&id| id != 0))
                .map(|id| generations[id])
                .collect();
            match known.len() {
                0 => assert_eq!(o.generation, 0, "only founders and spores have no parents"),
                n => {
                    assert_eq!(Some(o.generation - 1), known.iter().max().copied());
                    if n == 1 {
                        divided += 1;
                    } else {
                        mated += 1;
                    }
                }
            }
        }
    }
    assert!(divided > 0 && mated > 0, "{divided} divided, {mated} mated");

    let restored = Simulation::from_snapshot_json(&sim.export_snapshot_json().unwrap()).unwrap();
    let parents = |s: &Simulation| s.organisms().iter().map(|o| o.parents).collect::<Vec<_>>();
    assert_eq!(parents(&restored), parents(&sim));
}

#[test]
fn test_history_reaches_back_to_the_start() {
    let mut sim = Simulation::new_with_config_seeded(800.0, SimulationConfig::default(), 42);
    let sample = sim.evolution_payload().snapshots[0].clone();
    let mut history = super::history::History::restore(vec![sample.clone()]);
    for i in 1..=1000 {
        let step = i * HISTORY_STRIDE;
        history.push(EvolutionSnapshot {
            step,
            ..sample.clone()
        });
        let steps: Vec<u32> = history.to_vec().iter().map(|s| s.step).collect();
        assert!(steps.len() <= 160);
        assert_eq!((steps[0], steps[steps.len() - 1]), (0, step));
        let even = &steps[..steps.len() - 1];
        assert!(even.windows(3).all(|w| w[1] - w[0] == w[2] - w[1]));
    }
    // A saved world carries on at the same spacing.
    let resumed = super::history::History::restore(history.to_vec());
    assert_eq!(format!("{resumed:?}"), format!("{history:?}"));

    for _ in 0..HISTORY_STRIDE * 200 {
        sim.update();
    }
    let snapshots = sim.evolution_payload().snapshots;
    assert_eq!(snapshots[0].step, 0);
    assert_eq!(snapshots.last().unwrap().step, sim.step());
}

#[test]
fn test_jump_summary_traces_the_largest_family_without_changing_the_world() {
    let new_world =
        || Simulation::new_with_config_seeded(800.0, SimulationConfig::browser_default(), 12345);
    let (mut watched, mut plain) = (new_world(), new_world());
    watched.watch_families();
    let elders = watched.organism_count() as u32;
    for _ in 0..1500 {
        watched.update();
        plain.update();
    }
    let summary = watched.jump_summary().expect("the tank is alive");
    assert_eq!(summary.elders, elders);
    assert!(summary.surviving > 0 && summary.surviving < elders);
    assert_eq!(summary.population, watched.organism_count() as u32);
    assert_eq!(summary.founder.generation, 0);
    let size_of = |id| {
        let members = watched.organisms().iter().filter(|o| o.clade_id == id);
        members.count() as u32
    };
    assert_eq!(summary.family_size, size_of(summary.typical.clade_id));
    assert!(watched
        .organisms()
        .iter()
        .all(|o| size_of(o.clade_id) <= summary.family_size));
    assert_eq!(
        watched.export_snapshot_json().unwrap(),
        plain.export_snapshot_json().unwrap()
    );
}

#[test]
fn test_vents_and_predator_telemetry_export() {
    let sim = Simulation::new_with_config_seeded(800.0, SimulationConfig::default(), 42);
    let vents = sim.get_vents();
    assert_eq!(vents.len(), 16, "get_vents must always return 16 floats");
    assert!(vents.iter().all(|v| v.is_finite()));
    // TidalPool has 3 vents => 4th vent slot must be zero-padded.
    assert_eq!(&vents[12..16], &[0.0, 0.0, 0.0, 0.0]);
    assert!(vents[2] > 0.0, "first vent strength must be positive");

    let payload = sim.evolution_payload();
    assert!((0.0..=1.0).contains(&payload.predator_share));
    assert!((0.0..=1.0).contains(&payload.mean_predator_hunting_score));
}

#[test]
fn test_gestation_defers_growth_without_breaking_conservation() {
    let cfg = SimulationConfig {
        initial_organisms: 1,
        max_population: 10,
        rescue_floor: 0,
        ..SimulationConfig::default()
    };
    let mut sim = Simulation::new_with_config_seeded(800.0, cfg, 42);
    let mut rng = FastRng::seed_from_u64(123);

    // Manually attach a larger pending child that exceeds current energy (75%) but fits under max_energy.
    let parent = &mut sim.organisms[0];
    let mut bigger_genome = parent.genome.clone();
    bigger_genome.body.modules.push(crate::genes::CellModule {
        parent: 0,
        angle: 1.2,
        radius: 4.5,
        cell_type: crate::genes::CellType::Photo,
        mirror: true,
        phase: 0.0,
    });
    let bigger_body = bigger_genome.body.express();
    let p_res = crate::simulation::reproduction::post_mitosis_reserve(
        parent.body.base_upkeep,
        parent.body.max_energy,
        55.0,
        14.0,
    );
    let c_res = crate::simulation::reproduction::post_mitosis_reserve(
        bigger_body.base_upkeep,
        bigger_body.max_energy,
        45.0,
        10.0,
    );
    let needed = bigger_body.repro_cost + p_res + c_res;
    assert!(needed < parent.body.max_energy * 0.90);
    parent.repro_cooldown = 0;
    parent.energy = needed - 4.0;
    parent.pending_child = Some(Box::new(crate::simulation::organism::PendingChild {
        genome: bigger_genome,
        body: bigger_body.clone(),
        structural: true,
        ticks: 0,
    }));

    // Below needed energy => defers division, keeps pending_child intact.
    sim.run_reproduction(400.0, 386.0, &mut rng);
    assert_eq!(sim.organisms.len(), 1);
    assert!(sim.organisms[0].pending_child.is_some());

    // Once energy reaches needed => divides WITH the larger child and strictly conserves energy!
    let before = needed + 1.0;
    sim.organisms[0].energy = before;
    sim.run_reproduction(400.0, 386.0, &mut rng);
    assert_eq!(sim.organisms.len(), 2);
    assert_eq!(sim.organisms[1].body.cells.len(), bigger_body.cells.len());
    let sum = sim.organisms[0].energy + sim.organisms[1].energy + sim.organisms[1].body.repro_cost;
    assert!((sum - before).abs() < 1e-3);
}

#[test]
fn test_organic_transitions_nutrients_cull_and_regrowth() {
    use crate::habitat::{NutrientKind, NutrientParticle, ABSORB_TICKS, SPAWN_FADE_TICKS};

    // 1. Nutrient lifecycle fade-in & expiry fade-out envelope (never pops at 1.0 on tick 0 or expiry).
    let fresh = NutrientParticle {
        x: 0.0,
        y: 0.0,
        vx: 0.0,
        vy: 0.0,
        energy: 24.0,
        radius: 4.0,
        kind: NutrientKind::Plankton,
        age: 0,
        max_age: 200,
        phase: 0.0,
        fade_ticks: 0,
        eater_id: 0,
        eater_cell: 0,
        absorb_x: 0.0,
        absorb_y: 0.0,
    };
    assert_eq!(fresh.visual_envelope(), 0.0);
    let mut mid = fresh;
    mid.age = SPAWN_FADE_TICKS + 10;
    assert!((mid.visual_envelope() - 1.0).abs() < 1e-4);
    let mut expiring = fresh;
    expiring.age = 195;
    assert!(expiring.visual_envelope() > 0.0 && expiring.visual_envelope() < 0.15);

    // 2. Consumed nutrient enters smooth absorption pull rather than blinking out instantaneously.
    let mut sim = Simulation::new_with_config_seeded(800.0, SimulationConfig::default(), 99);
    let (ox, oy) = (sim.organisms[0].x, sim.organisms[0].y);
    let oid = sim.organisms[0].id;
    sim.habitat.nutrients.clear();
    sim.habitat.nutrients.push(NutrientParticle {
        x: ox + 2.0,
        y: oy,
        age: SPAWN_FADE_TICKS + 10,
        absorb_x: ox + 2.0,
        absorb_y: oy,
        ..fresh
    });
    sim.organisms[0].energy = sim.organisms[0].body.max_energy * 0.4;
    sim.consume_nutrients();
    assert_eq!(sim.habitat.nutrients.len(), 1);
    assert_eq!(sim.habitat.nutrients[0].fade_ticks, 1);
    assert_eq!(sim.habitat.nutrients[0].eater_id, oid);
    for _ in 0..ABSORB_TICKS {
        sim.habitat
            .update(0.0, 1.0, 0.0, 0.0, 1.0, &mut FastRng::seed_from_u64(1));
    }
    assert!(
        sim.habitat.nutrients.iter().all(|n| n.eater_id != oid),
        "absorbed nutrient should dissolve cleanly after ABSORB_TICKS"
    );

    // 3. Cull dissolves removed organisms into tumbling debris + lysis bursts instead of vanishing.
    let pop_before = sim.organism_count();
    let debris_before = sim.debris.len();
    let effects_before = sim.effects.len();
    sim.cull(0.5);
    assert!(sim.organism_count() < pop_before);
    assert!(
        sim.debris.len() > debris_before,
        "cull must emit tumbling DebrisCell fragments"
    );
    assert!(
        sim.effects.len() > effects_before
            && sim.effects.iter().any(|e| (e.kind - 7.0).abs() < 0.01),
        "cull must emit lysis rupture effects"
    );

    // 4. Regrowing a severed peripheral cell resets cell_bud to 0.0 and smoothly grows back toward 1.0.
    let org = sim
        .organisms
        .iter_mut()
        .find(|o| o.body.cells.len() > 1)
        .expect("expected multi-cell organism");
    let severed = org.sever_cell_subtree(1);
    assert!(!severed.is_empty());
    assert_eq!(org.cell_bud[1], 0.0);
    org.energy = org.body.max_energy * 0.9;
    org.age = 40;
    let id = org.id;
    sim.update();
    if let Some(o) = sim.organisms.iter().find(|o| o.id == id) {
        if o.is_cell_alive(1) {
            assert!(
                o.cell_bud[1] < 0.25,
                "regrown cell must bud from near 0, got {}",
                o.cell_bud[1]
            );
        }
    }
}

#[test]
fn test_toxin_venom_recoil_and_resistance_counteradaptation() {
    let setup_duel = |resist: f32| -> (Simulation, f32, u32, bool) {
        let cfg = SimulationConfig {
            habitat: HabitatMode::OpenPelagic,
            initial_organisms: 2,
            rescue_floor: 0,
            predation: 1.2,
            ..SimulationConfig::default()
        };
        let mut sim = Simulation::new_with_config_seeded(800.0, cfg, 777);
        sim.habitat.rocks.clear();
        let mut rng = FastRng::seed_from_u64(101);

        let mut att_g = Genome::primitive_founder(0.05, false, &mut rng);
        att_g.body.modules.clear();
        att_g.body.modules.push(crate::genes::CellModule {
            parent: 0,
            angle: 0.0,
            radius: 4.5,
            cell_type: crate::genes::CellType::Jaw,
            mirror: false,
            phase: 0.0,
        });
        att_g.toxin = 0.0;
        att_g.toxin_resist = resist;

        let mut vic_g = Genome::primitive_founder(0.55, false, &mut rng);
        vic_g.body.modules.clear();
        vic_g.body.modules.push(crate::genes::CellModule {
            parent: 0,
            angle: 0.0,
            radius: 4.5,
            cell_type: crate::genes::CellType::Photo,
            mirror: false,
            phase: 0.0,
        });
        vic_g.toxin = 0.92;
        vic_g.toxin_resist = 0.0;

        let mut att = Organism::spawn(1, 1, 0, 1, -6.0, 0.0, 0.0, 0.85, att_g, 0.0, 30);
        let mut vic = Organism::spawn(
            2,
            2,
            0,
            1,
            6.0,
            0.0,
            std::f32::consts::PI,
            0.85,
            vic_g,
            0.0,
            30,
        );
        att.jaw_cooldowns.fill(0);
        att.update_world_cells();
        vic.update_world_cells();
        let start_e = att.energy;
        sim.organisms = vec![att, vic];
        sim.effects.clear();
        sim.recent_venom = 0;

        sim.resolve_collisions_and_predation(400.0, 390.0, &mut rng);
        let delta_e = sim.organisms[0].energy - start_e;
        let has_venom_fx = sim.effects.iter().any(|e| (e.kind - 8.0).abs() < 0.01);
        let grapple_held = sim.organisms[0].grapple.is_some();
        let recent_venom = sim.recent_venom;
        (sim, delta_e, recent_venom, has_venom_fx && !grapple_held)
    };

    let (mut sim_naive, d_naive, v_naive, fx_and_break) = setup_duel(0.0);
    let (_sim_res, d_res, v_res, _) = setup_duel(0.95);

    assert!(v_naive >= 1, "unresistant bite must record venom event");
    assert!(
        fx_and_break,
        "strong venom must emit kind=8.0 burst and break grapple"
    );
    assert!(
        d_naive < 0.0,
        "venom recoil should cause net energy loss to naive predator, got {d_naive}"
    );
    assert_eq!(
        v_res, 0,
        "resistant predator should neutralize venom recoil"
    );
    assert!(
        d_res > d_naive,
        "resistant predator ({d_res}) must outperform naive predator ({d_naive})"
    );
    let audio = sim_naive.audio_features();
    assert_eq!(audio.len(), crate::simulation::AUDIO_FEATURE_COUNT);
    assert!(
        audio[28] > 0.0,
        "venom intensity should export in audio[28]"
    );
}

#[test]
fn test_camouflage_reduces_eye_detection_and_breaks_with_motion() {
    let cfg = SimulationConfig {
        habitat: HabitatMode::OpenPelagic,
        initial_organisms: 2,
        rescue_floor: 0,
        ..SimulationConfig::default()
    };
    let sim = Simulation::new_with_config_seeded(800.0, cfg.clone(), 909);
    let mut rng = FastRng::seed_from_u64(909);

    let mut obs_g = Genome::primitive_founder(0.05, false, &mut rng);
    obs_g.body.modules.push(crate::genes::CellModule {
        parent: 0,
        angle: 0.28,
        radius: 4.0,
        cell_type: crate::genes::CellType::Eye,
        mirror: true,
        phase: 0.0,
    });
    let mut obs = Organism::spawn(10, 1, 0, 1, 0.0, 0.0, 0.0, 0.8, obs_g, 0.0, 30);
    obs.update_world_cells();

    let make_proxy = |camo: f32, speed: f32| OrgSenseProxy {
        id: 20,
        clade_id: 2,
        x: 92.0,
        y: 42.0,
        mass: 5.0,
        bounding_radius: 10.0,
        photo_count: 1,
        has_jaw: false,
        speed,
        camouflage: camo,
        display_trait: 0.0,
        sunlight: sim.habitat.sunlight_at(92.0, 42.0, 0.0),
    };

    let clear = evaluate_organism(
        &obs,
        &[make_proxy(0.0, 0.0)],
        &sim.habitat,
        &cfg,
        0.0,
        1.0,
        0.2,
    );
    let hidden = evaluate_organism(
        &obs,
        &[make_proxy(0.95, 0.0)],
        &sim.habitat,
        &cfg,
        0.0,
        1.0,
        0.2,
    );
    let moving = evaluate_organism(
        &obs,
        &[make_proxy(0.95, 3.0)],
        &sim.habitat,
        &cfg,
        0.0,
        1.0,
        0.2,
    );

    assert!(
        clear.next_brain.inputs[2].abs() > 0.2,
        "uncamouflaged prey should trigger S2 prey bearing, got {}",
        clear.next_brain.inputs[2]
    );
    assert!(
        hidden.next_brain.inputs[2].abs() < clear.next_brain.inputs[2].abs() * 0.25,
        "still camouflaged prey should evade eye sight: hidden={} vs clear={}",
        hidden.next_brain.inputs[2],
        clear.next_brain.inputs[2]
    );
    assert!(
        moving.next_brain.inputs[2].abs() > hidden.next_brain.inputs[2].abs(),
        "fast swimming must break camouflage: moving={} vs hidden={}",
        moving.next_brain.inputs[2],
        hidden.next_brain.inputs[2]
    );
}

#[test]
fn test_snapshot_roundtrip_is_bit_exact_deterministic() {
    let mut sim_a = Simulation::new_with_config_seeded(
        800.0,
        SimulationConfig {
            habitat: HabitatMode::AbyssalGradient,
            ..SimulationConfig::default()
        },
        202612,
    );
    for _ in 0..90 {
        sim_a.update();
    }
    sim_a.trigger_shock(2);
    sim_a.drop_food(10.0, -40.0);
    for _ in 0..20 {
        sim_a.update();
    }

    let json = sim_a
        .export_snapshot_json()
        .expect("snapshot export should succeed");
    let mut sim_b = Simulation::from_snapshot_json(&json).expect("snapshot restore should succeed");

    for _ in 0..60 {
        sim_a.update();
        sim_b.update();
    }

    assert_eq!(sim_a.step(), sim_b.step());
    assert_eq!(sim_a.seed(), sim_b.seed());
    assert_eq!(sim_a.shock_state(), sim_b.shock_state());
    assert_eq!(sim_a.organism_count(), sim_b.organism_count());
    let (cells_a, bonds_a) = sim_a.build_render_geometry();
    let (cells_b, bonds_b) = sim_b.build_render_geometry();
    assert_eq!(cells_a.len(), cells_b.len());
    assert_eq!(bonds_a.len(), bonds_b.len());
    for (ca, cb) in cells_a.iter().zip(cells_b.iter()) {
        assert_eq!(ca.x.to_bits(), cb.x.to_bits());
        assert_eq!(ca.y.to_bits(), cb.y.to_bits());
        assert_eq!(ca.health.to_bits(), cb.health.to_bits());
        assert_eq!(ca.toxin.to_bits(), cb.toxin.to_bits());
        assert_eq!(ca.camouflage.to_bits(), cb.camouflage.to_bits());
    }
}

#[test]
fn test_snapshot_rejects_corrupt_and_version_mismatch() {
    assert!(Simulation::from_snapshot_json("not json").is_err());
    let sim = Simulation::new_with_config_seeded(800.0, SimulationConfig::default(), 55);
    let json = sim.export_snapshot_json().unwrap();
    let mut val: serde_json::Value = serde_json::from_str(&json).unwrap();
    val["version"] = serde_json::json!(99);
    assert!(Simulation::from_snapshot_json(&val.to_string()).is_err());

    let mut bad_plume: serde_json::Value = serde_json::from_str(&json).unwrap();
    bad_plume["habitat"]["food_plume"] = serde_json::json!([0.0]);
    assert!(Simulation::from_snapshot_json(&bad_plume.to_string()).is_err());

    let mut bad_cell: serde_json::Value = serde_json::from_str(&json).unwrap();
    bad_cell["organisms"][0]["cell_hp"] = serde_json::json!([]);
    assert!(Simulation::from_snapshot_json(&bad_cell.to_string()).is_err());
}

#[test]
fn test_disease_contagion_immunity_and_aging() {
    let mut rng = FastRng::seed_from_u64(313);
    let mut low_g = Genome::primitive_founder(0.3, false, &mut rng);
    low_g.immunity = 0.05;
    let mut high_g = low_g.clone();
    high_g.immunity = 0.95;

    let mut vulnerable = Organism::spawn(1, 1, 0, 1, 0.0, 0.0, 0.0, 0.8, low_g.clone(), 0.0, 30);
    let mut immune = Organism::spawn(2, 2, 0, 1, 0.0, 0.0, 0.0, 0.8, high_g.clone(), 0.0, 30);

    // Deterministic roll 0.08 triggers transmission on low-immunity kin, blocked on high-immunity distant host.
    assert!(ecology::contact_transmission(
        0.8,
        1,
        &mut vulnerable,
        0.05,
        0.08
    ));
    assert!(!ecology::contact_transmission(
        0.8,
        1,
        &mut immune,
        0.30,
        0.08
    ));
    assert!(vulnerable.infection > 0.25 && vulnerable.infection_strain == 1);

    let mut sim = Simulation::new_with_config_seeded(
        800.0,
        SimulationConfig {
            initial_organisms: 0,
            rescue_floor: 0,
            ..SimulationConfig::default()
        },
        77,
    );
    let mut young_imm = Organism::spawn(10, 1, 0, 1, 0.0, 0.0, 0.0, 0.9, high_g, 0.0, 30);
    young_imm.infection = 0.6;
    young_imm.infection_strain = 1;
    let mut old_vuln = Organism::spawn(11, 2, 0, 1, 50.0, 0.0, 0.0, 0.9, low_g, 0.0, 30);
    old_vuln.age = old_vuln.max_age;
    old_vuln.infection = 0.6;
    old_vuln.infection_strain = 1;
    sim.organisms.push(young_imm);
    sim.organisms.push(old_vuln);

    let mut trng = FastRng::seed_from_u64(88);
    for _ in 0..20 {
        sim.update_disease_and_aging(&mut trng);
    }
    assert!(
        sim.organisms[0].infection < sim.organisms[1].infection,
        "young high-immunity host ({}) must clear infection faster than senescent low-immunity host ({})",
        sim.organisms[0].infection,
        sim.organisms[1].infection
    );
}

#[test]
fn test_courtship_mating_crossover_conserves_energy() {
    let mut sim = Simulation::new_with_config_seeded(
        800.0,
        SimulationConfig {
            initial_organisms: 0,
            rescue_floor: 0,
            max_population: 20,
            ..SimulationConfig::default()
        },
        1234,
    );
    let mut rng = FastRng::seed_from_u64(1234);
    let mut g1 = Genome::primitive_founder(0.45, false, &mut rng);
    g1.sexual_affinity = 0.95;
    g1.display_trait = 0.85;
    let mut g2 = g1.clone();
    g2.hue = 0.47;
    g2.display_trait = 0.78;

    let mut p1 = Organism::spawn(1, 1, 0, 2, 0.0, 0.0, 0.0, 0.95, g1, 0.0, 30);
    let mut p2 = Organism::spawn(2, 1, 0, 2, 22.0, 0.0, 3.1, 0.95, g2, 0.0, 30);
    p1.age = 120;
    p2.age = 120;
    p1.repro_cooldown = 0;
    p2.repro_cooldown = 0;
    let total_before = p1.energy + p2.energy;
    sim.organisms.push(p1);
    sim.organisms.push(p2);

    for _ in 0..22 {
        sim.update_courtship_and_mating(400.0, 386.0, &mut rng);
        if sim.organisms.len() > 2 {
            break;
        }
    }
    assert_eq!(
        sim.organisms.len(),
        3,
        "compatible courting pair should produce offspring via crossover"
    );
    let child = &sim.organisms[2];
    let total_after =
        sim.organisms[0].energy + sim.organisms[1].energy + child.energy + child.body.repro_cost;
    assert!(
        (total_after - total_before).abs() < 1e-2,
        "sexual reproduction must strictly conserve energy: before={total_before}, after={total_after}"
    );
    let af = sim.audio_features();
    assert_eq!(af.len(), AUDIO_FEATURE_COUNT);
    assert!(
        af[30] > 0.0,
        "mating telemetry slot [30] must fire on courtship birth"
    );
}

#[test]
fn test_territorial_display_pushes_rival_away() {
    let mut sim = Simulation::new_with_config_seeded(
        800.0,
        SimulationConfig {
            initial_organisms: 0,
            rescue_floor: 0,
            ..SimulationConfig::default()
        },
        42,
    );
    let mut rng = FastRng::seed_from_u64(42);
    let mut def_g = Genome::primitive_founder(0.1, false, &mut rng);
    def_g.aggression = 0.95;
    let mut riv_g = Genome::primitive_founder(0.6, false, &mut rng);
    riv_g.aggression = 0.1;

    let def = Organism::spawn(1, 1, 0, 1, 0.0, 0.0, 0.0, 0.9, def_g, 0.0, 30);
    let riv = Organism::spawn(2, 2, 0, 1, 32.0, 0.0, 3.1, 0.9, riv_g, 0.0, 30);
    sim.organisms.push(def);
    sim.organisms.push(riv);

    sim.update_territory_and_home();
    assert!(
        sim.organisms[0].territory_intensity > 0.0,
        "anchored aggressive defender must flare territory_intensity"
    );
    assert!(
        sim.organisms[1].vx > 0.0,
        "rival inside home range must be pushed outward, got vx={}",
        sim.organisms[1].vx
    );
}

#[test]
fn test_cross_species_symbiosis_shares_energy_and_cleans_infection() {
    let mut sim = Simulation::new_with_config_seeded(
        800.0,
        SimulationConfig {
            initial_organisms: 0,
            rescue_floor: 0,
            ..SimulationConfig::default()
        },
        99,
    );
    let mut rng = FastRng::seed_from_u64(99);
    let mut photo_g = Genome::primitive_founder(0.35, false, &mut rng);
    photo_g.symbiosis = 0.9;
    photo_g.immunity = 0.10;
    photo_g.body.modules.push(crate::genes::CellModule {
        parent: 0,
        angle: 0.5,
        radius: 4.5,
        cell_type: crate::genes::CellType::Photo,
        mirror: true,
        phase: 0.0,
    });
    let mut guard_g = Genome::primitive_founder(0.85, false, &mut rng);
    guard_g.symbiosis = 0.9;
    guard_g.immunity = 0.90;
    guard_g.body.modules.push(crate::genes::CellModule {
        parent: 0,
        angle: 0.7,
        radius: 4.5,
        cell_type: crate::genes::CellType::Armor,
        mirror: true,
        phase: 0.0,
    });

    let mut photo = Organism::spawn(1, 1, 0, 2, 0.0, 0.0, 0.0, 0.90, photo_g, 0.0, 30);
    photo.infection = 0.55;
    photo.infection_strain = 1;
    let guard = Organism::spawn(2, 2, 0, 2, 24.0, 0.0, 0.0, 0.30, guard_g, 0.0, 30);
    let guard_e0 = guard.energy;
    sim.organisms.push(photo);
    sim.organisms.push(guard);

    sim.update_symbiosis();
    assert_eq!(sim.organisms[0].symbiont_id, 2);
    assert_eq!(sim.organisms[1].symbiont_id, 1);
    assert!(
        sim.organisms[1].energy > guard_e0,
        "well-fed phototroph must share surplus energy with partner"
    );
    assert!(
        sim.organisms[0].infection < 0.55,
        "higher-immunity symbiont must clean partner infection"
    );
    let payload = sim.evolution_payload();
    assert_eq!(payload.symbiont_pairs, 1);
}

#[test]
fn test_v1_snapshot_backcompat() {
    let sim = Simulation::new_with_config_seeded(800.0, SimulationConfig::default(), 55);
    let json = sim.export_snapshot_json().unwrap();
    let mut val: serde_json::Value = serde_json::from_str(&json).unwrap();
    val["version"] = serde_json::json!(1);
    for org in val["organisms"].as_array_mut().unwrap() {
        let map = org.as_object_mut().unwrap();
        for key in [
            "infection",
            "infection_strain",
            "mating_display",
            "mate_partner_id",
            "mate_bond_ticks",
            "home_x",
            "home_y",
            "territory_intensity",
            "symbiont_id",
            "symbiosis_link",
        ] {
            map.remove(key);
        }
        let g = map["genome"].as_object_mut().unwrap();
        for key in [
            "immunity",
            "lifespan_gene",
            "sexual_affinity",
            "display_trait",
            "aggression",
            "symbiosis",
        ] {
            g.remove(key);
        }
    }
    let restored =
        Simulation::from_snapshot_json(&val.to_string()).expect("v1 snapshots must still load");
    assert_eq!(restored.organism_count(), sim.organism_count());
    assert!((restored.organisms()[0].genome.lifespan_gene - 1.0).abs() < 1e-6);
}

#[test]
fn test_viewer_state_never_changes_the_simulation() {
    let cfg = SimulationConfig::browser_default;
    let mut quiet = Simulation::new_with_config_seeded(800.0, cfg(), 12345);
    let mut sung = Simulation::new_with_config_seeded(800.0, cfg(), 12345);
    for _ in 0..160 {
        quiet.update();
        sung.update();
        let singers = sung.chorus();
        assert_eq!(singers.len() % FLOATS_PER_SINGER, 0);
        sung.sing(singers[0] as u32, 0.9);
        sung.fade_voices(0.016);
        let (x, y) = (singers[3], singers[4]);
        assert!(sung.peek_at(x, y, 20.0).is_some());
    }
    assert_eq!(
        quiet.export_snapshot_json().unwrap(),
        sung.export_snapshot_json().unwrap()
    );
}

#[test]
fn test_voice_glow_lights_only_living_creatures_and_fades() {
    let mut sim = Simulation::new_with_config_seeded(800.0, SimulationConfig::default(), 7);
    let id = sim.organisms()[0].id;
    sim.sing(id, 0.8);
    sim.sing(u32::MAX, 1.0);
    sim.sing(id, f32::NAN);
    let lit = |s: &Simulation| {
        s.build_render_geometry()
            .0
            .iter()
            .filter(|c| c.voice_glow > 0.0)
            .count()
    };
    assert_eq!(lit(&sim), sim.organisms()[0].body.cells.len());
    sim.fade_voices(5.0);
    assert_eq!(lit(&sim), 0);
}

#[test]
fn test_body_instances_tile_the_organism_cells() {
    let mut sim =
        Simulation::new_with_config_seeded(800.0, SimulationConfig::browser_default(), 202607);
    for _ in 0..900 {
        sim.update();
    }
    let (mut cells, mut bonds, mut bodies) = (Vec::new(), Vec::new(), Vec::new());
    sim.write_render_geometry_into(&mut cells, &mut bonds);
    sim.write_bodies_into(&mut bodies);
    let mut next = 0usize;
    for body in bodies.chunks_exact(FLOATS_PER_BODY) {
        let (first, count) = (body[0] as usize, body[1] as usize);
        assert_eq!(first, next, "bodies must cover cells contiguously");
        assert!((1..=16).contains(&count));
        for ci in first..first + count {
            let cell = &cells[ci * FLOATS_PER_CELL..];
            assert_eq!(cell[17], body[2], "cell belongs to another organism");
        }
        next += count;
    }
    // Only detached debris may follow the last body.
    for cell in cells[next * FLOATS_PER_CELL..].chunks_exact(FLOATS_PER_CELL) {
        assert!(cell[19] > 1.0);
    }
}

/// Four creatures that all run out of energy at once: bitten to death, old, sick, and merely hungry.
fn four_deaths() -> Simulation {
    let cfg = SimulationConfig {
        initial_organisms: 24,
        ..SimulationConfig::default()
    };
    let mut sim = Simulation::new_with_config_seeded(800.0, cfg, 42);
    sim.organisms.truncate(8);
    for o in &mut sim.organisms[..4] {
        o.energy = 0.0;
        o.infection = 0.0;
        o.photo_energy_gained = 5.0;
        o.forage_energy_gained = 1.0;
    }
    sim.organisms[0].cell_hp.fill(0.0);
    sim.organisms[1].age = sim.organisms[1].max_age + 1;
    sim.organisms[2].infection = 0.9;
    let mut rng = FastRng::seed_from_u64(7);
    sim.reap_dead(&mut rng);
    sim
}

#[test]
fn test_deaths_are_counted_by_cause() {
    let sim = four_deaths();
    let deaths = sim.evolution_payload().deaths;
    assert_eq!(
        (deaths.eaten, deaths.aged, deaths.sick, deaths.starved),
        (1, 1, 1, 1)
    );
    assert_eq!(deaths.starved_producers, 1, "it lived on sunlight");
}

#[test]
fn test_only_the_killed_burst_and_the_rest_sink() {
    let mut sim = four_deaths();
    // The bite itself scatters a victim's cells, so whatever is left here belongs to the others.
    assert!(!sim.debris.is_empty() && sim.debris.iter().all(|d| d.sinks));
    let bursts = sim.effects.iter().filter(|e| e.kind == 7.0).count();
    assert_eq!(bursts, 1, "only the bitten creature bursts");

    let depth = |sim: &Simulation| {
        let ys: Vec<f32> = sim.debris.iter().filter(|d| d.sinks).map(|d| d.y).collect();
        (ys.len(), ys.iter().sum::<f32>() / ys.len() as f32)
    };
    let before = depth(&sim);
    for _ in 0..40 {
        sim.update_debris(0.0, 400.0);
    }
    let after = depth(&sim);
    assert_eq!(before.0, after.0, "remains outlast the fall");
    assert!(after.1 > before.1 + 3.0, "{before:?} -> {after:?}");
    assert!(sim.debris.iter().all(|d| d.render_code(0.5) == 2.5));
}

#[test]
fn test_a_new_lineage_takes_a_clear_colour() {
    let mut sim = Simulation::new_with_config_seeded(800.0, SimulationConfig::default(), 3);
    let genome = |hue: f32, sim: &Simulation| {
        let mut g = sim.organisms[0].genome.clone();
        g.hue = hue;
        g
    };
    sim.clades = clades::CladeRegistry::default();
    let ids: Vec<u32> = [0.10, 0.20, 0.60]
        .map(|hue| {
            let g = genome(hue, &sim);
            sim.clades.register_founder(g, 0, 0, 0)
        })
        .to_vec();
    let alive = ids.iter().flat_map(|&id| [(id, false); 5]);
    sim.clades.recount_live(alive);
    let chosen = sim.clades.clearest_hue(0.12);
    for taken in [0.10, 0.20, 0.60] {
        assert!(
            Genome::circular_hue_distance(chosen, taken) > 0.35,
            "{chosen} is too close to {taken}"
        );
    }
}

#[test]
fn test_night_follows_the_day_and_ignores_solar_dim() {
    let mut sim = Simulation::new_with_config_seeded(800.0, SimulationConfig::default(), 3);
    assert!(sim.night() < 0.01, "a world opens at noon");
    sim.trigger_shock(0);
    sim.step = 900;
    assert!(sim.night() > 0.99, "midnight is half a day later");
    sim.step = 1800;
    assert!(sim.night() < 0.01);
}

/// A busy world whose first creature has been chosen.
fn following(ticks: u32) -> (Simulation, u32) {
    let mut sim = Simulation::new_with_config_seeded(800.0, SimulationConfig::default(), 42);
    for _ in 0..ticks {
        sim.update();
    }
    let id = sim.organisms[0].id;
    assert!(sim.select(id));
    sim.follow_family();
    (sim, id)
}

#[test]
fn test_following_a_family_never_changes_the_world() {
    let (mut watched, _) = following(200);
    let mut alone = Simulation::new_with_config_seeded(800.0, SimulationConfig::default(), 42);
    for _ in 0..200 {
        alone.update();
    }
    for _ in 0..600 {
        watched.update();
        alone.update();
        if watched.family_report().unwrap().ended {
            watched.follow_survivor();
        }
        watched.ancestry();
    }
    assert_eq!(state_digest(&watched), state_digest(&alone));
}

#[test]
fn test_a_followed_family_is_exactly_the_descendants() {
    let (mut sim, head) = following(200);
    let mut kin = std::collections::BTreeSet::from([head]);
    let young = sim.organisms().iter().filter(|o| o.parents.contains(&head));
    kin.extend(young.map(|o| o.id));
    assert!(kin.len() > 1, "it had young before it was chosen");
    for _ in 0..900 {
        sim.update();
        for o in sim.organisms() {
            if o.parents.iter().any(|p| kin.contains(p)) {
                kin.insert(o.id);
            }
        }
        let living = sim.organisms().iter().filter(|o| kin.contains(&o.id));
        let living = living.count() as u32;
        let report = sim.family_report().unwrap();
        assert_eq!(report.living, living);
        assert_eq!(report.ended, living == 0);
    }
}

#[test]
fn test_the_selection_passes_to_the_family_and_then_ends() {
    let (mut sim, head) = following(60);
    let mut others = sim.everyone();
    others.retain(|&id| id > head);
    others.sort_unstable();
    let (child, cousin) = (others[0], others[1]);
    sim.kin.birth(child, [head, 0]);
    sim.kin.followed.as_mut().unwrap().birth(cousin, &[head]);
    sim.step += 90;
    sim.bury(head, DeathCause::Starved);
    assert_eq!(sim.inspected_id, Some(child), "its own young first");
    let report = sim.family_report().unwrap();
    assert_eq!(report.selected_fate, Some(DeathCause::Starved));
    assert!(report.direct_heir);
    assert_eq!((report.living, report.born, report.ended), (2, 2, false));

    sim.step += 30;
    sim.bury(child, DeathCause::Aged);
    assert_eq!(sim.inspected_id, Some(cousin), "then any relative");
    assert!(!sim.family_report().unwrap().direct_heir);
    sim.bury(cousin, DeathCause::Eaten);
    assert_eq!(sim.inspected_id, None);
    sim.step += 500;
    let report = sim.family_report().unwrap();
    assert!(report.ended);
    assert_eq!(report.ticks, 120, "the clock stops with the last member");
    assert_eq!(report.last_fate, Some(DeathCause::Eaten));

    assert!(sim.follow_survivor(), "others are still alive");
    let next = sim.family_report().unwrap();
    assert!(next.living >= 1 && next.living == next.chosen && !next.ended);
    let everyone = sim.everyone();
    let largest = everyone
        .iter()
        .map(|&id| sim.kin.births.descendants(id))
        .map(|f| f.iter().filter(|id| everyone.contains(id)).count() as u32)
        .max();
    assert!(
        next.living >= largest.unwrap(),
        "the whole of the largest family"
    );
    let selected = sim.inspected_id.unwrap();
    assert!(sim.kin.followed.as_ref().unwrap().has(selected));
}

#[test]
fn test_ancestry_reaches_the_founder_through_extinct_lineages() {
    let mut sim =
        Simulation::new_with_config_seeded(800.0, SimulationConfig::browser_default(), 21);
    let mut through_extinct = 0;
    for _ in 0..12 {
        for _ in 0..300 {
            sim.update();
        }
        let living: std::collections::BTreeSet<u32> =
            sim.organisms().iter().map(|o| o.clade_id).collect();
        for id in sim.organisms().iter().map(|o| o.id).collect::<Vec<_>>() {
            sim.select(id);
            let Ancestry { creature, line } = sim.ancestry().unwrap();
            assert_eq!(line[0].clade_id, creature.clade_id);
            assert!(line[0].generation <= creature.generation);
            assert_eq!(line.last().unwrap().generation, 0, "a founder");
            for pair in line.windows(2) {
                assert!(pair[0].clade_id > pair[1].clade_id);
                assert!(pair[0].generation > pair[1].generation && pair[0].step >= pair[1].step);
            }
            through_extinct += line
                .iter()
                .filter(|e| !living.contains(&e.clade_id))
                .count();
        }
    }
    assert!(through_extinct > 0, "some lines pass through lost lineages");

    let restored = Simulation::from_snapshot_json(&sim.export_snapshot_json().unwrap()).unwrap();
    for id in sim.organisms().iter().map(|o| o.clade_id) {
        let steps = |s: &Simulation| -> Vec<u32> {
            s.clades.line_of(id).iter().map(|e| e.clade_id).collect()
        };
        assert_eq!(steps(&restored), steps(&sim));
    }
}
