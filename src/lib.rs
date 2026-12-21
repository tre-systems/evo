//! Evo — Evo-Devo & Neuroevolution Artificial Life Simulation (Rust + WASM + WebGPU).
//!
//! Organisms develop from bilateral cellular body-plan genomes and are driven
//! strictly by evolvable continuous-time recurrent neural networks (CTRNNs)
//! with zero hardcoded steering, hunting, or evasion AI.

use wasm_bindgen::prelude::*;

pub mod brain;
pub mod config;
pub mod genes;
pub mod habitat;
pub mod simulation;

#[cfg(target_arch = "wasm32")]
mod web;

pub use wasm_bindgen_rayon::init_thread_pool;

const FLOATS_PER_CELL: usize = 16;
const FLOATS_PER_BOND: usize = 8;
const FLOATS_PER_ROCK: usize = 4;
const FLOATS_PER_NUTRIENT: usize = 4;
const FLOATS_PER_EFFECT: usize = 8;

#[wasm_bindgen]
pub struct WebSimulation {
    simulation: simulation::Simulation,
    seed: u64,
    cell_buffer: Vec<f32>,
    bond_buffer: Vec<f32>,
    rock_buffer: Vec<f32>,
    nutrient_buffer: Vec<f32>,
    effect_buffer: Vec<f32>,
}

#[wasm_bindgen]
impl WebSimulation {
    #[wasm_bindgen(constructor)]
    pub fn new(world_size: f32, config_json: &str) -> Result<WebSimulation, JsValue> {
        let seed = js_sys::Date::now() as u64;
        Self::build(world_size, config_json, seed, None)
    }

    pub fn with_seed(
        world_size: f32,
        config_json: &str,
        seed: f64,
    ) -> Result<WebSimulation, JsValue> {
        Self::build(world_size, config_json, seed as u64, None)
    }

    /// Construct with explicit `seed` and `habitat_mode`
    /// (`0`=TidalPool, `1`=AbyssalGradient, `2`=OpenPelagic, `3`=PrimordialSoup).
    pub fn with_seed_and_habitat(
        world_size: f32,
        config_json: &str,
        seed: f64,
        habitat_mode: u32,
    ) -> Result<WebSimulation, JsValue> {
        Self::build(
            world_size,
            config_json,
            seed as u64,
            Some(config::HabitatMode::from_u32(habitat_mode)),
        )
    }

    pub fn get_seed(&self) -> f64 {
        self.seed as f64
    }

    pub fn get_habitat_mode(&self) -> u32 {
        self.simulation.config().habitat.as_u32()
    }

    pub fn get_world_size(&self) -> f32 {
        self.simulation.world_size()
    }

    pub fn get_step(&self) -> u32 {
        self.simulation.step()
    }

    pub fn get_max_generation(&self) -> u32 {
        self.simulation.max_generation()
    }

    pub fn get_organism_count(&self) -> u32 {
        self.simulation.organism_count() as u32
    }

    pub fn update(&mut self) {
        self.simulation.update();
    }

    /// Advance up to `steps` simulation ticks in one JS↔WASM boundary crossing
    /// (powers crisp time-warp and `+25 Gen` chunked hyper-lapse bursts).
    pub fn step_many(&mut self, steps: u32) {
        for _ in 0..steps.min(180) {
            self.simulation.update();
        }
    }

