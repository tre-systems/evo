// Evo v2 — Dark-Field Bioluminescent Microscopy & Evo-Devo WebGPU Shaders.
//
// Renders:
//   1. Seamless world-space aquatic habitat (volumetric sunlit shafts, dual-layer
//      Voronoi caustic filaments, subtle rising hydrothermal plumes, soft vignette)
//   2. Physical sculpted basalt reef outcrops with finite-difference columnar
//      normals, top-lit caustics, and warm bottom mineral rim catchlights
//   3. Parallax marine snow motes
//   4. Discrete drifting organic nutrient droplets (plankton / mineral vents / carrion)
//   5. Fluid wake ribbons behind beating flagella (drawn into half-res trail target)
//   6. Interpolated cytoplasmic membrane bridges with flared collars fusing bodies
//   7. Organ-specific cellular micro-anatomy with oblique DIC relief, linear HDR
//      pigments, premultiplied alpha, elastic squash, senescence cues, vacuole/ER
//      interior texture, and smooth mitosis growth
//   8. Organic microscopic events (lysis sprays, feeding siphons, mitotic tethers,
//      chitin deflections, soft expanding speciation membrane halos)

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

fn hash22(p: vec2<f32>) -> vec2<f32> {
    let q = vec2<f32>(
        dot(p, vec2<f32>(127.1, 311.7)),
        dot(p, vec2<f32>(269.5, 183.3)),
    );
    return fract(sin(q) * 43758.5453123);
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

// Organic Voronoi cell edge metric (F2 - F1) for refracted water caustics and basalt columns.
fn voronoi_edge(p: vec2<f32>, phase: f32) -> f32 {
    let n = floor(p);
    let f = fract(p);
    var md1 = 8.0;
    var md2 = 8.0;
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let g = vec2<f32>(f32(i), f32(j));
            let o = hash22(n + g);
            let jitter = 0.5 + 0.42 * sin(phase + 6.2831853 * o);
            let r = g + jitter - f;
            let d = dot(r, r);
            if (d < md1) {
                md2 = md1;
                md1 = d;
            } else if (d < md2) {
                md2 = d;
            }
        }
    }
    return sqrt(max(md2, 0.0)) - sqrt(max(md1, 0.0));
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let clamped = max(c, vec3<f32>(0.0));
    let lo = clamped / 12.92;
    let hi = pow((clamped + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, clamped <= vec3<f32>(0.04045));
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
    return srgb_to_linear(rgb + vec3<f32>(v - c));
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
// 1. Living Aquatic Habitat Backdrop (Sun Shafts, Voronoi Caustics, Vent Plumes)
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

fn thermal_plume(wx: f32, wy: f32, origin: vec2<f32>, t: f32, seed: f32) -> f32 {
    let rise = origin.y - wy; // positive above the vent mouth
    if (rise < -0.06 || rise > 0.78) {
        return 0.0;
    }
    let rise_t = clamp(rise / 0.78, 0.0, 1.0);
    let sway = (fbm2(vec2<f32>(origin.x * 2.1 + seed, rise * 3.8 - t * 0.24)) - 0.5)
        * (0.14 + rise_t * 0.28);
    let spread = 0.055 + rise_t * 0.145;
    let dx = (wx - origin.x - sway) / spread;
    let wisps = fbm2(vec2<f32>(wx * 8.5 + seed * 3.7, wy * 5.2 + t * 0.36));
    let vertical = smoothstep(-0.06, 0.10, rise) * pow(1.0 - rise_t, 1.75);
    return exp(-dx * dx * 1.45) * vertical * (0.42 + 0.58 * wisps);
}

@fragment
fn backdrop_fs(in: BackdropOut) -> @location(0) vec4<f32> {
    let ascale = aspect_scale();
    let w = in.ndc / (uniforms.camera_zoom * ascale) - vec2<f32>(uniforms.camera_x, uniforms.camera_y);
    let wx = w.x;
    let wy = -w.y; // -1 = top sunlit surface, +1 = bottom benthic floor
    let t = uniforms.time;

    // Gentle low-frequency warp so refracted caustic sheets breathe organically.
    let warp_n = fbm2(vec2<f32>(wx, wy) * 2.3 + vec2<f32>(t * 0.032, -t * 0.025));
    let wp = vec2<f32>(wx, wy) + vec2<f32>(warp_n - 0.5, warp_n * 0.7 - 0.35) * 0.18;

    // Dual-layer Voronoi ridge caustic filaments (replaces artificial sine ribbons).
    let edge_a = voronoi_edge(wp * 3.4 + vec2<f32>(t * 0.035, -t * 0.028), t * 0.38);
    let edge_b = voronoi_edge(wp * 5.6 + vec2<f32>(-t * 0.022, t * 0.034) + vec2<f32>(4.1, 2.7), t * 0.52 + 1.9);
    let fil_a = exp(-edge_a * edge_a * 36.0);
    let fil_b = exp(-edge_b * edge_b * 44.0) * 0.58;
    let caustic_filaments = clamp(fil_a * 0.72 + fil_b * 0.58, 0.0, 1.0);
    let ambient_ripple = pow(clamp(fbm2(wp * 3.6 + vec2<f32>(0.0, t * 0.022)), 0.0, 1.0), 2.0) * 0.38;

    // Richer volumetric descending sunlight shafts gently broken by water drift.
    let shaft_warp = fbm2(vec2<f32>(wx * 2.0 + wy * 0.35, t * 0.055)) * 0.9;
    let shaft_a = 0.5 + 0.5 * sin(wx * 4.6 + wy * 1.15 + shaft_warp + t * 0.17);
    let shaft_b = 0.5 + 0.5 * sin(wx * 8.4 + wy * 1.75 - shaft_warp * 0.7 - t * 0.13 + 1.6);
    let shaft_c = 0.5 + 0.5 * sin(wx * 13.0 + wy * 2.4 + t * 0.09 + 3.1);
    let sun_rays = pow(shaft_a * 0.50 + shaft_b * 0.32 + shaft_c * 0.18, 2.1)
        * smoothstep(1.05, -0.85, wy);
    let sun_dim = 1.0 - uniforms.shock_dim * 0.76;

    var base_col = vec3<f32>(0.005, 0.013, 0.030);
    var caustic_tint = vec3<f32>(0.020, 0.068, 0.092);
    var shaft_tint = vec3<f32>(0.024, 0.088, 0.096);
    var sun_light = 0.0;
    var plume = 0.0;
    var plume_col = vec3<f32>(0.048, 0.028, 0.016);

    if (uniforms.habitat_mode < 0.5) {
        // 0 = TidalPool: sunlit emerald-aqua upper water fading into deep indigo reef floor.
        let depth = clamp((wy + 1.0) * 0.5, 0.0, 1.0);
        sun_light = pow(clamp(1.0 - depth * 0.96, 0.0, 1.0), 1.40) * sun_dim;
        base_col = mix(
            vec3<f32>(0.004, 0.010, 0.026),
            vec3<f32>(0.012, 0.058, 0.074),
            sun_light,
        );
        caustic_tint = mix(
            vec3<f32>(0.016, 0.034, 0.070),
            vec3<f32>(0.048, 0.155, 0.148),
            sun_light,
        );
        // Subtle warm benthic glow and rising thermal wisps over the three lower vents.
        let vent_dy = wy - 0.66;
        let vent_glow = exp(-vent_dy * vent_dy * 9.5) * 0.48;
        base_col += vec3<f32>(0.036, 0.019, 0.009) * vent_glow;
        plume = thermal_plume(wx, wy, vec2<f32>(-0.52, 0.72), t, 1.1)
            + thermal_plume(wx, wy, vec2<f32>(0.02, 0.75), t, 3.7) * 0.85
            + thermal_plume(wx, wy, vec2<f32>(0.54, 0.71), t, 6.2);
        plume_col = vec3<f32>(0.044, 0.026, 0.015);
    } else if (uniforms.habitat_mode < 1.5) {
        // 1 = AbyssalGradient: sunlit coral left shallows vs dark cobalt right abyss.
        let leftness = smoothstep(0.28, -0.30, wx);
        sun_light = leftness * sun_dim;
        base_col = mix(
            vec3<f32>(0.005, 0.010, 0.034),
            vec3<f32>(0.012, 0.056, 0.068),
            sun_light,
        );
        caustic_tint = mix(
            vec3<f32>(0.018, 0.036, 0.094),
            vec3<f32>(0.044, 0.140, 0.130),
            sun_light,
        );
        let right_warm = smoothstep(0.15, 0.74, wx) * exp(-wy * wy * 1.4);
        base_col += vec3<f32>(0.032, 0.016, 0.009) * right_warm;
        plume = thermal_plume(wx, wy, vec2<f32>(0.56, 0.62), t, 2.4)
            + thermal_plume(wx, wy, vec2<f32>(0.74, 0.56), t, 5.1) * 0.78;
        plume_col = vec3<f32>(0.046, 0.025, 0.014);
    } else if (uniforms.habitat_mode < 2.5) {
        // 2 = OpenPelagic: swirling cobalt ocean with moving sunlit caustic pools.
        let pool = 0.5 + 0.5 * cos(wx * 2.1 + t * 0.05) * cos(wy * 2.1 - t * 0.04);
        sun_light = (0.28 + 0.65 * pool) * sun_dim;
        base_col = mix(
            vec3<f32>(0.005, 0.015, 0.040),
            vec3<f32>(0.010, 0.048, 0.086),
            sun_light,
        );
        caustic_tint = vec3<f32>(0.028, 0.098, 0.142);
        shaft_tint = vec3<f32>(0.020, 0.072, 0.118);
    } else {
        // 3 = PrimordialSoup: warm jade-amber sunlit tide basin.
        let depth = clamp((wy + 1.0) * 0.5, 0.0, 1.0);
        sun_light = pow(clamp(1.0 - depth * 0.72, 0.0, 1.0), 1.15) * sun_dim;
        base_col = mix(
            vec3<f32>(0.009, 0.017, 0.024),
            vec3<f32>(0.022, 0.060, 0.054),
            sun_light,
        );
        caustic_tint = vec3<f32>(0.052, 0.128, 0.100);
        shaft_tint = vec3<f32>(0.042, 0.096, 0.072);
        plume = thermal_plume(wx, wy, vec2<f32>(-0.28, 0.74), t, 0.8) * 0.75
            + thermal_plume(wx, wy, vec2<f32>(0.30, 0.72), t, 4.3) * 0.75;
        plume_col = vec3<f32>(0.036, 0.034, 0.018);
    }

    // Add volumetric light shafts in sunlit water.
    base_col += shaft_tint * sun_rays * sun_light * 0.88;

    // Ecological shock tinting.
    if (uniforms.shock_dim > 0.001) {
        base_col = mix(base_col, vec3<f32>(0.004, 0.009, 0.028), uniforms.shock_dim * 0.55);
    }
    if (uniforms.shock_mutagen > 0.001) {
        let pulse = 0.65 + 0.35 * sin(t * 2.3 + length(vec2<f32>(wx, wy)) * 4.5);
        caustic_tint += vec3<f32>(0.088, 0.024, 0.142) * uniforms.shock_mutagen * pulse;
    }

    // Soft rounded dark-water perimeter vignette (no hard rectangular world border).
    let radial = length(vec2<f32>(wx, wy) * vec2<f32>(0.90, 0.90));
    let outer_falloff = smoothstep(1.52, 0.58, radial);
    let water = base_col
        + caustic_tint * (caustic_filaments * 0.48 + ambient_ripple * 0.35)
        + plume_col * min(plume, 1.15) * 0.62;
    let col = water * (0.58 + 0.42 * outer_falloff);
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

fn rock_height(p: vec2<f32>, seed: f32) -> f32 {
    let shift = vec2<f32>(seed * 4.3, seed * 2.7);
    let facets = voronoi_edge(p * 2.8 + shift, seed * 1.9);
    let strata = fbm2(p * 4.2 + shift * 1.3);
    let dome = max(0.0, 1.0 - dot(p, p) * 0.72);
    return dome * 0.60 + smoothstep(0.0, 0.36, facets) * 0.24 + strata * 0.26;
}

@fragment
fn rock_fs(in: RockOut) -> @location(0) vec4<f32> {
    let p = in.uv;
    let ang = atan2(p.y, p.x);
    let wobble = 0.065 * sin(ang * 3.0 + in.seed * 2.1)
        + 0.042 * cos(ang * 5.0 - in.seed * 3.7)
        + 0.024 * sin(ang * 8.0 + in.seed);
    let r = length(p) + wobble;
    if (r > 1.06) {
        discard;
    }

    let eps = 0.032;
    let h_c = rock_height(p, in.seed);
    let hx = rock_height(p + vec2<f32>(eps, 0.0), in.seed) - rock_height(p - vec2<f32>(eps, 0.0), in.seed);
    let hy = rock_height(p + vec2<f32>(0.0, eps), in.seed) - rock_height(p - vec2<f32>(0.0, eps), in.seed);
    let normal = normalize(vec3<f32>(-hx * 5.2, -hy * 5.2, 1.0));

    let rock_mask = smoothstep(1.01, 0.90, r);
    // Columnar basalt crevices darkened by Voronoi seam height.
    let crevice_ao = smoothstep(0.0, 0.30, voronoi_edge(p * 2.8 + vec2<f32>(in.seed * 4.3, in.seed * 2.7), in.seed * 1.9));
    let n = fbm2(p * 5.2 + vec2<f32>(in.seed * 3.1, in.seed * 5.9));

    // Top-left euphotic light + subtle bottom warm hydrothermal catchlight.
    let sun_dir = normalize(vec3<f32>(-0.28, 0.86, 0.42));
    let vent_dir = normalize(vec3<f32>(0.16, -0.92, 0.34));
    let ndl = max(0.0, dot(normal, sun_dir));
    let vent_ndl = max(0.0, dot(normal, vent_dir));
    let rim_up = smoothstep(0.64, 0.96, r) * max(0.0, dot(p / max(r, 0.001), normalize(vec2<f32>(-0.25, 0.95))));
    let rim_down = smoothstep(0.66, 0.96, r) * max(0.0, dot(p / max(r, 0.001), normalize(vec2<f32>(0.12, -0.98))));
    let caustic_shimmer = 0.55 + 0.45 * sin(p.x * 9.0 + p.y * 4.0 + uniforms.time * 0.85 + in.seed);
    let spec = pow(max(0.0, dot(reflect(-sun_dir, normal), vec3<f32>(0.0, 0.0, 1.0))), 14.0);

    let basalt_dark = vec3<f32>(0.009, 0.015, 0.028);
    let basalt_mid = vec3<f32>(0.028, 0.046, 0.070);
    var col = mix(basalt_dark, basalt_mid, clamp(h_c * 0.65 + n * 0.40, 0.0, 1.0) * (0.35 + 0.65 * ndl));
    col *= 0.62 + 0.38 * crevice_ao;

    // Sunlit cyan ridge catchlight + subtle grazing specular sheen.
    let sun_fade = 1.0 - uniforms.shock_dim * 0.65;
    let rim_col = vec3<f32>(0.095, 0.33, 0.39) * sun_fade;
    col += rim_col * (rim_up * (0.62 + 0.52 * caustic_shimmer) + spec * 0.24);
    // Warm mineral bottom rim catchlight from hydrothermal vents.
    col += vec3<f32>(0.145, 0.068, 0.026) * (rim_down * 0.58 + vent_ndl * smoothstep(0.55, 0.95, r) * 0.20);

    // Premultiplied alpha with soft dark AO skirt outside the rock edge.
    let ao_halo = smoothstep(1.06, 0.90, r) * (1.0 - rock_mask);
    let rock_a = rock_mask * 0.97;
    let alpha = clamp(rock_a + ao_halo * 0.40, 0.0, 0.98);
    return vec4<f32>(col * rock_a, alpha);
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
    let col = mix(
        srgb_to_linear(vec3<f32>(0.24, 0.70, 0.86)),
        srgb_to_linear(vec3<f32>(0.46, 0.88, 0.76)),
        in.tint,
    );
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
    // Compact jewel-like droplets (plankton shrunk 2.6x -> 1.35x).
    let scale_mul = select(select(1.35, 1.55, kind > 0.5), 1.45, kind > 1.5);
    let sr = (inst.data.z * scale_mul * uniforms.creature_scale)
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
    let pulse = 0.88 + 0.12 * sin(uniforms.time * 2.8 + in.seed * 19.0);
    let core = smoothstep(0.46, 0.08, r);
    let halo = exp(-r * r * 6.4);

    var base = srgb_to_linear(vec3<f32>(0.16, 0.90, 0.60)); // 0 = emerald plankton
    var hot = srgb_to_linear(vec3<f32>(0.68, 1.00, 0.84));
    var halo_w = 0.42;
    var core_w = 0.82;
    var intensity_scale = 0.44 + 0.48 * in.intensity;

    if (in.kind > 1.5) {
        base = srgb_to_linear(vec3<f32>(0.66, 0.56, 0.98)); // 2 = pearl-lavender carrion detritus
        hot = srgb_to_linear(vec3<f32>(0.94, 0.88, 1.00));
        halo_w = 0.36;
        core_w = 0.72;
        intensity_scale = 0.42 + 0.44 * in.intensity;
    } else if (in.kind > 0.5) {
        // 1 = jewel-like warm amber hydrothermal mineral (dialed back to avoid cream-yellow blowouts)
        base = srgb_to_linear(vec3<f32>(0.96, 0.50, 0.12));
        hot = srgb_to_linear(vec3<f32>(1.00, 0.78, 0.30));
        halo_w = 0.24;
        core_w = 0.54;
        intensity_scale = 0.34 + 0.42 * in.intensity;
    }

    let col = (base * halo * halo_w + hot * core * core_w) * intensity_scale * pulse;
    let a = clamp((core * core_w + halo * halo_w) * intensity_scale, 0.0, 0.92);
    return vec4<f32>(col, a);
}

// ---------------------------------------------------------------------------
// 5. Shared Cell Instance Input (Locked 20-float / 80-byte ABI) + Color Lens
// ---------------------------------------------------------------------------

struct CellInput {
    @location(0) prev_pos: vec2<f32>,
    @location(1) curr_pos: vec2<f32>,
    @location(2) radius: f32,
    @location(3) color: vec3<f32>,       // already linear RGB from CPU
    @location(4) cell_type: f32,
    @location(5) world_angle: f32,
    @location(6) health: f32,
    @location(7) neural_activity: f32,
    @location(8) phase_drive: f32,
    @location(9) birth_progress: f32,
    @location(10) highlight: f32,
    @location(11) ancestor_flag: f32,
    @location(12) extra: vec4<f32>,      // (age_frac, org_seed, squash, 0.0)
}

fn organ_palette(cell_type: f32) -> vec3<f32> {
    if (cell_type < 0.5) {
        return srgb_to_linear(vec3<f32>(0.45, 0.85, 0.96)); // 0 Core
    }
    if (cell_type < 1.5) {
        return srgb_to_linear(vec3<f32>(0.16, 0.94, 0.54)); // 1 Photo (Chloroplast emerald)
    }
    if (cell_type < 2.5) {
        return srgb_to_linear(vec3<f32>(0.24, 0.86, 1.00)); // 2 Flagellum (Electric aqua)
    }
    if (cell_type < 3.5) {
        return srgb_to_linear(vec3<f32>(1.00, 0.82, 0.28)); // 3 Eye (Golden photoreceptor)
    }
    if (cell_type < 4.5) {
        return srgb_to_linear(vec3<f32>(1.00, 0.30, 0.34)); // 4 Jaw (Crimson mandible)
    }
    // 5 Armor: cool slate-silver / teal chitin (distinct from violet/magenta clades)
    return srgb_to_linear(vec3<f32>(0.42, 0.70, 0.74));
}

fn resolve_cell_color(lineage_rgb: vec3<f32>, cell_type: f32, health: f32, neural: f32) -> vec3<f32> {
    let mode = uniforms.color_mode;
    if (mode > 2.5) {
        // 3 = Energy health heat (already linear via hsv2rgb)
        return hsv2rgb((1.0 - clamp(health, 0.0, 1.0)) * 0.58, 0.88, 1.0);
    }
    if (mode > 1.5) {
        // 2 = Live CTRNN neural activity lens
        let act = clamp(neural, 0.0, 1.0);
        return mix(
            srgb_to_linear(vec3<f32>(0.10, 0.28, 0.56)),
            srgb_to_linear(vec3<f32>(1.00, 0.88, 0.34)),
            act,
        );
    }
    if (mode > 0.5) {
        // 1 = Pure phylogenetic lineage colour (already linear RGB)
        return lineage_rgb;
    }
    // 0 = Anatomy (default): preserve unmistakable species hue (mix lowered 0.62 -> 0.42).
    if (cell_type < 0.5) {
        return lineage_rgb;
    }
    return mix(lineage_rgb, organ_palette(cell_type), 0.42);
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
    let pos = mix(inst.prev_pos, inst.curr_pos, uniforms.interpolation_factor);
    let delta = inst.curr_pos - inst.prev_pos;
    let spd = length(delta);
    let ctype = inst.cell_type;

    let is_flag = step(1.5, ctype) * step(ctype, 2.5);
    let wake_strength = clamp(spd * 0.42 + is_flag * 0.24, 0.0, 1.0);
    let dir = select(vec2<f32>(cos(inst.world_angle), sin(inst.world_angle)), delta / max(spd, 1e-4), spd > 0.03);
    let perp = vec2<f32>(-dir.y, dir.x);

    let birth_scale = mix(0.58, 1.0, smoothstep(0.0, 1.0, clamp(inst.birth_progress, 0.0, 1.0)));
    let r_world = inst.radius * uniforms.creature_scale * birth_scale;
    let tail_len = r_world * (0.9 + wake_strength * 2.2 + is_flag * 1.1);
    let tail_w = r_world * (0.55 + is_flag * 0.22);
    let world_off = dir * (q.x * tail_len - tail_len * 0.45) + perp * (q.y * tail_w);
    let sc = world_to_screen(pos + world_off, ascale);

    let hi = inst.highlight;
    let hi_mul = select(select(1.0, 1.45, hi > 0.25), 0.12, hi < -0.2);

    out.pos = vec4<f32>(sc, 0.0, 1.0);
    out.uv = q;
    out.color = resolve_cell_color(inst.color, ctype, inst.health, inst.neural_activity);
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
// 7. Interpolated Cytoplasmic Cell Bridges (Locked 12-float / 48-byte ABI)
// ---------------------------------------------------------------------------

struct BondInput {
    @location(0) prev_endpoints: vec4<f32>, // prev_x0, prev_y0, prev_x1, prev_y1
    @location(1) curr_endpoints: vec4<f32>, // x0, y0, x1, y1
    @location(2) color_meta: vec4<f32>,     // r, g, b (linear), width (+/-100 highlight)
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

    // Smoothly interpolate bond endpoints between physics steps to prevent snapping.
    let raw_prev0 = inst.prev_endpoints.xy;
    let raw_prev1 = inst.prev_endpoints.zw;
    let curr0 = inst.curr_endpoints.xy;
    let curr1 = inst.curr_endpoints.zw;
    let jump_limit = uniforms.world_size * 0.4;
    let prev0 = select(curr0, raw_prev0, length(curr0 - raw_prev0) < jump_limit);
    let prev1 = select(curr1, raw_prev1, length(curr1 - raw_prev1) < jump_limit);
    let p0 = mix(prev0, curr0, uniforms.interpolation_factor);
    let p1 = mix(prev1, curr1, uniforms.interpolation_factor);

    let mid = (p0 + p1) * 0.5;
    let d = p1 - p0;
    let len = max(length(d), 0.1);
    let dir = d / len;
    let perp = vec2<f32>(-dir.y, dir.x);

    var raw_w = inst.color_meta.w;
    var hi_mul = 1.0;
    if (raw_w > 50.0) {
        raw_w -= 100.0;
        hi_mul = 1.25;
    } else if (raw_w < -50.0) {
        raw_w += 100.0;
        hi_mul = 0.18;
    }

    // Wide organic gelatinous collar flares hug both cells to avoid "beads on a stick".
    let half_w = max(raw_w, 2.1) * uniforms.creature_scale * 1.46;
    let world_p = mid + dir * (q.x * len * 0.68) + perp * (q.y * half_w);
    out.pos = vec4<f32>(world_to_screen(world_p, ascale), 0.0, 1.0);
    out.uv = q;
    out.color = inst.color_meta.xyz; // already linear RGB
    out.alpha = hi_mul;
    return out;
}

@fragment
fn bond_fs(in: BondOut) -> @location(0) vec4<f32> {
    // Organic hourglass waist expanding into soft flared collars at both cell ends.
    let ax = abs(in.uv.x);
    let flare = smoothstep(0.0, 0.96, ax);
    let pinch = 0.50 + 0.50 * flare * flare;
    let ay = abs(in.uv.y) / pinch;
    if (ay > 1.0) {
        discard;
    }

    let end_fade = smoothstep(1.0, 0.78, ax);
    let body = smoothstep(1.0, 0.18, ay) * (0.86 + 0.14 * flare) * end_fade;
    let pell_d = (ay - 0.80) * 7.2;
    let pellicle = exp(-pell_d * pell_d) * end_fade * 0.52;
    let nerve = exp(-ay * ay * 20.0) * end_fade * 0.28;

    let white = vec3<f32>(0.95, 0.99, 1.00);
    let raw_alpha = clamp(body * 0.54 + pellicle * 0.36, 0.0, 0.84);
    let alpha = raw_alpha * min(in.alpha, 1.0);
    if (alpha < 0.004) {
        discard;
    }
    let boost = select(1.0, 1.18, in.alpha > 1.05);
    let col = (in.color * (0.34 * body + 0.45 * pellicle)
        + mix(in.color, white, 0.50) * (pellicle * 0.28 + nerve)) * boost;
    // Output premultiplied RGB proportional to coverage & highlight fade.
    return vec4<f32>(col * min(in.alpha, 1.0), alpha);
}

// ---------------------------------------------------------------------------
// 8. Dark-Field Microscopy Cellular Organelles (Core / Photo / Flagellum / Eye / Jaw / Armor)
// ---------------------------------------------------------------------------

struct CellOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>, // local cell coords oriented with +x along organ world_angle
    @location(1) color: vec3<f32>,
    @location(2) organ_a: vec4<f32>, // cell_type, world_angle, health, neural_activity
    @location(3) organ_b: vec4<f32>, // phase_drive, birth_progress, highlight, ancestor_flag
    @location(4) extra: vec4<f32>,   // age_frac, org_seed, squash, 0.0
    @location(5) dic_dir: vec2<f32>, // screen-consistent oblique DIC light vector in local UV space
}

@vertex
fn cell_vs(inst: CellInput, @builtin(vertex_index) vi: u32) -> CellOut {
    var out: CellOut;
    let q = QUAD_VERTICES[vi];
    let ascale = aspect_scale();
    let pos = mix(inst.prev_pos, inst.curr_pos, uniforms.interpolation_factor);
    let ctype = inst.cell_type;
    let angle = inst.world_angle;
    let hi = inst.highlight;
    let birth = clamp(inst.birth_progress, 0.0, 1.0);

    // Smooth mitosis growth curve from ~0.58x to 1.0x.
    let birth_scale = mix(0.58, 1.0, smoothstep(0.0, 1.0, birth));

    // Trim quad padding slightly to reduce overdraw while keeping tails/cones/reticles unclipped.
    var pad = 1.28;
    if (ctype > 1.5 && ctype < 2.5) {
        pad = 2.75; // beating sinusoidal flagellum whip-tail
    } else if (ctype > 2.5 && ctype < 3.5 && hi > 0.35) {
        pad = 3.85; // illuminated photoreceptor sight cone when inspected
    } else if (ctype > 3.5 && ctype < 4.5) {
        pad = 1.80; // protruding curved jaw mandibles
    } else if (hi > 0.75 || inst.ancestor_flag > 0.5) {
        pad = 2.35; // rotating optical reticle or Gen-0 ancestor halo
    } else if (hi > 0.35) {
        pad = 1.64; // clade member halo
    } else if (birth < 0.98) {
        pad = 1.52; // newborn mitosis pellicle gleam
    }

    let r_world = inst.radius * uniforms.creature_scale * birth_scale * pad;
    let ca = cos(angle);
    let sa = sin(angle);
    let local = q * r_world;
    let world_off = vec2<f32>(local.x * ca - local.y * sa, local.x * sa + local.y * ca);
    let sc = world_to_screen(pos + world_off, ascale);

    // Screen-consistent top-left DIC relief direction rotated into local cell space.
    let screen_light = vec2<f32>(-0.55, 0.835);
    let dic_dir = vec2<f32>(
        screen_light.x * ca + screen_light.y * sa,
        -screen_light.x * sa + screen_light.y * ca,
    );

    out.pos = vec4<f32>(sc, 0.0, 1.0);
    out.uv = q * pad;
    out.color = resolve_cell_color(inst.color, ctype, inst.health, inst.neural_activity);
    out.organ_a = vec4<f32>(ctype, angle, inst.health, inst.neural_activity);
    out.organ_b = vec4<f32>(inst.phase_drive, birth, hi, inst.ancestor_flag);
    out.extra = inst.extra;
    out.dic_dir = dic_dir;
    return out;
}

@fragment
fn cell_fs(in: CellOut) -> @location(0) vec4<f32> {
    let raw_p = in.uv;
    let ctype = in.organ_a.x;
    let health = clamp(in.organ_a.z, 0.15, 1.0);
    let neural = clamp(in.organ_a.w, 0.0, 1.0);
    let phase_drive = in.organ_b.x;
    let birth = clamp(in.organ_b.y, 0.0, 1.0);
    let hi = in.organ_b.z;
    let is_ancestor = in.organ_b.w;

    let age = clamp(in.extra.x, 0.0, 1.0);
    let old = smoothstep(0.58, 1.0, age);
    let seed = in.extra.y;
    let sq = clamp(in.extra.z, -0.35, 0.35);
    let raw_dmg = in.extra.w;
    let is_debris = raw_dmg > 1.0;
    let debris_fade = select(1.0, clamp(raw_dmg - 1.0, 0.0, 1.0), is_debris);
    let dmg = select(clamp(raw_dmg, 0.0, 1.0), 1.0, is_debris);

    // Volume-preserving elastic deformation for turns & bites + membrane wobble when damaged.
    let sx = 1.0 + sq * 0.28;
    var p = vec2<f32>(raw_p.x / sx, raw_p.y * sx);
    if (dmg > 0.02) {
        let ang_w = atan2(p.y, p.x);
        let wobble = sin(ang_w * 5.0 + seed * 19.3 + uniforms.time * 9.0) * 0.065 * dmg
            + sin(ang_w * 9.0 - seed * 11.7) * 0.045 * dmg;
        p *= (1.0 + wobble);
    }
    let r = length(p);
    let raw_r = length(raw_p);

    // Separate luminance boost from transparency fade so dimmed non-highlighted
    // clades fade transparently instead of remaining opaque muddy discs.
    let fade_a = select(select(1.0, 1.0, hi > 0.35), 0.18, hi < -0.2);
    let hi_lum = select(1.0, 1.20, hi > 0.35);
    let lum = (0.72 + 0.38 * health) * hi_lum;

    // Gentle senescence cue: slightly muted warm pigment in very old cells.
    let base_luma = dot(in.color, vec3<f32>(0.2126, 0.7152, 0.0722));
    let aged_col = mix(in.color, vec3<f32>(base_luma * 0.96, base_luma * 0.92, base_luma * 0.80), old * 0.22);
    let col = aged_col;
    let white = vec3<f32>(0.96, 0.99, 1.00);

    // Subtle oblique DIC phase-contrast relief across the curved cell dome.
    let dic = dot(p, in.dic_dir) * smoothstep(1.08, 0.12, r);
    let dic_mod = 1.0 + dic * 0.22;

    var rgb = vec3<f32>(0.0);
    var alpha = 0.0;

    if (ctype < 0.5) {
        // 0: CORE SOMA — translucent cytoplasm, drifting vacuoles/ER noise, pulsing nucleus
        let body = smoothstep(1.04, 0.86, r);
        let mem_w = mix(0.20, 0.27, old);
        let membrane = smoothstep(mem_w, 0.0, abs(r - 0.91));
        let fresnel = pow(clamp(r, 0.0, 1.0), 2.4) * body;
        let pulse = 0.86 + 0.14 * sin(uniforms.time * 3.4 + phase_drive * 6.28318 + seed * 4.1);
        let nuc_off = vec2<f32>(cos(seed * 6.28318), sin(seed * 6.28318)) * 0.08;
        let nuc_r = length(p - nuc_off);
        let nucleus = smoothstep(0.43 * pulse, 0.10, nuc_r);
        let nucleolus = smoothstep(0.17, 0.03, nuc_r);

        // Organic drifting endoplasmic reticulum noise + translucent vacuoles (no diagonal sine stripes).
        let er = fbm2(p * 3.3 + vec2<f32>(seed * 11.3 + uniforms.time * 0.22, seed * 7.1 - uniforms.time * 0.17));
        let v1_ang = seed * 6.28318 + uniforms.time * 0.18;
        let v2_ang = seed * 11.9 - uniforms.time * 0.14 + 2.2;
        let v1_c = vec2<f32>(cos(v1_ang), sin(v1_ang)) * 0.46;
        let v2_c = vec2<f32>(cos(v2_ang), sin(v2_ang)) * 0.50;
        let vac1 = smoothstep(0.23, 0.08, length(p - v1_c));
        let vac2 = smoothstep(0.18, 0.06, length(p - v2_c));
        let vacuoles = clamp(vac1 + vac2 * 0.85, 0.0, 1.0);
        // Subtle senescence granules in very old cells.
        let gran_n = fbm2(p * 8.5 + vec2<f32>(seed * 19.7, seed * 13.1));
        let granules = old * smoothstep(0.68, 0.84, gran_n) * body * 0.32;

        let inner = (col * (0.24 + 0.24 * er - 0.10 * vacuoles)
            + mix(col, white, 0.45) * (vacuoles * 0.16 + granules * 0.38)
            + mix(col, white, 0.55) * nucleus * 0.68
            + white * nucleolus * 0.50) * dic_mod;
        let dic_rim = max(0.0, dot(p / max(r, 0.001), in.dic_dir)) * 0.35;
        let rim = mix(col, white, 0.44) * (membrane * (0.78 + dic_rim) + fresnel * 0.44);
        rgb = (inner * body + rim) * lum;
        alpha = clamp(body * 0.86 + membrane * 0.34, 0.0, 0.96);

        // Newborn mitosis soft translucent pellicle glow
        if (birth < 0.98) {
            let b_r = 1.0 + (1.0 - birth) * 0.32;
            let b_ring = smoothstep(0.16, 0.0, abs(raw_r - b_r)) * (1.0 - birth);
            let b_d = raw_r - 0.96;
            let b_glow = exp(-b_d * b_d * 14.0) * (1.0 - birth) * 0.35;
            rgb += mix(col, white, 0.62) * (b_ring * 1.15 + b_glow);
            alpha = max(alpha, clamp(b_ring * 0.78 + b_glow * 0.65, 0.0, 0.95));
        }

        // Gen-0 Reintroduced Ancestor dashed pale-gold marker ring
        if (is_ancestor > 0.5) {
            let ang = atan2(raw_p.y, raw_p.x);
            let dash = step(0.0, sin(ang * 8.0 + uniforms.time * 1.5));
            let ring = smoothstep(0.11, 0.0, abs(raw_r - 1.44)) * dash;
            rgb += srgb_to_linear(vec3<f32>(1.0, 0.94, 0.72)) * ring * 1.05;
            alpha = max(alpha, ring * 0.90);
        }

        // Inspected specimen optical microscope reticle
        if (hi > 0.75) {
            let ang = atan2(raw_p.y, raw_p.x) + uniforms.time * 0.65;
            let ticks = step(0.35, abs(sin(ang * 2.0)));
            let reticle = smoothstep(0.10, 0.0, abs(raw_r - 1.88)) * ticks;
            let glow_ring = smoothstep(0.26, 0.0, abs(raw_r - 1.48)) * 0.32;
            rgb += vec3<f32>(0.88, 0.97, 1.0) * (reticle * 1.25 + glow_ring);
            alpha = max(alpha, clamp(reticle * 0.95 + glow_ring, 0.0, 1.0));
        } else if (hi > 0.35) {
            let halo = smoothstep(0.24, 0.0, abs(raw_r - 1.32)) * 0.50;
            rgb += mix(col, white, 0.45) * halo;
            alpha = max(alpha, halo * 0.80);
        }
    } else if (ctype < 1.5) {
        // 1: CHLOROPLAST (Photo) — emerald translucent disc + varied thylakoid rings
        let body = smoothstep(1.04, 0.84, r);
        let mem_w = mix(0.18, 0.24, old);
        let membrane = smoothstep(mem_w, 0.0, abs(r - 0.91));
        let ang = atan2(p.y, p.x) + seed * 6.28318;
        let lobe_count = floor(5.0 + fract(seed * 3.7) * 3.0);
        let petals = 0.5 + 0.5 * cos(ang * lobe_count);
        let thylakoid = smoothstep(0.16, 0.0, abs(r - 0.50 - 0.08 * petals));
        let core_spot = smoothstep(0.30, 0.06, r) * body;
        let emerald = srgb_to_linear(vec3<f32>(0.22, 1.00, 0.62));

        rgb = (col * (0.32 + 0.24 * core_spot) * body * dic_mod
            + mix(col, emerald, 0.48) * (thylakoid * 0.82 * body + membrane * (0.68 + 0.20 * dic_mod))
            + white * core_spot * 0.28) * lum;
        alpha = clamp(body * 0.84 + membrane * 0.32, 0.0, 0.95);
    } else if (ctype < 2.5) {
        // 2: FLAGELLUM — muscular basal bulb + live undulating sinusoidal whip-tail along +x
        let bulb = smoothstep(0.95, 0.72, r);
        let bulb_rim = smoothstep(0.18, 0.0, abs(r - 0.82));

        let tail_t = clamp((p.x - 0.30) / 2.26, 0.0, 1.0);
        let wave_freq = 7.5 + phase_drive * 5.0;
        let wave_amp = (0.14 + 0.40 * tail_t) * (0.45 + 0.85 * phase_drive);
        let wave_y = sin(tail_t * wave_freq - uniforms.time * (8.5 + phase_drive * 6.0) + seed * 6.28318) * wave_amp;
        let tail_dist = abs(p.y - wave_y);
        let tail_width = mix(0.28, 0.045, tail_t);
        let in_tail = step(0.25, p.x) * step(p.x, 2.58);
        let whip = smoothstep(tail_width, tail_width * 0.22, tail_dist) * in_tail * (1.0 - tail_t * 0.35);
        let fin_glow = exp(-tail_dist * tail_dist / max(tail_width * tail_width * 2.4, 0.008))
            * in_tail * (1.0 - tail_t * 0.4) * 0.40;

        let aqua = mix(col, srgb_to_linear(vec3<f32>(0.42, 0.94, 1.00)), 0.42);
        rgb = (col * 0.40 * bulb * dic_mod
            + mix(col, white, 0.45) * bulb_rim * 0.78
            + mix(aqua, white, 0.40) * whip * 1.10
            + aqua * fin_glow) * lum;
        alpha = clamp(max(bulb * 0.84 + bulb_rim * 0.25, whip * 0.92 + fin_glow * 0.58), 0.0, 0.96);
    } else if (ctype < 3.5) {
        // 3: EYE (Photoreceptor) — warm golden eye-cup + dark pupil + specular cornea lens
        let body = smoothstep(1.02, 0.84, r);
        let rim = smoothstep(0.18, 0.0, abs(r - 0.90));
        let iris_scale = 0.92 + fract(seed * 7.3) * 0.16;
        let pupil_d = length(p - vec2<f32>(0.34, 0.0));
        let iris = smoothstep(0.62 * iris_scale, 0.39 * iris_scale, pupil_d) * body;
        let pupil = smoothstep(0.32 * iris_scale, 0.18 * iris_scale, pupil_d) * body;
        let glint = smoothstep(0.16, 0.03, length(p - vec2<f32>(0.46, 0.16))) * body;

        let gold = mix(col, srgb_to_linear(vec3<f32>(1.00, 0.86, 0.32)), 0.52);
        var cell_rgb = (col * 0.36 * body * dic_mod + gold * (iris * 0.92 + rim * 0.82)) * (1.0 - pupil * 0.88)
            + white * glint * 1.25;
        var cell_a = clamp(body * 0.92 + rim * 0.25, 0.0, 0.98);

        if (hi > 0.35 && raw_p.x > 0.35) {
            let cone_t = clamp((raw_p.x - 0.35) / 3.35, 0.0, 1.0);
            let cone_half = 0.22 + cone_t * 1.42;
            let cone_mask = smoothstep(cone_half, cone_half * 0.35, abs(raw_p.y)) * (1.0 - cone_t);
            let beam = cone_mask * (0.20 + 0.18 * neural);
            cell_rgb += srgb_to_linear(vec3<f32>(1.0, 0.90, 0.45)) * beam;
            cell_a = max(cell_a, beam * 0.72);
        }

        rgb = cell_rgb * lum;
        alpha = cell_a;
    } else if (ctype < 4.5) {
        // 4: JAW (Predatory Mandible) — crimson curved twin-pincers along +x
        let base_bulb = smoothstep(0.92, 0.72, r);
        let base_rim = smoothstep(0.18, 0.0, abs(r - 0.80));

        let bite_clamp = clamp(phase_drive, 0.0, 1.0);
        let idle_snap = 0.06 * sin(uniforms.time * 6.5 + neural * 4.0 + seed * 6.28318);
        let clamp_close = bite_clamp * 0.42;
        let px = p.x - 0.30;
        let py = abs(p.y);
        let t_jaw = clamp(px / 1.38, 0.0, 1.0);
        let arch = max(0.06, (0.58 - idle_snap - clamp_close) * sin(t_jaw * 2.55) + 0.08 * (1.0 - t_jaw));
        let fang_w = mix(0.24, 0.045, t_jaw);
        let in_fang = step(0.0, px) * step(px, 1.42);
        let fang = smoothstep(fang_w, fang_w * 0.22, abs(py - arch)) * in_fang;

        let crimson = mix(col, srgb_to_linear(vec3<f32>(1.00, 0.28, 0.32)), 0.56);
        let tip_hot = mix(crimson, srgb_to_linear(vec3<f32>(1.00, 0.90, 0.74)), t_jaw * 0.70 + bite_clamp * 0.35);
        rgb = (crimson * (0.46 + bite_clamp * 0.34) * base_bulb * dic_mod
            + mix(crimson, white, 0.35) * base_rim * 0.78
            + tip_hot * fang * (1.20 + bite_clamp * 0.52)) * lum;
        alpha = clamp(max(base_bulb * 0.88 + base_rim * 0.22, fang * 0.96), 0.0, 0.98);
    } else {
        // 5: ARMOR (Chitin Carapace) — cool slate-silver / teal iridescent hexagonal plate
        let q = abs(p);
        let hex_d = max(q.x * 0.866025 + q.y * 0.5, q.y) * 1.04;
        let plate = smoothstep(1.02, 0.86, hex_d);
        let bevel = smoothstep(0.18, 0.0, abs(hex_d - 0.86));
        let inner_hex = smoothstep(0.10, 0.0, abs(hex_d - 0.48));
        let irid = 0.5 + 0.5 * sin(p.x * 5.0 - p.y * 4.0 + uniforms.time * 1.2 + seed * 6.28318);
        let slate_teal = mix(
            srgb_to_linear(vec3<f32>(0.30, 0.54, 0.60)),
            srgb_to_linear(vec3<f32>(0.64, 0.86, 0.86)),
            irid,
        );
        let shell_col = mix(col, slate_teal, 0.54);

        rgb = (shell_col * (0.40 + 0.22 * irid) * plate * dic_mod
            + mix(shell_col, white, 0.56) * (bevel * 0.92 + inner_hex * 0.42)) * lum;
        alpha = clamp(plate * 0.92 + bevel * 0.25, 0.0, 0.98);
    }

    // Newborn soft pellicle sheen across non-Core organs too.
    if (birth < 0.98 && ctype >= 0.5) {
        let b_r = 1.0 + (1.0 - birth) * 0.26;
        let b_ring = smoothstep(0.14, 0.0, abs(raw_r - b_r)) * (1.0 - birth) * 0.72;
        rgb += mix(col, white, 0.58) * b_ring;
        alpha = max(alpha, b_ring * 0.65);
    }

    // Progressive rupture fissures & torn-open bilayer edges on wounded / dismembered cells.
    if (dmg > 0.02) {
        let wound_n = fbm2(p * 3.8 + vec2<f32>(seed * 9.1, seed * 4.7));
        let fissure = smoothstep(0.11 * dmg + 0.02, 0.0, abs(wound_n - 0.50)) * smoothstep(1.02, 0.22, r);
        let bruise = smoothstep(0.45, 0.85, wound_n) * dmg * 0.38;
        let hot_wound = mix(col, srgb_to_linear(vec3<f32>(1.00, 0.55, 0.38)), 0.52);
        rgb = rgb * (1.0 - bruise) + hot_wound * fissure * (0.85 + 0.45 * dmg) * lum;
        alpha = max(alpha, fissure * 0.55 * dmg);
    }
    if (is_debris) {
        // Carve a jagged ripped chunk out of the severed cell with a curling bright torn lipid edge.
        let tear_n = fbm2(p * 2.9 + vec2<f32>(seed * 14.3, -seed * 6.9));
        let tear_cut = p.x * 0.55 + (tear_n - 0.5) * 0.92;
        let dissolve_shift = (1.0 - debris_fade) * 0.85;
        let keep_mask = smoothstep(0.18 - dissolve_shift, 0.42 - dissolve_shift, -tear_cut);
        let rip_edge = smoothstep(0.11, 0.0, abs(-tear_cut - (0.30 - dissolve_shift))) * smoothstep(1.05, 0.15, r);
        let hot_lip = mix(col, srgb_to_linear(vec3<f32>(1.00, 0.92, 0.78)), 0.58);
        let d_a = (alpha * keep_mask + rip_edge * 0.85) * debris_fade;
        rgb = (rgb * keep_mask * (0.72 + 0.28 * debris_fade) + hot_lip * rip_edge * 1.15) * debris_fade;
        alpha = clamp(d_a, 0.0, 0.95);
    }

    alpha = clamp(alpha * fade_a, 0.0, 0.98);
    if (alpha < 0.004) {
        discard;
    }
    return vec4<f32>(rgb * fade_a, alpha);
}

// ---------------------------------------------------------------------------
// 9. Organic Microscopic Events (Phagocytosis Siphon, Cytoplasmic Lysis Spray,
//    Membrane Rupture, Chitin Deflection, Mitotic Fission, Speciation Halo)
// ---------------------------------------------------------------------------

struct EffectInput {
    @location(0) pos_aux: vec4<f32>, // x, y, aux_x (radius or x2), aux_y (angle or y2)
    @location(1) params: vec4<f32>,  // life, life_step, kind, hue
}

struct EffectOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) life: f32,
    @location(2) @interpolate(flat) kind: f32,
    @location(3) @interpolate(flat) fade: f32,
    @location(4) @interpolate(flat) life_pow: f32,
    @location(5) @interpolate(flat) base_col: vec3<f32>,
    @location(6) @interpolate(flat) seed: f32,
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
        let p0 = inst.pos_aux.xy;
        let p1 = inst.pos_aux.zw;
        let mid = (p0 + p1) * 0.5;
        let d = p1 - p0;
        let len = max(length(d), 4.0);
        let dir = d / len;
        let perp = vec2<f32>(-dir.y, dir.x);
        let half_w = select(5.5 * (1.0 - life * 0.45), 7.8 * (1.0 - life * 0.28), kind > 5.5);
        let wp = mid + dir * (q.x * (len * 0.58 + 3.0)) + perp * (q.y * half_w);
        out.pos = vec4<f32>(world_to_screen(wp, ascale), 0.0, 1.0);
        out.seed = fract(p0.x * 0.037 + p0.y * 0.071 + p1.x * 0.019);
    } else {
        let sc = world_to_screen(inst.pos_aux.xy, ascale);
        let expand = select(
            0.28 + 0.72 * pow(life, 0.55),
            0.42 + 0.58 * pow(life, 0.45),
            kind < 0.5 || kind > 6.5,
        );
        let sr = (inst.pos_aux.z * expand) / uniforms.world_size * 2.0 * uniforms.camera_zoom;
        let ang = inst.pos_aux.w;
        let ca = cos(ang);
        let sa = sin(ang);
        let rotate = kind < 0.5 || (kind > 4.5 && kind < 5.5) || kind > 6.5;
        let rq = select(q, vec2<f32>(q.x * ca - q.y * sa, q.x * sa + q.y * ca), rotate);
        out.pos = vec4<f32>(sc + rq * sr * ascale, 0.0, 1.0);
        // Mix impact position with angle so identical impact angles never repeat identical sprays.
        out.seed = fract(inst.pos_aux.x * 0.037 + inst.pos_aux.y * 0.071 + ang * 0.15915494) * 19.7;
    }

    // Hoist quad-uniform values out of the fragment shader.
    out.uv = q;
    out.life = life;
    out.kind = kind;
    out.fade = (1.0 - life) * (1.0 - life);
    out.life_pow = pow(life, 0.60);
    out.base_col = hsv2rgb(inst.params.w, 0.80, 1.0);
    return out;
}

