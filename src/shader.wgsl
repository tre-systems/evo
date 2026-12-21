// Evo WebGPU Shaders — World-space living abyss, biome habitats, crisp FBM
// plankton/thermal vents, silky wake ribbons, continuous gene→anatomy sculpted
// bioluminescent organisms, and mitotic fission / speciation effects.

struct SimulationUniforms {
    world_size: f32,
    interpolation_factor: f32,
    camera_zoom: f32,
    camera_x: f32,
    camera_y: f32,
    creature_scale: f32,
    color_mode: f32,    // 0=lineage, 1=diet, 2=speed, 3=armor/sense, 4=health
    aspect: f32,
    time: f32,
    biome_mode: f32,    // 0=Reef, 1=SplitReef, 2=ThermalVents
    shock_famine: f32,  // 0..1 active famine cooling tint
    shock_mutagen: f32, // 0..1 active mutagen violet pulse
};

@group(0) @binding(0)
var<uniform> uniforms: SimulationUniforms;

fn aspect_scale() -> vec2<f32> {
    let a = max(uniforms.aspect, 0.001);
    return vec2<f32>(min(1.0, 1.0 / a), min(1.0, a));
}

fn hash21(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(123.34, 456.21));
    let r = q + dot(q, q + 45.32);
    return fract(r.x * r.y);
}

fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn fbm2(p: vec2<f32>) -> f32 {
    return vnoise(p) * 0.62 + vnoise(p * 2.07 + vec2<f32>(7.3, 13.1)) * 0.38;
}

fn hsv2rgb(h: f32, s: f32, v: f32) -> vec3<f32> {
    let hp = fract(h) * 6.0;
    let c = v * s;
    let x = c * (1.0 - abs((hp % 2.0) - 1.0));
    var rgb = vec3<f32>(0.0, 0.0, 0.0);
    if (hp < 1.0) { rgb = vec3<f32>(c, x, 0.0); }
    else if (hp < 2.0) { rgb = vec3<f32>(x, c, 0.0); }
    else if (hp < 3.0) { rgb = vec3<f32>(0.0, c, x); }
    else if (hp < 4.0) { rgb = vec3<f32>(0.0, x, c); }
    else if (hp < 5.0) { rgb = vec3<f32>(x, 0.0, c); }
    else { rgb = vec3<f32>(c, 0.0, x); }
    return rgb + vec3<f32>(v - c);
}

fn heat(t: f32) -> vec3<f32> {
    return hsv2rgb((1.0 - clamp(t, 0.0, 1.0)) * 0.66, 0.9, 1.0);
}

// Trophic palette: emerald herbivore → cyan omnivore → fiery coral-gold carnivore.
fn diet_palette(d: f32) -> vec3<f32> {
    let t = clamp(d, 0.0, 1.0);
    let herb = vec3<f32>(0.18, 0.95, 0.58);
    let omni = vec3<f32>(0.32, 0.78, 1.00);
    let carn = vec3<f32>(1.00, 0.28, 0.34);
    if (t < 0.5) {
        return mix(herb, omni, t * 2.0);
    }
    return mix(omni, carn, (t - 0.5) * 2.0);
}

fn world_to_screen(world_pos: vec2<f32>, ascale: vec2<f32>) -> vec2<f32> {
    let ws = uniforms.world_size;
    let wx = (world_pos.x + ws * 0.5) / ws * 2.0 - 1.0;
    let wy = -((world_pos.y + ws * 0.5) / ws * 2.0 - 1.0);
    return vec2<f32>(wx + uniforms.camera_x, wy + uniforms.camera_y)
        * uniforms.camera_zoom * ascale;
}

const QUAD_VERTICES: array<vec2<f32>, 6> = array<vec2<f32>, 6>(
    vec2<f32>(-1.0, -1.0),
    vec2<f32>(1.0, -1.0),
    vec2<f32>(-1.0, 1.0),
    vec2<f32>(1.0, -1.0),
    vec2<f32>(1.0, 1.0),
    vec2<f32>(-1.0, 1.0),
);

// ---------------------------------------------------------------------------
// 1. World-space Living Seabed, Caustics, Ocean Current Ribbons & Biomes
// ---------------------------------------------------------------------------

struct BackdropOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) ndc: vec2<f32>,
}

@vertex
fn backdrop_vs(@builtin(vertex_index) vi: u32) -> BackdropOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let p = positions[vi];
    var out: BackdropOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.ndc = p;
    return out;
}

