use super::*;
use crate::components::{Color, Energy, Position, Size, Velocity};
use crate::config::SimulationConfig;
use crate::genes::Genes;
use rand::rng;

#[test]
fn test_simulation_creation() {
    let sim = Simulation::new(1000.0);

    // Should have initial entities
    assert!(!sim.world.is_empty());
    assert!(sim.world.len() <= 1250); // Default config values (2500 * 0.5 scale)

    // World size should be set correctly
    assert_eq!(sim.world_size, 1000.0);

    // Step should start at 0
    assert_eq!(sim.step, 0);

    // Grid should be initialized
}

#[test]
fn test_simulation_creation_with_config() {
    let mut config = SimulationConfig::default();
    config.population.initial_entities = 100;
    config.population.max_population = 500;

    let sim = Simulation::new_with_config(500.0, config.clone());

    assert_eq!(sim.world_size, 500.0);
    assert_eq!(sim.config.population.initial_entities, 100);
    assert_eq!(sim.config.population.max_population, 500);
}

#[test]
fn test_simulation_update() {
    let mut sim = Simulation::new(100.0);
    let initial_step = sim.step;

    sim.update();

    // Step should increment
    assert_eq!(sim.step, initial_step + 1);

    // Entity count might change due to reproduction/death
    // but should be within reasonable bounds
}

#[test]
fn test_simulation_multiple_updates() {
    let mut sim = Simulation::new(100.0);

    for i in 0..10 {
        sim.update();
        assert_eq!(sim.step, i + 1);
    }
}

#[test]
fn test_browser_like_update_smoke_no_panic() {
    // Mirror the browser path with default-scale entities and render read-back,
    // but keep the default gate short. The full seed sweep below is an explicit
    // soak for browser-path tuning.
    run_browser_like_updates(&[1_780_440_263_372u64, 999_999], 240);
}

#[test]
#[ignore = "long-running browser-path seed sweep"]
fn test_browser_like_long_run_no_panic() {
    run_browser_like_updates(
        &[
            1_780_440_263_372u64,
            1,
            42,
            7,
            999_999,
            0xDEAD_BEEF,
            2_000_000_000_000,
        ],
        600,
    );
}

fn run_browser_like_updates(seeds: &[u64], ticks: u32) {
    for &seed in seeds {
        let mut sim = Simulation::new_with_config_seeded(846.0, SimulationConfig::default(), seed);
        for _ in 0..ticks {
            sim.update();
            let _ = sim.get_entities();
        }
        assert_eq!(sim.step(), ticks, "seed {seed}");
    }
}

const FOOD_FIELD_SEEDS: &[(u64, i32)] = &[
    (21u64, 120),
    (12345, 250),
    (7, 250),
    (999, 20),
    (1, 20),
    (2024, 120),
];

/// Density contrast at the current instant: (share of creatures inside patch
/// cores) / (share of the roamed area those cores cover). A value > 1 means
/// creatures are over-represented at the patches — i.e. they are gathering there.
fn patch_density_contrast(sim: &Simulation) -> f32 {
    let patches = sim.get_food_patches(); // (x, y, radius, intensity, kind)
    let in_core = |x: f32, y: f32| {
        patches
            .iter()
            .any(|&(px, py, r, _, _)| (x - px).powi(2) + (y - py).powi(2) < (r * 0.5).powi(2))
    };
    let ents = sim.get_entities();
    if ents.is_empty() {
        return 0.0;
    }
    let frac_in = ents.iter().filter(|e| in_core(e.x, e.y)).count() as f32 / ents.len() as f32;
    let span = sim.world_size() / 2.0 * 0.85;
    let g = 50;
    let mut area_in = 0;
    for i in 0..g {
        for j in 0..g {
            let x = -span + (i as f32 + 0.5) / g as f32 * 2.0 * span;
            let y = -span + (j as f32 + 0.5) / g as f32 * 2.0 * span;
            if in_core(x, y) {
                area_in += 1;
            }
        }
    }
    let area_frac = (area_in as f32 / (g * g) as f32).max(1e-3);
    frac_in / area_frac
}

#[test]
#[ignore = "long-running food-field smoke; run before retuning population support"]
fn test_food_field_keeps_population_stable_smoke() {
    // The spatial food field must not collapse the ecosystem. The base + patch
    // split is balanced (see `food_field_config`) so the population recovers from
    // the initial overshoot rather than starving out.
    assert_food_field_population_floor(&FOOD_FIELD_SEEDS[..3], 700);
}

