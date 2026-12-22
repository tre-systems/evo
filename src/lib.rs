//! Evo — Evo-Devo & Neuroevolution Artificial Life Simulation (Rust + WASM + WebGPU).
//!
//! Organisms develop from bilateral cellular body-plan genomes and are driven
//! strictly by evolvable continuous-time recurrent neural networks (CTRNNs)
//! with zero hardcoded steering, hunting, or evasion AI.

use config::{sanitize_f32, MAX_WORLD_SIZE, MIN_WORLD_SIZE};
use wasm_bindgen::prelude::*;

pub mod brain;
pub mod config;
pub mod genes;
pub mod habitat;
pub mod simulation;

#[cfg(target_arch = "wasm32")]
mod web;

pub use wasm_bindgen_rayon::init_thread_pool;

use simulation::{
    FLOATS_PER_BODY, FLOATS_PER_BOND, FLOATS_PER_CELL, FLOATS_PER_EFFECT, FLOATS_PER_NUTRIENT,
    FLOATS_PER_ROCK,
};

/// Convert a JS `f64` seed cleanly into a `u64` (note: JS `Number` retains 53 bits of precision).
fn sanitize_seed(seed: f64) -> u64 {
    if !seed.is_finite() || seed < 0.0 {
        simulation::rng::DEFAULT_SEED
    } else {
        seed.min(u64::MAX as f64) as u64
    }
}

fn log_serialize_error(context: &str, err: &serde_json::Error) {
    #[cfg(target_arch = "wasm32")]
    web_sys::console::error_1(&JsValue::from_str(&format!("{context}: {err}")));
    #[cfg(not(target_arch = "wasm32"))]
    eprintln!("{context}: {err}");
}

#[wasm_bindgen]
pub struct WebSimulation {
    simulation: simulation::Simulation,
    seed: u64,
    cell_buffer: Vec<f32>,
    body_buffer: Vec<f32>,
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
        Self::build(world_size, config_json, sanitize_seed(seed), None)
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
            sanitize_seed(seed),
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

    /// Rebuild all GPU render buffers directly in place with zero intermediate allocations.
    pub fn sync_render_buffers(&mut self) {
        self.simulation
            .write_render_geometry_into(&mut self.cell_buffer, &mut self.bond_buffer);
        self.simulation.write_bodies_into(&mut self.body_buffer);
        self.simulation.write_rocks_into(&mut self.rock_buffer);
        self.simulation
            .write_nutrients_into(&mut self.nutrient_buffer);
        self.simulation.write_effects_into(&mut self.effect_buffer);
    }

    pub fn cell_buffer_ptr(&self) -> *const f32 {
        self.cell_buffer.as_ptr()
    }
    pub fn cell_count(&self) -> u32 {
        (self.cell_buffer.len() / FLOATS_PER_CELL) as u32
    }

    pub fn body_buffer_ptr(&self) -> *const f32 {
        self.body_buffer.as_ptr()
    }
    pub fn body_count(&self) -> u32 {
        (self.body_buffer.len() / FLOATS_PER_BODY) as u32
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

    /// Export up to 4 hydrothermal vents as 16 floats (`4 × [x, y, strength, phase]`, zero-padded).
    pub fn get_vents(&self) -> Vec<f32> {
        self.simulation.get_vents()
    }

    pub fn update_param(&mut self, param: SimParam, value: f32) {
        let cfg = self.simulation.config_mut();
        match param {
            SimParam::Sunlight => cfg.sunlight = sanitize_f32(value, 0.0, 2.5, cfg.sunlight),
            SimParam::Nutrients => cfg.nutrients = sanitize_f32(value, 0.1, 2.5, cfg.nutrients),
            SimParam::MutationScale => {
                cfg.mutation_scale = sanitize_f32(value, 0.2, 3.0, cfg.mutation_scale)
            }
            SimParam::Metabolism => cfg.metabolism = sanitize_f32(value, 0.4, 2.0, cfg.metabolism),
            SimParam::Predation => cfg.predation = sanitize_f32(value, 0.2, 2.5, cfg.predation),
            SimParam::CurrentStrength => {
                cfg.current_strength = sanitize_f32(value, 0.0, 2.0, cfg.current_strength)
            }
        }
    }

    pub fn drop_food(&mut self, x: f32, y: f32) {
        let half = self.simulation.world_size() * 0.5;
        self.simulation.drop_food(
            sanitize_f32(x, -half, half, 0.0),
            sanitize_f32(y, -half, half, 0.0),
        );
    }

    pub fn bloom_at(&mut self, x: f32, y: f32, count: u32) {
        let half = self.simulation.world_size() * 0.5;
        self.simulation.bloom_at(
            sanitize_f32(x, -half, half, 0.0),
            sanitize_f32(y, -half, half, 0.0),
            count,
        );
    }

    pub fn cull(&mut self, fraction: f32) {
        self.simulation.cull(sanitize_f32(fraction, 0.0, 0.85, 0.0));
    }

    pub fn reintroduce_ancestors(&mut self, count: u32) -> u32 {
        self.simulation.reintroduce_ancestors(count)
    }

    pub fn trigger_shock(&mut self, kind: u32) {
        self.simulation.trigger_shock(kind);
    }

    /// How dark the natural day is, `0.0` (noon) to `1.0` (midnight).
    pub fn get_night(&self) -> f32 {
        self.simulation.night()
    }

    pub fn get_shock_state(&self) -> Vec<u32> {
        let (s, m) = self.simulation.shock_state();
        vec![s, m]
    }

    pub fn inspect_at(&mut self, x: f32, y: f32, max_radius: f32) -> bool {
        if !x.is_finite() || !y.is_finite() || !max_radius.is_finite() {
            return false;
        }
        let half = self.simulation.world_size() * 0.5;
        self.simulation.inspect_at(
            x.clamp(-half, half),
            y.clamp(-half, half),
            max_radius.clamp(0.0, self.simulation.world_size()),
        )
    }

    /// JSON hover label for the creature under a world point (empty string when none).
    pub fn peek_at(&self, x: f32, y: f32, max_radius: f32) -> String {
        if !x.is_finite() || !y.is_finite() || !max_radius.is_finite() {
            return String::new();
        }
        self.simulation
            .peek_at(x, y, max_radius.max(0.0))
            .and_then(|label| serde_json::to_string(&label).ok())
            .unwrap_or_default()
    }

    /// Living creatures for the soundscape (9 floats each; see `Simulation::chorus`).
    pub fn get_chorus(&self) -> Vec<f32> {
        self.simulation.chorus()
    }

    /// Light a creature up while its note sounds (presentation only).
    pub fn sing(&mut self, id: u32, strength: f32) {
        self.simulation.sing(id, strength);
    }

    pub fn fade_voices(&mut self, dt: f32) {
        self.simulation.fade_voices(dt);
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
            Some(spec) => match serde_json::to_string(&spec) {
                Ok(json) => json,
                Err(e) => {
                    log_serialize_error("Specimen serialize error", &e);
                    "{\"error\":\"serialize_failed\"}".to_string()
                }
            },
            None => String::new(),
        }
    }

