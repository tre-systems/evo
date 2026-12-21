// Evo v2 — Dark-Field Bioluminescent Microscopy & Evo-Devo WebGPU Shaders.
//
// Renders:
//   1. Seamless world-space aquatic habitat (volumetric sunlit shafts, dual-phase
//      curl-warped optical caustics, abyss attenuation, live hydrothermal vent plumes)
//   2. Physical sculpted basalt reef outcrops with world-scale layered strata,
//      3-tap finite-difference normals, biofilm ledges, and soft cast floor shadows
//   3. Parallax marine snow motes
//   4. Discrete drifting organic nutrient droplets (plankton / mineral vents / carrion)
//   5. Fluid wake ribbons behind beating flagella (drawn into half-res trail target)
//   6. Interpolated cytoplasmic membrane bridges with wet ectoplasm sheaths
//   7. Organ-specific cellular micro-anatomy with oblique DIC relief, linear HDR
//      pigments, premultiplied alpha, elastic squash, pan-organ senescence cues,
//      dark eye sockets, articulated chitin jaws, and rupture/debris rendering
//   8. Organic microscopic events (lysis sprays, feeding siphons, mitotic tethers,
//      chitin deflections, thin iridescent speciation ripples)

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
    vents: array<vec4<f32>, 4>, // bytes 48..112: (world_x, world_y, strength, phase)
    prev_color_mode: f32, // byte 112
    color_blend: f32,     // byte 116 (0..1 smooth lens blend)
    focus_fade: f32,      // byte 120 (0..1 smooth selection reticle/dim fade)
    _pad_u: f32,          // byte 124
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
// 1. Living Aquatic Habitat Backdrop (Sun Shafts, Optical Wave Caustics, Vent Plumes)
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

// Dual-phase curl-warped refractive wave interference for natural aquatic caustic sheets.
// Eliminates uniform Voronoi Y-junction cobwebs while cutting backdrop fragment cost.
fn optical_caustics(wp: vec2<f32>, phase_a: f32, phase_b: f32, t: f32) -> f32 {
    let a1 = sin(dot(wp, vec2<f32>(6.4, 2.3)) + phase_a + t * 0.48);
    let a2 = sin(dot(wp, vec2<f32>(-3.8, 6.1)) - phase_b * 0.85 - t * 0.39 + 1.3);
    let a3 = sin(dot(wp, vec2<f32>(2.7, -5.8)) + phase_a * 0.65 + t * 0.31 + 2.9);
    let cusp_a = 1.0 - abs(a1 + a2 * 0.85 + a3 * 0.55) * 0.42;

    let q = wp * 1.55 + vec2<f32>(a2 * 0.17, a1 * 0.17);
    let b1 = sin(dot(q, vec2<f32>(5.1, -4.2)) + phase_b - t * 0.45 + 0.7);
    let b2 = sin(dot(q, vec2<f32>(3.6, 5.7)) - phase_a * 0.75 + t * 0.36 + 4.1);
    let cusp_b = 1.0 - abs(b1 + b2 * 0.90) * 0.52;

    // Asymmetric ridge sharpness: slender shimmering crests over broad velvety troughs.
    let ridge_a = pow(clamp(cusp_a, 0.0, 1.0), 5.2);
    let ridge_b = pow(clamp(cusp_b, 0.0, 1.0), 6.2) * 0.72;
    return clamp(ridge_a * 0.74 + ridge_b * 0.60 + ridge_a * ridge_b * 0.85, 0.0, 1.0);
}

// Returns vec2(translucent_billows, shimmering_amber_wisps) rising from a live vent origin.
fn thermal_plume(wx: f32, wy: f32, origin: vec2<f32>, t: f32, seed: f32) -> vec2<f32> {
    let rise = origin.y - wy; // positive upward above vent mouth
    if (rise < -0.05 || rise > 0.88 || abs(wx - origin.x) > 0.45) {
        return vec2<f32>(0.0);
    }
    let rise_t = clamp(rise / 0.88, 0.0, 1.0);
    let sway = (fbm2(vec2<f32>(origin.x * 2.3 + seed, rise * 3.2 - t * 0.28)) - 0.5)
        * (0.10 + rise_t * 0.26);
    let spread = 0.048 + rise_t * 0.165;
    let dx = (wx - origin.x - sway) / spread;
    let radial = exp(-dx * dx * 1.55);

    // Upward-advected turbulent billows using two counter-drifting octaves.
    let billow_a = fbm2(vec2<f32>((wx - origin.x) * 7.8 + seed * 3.1, rise * 5.0 - t * 0.34));
    let billow_b = fbm2(vec2<f32>((wx - origin.x) * 13.5 - seed * 2.3 + sway * 4.0, rise * 8.6 - t * 0.56));
    let turb = 0.36 + 0.44 * billow_a + 0.34 * billow_b;
    let vert_smoke = smoothstep(-0.04, 0.08, rise) * pow(max(1.0 - rise_t, 1e-4), 1.55);
    let smoke = radial * vert_smoke * turb;

    // Delicate amber thermal wisps near the vent fissure throat.
    let ember_t = clamp(rise / 0.44, 0.0, 1.0);
    let e_dx = (wx - origin.x - sway * 0.65) / (0.030 + ember_t * 0.068);
    let wisp_n = smoothstep(0.38, 0.86, billow_b);
    let shimmer = 0.78 + 0.22 * sin(t * 2.2 + seed * 6.28318 + rise * 9.0);
    let ember = exp(-e_dx * e_dx * 2.1)
        * smoothstep(-0.02, 0.05, rise)
        * pow(max(1.0 - ember_t, 1e-4), 1.9)
        * (0.35 + 0.65 * wisp_n) * shimmer;

    return vec2<f32>(smoke, ember);
}

