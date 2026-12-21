use wasm_bindgen::prelude::*;

pub mod components;
pub mod config;
pub mod genes;
pub mod simulation;
pub mod spatial_grid;
pub mod stats;
pub mod systems;

#[cfg(target_arch = "wasm32")]
mod web;

// Re-export the thread pool initialization
pub use wasm_bindgen_rayon::init_thread_pool;

/// Floats packed per entity in the render buffer:
/// prev_x, prev_y, x, y, radius, r, g, b, health, diet, speed_norm, sense_norm,
/// armor, social, birth_progress, highlight.
const FLOATS_PER_ENTITY: usize = 16;

/// Floats packed per food patch in the render buffer:
/// x, y, radius, intensity_fraction, visual_kind.
const FLOATS_PER_PATCH: usize = 5;

/// Floats packed per visual effect in the render buffer:
/// x, y, aux_x, aux_y, life, life_step, kind, hue.
const FLOATS_PER_EFFECT: usize = 8;

#[wasm_bindgen]
pub struct WebSimulation {
    simulation: simulation::Simulation,
    seed: u64,
    entity_buffer: Vec<f32>,
    food_buffer: Vec<f32>,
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

    /// Construct with explicit `seed` and `biome_mode` (`0` = Reef,
    /// `1` = SplitReef speciation lab, `2` = ThermalVents).
    pub fn with_seed_and_biome(
        world_size: f32,
        config_json: &str,
        seed: f64,
        biome_mode: u32,
    ) -> Result<WebSimulation, JsValue> {
        Self::build(
            world_size,
            config_json,
            seed as u64,
            Some(config::BiomeMode::from_u32(biome_mode)),
        )
    }

    pub fn get_seed(&self) -> f64 {
        self.seed as f64
    }

    pub fn get_biome_mode(&self) -> u32 {
        self.simulation.config().biome.as_u32()
    }

    pub fn update(&mut self) {
        self.simulation.update();
    }

    /// Advance `steps` simulation ticks in one JS↔WASM boundary crossing (used
    /// for crisp 2× / 4× / 8× evolutionary time-warp).
    pub fn step_many(&mut self, steps: u32) {
        for _ in 0..steps.min(16) {
            self.simulation.update();
        }
    }

    pub fn update_entity_buffer(&mut self) -> *const f32 {
        let entities = self.simulation.get_entities();
        self.entity_buffer.clear();
        self.entity_buffer
            .reserve(entities.len() * FLOATS_PER_ENTITY);

        for e in entities {
            self.entity_buffer.push(e.prev_x);
            self.entity_buffer.push(e.prev_y);
            self.entity_buffer.push(e.x);
            self.entity_buffer.push(e.y);
            self.entity_buffer.push(e.radius);
            self.entity_buffer.push(e.r);
            self.entity_buffer.push(e.g);
            self.entity_buffer.push(e.b);
            self.entity_buffer.push(e.health);
            self.entity_buffer.push(e.diet);
            self.entity_buffer.push(e.speed_norm);
            self.entity_buffer.push(e.sense_norm);
            self.entity_buffer.push(e.armor);
            self.entity_buffer.push(e.social);
            self.entity_buffer.push(e.birth_progress);
            self.entity_buffer.push(e.highlight);
        }

        self.entity_buffer.as_ptr()
    }

    pub fn entity_count(&self) -> u32 {
        (self.entity_buffer.len() / FLOATS_PER_ENTITY) as u32
    }

    pub fn update_food_buffer(&mut self) -> *const f32 {
        let patches = self.simulation.get_food_patches();
        self.food_buffer.clear();
        for (x, y, radius, intensity, kind) in patches {
            self.food_buffer.push(x);
            self.food_buffer.push(y);
            self.food_buffer.push(radius);
            self.food_buffer.push(intensity);
            self.food_buffer.push(kind);
        }
        self.food_buffer.as_ptr()
    }

    pub fn food_count(&self) -> u32 {
        (self.food_buffer.len() / FLOATS_PER_PATCH) as u32
    }

    pub fn update_effect_buffer(&mut self) -> *const f32 {
        let effects = self.simulation.get_effects();
        self.effect_buffer.clear();
        for (x, y, aux_x, aux_y, life, life_step, kind, hue) in effects {
            self.effect_buffer.push(x);
            self.effect_buffer.push(y);
            self.effect_buffer.push(aux_x);
            self.effect_buffer.push(aux_y);
            self.effect_buffer.push(life);
            self.effect_buffer.push(life_step);
            self.effect_buffer.push(kind);
            self.effect_buffer.push(hue);
        }
        self.effect_buffer.as_ptr()
    }

    pub fn effect_count(&self) -> u32 {
        (self.effect_buffer.len() / FLOATS_PER_EFFECT) as u32
    }

