// Evo v2 — Dark-Field Bioluminescent Microscopy & Evo-Devo WebGPU Shaders.
//
// Renders:
//   1. Seamless world-space aquatic habitat (volumetric sunlight shafts, caustics, currents)
//   2. Physical sculpted basalt reef outcrops with sunlit rim caustics
//   3. Parallax marine snow motes
//   4. Discrete drifting organic nutrient droplets (plankton / mineral vents / carrion)
//   5. Fluid wake ribbons behind beating flagella (drawn into half-res trail target)
//   6. Translucent cytoplasmic membrane bridges fusing multi-cell bodies seamlessly
//   7. Organ-specific cellular micro-anatomy (Core nucleus, Chloroplast thylakoids,
//      beating sinusoidal Flagellum tails, golden Eye-cup lenses + sight cones,
//      crimson Jaw mandibles, iridescent hexagonal Armor plates, Gen-0 Ancestor halos)
//   8. Mitotic fission tethers, bite sparks, armor deflections, and speciation glints

struct SimulationUniforms {
    world_size: f32,
    interpolation_factor: f32,
    camera_zoom: f32,
    camera_x: f32,
    camera_y: f32,
    creature_scale: f32,
    color_mode: f32,    // 0=Anatomy, 1=Lineage, 2=Neural, 3=Energy
    aspect: f32,
    time: f32,
    habitat_mode: f32,  // 0=TidalPool, 1=AbyssalGradient, 2=OpenPelagic, 3=PrimordialSoup
    shock_dim: f32,     // 0..1 solar dimming
    shock_mutagen: f32, // 0..1 mutagen pulse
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
// 1. Living Aquatic Habitat Backdrop (Sunlight Shafts, Caustics, Currents)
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
    let w = in.ndc / (uniforms.camera_zoom * ascale) - vec2<f32>(uniforms.camera_x, uniforms.camera_y);
    let wx = w.x;
    let wy = -w.y; // -1 = top sunlit surface, +1 = bottom benthic floor
    let t = uniforms.time;

    // Slowly rippling underwater caustic network.
    let c1 = fbm2(vec2<f32>(wx, wy) * 3.2 + vec2<f32>(t * 0.045, -t * 0.036));
    let c2 = fbm2(vec2<f32>(wx, wy) * 6.0 + vec2<f32>(c1 * 1.45 - t * 0.035, c1 * 1.15 + t * 0.042));
    let caustic = pow(clamp(c2, 0.0, 1.0), 2.2);

    // Subtle divergence-free ocean current contours.
    let phase = t * 0.095;
    let nx = wx * 3.14159265;
    let ny = wy * 3.14159265;
    let psi = sin(nx + phase) * cos(ny - phase * 0.71 - 1.3)
        + 0.42 * sin(2.0 * nx - ny + phase * 0.47 + 2.7);
    let stream_ribbon = pow(1.0 - abs(sin(psi * 4.5)), 16.0) * 0.48;

    // Volumetric descending sun-shafts (physical euphotic light cue!).
    let shaft_a = 0.5 + 0.5 * sin(wx * 5.2 + wy * 1.1 + t * 0.24);
    let shaft_b = 0.5 + 0.5 * sin(wx * 9.6 + wy * 1.8 - t * 0.18 + 1.4);
    let sun_rays = pow(shaft_a * 0.6 + shaft_b * 0.4, 2.2);
    let sun_dim = 1.0 - uniforms.shock_dim * 0.76;

    var base_col = vec3<f32>(0.006, 0.014, 0.032);
    var caustic_tint = vec3<f32>(0.022, 0.068, 0.092);
    var sun_light = 0.0;

    if (uniforms.habitat_mode < 0.5) {
        // 0 = TidalPool: sunlit emerald-aqua upper water fading into deep indigo reef floor.
        let depth = clamp((wy + 1.0) * 0.5, 0.0, 1.0);
        sun_light = pow(clamp(1.0 - depth * 0.96, 0.0, 1.0), 1.45) * sun_dim;
        base_col = mix(
            vec3<f32>(0.005, 0.011, 0.028),
            vec3<f32>(0.012, 0.056, 0.072),
            sun_light,
        );
        caustic_tint = mix(
            vec3<f32>(0.020, 0.036, 0.075),
            vec3<f32>(0.048, 0.150, 0.145),
            sun_light,
        );
        // Subtle warm benthic glow near the three lower hydrothermal vents.
        let vent_glow = exp(-pow(wy - 0.64, 2.0) * 9.0) * 0.55;
        base_col += vec3<f32>(0.042, 0.022, 0.010) * vent_glow;
    } else if (uniforms.habitat_mode < 1.5) {
        // 1 = AbyssalGradient: sunlit coral left shallows vs dark cobalt right abyss.
        let leftness = smoothstep(0.28, -0.30, wx);
        sun_light = leftness * sun_dim;
        base_col = mix(
            vec3<f32>(0.006, 0.011, 0.036),
            vec3<f32>(0.012, 0.054, 0.064),
            sun_light,
        );
        caustic_tint = mix(
            vec3<f32>(0.020, 0.038, 0.098),
            vec3<f32>(0.045, 0.135, 0.125),
            sun_light,
        );
        // Right-side abyssal mineral vent warmth.
        let right_warm = smoothstep(0.15, 0.72, wx) * exp(-wy * wy * 1.4);
        base_col += vec3<f32>(0.036, 0.018, 0.010) * right_warm;
    } else if (uniforms.habitat_mode < 2.5) {
        // 2 = OpenPelagic: swirling cobalt ocean with moving sunlit caustic pools.
        let pool = 0.5 + 0.5 * cos(wx * 2.1 + t * 0.05) * cos(wy * 2.1 - t * 0.04);
        sun_light = (0.28 + 0.65 * pool) * sun_dim;
        base_col = mix(
            vec3<f32>(0.006, 0.016, 0.042),
            vec3<f32>(0.010, 0.046, 0.082),
            sun_light,
        );
        caustic_tint = vec3<f32>(0.028, 0.095, 0.135);
    } else {
        // 3 = PrimordialSoup: warm jade-amber sunlit tide basin.
        let depth = clamp((wy + 1.0) * 0.5, 0.0, 1.0);
        sun_light = pow(clamp(1.0 - depth * 0.72, 0.0, 1.0), 1.15) * sun_dim;
        base_col = mix(
            vec3<f32>(0.010, 0.018, 0.026),
            vec3<f32>(0.022, 0.058, 0.052),
            sun_light,
        );
        caustic_tint = vec3<f32>(0.055, 0.125, 0.098);
    }