@fragment
fn backdrop_fs(in: BackdropOut) -> @location(0) vec4<f32> {
    let ascale = aspect_scale();
    let w = in.ndc / (uniforms.camera_zoom * ascale) - vec2<f32>(uniforms.camera_x, uniforms.camera_y);
    let wx = w.x;
    let wy = -w.y; // -1 = top sunlit surface, +1 = bottom benthic floor
    let t = uniforms.time;
    let p_base = vec2<f32>(wx, wy);

    // Two decorrelated fbm2 warp axes producing incompressible-feeling optical refraction.
    let wx_n = fbm2(p_base * 1.9 + vec2<f32>(t * 0.026, -t * 0.019));
    let wy_n = fbm2(p_base * 2.1 + vec2<f32>(-t * 0.021, t * 0.024) + vec2<f32>(5.3, 9.7));
    let wp = p_base + vec2<f32>(wy_n - 0.5, -(wx_n - 0.5)) * 0.22;

    let caustic_filaments = optical_caustics(wp, wx_n * 3.1, wy_n * 3.1, t);
    let rip_raw = clamp(fbm2(wp * 3.1 + vec2<f32>(0.0, t * 0.020)), 0.0, 1.0);
    let ambient_ripple = rip_raw * rip_raw * 0.30;

    // Volumetric descending sunlight shafts gently bent by water motion.
    let shaft_warp = (wx_n - 0.5) * 1.1 + (wy_n - 0.5) * 0.6;
    let shaft_a = 0.5 + 0.5 * sin(wx * 4.5 + wy * 1.10 + shaft_warp + t * 0.16);
    let shaft_b = 0.5 + 0.5 * sin(wx * 8.2 + wy * 1.70 - shaft_warp * 0.7 - t * 0.12 + 1.6);
    let shaft_c = 0.5 + 0.5 * sin(wx * 12.8 + wy * 2.3 + t * 0.09 + 3.1);
    let sun_rays = pow(max(shaft_a * 0.50 + shaft_b * 0.32 + shaft_c * 0.18, 0.0), 2.1)
        * smoothstep(1.05, -0.85, wy);
    let sun_dim = 1.0 - uniforms.shock_dim * 0.76;

    var base_col = vec3<f32>(0.004, 0.011, 0.026);
    var caustic_tint = vec3<f32>(0.022, 0.072, 0.098);
    var shaft_tint = vec3<f32>(0.024, 0.088, 0.102);
    var plume_smoke_col = vec3<f32>(0.024, 0.036, 0.046);
    var plume_ember_col = vec3<f32>(0.076, 0.038, 0.016);
    var vent_floor_col = vec3<f32>(0.056, 0.026, 0.010);
    var sun_light = 0.0;

    if (uniforms.habitat_mode < 0.5) {
        // 0 = TidalPool: cerulean-emerald sunlit shallows fading to velvety midnight-indigo floor.
        let depth = clamp((wy + 1.0) * 0.5, 0.0, 1.0);
        sun_light = pow(clamp(1.0 - depth * 0.96, 0.0, 1.0), 1.38) * sun_dim;
        base_col = mix(
            vec3<f32>(0.003, 0.008, 0.022),
            vec3<f32>(0.011, 0.056, 0.082),
            sun_light,
        );
        caustic_tint = mix(
            vec3<f32>(0.014, 0.034, 0.068),
            vec3<f32>(0.050, 0.168, 0.166),
            sun_light,
        );
        shaft_tint = vec3<f32>(0.026, 0.095, 0.112);
        plume_smoke_col = vec3<f32>(0.028, 0.042, 0.048);
        plume_ember_col = vec3<f32>(0.082, 0.042, 0.018);
    } else if (uniforms.habitat_mode < 1.5) {
        // 1 = AbyssalGradient: sunlit teal left shallows vs deep sapphire-indigo right abyss.
        let leftness = smoothstep(0.28, -0.32, wx);
        sun_light = leftness * sun_dim;
        base_col = mix(
            vec3<f32>(0.003, 0.007, 0.028),
            vec3<f32>(0.011, 0.055, 0.072),
            sun_light,
        );
        caustic_tint = mix(
            vec3<f32>(0.012, 0.028, 0.072),
            vec3<f32>(0.044, 0.146, 0.138),
            sun_light,
        );
        shaft_tint = vec3<f32>(0.022, 0.082, 0.090);
        plume_smoke_col = vec3<f32>(0.026, 0.034, 0.050);
        plume_ember_col = vec3<f32>(0.086, 0.040, 0.016);
    } else if (uniforms.habitat_mode < 2.5) {
        // 2 = OpenPelagic: vast cyan-slate pelagic water with drifting sunlit caustic pools.
        let pool = 0.5 + 0.5 * cos(wx * 2.0 + t * 0.048) * cos(wy * 2.0 - t * 0.038);
        sun_light = (0.24 + 0.68 * pool) * sun_dim;
        base_col = mix(
            vec3<f32>(0.004, 0.013, 0.032),
            vec3<f32>(0.012, 0.054, 0.084),
            sun_light,
        );
        caustic_tint = vec3<f32>(0.032, 0.112, 0.138);
        shaft_tint = vec3<f32>(0.024, 0.082, 0.112);
        plume_smoke_col = vec3<f32>(0.022, 0.042, 0.052);
        plume_ember_col = vec3<f32>(0.074, 0.038, 0.018);
    } else {
        // 3 = PrimordialSoup: rich warm amber-teal murky organic broth.
        let depth = clamp((wy + 1.0) * 0.5, 0.0, 1.0);
        sun_light = pow(clamp(1.0 - depth * 0.74, 0.0, 1.0), 1.18) * sun_dim;
        base_col = mix(
            vec3<f32>(0.010, 0.014, 0.018),
            vec3<f32>(0.034, 0.062, 0.044),
            sun_light,
        );
        caustic_tint = vec3<f32>(0.078, 0.118, 0.072);
        shaft_tint = vec3<f32>(0.064, 0.088, 0.046);
        plume_smoke_col = vec3<f32>(0.040, 0.038, 0.024);
        plume_ember_col = vec3<f32>(0.078, 0.048, 0.018);
        vent_floor_col = vec3<f32>(0.050, 0.032, 0.012);
    }

    // Drive luminous rising hydrothermal plumes directly from live uniforms.vents across ALL habitats.
    let half_ws = max(uniforms.world_size * 0.5, 1.0);
    var plume_smoke = 0.0;
    var plume_ember = 0.0;
    var vent_glow = 0.0;
    for (var i = 0; i < 4; i++) {
        let v = uniforms.vents[i];
        if (v.z > 0.01) {
            let origin = v.xy / half_ws;
            let strength = clamp(v.z, 0.0, 2.0);
            let p_data = thermal_plume(wx, wy, origin, t, v.w);
            plume_smoke += p_data.x * strength;
            plume_ember += p_data.y * strength;
            let vd = vec2<f32>((wx - origin.x) * 1.1, (wy - origin.y) * 1.8);
            vent_glow += exp(-dot(vd, vd) * 15.0) * strength;
        }
    }

    // Attenuate caustic filaments sharply into deep abyss so floors stay velvety dark.
    let abyss_atten = smoothstep(0.05, 0.90, sun_light);
    base_col += shaft_tint * sun_rays * sun_light * 0.86;
    base_col += vent_floor_col * min(vent_glow, 1.15) * 0.65;

    // Ecological shock tinting.
    if (uniforms.shock_dim > 0.001) {
        base_col = mix(base_col, vec3<f32>(0.004, 0.009, 0.026), uniforms.shock_dim * 0.55);
    }
    if (uniforms.shock_mutagen > 0.001) {
        let pulse = 0.65 + 0.35 * sin(t * 2.3 + length(p_base) * 4.5);
        caustic_tint += vec3<f32>(0.088, 0.024, 0.142) * uniforms.shock_mutagen * pulse;
    }

    // Soft rounded dark-water perimeter vignette (no hard rectangular world border).
    let radial = length(p_base * 0.90);
    let outer_falloff = smoothstep(1.52, 0.58, radial);
    let water = base_col
        + caustic_tint * (caustic_filaments * 0.56 + ambient_ripple * 0.32) * abyss_atten
        + plume_smoke_col * min(plume_smoke, 1.20) * 0.72
        + plume_ember_col * min(plume_ember, 0.95) * 0.68;
    let col = water * (0.58 + 0.42 * outer_falloff);
    return vec4<f32>(col, 1.0);
}

// ---------------------------------------------------------------------------
// 2. Sculpted Layered Basalt Reef Outcrops (Physical Obstacles)
// ---------------------------------------------------------------------------

struct RockInput {
    @location(0) data: vec4<f32>, // x, y, radius, seed
}

struct RockOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) seed: f32,
    @location(2) world_p: vec2<f32>,
    @location(3) wp_eps: f32,
}

@vertex
fn rock_vs(inst: RockInput, @builtin(vertex_index) vi: u32) -> RockOut {
    var out: RockOut;
    let q = QUAD_VERTICES[vi];
    let ascale = aspect_scale();
    // Generous slightly down-right shifted quad so ridged silhouettes & soft cast floor shadow never clip.
    let local_p = q * vec2<f32>(1.38, 1.44) + vec2<f32>(0.06, -0.12);
    let r_world = inst.data.z;
    // Invert Y into world space so +out.uv.y points UP on screen (matching sun_dir).
    let world_off = vec2<f32>(local_p.x * r_world, -local_p.y * r_world);
    let half_ws = max(uniforms.world_size * 0.5, 1.0);
    out.pos = vec4<f32>(world_to_screen(inst.data.xy + world_off, ascale), 0.0, 1.0);
    out.uv = local_p;
    out.seed = inst.data.w;
    out.world_p = (inst.data.xy + world_off) / half_ws;
    out.wp_eps = (0.030 * r_world) / half_ws;
    return out;
}

// World-scale directional layered columnar/sedimentary basalt strata.
// Returns vec2(height, facets) where facets encodes fracture/crevice AO.
fn rock_height(p: vec2<f32>, world_p: vec2<f32>, seed: f32) -> vec2<f32> {
    let tilt = 0.22 + (fract(seed * 3.17) - 0.5) * 0.42;
    let ct = cos(tilt);
    let st = sin(tilt);
    let sp = vec2<f32>(world_p.x * ct - world_p.y * st, world_p.x * st + world_p.y * ct);

    let shift = vec2<f32>(seed * 1.9, seed * 3.1);
    let warp = fbm2(sp * 5.8 + shift) - 0.5;
    let strata_wave = 0.5 + 0.5 * sin((sp.y * 19.0 + warp * 4.8) * 3.14159265);
    let terrace = smoothstep(0.16, 0.84, strata_wave);

    let crag_n = fbm2(sp * 11.5 + shift * 1.7 + vec2<f32>(warp * 2.0, -warp * 1.5));
    let ridge = 1.0 - abs(crag_n * 2.0 - 1.0);

    // Subtle vertical columnar jointing fissures breaking across horizontal bedding planes.
    let joint_n = abs(fbm2(vec2<f32>(sp.x * 16.0 + warp * 2.2, sp.y * 4.8) + shift * 2.1) * 2.0 - 1.0);
    let crack_ao = smoothstep(0.03, 0.24, joint_n);

    let dome = max(0.0, 1.0 - dot(p, p) * 0.68);
    let height = dome * 0.56 + terrace * 0.20 + ridge * 0.16 + crack_ao * 0.10;
    let facets = clamp(crack_ao * (0.48 + 0.52 * terrace), 0.0, 1.0);
    return vec2<f32>(height, facets);
}

