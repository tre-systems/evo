//! Evolvable continuous-time recurrent neural controller (CTRNN) with direct
//! Braitenberg sensor-to-motor skip connections.
//!
//! No steering, food-seeking, chasing, or fleeing is hardcoded anywhere in the
//! simulation. Every organism maps its 10 physical sensory channels directly
//! through evolvable synaptic weights into 6 leaky recurrent interneurons and 3
//! motor commands:
//!
//! Inputs (`NUM_INPUTS = 10`):
//! - `0`: Nutrient gradient + visual food left–right contrast (`[-1, 1]`, + = right)
//! - `1`: Nutrient forward proximity (`[0, 1]`)
//! - `2`: Edible prey left–right contrast (`[-1, 1]`, + = right)
//! - `3`: Predator threat left–right contrast (`[-1, 1]`, + = right; visual eyes only)
//! - `4`: Kin / close-contact density (`[0, 1]`)
//! - `5`: Obstacle / wall left–right clearance cue (`[-1, 1]`, + = obstacle on right)
//! - `6`: Local sunlight irradiance (`[0, 1]`)
//! - `7`: Internal energy ratio (`[-1, 1]`, -1 = starving, +1 = full)
//! - `8`: Wounded-prey / lysis alarm chemical plume left–right gradient (`[-1, 1]`, + = right)
//! - `9`: Internal central-pattern-generator oscillator (`sin(phase)`)
//!
//! Outputs (`NUM_OUTPUTS = 3`):
//! - `0`: Forward propulsion drive (`[0, 1]`)
//! - `1`: Steering torque / differential fin drive (`[-1, 1]`)
//! - `2`: Effort / sprint modulation (`[0, 1]`, burns quadratic metabolic energy)

use rand::Rng;
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

pub const NUM_INPUTS: usize = 10;
pub const NUM_HIDDEN: usize = 6;
pub const NUM_OUTPUTS: usize = 3;

/// Heritable synaptic weight genome for an organism's neural controller.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BrainGenome {
    /// Input → Hidden weights `[NUM_HIDDEN][NUM_INPUTS]`.
    pub w_ih: [[f32; NUM_INPUTS]; NUM_HIDDEN],
    /// Hidden → Hidden recurrent weights `[NUM_HIDDEN][NUM_HIDDEN]`.
    pub w_hh: [[f32; NUM_HIDDEN]; NUM_HIDDEN],
    /// Hidden neuron biases `[NUM_HIDDEN]`.
    pub b_h: [f32; NUM_HIDDEN],
    /// Hidden neuron leak rates `[NUM_HIDDEN]` in `[0.15, 0.94]` (CTRNN dynamics).
    pub leak: [f32; NUM_HIDDEN],
    /// Hidden → Output weights `[NUM_OUTPUTS][NUM_HIDDEN]`.
    pub w_ho: [[f32; NUM_HIDDEN]; NUM_OUTPUTS],
    /// Direct Braitenberg skip weights Input → Output `[NUM_OUTPUTS][NUM_INPUTS]`.
    /// Lets evolution discover immediate sensorimotor reflexes in a few
    /// generations while hidden interneurons layer on memory & non-linear tactics.
    pub w_io: [[f32; NUM_INPUTS]; NUM_OUTPUTS],
    /// Output neuron biases `[NUM_OUTPUTS]`.
    pub b_o: [f32; NUM_OUTPUTS],
    /// Internal CPG oscillator frequency in radians/tick (`[0.06, 0.36]`).
    pub cpg_freq: f32,
}