    // Add gentle volumetric light shafts in sunlit water.
    base_col += vec3<f32>(0.020, 0.068, 0.072) * sun_rays * sun_light * 0.65;

    // Ecological shock tinting.
    if (uniforms.shock_dim > 0.001) {
        base_col = mix(base_col, vec3<f32>(0.004, 0.009, 0.028), uniforms.shock_dim * 0.55);
    }
    if (uniforms.shock_mutagen > 0.001) {
        let pulse = 0.65 + 0.35 * sin(t * 2.3 + length(vec2<f32>(wx, wy)) * 4.5);
        caustic_tint += vec3<f32>(0.090, 0.025, 0.145) * uniforms.shock_mutagen * pulse;
    }

    // Seamless widescreen perimeter (no dark vertical sidebars).
    let edge_d = max(abs(wx), abs(wy));
    let in_world = smoothstep(1.24, 0.92, edge_d);
    let rim_line = smoothstep(0.016, 0.0, abs(edge_d - 0.992)) * 0.022;

    let col = (base_col + caustic_tint * (caustic * 0.76 + stream_ribbon * 0.22))
        * (0.82 + 0.18 * in_world)
        + vec3<f32>(0.042, 0.088, 0.128) * rim_line;
    return vec4<f32>(col, 1.0);
}

// ---------------------------------------------------------------------------
// 2. Sculpted Basalt Reef Outcrops (Physical Obstacles)
// ---------------------------------------------------------------------------

struct RockInput {
    @location(0) data: vec4<f32>, // x, y, radius, seed
}

struct RockOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) seed: f32,
}

@vertex
fn rock_vs(inst: RockInput, @builtin(vertex_index) vi: u32) -> RockOut {
    var out: RockOut;
    let q = QUAD_VERTICES[vi];
    let ascale = aspect_scale();
    let sc = world_to_screen(inst.data.xy, ascale);
    let sr = (inst.data.z * 1.18) / uniforms.world_size * 2.0 * uniforms.camera_zoom;
    out.pos = vec4<f32>(sc + q * sr * ascale, 0.0, 1.0);
    out.uv = q * 1.18;
    out.seed = inst.data.w;
    return out;
}

@fragment
fn rock_fs(in: RockOut) -> @location(0) vec4<f32> {
    let p = in.uv;
    let ang = atan2(p.y, p.x);
    let wobble = 0.065 * sin(ang * 3.0 + in.seed * 2.1)
        + 0.042 * cos(ang * 5.0 - in.seed * 3.7)
        + 0.024 * sin(ang * 8.0 + in.seed);
    let r = length(p) + wobble;
    if (r > 1.04) {
        discard;
    }

    let n = fbm2(p * 3.6 + vec2<f32>(in.seed * 4.3, in.seed * 2.7));
    let rock_mask = smoothstep(1.02, 0.92, r);
    // Top-lit volcanic basalt surface with subtle sunlit aqua rim caustics.
    let light_dir = normalize(vec2<f32>(-0.25, 0.95)); // top-left sunlight in UV (+y = up on screen)
    let normal_xy = p / max(r, 0.001);
    let rim_light = max(0.0, dot(normal_xy, light_dir));
    let edge_rim = smoothstep(0.68, 0.96, r) * rim_light;
    let caustic_shimmer = 0.55 + 0.45 * sin(p.x * 8.0 + uniforms.time * 0.9 + in.seed);

    let basalt_dark = vec3<f32>(0.014, 0.022, 0.038);
    let basalt_mid = vec3<f32>(0.032, 0.052, 0.078);
    var col = mix(basalt_dark, basalt_mid, n * (0.45 + 0.55 * rim_light));
    // Sunlit cyan rim highlight + subtle mineral moss flecks.
    let rim_col = vec3<f32>(0.10, 0.34, 0.40) * (1.0 - uniforms.shock_dim * 0.65);
    col += rim_col * edge_rim * (0.65 + 0.55 * caustic_shimmer);

    // Subtle soft ambient occlusion shadow halo outside the rock perimeter.
    let ao_halo = smoothstep(1.04, 0.92, r) * (1.0 - rock_mask);
    let alpha = clamp(rock_mask * 0.96 + ao_halo * 0.35, 0.0, 0.98);
    return vec4<f32>(col * rock_mask, alpha);
}

// ---------------------------------------------------------------------------
// 3. Parallax Marine Snow Motes
// ---------------------------------------------------------------------------

struct MoteOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) alpha: f32,
    @location(2) tint: f32,
}

@vertex
fn mote_vs(@builtin(instance_index) ii: u32, @builtin(vertex_index) vi: u32) -> MoteOut {
    var out: MoteOut;
    let id = f32(ii);
    let h1 = hash21(vec2<f32>(id * 1.13 + 3.7, 17.3));
    let h2 = hash21(vec2<f32>(id * 2.71 + 9.1, 41.9));
    let depth = 0.30 + 0.70 * hash21(vec2<f32>(id * 0.67 + 1.9, 83.1));
    let t = uniforms.time;
    let wx = (h1 * 2.0 - 1.0) + sin(t * (0.04 + 0.04 * depth) + id * 0.7) * 0.06;
    let wy = (h2 * 2.0 - 1.0) + cos(t * (0.035 + 0.03 * depth) + id * 1.1) * 0.05;
    let ascale = aspect_scale();
    let p = vec2<f32>(wx + uniforms.camera_x * depth, wy + uniforms.camera_y * depth)
        * (0.65 + 0.35 * depth) * uniforms.camera_zoom * ascale;
    let wrapped = fract(p * 0.5 + 0.5) * 2.0 - 1.0;
    let sz = (0.0022 + 0.0036 * depth) * clamp(uniforms.camera_zoom * 0.5 + 0.5, 0.7, 1.8);
    let q = QUAD_VERTICES[vi];
    out.pos = vec4<f32>(wrapped + q * sz * ascale, 0.0, 1.0);
    out.uv = q;
    out.alpha = (0.07 + 0.14 * depth) * (0.65 + 0.35 * sin(t * 0.9 + id * 2.3));
    out.tint = h1;
    return out;
}