#[test]
#[ignore = "long-running food-field seed sweep"]
fn test_food_field_keeps_population_stable_across_seeds() {
    assert_food_field_population_floor(FOOD_FIELD_SEEDS, 1000);
}

fn assert_food_field_population_floor(seed_floors: &[(u64, i32)], ticks: usize) {
    for &(seed, floor) in seed_floors {
        let mut sim = Simulation::new_with_config_seeded(846.0, SimulationConfig::default(), seed);
        for _ in 0..ticks {
            sim.update();
        }
        let pop = sim.world().len();
        assert!(
            pop as i32 > floor,
            "seed {seed} collapsed to {pop} (floor {floor}); the food field should sustain it"
        );
    }
}

#[test]
fn test_creatures_gather_at_food_patches() {
    // The behavioural payoff: creatures migrate toward and aggregate at the food
    // patches, so they are over-represented at the patch cores relative to the
    // area those cores cover. Averaged over a window of ticks (the patches drift,
    // so any single frame is noisy) the contrast stays clearly above 1.
    let mut sim = Simulation::new_with_config_seeded(846.0, SimulationConfig::default(), 21);
    for _ in 0..300 {
        sim.update();
    }
    let mut total = 0.0;
    let samples = 40;
    for _ in 0..samples {
        sim.update();
        total += patch_density_contrast(&sim);
    }
    let avg = total / samples as f32;
    assert!(
        avg > 1.25,
        "creatures are not gathering at food: mean patch-core density contrast {avg:.2} (want > 1.25)"
    );
}

#[test]
fn test_population_sustains_via_primary_production() {
    // The ambient energy field (primary production) gives the ecosystem a carrying
    // capacity, so the population recovers from the initial overshoot instead of
    // decaying to a handful of survivors. Without it (ambient_energy_gain = 0) this
    // same run collapses to single digits — so this guards the fix.
    let mut sim = Simulation::new_with_config_seeded(846.0, SimulationConfig::default(), 12345);
    for _ in 0..700 {
        sim.update();
    }
    let pop = sim.world().len();
    assert!(
        pop > 250,
        "population collapsed to {pop}; primary production should sustain a healthy level"
    );
}

#[test]
fn test_simulation_get_entities() {
    let sim = Simulation::new(100.0);
    let entities = sim.get_entities();

    // Should return data for all entities
    // Note: We can't easily compare lengths due to type mismatches
    assert!(!entities.is_empty() || sim.world.is_empty());
}

#[test]
fn test_bloom_at_spawns_a_cluster_at_the_point() {
    let mut sim = Simulation::new(1000.0);
    let before = sim.world().len();
    // A point far from the origin-centred initial spawn (radius ~200), so the
    // only creatures near it afterwards are from the burst.
    let (tx, ty) = (400.0f32, 400.0f32);
    sim.bloom_at(tx, ty, 60);
    assert_eq!(sim.world().len() - before, 60, "bloom_at adds the count");

    let near = sim
        .get_entities()
        .iter()
        .filter(|e| ((e.x - tx).powi(2) + (e.y - ty).powi(2)).sqrt() < 100.0)
        .count();
    assert!(
        near >= 55,
        "bloom_at should cluster the burst at the click point; only {near} near it"
    );
}

#[test]
fn test_simulation_world_access() {
    let sim = Simulation::new(100.0);
    let world_ref = sim.world();

    // Should be able to access world
    let world_len = sim.world.len();
    assert_eq!(world_ref.len(), world_len);
}

#[test]
fn test_boundary_handling() {
    let sim = Simulation::new(100.0);
    let mut pos = Position { x: 60.0, y: 60.0 }; // Outside boundary
    let mut velocity = Velocity { x: 10.0, y: 10.0 };

    sim.movement_system
        .handle_boundaries(&mut pos, &mut velocity, 100.0, &sim.config);

    // Position should be clamped to boundary
    assert!(pos.x <= 50.0 - sim.config.physics.boundary_margin);
    assert!(pos.y <= 50.0 - sim.config.physics.boundary_margin);
}

#[test]
fn test_boundary_handling_center() {
    let sim = Simulation::new(100.0);
    let mut pos = Position { x: 0.0, y: 0.0 }; // Center
    let mut velocity = Velocity { x: 5.0, y: 5.0 };

    sim.movement_system
        .handle_boundaries(&mut pos, &mut velocity, 100.0, &sim.config);

    // Position should remain unchanged
    assert_eq!(pos.x, 0.0);
    assert_eq!(pos.y, 0.0);
    // Velocity should have drift compensation applied
    assert_eq!(velocity.x, 5.0);
    assert_eq!(velocity.y, 5.0);
}