    /// Rebuild both the per-cell and cytoplasmic-bond GPU buffers in one pass.
    pub fn sync_render_buffers(&mut self) {
        let (cells, bonds) = self.simulation.build_render_geometry();

        self.cell_buffer.clear();
        self.cell_buffer.reserve(cells.len() * FLOATS_PER_CELL);
        for c in cells {
            self.cell_buffer.push(c.prev_x);
            self.cell_buffer.push(c.prev_y);
            self.cell_buffer.push(c.x);
            self.cell_buffer.push(c.y);
            self.cell_buffer.push(c.radius);
            self.cell_buffer.push(c.r);
            self.cell_buffer.push(c.g);
            self.cell_buffer.push(c.b);
            self.cell_buffer.push(c.cell_type);
            self.cell_buffer.push(c.world_angle);
            self.cell_buffer.push(c.health);
            self.cell_buffer.push(c.neural_activity);
            self.cell_buffer.push(c.phase_drive);
            self.cell_buffer.push(c.birth_progress);
            self.cell_buffer.push(c.highlight);
            self.cell_buffer.push(c.ancestor_flag);
        }

        self.bond_buffer.clear();
        self.bond_buffer.reserve(bonds.len() * FLOATS_PER_BOND);
        for b in bonds {
            self.bond_buffer.push(b.x0);
            self.bond_buffer.push(b.y0);
            self.bond_buffer.push(b.x1);
            self.bond_buffer.push(b.y1);
            self.bond_buffer.push(b.r);
            self.bond_buffer.push(b.g);
            self.bond_buffer.push(b.b);
            self.bond_buffer.push(b.width_highlight);
        }

        let rocks = self.simulation.get_rocks();
        self.rock_buffer.clear();
        self.rock_buffer.reserve(rocks.len() * FLOATS_PER_ROCK);
        for r in rocks {
            self.rock_buffer.push(r.x);
            self.rock_buffer.push(r.y);
            self.rock_buffer.push(r.radius);
            self.rock_buffer.push(r.seed);
        }

        let nutrients = self.simulation.get_nutrients();
        self.nutrient_buffer.clear();
        self.nutrient_buffer
            .reserve(nutrients.len() * FLOATS_PER_NUTRIENT);
        for n in nutrients {
            self.nutrient_buffer.push(n.x);
            self.nutrient_buffer.push(n.y);
            self.nutrient_buffer.push(n.radius);
            self.nutrient_buffer.push(n.kind_energy);
        }

        let effects = self.simulation.get_effects();
        self.effect_buffer.clear();
        self.effect_buffer
            .reserve(effects.len() * FLOATS_PER_EFFECT);
        for (x, y, ax, ay, life, step, kind, hue) in effects {
            self.effect_buffer.push(x);
            self.effect_buffer.push(y);
            self.effect_buffer.push(ax);
            self.effect_buffer.push(ay);
            self.effect_buffer.push(life);
            self.effect_buffer.push(step);
            self.effect_buffer.push(kind);
            self.effect_buffer.push(hue);
        }
    }

    pub fn cell_buffer_ptr(&self) -> *const f32 {
        self.cell_buffer.as_ptr()
    }
    pub fn cell_count(&self) -> u32 {
        (self.cell_buffer.len() / FLOATS_PER_CELL) as u32
    }

    pub fn bond_buffer_ptr(&self) -> *const f32 {
        self.bond_buffer.as_ptr()
    }
    pub fn bond_count(&self) -> u32 {
        (self.bond_buffer.len() / FLOATS_PER_BOND) as u32
    }

    pub fn rock_buffer_ptr(&self) -> *const f32 {
        self.rock_buffer.as_ptr()
    }
    pub fn rock_count(&self) -> u32 {
        (self.rock_buffer.len() / FLOATS_PER_ROCK) as u32
    }

    pub fn nutrient_buffer_ptr(&self) -> *const f32 {
        self.nutrient_buffer.as_ptr()
    }
    pub fn nutrient_count(&self) -> u32 {
        (self.nutrient_buffer.len() / FLOATS_PER_NUTRIENT) as u32
    }

    pub fn effect_buffer_ptr(&self) -> *const f32 {
        self.effect_buffer.as_ptr()
    }
    pub fn effect_count(&self) -> u32 {
        (self.effect_buffer.len() / FLOATS_PER_EFFECT) as u32
    }

    pub fn get_view_focus(&self) -> Vec<f32> {
        let (cx, cy, r) = self.simulation.view_focus();
        vec![cx, cy, r]
    }

    pub fn get_hotspot_focus(&self, selector: u32) -> Vec<f32> {
        let (cx, cy, r) = self.simulation.hotspot_focus(selector);
        vec![cx, cy, r]
    }

