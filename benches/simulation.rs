use criterion::{criterion_group, criterion_main, BatchSize, Criterion};
use evo::components::{Energy, Position, Size, Velocity};
use evo::config::SimulationConfig;
use evo::genes::Genes;
use evo::simulation::rng::{mix_seed, FastRng};
use evo::simulation::Simulation;
use evo::systems::{EntityContext, InteractionSystem, MovementSystem, NeighborId, System};
use hecs::Entity;
use rand::SeedableRng;
use rayon::prelude::*;
use std::hint::black_box;

const BENCH_WORLD_SIZE: f32 = 846.0;
const BENCH_SEED: u64 = 12345;

fn make_sim(warmup_ticks: u32) -> Simulation {
    let mut sim = Simulation::new_with_config_seeded(
        BENCH_WORLD_SIZE,
        SimulationConfig::browser_default(),
        BENCH_SEED,
    );
    for _ in 0..warmup_ticks {
        sim.update();
    }
    sim.rebuild_spatial_grid();
    sim
}

struct SnapshotEntity {
    entity: Entity,
    pos: Position,
    energy: Energy,
    size: Size,
    genes: Genes,
    velocity: Velocity,
    nearby: Vec<NeighborId>,
}

fn collect_snapshot(sim: &Simulation) -> Vec<SnapshotEntity> {
    sim.world()
        .query::<(Entity, &Position, &Energy, &Size, &Genes, &Velocity)>()
        .iter()
        .filter(|(_, _, energy, _, _, _)| energy.current > 0.0)
        .map(
            |(entity, pos, energy, size, genes, velocity)| SnapshotEntity {
                entity,
                pos: pos.clone(),
                energy: energy.clone(),
                size: size.clone(),
                genes: genes.clone(),
                velocity: velocity.clone(),
                nearby: sim.get_nearby_entities_for_entity(pos, genes),
            },
        )
        .collect()
}

fn bench_spatial_grid_rebuild(c: &mut Criterion) {
    let mut sim = make_sim(0);
    c.bench_function("spatial_grid_rebuild", |b| {
        b.iter(|| {
            sim.rebuild_spatial_grid();
            black_box(sim.neighbor_cache().len());
        });
    });
}

fn bench_neighbor_lookup(c: &mut Criterion) {
    let sim = make_sim(0);
    let queries: Vec<(Position, Genes)> = sim
        .world()
        .query::<(&Position, &Genes)>()
        .iter()
        .map(|(p, g)| (p.clone(), g.clone()))
        .collect();

    c.bench_function("neighbor_lookup", |b| {
        b.iter(|| {
            let count: usize = queries
                .par_chunks(64)
                .map(|chunk| {
                    let mut scored = Vec::with_capacity(64);
                    let mut out = Vec::with_capacity(20);
                    let mut total = 0;
                    for (pos, genes) in chunk {
                        sim.collect_nearby_entities_into(pos, genes, &mut scored, &mut out);
                        total += out.len();
                    }
                    total
                })
                .sum();
            black_box(count);
        });
    });
}

fn bench_movement(c: &mut Criterion) {
    let sim = make_sim(0);
    let snapshot = collect_snapshot(&sim);
    let movement = MovementSystem;
    let density = sim.calculate_population_density();
    let pressure = sim.crowding_pressure();
    let step = sim.step() as u64;

    c.bench_function("movement", |b| {
        b.iter(|| {
            let checksum: f32 = snapshot
                .par_chunks(64)
                .map(|chunk| {
                    let mut acc = 0.0f32;
                    for e in chunk {
                        let mut ctx = EntityContext {
                            genes: &e.genes,
                            pos: &e.pos,
                            size: &e.size,
                            nearby_entities: &e.nearby,
                            cache: sim.neighbor_cache(),
                            particle_matrix: sim.particle_matrix(),
                            food_field: sim.food_field(),
                            config: sim.config(),
                            world_size: sim.world_size(),
                            flow_phase: 0.0,
                            population_density: density,
                            crowding_pressure: pressure,
                            energy_max: e.energy.max,
                            age: 0,
                            max_age: 1200,
                            clade_id: 1,
                            famine_scale: 1.0,
                            new_pos: e.pos.clone(),
                            new_velocity: e.velocity.clone(),
                            new_energy: e.energy.current,
                            grazed: 0.0,
                            should_reproduce: false,
                            eaten_entity: None,
                            rng: FastRng::seed_from_u64(mix_seed(
                                sim.seed(),
                                e.entity.to_bits().get(),
                                step,
                            )),
                        };
                        movement.run(&mut ctx);
                        acc += ctx.new_pos.x + ctx.new_pos.y;
                    }
                    acc
                })
                .sum();
            black_box(checksum);
        });
    });
}

fn bench_interaction(c: &mut Criterion) {
    let sim = make_sim(0);
    let snapshot = collect_snapshot(&sim);
    let interaction = InteractionSystem;
    let density = sim.calculate_population_density();
    let pressure = sim.crowding_pressure();
    let step = sim.step() as u64;

    c.bench_function("interaction", |b| {
        b.iter(|| {
            let eaten_count: usize = snapshot
                .par_chunks(64)
                .map(|chunk| {
                    let mut eaten = 0usize;
                    for e in chunk {
                        let mut ctx = EntityContext {
                            genes: &e.genes,
                            pos: &e.pos,
                            size: &e.size,
                            nearby_entities: &e.nearby,
                            cache: sim.neighbor_cache(),
                            particle_matrix: sim.particle_matrix(),
                            food_field: sim.food_field(),
                            config: sim.config(),
                            world_size: sim.world_size(),
                            flow_phase: 0.0,
                            population_density: density,
                            crowding_pressure: pressure,
                            energy_max: e.energy.max,
                            age: 0,
                            max_age: 1200,
                            clade_id: 1,
                            famine_scale: 1.0,
                            new_pos: e.pos.clone(),
                            new_velocity: e.velocity.clone(),
                            new_energy: e.energy.current,
                            grazed: 0.0,
                            should_reproduce: false,
                            eaten_entity: None,
                            rng: FastRng::seed_from_u64(mix_seed(
                                sim.seed(),
                                e.entity.to_bits().get(),
                                step,
                            )),
                        };
                        interaction.run(&mut ctx);
                        eaten += usize::from(ctx.eaten_entity.is_some());
                    }
                    eaten
                })
                .sum();
            black_box(eaten_count);
        });
    });
}

fn bench_full_tick(c: &mut Criterion) {
    c.bench_function("full_tick", |b| {
        b.iter_batched(
            || {
                Simulation::new_with_config_seeded(
                    BENCH_WORLD_SIZE,
                    SimulationConfig::browser_default(),
                    BENCH_SEED,
                )
            },
            |mut sim| {
                sim.update();
                black_box(sim.world().len());
            },
            BatchSize::SmallInput,
        );
    });
}

criterion_group!(
    benches,
    bench_spatial_grid_rebuild,
    bench_neighbor_lookup,
    bench_movement,
    bench_interaction,
    bench_full_tick,
);
criterion_main!(benches);