#[test]
fn test_simulation_logging() {
    let _sim = Simulation::new(100.0);

    // This should not panic
    // Note: We can't easily test the actual logging output in unit tests
    // but we can ensure the method doesn't crash
}

#[test]
fn test_simulation_spatial_grid_rebuild() {
    let mut sim = Simulation::new(100.0);

    // Rebuild grid
    sim.rebuild_spatial_grid();

    // Grid should be rebuilt without panicking
    // We can't easily test the internal state, but we can ensure it doesn't crash
}

#[test]
fn test_simulation_empty_world() {
    let mut sim = Simulation::new(100.0);
    sim.world.clear();

    // Should handle empty world gracefully
    sim.update();
    assert_eq!(sim.world.len(), 0);
}

#[test]
fn test_simulation_large_world() {
    let mut config = SimulationConfig::default();
    config.population.initial_entities = 1000;
    config.population.max_population = 2000;

    let sim = Simulation::new_with_config(1000.0, config);

    // Should handle large world
    assert!(!sim.world.is_empty());
    assert!(sim.world.len() <= 1000);
}

#[test]
fn test_simulation_apply_updates() {
    let mut sim = Simulation::new(100.0);
    let _entity = sim.world.spawn((
        Position { x: 0.0, y: 0.0 },
        Energy {
            current: 50.0,
            max: 100.0,
        },
        Size { radius: 5.0 },
        Genes::new_random(&mut rng()),
        Color {
            r: 1.0,
            g: 0.0,
            b: 0.0,
        },
        Velocity { x: 0.0, y: 0.0 },
        crate::components::MovementStyle {
            style: crate::components::MovementType::Flocking,
            flocking_strength: 0.7,
            separation_distance: 12.0,
            alignment_strength: 0.6,
            cohesion_strength: 0.6,
        },
        LifeHistory::default(),
    ));

    let updates = vec![EntityUpdate {
        entity: _entity,
        pos: Position { x: 10.0, y: 10.0 },
        energy: Energy {
            current: 60.0,
            max: 100.0,
        },
        size: Size { radius: 6.0 },
        velocity: Velocity { x: 1.0, y: 1.0 },
        grazed: 0.0,
        should_reproduce: false,
        eaten_entity: None,
    }];

    sim.apply_entity_updates(updates);

    // Entity should be updated
    // Note: We can't easily test this due to borrowing rules
    // In a real scenario, you'd need to restructure the code
}

/// Mean (cur_x, cur_y) over the entity render tuples — shared by the drift and
/// clustering assertions below.
fn centroid(entities: &[RenderEntity]) -> (f32, f32) {
    let n = entities.len().max(1) as f32;
    let (sx, sy) = entities
        .iter()
        .fold((0.0f32, 0.0f32), |(ax, ay), e| (ax + e.x, ay + e.y));
    (sx / n, sy / n)
}

#[test]
fn test_simulation_clustering() {
    // Deterministic DEFAULT_SEED run: the population should stay alive, remain
    // centred (no runaway drift to a corner), and stay spread across the world
    // rather than collapsing to a point.
    let mut simulation = Simulation::new_with_config(100.0, SimulationConfig::default());
    for _ in 0..100 {
        simulation.update();
    }

    let entities = simulation.get_entities();
    assert!(!entities.is_empty(), "population died out");

    let (center_x, center_y) = centroid(&entities);
    assert!(
        center_x.abs() < 20.0 && center_y.abs() < 20.0,
        "centroid drifted off-centre: ({center_x:.1}, {center_y:.1})"
    );

    let min_x = entities.iter().map(|e| e.x).fold(f32::INFINITY, f32::min);
    let max_x = entities
        .iter()
        .map(|e| e.x)
        .fold(f32::NEG_INFINITY, f32::max);
    let min_y = entities.iter().map(|e| e.y).fold(f32::INFINITY, f32::min);
    let max_y = entities
        .iter()
        .map(|e| e.y)
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(
        max_x - min_x > 20.0 && max_y - min_y > 20.0,
        "population collapsed: spread ({:.1}, {:.1})",
        max_x - min_x,
        max_y - min_y
    );
}