@fragment
fn backdrop_fs(in: BackdropOut) -> @location(0) vec4<f32> {
    let ascale = aspect_scale();
    // Invert camera transform to obtain world-normalised coordinates in [-1, 1]².
    let w = in.ndc / (uniforms.camera_zoom * ascale) - vec2<f32>(uniforms.camera_x, uniforms.camera_y);
    let wx = w.x;
    let wy = -w.y; // world +y
    let t = uniforms.time;

    // Slowly drifting world-space abyssal caustics.
    let c1 = fbm2(vec2<f32>(wx, wy) * 3.4 + vec2<f32>(t * 0.055, -t * 0.042));
    let c2 = fbm2(vec2<f32>(wx, wy) * 6.2 + vec2<f32>(c1 * 1.4 - t * 0.04, c1 * 1.2 + t * 0.05));
    let caustic = pow(clamp(c2, 0.0, 1.0), 2.3);

    // Subtle divergence-free streamfunction contours so ocean eddies read softly.
    let phase = t * 0.10;
    let nx = wx * 3.14159265;
    let ny = wy * 3.14159265;
    let psi = sin(nx + phase) * cos(ny - phase * 0.73 - 1.3)
        + 0.45 * sin(2.0 * nx - ny + phase * 0.51 + 2.7);
    let stream_ribbon = pow(1.0 - abs(sin(psi * 5.0)), 14.0) * 0.55;

    // Habitat palette driven by biome_mode (0=Reef, 1=SplitReef, 2=ThermalVents).
    let radial = length(vec2<f32>(wx, wy));
    let basin = exp(-radial * radial * 1.15);

    var base_col = mix(
        vec3<f32>(0.008, 0.015, 0.036),
        vec3<f32>(0.012, 0.038, 0.058),
        basin,
    );
    var caustic_tint = vec3<f32>(0.022, 0.068, 0.088);

    if (uniforms.biome_mode > 0.5 && uniforms.biome_mode < 1.5) {
        // SplitReef: warm emerald coral lagoon (left) vs cold deep sapphire pelagic abyss (right).
        let pelagic = smoothstep(-0.18, 0.18, wx);
        let lagoon = vec3<f32>(0.012, 0.052, 0.054);
        let abyss = vec3<f32>(0.010, 0.018, 0.058);
        base_col = mix(lagoon, abyss, pelagic) * (0.62 + 0.50 * basin);
        caustic_tint = mix(
            vec3<f32>(0.028, 0.095, 0.082),
            vec3<f32>(0.024, 0.048, 0.120),
            pelagic,
        );
        // Whisper-soft thermocline shimmer down the biome divide (x = 0).
        let divider = exp(-pow(wx * 9.5, 2.0)) * (0.55 + 0.45 * sin(wy * 9.0 + t * 0.9));
        base_col += vec3<f32>(0.018, 0.045, 0.065) * divider * smoothstep(1.02, 0.72, abs(wy));
    } else if (uniforms.biome_mode >= 1.5) {
        // ThermalVents: dark abyssal floor with subtle warm geothermal glow.
        base_col = mix(
            vec3<f32>(0.009, 0.011, 0.028),
            vec3<f32>(0.036, 0.022, 0.028),
            basin * 0.85,
        );
        caustic_tint = vec3<f32>(0.085, 0.048, 0.035);
    }

    // Subtle ecological shock atmosphere (icy cooling during famine, violet shimmer during mutagen).
    if (uniforms.shock_famine > 0.001) {
        base_col = mix(base_col, vec3<f32>(0.006, 0.018, 0.046), uniforms.shock_famine * 0.65);
        caustic_tint = mix(caustic_tint, vec3<f32>(0.015, 0.045, 0.095), uniforms.shock_famine * 0.65);
    }
    if (uniforms.shock_mutagen > 0.001) {
        let pulse = 0.65 + 0.35 * sin(t * 2.4 + radial * 5.0);
        caustic_tint += vec3<f32>(0.085, 0.025, 0.135) * uniforms.shock_mutagen * pulse;
    }

    // Gentle soft world-boundary frame so the ocean extends seamlessly across
    // widescreen displays while delicately hinting at the habitat perimeter.
    let edge_d = max(abs(wx), abs(wy));
    let in_world = smoothstep(1.22, 0.90, edge_d);
    let rim_line = smoothstep(0.018, 0.0, abs(edge_d - 0.99)) * 0.026;

    let col = (base_col + caustic_tint * (caustic * 0.75 + stream_ribbon * 0.42)) * (0.76 + 0.24 * in_world)
        + vec3<f32>(0.045, 0.085, 0.140) * rim_line;
    return vec4<f32>(col, 1.0);
}

// ---------------------------------------------------------------------------
// 2. Silky World-Space Bioluminescent Wake Ribbons (drawn into half-res trail target)
// ---------------------------------------------------------------------------

struct InstanceInput {
    @location(0) prev_curr_pos: vec4<f32>, // xy = prev_pos, zw = curr_pos
    @location(1) radius_color: vec4<f32>,  // x = radius, yzw = rgb
    @location(2) traits_a: vec4<f32>,      // x=health, y=diet, z=speed_norm, w=sense_norm
    @location(3) traits_b: vec4<f32>,      // x=armor, y=social, z=birth_progress, w=highlight
}

fn resolve_display_color(
    lineage_rgb: vec3<f32>,
    traits_a: vec4<f32>,
    traits_b: vec4<f32>,
) -> vec3<f32> {
    let mode = uniforms.color_mode;
    if (mode > 3.5) {
        return heat(traits_a.x); // 4 = health
    }
    if (mode > 2.5) {
        // 3 = armor (violet-white) vs sense (electric aqua)
        return mix(
            vec3<f32>(0.22, 0.88, 0.96) * (0.45 + 0.55 * traits_a.w),
            vec3<f32>(0.96, 0.58, 1.00),
            traits_b.x,
        );
    }
    if (mode > 1.5) {
        return heat(traits_a.z); // 2 = speed
    }
    if (mode > 0.5) {
        return diet_palette(traits_a.y); // 1 = diet
    }
    return lineage_rgb; // 0 = lineage / clade
}

struct WakeOut {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) intensity: f32,
}