@fragment
fn mote_fs(in: MoteOut) -> @location(0) vec4<f32> {
    let d = length(in.uv);
    if (d > 1.0) {
        discard;
    }
    let glow = exp(-d * d * 4.5);
    let col = mix(vec3<f32>(0.22, 0.68, 0.85), vec3<f32>(0.45, 0.88, 0.75), in.tint);
    return vec4<f32>(col * glow * in.alpha, glow * in.alpha);
}

// ---------------------------------------------------------------------------
// 4. Discrete Organic Nutrient Droplets (Plankton / Mineral Vents / Carrion)
// ---------------------------------------------------------------------------

struct NutrientInput {
    @location(0) data: vec4<f32>, // x, y, radius, floor=kind + fract=intensity
}

struct NutrientOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) kind: f32,
    @location(2) intensity: f32,
    @location(3) seed: f32,
}

@vertex
fn nutrient_vs(inst: NutrientInput, @builtin(vertex_index) vi: u32) -> NutrientOut {
    var out: NutrientOut;
    let q = QUAD_VERTICES[vi];
    let ascale = aspect_scale();
    let sc = world_to_screen(inst.data.xy, ascale);
    let kind = floor(inst.data.w);
    let intensity = fract(inst.data.w);
    let sr = (inst.data.z * 2.6 * uniforms.creature_scale)
        / uniforms.world_size * 2.0 * uniforms.camera_zoom;
    out.pos = vec4<f32>(sc + q * sr * ascale, 0.0, 1.0);
    out.uv = q;
    out.kind = kind;
    out.intensity = intensity;
    out.seed = fract(inst.data.x * 0.031 + inst.data.y * 0.047);
    return out;
}

@fragment
fn nutrient_fs(in: NutrientOut) -> @location(0) vec4<f32> {
    let r = length(in.uv);
    if (r >= 1.0) {
        discard;
    }
    let pulse = 0.85 + 0.15 * sin(uniforms.time * 2.8 + in.seed * 19.0);
    let core = smoothstep(0.42, 0.06, r);
    let halo = exp(-r * r * 5.2) * 0.55;

    var base = vec3<f32>(0.18, 0.92, 0.64); // 0 = emerald plankton
    var hot = vec3<f32>(0.72, 1.00, 0.88);
    if (in.kind > 1.5) {
        base = vec3<f32>(0.70, 0.62, 1.00); // 2 = pearl-lavender carrion detritus
        hot = vec3<f32>(0.96, 0.92, 1.00);
    } else if (in.kind > 0.5) {
        base = vec3<f32>(1.00, 0.64, 0.22); // 1 = warm amber hydrothermal mineral
        hot = vec3<f32>(1.00, 0.90, 0.58);
    }

    let col = (base * halo + hot * core * 0.95) * (0.45 + 0.55 * in.intensity) * pulse;
    return vec4<f32>(col, clamp((core + halo) * 0.9, 0.0, 1.0));
}

// ---------------------------------------------------------------------------
// 5. Shared Cell Instance Input + Color Lens Resolver
// ---------------------------------------------------------------------------

struct CellInput {
    @location(0) prev_curr_pos: vec4<f32>, // prev_x, prev_y, x, y
    @location(1) radius_color: vec4<f32>,  // radius, r, g, b
    @location(2) organ_a: vec4<f32>,       // cell_type, world_angle, health, neural_activity
    @location(3) organ_b: vec4<f32>,       // phase_drive, birth_progress, highlight, ancestor_flag
}

fn organ_palette(cell_type: f32) -> vec3<f32> {
    if (cell_type < 0.5) {
        return vec3<f32>(0.45, 0.85, 0.96); // 0 Core
    }
    if (cell_type < 1.5) {
        return vec3<f32>(0.16, 0.94, 0.54); // 1 Photo (Chloroplast emerald)
    }
    if (cell_type < 2.5) {
        return vec3<f32>(0.24, 0.86, 1.00); // 2 Flagellum (Electric aqua)
    }
    if (cell_type < 3.5) {
        return vec3<f32>(1.00, 0.82, 0.28); // 3 Eye (Golden photoreceptor)
    }
    if (cell_type < 4.5) {
        return vec3<f32>(1.00, 0.30, 0.34); // 4 Jaw (Crimson mandible)
    }
    return vec3<f32>(0.76, 0.68, 0.98);     // 5 Armor (Iridescent chitin pearl-violet)
}

fn resolve_cell_color(lineage_rgb: vec3<f32>, organ_a: vec4<f32>) -> vec3<f32> {
    let mode = uniforms.color_mode;
    let ctype = organ_a.x;
    if (mode > 2.5) {
        // 3 = Energy health heat
        return hsv2rgb((1.0 - clamp(organ_a.z, 0.0, 1.0)) * 0.58, 0.88, 1.0);
    }
    if (mode > 1.5) {
        // 2 = Live CTRNN neural activity lens
        let act = clamp(organ_a.w, 0.0, 1.0);
        return mix(vec3<f32>(0.10, 0.28, 0.56), vec3<f32>(1.00, 0.88, 0.34), act);
    }
    if (mode > 0.5) {
        // 1 = Pure phylogenetic lineage colour
        return lineage_rgb;
    }
    // 0 = Anatomy (default): blend species lineage pigment with unmistakable functional organ tint!
    let org_col = organ_palette(ctype);
    if (ctype < 0.5) {
        // Core carries full vivid lineage colour so every species reads immediately!
        return lineage_rgb;
    }
    return mix(lineage_rgb, org_col, 0.62);
}

// ---------------------------------------------------------------------------
// 6. Bioluminescent Fluid Wake Ribbons (Half-Res Trail Target)
// ---------------------------------------------------------------------------

struct WakeOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec3<f32>,
    @location(2) alpha: f32,
}

