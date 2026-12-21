//! Headless Evo-Devo evolution runner for rapid profiling & soak experiments.
//!
//! Usage: `cargo run --release --example headless -- [ticks] [seed] [habitat]`

use evo::config::{HabitatMode, SimulationConfig};
use evo::simulation::Simulation;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let ticks: u32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(3000);
    let seed: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(12345);
    let habitat = args
        .get(3)
        .and_then(|s| s.parse::<u32>().ok())
        .map(HabitatMode::from_u32)
        .unwrap_or(HabitatMode::TidalPool);

    let mut cfg = SimulationConfig::browser_default();
    cfg.habitat = habitat;
    let mut sim = Simulation::new_with_config_seeded(800.0, cfg, seed);

    let start = Instant::now();
    for t in 1..=ticks {
        sim.update();
        if t % 500 == 0 || t == ticks {
            let payload = sim.evolution_payload();
            if let Some(last) = payload.snapshots.last() {
                println!(
                    "tick={t:5} pop={:3} gen={:3} clades={:2} cells={:.2} photo={:2.0}% flag={:2.0}% eye={:2.0}% jaw={:2.0}% armor={:2.0}% syn={:.1}",
                    last.pop,
                    last.max_gen,
                    last.active_clades,
                    last.mean_cells,
                    last.photo_share * 100.0,
                    last.flagellum_share * 100.0,
                    last.eye_share * 100.0,
                    last.jaw_share * 100.0,
                    last.armor_share * 100.0,
                    last.mean_synapses,
                );
            }
        }
    }
    let elapsed = start.elapsed();
    println!(
        "Done in {:.2}s ({:.2} ms/tick)",
        elapsed.as_secs_f64(),
        elapsed.as_secs_f64() * 1000.0 / ticks.max(1) as f64
    );
}