@vertex
fn wake_vs(
    instance: InstanceInput,
    @builtin(vertex_index) vertex_index: u32,
) -> WakeOut {
    var out: WakeOut;
    let quad_pos = QUAD_VERTICES[vertex_index];
    let ascale = aspect_scale();

    let prev_pos = instance.prev_curr_pos.xy;
    let curr_pos = instance.prev_curr_pos.zw;
    let world_pos = mix(prev_pos, curr_pos, uniforms.interpolation_factor);

    let p0 = world_to_screen(prev_pos, ascale);
    let p1 = world_to_screen(world_pos, ascale);
    let seg = p1 - p0;
    let seg_len = length(seg);

    let radius = instance.radius_color.x;
    let norm = radius / uniforms.world_size * 2.0;
    let screen_r = clamp(0.0042 + sqrt(max(norm, 0.0)) * 0.145, 0.0055, 0.026)
        * uniforms.camera_zoom * uniforms.creature_scale;
    let width = screen_r * 0.52;

    var dir = vec2<f32>(1.0, 0.0);
    if (seg_len > 1e-5) {
        dir = seg / seg_len;
    }
    let perp = vec2<f32>(-dir.y, dir.x);
    let mid = (p0 + p1) * 0.5;
    let half_len = seg_len * 0.5 + width;

    let pos = mid + dir * (quad_pos.x * half_len) + perp * (quad_pos.y * width);
    let motion_boost = clamp(length(curr_pos - prev_pos) * 0.42, 0.12, 1.0);
    let highlight = instance.traits_b.w;
    let dim = select(1.0, 0.25, highlight < -0.25);
    let clade_boost = select(1.0, 1.45, highlight > 0.25);

    out.position = vec4<f32>(pos, 0.0, 1.0);
    out.color = resolve_display_color(instance.radius_color.yzw, instance.traits_a, instance.traits_b);
    out.uv = quad_pos;
    out.intensity = (0.12 + 0.24 * instance.traits_a.x) * motion_boost * dim * clade_boost;
    return out;
}

@fragment
fn wake_fs(in: WakeOut) -> @location(0) vec4<f32> {
    let d = length(in.uv);
    if (d >= 1.0) {
        discard;
    }
    let soft = pow(1.0 - d, 2.2);
    let rgb = in.color * soft * in.intensity;
    return vec4<f32>(rgb, soft * in.intensity);
}

// ---------------------------------------------------------------------------
// 3. Continuous Gene-Sculpted Bioluminescent Organisms (crisp full-res HDR)
// ---------------------------------------------------------------------------

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) motion_shape: vec4<f32>, // xy=dir, z=motion(0..1), w=stable seed
    @location(3) traits_a: vec4<f32>,     // x=health, y=diet, z=speed_norm, w=sense_norm
    @location(4) traits_b: vec4<f32>,     // x=armor, y=social, z=birth_progress, w=highlight
}