@vertex
fn wake_vs(inst: CellInput, @builtin(vertex_index) vi: u32) -> WakeOut {
    var out: WakeOut;
    let q = QUAD_VERTICES[vi];
    let ascale = aspect_scale();
    let pos = mix(inst.prev_curr_pos.xy, inst.prev_curr_pos.zw, uniforms.interpolation_factor);
    let delta = inst.prev_curr_pos.zw - inst.prev_curr_pos.xy;
    let spd = length(delta);
    let ctype = inst.organ_a.x;

    // Flagella & moving cores leave luminous hydrodynamic wakes.
    let is_flag = step(1.5, ctype) * step(ctype, 2.5);
    let wake_strength = clamp(spd * 0.42 + is_flag * 0.24, 0.0, 1.0);
    let dir = select(vec2<f32>(cos(inst.organ_a.y), sin(inst.organ_a.y)), delta / max(spd, 1e-4), spd > 0.03);
    let perp = vec2<f32>(-dir.y, dir.x);

    let r_world = inst.radius_color.x * uniforms.creature_scale;
    let tail_len = r_world * (0.9 + wake_strength * 2.2 + is_flag * 1.1);
    let tail_w = r_world * (0.55 + is_flag * 0.22);
    let world_off = dir * (q.x * tail_len - tail_len * 0.45) + perp * (q.y * tail_w);
    let sc = world_to_screen(pos + world_off, ascale);

    let hi = inst.organ_b.z;
    let hi_mul = select(select(1.0, 1.45, hi > 0.25), 0.12, hi < -0.2);

    out.pos = vec4<f32>(sc, 0.0, 1.0);
    out.uv = q;
    out.color = resolve_cell_color(inst.radius_color.yzw, inst.organ_a);
    out.alpha = wake_strength * (0.12 + 0.14 * is_flag) * hi_mul;
    return out;
}

@fragment
fn wake_fs(in: WakeOut) -> @location(0) vec4<f32> {
    let x = in.uv.x;
    let y = in.uv.y;
    let taper = clamp((x + 1.0) * 0.5, 0.0, 1.0);
    let profile = exp(-y * y * (3.2 + 3.5 * (1.0 - taper))) * taper * (1.0 - taper * 0.35);
    let a = profile * in.alpha;
    if (a < 0.002) {
        discard;
    }
    return vec4<f32>(in.color * a, a);
}

// ---------------------------------------------------------------------------
// 7. Translucent Cytoplasmic Cell Bridges (Fusing Multi-Cell Bodies)
// ---------------------------------------------------------------------------

struct BondInput {
    @location(0) endpoints: vec4<f32>, // x0, y0, x1, y1
    @location(1) color_meta: vec4<f32>, // r, g, b, width (+/-100 highlight encoding)
}

struct BondOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec3<f32>,
    @location(2) alpha: f32,
}

@vertex
fn bond_vs(inst: BondInput, @builtin(vertex_index) vi: u32) -> BondOut {
    var out: BondOut;
    let q = QUAD_VERTICES[vi];
    let ascale = aspect_scale();
    let p0 = inst.endpoints.xy;
    let p1 = inst.endpoints.zw;
    let mid = (p0 + p1) * 0.5;
    let d = p1 - p0;
    let len = max(length(d), 0.1);
    let dir = d / len;
    let perp = vec2<f32>(-dir.y, dir.x);

    var raw_w = inst.color_meta.w;
    var hi_mul = 1.0;
    if (raw_w > 50.0) {
        raw_w -= 100.0;
        hi_mul = 1.35;
    } else if (raw_w < -50.0) {
        raw_w += 100.0;
        hi_mul = 0.22;
    }

    let half_w = max(raw_w, 1.4) * uniforms.creature_scale * 0.85;
    let world_p = mid + dir * (q.x * len * 0.56) + perp * (q.y * half_w);
    out.pos = vec4<f32>(world_to_screen(world_p, ascale), 0.0, 1.0);
    out.uv = q;
    out.color = inst.color_meta.xyz;
    out.alpha = hi_mul;
    return out;
}

@fragment
fn bond_fs(in: BondOut) -> @location(0) vec4<f32> {
    // Hourglass-pinched gelatinous cytoplasmic bridge + luminous inner nerve filament.
    let pinch = 0.72 + 0.28 * in.uv.x * in.uv.x;
    let ay = abs(in.uv.y) / pinch;
    if (ay > 1.0) {
        discard;
    }
    let body = smoothstep(1.0, 0.25, ay) * (1.0 - 0.18 * in.uv.x * in.uv.x);
    let nerve = exp(-ay * ay * 16.0) * 0.55;
    let col = in.color * (0.42 * body) + mix(in.color, vec3<f32>(0.92, 0.98, 1.0), 0.55) * nerve;
    let alpha = clamp(body * 0.62 * in.alpha, 0.0, 0.88);
    return vec4<f32>(col * in.alpha, alpha);
}

// ---------------------------------------------------------------------------
// 8. Dark-Field Microscopy Cellular Organelles (Core / Photo / Flagellum / Eye / Jaw / Armor)
// ---------------------------------------------------------------------------

struct CellOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>, // local cell coords oriented with +x along organ world_angle!
    @location(1) color: vec3<f32>,
    @location(2) lineage: vec3<f32>,
    @location(3) organ_a: vec4<f32>,
    @location(4) organ_b: vec4<f32>,
}

@vertex
fn cell_vs(inst: CellInput, @builtin(vertex_index) vi: u32) -> CellOut {
    var out: CellOut;
    let q = QUAD_VERTICES[vi];
    let ascale = aspect_scale();
    let pos = mix(inst.prev_curr_pos.xy, inst.prev_curr_pos.zw, uniforms.interpolation_factor);
    let ctype = inst.organ_a.x;
    let angle = inst.organ_a.y;
    let hi = inst.organ_b.z;

    // Expand quad cleanly for beating flagellum whip-tails, optical eye cones, jaws & reticle!
    var pad = 1.45;
    if (ctype > 1.5 && ctype < 2.5) {
        pad = 2.95; // room for long undulating flagellum whip-tail!
    } else if (ctype > 2.5 && ctype < 3.5 && hi > 0.35) {
        pad = 4.20; // room for live illuminated photoreceptor sight cone when inspected!
    } else if (ctype > 3.5 && ctype < 4.5) {
        pad = 1.95; // room for protruding curved jaw mandibles!
    } else if (hi > 0.75 || inst.organ_b.w > 0.5) {
        pad = 2.65; // room for rotating optical reticle or Gen-0 ancestor halo!
    }

    let r_world = inst.radius_color.x * uniforms.creature_scale * pad;
    let ca = cos(angle);
    let sa = sin(angle);
    // Rotate quad into world space so +x in fragment UV points outward along `world_angle`.
    let local = q * r_world;
    let world_off = vec2<f32>(local.x * ca - local.y * sa, local.x * sa + local.y * ca);
    let sc = world_to_screen(pos + world_off, ascale);

    out.pos = vec4<f32>(sc, 0.0, 1.0);
    out.uv = q * pad;
    out.lineage = inst.radius_color.yzw;
    out.color = resolve_cell_color(inst.radius_color.yzw, inst.organ_a);
    out.organ_a = inst.organ_a;
    out.organ_b = inst.organ_b;
    return out;
}