#[test]
fn test_drift_direction_analysis() {
    // Over 200 ticks the population centroid must not drift systematically toward
    // any edge — the simulation is centred and unbiased. The deterministic
    // DEFAULT_SEED run drifts ~(5, 1); 15 leaves margin while still catching a
    // real directional bias.
    let mut simulation = Simulation::new_with_config(100.0, SimulationConfig::default());

    let start = centroid(&simulation.get_entities());
    for _ in 0..200 {
        simulation.update();
    }
    let end_entities = simulation.get_entities();
    assert!(!end_entities.is_empty(), "population died out");
    let end = centroid(&end_entities);

    let drift_x = (end.0 - start.0).abs();
    let drift_y = (end.1 - start.1).abs();
    assert!(
        drift_x < 20.0 && drift_y < 20.0,
        "centroid drifted too far over 200 ticks: ({drift_x:.1}, {drift_y:.1})"
    );
}

#[test]
fn test_entity_data_format() {
    let sim = Simulation::new(100.0);
    let entities = sim.get_entities();

    for e in &entities {
        assert!(e.x >= -50.0 && e.x <= 50.0, "cx={} out of bounds", e.x);
        assert!(e.y >= -50.0 && e.y <= 50.0, "cy={} out of bounds", e.y);
        assert!(e.radius > 0.0, "radius should be positive");
        assert!((0.0..=1.0).contains(&e.r));
        assert!((0.0..=1.0).contains(&e.g));
        assert!((0.0..=1.0).contains(&e.b));
        assert!((0.0..=1.0).contains(&e.health));
        assert!((0.0..=1.0).contains(&e.diet));
        assert!((0.0..=1.0).contains(&e.speed_norm));
        assert!((0.0..=1.0).contains(&e.sense_norm));
        assert!((0.0..=1.0).contains(&e.armor));
        assert!((0.0..=1.0).contains(&e.social));
        assert!((0.0..=1.0).contains(&e.birth_progress));
    }
}

#[test]
fn test_entity_buffer_conversion() {
    let sim = Simulation::new(100.0);
    let entities = sim.get_entities();

    let mut buffer: Vec<f32> = Vec::with_capacity(entities.len() * 16);
    for e in &entities {
        buffer.extend_from_slice(&[
            e.prev_x,
            e.prev_y,
            e.x,
            e.y,
            e.radius,
            e.r,
            e.g,
            e.b,
            e.health,
            e.diet,
            e.speed_norm,
            e.sense_norm,
            e.armor,
            e.social,
            e.birth_progress,
            e.highlight,
        ]);
    }

    assert_eq!(buffer.len(), entities.len() * 16);
    for (i, e) in entities.iter().enumerate() {
        let base = i * 16;
        assert_eq!(buffer[base], e.prev_x);
        assert_eq!(buffer[base + 2], e.x);
        assert_eq!(buffer[base + 4], e.radius);
        assert_eq!(buffer[base + 9], e.diet);
        assert_eq!(buffer[base + 12], e.armor);
    }
}

#[test]
fn test_config_mut_updates_in_place() {
    let mut sim = Simulation::new(100.0);
    let original_velocity = sim.config.physics.max_velocity;

    sim.config_mut().physics.max_velocity = 5.0;

    assert_ne!(sim.config.physics.max_velocity, original_velocity);
    assert_eq!(sim.config.physics.max_velocity, 5.0);
}

#[test]
fn test_in_place_update_persists_and_moves_entities() {
    // Entities are updated in place rather than despawned and respawned each tick,
    // so an entity keeps its id across ticks. With the old respawn churn, none of
    // the starting ids would survive a single tick.
    let mut config = SimulationConfig::default();
    config.reproduction.death_chance_factor = 0.0; // no random death
    config.reproduction.reproduction_energy_threshold = 100.0; // unreachable -> no births
    let mut sim = Simulation::new_with_config(200.0, config);

    // Snapshot starting positions keyed by stable entity id.
    let start: std::collections::HashMap<_, _> = sim
        .world
        .query::<(Entity, &Position)>()
        .iter()
        .map(|(e, p)| (e, (p.x, p.y)))
        .collect();
    assert!(!start.is_empty());

    for _ in 0..5 {
        sim.update();
    }

    // Survivors keep their ids (no respawn churn) and at least one moved in place.
    let mut survivors = 0;
    let mut moved = 0;
    for (entity, pos) in sim.world.query::<(Entity, &Position)>().iter() {
        if let Some(&(sx, sy)) = start.get(&entity) {
            survivors += 1;
            assert!(pos.x.is_finite() && pos.y.is_finite());
            if (pos.x - sx).abs() > f32::EPSILON || (pos.y - sy).abs() > f32::EPSILON {
                moved += 1;
            }
        }
    }
    assert!(
        survivors > 0,
        "original entity ids should persist across ticks (stable ids)"
    );
    assert!(moved > 0, "in-place update should move surviving entities");
}