    pub fn get_world_size(&self) -> f32 {
        self.simulation.world_size()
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
        {
            let config = self.simulation.config_mut();
            match param {
                SimParam::MaxVelocity => config.physics.max_velocity = value,
                SimParam::EdgeRepulsion => config.physics.edge_repulsion_strength = value,
                SimParam::DeathChance => config.reproduction.death_chance_factor = value,
                SimParam::ReproThreshold => {
                    config.reproduction.reproduction_energy_threshold = value
                }
                SimParam::EnergyCost => config.energy.size_energy_cost_factor = value,
                SimParam::BounceFactor => config.physics.velocity_bounce_factor = value,
                SimParam::ParticleForce => config.physics.particle_force_scale = value,
                SimParam::ParticleFriction => config.physics.particle_friction = value,
                SimParam::Food => config.energy.ambient_energy_gain = value,
                SimParam::Predation => config.physics.interaction_radius_offset = value,
                SimParam::FoodRegrow => config.food.regen_rate = value,
                SimParam::FoodGraze => config.food.graze_rate = value,
                SimParam::FoodFloor => config.food.graze_floor = value,
            }
        }
        self.simulation.set_food_dynamics();
    }

    pub fn get_step(&self) -> u32 {
        self.simulation.step()
    }

    pub fn cull(&mut self, fraction: f32) {
        self.simulation.cull(fraction);
    }

    pub fn bloom(&mut self, count: u32) {
        self.simulation.bloom(count);
    }

    pub fn bloom_at(&mut self, x: f32, y: f32, count: u32) {
        self.simulation.bloom_at(x, y, count);
    }

    pub fn drop_food(&mut self, x: f32, y: f32) {
        self.simulation.drop_food(x, y);
    }

    /// Trigger an ecological selection shock (`0`=Famine, `1`=PredatorWave,
    /// `2`=MutagenPulse, `3`=NutrientBloom).
    pub fn trigger_shock(&mut self, kind: u32) {
        self.simulation.trigger_shock(kind);
    }

    /// Active shock remaining ticks as `[famine_ticks, mutagen_ticks]`.
    pub fn get_shock_state(&self) -> Vec<u32> {
        let (f, m) = self.simulation.shock_state();
        vec![f, m]
    }

    /// Try to pick the nearest live organism near `(x, y)` within `max_radius`
    /// world units for inspection & clade highlighting.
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

    /// Position `[x, y]` of the currently inspected organism (empty if none/dead).
    pub fn get_selected_position(&self) -> Vec<f32> {
        match self.simulation.selected_position() {
            Some((x, y)) => vec![x, y],
            None => Vec::new(),
        }
    }

    /// JSON snapshot of the currently inspected organism (empty string if none).
    pub fn get_inspected_json(&self) -> String {
        match self.simulation.inspected_snapshot() {
            Some(snap) => serde_json::to_string(&snap).unwrap_or_default(),
            None => String::new(),
        }
    }

    /// Rolling Muller-plot clade shares and trait-drift snapshots as JSON.
    pub fn get_evolution_history_json(&self) -> String {
        let payload = self.simulation.evolution_history_payload();
        serde_json::to_string(&payload).unwrap_or_default()
    }

    /// Enriched audio feature vector including evolutionary speed, size, diet,
    /// and recent speciation chime hue.
    pub fn audio_features(&mut self) -> Vec<f32> {
        self.simulation.audio_features()
    }
}

impl WebSimulation {
    fn build(
        world_size: f32,
        config_json: &str,
        seed: u64,
        biome_override: Option<config::BiomeMode>,
    ) -> Result<WebSimulation, JsValue> {
        let mut config: config::SimulationConfig = if config_json.trim().is_empty() {
            config::SimulationConfig::browser_default()
        } else {
            serde_json::from_str(config_json)
                .map_err(|e| JsValue::from_str(&format!("Config parse error: {}", e)))?
        };
        if let Some(b) = biome_override {
            config.biome = b;
        }

        let simulation = simulation::Simulation::new_with_config_seeded(world_size, config, seed);

        Ok(WebSimulation {
            simulation,
            seed,
            entity_buffer: Vec::with_capacity(128_000),
            food_buffer: Vec::with_capacity(160),
            effect_buffer: Vec::with_capacity(3_400),
        })
    }
}

#[wasm_bindgen]
pub fn init_panic_hook() {
    console_error_panic_hook::set_once();
}

#[wasm_bindgen]
pub enum SimParam {
    MaxVelocity,
    EdgeRepulsion,
    DeathChance,
    ReproThreshold,
    EnergyCost,
    BounceFactor,
    ParticleForce,
    ParticleFriction,
    Food,
    Predation,
    FoodRegrow,
    FoodGraze,
    FoodFloor,
}