impl BrainGenome {
    /// Construct a genuinely primitive, unscripted Gen-0 neural genome: tiny
    /// random synaptic weights with slight baseline motor excitability so
    /// Gen-0 protocells twitch, drift, and wobble clumsily rather than sitting
    /// frozen or knowing how to steer.
    pub fn primitive_random(rng: &mut impl Rng) -> Self {
        let mut w_ih = [[0.0f32; NUM_INPUTS]; NUM_HIDDEN];
        let mut w_hh = [[0.0f32; NUM_HIDDEN]; NUM_HIDDEN];
        let mut b_h = [0.0f32; NUM_HIDDEN];
        let mut leak = [0.55f32; NUM_HIDDEN];
        let mut w_ho = [[0.0f32; NUM_HIDDEN]; NUM_OUTPUTS];
        let mut w_io = [[0.0f32; NUM_INPUTS]; NUM_OUTPUTS];

        for h in 0..NUM_HIDDEN {
            for w in &mut w_ih[h] {
                if rng.random::<f32>() < 0.45 {
                    *w = rng.random_range(-0.45..0.45);
                }
            }
            for w in &mut w_hh[h] {
                if rng.random::<f32>() < 0.25 {
                    *w = rng.random_range(-0.30..0.30);
                }
            }
            b_h[h] = rng.random_range(-0.25..0.25);
            leak[h] = rng.random_range(0.30..0.82);
        }

        for o in 0..NUM_OUTPUTS {
            for w in &mut w_ho[o] {
                if rng.random::<f32>() < 0.45 {
                    *w = rng.random_range(-0.45..0.45);
                }
            }
            for w in &mut w_io[o] {
                if rng.random::<f32>() < 0.38 {
                    *w = rng.random_range(-0.55..0.55);
                }
            }
        }

        // Slight random forward bias and weak random turning drift — zero
        // hardcoded food-seeking or evasion!
        let b_o = [
            rng.random_range(-0.15..0.45),
            rng.random_range(-0.22..0.22),
            rng.random_range(-0.60..-0.10),
        ];
        let cpg_freq = rng.random_range(0.11..0.24);

        Self {
            w_ih,
            w_hh,
            b_h,
            leak,
            w_ho,
            w_io,
            b_o,
            cpg_freq,
        }
    }

    /// Mutate synaptic weights, biases, leak rates, and CPG cadence.
    pub fn mutate(&self, rng: &mut impl Rng, rate: f32, scale: f32) -> Self {
        let mut next = self.clone();
        let p = (rate * scale).clamp(0.005, 0.75);
        let sigma = 0.20 * scale.sqrt().clamp(0.7, 2.0);

        fn mutate_w(w: &mut f32, rng: &mut impl Rng, p: f32, sigma: f32) {
            let r = rng.random::<f32>();
            if r < p * 0.03 {
                // Rare macro-synapse flip or rewiring (sparks Braitenberg breakthroughs)
                *w = rng.random_range(-1.8..1.8);
            } else if r < p * 0.06 {
                // Synaptic pruning (keeps networks sparse & clean)
                *w = 0.0;
            } else if r < p {
                let delta = (rng.random::<f32>() + rng.random::<f32>() - 1.0) * sigma;
                *w = (*w + delta).clamp(-3.2, 3.2);
            }
        }

        for row in &mut next.w_ih {
            for w in row {
                mutate_w(w, rng, p, sigma);
            }
        }
        // Gently lower recurrent mutation rate so temporal motifs remain stable.
        for row in &mut next.w_hh {
            for w in row {
                mutate_w(w, rng, p * 0.65, sigma * 0.85);
            }
        }
        for b in &mut next.b_h {
            mutate_w(b, rng, p, sigma);
        }
        for l in &mut next.leak {
            if rng.random::<f32>() < p * 0.6 {
                *l = (*l + rng.random_range(-0.10..0.10)).clamp(0.15, 0.94);
            }
        }
        for row in &mut next.w_ho {
            for w in row {
                mutate_w(w, rng, p, sigma);
            }
        }
        for row in &mut next.w_io {
            for w in row {
                mutate_w(w, rng, p, sigma);
            }
        }
        for b in &mut next.b_o {
            mutate_w(b, rng, p, sigma);
        }
        if rng.random::<f32>() < p * 0.6 {
            next.cpg_freq = (next.cpg_freq + rng.random_range(-0.025..0.025)).clamp(0.06, 0.36);
        }

        next
    }