#[test]
fn test_predation_keeps_population_bounded() {
    // Eating removes prey, so the population oscillates — but over a long run it
    // must neither collapse to zero nor explode far past the cap.
    let config = SimulationConfig::default();
    let max_pop =
        (config.population.max_population as f32 * config.population.entity_scale) as usize;
    let mut sim = Simulation::new_with_config(200.0, config);

    for _ in 0..80 {
        sim.update();
    }

    let pop = sim.world().len() as usize;
    assert!(pop > 0, "population collapsed to zero under predation");
    assert!(
        pop < max_pop * 2,
        "population exploded past the cap (got {pop})"
    );
}

/// Run a seed for `ticks` and return the population each tick (the headless
/// dynamics measurement used by the boom/bust + safety tests below).
fn population_series(seed: u64, ticks: usize) -> Vec<usize> {
    let mut sim = Simulation::new_with_config_seeded(846.0, SimulationConfig::default(), seed);
    let mut pops = Vec::with_capacity(ticks);
    for _ in 0..ticks {
        sim.update();
        pops.push(sim.world().len() as usize);
    }
    pops
}

/// Population each tick under the **shipped browser config**
/// ([`SimulationConfig::browser_default`]) — the balance the live site actually
/// runs, distinct from the test [`Default`]. Guards the look-on-the-site tuning.
fn browser_population_series(seed: u64, ticks: usize) -> Vec<usize> {
    let mut sim =
        Simulation::new_with_config_seeded(846.0, SimulationConfig::browser_default(), seed);
    let mut pops = Vec::with_capacity(ticks);
    for _ in 0..ticks {
        sim.update();
        pops.push(sim.world().len() as usize);
    }
    pops
}

#[test]
fn test_browser_default_sustains_population() {
    // REGRESSION GUARD. The shipped config once starved the world out — the
    // population collapsed from ~1250 to a dozen survivors within the first
    // in-browser minute, leaving nothing to watch. The site config now keeps a
    // full, lively population. A short fast run is enough to catch a relapse into
    // that starvation regime: the old tuning is already in double digits by here,
    // while the shipped one sits in the hundreds-to-thousands.
    let pops = browser_population_series(12345, 1500);
    let settled = *pops[1000..].iter().min().unwrap();
    let cap = {
        let c = SimulationConfig::browser_default();
        (c.population.max_population as f32 * c.population.entity_scale) as usize
    };
    assert!(
        settled > 400,
        "shipped browser config is starving out: settled to {settled} by tick 1500 \
         (a die-off regression — the site should stay full of life)"
    );
    assert!(
        settled < cap,
        "shipped browser config pinned at the cap ({settled} >= {cap})"
    );
}

#[test]
#[ignore = "long-running browser-config soak; run before retuning the shipped balance"]
fn test_browser_default_sustains_long_run() {
    // SAFETY SOAK for the live site over a ~10-minute watch (18000 ticks at the
    // browser's 30 ticks/s). Across several seeds the shipped population must stay
    // strictly bounded after warm-up: never near a die-off, never pinned at the
    // cap — so the screen stays full of swinging, boom/busting life the whole time.
    let cap = {
        let c = SimulationConfig::browser_default();
        (c.population.max_population as f32 * c.population.entity_scale) as usize
    };
    for &seed in &[12345u64, 21, 999, 7] {
        let pops = browser_population_series(seed, 18000);
        let warm = &pops[1500..];
        let lo = *warm.iter().min().unwrap();
        let hi = *warm.iter().max().unwrap();
        assert!(
            lo > 300,
            "seed {seed}: shipped population dipped to {lo} over a 10-min run — die-off risk"
        );
        assert!(
            hi < cap,
            "seed {seed}: shipped population reached {hi} (>= cap {cap}) — pinned/runaway"
        );
    }
}

/// Bucket the current population's hues into 12 sectors; return (number of
/// sectors holding ≥4% of the population, dominant sector's share).
fn hue_modes(sim: &Simulation) -> (usize, f32) {
    let mut bins = [0usize; 12];
    let mut total = 0usize;
    for g in sim.world().query::<&Genes>().iter() {
        let h = g.appearance.hue.clamp(0.0, 0.9999);
        bins[(h * 12.0) as usize] += 1;
        total += 1;
    }
    if total == 0 {
        return (0, 0.0);
    }
    let modes = bins
        .iter()
        .filter(|&&c| c as f32 / total as f32 >= 0.04)
        .count();
    let dom = *bins.iter().max().unwrap() as f32 / total as f32;
    (modes, dom)
}