@vertex
fn vs_main(
    instance: InstanceInput,
    @builtin(vertex_index) vertex_index: u32,
) -> VertexOutput {
    var out: VertexOutput;

    let quad_pos = QUAD_VERTICES[vertex_index];
    let ascale = aspect_scale();

    let prev_pos = instance.prev_curr_pos.xy;
    let curr_pos = instance.prev_curr_pos.zw;
    let world_pos = mix(prev_pos, curr_pos, uniforms.interpolation_factor);
    let screen_pos = world_to_screen(world_pos, ascale);

    // Wide, legible physical size range (~4.5x from tiny grazers to apex hunters)
    // so size evolution and detailed anatomy are crystal-clear at default zoom.
    let radius = instance.radius_color.x;
    let norm = radius / uniforms.world_size * 2.0;
    let birth_scale = mix(0.58, 1.0, smoothstep(0.0, 1.0, instance.traits_b.z));
    let screen_radius = clamp(0.0050 + sqrt(max(norm, 0.0)) * 0.215, 0.0075, 0.040)
        * uniforms.camera_zoom * uniforms.creature_scale * birth_scale;

    // Generous quad envelope (2.65x body radius) so forward sensory antennae,
    // flowing tendrils/whip tails, crystalline spines, and selection reticle never clip.
    let quad_extent = 2.65;
    let quad_size = screen_radius * quad_extent;

    let motion = curr_pos - prev_pos;
    let motion_len = length(motion);
    var motion_dir = vec2<f32>(1.0, 0.0);
    if (motion_len > 0.001) {
        motion_dir = vec2<f32>(motion.x, -motion.y) / motion_len;
    }

    let seed = fract(
        sin(
            dot(instance.radius_color.yzw, vec3<f32>(12.9898, 78.233, 37.719))
                + instance.traits_a.y * 63.1
                + instance.traits_a.z * 91.7
                + instance.traits_a.w * 53.3
        ) * 43758.5453
    );

    out.position = vec4<f32>(screen_pos + quad_pos * quad_size * ascale, 0.0, 1.0);
    out.color = resolve_display_color(instance.radius_color.yzw, instance.traits_a, instance.traits_b);
    out.uv = quad_pos * quad_extent;
    out.motion_shape = vec4<f32>(motion_dir, clamp(motion_len * 0.45, 0.0, 1.0), seed);
    out.traits_a = instance.traits_a;
    out.traits_b = instance.traits_b;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let dir = in.motion_shape.xy;
    let tangent = vec2<f32>(-dir.y, dir.x);
    let motion = in.motion_shape.z;
    let seed = in.motion_shape.w;

    let health = clamp(in.traits_a.x, 0.0, 1.0);
    let diet = clamp(in.traits_a.y, 0.0, 1.0);
    let speed_gene = clamp(in.traits_a.z, 0.0, 1.0);
    let sense_gene = clamp(in.traits_a.w, 0.0, 1.0);
    let armor = clamp(in.traits_b.x, 0.0, 1.0);
    let social = clamp(in.traits_b.y, 0.0, 1.0);
    let birth_prog = clamp(in.traits_b.z, 0.0, 1.0);
    let highlight = in.traits_b.w;

    // Local organism axes: +along = head/prow, -along = tail, across = lateral.
    let along = dot(in.uv, dir);
    let across = dot(in.uv, tangent);
    let raw_r = length(in.uv);
    let t = uniforms.time;

    // Continuous anatomical weights derived directly from evolved traits:
    let herb_w = smoothstep(0.55, 0.18, diet);     // pulsing medusa bell & tendrils
    let carn_w = smoothstep(0.45, 0.78, diet);     // manta fins, jaws, amber eyespots, whip tail
    let streamline = clamp(speed_gene * 0.62 + carn_w * 0.32 + motion * 0.14, 0.0, 1.0);
    let armor_w = smoothstep(0.24, 0.88, armor);   // crystalline radiolarian carapace spines
    let antenna_len = smoothstep(0.16, 0.96, sense_gene) * 0.96;

    let swim_freq = 2.4 + speed_gene * 3.8 + motion * 2.6;
    let phase = t * swim_freq + seed * 6.28318;
    // Synchronized bioluminescent pulse for social schooling clades!
    let sync_pulse = sin(t * 2.8 + mix(seed * 12.56, 0.0, social * 0.82));
    let heartbeat = 0.89 + 0.11 * sync_pulse;

    // Active S-curve body undulation along axis (stronger on fast/sleek swimmers).
    let sway_amp = mix(0.04, 0.13, streamline) * (0.45 + 0.55 * motion);
    let sway = sin(phase - along * 3.4) * sway_amp * smoothstep(0.35, -1.25, along);
    let lat = across + sway;

    // --- A. Continuous Body Fuselage ---
    // Plump pulsing bell for slow herbivores → sleek tapered dart for fast hunters.
    let bell_pulse = sin(phase * 0.78) * 0.13 * herb_w;
    let body_len = mix(0.84, 1.18, streamline) + bell_pulse * 0.4;
    let prow_taper = 1.0 - mix(0.14, 0.54, streamline) * smoothstep(-0.05, 1.05, along);
    let rear_taper = mix(0.42 + herb_w * 0.32, 1.04, smoothstep(-1.05, 0.18, along));
    let base_w = mix(0.82, 0.44, streamline) - bell_pulse * 0.6;
    let eff_w = max(base_w * prow_taper * rear_taper, 0.14);

    let body_p = vec2<f32>((along - 0.06) / body_len, lat / eff_w);
    let body_ang = atan2(body_p.y, body_p.x);
    // Gentle organic membrane breathing + scalloped bell margin for herbivores.
    let organic_lobe = sin(body_ang * 5.0 + phase * 0.55 + seed * 6.28) * (0.045 * (1.0 - streamline * 0.6));
    let body_r = length(body_p) / (1.0 + organic_lobe);

    // Subtle bell underside scallop on pure herbivores.
    let bell_cut = mix(1.0, smoothstep(-0.56, -0.05, along + 0.08 * cos(lat * 6.0)), herb_w * 0.72);
    let body = smoothstep(1.03, 0.56, body_r) * bell_cut;
    let membrane = (smoothstep(1.07, 0.84, body_r) - smoothstep(0.84, 0.52, body_r)) * bell_cut;

    // --- B. Internal Translucent Anatomy (radial canals / glowing dorsal spine / core) ---
    let radial_canals = pow(0.5 + 0.5 * cos(body_ang * 6.0), 3.0) * smoothstep(0.82, 0.08, body_r) * herb_w;
    let dorsal_spine = exp(-abs(lat) * 9.5) * smoothstep(-0.88, -0.15, along)
        * smoothstep(0.85, 0.20, along) * (0.45 + 0.55 * social) * (1.0 - herb_w * 0.65);
    let nuc_r = length(vec2<f32>(along - 0.18, lat * 1.25));
    let core_glow = smoothstep(0.54, 0.0, nuc_r) * 0.72 + radial_canals * 0.58 + dorsal_spine * 0.75;

    // --- C. Swept Pectoral Manta Fins + Twin Amber Eyespots (Carnivores) ---
    var fins = 0.0;
    var eyes = 0.0;
    if (carn_w > 0.02) {
        let fin_along = along + 0.10 + abs(lat) * 0.56;
        let fin_span = mix(0.85, 1.38, carn_w);
        let fin_mask = smoothstep(0.32, 0.02, fin_along) * smoothstep(-0.56, -0.08, fin_along)
            * smoothstep(fin_span, 0.34, abs(lat));
        fins = fin_mask * smoothstep(0.24, 0.02, abs(fin_along + 0.14)) * carn_w;

        let eye_l = smoothstep(0.15, 0.0, length(vec2<f32>(along - 0.44, lat - 0.15)));
        let eye_r = smoothstep(0.15, 0.0, length(vec2<f32>(along - 0.44, lat + 0.15)));
        eyes = (eye_l + eye_r) * carn_w;
    }

    // --- D. Propulsion Appendages (Medusa Tendrils / Forked Caudal Fin / Whip Tail) ---
    var tail = 0.0;
    // 1) Flowing medusa tendrils (herbivores)
    if (herb_w > 0.05) {
        let t_mask = smoothstep(0.0, -0.28, along) * smoothstep(-2.15, -0.40, along);
        let t_amp = 0.12 + 0.11 * motion;
        for (var ti = -1; ti <= 1; ti = ti + 1) {
            let fi = f32(ti);
            let t_sway = sin(along * 3.8 + phase * 1.1 + fi * 1.35) * t_amp * (-along);
            let td = abs(across - fi * 0.25 - t_sway);
            let tw = mix(0.085, 0.024, clamp(-along * 0.48, 0.0, 1.0));
            tail += smoothstep(tw, 0.0, td) * t_mask * (0.78 - abs(fi) * 0.18) * herb_w;
        }
    }
    // 2) Forked caudal tail fin (streamlined schoolers & omnivores)
    let minnow_w = (1.0 - herb_w * 0.8) * (1.0 - carn_w * 0.75);
    if (minnow_w > 0.05) {
        let tx = -along - 0.68;
        let spread = clamp(tx * 0.56, 0.04, 0.56);
        let l_a = smoothstep(0.14, 0.015, abs(lat - spread * 0.68));
        let l_b = smoothstep(0.14, 0.015, abs(lat + spread * 0.68));
        let t_len = smoothstep(0.0, 0.20, tx) * smoothstep(1.08, 0.22, tx);
        tail += clamp((l_a + l_b) * t_len, 0.0, 1.0) * 0.85 * minnow_w;
    }
    // 3) Sinuous predatory whip flagellum (carnivores)
    if (carn_w > 0.05) {
        let whip_sway = sin(along * 4.6 + phase * 1.75) * (0.14 + 0.14 * motion)
            * clamp(-along - 0.45, 0.0, 1.65);
        let wd = abs(across - whip_sway);
        let ww = mix(0.13, 0.022, clamp((-along - 0.55) / 1.55, 0.0, 1.0));
        let whip = smoothstep(ww, 0.0, wd)
            * smoothstep(-0.45, -0.78, along)
            * smoothstep(-2.22, -0.92, along);
        tail += whip * 0.95 * carn_w;
    }
    tail = clamp(tail, 0.0, 1.0);

    // --- E. Evolved Sensory Antennae / Feelers (physically grows with sense_radius gene!) ---
    var antennae = 0.0;
    var antenna_tips = 0.0;
    if (antenna_len > 0.04) {
        let base_x = body_len * 0.72;
        let rel_x = along - base_x;
        let reach = smoothstep(-0.06, 0.06, rel_x) * smoothstep(antenna_len + 0.08, antenna_len * 0.35, rel_x);
        if (reach > 0.001) {
            let frac = clamp(rel_x / max(antenna_len, 0.05), 0.0, 1.0);
            let curve = 0.16 + frac * (0.28 + 0.16 * frac) + sin(phase * 0.9 + frac * 3.0) * 0.04 * frac;
            let ant_w = mix(0.062, 0.024, frac);
            let a_l = smoothstep(ant_w, 0.0, abs(lat - curve));
            let a_r = smoothstep(ant_w, 0.0, abs(lat + curve));
            antennae = clamp(a_l + a_r, 0.0, 1.0) * reach * 0.82;
        }
        // Glowing bioluminescent sensory bulbs right at the tips of both antennae.
        let tip_x = base_x + antenna_len;
        let tip_y = 0.16 + 0.44 + sin(phase * 0.9 + 3.0) * 0.04;
        let bulb_l = smoothstep(0.12, 0.0, length(vec2<f32>(along - tip_x, lat - tip_y)));
        let bulb_r = smoothstep(0.12, 0.0, length(vec2<f32>(along - tip_x, lat + tip_y)));
        antenna_tips = (bulb_l + bulb_r) * smoothstep(0.22, 0.75, sense_gene);
    }

    // --- F. Evolved Crystalline Carapace Spines (grows with armor gene!) ---
    var spines = 0.0;
    if (armor_w > 0.02) {
        let sp_ang = atan2(across, along) + sin(t * 0.6 + seed * 6.28) * 0.06;
        let ray = pow(max(0.0, cos(sp_ang * 8.0)), 6.0);
        let sp_inner = 0.62;
        let sp_outer = 0.88 + 0.56 * armor_w;
        spines = ray * smoothstep(sp_inner, sp_inner + 0.18, raw_r)
            * smoothstep(sp_outer, sp_inner + 0.22, raw_r) * armor_w;
    }

    // --- G. Newborn Mitosis Ring & Inspection / Clade Highlight Rings ---
    var birth_ring = 0.0;
    if (birth_prog < 0.98) {
        let br = mix(0.45, 1.45, birth_prog);
        birth_ring = smoothstep(0.14, 0.0, abs(raw_r - br)) * (1.0 - birth_prog);
    }

    var reticle = 0.0;
    var reticle_col = vec3<f32>(0.36, 0.94, 1.0);
    if (highlight > 0.75) {
        // Selected inspected organism: crisp rotating targeting reticle + 4 ticks.
        let r_ang = atan2(in.uv.y, in.uv.x) + t * 1.1;
        let ticks = smoothstep(0.45, 0.85, sin(r_ang * 4.0));
        let outer = smoothstep(0.10, 0.0, abs(raw_r - 2.08));
        let inner = smoothstep(0.07, 0.0, abs(raw_r - 1.56)) * 0.45;
        reticle = outer * (0.72 + 0.28 * ticks) + inner;
        reticle_col = mix(vec3<f32>(0.38, 0.95, 1.0), vec3<f32>(1.0, 0.88, 0.44), ticks * 0.5);
    } else if (highlight > 0.25) {
        // Living relative in the highlighted clade: soft luminous family aura ring.
        let pulse = 0.78 + 0.22 * sin(t * 3.0 + seed * 6.28);
        reticle = smoothstep(0.14, 0.0, abs(raw_r - 1.62)) * 0.52 * pulse;
        reticle_col = mix(in.color, vec3<f32>(0.82, 0.96, 1.0), 0.55);
    }

    // --- H. Bioluminescent Shading & HDR Composition ---
    let dim_mult = select(1.0, 0.36, highlight < -0.25);
    let boost_mult = select(1.0, 1.24, highlight > 0.25);
    let vitality = (0.44 + health * 1.12) * heartbeat * dim_mult * boost_mult;
    let vivid = pow(max(in.color, vec3<f32>(0.002)), vec3<f32>(0.76)) * vitality;
    let rim_tint = mix(vivid, vec3<f32>(0.88, 0.98, 1.0), 0.48 + armor_w * 0.28);

    let aura_r = raw_r / (1.38 + sense_gene * 0.48);
    let halo = pow(max(0.0, 1.0 - aura_r), 3.0) * (0.20 + sense_gene * 0.28);
    let spec = smoothstep(0.32, 0.0, length(vec2<f32>(along - 0.22, lat + 0.16))) * body * 0.36;

    let appendages = clamp(tail + fins * 0.82 + antennae * 0.85 + spines * 0.92, 0.0, 1.15);
    let interior = vivid * (body * 0.62 + core_glow * 0.82 + halo * 0.38);
    let rim = rim_tint * (membrane * (0.98 + armor_w * 0.42) + appendages * 0.76);
    let eye_rgb = vec3<f32>(1.45, 0.94, 0.38) * eyes * 1.25 * dim_mult;
    let tip_rgb = mix(vec3<f32>(0.65, 1.0, 0.96), vivid, 0.35) * antenna_tips * 1.15 * dim_mult;
    let spine_rgb = vec3<f32>(0.85, 0.95, 1.0) * spines * 0.45 * dim_mult;
    let birth_rgb = vec3<f32>(0.72, 1.05, 1.12) * birth_ring * 0.95;

    let rgb = interior + rim + eye_rgb + tip_rgb + spine_rgb + birth_rgb
        + vec3<f32>(1.0, 0.98, 0.92) * spec
        + reticle_col * reticle * 1.15;

    let shape_alpha = clamp(
        body * 0.92 + membrane * 0.78 + appendages * 0.72 + halo * 0.22
            + birth_ring * 0.75 + antenna_tips * 0.75,
        0.0,
        1.0,
    );
    let alpha = max(shape_alpha * (0.48 + health * 0.50) * mix(1.0, 0.55, select(0.0, 1.0, highlight < -0.25)), reticle * 0.92);
    if (alpha < 0.005) {
        discard;
    }

    return vec4<f32>(rgb, clamp(alpha, 0.0, 0.98));
}