    pub fn update_param(&mut self, param: SimParam, value: f32) {
        let cfg = self.simulation.config_mut();
        match param {
            SimParam::Sunlight => cfg.sunlight = value.clamp(0.0, 2.5),
            SimParam::Nutrients => cfg.nutrients = value.clamp(0.1, 2.5),
            SimParam::MutationScale => cfg.mutation_scale = value.clamp(0.2, 3.0),
            SimParam::Metabolism => cfg.metabolism = value.clamp(0.4, 2.0),
            SimParam::Predation => cfg.predation = value.clamp(0.2, 2.5),
            SimParam::CurrentStrength => cfg.current_strength = value.clamp(0.0, 2.0),
        }
    }

    pub fn drop_food(&mut self, x: f32, y: f32) {
        self.simulation.drop_food(x, y);
    }

    pub fn bloom_at(&mut self, x: f32, y: f32, count: u32) {
        self.simulation.bloom_at(x, y, count);
    }

    pub fn cull(&mut self, fraction: f32) {
        self.simulation.cull(fraction);
    }

    pub fn reintroduce_ancestors(&mut self, count: u32) -> u32 {
        self.simulation.reintroduce_ancestors(count)
    }

    pub fn trigger_shock(&mut self, kind: u32) {
        self.simulation.trigger_shock(kind);
    }

    pub fn get_shock_state(&self) -> Vec<u32> {
        let (s, m) = self.simulation.shock_state();
        vec![s, m]
    }

    pub fn inspect_at(&mut self, x: f32, y: f32, max_radius: f32) -> bool {
        self.simulation.inspect_at(x, y, max_radius)
    }

    pub fn clear_inspection(&mut self) {
        self.simulation.clear_inspection();
    }

    pub fn set_highlighted_clade(&mut self, clade_id: u32) {
        self.simulation.set_highlighted_clade(clade_id);
    }

    pub fn get_highlighted_clade(&self) -> u32 {
        self.simulation.highlighted_clade()
    }

    pub fn get_selected_position(&self) -> Vec<f32> {
        match self.simulation.selected_position() {
            Some((x, y)) => vec![x, y],
            None => Vec::new(),
        }
    }

    pub fn get_inspected_json(&self) -> String {
        match self.simulation.inspected_specimen() {
            Some(spec) => serde_json::to_string(&spec).unwrap_or_default(),
            None => String::new(),
        }
    }

    pub fn get_evolution_json(&self) -> String {
        let payload = self.simulation.evolution_payload();
        serde_json::to_string(&payload).unwrap_or_default()
    }

    pub fn audio_features(&mut self) -> Vec<f32> {
        self.simulation.audio_features()
    }
}

impl WebSimulation {
    fn build(
        world_size: f32,
        config_json: &str,
        seed: u64,
        habitat_override: Option<config::HabitatMode>,
    ) -> Result<WebSimulation, JsValue> {
        let mut config: config::SimulationConfig = if config_json.trim().is_empty() {
            config::SimulationConfig::browser_default()
        } else {
            serde_json::from_str(config_json)
                .map_err(|e| JsValue::from_str(&format!("Config parse error: {e}")))?
        };
        if let Some(h) = habitat_override {
            config.habitat = h;
        }
        let simulation = simulation::Simulation::new_with_config_seeded(world_size, config, seed);
        Ok(WebSimulation {
            simulation,
            seed,
            cell_buffer: Vec::with_capacity(24_000),
            bond_buffer: Vec::with_capacity(12_000),
            rock_buffer: Vec::with_capacity(64),
            nutrient_buffer: Vec::with_capacity(1_600),
            effect_buffer: Vec::with_capacity(3_000),
        })
    }
}

#[wasm_bindgen]
pub fn init_panic_hook() {
    console_error_panic_hook::set_once();
}

#[wasm_bindgen]
pub enum SimParam {
    Sunlight,
    Nutrients,
    MutationScale,
    Metabolism,
    Predation,
    CurrentStrength,
}