@fragment
fn cell_fs(in: CellOut) -> @location(0) vec4<f32> {
    let p = in.uv; // unit circle = cell radius 1.0, +x = organ outward direction
    let r = length(p);
    let ctype = in.organ_a.x;
    let health = clamp(in.organ_a.z, 0.15, 1.0);
    let neural = clamp(in.organ_a.w, 0.0, 1.0);
    let phase_drive = in.organ_b.x;
    let birth = clamp(in.organ_b.y, 0.0, 1.0);
    let hi = in.organ_b.z;
    let is_ancestor = in.organ_b.w;

    let dim_mul = select(select(1.0, 1.24, hi > 0.35), 0.24, hi < -0.2);
    let lum = (0.68 + 0.42 * health) * dim_mul;
    let col = in.color;
    let white = vec3<f32>(0.96, 0.99, 1.00);

    var rgb = vec3<f32>(0.0);
    var alpha = 0.0;

    // ------------------------------------------------------------------
    // Organ-specific dark-field microscopy sculpting
    // ------------------------------------------------------------------
    if (ctype < 0.5) {
        // 0: CORE SOMA — glowing translucent cytoplasm + pulsing inner nucleus + organelles
        let body = smoothstep(1.04, 0.86, r);
        let membrane = smoothstep(0.22, 0.0, abs(r - 0.92));
        let fresnel = pow(clamp(r, 0.0, 1.0), 2.4) * body;
        let pulse = 0.86 + 0.14 * sin(uniforms.time * 3.4 + phase_drive * 6.28);
        let nucleus = smoothstep(0.44 * pulse, 0.10, r);
        let nucleolus = smoothstep(0.18, 0.03, r);
        let cyto = 0.5 + 0.5 * sin(p.x * 9.0 + p.y * 7.0 + uniforms.time * 1.4);

        let inner = col * (0.26 + 0.20 * cyto) + mix(col, white, 0.55) * nucleus * 0.72 + white * nucleolus * 0.55;
        let rim = mix(col, white, 0.42) * (membrane * 0.85 + fresnel * 0.48);
        rgb = (inner * body + rim) * lum;
        alpha = clamp(body * 0.86 + membrane * 0.35, 0.0, 0.96);

        // Newborn mitosis gleam ring
        if (birth < 0.98) {
            let b_r = 1.0 + (1.0 - birth) * 0.55;
            let b_ring = smoothstep(0.12, 0.0, abs(r - b_r)) * (1.0 - birth);
            rgb += mix(col, white, 0.6) * b_ring * 1.25;
            alpha = max(alpha, b_ring * 0.85);
        }

        // Gen-0 Reintroduced Ancestor dashed pale-gold marker ring
        if (is_ancestor > 0.5) {
            let ang = atan2(p.y, p.x);
            let dash = step(0.0, sin(ang * 8.0 + uniforms.time * 1.5));
            let ring = smoothstep(0.11, 0.0, abs(r - 1.45)) * dash;
            rgb += vec3<f32>(1.0, 0.94, 0.72) * ring * 1.1;
            alpha = max(alpha, ring * 0.9);
        }

        // Inspected specimen optical microscope reticle
        if (hi > 0.75) {
            let ang = atan2(p.y, p.x) + uniforms.time * 0.65;
            let ticks = step(0.35, abs(sin(ang * 2.0)));
            let reticle = smoothstep(0.10, 0.0, abs(r - 1.92)) * ticks;
            let glow_ring = smoothstep(0.28, 0.0, abs(r - 1.50)) * 0.35;
            rgb += vec3<f32>(0.88, 0.97, 1.0) * (reticle * 1.35 + glow_ring);
            alpha = max(alpha, clamp(reticle * 0.95 + glow_ring, 0.0, 1.0));
        } else if (hi > 0.35) {
            // Clade member soft luminous halo
            let halo = smoothstep(0.26, 0.0, abs(r - 1.34)) * 0.55;
            rgb += mix(col, white, 0.45) * halo;
            alpha = max(alpha, halo * 0.8);
        }
    } else if (ctype < 1.5) {
        // 1: CHLOROPLAST (Photo) — emerald translucent disc + concentric glowing thylakoid rings
        let body = smoothstep(1.04, 0.84, r);
        let membrane = smoothstep(0.18, 0.0, abs(r - 0.92));
        let ang = atan2(p.y, p.x);
        let petals = 0.5 + 0.5 * cos(ang * 6.0);
        let thylakoid = smoothstep(0.16, 0.0, abs(r - 0.52 - 0.08 * petals));
        let core_spot = smoothstep(0.30, 0.06, r);
        let emerald = vec3<f32>(0.22, 1.00, 0.62);

        rgb = (col * (0.34 + 0.25 * core_spot) * body
            + mix(col, emerald, 0.55) * (thylakoid * 0.85 + membrane * 0.75)
            + white * core_spot * 0.32) * lum;
        alpha = clamp(body * 0.84 + membrane * 0.32, 0.0, 0.95);
    } else if (ctype < 2.5) {
        // 2: FLAGELLUM — muscular basal bulb + live undulating sinusoidal whip-tail extending along +x!
        let bulb = smoothstep(0.95, 0.72, r);
        let bulb_rim = smoothstep(0.18, 0.0, abs(r - 0.82));

        // Whip tail starts at x = 0.35 and waves outward to x = 2.80!
        let tail_t = clamp((p.x - 0.30) / 2.45, 0.0, 1.0);
        let wave_freq = 7.5 + phase_drive * 5.0;
        let wave_amp = (0.14 + 0.42 * tail_t) * (0.45 + 0.85 * phase_drive);
        let wave_y = sin(tail_t * wave_freq - uniforms.time * (8.5 + phase_drive * 6.0)) * wave_amp;
        let tail_dist = abs(p.y - wave_y);
        let tail_width = mix(0.28, 0.045, tail_t);
        let in_tail = step(0.25, p.x) * step(p.x, 2.78);
        let whip = smoothstep(tail_width, tail_width * 0.22, tail_dist) * in_tail * (1.0 - tail_t * 0.35);
        let fin_glow = exp(-tail_dist * tail_dist / max(tail_width * tail_width * 2.4, 0.008))
            * in_tail * (1.0 - tail_t * 0.4) * 0.42;

        let aqua = mix(col, vec3<f32>(0.42, 0.94, 1.00), 0.45);
        rgb = (col * 0.42 * bulb
            + mix(col, white, 0.45) * bulb_rim * 0.80
            + mix(aqua, white, 0.40) * whip * 1.15
            + aqua * fin_glow) * lum;
        alpha = clamp(max(bulb * 0.84 + bulb_rim * 0.25, whip * 0.92 + fin_glow * 0.6), 0.0, 0.96);
    } else if (ctype < 3.5) {
        // 3: EYE (Photoreceptor) — warm golden eye-cup + dark pupil + specular cornea lens!
        let body = smoothstep(1.02, 0.84, r);
        let rim = smoothstep(0.18, 0.0, abs(r - 0.90));
        // Forward-offset pupil & glistening specular highlight pointing along +x.
        let pupil_d = length(p - vec2<f32>(0.34, 0.0));
        let iris = smoothstep(0.62, 0.40, pupil_d) * body;
        let pupil = smoothstep(0.32, 0.18, pupil_d) * body;
        let glint = smoothstep(0.16, 0.03, length(p - vec2<f32>(0.46, 0.16)));

        let gold = mix(col, vec3<f32>(1.00, 0.86, 0.32), 0.55);
        var cell_rgb = (col * 0.38 * body + gold * (iris * 0.95 + rim * 0.85)) * (1.0 - pupil * 0.88)
            + white * glint * 1.35;
        var cell_a = clamp(body * 0.92 + rim * 0.25, 0.0, 0.98);

        // Live optical sight cone when this organism is inspected!
        if (hi > 0.35 && p.x > 0.35) {
            let cone_t = clamp((p.x - 0.35) / 3.7, 0.0, 1.0);
            let cone_half = 0.22 + cone_t * 1.55;
            let cone_mask = smoothstep(cone_half, cone_half * 0.35, abs(p.y)) * (1.0 - cone_t);
            let beam = cone_mask * (0.20 + 0.18 * neural);
            cell_rgb += vec3<f32>(1.0, 0.90, 0.45) * beam;
            cell_a = max(cell_a, beam * 0.72);
        }

        rgb = cell_rgb * lum;
        alpha = cell_a;
    } else if (ctype < 4.5) {
        // 4: JAW (Predatory Mandible) — fierce crimson curved twin-pincers along +x!
        let base_bulb = smoothstep(0.92, 0.72, r);
        let base_rim = smoothstep(0.18, 0.0, abs(r - 0.80));

        // Twin articulated pincers: idle gentle breathing, snapping sharply shut on real bites!
        let bite_clamp = clamp(phase_drive, 0.0, 1.0);
        let idle_snap = 0.06 * sin(uniforms.time * 6.5 + neural * 4.0);
        let clamp_close = bite_clamp * 0.42;
        let px = p.x - 0.32;
        let py = abs(p.y);
        let t_jaw = clamp(px / 1.50, 0.0, 1.0);
        // Arch outward then hook sharply inward at the fang tips (closing tight on contact!).
        let arch = max(0.06, (0.60 - idle_snap - clamp_close) * sin(t_jaw * 2.55) + 0.08 * (1.0 - t_jaw));
        let fang_w = mix(0.24, 0.045, t_jaw);
        let in_fang = step(0.0, px) * step(px, 1.54);
        let fang = smoothstep(fang_w, fang_w * 0.22, abs(py - arch)) * in_fang;

        let crimson = mix(col, vec3<f32>(1.00, 0.28, 0.32), 0.65);
        let tip_hot = mix(crimson, vec3<f32>(1.00, 0.90, 0.74), t_jaw * 0.72 + bite_clamp * 0.35);
        rgb = (crimson * (0.48 + bite_clamp * 0.35) * base_bulb
            + mix(crimson, white, 0.35) * base_rim * 0.82
            + tip_hot * fang * (1.25 + bite_clamp * 0.55)) * lum;
        alpha = clamp(max(base_bulb * 0.88, fang * 0.96), 0.0, 0.98);
    } else {
        // 5: ARMOR (Chitin Carapace) — iridescent faceted hexagonal shell plate!
        let q = abs(p);
        let hex_d = max(q.x * 0.866025 + q.y * 0.5, q.y) * 1.04;
        let plate = smoothstep(1.02, 0.86, hex_d);
        let bevel = smoothstep(0.18, 0.0, abs(hex_d - 0.86));
        let inner_hex = smoothstep(0.10, 0.0, abs(hex_d - 0.48));
        let irid = 0.5 + 0.5 * sin(p.x * 5.0 - p.y * 4.0 + uniforms.time * 1.2);
        let pearl = mix(vec3<f32>(0.68, 0.72, 0.98), vec3<f32>(0.90, 0.78, 1.00), irid);
        let shell_col = mix(col, pearl, 0.62);

        rgb = (shell_col * (0.42 + 0.22 * irid) * plate
            + mix(shell_col, white, 0.55) * (bevel * 0.95 + inner_hex * 0.45)) * lum;
        alpha = clamp(plate * 0.92 + bevel * 0.25, 0.0, 0.98);
    }

    if (alpha < 0.004) {
        discard;
    }
    return vec4<f32>(rgb, alpha);
}