// ---------------------------------------------------------------------------
// 4. Crisp FBM Plankton Clouds, Hydrothermal Vents & Carrion Wisps
// ---------------------------------------------------------------------------

struct FoodInstance {
    @location(0) data: vec4<f32>, // x, y, radius, intensity (0..1)
    @location(1) kind: f32,       // 0=emerald algae, 1=amber thermal vent, 2=carrion wisp
}

struct FoodVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) intensity: f32,
    @location(2) seed: f32,
    @location(3) kind: f32,
}

@vertex
fn food_vs(
    instance: FoodInstance,
    @builtin(vertex_index) vertex_index: u32,
) -> FoodVertexOutput {
    var out: FoodVertexOutput;

    let quad_pos = QUAD_VERTICES[vertex_index];
    let ascale = aspect_scale();
    let world_pos = instance.data.xy;
    let radius = instance.data.z;
    let screen_pos = world_to_screen(world_pos, ascale);

    let screen_radius =
        radius / uniforms.world_size * 2.0 * uniforms.camera_zoom * (0.48 + 0.52 * instance.data.w);

    out.position = vec4<f32>(screen_pos + quad_pos * screen_radius * ascale, 0.0, 1.0);
    out.uv = quad_pos;
    out.intensity = instance.data.w;
    out.seed = fract(radius * 0.137 + sin(world_pos.x * 0.017 + world_pos.y * 0.023) * 0.5 + 0.5);
    out.kind = instance.kind;
    return out;
}