    /// Neuron-wise sexual crossover blending two parental CTRNN controllers.
    pub fn crossover(&self, other: &Self, rng: &mut impl Rng) -> Self {
        let mut child = self.clone();
        for h in 0..NUM_HIDDEN {
            if rng.random_bool(0.5) {
                child.w_ih[h] = other.w_ih[h];
                child.b_h[h] = other.b_h[h];
                child.leak[h] = other.leak[h];
            }
            if rng.random_bool(0.5) {
                child.w_hh[h] = other.w_hh[h];
            }
        }
        for o in 0..NUM_OUTPUTS {
            if rng.random_bool(0.5) {
                child.w_ho[o] = other.w_ho[o];
                child.w_io[o] = other.w_io[o];
                child.b_o[o] = other.b_o[o];
            }
        }
        let blend = rng.random_range(0.3..0.7);
        child.cpg_freq = (self.cpg_freq * blend + other.cpg_freq * (1.0 - blend)).clamp(0.06, 0.36);
        child
    }

    /// Normalised synaptic distance in `[0, 1]` between two neural genomes.
    pub fn distance(&self, other: &Self) -> f32 {
        let mut sum = 0.0f32;
        let mut count = 0usize;
        for h in 0..NUM_HIDDEN {
            for i in 0..NUM_INPUTS {
                sum += (self.w_ih[h][i] - other.w_ih[h][i]).abs();
                count += 1;
            }
            for j in 0..NUM_HIDDEN {
                sum += (self.w_hh[h][j] - other.w_hh[h][j]).abs();
                count += 1;
            }
            sum += (self.b_h[h] - other.b_h[h]).abs();
            count += 1;
        }
        for o in 0..NUM_OUTPUTS {
            for h in 0..NUM_HIDDEN {
                sum += (self.w_ho[o][h] - other.w_ho[o][h]).abs();
                count += 1;
            }
            for i in 0..NUM_INPUTS {
                sum += (self.w_io[o][i] - other.w_io[o][i]).abs() * 1.6;
                count += 1;
            }
            sum += (self.b_o[o] - other.b_o[o]).abs();
            count += 1;
        }
        (sum / (count as f32 * 1.4)).clamp(0.0, 1.0)
    }

    /// Count active (non-negligible) synapses for neural complexity telemetry.
    pub fn active_synapses(&self) -> u32 {
        let mut n = 0u32;
        let eps = 0.08;
        for row in &self.w_ih {
            for &w in row {
                if w.abs() > eps {
                    n += 1;
                }
            }
        }
        for row in &self.w_hh {
            for &w in row {
                if w.abs() > eps {
                    n += 1;
                }
            }
        }
        for row in &self.w_ho {
            for &w in row {
                if w.abs() > eps {
                    n += 1;
                }
            }
        }
        for row in &self.w_io {
            for &w in row {
                if w.abs() > eps {
                    n += 1;
                }
            }
        }
        n
    }
}

/// Live recurrent runtime state of one organism's neural controller.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrainState {
    pub inputs: [f32; NUM_INPUTS],
    pub hidden: [f32; NUM_HIDDEN],
    pub outputs: [f32; NUM_OUTPUTS],
    pub cpg_phase: f32,
}

impl Default for BrainState {
    fn default() -> Self {
        Self {
            inputs: [0.0; NUM_INPUTS],
            hidden: [0.0; NUM_HIDDEN],
            outputs: [0.0; NUM_OUTPUTS],
            cpg_phase: 0.0,
        }
    }
}

impl BrainState {
    pub fn new_with_phase(phase: f32) -> Self {
        Self {
            cpg_phase: phase,
            ..Self::default()
        }
    }