// ---------------------------------------------------------------------------
// 9. Organic Microscopic Events (Phagocytosis Siphon, Cytoplasmic Lysis Spray,
//    Membrane Rupture, Chitin Deflection, Mitotic Fission, Speciation)
// ---------------------------------------------------------------------------

struct EffectInput {
    @location(0) pos_aux: vec4<f32>, // x, y, aux_x (radius or x2), aux_y (angle or y2)
    @location(1) params: vec4<f32>,  // life, life_step, kind, hue
}

struct EffectOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) life: f32,
    @location(2) kind: f32,
    @location(3) hue: f32,
    @location(4) seed_ang: f32,
}

@vertex
fn effect_vs(inst: EffectInput, @builtin(vertex_index) vi: u32) -> EffectOut {
    var out: EffectOut;
    let q = QUAD_VERTICES[vi];
    let ascale = aspect_scale();
    let life = clamp(inst.params.x + inst.params.y * uniforms.interpolation_factor, 0.0, 1.0);
    let kind = inst.params.z;

    let is_strand = (kind > 3.5 && kind < 4.5) || (kind > 5.5 && kind < 6.5);
    if (is_strand) {
        // 4 = Mitotic division tether | 6 = Cytoplasmic feeding siphon (prey -> predator jaw)
        let p0 = inst.pos_aux.xy;
        let p1 = inst.pos_aux.zw;
        let mid = (p0 + p1) * 0.5;
        let d = p1 - p0;
        let len = max(length(d), 4.0);
        let dir = d / len;
        let perp = vec2<f32>(-dir.y, dir.x);
        let half_w = select(5.5 * (1.0 - life * 0.45), 7.5 * (1.0 - life * 0.30), kind > 5.5);
        let wp = mid + dir * (q.x * (len * 0.58 + 3.0)) + perp * (q.y * half_w);
        out.pos = vec4<f32>(world_to_screen(wp, ascale), 0.0, 1.0);
        out.seed_ang = fract(p0.x * 0.037 + p0.y * 0.071);
    } else {
        let sc = world_to_screen(inst.pos_aux.xy, ascale);
        let expand = select(0.28 + 0.72 * pow(life, 0.55), 0.42 + 0.58 * pow(life, 0.45), kind < 0.5 || kind > 6.5);
        let sr = (inst.pos_aux.z * expand) / uniforms.world_size * 2.0 * uniforms.camera_zoom;
        let ang = inst.pos_aux.w;
        // Rotate directional spray & chitin deflection along the exact impact angle!
        let ca = cos(ang);
        let sa = sin(ang);
        let rq = select(q, vec2<f32>(q.x * ca - q.y * sa, q.x * sa + q.y * ca), kind < 0.5 || (kind > 4.5 && kind < 5.5) || kind > 6.5);
        out.pos = vec4<f32>(sc + rq * sr * ascale, 0.0, 1.0);
        out.seed_ang = ang;
    }
    out.uv = q;
    out.life = life;
    out.kind = kind;
    out.hue = inst.params.w;
    return out;
}