@fragment
fn food_fs(in: FoodVertexOutput) -> @location(0) vec4<f32> {
    let intensity = in.intensity;
    let t = uniforms.time * 0.28;
    let p = in.uv;
    let r = length(p);
    if (r >= 0.99) {
        discard;
    }

    let swirl_ang = (1.0 - r) * 1.45 + t * 0.62 + in.seed * 6.28318;
    let ca = cos(swirl_ang * 0.42);
    let sa = sin(swirl_ang * 0.42);
    let sp = vec2<f32>(p.x * ca - p.y * sa, p.x * sa + p.y * ca);
    let n1 = fbm2(sp * 3.4 + vec2<f32>(in.seed * 9.0 + t * 0.6, -t * 0.45));
    let n2 = fbm2(sp * 6.4 + vec2<f32>(n1 * 1.8 - t * 0.45, n1 * 1.5 + t * 0.55));

    let edge_wobble = 0.72 + 0.22 * n1;
    let radial_mask = smoothstep(0.98, 0.70, r);
    let falloff = max(0.0, 1.0 - r / edge_wobble) * radial_mask;
    let filaments = falloff * falloff * (0.35 + 1.15 * n2);
    let core = pow(falloff, 3.0) * (0.45 + 0.75 * n1);

    // Twinkling microscopic plankton / mineral spores inside the cloud.
    let spore_p = sp * 11.5 + vec2<f32>(in.seed * 17.0, 0.0);
    let spore_cell = floor(spore_p);
    let spore_rnd = hash21(spore_cell);
    let spore_f = fract(spore_p) - 0.5;
    let spore_d = length(spore_f - (vec2<f32>(spore_rnd, fract(spore_rnd * 13.7)) - 0.5) * 0.5);
    let spore_twinkle = 0.5 + 0.5 * sin(uniforms.time * 2.5 + spore_rnd * 19.0);
    let spores = step(0.76, spore_rnd) * smoothstep(0.20, 0.0, spore_d) * falloff * radial_mask * spore_twinkle;

    // Distinct visual identity per resource type (no longer blowing out to white!).
    var lush = vec3<f32>(0.10, 0.68, 0.48);
    var glint = vec3<f32>(0.38, 0.98, 0.72);
    var spent = vec3<f32>(0.03, 0.14, 0.22);
    if (in.kind > 1.5) {
        // Carrion wisp: pale cyan-lavender organic snow
        lush = vec3<f32>(0.42, 0.58, 0.88);
        glint = vec3<f32>(0.78, 0.84, 1.00);
        spent = vec3<f32>(0.10, 0.14, 0.26);
    } else if (in.kind > 0.5) {
        // Hydrothermal mineral vent: warm amber-gold & copper shimmer
        lush = vec3<f32>(0.78, 0.44, 0.12);
        glint = vec3<f32>(1.05, 0.78, 0.34);
        spent = vec3<f32>(0.20, 0.10, 0.08);
    }

    let tint = mix(spent, lush, intensity);
    let field = (filaments * 0.48 + core * 0.55) * (0.28 + 0.72 * intensity);
    let rgb = tint * field + glint * (core * 0.24 + spores * 0.75) * intensity;

    return vec4<f32>(rgb, clamp(filaments * intensity, 0.0, 0.85));
}