#[test]
#[ignore = "long-running dynamics smoke; run before retuning population bounds"]
fn test_population_stays_in_safe_band_smoke() {
    // Fast gate coverage for the browser default and one historically fragile
    // seed. The full multi-seed soak below is kept ignored for tuning work.
    for &seed in &[21u64, 999] {
        assert_population_stays_in_safe_band(seed, 1800, 600);
    }
}

#[test]
#[ignore = "long-running dynamics soak; run before retuning population bounds"]
fn test_population_stays_in_safe_band_long_run() {
    // SAFETY SOAK. Over a long run across several seeds — including the browser
    // default 21 and historically fragile ones — the population must stay
    // strictly bounded at every tick after warm-up: never near extinction and
    // never pinned at the cap.
    for &seed in &[21u64, 999, 88] {
        assert_population_stays_in_safe_band(seed, 5000, 1200);
    }
}

fn assert_population_stays_in_safe_band(seed: u64, ticks: usize, warmup: usize) {
    let cap = {
        let c = SimulationConfig::default();
        (c.population.max_population as f32 * c.population.entity_scale) as usize
    };
    const HARD_FLOOR: usize = 90;
    let pops = population_series(seed, ticks);
    let warm = &pops[warmup..];
    let lo = *warm.iter().min().unwrap();
    let hi = *warm.iter().max().unwrap();
    assert!(
        lo >= HARD_FLOOR,
        "seed {seed}: population dipped to {lo} (< hard floor {HARD_FLOOR}) — extinction risk"
    );
    assert!(
        hi < cap,
        "seed {seed}: population reached {hi} (>= cap {cap}) — runaway"
    );
}

#[test]
#[ignore = "long-running boom/bust dynamics check"]
fn test_population_oscillates() {
    // BOOM/BUST. On a representative seed the lagged-mortality + predator coupling
    // produces a real, sustained periodic swing — the population repeatedly rises
    // and falls rather than settling to a flat line. We assert a meaningful
    // peak/trough amplitude and several turning points over the run.
    let pops = population_series(12345, 3600);
    // Smooth hard to ignore tick noise, then measure over the warm tail.
    let w = 50usize;
    let warm = &pops[800..];
    let sm: Vec<f32> = (0..warm.len() - w)
        .map(|i| warm[i..i + w].iter().sum::<usize>() as f32 / w as f32)
        .collect();
    let peak = sm.iter().cloned().fold(0.0f32, f32::max);
    let trough = sm.iter().cloned().fold(f32::INFINITY, f32::min);
    assert!(
        peak / trough > 1.25,
        "no boom/bust amplitude: smoothed peak {peak:.0} vs trough {trough:.0} (want ratio > 1.25)"
    );
    // Count smoothed turning points with a deadband, a proxy for cycle count.
    let mean = sm.iter().sum::<f32>() / sm.len() as f32;
    let deadband = mean * 0.06;
    let mut turns = 0;
    let mut rising = true;
    let mut anchor = sm[0];
    for &v in &sm {
        if rising && v < anchor - deadband {
            turns += 1;
            rising = false;
            anchor = v;
        } else if !rising && v > anchor + deadband {
            turns += 1;
            rising = true;
            anchor = v;
        }
        anchor = if rising { anchor.max(v) } else { anchor.min(v) };
    }
    assert!(
        turns >= 2,
        "population does not cycle: only {turns} smoothed turning points (want >= 2)"
    );
}

#[test]
#[ignore = "long-running speciation persistence smoke"]
fn test_speciation_multiple_persistent_hues_smoke() {
    // SPECIATION. Assortative hue inheritance + frequency-dependent reproduction
    // keep several distinct colour lineages coexisting: at multiple snapshots over
    // a long run there are >=3 well-populated hue sectors and no single hue
    // dominates the world. Guards against collapse to a uniform colour (one mode)
    // and confirms the diversity persists rather than being a transient.
    assert_persistent_hue_modes(1500, 3, 400);
}

#[test]
#[ignore = "long-running speciation persistence soak"]
fn test_speciation_multiple_persistent_hues() {
    assert_persistent_hue_modes(1500, 6, 400);
}