    /// Step the CTRNN one tick given the 9 external sensory channels (channel 9
    /// is populated automatically from the internal CPG oscillator).
    /// Returns `[thrust (0..1), turn (-1..1), burst (0..1)]`.
    pub fn step(
        &mut self,
        genome: &BrainGenome,
        mut senses: [f32; NUM_INPUTS],
    ) -> [f32; NUM_OUTPUTS] {
        self.cpg_phase = (self.cpg_phase + genome.cpg_freq).rem_euclid(TAU);
        senses[NUM_INPUTS - 1] = self.cpg_phase.sin();
        self.inputs = senses;

        // Update leaky recurrent hidden interneurons.
        let prev_h = self.hidden;
        for h in 0..NUM_HIDDEN {
            let mut acc = genome.b_h[h];
            for (i, &inp) in senses.iter().enumerate() {
                acc += genome.w_ih[h][i] * inp;
            }
            for (j, &ph) in prev_h.iter().enumerate() {
                acc += genome.w_hh[h][j] * ph;
            }
            let target = acc.tanh();
            let alpha = genome.leak[h];
            self.hidden[h] = prev_h[h] * (1.0 - alpha) + target * alpha;
        }

        // Compute motor outputs combining hidden interneurons + direct Braitenberg skip links.
        let mut raw = [0.0f32; NUM_OUTPUTS];
        for (o, slot) in raw.iter_mut().enumerate() {
            let mut acc = genome.b_o[o];
            for h in 0..NUM_HIDDEN {
                acc += genome.w_ho[o][h] * self.hidden[h];
            }
            for (i, &inp) in senses.iter().enumerate() {
                acc += genome.w_io[o][i] * inp;
            }
            *slot = acc;
        }

        // M0 = forward thrust [0, 1], M1 = turn torque [-1, 1], M2 = sprint burst [0, 1].
        let thrust = 1.0 / (1.0 + (-raw[0]).exp());
        let turn = raw[1].tanh();
        let burst = 1.0 / (1.0 + (-(raw[2] - 0.6)).exp());

        self.outputs = [thrust, turn, burst];
        self.outputs
    }

    /// Mean absolute neural firing activity in `[0, 1]` (used for neural lens & audio).
    pub fn activity(&self) -> f32 {
        let h_sum: f32 = self.hidden.iter().map(|v| v.abs()).sum();
        let o_sum = self.outputs[0] + self.outputs[1].abs() + self.outputs[2];
        ((h_sum / NUM_HIDDEN as f32) * 0.55 + (o_sum / 3.0) * 0.45).clamp(0.0, 1.0)
    }
}

/// Serializable live neural snapshot exported to the Microscope Specimen Inspector.
#[derive(Debug, Clone, Serialize)]
pub struct BrainSnapshot {
    pub inputs: Vec<f32>,
    pub hidden: Vec<f32>,
    pub outputs: Vec<f32>,
    /// Compact strongest synapses `(from_layer, from_idx, to_layer, to_idx, weight)`
    /// where layer `0 = input`, `1 = hidden`, `2 = output`.
    pub synapses: Vec<(u8, u8, u8, u8, f32)>,
    pub active_synapses: u32,
}

impl BrainState {
    pub fn snapshot(&self, genome: &BrainGenome) -> BrainSnapshot {
        let mut synapses = Vec::with_capacity(64);
        let threshold = 0.22;
        for h in 0..NUM_HIDDEN {
            for i in 0..NUM_INPUTS {
                let w = genome.w_ih[h][i];
                if w.abs() > threshold {
                    synapses.push((0, i as u8, 1, h as u8, w));
                }
            }
            for dst_h in 0..NUM_HIDDEN {
                let w = genome.w_hh[dst_h][h];
                if w.abs() > threshold {
                    synapses.push((1, h as u8, 1, dst_h as u8, w));
                }
            }
        }
        for o in 0..NUM_OUTPUTS {
            for h in 0..NUM_HIDDEN {
                let w = genome.w_ho[o][h];
                if w.abs() > threshold {
                    synapses.push((1, h as u8, 2, o as u8, w));
                }
            }
            for i in 0..NUM_INPUTS {
                let w = genome.w_io[o][i];
                if w.abs() > threshold {
                    synapses.push((0, i as u8, 2, o as u8, w));
                }
            }
        }
        BrainSnapshot {
            inputs: self.inputs.to_vec(),
            hidden: self.hidden.to_vec(),
            outputs: self.outputs.to_vec(),
            synapses,
            active_synapses: genome.active_synapses(),
        }
    }
}