// ---------------------------------------------------------------------------
// 5. Biological Effects: Predation Ripples, Shockwaves, Mutation Glints,
//    and Mitotic Division Fission Tethers
// ---------------------------------------------------------------------------

struct EffectInstance {
    @location(0) a: vec4<f32>, // x, y, aux_x (radius or x2), aux_y (0 or y2)
    @location(1) b: vec4<f32>, // life, life_step, kind, hue
}

struct EffectVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) life: f32,
    @location(2) kind: f32,
    @location(3) hue: f32,
}

@vertex
fn effect_vs(
    instance: EffectInstance,
    @builtin(vertex_index) vertex_index: u32,
) -> EffectVertexOutput {
    var out: EffectVertexOutput;

    let quad_pos = QUAD_VERTICES[vertex_index];
    let ascale = aspect_scale();
    let life = clamp(instance.b.x + uniforms.interpolation_factor * instance.b.y, 0.0, 1.0);
    let kind = instance.b.z;

    if (kind > 3.5) {
        // Kind 4: Mitotic fission tether stretching between parent (x, y) and daughter (aux_x, aux_y).
        let p0 = world_to_screen(instance.a.xy, ascale);
        let p1 = world_to_screen(instance.a.zw, ascale);
        let seg = p1 - p0;
        let seg_len = max(length(seg), 0.002);
        let dir = seg / seg_len;
        let perp = vec2<f32>(-dir.y, dir.x);
        let mid = (p0 + p1) * 0.5;
        let thickness = 0.0048 * uniforms.camera_zoom * (1.0 - life * 0.65);
        let pos = mid + dir * (quad_pos.x * (seg_len * 0.5 + thickness)) + perp * (quad_pos.y * thickness);

        out.position = vec4<f32>(pos, 0.0, 1.0);
        out.uv = quad_pos;
        out.life = life;
        out.kind = kind;
        out.hue = instance.b.w;
        return out;
    }

    let screen_pos = world_to_screen(instance.a.xy, ascale);
    let base_radius = instance.a.z;
    let screen_radius = base_radius / uniforms.world_size * 2.0 * uniforms.camera_zoom;

    out.position = vec4<f32>(screen_pos + quad_pos * screen_radius * ascale, 0.0, 1.0);
    out.uv = quad_pos;
    out.life = life;
    out.kind = kind;
    out.hue = instance.b.w;
    return out;
}