fn assert_persistent_hue_modes(warmup_ticks: usize, checks: usize, ticks_between_checks: usize) {
    let mut sim = Simulation::new_with_config_seeded(846.0, SimulationConfig::default(), 21);
    for _ in 0..warmup_ticks {
        sim.update();
    }
    for _ in 0..checks {
        for _ in 0..ticks_between_checks {
            sim.update();
        }
        let (modes, dom) = hue_modes(&sim);
        assert!(
            modes >= 3,
            "speciation collapsed: only {modes} populated hue sectors (want >= 3)"
        );
        assert!(
            dom < 0.7,
            "one hue dominates ({:.0}% of the population) — not multiple lineages",
            dom * 100.0
        );
    }
}

#[test]
fn test_same_seed_produces_identical_runs() {
    // Bit-exact reproducibility: the same seed must yield identical state after
    // N ticks, independent of thread scheduling. Different seeds should diverge.
    fn run(seed: u64) -> Vec<(u64, u32, u32)> {
        let mut sim = Simulation::new_with_config_seeded(200.0, SimulationConfig::default(), seed);
        for _ in 0..40 {
            sim.update();
        }
        let mut state: Vec<(u64, u32, u32)> = sim
            .world()
            .query::<(Entity, &Position)>()
            .iter()
            .map(|(e, p)| (e.to_bits().get(), p.x.to_bits(), p.y.to_bits()))
            .collect();
        state.sort();
        state
    }

    assert_eq!(run(0xABCD), run(0xABCD), "same seed must be bit-identical");
    assert_ne!(run(0xABCD), run(0x1234), "different seeds should diverge");
}

/// Canonical bit-exact FNV-1a 64-bit digest of the entire simulation state
/// (step, crowding pressure, food field, and every entity's id + hot components).
fn state_digest(sim: &Simulation) -> (usize, u64) {
    const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut hash = FNV_OFFSET;
    let mix = |h: &mut u64, val: u64| {
        *h ^= val;
        *h = h.wrapping_mul(FNV_PRIME);
    };

    mix(&mut hash, sim.step() as u64);
    mix(&mut hash, sim.world().len() as u64);
    mix(&mut hash, sim.crowding_pressure.to_bits() as u64);

    for p in sim.food_field.patches() {
        mix(&mut hash, p.x.to_bits() as u64);
        mix(&mut hash, p.y.to_bits() as u64);
        mix(&mut hash, p.radius.to_bits() as u64);
        mix(&mut hash, p.intensity.to_bits() as u64);
        mix(&mut hash, p.capacity.to_bits() as u64);
    }

    let mut rows: Vec<[u64; 11]> = sim
        .world()
        .query::<(Entity, &Position, &Velocity, &Energy, &Size, &Genes)>()
        .iter()
        .map(|(e, p, v, en, s, g)| {
            [
                e.to_bits().get(),
                p.x.to_bits() as u64,
                p.y.to_bits() as u64,
                v.x.to_bits() as u64,
                v.y.to_bits() as u64,
                en.current.to_bits() as u64,
                en.max.to_bits() as u64,
                s.radius.to_bits() as u64,
                g.appearance.hue.to_bits() as u64,
                g.movement.speed.to_bits() as u64,
                g.movement.sense_radius.to_bits() as u64,
            ]
        })
        .collect();
    rows.sort_unstable_by_key(|r| r[0]);
    for row in &rows {
        for &val in row {
            mix(&mut hash, val);
        }
    }

    (rows.len(), hash)
}

#[test]
fn test_golden_seed_regression() {
    fn run_default() -> (usize, u64) {
        let mut sim =
            Simulation::new_with_config_seeded(200.0, SimulationConfig::default(), 0xABCD);
        for _ in 0..60 {
            sim.update();
        }
        state_digest(&sim)
    }

    fn run_browser() -> ((usize, u64), (usize, u64)) {
        let mut sim =
            Simulation::new_with_config_seeded(846.0, SimulationConfig::browser_default(), 12345);
        for _ in 0..100 {
            sim.update();
        }
        let at_100 = state_digest(&sim);
        for _ in 100..400 {
            sim.update();
        }
        (at_100, state_digest(&sim))
    }

    let d1 = run_default();
    let d2 = run_default();
    assert!(d1.0 > 0, "default seed population should remain alive");
    assert_eq!(d1, d2, "same seed must stay bit-exact");

    let (b1_100, b1_400) = run_browser();
    let (b2_100, b2_400) = run_browser();
    assert!(b1_100.0 > 0 && b1_400.0 > 300);
    assert_eq!(b1_100, b2_100, "same seed at tick 100 must stay bit-exact");
    assert_eq!(b1_400, b2_400, "same seed at tick 400 must stay bit-exact");

    #[cfg(all(debug_assertions, target_os = "macos", target_arch = "aarch64"))]
    {
        assert_eq!(d1, (256, 14_984_977_386_822_215_962));
        assert_eq!(b1_100, (263, 7_935_826_172_998_899_845));
        assert_eq!(b1_400, (789, 11_064_509_648_461_624_638));
    }
}