@fragment
fn rock_fs(in: RockOut) -> @location(0) vec4<f32> {
    let p = in.uv;
    let plen = max(length(p), 1e-4);
    let dir = p / plen;

    // Distinct ridged-noise boulder silhouettes with subtle eccentricity (no lookalike pentagons).
    let sil_ridge = 1.0 - abs(fbm2(dir * 2.1 + vec2<f32>(in.seed * 5.3, -in.seed * 3.7)) * 2.0 - 1.0);
    let sil_fine = fbm2(dir * 4.4 + vec2<f32>(-in.seed * 2.9, in.seed * 6.1)) - 0.5;
    let wobble = clamp((sil_ridge - 0.54) * 0.20 + sil_fine * 0.09, -0.11, 0.13);
    let ecc = vec2<f32>(1.0 + 0.06 * sin(in.seed * 4.7), 1.0 - 0.06 * sin(in.seed * 4.7));
    let r = length(p * ecc) + wobble;

    // Soft cast floor shadow shifted slightly down-right beneath the outcrop.
    let shadow_p = p - vec2<f32>(0.09, -0.17);
    let shadow_r = length(shadow_p * ecc) + wobble * 0.65;
    if (r > 1.10 && shadow_r > 1.14) {
        discard;
    }

    // 3-tap forward finite differences (50% cheaper than 5-tap central differences).
    let eps = 0.030;
    let hc_f = rock_height(p, in.world_p, in.seed);
    let h_x = rock_height(p + vec2<f32>(eps, 0.0), in.world_p + vec2<f32>(in.wp_eps, 0.0), in.seed).x;
    let h_y = rock_height(p + vec2<f32>(0.0, eps), in.world_p + vec2<f32>(0.0, -in.wp_eps), in.seed).x;
    let hx = (h_x - hc_f.x) * 2.0;
    let hy = (h_y - hc_f.x) * 2.0;
    let normal = normalize(vec3<f32>(-hx * 5.6, -hy * 5.6, 1.0));

    let rock_mask = smoothstep(1.01, 0.90, r);
    let crevice_ao = hc_f.y;
    let grain = fbm2(in.world_p * 26.0 + vec2<f32>(in.seed * 3.1, in.seed * 5.9));

    // Top-left euphotic light + subtle bottom warm hydrothermal catchlight.
    let sun_dir = normalize(vec3<f32>(-0.28, 0.86, 0.42));
    let vent_dir = normalize(vec3<f32>(0.16, -0.92, 0.34));
    let ndl = max(0.0, dot(normal, sun_dir));
    let vent_ndl = max(0.0, dot(normal, vent_dir));
    let rim_up = smoothstep(0.64, 0.96, r) * max(0.0, dot(dir, normalize(vec2<f32>(-0.25, 0.95))));
    let rim_down = smoothstep(0.66, 0.96, r) * max(0.0, dot(dir, normalize(vec2<f32>(0.12, -0.98))));
    let caustic_shimmer = 0.55 + 0.45 * sin(in.world_p.x * 16.0 + in.world_p.y * 7.0 + uniforms.time * 0.85 + in.seed);
    // Matte wet volcanic basalt sheen (restrained low-power broad lobe, no plastic gloss).
    let rough_spec = pow(max(0.0, dot(reflect(-sun_dir, normal), vec3<f32>(0.0, 0.0, 1.0))), 5.5);

    let basalt_dark = vec3<f32>(0.008, 0.013, 0.024);
    let basalt_mid = vec3<f32>(0.027, 0.041, 0.060);
    var col = mix(basalt_dark, basalt_mid, clamp(hc_f.x * 0.62 + grain * 0.36, 0.0, 1.0) * (0.34 + 0.66 * ndl));
    col *= 0.44 + 0.56 * crevice_ao;

    // Subtle olive-emerald biofilm/moss crust on sunlit upward-facing ledges.
    let sun_fade = 1.0 - uniforms.shock_dim * 0.65;
    let moss_n = fbm2(in.world_p * 18.0 + vec2<f32>(in.seed * 2.3, 4.1));
    let ledge = smoothstep(0.10, 0.60, normal.y) * smoothstep(-0.22, 0.52, p.y)
        * smoothstep(0.38, 0.72, moss_n);
    let moss_col = vec3<f32>(0.022, 0.064, 0.040) * (0.42 + 0.58 * ndl) * sun_fade;
    col = mix(col, moss_col, ledge * 0.62);

    // Sunlit cyan caustic ridge catchlight + understated rough stone sheen.
    let rim_col = vec3<f32>(0.088, 0.30, 0.35) * sun_fade;
    col += rim_col * (rim_up * (0.58 + 0.46 * caustic_shimmer) + rough_spec * 0.075);
    // Warm mineral bottom rim catchlight from hydrothermal vents.
    col += vec3<f32>(0.155, 0.072, 0.026) * (rim_down * 0.60 + vent_ndl * smoothstep(0.55, 0.95, r) * 0.22);

    // Premultiplied alpha: dark contact AO skirt + soft cast floor shadow beneath rock.
    let ao_halo = smoothstep(1.08, 0.90, r) * (1.0 - rock_mask);
    let cast_shadow = smoothstep(1.12, 0.66, shadow_r) * (1.0 - rock_mask);
    let shadow_a = clamp(ao_halo * 0.36 + cast_shadow * 0.42, 0.0, 0.60);
    let rock_a = rock_mask * 0.97;
    let alpha = clamp(rock_a + shadow_a * (1.0 - rock_a), 0.0, 0.98);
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
    let edge_fade = smoothstep(1.02, 0.78, abs(wrapped.x)) * smoothstep(1.02, 0.78, abs(wrapped.y));
    let sz = (0.0022 + 0.0036 * depth) * clamp(uniforms.camera_zoom * 0.5 + 0.5, 0.7, 1.8);
    let q = QUAD_VERTICES[vi];
    out.pos = vec4<f32>(wrapped + q * sz * ascale, 0.0, 1.0);
    out.uv = q;
    out.alpha = (0.07 + 0.14 * depth) * (0.65 + 0.35 * sin(t * 0.9 + id * 2.3)) * edge_fade;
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
    // Compact jewel-like droplets (plankton ~1.35x) with subtle intensity-linked depth halo.
    let scale_mul = select(select(1.35, 1.52, kind > 0.5), 1.42, kind > 1.5);
    let depth_var = 0.88 + 0.22 * intensity;
    let sr = (inst.data.z * scale_mul * depth_var * uniforms.creature_scale)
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
    let raw_r = length(in.uv);
    if (raw_r >= 1.0) {
        discard;
    }
    // Delicate organic shape wobble so drifting droplets read as living micro-orbs.
    let ang = atan2(in.uv.y, in.uv.x);
    let wobble = 0.06 * sin(ang * 3.0 + uniforms.time * 1.6 + in.seed * 19.0)
        + 0.035 * cos(ang * 5.0 - uniforms.time * 1.15 + in.seed * 31.0);
    let r = max(0.0, raw_r * (1.0 + wobble));
    let pulse = 0.88 + 0.12 * sin(uniforms.time * 2.6 + in.seed * 19.0);
    let core = smoothstep(0.42, 0.07, r);
    let edge_env = max(1.0 - raw_r, 0.0);
    let halo = exp(-r * r * 6.8) * edge_env * (1.4 - 0.4 * edge_env);
    let halo_var = 0.72 + 0.42 * in.intensity;

    var base = srgb_to_linear(vec3<f32>(0.16, 0.90, 0.60)); // 0 = emerald plankton
    var hot = srgb_to_linear(vec3<f32>(0.72, 1.00, 0.86));
    var halo_w = 0.30 * halo_var;
    var core_w = 0.86;
    var intensity_scale = 0.44 + 0.46 * in.intensity;

    if (in.kind > 1.5) {
        base = srgb_to_linear(vec3<f32>(0.66, 0.56, 0.98)); // 2 = pearl-lavender carrion detritus
        hot = srgb_to_linear(vec3<f32>(0.94, 0.88, 1.00));
        halo_w = 0.27 * halo_var;
        core_w = 0.76;
        intensity_scale = 0.42 + 0.44 * in.intensity;
    } else if (in.kind > 0.5) {
        // 1 = jewel-like warm amber hydrothermal mineral (restrained outer halo, crisp core)
        base = srgb_to_linear(vec3<f32>(0.96, 0.50, 0.12));
        hot = srgb_to_linear(vec3<f32>(1.00, 0.80, 0.34));
        halo_w = 0.19 * halo_var;
        core_w = 0.58;
        intensity_scale = 0.34 + 0.42 * in.intensity;
    }

    let env_fade = smoothstep(0.0, 0.28, in.intensity);
    let col = (base * halo * halo_w + hot * core * core_w) * intensity_scale * pulse * env_fade;
    let a = clamp((core * core_w + halo * halo_w) * intensity_scale * env_fade, 0.0, 0.92);
    if (a < 0.003) {
        discard;
    }
    return vec4<f32>(col, a);
}