@fragment
fn effect_fs(in: EffectVertexOutput) -> @location(0) vec4<f32> {
    let life = in.life;
    let kind = in.kind;

    if (kind > 3.5) {
        // Kind 4: Glowing mitotic cytoplasm bridge pinching off at center.
        let along = abs(in.uv.x);
        let across = abs(in.uv.y);
        // Hourglass pinch in the middle as life advances from 0 → 1!
        let waist = mix(0.65, 0.05, life);
        let width = mix(waist, 0.85, along * along);
        let strand = smoothstep(width, 0.0, across) * smoothstep(1.0, 0.72, along);
        let fade = pow(1.0 - life, 1.3);
        let col = mix(hsv2rgb(in.hue, 0.78, 1.0), vec3<f32>(0.85, 1.0, 1.0), 0.45);
        let intensity = strand * fade * 0.95;
        if (intensity < 0.004) {
            discard;
        }
        return vec4<f32>(col * intensity, intensity);
    }

    let d = length(in.uv);
    if (d >= 0.99) {
        discard;
    }

    if (kind > 2.5) {
        // Kind 3: Speciation / mutation silver-gold 4-point starburst glint!
        let cross = exp(-abs(in.uv.x) * 14.0) * exp(-abs(in.uv.y) * 2.8)
            + exp(-abs(in.uv.y) * 14.0) * exp(-abs(in.uv.x) * 2.8);
        let ring_r = life * 0.82;
        let ring = exp(-pow((d - ring_r) / 0.08, 2.0));
        let core = exp(-d * 5.0) * (1.0 - life);
        let fade = pow(1.0 - life, 1.25);
        let col = mix(vec3<f32>(1.0, 0.94, 0.72), hsv2rgb(in.hue, 0.85, 1.0), 0.42);
        let intensity = (cross * 0.95 + ring * 0.85 + core * 1.1) * fade * smoothstep(0.98, 0.76, d);
        return vec4<f32>(col * intensity * 1.45, intensity);
    }

    let ring_r = life * 0.78;
    let thickness = 0.060 + 0.080 * life;
    let primary = exp(-pow((d - ring_r) / thickness, 2.0));
    let echo = exp(-pow((d - ring_r * 0.66) / (thickness * 0.8), 2.0)) * 0.35;
    let edge_mask = smoothstep(0.98, 0.78, d);
    let fade = pow(1.0 - life, 1.5);
    let intensity = (primary + echo) * fade * edge_mask;

    var col = mix(vec3<f32>(1.0, 0.42, 0.30), vec3<f32>(1.0, 0.86, 0.46), 1.0 - life); // predation strike
    var bright = 0.85;
    if (kind > 1.5) {
        col = hsv2rgb(in.hue, 0.82, 1.0); // selection shockwave (icy blue / crimson / violet)
        bright = 1.65;
    } else if (kind > 0.5) {
        col = mix(vec3<f32>(0.26, 0.96, 0.68), hsv2rgb(in.hue, 0.75, 1.0), 0.35); // bloom / food drop
        bright = 1.35;
    }

    return vec4<f32>(col * intensity * bright, intensity);
}

// ---------------------------------------------------------------------------
// 6. Multi-Depth Parallax Marine Snow (advected along curl ocean current)
// ---------------------------------------------------------------------------

struct MoteVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) alpha: f32,
    @location(2) tint: f32,
}

@vertex
fn mote_vs(
    @builtin(vertex_index) vertex_index: u32,
    @builtin(instance_index) instance_index: u32,
) -> MoteVertexOutput {
    var out: MoteVertexOutput;
    let quad_pos = QUAD_VERTICES[vertex_index];
    let ascale = aspect_scale();

    let idx = f32(instance_index) + 1.0;
    let bx = fract(idx * 0.7548776662) - 0.5;
    let by = fract(idx * 0.5698402910) - 0.5;
    let seed = fract(idx * 0.3819660113);
    let size_var = fract(idx * 0.6180339887);
    let depth = mix(0.65, 1.15, fract(idx * 0.41421356)); // gentle parallax depth

    let phase = uniforms.time * 0.10;
    let nx = bx * 6.2831853;
    let ny = by * 6.2831853;
    let u = -(sin(nx + phase) * sin(ny - phase * 0.73 - 1.3))
        - 0.45 * cos(2.0 * nx - ny + phase * 0.51 + 2.7);
    let v = -(cos(nx + phase) * cos(ny - phase * 0.73 - 1.3))
        - 0.90 * cos(2.0 * nx - ny + phase * 0.51 + 2.7);

    let cycle = fract(uniforms.time * 0.045 + seed);
    let life_fade = sin(cycle * 3.14159265);
    let norm_pos = vec2<f32>(bx, by) + vec2<f32>(u, v) * (cycle - 0.5) * 0.14;
    let world_pos = norm_pos * uniforms.world_size;

    let ws = uniforms.world_size;
    let wx = (world_pos.x + ws * 0.5) / ws * 2.0 - 1.0;
    let wy = -((world_pos.y + ws * 0.5) / ws * 2.0 - 1.0);
    let screen_pos = vec2<f32>(wx + uniforms.camera_x * depth, wy + uniforms.camera_y * depth)
        * uniforms.camera_zoom * ascale;

    let screen_radius = (0.0020 + size_var * 0.0024) * uniforms.camera_zoom * depth;
    let twinkle = 0.70 + 0.30 * sin(uniforms.time * (1.2 + size_var * 1.4) + seed * 6.28318);

    out.position = vec4<f32>(screen_pos + quad_pos * screen_radius * ascale, 0.0, 1.0);
    out.uv = quad_pos;
    out.alpha = life_fade * twinkle * mix(0.55, 1.0, (depth - 0.65) * 2.0);
    out.tint = seed;
    return out;
}

@fragment
fn mote_fs(in: MoteVertexOutput) -> @location(0) vec4<f32> {
    let soft = pow(max(0.0, 1.0 - length(in.uv)), 2.4);
    let col = mix(vec3<f32>(0.20, 0.48, 0.86), vec3<f32>(0.22, 0.76, 0.70), in.tint);
    let intensity = soft * in.alpha * 0.32;
    return vec4<f32>(col * intensity, intensity);
}