@fragment
fn effect_fs(in: EffectOut) -> @location(0) vec4<f32> {
    let life = in.life;
    let fade = (1.0 - life) * (1.0 - life);
    let kind = in.kind;

    // 4 = Mitotic division tether filament
    if (kind > 3.5 && kind < 4.5) {
        let pinch = 0.35 + 0.65 * in.uv.x * in.uv.x;
        let d = abs(in.uv.y) / pinch;
        let strand = exp(-d * d * 8.0) * smoothstep(1.0, 0.72, abs(in.uv.x)) * fade;
        let col = mix(hsv2rgb(in.hue, 0.75, 1.0), vec3<f32>(0.95, 1.0, 1.0), 0.5);
        return vec4<f32>(col * strand * 0.95, strand);
    }

    // 6 = Phagocytosis / Cytoplasmic feeding siphon pulling luminous organelles from prey (-x) into jaw (+x)!
    if (kind > 5.5 && kind < 6.5) {
        let u = in.uv.x * 0.5 + 0.5; // 0 = prey cell, 1 = predator jaw
        let wave = sin(u * 9.0 - life * 12.0 + in.seed_ang * 12.0) * 0.14 * sin(u * 3.14159);
        let dy = abs(in.uv.y - wave);
        let taper = 0.52 - 0.24 * u;
        let env_x = smoothstep(0.0, 0.14, u) * smoothstep(1.0, 0.86, u);
        let mucus = exp(-(dy * dy) / max(taper * taper * 0.55, 0.015)) * env_x * 0.55;

        // Streaming luminous ingested vesicles travelling from prey (u=0) straight into jaw (u=1)!
        var beads = 0.0;
        for (var k = 0; k < 4; k++) {
            let kf = f32(k);
            let bu = fract(kf * 0.26 + life * 1.45 + in.seed_ang);
            let b_wave = sin(bu * 9.0 - life * 12.0 + in.seed_ang * 12.0) * 0.14 * sin(bu * 3.14159);
            let bd = length(vec2<f32>((u - bu) * 3.2, in.uv.y - b_wave));
            beads += smoothstep(0.28, 0.04, bd) * smoothstep(0.0, 0.12, bu) * smoothstep(1.0, 0.85, bu);
        }

        let prey_col = hsv2rgb(in.hue, 0.80, 1.0);
        let hot = mix(prey_col, vec3<f32>(1.00, 0.95, 0.85), 0.60);
        let rgb = (prey_col * mucus + hot * beads * 1.15) * fade;
        let a = clamp((mucus + beads) * fade, 0.0, 0.95);
        if (a < 0.004) {
            discard;
        }
        return vec4<f32>(rgb, a);
    }

    let p = in.uv;
    let r = length(p);
    if (r >= 1.0) {
        discard;
    }

    // 0 = Organic cytoplasmic puncture micro-spray (ruptured vesicles + translucent mist, NO radar ring!)
    if (kind < 0.5) {
        let prey_col = hsv2rgb(in.hue, 0.78, 1.0);
        let shear_col = mix(prey_col, vec3<f32>(1.00, 0.42, 0.44), 0.38);
        let bright = mix(prey_col, vec3<f32>(1.00, 0.96, 0.90), 0.58);

        // Soft irregular mist cloud right at the puncture site
        let n = fbm2(p * 3.5 + vec2<f32>(in.seed_ang * 3.1 + life * 1.4, -life * 1.1));
        let mist = exp(-r * r * 5.2) * (0.35 + 0.65 * n) * (1.0 - life) * 0.48;

        // 8 distinct microscopic cytoplasmic vesicles scattering outward in an organic fan
        var droplets = 0.0;
        var cores = 0.0;
        for (var i = 0; i < 8; i++) {
            let fi = f32(i);
            let h1 = hash21(vec2<f32>(fi * 3.17 + in.seed_ang, 11.7));
            let h2 = hash21(vec2<f32>(fi * 5.41 + in.seed_ang, 29.3));
            // Mostly spray laterally & away from the jaw bite axis
            let ang = (h1 - 0.5) * 4.4 + (fi - 3.5) * 0.42;
            let dist = (0.12 + (0.35 + 0.52 * h2) * pow(life, 0.62));
            let center = vec2<f32>(cos(ang), sin(ang)) * dist;
            let vr = mix(0.11, 0.045, life) * (0.72 + 0.55 * h2);
            let d = length(p - center);
            droplets += smoothstep(vr * 1.45, vr * 0.25, d) * (0.65 + 0.35 * h1);
            cores += smoothstep(vr * 0.65, 0.0, d);
        }

        let a = clamp((mist + droplets * 0.95) * fade, 0.0, 0.95);
        if (a < 0.004) {
            discard;
        }
        let rgb = (shear_col * mist + prey_col * droplets * 0.85 + bright * cores * 0.90) * fade;
        return vec4<f32>(rgb, a);
    }

    // 7 = Full cellular lysis & membrane rupture when a creature is killed/eaten!
    if (kind > 6.5) {
        let prey_col = hsv2rgb(in.hue, 0.82, 1.0);
        let hot = mix(prey_col, vec3<f32>(1.00, 0.97, 0.90), 0.62);
        let ang = atan2(p.y, p.x);

        // Tearing, dissolving outer membrane wisps (broken by angular noise — NOT a solid circle!)
        let tear = fbm2(vec2<f32>(cos(ang) * 2.4 + in.seed_ang, sin(ang) * 2.4 + life * 1.6));
        let mem_r = 0.22 + 0.62 * pow(life, 0.55) + (tear - 0.5) * 0.26;
        let gap = smoothstep(0.42, 0.64, tear); // tears open into drifting fragments
        let wisp = smoothstep(0.14, 0.0, abs(r - mem_r)) * gap * (1.0 - life) * 0.72;

        // Soft dispersing cytoplasmic cloud
        let cloud_n = fbm2(p * 3.8 + vec2<f32>(in.seed_ang * 2.3, life * 1.8));
        let cloud = exp(-r * r * 3.6) * cloud_n * fade * 0.55;

        // 12 tumbling released organelle granules dispersing into the water
        var granules = 0.0;
        var glints = 0.0;
        for (var i = 0; i < 12; i++) {
            let fi = f32(i);
            let h1 = hash21(vec2<f32>(fi * 2.31 + in.seed_ang, 7.1));
            let h2 = hash21(vec2<f32>(fi * 4.73 + in.seed_ang, 19.9));
            let g_ang = fi * 0.5236 + (h1 - 0.5) * 0.45;
            let g_dist = 0.08 + (0.28 + 0.62 * h2) * pow(life, 0.58);
            let c = vec2<f32>(cos(g_ang), sin(g_ang)) * g_dist;
            let gr = mix(0.095, 0.038, life) * (0.65 + 0.65 * h1);
            let d = length(p - c);
            granules += smoothstep(gr * 1.4, gr * 0.2, d);
            glints += smoothstep(gr * 0.55, 0.0, d);
        }

        let rgb = (prey_col * (cloud + wisp * 0.9 + granules * 0.85) + hot * glints * 0.95) * fade;
        let a = clamp((cloud + wisp + granules * 0.88) * fade, 0.0, 0.96);
        if (a < 0.004) {
            discard;
        }
        return vec4<f32>(rgb, a);
    }

    // 5 = Chitin armor crystalline deflection crescent + tiny glint flecks
    if (kind > 4.5) {
        let arc_mask = smoothstep(-0.15, 0.55, p.x / max(r, 0.001));
        let crescent = smoothstep(0.14, 0.0, abs(r - (0.35 + 0.45 * life))) * arc_mask;
        var flecks = 0.0;
        for (var i = 0; i < 4; i++) {
            let fi = f32(i);
            let fa = (fi - 1.5) * 0.55;
            let fc = vec2<f32>(cos(fa), sin(fa)) * (0.28 + 0.58 * life);
            flecks += smoothstep(0.09, 0.015, length(p - fc));
        }
        let col = vec3<f32>(0.80, 0.86, 1.00);
        let a = (crescent * 0.85 + flecks * 0.90) * fade;
        return vec4<f32>(col * a * 1.15, clamp(a, 0.0, 0.95));
    }

    // 3 = Speciation / structural breakthrough soft cellular bloom
    if (kind > 2.5) {
        let ang = atan2(p.y, p.x);
        let rays = pow(abs(cos(ang * 4.0 + life * 1.8)), 5.0) * exp(-r * 3.2);
        let halo = exp(-pow((r - 0.55 * life) * 5.0, 2.0)) * 0.45;
        let col = mix(hsv2rgb(in.hue, 0.82, 1.0), vec3<f32>(1.0, 0.97, 0.88), 0.45);
        let a = (rays * 0.85 + halo) * fade;
        return vec4<f32>(col * a * 1.15, clamp(a, 0.0, 0.92));
    }

    // 1 = Nutrient dispersal plume | 2 = Ecological selection wave
    if (kind > 1.5) {
        let ring = smoothstep(0.08, 0.0, abs(r - 0.86)) * fade * 0.65;
        let col = hsv2rgb(in.hue, 0.72, 1.0);
        return vec4<f32>(col * ring, ring);
    }

    let n = fbm2(p * 4.2 + vec2<f32>(life * 1.5, -life * 1.2));
    let plume = exp(-r * r * 3.4) * (0.4 + 0.6 * n) * fade * 0.72;
    let col = vec3<f32>(0.24, 0.94, 0.68);
    return vec4<f32>(col * plume, clamp(plume, 0.0, 0.85));
}
