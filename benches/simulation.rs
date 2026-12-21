use criterion::{criterion_group, criterion_main, Criterion};
use evo::config::SimulationConfig;
use evo::simulation::Simulation;
use std::hint::black_box;

fn bench_simulation_tick(c: &mut Criterion) {
    let mut sim =
        Simulation::new_with_config_seeded(800.0, SimulationConfig::browser_default(), 42);
    for _ in 0..200 {
        sim.update();
    }
    c.bench_function("evo_devo_tick", |b| {
        b.iter(|| {
            sim.update();
            black_box(sim.organism_count());
        });
    });
}

criterion_group!(benches, bench_simulation_tick);
criterion_main!(benches);