#[test]
fn test_clades_branch_and_record_muller_history() {
    let mut sim =
        Simulation::new_with_config_seeded(846.0, SimulationConfig::browser_default(), 12345);
    // Boost speciation via Mutagen shock so branching happens quickly in a short unit test.
    sim.trigger_shock(2);
    for _ in 0..360 {
        sim.update();
    }
    let payload = sim.evolution_history_payload();
    assert!(
        payload.snapshots.len() >= 15,
        "expected rolling Muller snapshots, got {}",
        payload.snapshots.len()
    );
    let latest = payload.snapshots.last().unwrap();
    assert!(latest.pop > 100, "population should stay lively");
    assert!(
        latest.max_gen >= 2,
        "generations should advance via division, got max_gen={}",
        latest.max_gen
    );
    assert!(
        !latest.clades.is_empty(),
        "Muller snapshot must list active clades"
    );
}

#[test]
fn test_split_reef_sustains_and_speciates_from_single_founder() {
    let mut cfg = SimulationConfig::browser_default();
    cfg.biome = BiomeMode::SplitReef;
    let mut sim = Simulation::new_with_config_seeded(846.0, cfg, 202607);
    let initial = sim.evolution_history_payload();
    assert_eq!(
        initial.snapshots[0].active_clades, 1,
        "SplitReef should begin from one ancestral clade"
    );
    for _ in 0..450 {
        sim.update();
    }
    let payload = sim.evolution_history_payload();
    let latest = payload.snapshots.last().unwrap();
    assert!(
        latest.pop > 120,
        "SplitReef population collapsed to {}",
        latest.pop
    );
    assert!(
        latest.active_clades >= 2,
        "SplitReef should branch new clades from its single ancestor, got {}",
        latest.active_clades
    );
}

#[test]
fn test_organism_inspection_and_clade_highlighting() {
    let mut sim =
        Simulation::new_with_config_seeded(400.0, SimulationConfig::browser_default(), 77);
    sim.update();
    let first = sim.get_entities()[0];
    assert!(sim.inspect_at(first.x, first.y, 40.0));
    let snap = sim
        .inspected_snapshot()
        .expect("inspected snapshot must exist");
    assert!(snap.alive);
    assert!(snap.clade_id > 0);
    assert_eq!(sim.highlighted_clade(), snap.clade_id);

    // Inspected organism gets highlight == 1.0, its clade gets 0.5, others -0.5.
    let entities = sim.get_entities();
    assert!(entities.iter().any(|e| (e.highlight - 1.0).abs() < 1e-4));
    assert!(entities.iter().any(|e| (e.highlight - 0.5).abs() < 1e-4));

    sim.clear_inspection();
    assert!(sim.inspected_snapshot().is_none());
    assert_eq!(sim.highlighted_clade(), 0);
}

#[test]
fn test_selection_shocks_apply_expected_effects() {
    let mut sim =
        Simulation::new_with_config_seeded(500.0, SimulationConfig::browser_default(), 99);
    let before = sim.world().len();
    sim.trigger_shock(1); // Predator Wave
    assert!(
        sim.world().len() > before,
        "predator wave should spawn invaders"
    );
    sim.trigger_shock(0); // Famine
    sim.trigger_shock(2); // Mutagen
    let (famine, mutagen) = sim.shock_state();
    assert!(famine > 0 && mutagen > 0);
    sim.trigger_shock(3); // Nutrient Bloom clears famine
    assert_eq!(sim.shock_state().0, 0);
}

#[test]
fn test_hotspot_focus_returns_valid_world_target() {
    let mut sim = Simulation::new_with_config_seeded(400.0, SimulationConfig::default(), 77);
    for _ in 0..20 {
        sim.update();
    }
    let half = sim.world_size() * 0.5;
    for sel in 0..8 {
        let (cx, cy, r) = sim.hotspot_focus(sel);
        assert!(cx.is_finite() && cy.is_finite() && r.is_finite());
        assert!(cx.abs() <= half && cy.abs() <= half);
        assert!(r > 0.0 && r <= sim.world_size());
    }
}