    pub fn get_evolution_json(&self) -> String {
        let payload = self.simulation.evolution_payload();
        match serde_json::to_string(&payload) {
            Ok(json) => json,
            Err(e) => {
                log_serialize_error("Evolution serialize error", &e);
                "{\"error\":\"serialize_failed\"}".to_string()
            }
        }
    }

    /// Start watching which of the creatures alive now leave family behind.
    pub fn watch_families(&mut self) {
        self.simulation.watch_families();
    }

    /// Follow the selected creature's family, unless it is already one of the family followed.
    pub fn follow_family(&mut self) {
        self.simulation.follow_family();
    }

    pub fn stop_following(&mut self) {
        self.simulation.stop_following();
    }

    /// `FamilyReport` as JSON, or `"null"` when no family is followed.
    pub fn family_json(&mut self) -> String {
        serde_json::to_string(&self.simulation.family_report()).unwrap_or_else(|_| "null".into())
    }

    /// Select the youngest living member of the followed family.
    pub fn select_kin(&mut self) -> bool {
        self.simulation.select_kin()
    }

    /// Follow the largest family that outlived the followed one, and select its youngest member.
    pub fn follow_survivor(&mut self) -> bool {
        self.simulation.follow_survivor()
    }

    /// `Ancestry` of the selected creature as JSON, or `"null"` when nothing is selected.
    pub fn ancestry_json(&self) -> String {
        serde_json::to_string(&self.simulation.ancestry()).unwrap_or_else(|_| "null".into())
    }

    /// `JumpSummary` as JSON, or `"null"` when nothing is alive.
    pub fn jump_summary_json(&mut self) -> String {
        serde_json::to_string(&self.simulation.jump_summary()).unwrap_or_else(|_| "null".into())
    }

    pub fn audio_features(&mut self) -> Vec<f32> {
        self.simulation.audio_features()
    }

    pub fn get_config_json(&self) -> String {
        serde_json::to_string(self.simulation.config()).unwrap_or_else(|_| "{}".to_string())
    }

    pub fn export_snapshot_json(&self) -> Result<String, JsValue> {
        self.simulation
            .export_snapshot_json()
            .map_err(|e| JsValue::from_str(&e))
    }

    pub fn from_snapshot_json(json: &str) -> Result<WebSimulation, JsValue> {
        let simulation =
            simulation::Simulation::from_snapshot_json(json).map_err(|e| JsValue::from_str(&e))?;
        let seed = simulation.seed();
        Ok(WebSimulation {
            simulation,
            seed,
            cell_buffer: Vec::with_capacity(28_800),
            body_buffer: Vec::with_capacity(480),
            bond_buffer: Vec::with_capacity(12_000),
            rock_buffer: Vec::with_capacity(64),
            nutrient_buffer: Vec::with_capacity(1_600),
            effect_buffer: Vec::with_capacity(3_000),
        })
    }
}

impl WebSimulation {
    fn build(
        world_size: f32,
        config_json: &str,
        seed: u64,
        habitat_override: Option<config::HabitatMode>,
    ) -> Result<WebSimulation, JsValue> {
        if !world_size.is_finite() || !(MIN_WORLD_SIZE..=MAX_WORLD_SIZE).contains(&world_size) {
            return Err(JsValue::from_str(&format!(
                "Invalid world_size {world_size}: expected finite value in [{MIN_WORLD_SIZE}, {MAX_WORLD_SIZE}]"
            )));
        }
        let mut config: config::SimulationConfig = if config_json.trim().is_empty() {
            config::SimulationConfig::browser_default()
        } else {
            serde_json::from_str(config_json)
                .map_err(|e| JsValue::from_str(&format!("Config parse error: {e}")))?
        };
        if let Some(h) = habitat_override {
            config.habitat = h;
        }
        config.sanitize();
        let simulation = simulation::Simulation::new_with_config_seeded(world_size, config, seed);
        Ok(WebSimulation {
            simulation,
            seed,
            cell_buffer: Vec::with_capacity(28_800),
            body_buffer: Vec::with_capacity(480),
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