@fragment
fn effect_fs(in: EffectOut) -> @location(0) vec4<f32> {
    let life = in.life;
    let fade = in.fade;
    let kind = in.kind;
    let base_col = in.base_col;
    let seed = in.seed;

    // 4 = Mitotic division tether filament
    if (kind > 3.5 && kind < 4.5) {
        let pinch = 0.35 + 0.65 * in.uv.x * in.uv.x;
        let d = abs(in.uv.y) / pinch;
        let strand = exp(-d * d * 8.0) * smoothstep(1.0, 0.72, abs(in.uv.x)) * fade;
        let col = mix(base_col, vec3<f32>(0.95, 1.0, 1.0), 0.50);
        return vec4<f32>(col * strand * 0.88, strand);
    }

    // 6 = Phagocytosis / Cytoplasmic feeding siphon with tapered meniscus & pulsing vesicles
    if (kind > 5.5 && kind < 6.5) {
        let u = in.uv.x * 0.5 + 0.5; // 0 = prey cell, 1 = predator jaw
        let wave_phase = -life * 11.0 + seed * 3.1;
        let arch_env = sin(u * 3.14159265);
        let wave = sin(u * 8.5 + wave_phase) * 0.14 * arch_env;
        let dy = abs(in.uv.y - wave);
        // Meniscus flare at both prey and jaw ends, slender translucent throat in middle.
        let men_t = (u - 0.52) * 1.9;
        let meniscus = 0.24 + 0.36 * (men_t * men_t) - 0.08 * u;
        let env_x = smoothstep(0.0, 0.12, u) * smoothstep(1.0, 0.88, u);
        let core_mucus = exp(-(dy * dy) / max(meniscus * meniscus * 0.52, 0.012)) * env_x * 0.44;
        let sheen_d = (dy - meniscus * 0.65) * 8.5;
        let sheen = exp(-sheen_d * sheen_d) * env_x * 0.28;

        var beads = 0.0;
        for (var k = 0; k < 5; k++) {
            let kf = f32(k);
            let bu = fract(kf * 0.20 + life * 1.38 + seed * 0.17);
            let b_wave = sin(bu * 8.5 + wave_phase) * 0.14 * sin(bu * 3.14159265);
            let b_scale = mix(0.28, 0.14, bu); // ingested vesicles shrink as drawn into jaw
            let bd = length(vec2<f32>((u - bu) * 3.3, in.uv.y - b_wave));
            beads += smoothstep(b_scale, b_scale * 0.18, bd)
                * smoothstep(0.0, 0.12, bu) * smoothstep(1.0, 0.86, bu);
        }

        let hot = mix(base_col, srgb_to_linear(vec3<f32>(1.00, 0.94, 0.82)), 0.56);
        let rgb = (base_col * (core_mucus + sheen * 0.85) + hot * beads * 1.05) * fade;
        let a = clamp((core_mucus + sheen + beads) * fade, 0.0, 0.92);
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

    // 0 = Organic cytoplasmic puncture micro-spray (position+angle seeded so sprays vary naturally)
    if (kind < 0.5) {
        let shear_col = mix(base_col, srgb_to_linear(vec3<f32>(1.00, 0.42, 0.44)), 0.36);
        let bright = mix(base_col, srgb_to_linear(vec3<f32>(1.00, 0.96, 0.90)), 0.55);

        let n = fbm2(p * 3.6 + vec2<f32>(seed * 1.7 + life * 1.4, seed * 0.9 - life * 1.1));
        let mist = exp(-r * r * 5.2) * (0.35 + 0.65 * n) * (1.0 - life) * 0.46;

        let vr_base = mix(0.11, 0.044, life);
        var droplets = 0.0;
        var cores = 0.0;
        for (var i = 0; i < 8; i++) {
            let fi = f32(i);
            let h1 = hash21(vec2<f32>(fi * 3.17 + seed, 11.7));
            let h2 = hash21(vec2<f32>(fi * 5.41 + seed, 29.3));
            let ang = (h1 - 0.5) * 4.4 + (fi - 3.5) * 0.42;
            let dist = 0.12 + (0.35 + 0.52 * h2) * in.life_pow;
            let center = vec2<f32>(cos(ang), sin(ang)) * dist;
            let vr = vr_base * (0.72 + 0.55 * h2);
            let d = length(p - center);
            droplets += smoothstep(vr * 1.45, vr * 0.25, d) * (0.65 + 0.35 * h1);
            cores += smoothstep(vr * 0.65, 0.0, d);
        }

        let a = clamp((mist + droplets * 0.90) * fade, 0.0, 0.94);
        if (a < 0.004) {
            discard;
        }
        let rgb = (shear_col * mist + base_col * droplets * 0.80 + bright * cores * 0.84) * fade;
        return vec4<f32>(rgb, a);
    }

    // 7 = Authentic cellular lysis: curling bilayer membrane wisps + refractive organelle scatter
    if (kind > 6.5) {
        let hot = mix(base_col, srgb_to_linear(vec3<f32>(1.00, 0.97, 0.90)), 0.58);
        let ang = atan2(p.y, p.x);

        let curl_dir = vec2<f32>(cos(ang), sin(ang));
        let tear_a = fbm2(curl_dir * 2.6 + vec2<f32>(seed * 0.8, life * 1.7));
        let tear_b = fbm2(curl_dir * 4.5 + vec2<f32>(-seed * 0.6, life * 2.1 + 3.2));
        let mem_r = 0.20 + 0.64 * in.life_pow + (tear_a - 0.5) * 0.30;
        let mem_gap = smoothstep(0.40, 0.66, tear_a * 0.7 + tear_b * 0.3);
        let wisp_outer = smoothstep(0.11, 0.0, abs(r - mem_r)) * mem_gap * (1.0 - life) * 0.74;
        let wisp_inner = smoothstep(0.09, 0.0, abs(r - (mem_r * 0.76 + 0.06))) * smoothstep(0.50, 0.75, tear_b) * (1.0 - life) * 0.36;

        let cloud_n = fbm2(p * 3.9 + vec2<f32>(seed * 1.1, life * 1.9));
        let cloud = exp(-r * r * 3.8) * cloud_n * fade * 0.50;

        let gr_base = mix(0.095, 0.036, life);
        var granules = 0.0;
        var glints = 0.0;
        for (var i = 0; i < 12; i++) {
            let fi = f32(i);
            let h1 = hash21(vec2<f32>(fi * 2.31 + seed, 7.1));
            let h2 = hash21(vec2<f32>(fi * 4.73 + seed, 19.9));
            let g_ang = fi * 0.5236 + (h1 - 0.5) * 0.55 + life * (h1 - 0.5) * 0.35;
            let g_dist = 0.08 + (0.26 + 0.64 * h2) * in.life_pow;
            let c = vec2<f32>(cos(g_ang), sin(g_ang)) * g_dist;
            let gr = gr_base * (0.65 + 0.65 * h1);
            let d = length(p - c);
            granules += smoothstep(gr * 1.4, gr * 0.2, d);
            glints += smoothstep(gr * 0.52, 0.0, d);
        }

        let wisps = wisp_outer + wisp_inner;
        let rgb = (base_col * (cloud + wisps * 0.88 + granules * 0.82) + hot * glints * 0.86) * fade;
        let a = clamp((cloud + wisps + granules * 0.85) * fade, 0.0, 0.94);
        if (a < 0.004) {
            discard;
        }
        return vec4<f32>(rgb, a);
    }

    // 5 = Chitin armor crystalline deflection crescent + tiny glint flecks
    if (kind > 4.5) {
        let arc_mask = smoothstep(-0.15, 0.55, p.x / max(r, 0.001));
        let crescent = smoothstep(0.14, 0.0, abs(r - (0.35 + 0.45 * life))) * arc_mask;
        let fleck_r = 0.28 + 0.58 * life;
        var flecks = 0.0;
        for (var i = 0; i < 4; i++) {
            let fi = f32(i);
            let fa = (fi - 1.5) * 0.55;
            let fc = vec2<f32>(cos(fa), sin(fa)) * fleck_r;
            flecks += smoothstep(0.09, 0.015, length(p - fc));
        }
        let col = srgb_to_linear(vec3<f32>(0.76, 0.88, 0.96));
        let a = (crescent * 0.80 + flecks * 0.85) * fade;
        return vec4<f32>(col * a * 1.05, clamp(a, 0.0, 0.94));
    }

    // 3 = Speciation / structural breakthrough: soft irregular expanding membrane halo (no star/asterisk)
    if (kind > 2.5) {
        let ang = atan2(p.y, p.x);
        let dir = vec2<f32>(cos(ang), sin(ang));
        let warp = fbm2(dir * 2.1 + vec2<f32>(seed * 0.65, life * 1.2)) - 0.5;
        let ring_r = 0.18 + 0.66 * in.life_pow + warp * 0.18;
        let outer_d = (r - ring_r) * 7.2;
        let inner_d = (r - ring_r * 0.68) * 5.2;
        let outer_halo = exp(-outer_d * outer_d) * (0.68 + 0.32 * warp);
        let inner_veil = exp(-inner_d * inner_d) * 0.34;
        let core_bloom = exp(-r * r * 5.5) * (1.0 - life) * 0.42;
        let col = mix(base_col, srgb_to_linear(vec3<f32>(1.0, 0.97, 0.88)), 0.42);
        let a = (outer_halo * 0.76 + inner_veil + core_bloom) * fade;
        return vec4<f32>(col * a * 1.08, clamp(a, 0.0, 0.90));
    }

    // 1 = Nutrient dispersal plume | 2 = Ecological selection wave
    if (kind > 1.5) {
        let ring = smoothstep(0.08, 0.0, abs(r - 0.86)) * fade * 0.62;
        return vec4<f32>(base_col * ring, ring);
    }

    let n = fbm2(p * 4.2 + vec2<f32>(life * 1.5 + seed * 0.3, -life * 1.2));
    let plume = exp(-r * r * 3.4) * (0.4 + 0.6 * n) * fade * 0.68;
    let col = srgb_to_linear(vec3<f32>(0.24, 0.94, 0.68));
    return vec4<f32>(col * plume, clamp(plume, 0.0, 0.85));
}