// ---------------------------------------------------------------------------
// 5. Shared Cell Instance Input (28-float / 112-byte ABI) + Color Lens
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
    @location(12) extra: vec4<f32>,      // (age_frac, org_seed, squash, damage/debris)
    @location(13) traits: vec4<f32>,     // (toxin, camouflage, toxin_resist, 0.0)
    @location(14) ecology: vec4<f32>,    // (infection, mating_display, territory, symbiosis)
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

fn resolve_cell_color_mode(mode: f32, lineage_rgb: vec3<f32>, cell_type: f32, health: f32, neural: f32) -> vec3<f32> {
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

fn resolve_cell_color(lineage_rgb: vec3<f32>, cell_type: f32, health: f32, neural: f32) -> vec3<f32> {
    let curr = resolve_cell_color_mode(uniforms.color_mode, lineage_rgb, cell_type, health, neural);
    if (uniforms.color_blend >= 0.999) {
        return curr;
    }
    let prev = resolve_cell_color_mode(uniforms.prev_color_mode, lineage_rgb, cell_type, health, neural);
    return mix(prev, curr, smoothstep(0.0, 1.0, clamp(uniforms.color_blend, 0.0, 1.0)));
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

    let b_prog = clamp(inst.birth_progress, 0.0, 1.0);
    let b_ease = smoothstep(0.0, 0.85, b_prog);
    let b_swell = 0.055 * sin(b_prog * 3.14159265) * smoothstep(0.20, 0.85, b_prog);
    let birth_scale = clamp(mix(0.18, 1.0, b_ease) + b_swell, 0.12, 1.08);
    let birth_alpha = smoothstep(0.0, 0.32, b_prog);
    let r_world = inst.radius * uniforms.creature_scale * birth_scale;
    let tail_len = r_world * (0.9 + wake_strength * 2.2 + is_flag * 1.1);
    let tail_w = r_world * (0.55 + is_flag * 0.22);
    let world_off = dir * (q.x * tail_len - tail_len * 0.45) + perp * (q.y * tail_w);
    let sc = world_to_screen(pos + world_off, ascale);

    let hi = inst.highlight;
    let ff = smoothstep(0.0, 1.0, clamp(uniforms.focus_fade, 0.0, 1.0));
    let hi_mul = select(select(1.0, mix(1.0, 1.45, ff), hi > 0.25), mix(1.0, 0.12, ff), hi < -0.2);
    let tox_v = clamp(inst.traits.x, 0.0, 1.0);
    let camo_v = clamp(inst.traits.y, 0.0, 1.0) * (1.0 - tox_v * 0.55);
    let stealth_wake = mix(1.0, 0.22, camo_v);

    out.pos = vec4<f32>(sc, 0.0, 1.0);
    out.uv = q;
    out.color = resolve_cell_color(inst.color, ctype, inst.health, inst.neural_activity);
    out.alpha = wake_strength * (0.12 + 0.14 * is_flag) * hi_mul * birth_alpha * stealth_wake;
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
    let ff = smoothstep(0.0, 1.0, clamp(uniforms.focus_fade, 0.0, 1.0));
    var hi_mul = 1.0;
    if (raw_w > 50.0) {
        raw_w -= 100.0;
        hi_mul = mix(1.0, 1.25, ff);
    } else if (raw_w < -50.0) {
        raw_w += 100.0;
        hi_mul = mix(1.0, 0.18, ff);
    }

    // Wide wet gelatinous collar flares hug both cells; smoothly thicken budding bridges from 0.
    let half_w = max(raw_w, 0.0) * uniforms.creature_scale * 1.58;
    let world_p = mid + dir * (q.x * len * 0.70) + perp * (q.y * half_w);
    out.pos = vec4<f32>(world_to_screen(world_p, ascale), 0.0, 1.0);
    out.uv = q;
    out.color = inst.color_meta.xyz; // already linear RGB
    out.alpha = hi_mul;
    return out;
}

@fragment
fn bond_fs(in: BondOut) -> @location(0) vec4<f32> {
    // Organic hourglass waist with translucent outer cytoplasmic sheath & smooth collars.
    let ax = abs(in.uv.x);
    let flare = smoothstep(0.0, 0.95, ax);
    let sheath_pinch = 0.56 + 0.44 * flare * flare;
    let core_pinch = 0.42 + 0.58 * flare * flare;
    let sy = abs(in.uv.y) / sheath_pinch;
    if (sy > 1.0) {
        discard;
    }
    let cy = abs(in.uv.y) / core_pinch;

    let end_fade = smoothstep(1.0, 0.72, ax);
    let sheath = smoothstep(1.0, 0.10, sy) * (0.78 + 0.22 * flare) * end_fade;
    let body = smoothstep(1.0, 0.16, cy) * (0.86 + 0.14 * flare) * end_fade;
    let pell_d = (cy - 0.82) * 5.8;
    let pellicle = exp(-pell_d * pell_d) * end_fade * 0.36;
    let nerve = exp(-cy * cy * 18.0) * end_fade * 0.24;

    let white = vec3<f32>(0.94, 0.99, 1.00);
    let raw_alpha = clamp(sheath * 0.30 + body * 0.44 + pellicle * 0.28, 0.0, 0.86);
    let alpha = raw_alpha * min(in.alpha, 1.0);
    if (alpha < 0.004) {
        discard;
    }
    let boost = select(1.0, 1.18, in.alpha > 1.05);
    let col = (in.color * (0.20 * sheath + 0.36 * body + 0.40 * pellicle)
        + mix(in.color, white, 0.46) * (pellicle * 0.22 + nerve)) * boost;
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
    @location(4) extra: vec4<f32>,   // age_frac, org_seed, squash, damage/debris
    @location(5) dic_dir: vec2<f32>, // screen-consistent oblique DIC light vector in local UV space
    @location(6) traits: vec4<f32>,  // toxin, camouflage, toxin_resist, 0.0
    @location(7) ecology: vec4<f32>, // infection, mating_display, territory, symbiosis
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

    // Smooth organic cytokinesis emergence from 0.18x with subtle elastic swell as cell inflates.
    let b_ease = smoothstep(0.0, 0.85, birth);
    let b_swell = 0.055 * sin(birth * 3.14159265) * smoothstep(0.20, 0.85, birth);
    let birth_scale = clamp(mix(0.18, 1.0, b_ease) + b_swell, 0.12, 1.08);

    // Trim quad padding slightly to reduce overdraw while keeping tails/cones/newborn rings unclipped.
    var pad = 1.28;
    if (ctype > 1.5 && ctype < 2.5) {
        pad = 2.90; // beating sinusoidal flagellum whip-tail under elastic squash
    } else if (ctype > 2.5 && ctype < 3.5 && hi > 0.35) {
        pad = 3.85; // illuminated photoreceptor sight cone when inspected
    } else if (ctype > 3.5 && ctype < 4.5) {
        pad = 1.92; // protruding articulated jaw mandibles under elastic squash
    } else if (hi > 0.75 || inst.ancestor_flag > 0.5) {
        pad = 2.35; // rotating optical reticle or Gen-0 ancestor halo
    } else if (hi > 0.35) {
        pad = 1.64; // clade member halo
    } else if (birth < 0.98) {
        pad = 1.56; // newborn mitosis pellicle gleam (covers b_r + width across Core/Photo/Armor)
    } else if (inst.traits.x > 0.25 || inst.ecology.x > 0.20 || inst.ecology.y > 0.28 || inst.ecology.z > 0.25 || inst.ecology.w > 0.25) {
        pad = 1.54; // aposematic venom, spore biofilm, courtship glow, territory or symbiosis ring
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
    out.traits = inst.traits;
    out.ecology = inst.ecology;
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
    let toxin = clamp(in.traits.x, 0.0, 1.0);
    let camo_raw = clamp(in.traits.y, 0.0, 1.0);
    let resist = clamp(in.traits.z, 0.0, 1.0);
    // Aposematism vs crypsis: bright venom partially cancels visual stealth.
    let camo_vis = camo_raw * (1.0 - toxin * 0.55);
    let anat_weight = 1.0 - smoothstep(0.05, 0.85, abs(uniforms.color_mode)) * 0.72;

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
    // clades fade transparently & smoothly instead of snapping opaque muddy discs.
    let ff = smoothstep(0.0, 1.0, clamp(uniforms.focus_fade, 0.0, 1.0));
    let birth_alpha = smoothstep(0.0, 0.32, birth);
    let fade_a = select(1.0, mix(1.0, 0.18, ff), hi < -0.2) * birth_alpha;
    let hi_lum = select(1.0, mix(1.0, 1.20, ff), hi > 0.35);
    let lum = (0.72 + 0.38 * health) * hi_lum;

    // Gentle senescence cue across ALL organ types: slightly muted warm pigment & soft vigour loss.
    let base_luma = dot(in.color, vec3<f32>(0.2126, 0.7152, 0.0722));
    let aged_col = mix(in.color, vec3<f32>(base_luma * 0.95, base_luma * 0.91, base_luma * 0.78), old * 0.28);
    let col = aged_col;
    let white = vec3<f32>(0.96, 0.99, 1.00);
    let lum_aged = lum * (1.0 - old * 0.08);

    // Subtle oblique DIC phase-contrast relief across the curved cell dome.
    let dic = dot(p, in.dic_dir) * smoothstep(1.08, 0.12, r);
    let dic_mod = 1.0 + dic * 0.22;

    var rgb = vec3<f32>(0.0);
    var alpha = 0.0;

    if (ctype < 0.5) {
        // 0: CORE SOMA — translucent cytoplasm, drifting vacuoles/ER noise, soft membrane & pulsing nucleus
        let body = smoothstep(1.04, 0.85, r);
        let mem_w = mix(0.22, 0.29, old);
        let membrane = smoothstep(mem_w, 0.0, abs(r - 0.91));
        let fresnel = pow(clamp(r, 0.0, 1.0), 2.4) * body;
        let pulse = 0.86 + 0.14 * sin(uniforms.time * 3.4 + phase_drive * 6.28318 + seed * 4.1);
        let nuc_off = vec2<f32>(cos(seed * 6.28318), sin(seed * 6.28318)) * 0.08;
        let nuc_r = length(p - nuc_off);
        let nucleus = smoothstep(0.46 * pulse, 0.08, nuc_r);
        let nucleolus = smoothstep(0.17, 0.03, nuc_r);

        // Organic drifting endoplasmic reticulum noise + translucent vacuoles.
        let er = fbm2(p * 3.3 + vec2<f32>(seed * 11.3 + uniforms.time * 0.22, seed * 7.1 - uniforms.time * 0.17));
        let v1_ang = seed * 6.28318 + uniforms.time * 0.18;
        let v2_ang = seed * 11.9 - uniforms.time * 0.14 + 2.2;
        let v1_c = vec2<f32>(cos(v1_ang), sin(v1_ang)) * 0.46;
        let v2_c = vec2<f32>(cos(v2_ang), sin(v2_ang)) * 0.50;
        let vac1 = smoothstep(0.23, 0.08, length(p - v1_c));
        let vac2 = smoothstep(0.18, 0.06, length(p - v2_c));
        let vacuoles = clamp(vac1 + vac2 * 0.85, 0.0, 1.0);

        let inner = (col * (0.28 + 0.26 * er - 0.08 * vacuoles)
            + mix(col, white, 0.40) * vacuoles * 0.15
            + mix(col, white, 0.48) * nucleus * 0.56
            + white * nucleolus * 0.44) * dic_mod;
        let dic_rim = max(0.0, dot(p / max(r, 0.001), in.dic_dir)) * 0.30;
        let rim = mix(col, white, 0.36) * (membrane * (0.50 + dic_rim) + fresnel * 0.34);
        rgb = (inner * body + rim) * lum_aged;
        alpha = clamp(body * 0.87 + membrane * 0.28, 0.0, 0.96);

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
            let reticle = smoothstep(0.10, 0.0, abs(raw_r - mix(1.42, 1.88, ff))) * ticks;
            let glow_ring = smoothstep(0.26, 0.0, abs(raw_r - 1.48)) * 0.32;
            rgb += vec3<f32>(0.88, 0.97, 1.0) * (reticle * 1.25 + glow_ring) * ff;
            alpha = max(alpha, clamp((reticle * 0.95 + glow_ring) * ff, 0.0, 1.0));
        } else if (hi > 0.35) {
            let halo = smoothstep(0.24, 0.0, abs(raw_r - 1.32)) * 0.50 * ff;
            rgb += mix(col, white, 0.45) * halo;
            alpha = max(alpha, halo * 0.80);
        }
    } else if (ctype < 1.5) {
        // 1: CHLOROPLAST (Photo) — lush emerald translucent disc + subtle organic thylakoids
        let body = smoothstep(1.04, 0.84, r);
        let mem_w = mix(0.20, 0.26, old);
        let membrane = smoothstep(mem_w, 0.0, abs(r - 0.91));
        let ang = atan2(p.y, p.x) + seed * 6.28318;
        let lobe_count = floor(5.0 + fract(seed * 3.7) * 3.0);
        let petals = 0.5 + 0.5 * cos(ang * lobe_count);
        let thylakoid = smoothstep(0.19, 0.0, abs(r - 0.50 - 0.08 * petals));
        let core_spot = smoothstep(0.34, 0.05, r) * body;
        let stroma = fbm2(p * 4.1 + vec2<f32>(seed * 6.3, -seed * 4.7));
        let emerald = srgb_to_linear(vec3<f32>(0.22, 1.00, 0.62));

        rgb = (col * (0.34 + 0.18 * stroma + 0.20 * core_spot) * body * dic_mod
            + mix(col, emerald, 0.46) * (thylakoid * 0.46 * body + membrane * (0.44 + 0.18 * dic_mod))
            + white * core_spot * 0.22) * lum_aged;
        alpha = clamp(body * 0.86 + membrane * 0.26, 0.0, 0.95);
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
        rgb = (col * 0.42 * bulb * dic_mod
            + mix(col, white, 0.38) * bulb_rim * 0.62
            + mix(aqua, white, 0.38) * whip * 1.10
            + aqua * fin_glow) * lum_aged;
        alpha = clamp(max(bulb * 0.84 + bulb_rim * 0.22, whip * 0.92 + fin_glow * 0.58), 0.0, 0.96);
    } else if (ctype < 3.5) {
        // 3: EYE (Photoreceptor) — dark inner socket ring + golden iris + deep soulful pupil + cornea glint
        let body = smoothstep(1.02, 0.84, r);
        let rim = smoothstep(0.18, 0.0, abs(r - 0.90));
        let iris_scale = 0.92 + fract(seed * 7.3) * 0.16;
        let pupil_d = length(p - vec2<f32>(0.34, 0.0));
        let socket = smoothstep(0.76 * iris_scale, 0.44 * iris_scale, pupil_d) * body;
        let iris = smoothstep(0.60 * iris_scale, 0.38 * iris_scale, pupil_d) * body;
        let pupil = smoothstep(0.32 * iris_scale, 0.17 * iris_scale, pupil_d) * body;
        let socket_ring = smoothstep(0.13 * iris_scale, 0.0, abs(pupil_d - 0.58 * iris_scale)) * body;
        let glint = smoothstep(0.15, 0.025, length(p - vec2<f32>(0.45, 0.15))) * body;

        let gold = mix(col, srgb_to_linear(vec3<f32>(1.00, 0.86, 0.32)), 0.52);
        var cell_rgb = (col * 0.36 * body * dic_mod + gold * (iris * 0.90 + rim * 0.68))
            * (1.0 - socket * 0.30 - socket_ring * 0.42);
        cell_rgb = cell_rgb * (1.0 - pupil * 0.94) + white * glint * 1.28;
        var cell_a = clamp(body * 0.92 + rim * 0.24, 0.0, 0.98);

        if (hi > 0.35 && raw_p.x > 0.35) {
            let cone_t = clamp((raw_p.x - 0.35) / 3.35, 0.0, 1.0);
            let cone_half = 0.22 + cone_t * 1.42;
            let cone_mask = smoothstep(cone_half, cone_half * 0.35, abs(raw_p.y)) * (1.0 - cone_t);
            let beam = cone_mask * (0.20 + 0.18 * neural);
            cell_rgb += srgb_to_linear(vec3<f32>(1.0, 0.90, 0.45)) * beam;
            cell_a = max(cell_a, beam * 0.72);
        }

        rgb = cell_rgb * lum_aged;
        alpha = cell_a;
    } else if (ctype < 4.5) {
        // 4: JAW (Predatory Mandible) — solid dark chitin pincers with bevelled cutting edges
        let base_bulb = smoothstep(0.92, 0.72, r);
        let base_rim = smoothstep(0.18, 0.0, abs(r - 0.80));
        let hinge_ao = smoothstep(0.55, 0.16, length(p - vec2<f32>(0.42, 0.0))) * base_bulb;

        let bite_clamp = clamp(phase_drive, 0.0, 1.0);
        let idle_snap = 0.06 * sin(uniforms.time * 6.5 + neural * 4.0 + seed * 6.28318);
        let clamp_close = bite_clamp * 0.42;
        let px = p.x - 0.28;
        let py = abs(p.y);
        let t_jaw = clamp(px / 1.40, 0.0, 1.0);
        let arch = max(0.06, (0.58 - idle_snap - clamp_close) * sin(t_jaw * 2.55) + 0.08 * (1.0 - t_jaw));
        let fang_w = mix(0.30, 0.055, t_jaw);
        let in_fang = step(0.0, px) * step(px, 1.44);
        let d_fang = abs(py - arch);
        let fang_body = smoothstep(fang_w, fang_w * 0.62, d_fang) * in_fang;
        let fang_core = smoothstep(fang_w * 0.72, fang_w * 0.15, d_fang) * in_fang;
        // Sharp bright inner cutting edge (facing centerline py < arch) & outer rim glint.
        let inner_blade = smoothstep(fang_w * 0.34, 0.0, abs((arch - py) - fang_w * 0.56)) * in_fang;
        let outer_ridge = smoothstep(fang_w * 0.30, 0.0, abs((py - arch) - fang_w * 0.56)) * in_fang;

        let crimson = mix(col, srgb_to_linear(vec3<f32>(0.96, 0.26, 0.30)), 0.56);
        let dark_chitin = mix(crimson, srgb_to_linear(vec3<f32>(0.09, 0.022, 0.042)), 0.74);
        let tip_hot = mix(crimson, srgb_to_linear(vec3<f32>(1.00, 0.90, 0.74)), t_jaw * 0.72 + bite_clamp * 0.34);
        let mandible_rgb = mix(crimson * 0.72, dark_chitin, fang_core * 0.85) * fang_body
            + tip_hot * (inner_blade * (1.15 + bite_clamp * 0.45) + outer_ridge * 0.42);
        let base_rgb = crimson * (0.44 + bite_clamp * 0.30) * base_bulb * dic_mod * (1.0 - hinge_ao * 0.48)
            + mix(crimson, white, 0.32) * base_rim * 0.64;

        rgb = (base_rgb + mandible_rgb * (0.85 + 0.30 * bite_clamp)) * lum_aged;
        alpha = clamp(max(base_bulb * 0.88 + base_rim * 0.20, fang_body * 0.98 + inner_blade * 0.35), 0.0, 0.98);
    } else {
        // 5: ARMOR (Chitin Carapace) — cool slate-silver / teal iridescent hexagonal plate (toned-down inner ring)
        let q = abs(p);
        let hex_d = max(q.x * 0.866025 + q.y * 0.5, q.y) * 1.04;
        let plate = smoothstep(1.02, 0.86, hex_d);
        let bevel = smoothstep(0.18, 0.0, abs(hex_d - 0.86));
        let inner_hex = smoothstep(0.12, 0.0, abs(hex_d - 0.48));
        let irid = 0.5 + 0.5 * sin(p.x * 5.0 - p.y * 4.0 + uniforms.time * 1.2 + seed * 6.28318);
        let slate_teal = mix(
            srgb_to_linear(vec3<f32>(0.30, 0.54, 0.60)),
            srgb_to_linear(vec3<f32>(0.64, 0.86, 0.86)),
            irid,
        );
        let shell_col = mix(col, slate_teal, 0.54);

        rgb = (shell_col * (0.42 + 0.22 * irid) * plate * dic_mod
            + mix(shell_col, white, 0.50) * (bevel * 0.66 + inner_hex * 0.22)) * lum_aged;
        alpha = clamp(plate * 0.92 + bevel * 0.22, 0.0, 0.98);
    }

    // Subtle senescence cues across ALL organ types: aged rim thickening + gentle lipofuscin speckling.
    if (old > 0.01) {
        let gran_n = fbm2(p * 8.2 + vec2<f32>(seed * 19.7, seed * 13.1));
        let granules = old * smoothstep(0.66, 0.86, gran_n) * smoothstep(1.0, 0.20, r);
        let aged_rim = old * smoothstep(0.70, 0.94, r) * smoothstep(1.10, 0.96, r);
        let lipofuscin = srgb_to_linear(vec3<f32>(0.84, 0.72, 0.52));
        rgb += lipofuscin * (granules * 0.16 + aged_rim * 0.12) * lum_aged;
        alpha = max(alpha, aged_rim * 0.18);
    }

    // Newborn soft pellicle sheen across non-Core organs too.
    if (birth < 0.98 && ctype >= 0.5) {
        let b_r = 1.0 + (1.0 - birth) * 0.26;
        let b_ring = smoothstep(0.14, 0.0, abs(raw_r - b_r)) * (1.0 - birth) * 0.72;
        rgb += mix(col, white, 0.58) * b_ring;
        alpha = max(alpha, b_ring * 0.65);
    }

    // Coevolutionary physiology cues:
    // - Venom resistance: subtle warm amber detox lattice inside Core & Jaw cells.
    if (resist > 0.20 && (ctype < 0.5 || (ctype > 3.5 && ctype < 4.5))) {
        let r_ang = atan2(p.y, p.x);
        let detox = smoothstep(0.20, 0.85, resist) * anat_weight;
        let lattice = smoothstep(0.09, 0.0, abs(r - 0.64))
            * (0.45 + 0.55 * sin(r_ang * 6.0 - uniforms.time * 1.4 + seed * 8.0));
        let amber = srgb_to_linear(vec3<f32>(1.00, 0.72, 0.22));
        rgb += amber * lattice * detox * 0.42 * lum_aged;
        alpha = max(alpha, lattice * detox * 0.24);
    }
    // - Aposematic toxin: acid-chartreuse / electric-magenta warning ring & glowing venom vesicles.
    if (toxin > 0.16 && !is_debris) {
        let t_str = smoothstep(0.16, 0.92, toxin) * anat_weight;
        let t_ang = atan2(p.y, p.x);
        let t_pulse = 0.78 + 0.22 * sin(uniforms.time * 3.8 + seed * 12.6);
        let tox_hue = 0.5 + 0.5 * sin(t_ang * 4.0 + seed * 10.0 - uniforms.time * 1.6);
        let tox_col = mix(
            srgb_to_linear(vec3<f32>(0.68, 1.00, 0.16)),
            srgb_to_linear(vec3<f32>(0.96, 0.24, 0.88)),
            tox_hue,
        );
        let warn_ring = smoothstep(0.12, 0.0, abs(r - 0.98)) * t_str * t_pulse;
        let lobe = max(0.0, sin(t_ang * 8.0 + seed * 15.0));
        let vesicle = pow(lobe, 5.0)
            * smoothstep(0.22, 0.0, abs(r - (1.03 + 0.12 * t_str)))
            * t_str * (0.65 + 0.35 * t_pulse);
        rgb += tox_col * (warn_ring * 0.58 + vesicle * 0.92) * lum_aged;
        alpha = max(alpha, clamp((warn_ring * 0.46 + vesicle * 0.72), 0.0, 0.96));
    }
    // - Cryptic camouflage: cool countershaded chromatophore mottling & ghost translucency.
    if (camo_vis > 0.12 && !is_debris) {
        let c_str = smoothstep(0.12, 0.95, camo_vis) * anat_weight;
        let mottle = fbm2(p * 4.8 + vec2<f32>(seed * 13.7, -seed * 9.3));
        let dark_slate = srgb_to_linear(vec3<f32>(0.10, 0.22, 0.28));
        let luma_c = dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
        let muted = mix(vec3<f32>(luma_c * 0.85, luma_c * 0.96, luma_c * 1.02), dark_slate * 0.45, mottle * 0.65);
        rgb = mix(rgb, muted, c_str * 0.68);
        let ghost_rim = smoothstep(0.10, 0.0, abs(r - 0.90)) * c_str * 0.16;
        rgb += srgb_to_linear(vec3<f32>(0.42, 0.74, 0.82)) * ghost_rim;
        let stealth_alpha = mix(1.0, 0.34, c_str * (0.65 + 0.35 * (1.0 - step(0.75, hi))));
        alpha *= stealth_alpha;
        rgb *= mix(1.0, 0.56, c_str * (0.70 + 0.30 * (1.0 - step(0.75, hi))));
    }

    let infection = clamp(in.ecology.x, 0.0, 1.0);
    let mating = clamp(in.ecology.y, 0.0, 1.0);
    let territory = clamp(in.ecology.z, 0.0, 1.0);
    let symbiosis = clamp(in.ecology.w, 0.0, 1.0);

    // Ecological state overlays:
    // - Infection / parasitism: mottled olive-violet biofilm pustules & mild turbidity.
    if (infection > 0.06 && !is_debris) {
        let inf_n = fbm2(p * 5.2 + vec2<f32>(seed * 7.1 + uniforms.time * 0.4, -seed * 4.3));
        let pustule = smoothstep(0.56, 0.84, inf_n) * smoothstep(1.06, 0.28, r) * infection;
        let inf_col = mix(
            srgb_to_linear(vec3<f32>(0.54, 0.72, 0.16)),
            srgb_to_linear(vec3<f32>(0.62, 0.28, 0.72)),
            sin(uniforms.time * 2.2 + seed * 9.0) * 0.5 + 0.5,
        );
        rgb = mix(rgb, rgb * 0.78 + inf_col * 0.45, infection * 0.40) + inf_col * pustule * 0.58 * lum_aged;
        alpha = max(alpha, pustule * 0.52);
    }
    // - Bioluminescent courtship display: subtle pearl-rose bioluminescent aura on Core soma.
    if (mating > 0.14 && ctype < 0.5 && !is_debris) {
        let m_pulse = 0.70 + 0.30 * sin(uniforms.time * 4.2 + seed * 10.7);
        let m_ring = smoothstep(0.18, 0.0, abs(r - (1.09 + 0.06 * m_pulse))) * mating * m_pulse * anat_weight;
        let pearl = srgb_to_linear(vec3<f32>(1.00, 0.68, 0.84));
        rgb += pearl * m_ring * 0.34 * lum_aged;
        alpha = max(alpha, m_ring * 0.28);
    }
    // - Territorial threat standoff flare: delicate amber corona arc on Core soma.
    if (territory > 0.12 && ctype < 0.5 && !is_debris) {
        let t_ang = atan2(raw_p.y, raw_p.x);
        let t_arc = 0.5 + 0.5 * cos(t_ang * 2.0 - uniforms.time * 1.6 + seed * 4.0);
        let t_ring = smoothstep(0.085, 0.0, abs(r - 1.20)) * territory * (0.40 + 0.60 * t_arc) * anat_weight;
        let terr_col = srgb_to_linear(vec3<f32>(1.00, 0.62, 0.24));
        rgb += terr_col * t_ring * 0.42 * lum_aged;
        alpha = max(alpha, t_ring * 0.32);
    }
    // - Active mutualistic symbiosis: soft golden-teal shimmer rim on Core soma.
    if (symbiosis > 0.12 && ctype < 0.5 && !is_debris) {
        let s_pulse = 0.78 + 0.22 * sin(uniforms.time * 2.6 + seed * 7.5);
        let s_ring = smoothstep(0.17, 0.0, abs(r - 1.08)) * symbiosis * s_pulse * anat_weight;
        let sym_col = srgb_to_linear(vec3<f32>(0.36, 0.96, 0.86));
        rgb += sym_col * s_ring * 0.32 * lum_aged;
        alpha = max(alpha, s_ring * 0.24);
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
        // Progressively rip open a jagged chunk from the severed cell, then dissolve smoothly into the water.
        let tear_prog = smoothstep(1.0, 0.76, debris_fade);
        let tear_n = fbm2(p * 2.9 + vec2<f32>(seed * 14.3, -seed * 6.9));
        let tear_cut = p.x * 0.55 + (tear_n - 0.5) * 0.92;
        let dissolve_shift = (1.0 - debris_fade) * 0.95;
        let cut_mask = smoothstep(0.18 - dissolve_shift, 0.42 - dissolve_shift, -tear_cut);
        let keep_mask = mix(1.0, cut_mask, tear_prog);
        let rip_edge = smoothstep(0.11, 0.0, abs(-tear_cut - (0.30 - dissolve_shift))) * smoothstep(1.05, 0.15, r) * tear_prog;
        let hot_lip = mix(col, srgb_to_linear(vec3<f32>(1.00, 0.92, 0.78)), 0.58);
        let d_fade = smoothstep(0.0, 0.65, debris_fade);
        let d_a = (alpha * keep_mask + rip_edge * 0.85) * d_fade;
        rgb = (rgb * keep_mask * (0.72 + 0.28 * d_fade) + hot_lip * rip_edge * 1.15) * d_fade;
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

    let is_strand = (kind > 3.5 && kind < 4.5)
        || (kind > 5.5 && kind < 6.5)
        || (kind > 9.5 && kind < 10.5)
        || (kind > 11.5 && kind < 12.5);
    if (is_strand) {
        let p0 = inst.pos_aux.xy;
        let p1 = inst.pos_aux.zw;
        let mid = (p0 + p1) * 0.5;
        let d = p1 - p0;
        let len = max(length(d), 4.0);
        let dir = d / len;
        let perp = vec2<f32>(-dir.y, dir.x);
        let c_scale = max(uniforms.creature_scale, 0.25);
        let is_wide_strand = (kind > 5.5 && kind < 6.5) || (kind > 9.5 && kind < 10.5) || (kind > 11.5 && kind < 12.5);
        let half_w = select(5.5 * (1.0 - life * 0.45), 7.2 * (1.0 - life * 0.24), is_wide_strand) * c_scale;
        let wp = mid + dir * (q.x * (len * 0.58 + 3.0 * c_scale)) + perp * (q.y * half_w);
        out.pos = vec4<f32>(world_to_screen(wp, ascale), 0.0, 1.0);
        out.seed = fract(p0.x * 0.037 + p0.y * 0.071 + p1.x * 0.019);
    } else {
        let sc = world_to_screen(inst.pos_aux.xy, ascale);
        let safe_life = max(life, 1e-5);
        let expand = select(
            0.16 + 0.84 * pow(safe_life, 0.55),
            0.22 + 0.78 * pow(safe_life, 0.45),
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

    // Hoist quad-uniform values out of the fragment shader with organic fade-in attack
    // so bursts bloom naturally instead of strobing at full brightness on frame 0.
    let atk_len = select(0.10, 0.16, kind > 0.5 && kind < 3.5);
    let attack = smoothstep(0.0, atk_len, life);
    out.uv = q;
    out.life = life;
    out.kind = kind;
    out.fade = attack * (1.0 - life) * (1.0 - life);
    out.life_pow = pow(max(life, 1e-5), 0.60);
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

    // 10 = Bioluminescent courtship filament (pearl-rose spiraling beads)
    if (kind > 9.5 && kind < 10.5) {
        let u = in.uv.x * 0.5 + 0.5;
        let env_x = smoothstep(0.0, 0.14, u) * smoothstep(1.0, 0.86, u);
        let wave = sin(u * 9.42478 + life * 8.0 + seed * 6.28) * 0.28 * sin(u * 3.14159265);
        let d1 = abs(in.uv.y - wave);
        let d2 = abs(in.uv.y + wave);
        let strand = (exp(-d1 * d1 * 18.0) + exp(-d2 * d2 * 18.0)) * env_x * 0.45;
        let pearl = srgb_to_linear(vec3<f32>(1.00, 0.72, 0.88));
        let gold = srgb_to_linear(vec3<f32>(1.00, 0.92, 0.74));
        let col = mix(pearl, gold, 0.35 + 0.35 * sin(u * 6.28 - life * 5.0));
        let a = clamp(strand * fade * 1.15, 0.0, 0.82);
        if (a < 0.004) {
            discard;
        }
        return vec4<f32>(col * a * 1.18, a);
    }

    // 12 = Mutualistic golden-teal symbiosis bridge (bidirectional energy pearls)
    if (kind > 11.5 && kind < 12.5) {
        let u = in.uv.x * 0.5 + 0.5;
        let env_x = smoothstep(0.0, 0.12, u) * smoothstep(1.0, 0.88, u);
        let thread = exp(-in.uv.y * in.uv.y * 16.0) * env_x * 0.36;
        var beads = 0.0;
        for (var k = 0; k < 4; k++) {
            let kf = f32(k);
            let dir_u = select(fract(kf * 0.25 + life * 1.2 + seed), 1.0 - fract(kf * 0.25 + life * 1.2 + seed), (k & 1) == 1);
            let bd = length(vec2<f32>((u - dir_u) * 3.8, in.uv.y));
            beads += smoothstep(0.24, 0.04, bd) * env_x;
        }
        let teal = srgb_to_linear(vec3<f32>(0.32, 0.96, 0.84));
        let warm = srgb_to_linear(vec3<f32>(1.00, 0.88, 0.50));
        let col = mix(teal, warm, smoothstep(0.2, 0.9, beads));
        let a = clamp((thread + beads * 0.65) * fade, 0.0, 0.86);
        if (a < 0.004) {
            discard;
        }
        return vec4<f32>(col * a * 1.12, a);
    }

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

    // 11 = Territorial threat standoff directional ripple (soft feathered arc)
    if (kind > 10.5 && kind < 11.5) {
        let ang = atan2(p.y, p.x);
        let warp = (fbm2(vec2<f32>(cos(ang), sin(ang)) * 3.0 + vec2<f32>(seed * 0.5, life * 1.2)) - 0.5) * 0.05;
        let arc_mask = smoothstep(-0.15, 0.55, p.x / max(r, 0.001));
        let ring = exp(-pow((r - (0.36 + 0.50 * in.life_pow + warp)) * 18.0, 2.0)) * arc_mask;
        let terr_col = mix(base_col, srgb_to_linear(vec3<f32>(1.00, 0.64, 0.22)), 0.56);
        let a = ring * fade * 0.48;
        if (a < 0.004) {
            discard;
        }
        return vec4<f32>(terr_col * a * 1.05, clamp(a, 0.0, 0.65));
    }

    // 9 = Parasitic spore / contagion puff (pale olive-violet micro-spores)
    if (kind > 8.5 && kind < 9.5) {
        let olive = srgb_to_linear(vec3<f32>(0.58, 0.76, 0.20));
        let plum = srgb_to_linear(vec3<f32>(0.68, 0.30, 0.78));
        let n = fbm2(p * 4.2 + vec2<f32>(seed * 1.4 + life * 1.1, -seed * 0.8 + life * 0.9));
        let mist = exp(-r * r * 3.8) * n * fade * 0.46;
        var spores = 0.0;
        for (var i = 0; i < 7; i++) {
            let fi = f32(i);
            let h1 = hash21(vec2<f32>(fi * 3.7 + seed, 13.1));
            let s_ang = fi * 0.8976 + (h1 - 0.5) * 0.5;
            let s_dist = 0.14 + (0.32 + 0.50 * h1) * in.life_pow;
            let d = length(p - vec2<f32>(cos(s_ang), sin(s_ang)) * s_dist);
            spores += smoothstep(0.085, 0.015, d);
        }
        let col = mix(olive, plum, smoothstep(0.32, 0.74, n + r * 0.20));
        let a = clamp((mist + spores * 0.62) * fade, 0.0, 0.82);
        if (a < 0.004) {
            discard;
        }
        return vec4<f32>(col * a * 1.05, a);
    }

    // 8 = Aposematic venom discharge: curling acid-chartreuse & electric-violet sting plume
    if (kind > 7.5) {
        let acid = srgb_to_linear(vec3<f32>(0.68, 1.00, 0.18));
        let violet = srgb_to_linear(vec3<f32>(0.92, 0.22, 0.86));
        let n = fbm2(p * 3.8 + vec2<f32>(seed * 1.9 + life * 1.8, -seed * 1.1 + life * 1.3));
        let haze = exp(-r * r * 3.4) * (0.35 + 0.65 * n) * fade * 0.64;
        let ring = smoothstep(0.15, 0.0, abs(r - (0.24 + 0.62 * in.life_pow))) * (0.45 + 0.55 * n) * fade;
        var stings = 0.0;
        for (var i = 0; i < 6; i++) {
            let fi = f32(i);
            let h1 = hash21(vec2<f32>(fi * 4.13 + seed, 17.3));
            let s_ang = fi * 1.0472 + (h1 - 0.5) * 0.55;
            let s_dist = 0.18 + (0.36 + 0.44 * h1) * in.life_pow;
            let d = length(p - vec2<f32>(cos(s_ang), sin(s_ang)) * s_dist);
            stings += smoothstep(0.10, 0.015, d);
        }
        let swirl = mix(acid, violet, smoothstep(0.35, 0.72, n + r * 0.25));
        let rgb = (swirl * (haze + ring * 0.82) + acid * stings * 0.95 * fade);
        let a = clamp(haze + ring * 0.70 + stings * 0.78 * fade, 0.0, 0.94);
        if (a < 0.004) {
            discard;
        }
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

    // 3 = Speciation / structural breakthrough: thin crisp iridescent refractive ripple (no muddy cloud)
    if (kind > 2.5) {
        let ang = atan2(p.y, p.x);
        let dir = vec2<f32>(cos(ang), sin(ang));
        let warp = fbm2(dir * 2.2 + vec2<f32>(seed * 0.65, life * 1.1)) - 0.5;
        let ring_r = 0.22 + 0.66 * in.life_pow + warp * 0.12;
        let outer_d = (r - ring_r) * 16.5;
        let inner_d = (r - ring_r * 0.78) * 19.0;
        let outer_ripple = exp(-outer_d * outer_d) * (0.78 + 0.22 * warp);
        let inner_ripple = exp(-inner_d * inner_d) * 0.36;
        // Thin-film interference sheen cycling gently along angle and radius.
        let irid_srgb = 0.55 + 0.45 * cos(6.2831853 * (ang * 0.15915494 + r * 0.75 - life * 0.55
            + vec3<f32>(0.0, 0.33, 0.67)));
        let irid_col = srgb_to_linear(clamp(irid_srgb, vec3<f32>(0.0), vec3<f32>(1.0)));
        let col = mix(base_col, irid_col, 0.52);
        let a = (outer_ripple * 0.88 + inner_ripple) * fade;
        if (a < 0.004) {
            discard;
        }
        return vec4<f32>(col * a * 1.18, clamp(a, 0.0, 0.92));
    }

    // 1 = Nutrient dispersal plume | 2 = Ecological selection wave (delicate warped water pressure front)
    if (kind > 1.5) {
        let ang = atan2(p.y, p.x);
        let dir = vec2<f32>(cos(ang), sin(ang));
        let warp = (fbm2(dir * 3.1 + vec2<f32>(seed * 0.7, life * 1.4)) - 0.5) * 0.09;
        let crest_r = 0.24 + 0.64 * in.life_pow + warp;
        let outer_d = (r - crest_r) * 28.0;
        let wake_d = (r - (crest_r - 0.055)) * 12.0;
        let crest = exp(-outer_d * outer_d) * (0.72 + 0.28 * fbm2(dir * 6.0 - vec2<f32>(life * 2.1, seed)));
        let trail = exp(-wake_d * wake_d) * step(r, crest_r) * 0.22;
        let wave_a = (crest * 0.58 + trail) * fade;
        if (wave_a < 0.003) {
            discard;
        }
        let col = mix(base_col, srgb_to_linear(vec3<f32>(1.0, 0.94, 0.86)), crest * 0.34);
        return vec4<f32>(col * wave_a, clamp(wave_a, 0.0, 0.78));
    }

    let n = fbm2(p * 4.2 + vec2<f32>(life * 1.5 + seed * 0.3, -life * 1.2));
    let plume = exp(-r * r * 3.4) * (0.4 + 0.6 * n) * fade * 0.68;
    let col = srgb_to_linear(vec3<f32>(0.24, 0.94, 0.68));
    return vec4<f32>(col * plume, clamp(plume, 0.0, 0.85));
}
