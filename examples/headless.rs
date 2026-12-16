//! Headless deterministic runner for timing and profiling the simulation core.
//!
//! Usage:
//!   cargo run --release --example headless [-- --ticks 500 --seed 12345 --world-size 846]

use evo::config::SimulationConfig;
use evo::simulation::Simulation;
use evo::stats::SimulationStats;
use std::env;
use std::time::Instant;

struct Args {
    ticks: u32,
    seed: u64,
    world_size: f32,
    use_default_config: bool,
}

fn parse_args() -> Args {
    let mut args = Args {
        ticks: 500,
        seed: 12345,
        world_size: 846.0,
        use_default_config: false,
    };
    let mut it = env::args().skip(1);
    while let Some(flag) = it.next() {
        match flag.as_str() {
            "--ticks" => {
                if let Some(v) = it.next().and_then(|s| s.parse().ok()) {
                    args.ticks = v;
                }
            }
            "--seed" => {
                if let Some(v) = it.next().and_then(|s| s.parse().ok()) {
                    args.seed = v;
                }
            }
            "--world-size" => {
                if let Some(v) = it.next().and_then(|s| s.parse().ok()) {
                    args.world_size = v;
                }
            }
            "--default-config" => args.use_default_config = true,
            _ => {}
        }
    }
    args
}

fn position_checksum(sim: &Simulation) -> u64 {
    let mut items: Vec<(u64, u32, u32)> = sim
        .world()
        .query::<(hecs::Entity, &evo::components::Position)>()
        .iter()
        .map(|(e, p)| (e.to_bits().get(), p.x.to_bits(), p.y.to_bits()))
        .collect();
    items.sort_unstable();
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for (id, xb, yb) in items {
        for v in [id, xb as u64, yb as u64] {
            h ^= v;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    h
}

fn main() {
    let args = parse_args();
    let config = if args.use_default_config {
        SimulationConfig::default()
    } else {
        SimulationConfig::browser_default()
    };

    let mut sim = Simulation::new_with_config_seeded(args.world_size, config, args.seed);
    let initial_pop = sim.world().len();

    let start = Instant::now();
    for _ in 0..args.ticks {
        sim.update();
    }
    let elapsed = start.elapsed();

    let total_ms = elapsed.as_secs_f64() * 1000.0;
    let ms_per_tick = total_ms / args.ticks.max(1) as f64;
    let ticks_per_sec = args.ticks as f64 / elapsed.as_secs_f64().max(1e-9);
    let stats = SimulationStats::from_world(
        sim.world(),
        sim.config().population.max_population as f32,
        sim.config().population.entity_scale,
    );

    println!(
        "headless: seed={} ticks={} world_size={:.0} initial_pop={} final_pop={}",
        args.seed,
        args.ticks,
        args.world_size,
        initial_pop,
        sim.world().len()
    );
    println!(
        "timing: total={total_ms:.2}ms per_tick={ms_per_tick:.3}ms throughput={ticks_per_sec:.1} ticks/s"
    );
    println!("{}", stats.format_detailed(sim.step()));
    println!("checksum: {:#018x}", position_checksum(&sim));
}
