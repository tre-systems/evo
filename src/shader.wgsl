// Evo — living-microscope scene shaders.
//
// Draw order:
//   1. Side-lit water: depth gradient, god rays, caustics, parallax ridges and kelp, vents
//   2. Marine snow, reef rocks with glowing polyps, drifting food
//   3. Half-res swimming wakes
//   4. Bodies: each organism is ONE translucent membrane, a smooth-min distance field
//      over its cells, so a creature always reads as a single animal
//   5. Nerve cords and organs inside the body, then the wet sheen on top
//   6. Transient events (bites, lysis, courtship, speciation ripples)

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
    px_world: f32,        // byte 124 (world units per screen pixel, for crisp antialiasing)
    night: f32,           // byte 128 (0 = noon, 1 = midnight)
};

@group(0) @binding(0)
var<uniform> uniforms: SimulationUniforms;

// One organism cell, viewed through the same bytes as the 28-float `CellInput` vertex ABI.
struct CellData {
    pos: vec4<f32>,     // prev_pos, curr_pos
    geo: vec4<f32>,     // radius, linear rgb
    organ: vec4<f32>,   // cell_type, world_angle, health, neural_activity
    life: vec4<f32>,    // phase_drive, birth_progress, highlight, ancestor_flag
    extra: vec4<f32>,   // age_frac, org_seed, squash, damage/debris
    traits: vec4<f32>,  // toxin, camouflage, toxin_resist, voice_glow
    ecology: vec4<f32>, // infection, mating_display, territory, symbiosis
};

@group(1) @binding(0)
var<storage, read> body_cells: array<CellData>;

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

// Iterated wave-interference caustics: thin, crisp light filaments that never tile visibly.
fn caustics(uv: vec2<f32>, t: f32) -> f32 {
    let p = uv * 6.2831853 - 250.0;
    var i = p;
    var c = 1.0;
    for (var n = 0; n < 4; n++) {
        let tt = t * (1.0 - 3.5 / f32(n + 1));
        i = p + vec2<f32>(cos(tt - i.x) + sin(tt + i.y), sin(tt - i.y) + cos(tt + i.x));
        c += 1.0 / max(length(vec2<f32>(
            p.x * 0.005 / (sin(i.x + tt) + 1.0e-4),
            p.y * 0.005 / (cos(i.y + tt) + 1.0e-4),
        )), 1.0e-4);
    }
    c = 1.17 - pow(c / 4.0, 1.4);
    return clamp(pow(abs(c), 8.0), 0.0, 1.0);
}

// Night is drawn far gentler than it is: the real light falls to a fifth, but the tank must stay
// readable. Water and rock cool toward indigo while creatures keep their own glow.
fn night_tint() -> vec3<f32> {
    return mix(vec3<f32>(1.0), vec3<f32>(0.34, 0.42, 0.74), smoothstep(0.0, 1.0, uniforms.night));
}

// Ambient light reaching a world point: 1 = sunlit shallows, 0 = lightless deep.
fn habitat_light(wx: f32, wy: f32) -> f32 {
    let dim = (1.0 - uniforms.shock_dim * 0.78) * (1.0 - uniforms.night * 0.12);
    let depth = clamp((wy + 1.0) * 0.5, 0.0, 1.0);
    if (uniforms.habitat_mode < 0.5) {
        return pow(1.0 - depth * 0.94, 1.7) * dim;
    }
    if (uniforms.habitat_mode < 1.5) {
        return smoothstep(0.55, -0.95, wx + wy * 0.18) * dim;
    }
    if (uniforms.habitat_mode < 2.5) {
        let pool = 0.5 + 0.5 * cos(wx * 2.0 + uniforms.time * 0.048) * cos(wy * 2.0 - uniforms.time * 0.038);
        return (0.26 + 0.50 * pool) * (1.0 - depth * 0.35) * dim;
    }
    return pow(1.0 - depth * 0.78, 1.35) * dim;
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

struct WaterPalette {
    deep: vec3<f32>,
    mid: vec3<f32>,
    lit: vec3<f32>,
    ray: vec3<f32>,
    ridge: vec3<f32>,
}

fn water_palette() -> WaterPalette {
    if (uniforms.habitat_mode < 0.5) { // Tidal Pool: emerald shallows over an indigo floor
        return WaterPalette(
            vec3<f32>(0.0016, 0.0040, 0.0165), vec3<f32>(0.0030, 0.0300, 0.0560),
            vec3<f32>(0.0140, 0.1180, 0.1360), vec3<f32>(0.090, 0.330, 0.300), vec3<f32>(0.0010, 0.0060, 0.0140));
    }
    if (uniforms.habitat_mode < 1.5) { // Abyssal Gradient: sunlit west, violet-black east
        return WaterPalette(
            vec3<f32>(0.0022, 0.0022, 0.0150), vec3<f32>(0.0040, 0.0170, 0.0600),
            vec3<f32>(0.0100, 0.0900, 0.1300), vec3<f32>(0.080, 0.280, 0.330), vec3<f32>(0.0012, 0.0024, 0.0110));
    }
    if (uniforms.habitat_mode < 2.5) { // Open Pelagic: clear blue water without a floor
        return WaterPalette(
            vec3<f32>(0.0014, 0.0065, 0.0280), vec3<f32>(0.0040, 0.0330, 0.0880),
            vec3<f32>(0.0200, 0.1350, 0.2300), vec3<f32>(0.090, 0.260, 0.360), vec3<f32>(0.0));
    }
    return WaterPalette( // Primordial Soup: warm amber broth
        vec3<f32>(0.0100, 0.0035, 0.0085), vec3<f32>(0.0360, 0.0170, 0.0165),
        vec3<f32>(0.1350, 0.0780, 0.0260), vec3<f32>(0.360, 0.220, 0.070), vec3<f32>(0.0060, 0.0040, 0.0040));
}

fn water_color(pal: WaterPalette, light: f32) -> vec3<f32> {
    return mix(mix(pal.deep, pal.mid, smoothstep(0.0, 0.42, light)), pal.lit, smoothstep(0.30, 1.0, light));
}

// Distant seabed ridge with swaying kelp. Returns coverage of one parallax layer.
fn ridge_layer(ndc: vec2<f32>, ascale: vec2<f32>, par: f32, base_y: f32, seed: f32, t: f32) -> f32 {
    let zoom = pow(uniforms.camera_zoom, par) * pow(1.25, 1.0 - par);
    let x = ndc.x / (zoom * ascale.x) - uniforms.camera_x * par;
    let y = -(ndc.y / (zoom * ascale.y) - uniforms.camera_y * par);
    let hill = vnoise(vec2<f32>(x * 1.7 + seed, seed)) * 0.30 + vnoise(vec2<f32>(x * 6.3 - seed, seed * 2.0)) * 0.055;
    let top = base_y - hill;
    let soft = 0.010 + (1.0 - par) * 0.030;
    var cover = smoothstep(-soft, soft, y - top);
    if (uniforms.habitat_mode > 0.5 && uniforms.habitat_mode < 1.5) {
        return cover;
    }
    let cells = 11.0;
    let id = floor(x * cells);
    let h1 = hash21(vec2<f32>(id + 3.1, seed));
    let h2 = hash21(vec2<f32>(id + 9.7, seed * 1.7));
    if (h1 > 0.36) {
        let reach = 0.10 + 0.30 * h2;
        let rise = clamp((top + 0.03 - y) / reach, 0.0, 1.0);
        let sway = sin(rise * 3.4 - t * (0.35 + h1 * 0.25) + h2 * 6.28) * 0.030 * rise;
        let cx = (id + 0.5 + (h2 - 0.5) * 0.3) / cells;
        let leaf = 0.55 + 0.45 * sin(rise * reach * 95.0 + h1 * 6.0);
        let width = (0.0030 + 0.0095 * leaf) * (1.0 - rise * 0.85);
        let in_reach = step(y, top + 0.03) * step(top + 0.03 - reach, y);
        cover = max(cover, smoothstep(width + soft * 0.45, width * 0.4, abs(x - cx - sway)) * in_reach);
    }
    return cover;
}

@fragment
fn backdrop_fs(in: BackdropOut) -> @location(0) vec4<f32> {
    let ascale = aspect_scale();
    let w = in.ndc / (uniforms.camera_zoom * ascale) - vec2<f32>(uniforms.camera_x, uniforms.camera_y);
    let wx = w.x;
    let wy = -w.y; // -1 = sunlit surface, +1 = benthic floor
    let t = uniforms.time;
    let pal = water_palette();

    // Slow large-scale turbidity keeps the gradient from ever looking computed.
    let drift = fbm2(vec2<f32>(wx * 1.3 + t * 0.018, wy * 1.6 - t * 0.012)) - 0.5;
    let light = clamp(habitat_light(wx, wy) + drift * 0.16 * habitat_light(wx, wy), 0.0, 1.0);
    var col = water_color(pal, light);

    // God rays fan out from one sun, so every shaft agrees on where the surface is.
    let west = step(0.5, uniforms.habitat_mode) * step(uniforms.habitat_mode, 1.5);
    let sun = mix(vec2<f32>(-0.55, -2.5), vec2<f32>(-2.6, -1.5), west);
    let to_sun = vec2<f32>(wx, wy) - sun;
    let ang = atan2(to_sun.x, to_sun.y);
    let shaft = vnoise(vec2<f32>(ang * 15.0 + t * 0.050, t * 0.045))
        * vnoise(vec2<f32>(ang * 37.0 - t * 0.085, 7.0 + t * 0.06));
    let rays = smoothstep(0.16, 0.66, shaft) * pow(light, 1.25);
    col += pal.ray * rays * 0.34;

    // Fine caustic lace, only where sunlight reaches.
    let warp = vec2<f32>(drift, -drift) * 0.10;
    let lace = caustics((vec2<f32>(wx, wy * 1.35) + warp) * 1.05, t * 0.34 + 21.0);
    col += pal.ray * lace * smoothstep(0.24, 0.95, light) * 0.22;

    // Parallax seabed: far ridges fade into the water, near ridges fall to silhouette.
    if (uniforms.habitat_mode < 1.5 || uniforms.habitat_mode > 2.5) {
        let far = ridge_layer(in.ndc, ascale, 0.35, 0.72, 2.7, t);
        let mid = ridge_layer(in.ndc, ascale, 0.58, 0.82, 8.3, t);
        let near = ridge_layer(in.ndc, ascale, 0.82, 0.92, 17.9, t);
        col = mix(col, mix(col, pal.ridge, 0.34), far);
        col = mix(col, mix(col, pal.ridge, 0.56), mid);
        col = mix(col, mix(col, pal.ridge, 0.80), near);
    }

    col *= night_tint();

    // Hydrothermal vents: a tight ember glow at the mouth and a shimmering column above it.
    let half_ws = max(uniforms.world_size * 0.5, 1.0);
    var smoke = 0.0;
    var ember = 0.0;
    var mouth = 0.0;
    for (var i = 0; i < 4; i++) {
        let v = uniforms.vents[i];
        if (v.z > 0.01) {
            let origin = v.xy / half_ws;
            let strength = clamp(v.z, 0.0, 2.0);
            let plume = thermal_plume(wx, wy, origin, t, v.w);
            smoke += plume.x * strength;
            ember += plume.y * strength;
            let vd = vec2<f32>((wx - origin.x) * 1.4, (wy - origin.y) * 1.9);
            mouth += exp(-dot(vd, vd) * 26.0) * strength * (0.90 + 0.10 * sin(t * 1.7 + v.w * 6.28));
        }
    }
    col += vec3<f32>(0.020, 0.026, 0.034) * min(smoke, 1.2) * 0.55;
    col += vec3<f32>(0.300, 0.085, 0.018) * min(ember, 1.1) * 0.62;
    col += vec3<f32>(0.190, 0.045, 0.012) * min(mouth, 1.3) * 0.55;

    if (uniforms.shock_mutagen > 0.001) {
        let pulse = 0.65 + 0.35 * sin(t * 2.3 + length(vec2<f32>(wx, wy)) * 4.5);
        col += vec3<f32>(0.060, 0.012, 0.105) * uniforms.shock_mutagen * pulse * (0.35 + lace + rays);
    }

    // Water simply gets darker beyond the pool; there is no visible world edge.
    let edge = smoothstep(1.75, 0.70, length(vec2<f32>(wx * 0.86, wy * 0.90)));
    return vec4<f32>(col * (0.34 + 0.66 * edge), 1.0);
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

// Nearest Voronoi facet: xy = random facet tilt, z = distance to the facet border.
fn rock_facet(p: vec2<f32>, seed: f32) -> vec3<f32> {
    let base = floor(p);
    let f = p - base;
    var d1 = 8.0;
    var d2 = 8.0;
    var tilt = vec2<f32>(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let o = vec2<f32>(f32(x), f32(y));
            let id = base + o + seed * 17.0;
            let h = vec2<f32>(hash21(id), hash21(id + 31.7));
            let d = length(o + h - f);
            if (d < d1) {
                d2 = d1;
                d1 = d;
                tilt = vec2<f32>(hash21(id + 5.3), hash21(id + 11.9)) - 0.5;
            } else if (d < d2) {
                d2 = d;
            }
        }
    }
    return vec3<f32>(tilt, d2 - d1);
}

@fragment
fn rock_fs(in: RockOut) -> @location(0) vec4<f32> {
    let p = in.uv; // +y is up
    let plen = max(length(p), 1e-4);
    let dir = p / plen;
    let t = uniforms.time;

    let bulge = fbm2(dir * 1.7 + vec2<f32>(in.seed * 5.3, -in.seed * 3.7)) - 0.5;
    let chip = fbm2(dir * 6.5 + vec2<f32>(-in.seed * 2.9, in.seed * 6.1)) - 0.5;
    let r = plen * (1.0 + 0.10 * p.y / plen * step(0.0, p.y)) - bulge * 0.34 - chip * 0.10 + 0.02;

    let warp = fbm2(p * 2.1 + in.seed * 3.0) - 0.5;
    let big = rock_facet(p * 2.1 + warp * 0.8, in.seed);
    let small = rock_facet(p * 5.6 - warp * 1.1, in.seed + 3.3);
    let grain = fbm2(p * 13.0 + in.seed * 9.0);

    // Boulder dome, broken into chiselled planes.
    let dome = sqrt(max(1.0 - min(r * r, 1.0), 0.0));
    var n = vec3<f32>(dir * min(r, 1.0) * 0.95, dome + 0.16);
    n += vec3<f32>(big.xy * 0.62 + small.xy * 0.34 + (grain - 0.5) * 0.24, 0.0);
    n = normalize(n);

    let light = habitat_light(in.world_p.x, in.world_p.y);
    let pal = water_palette();
    let sun = normalize(vec3<f32>(-0.38, 0.80, 0.46));
    let key = max(dot(n, sun), 0.0);
    let sky = 0.5 + 0.5 * n.y;
    let lace = caustics(vec2<f32>(in.world_p.x, in.world_p.y * 1.35) * 0.95, t * 0.34 + 21.0);
    let crack = smoothstep(0.0, 0.13, big.z) * (0.62 + 0.38 * smoothstep(0.0, 0.16, small.z));

    var stone = mix(vec3<f32>(0.050, 0.058, 0.074), vec3<f32>(0.118, 0.104, 0.096), fbm2(p * 1.5 + in.seed * 7.0));
    stone *= 0.62 + 0.62 * grain;
    let algae = smoothstep(0.18, 0.72, n.y + (fbm2(p * 5.0 + in.seed) - 0.5) * 1.1);
    stone = mix(stone, vec3<f32>(0.030, 0.098, 0.056), algae * 0.62 * smoothstep(0.05, 0.45, light));

    let sun_col = pal.ray * 5.2 + 0.25;
    var col = stone * (sun_col * key * (0.16 + 1.25 * light) + pal.lit * sky * 1.7 + pal.mid * 1.2 + 0.05);
    col += stone * sun_col * lace * key * light * 2.4;
    col *= 0.52 + 0.48 * crack;
    // Water-coloured light wraps the silhouette, separating rock from backdrop.
    col += pal.ray * pow(clamp(r, 0.0, 1.0), 6.0) * max(dir.y * 0.7 + 0.42, 0.0) * (0.05 + 0.26 * light);

    col *= night_tint();

    // Vents paint the undersides of nearby rocks.
    let half_ws = max(uniforms.world_size * 0.5, 1.0);
    for (var i = 0; i < 4; i++) {
        let v = uniforms.vents[i];
        if (v.z > 0.01) {
            let to_v = v.xy / half_ws - in.world_p;
            let d2 = dot(to_v, to_v);
            let facing = max(dot(n, normalize(vec3<f32>(to_v.x, -to_v.y, 0.12))), 0.0);
            col += stone * vec3<f32>(1.5, 0.40, 0.09) * facing * facing * exp(-d2 * 16.0) * min(v.z, 1.5);
        }
    }

    let aa = max(uniforms.px_world * 1.5 / max(in.wp_eps / 0.030 * half_ws, 1.0), 0.006);
    let mask = smoothstep(1.0 + aa, 1.0 - aa, r);

    // Bioluminescent polyps rooted along upper ledges, swaying together in the current.
    let around = atan2(p.x, p.y);
    let slots = 34.0;
    let slot = floor(around / 6.2831853 * slots);
    let ph = hash21(vec2<f32>(slot + 2.3, in.seed * 41.0));
    let pk = hash21(vec2<f32>(slot + 7.9, in.seed * 23.0));
    var polyp = vec3<f32>(0.0);
    var polyp_a = 0.0;
    // Height and place belong to the polyp, not the pixel, so one near the side is never cut in two.
    let centre = (slot + 0.5) / slots * 6.2831853;
    let upward = smoothstep(0.05, 0.55, cos(centre));
    if (ph > 0.34 && upward > 0.2) {
        let tall = (0.09 + 0.21 * pk) * upward;
        let root_dir = vec2<f32>(sin(centre), cos(centre));
        let root = (0.93 + (fbm2(root_dir * 1.7 + vec2<f32>(in.seed * 5.3, -in.seed * 3.7)) - 0.5) * 0.34)
            / (1.0 + 0.10 * max(root_dir.y, 0.0));
        let up = clamp((plen - root) / tall, 0.0, 1.35);
        let sway = sin(t * 0.8 + slot * 0.35 + in.seed * 9.0) * 0.035 * up * up;
        let off = abs(around - centre - sway) * plen;
        let stalk = smoothstep(0.017, 0.006, off) * step(plen, root + tall) * step(root - 0.03, plen);
        let tip_d = length(vec2<f32>(off, plen - root - tall));
        let breathe = 0.65 + 0.35 * sin(t * 1.1 + ph * 20.0);
        let tip = smoothstep(0.034, 0.010, tip_d);
        let halo = exp(-tip_d * tip_d * 520.0) * breathe;
        let hue = select(vec3<f32>(0.95, 0.22, 0.50), vec3<f32>(0.10, 0.85, 0.80), fract(in.seed * 7.7 + pk * 0.35) > 0.5);
        polyp = hue * (stalk * 0.10 + tip * (0.55 + 0.75 * breathe) + halo * 0.30);
        polyp_a = max(stalk * 0.75, tip * 0.9);
    }

    // Contact shadow falls away from the sun.
    let shade_r = length(p - vec2<f32>(0.07, -0.15));
    let shadow = smoothstep(1.24, 0.80, shade_r) * 0.50 * (1.0 - mask);

    let rock_rgb = col * mask * (1.0 - polyp_a) + polyp;
    let alpha = clamp(mask + polyp_a * (1.0 - mask) + shadow * (1.0 - mask), 0.0, 1.0);
    if (alpha < 0.003 && dot(polyp, vec3<f32>(1.0)) < 0.001) {
        discard;
    }
    return vec4<f32>(rock_rgb, alpha);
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
    // One mote in nine drifts close to the lens and falls out of focus.
    let near = step(0.89, hash21(vec2<f32>(id * 3.31 + 5.7, 29.3)));
    let sz = mix(0.0020 + 0.0034 * depth, 0.012 + 0.020 * h1, near) * clamp(uniforms.camera_zoom * 0.5 + 0.5, 0.7, 1.8);
    let q = QUAD_VERTICES[vi];
    out.pos = vec4<f32>(wrapped + q * sz * ascale, 0.0, 1.0);
    out.uv = q;
    out.alpha = mix(0.10 + 0.20 * depth, 0.014, near) * (0.65 + 0.35 * sin(t * 0.9 + id * 2.3)) * edge_fade;
    out.tint = h1 + near * 2.0;
    return out;
}

@fragment
fn mote_fs(in: MoteOut) -> @location(0) vec4<f32> {
    let d = length(in.uv);
    if (d > 1.0) {
        discard;
    }
    let disc = smoothstep(1.0, 0.82, d) * (0.55 + 0.45 * smoothstep(0.55, 0.95, d));
    let glow = select(exp(-d * d * 4.5), disc, in.tint > 1.5);
    let col = mix(
        srgb_to_linear(vec3<f32>(0.40, 0.78, 0.90)),
        srgb_to_linear(vec3<f32>(0.70, 0.94, 0.84)),
        fract(in.tint),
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
    // Faint surface-tension shimmer on an otherwise round droplet.
    let ang = atan2(in.uv.y, in.uv.x);
    let r = raw_r * (1.0 + 0.030 * sin(ang * 3.0 + uniforms.time * 1.6 + in.seed * 19.0));
    let pulse = 0.88 + 0.12 * sin(uniforms.time * 2.6 + in.seed * 19.0);
    let core = smoothstep(0.34, 0.05, r);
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
    @location(13) traits: vec4<f32>,     // (toxin, camouflage, toxin_resist, voice_glow)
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
        // Three stops, so mid activity stays vivid instead of passing through grey.
        let calm = srgb_to_linear(vec3<f32>(0.12, 0.34, 0.92));
        let busy = srgb_to_linear(vec3<f32>(0.92, 0.26, 0.72));
        let blaze = srgb_to_linear(vec3<f32>(1.00, 0.90, 0.36));
        return mix(mix(calm, busy, smoothstep(0.05, 0.50, act)), blaze, smoothstep(0.50, 0.95, act));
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

    let birth_scale = birth_growth(inst.birth_progress);
    let birth_alpha = smoothstep(0.0, 0.32, inst.birth_progress);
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
    out.alpha = wake_strength * (0.050 + 0.085 * is_flag) * hi_mul * birth_alpha * stealth_wake;
    return out;
}

@fragment
fn wake_fs(in: WakeOut) -> @location(0) vec4<f32> {
    let x = in.uv.x;
    let y = in.uv.y;
    let taper = clamp((x + 1.0) * 0.5, 0.0, 1.0);
    let profile = exp(-y * y * (3.2 + 3.5 * (1.0 - taper))) * taper * (1.0 - taper * 0.35) * smoothstep(1.0, 0.55, x);
    let a = profile * in.alpha;
    if (a < 0.002) {
        discard;
    }
    return vec4<f32>(in.color * a, a);
}

// ---------------------------------------------------------------------------
// 7. Living Bodies: one smooth-min membrane per organism over its cells
// ---------------------------------------------------------------------------

const MAX_BODY_CELLS: u32 = 24u;

struct BodyInput {
    @location(0) range: vec4<f32>, // first_cell, cell_count, org_seed, voice_glow
}

struct BodyOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) world: vec2<f32>,
    @location(1) @interpolate(flat) range: vec2<u32>,
    @location(2) @interpolate(flat) misc: vec4<f32>,    // org_seed, voice_glow, mean radius, alpha fade
    @location(3) @interpolate(flat) core: vec4<f32>,    // core x, core y, heading, highlight
    @location(4) @interpolate(flat) tint: vec4<f32>,    // membrane colour, health
    @location(5) @interpolate(flat) traits: vec4<f32>,  // toxin, visible camouflage, birth, ancestor
    @location(6) @interpolate(flat) ecology: vec4<f32>, // infection, mating, territory, symbiosis
}

struct BodyField {
    dist: f32,       // signed distance to the membrane in world units (< 0 inside)
    grad: vec2<f32>, // outward direction
    wound: f32,      // damage of the nearest tissue
}

fn birth_growth(birth: f32) -> f32 {
    let b = clamp(birth, 0.0, 1.0);
    let swell = 0.055 * sin(b * 3.14159265) * smoothstep(0.20, 0.85, b);
    return clamp(mix(0.18, 1.0, smoothstep(0.0, 0.85, b)) + swell, 0.12, 1.08);
}

fn body_cell_disc(c: CellData) -> vec3<f32> {
    let p = mix(c.pos.xy, c.pos.zw, uniforms.interpolation_factor);
    return vec3<f32>(p, c.geo.x * uniforms.creature_scale * birth_growth(c.life.y));
}

@vertex
fn body_vs(inst: BodyInput, @builtin(vertex_index) vi: u32) -> BodyOut {
    var out: BodyOut;
    let first = u32(inst.range.x + 0.5);
    let count = min(u32(inst.range.y + 0.5), MAX_BODY_CELLS);
    let head = body_cells[first];

    var lo = vec2<f32>(1.0e9);
    var hi = vec2<f32>(-1.0e9);
    var rad = 0.0;
    for (var i = 0u; i < count; i++) {
        let d = body_cell_disc(body_cells[first + i]);
        lo = min(lo, d.xy - d.z);
        hi = max(hi, d.xy + d.z);
        rad += d.z;
    }
    rad = rad / f32(max(count, 1u));
    let glow = clamp(inst.range.w, 0.0, 1.0);
    let marked = head.life.z > 0.35 || head.life.w > 0.5;
    let pad = rad * (1.15 + 1.9 * glow + select(0.0, 1.0, marked));
    let world = mix(lo - pad, hi + pad, QUAD_VERTICES[vi] * 0.5 + 0.5);

    let ff = smoothstep(0.0, 1.0, clamp(uniforms.focus_fade, 0.0, 1.0));
    let dim = select(1.0, mix(1.0, 0.16, ff), head.life.z < -0.2);
    let toxin = clamp(head.traits.x, 0.0, 1.0);

    out.pos = vec4<f32>(world_to_screen(world, aspect_scale()), 0.0, 1.0);
    out.world = world;
    out.range = vec2<u32>(first, count);
    out.misc = vec4<f32>(inst.range.z, glow, rad, dim * smoothstep(0.0, 0.32, head.life.y));
    out.core = vec4<f32>(body_cell_disc(head).xy, head.organ.y, head.life.z);
    out.tint = vec4<f32>(
        resolve_cell_color(head.geo.yzw, 0.0, head.organ.z, head.organ.w),
        clamp(head.organ.z, 0.15, 1.0),
    );
    out.traits = vec4<f32>(
        toxin,
        clamp(head.traits.y, 0.0, 1.0) * (1.0 - toxin * 0.55),
        clamp(head.life.y, 0.0, 1.0),
        head.life.w,
    );
    out.ecology = head.ecology;
    return out;
}

// Exponential smooth-min over every cell disc fuses the body into one gel outline.
fn body_field(world: vec2<f32>, range: vec2<u32>, rad: f32, seed: f32) -> BodyField {
    let k = rad * 0.36;
    var sum = 0.0;
    var grad = vec2<f32>(0.0);
    var wound = 0.0;
    for (var i = 0u; i < range.y; i++) {
        let c = body_cells[range.x + i];
        let disc = body_cell_disc(c);
        let v = world - disc.xy;
        let l = max(length(v), 1.0e-3);
        let w = exp(clamp(-(l - disc.z * 1.06) / k, -40.0, 12.0));
        sum += w;
        grad += v / l * w;
        wound += clamp(c.extra.w, 0.0, 1.0) * w;
    }
    sum = max(sum, 1.0e-18);
    // Slow breathing plus a tiny travelling ripple keeps the skin alive at rest.
    let breathe = sin(uniforms.time * 1.25 + seed * 40.0) * 0.028
        + sin(dot(world, vec2<f32>(0.31, 0.23)) + uniforms.time * 1.9 + seed * 17.0) * 0.022;
    var f: BodyField;
    f.dist = -k * log(sum) - rad * breathe;
    f.grad = grad / sum;
    f.wound = wound / sum;
    return f;
}

fn body_normal(f: BodyField, rad: f32) -> vec4<f32> {
    let h = clamp(-f.dist / (rad * 1.05), 0.0, 1.0);
    let slope = 1.0 - h;
    let z = sqrt(max(1.0 - slope * slope, 0.0));
    return vec4<f32>(normalize(vec3<f32>(f.grad * slope, z + 0.12)), slope);
}

fn anatomy_weight() -> f32 {
    return 1.0 - smoothstep(0.05, 0.85, abs(uniforms.color_mode)) * 0.72;
}

// Thin-film interference colour for wet membranes.
fn thin_film(x: f32) -> vec3<f32> {
    return 0.5 + 0.5 * cos(6.2831853 * (x + vec3<f32>(0.00, 0.33, 0.67)));
}

@fragment
fn body_fs(in: BodyOut) -> @location(0) vec4<f32> {
    let seed = in.misc.x;
    let voice = in.misc.y;
    let rad = in.misc.z;
    let f = body_field(in.world, in.range, rad, seed);
    let reach = rad * (1.1 + 1.8 * voice + select(0.0, 1.0, in.core.w > 0.35 || in.traits.w > 0.5));
    if (f.dist > reach) {
        discard;
    }

    let aa = max(uniforms.px_world * 0.85, rad * 0.012);
    let inside = smoothstep(aa, -aa, f.dist);
    let n = body_normal(f, rad);
    let fresnel = pow(n.w, 2.6);
    let tint = in.tint.rgb;
    let vigour = 0.62 + 0.46 * in.tint.w;
    let anat = anatomy_weight();
    let half_ws = max(uniforms.world_size * 0.5, 1.0);
    let light = habitat_light(in.world.x / half_ws, in.world.y / half_ws);

    // Body-space coordinates keep cytoplasm and markings attached as the creature turns.
    let ca = cos(in.core.z);
    let sa = sin(in.core.z);
    let rel = (in.world - in.core.xy) / rad;
    let local = vec2<f32>(rel.x * ca + rel.y * sa, -rel.x * sa + rel.y * ca);
    let cyto = fbm2(local * 1.7 + vec2<f32>(seed * 31.0 + uniforms.time * 0.10, seed * 17.0 - uniforms.time * 0.07));
    let grain = smoothstep(0.60, 0.80, vnoise(local * 6.0 + seed * 53.0));

    // Translucent gel: water shows through the middle, colour gathers toward the rim,
    // sunlight enters from above and warms the far side like a backlit jelly.
    let through = clamp(dot(n.xy, vec2<f32>(0.25, 0.97)), 0.0, 1.0);
    let top = clamp(dot(n.xy, vec2<f32>(-0.25, -0.97)), 0.0, 1.0);
    var gel = tint * (0.10 + 0.15 * cyto + 0.05 * grain);
    gel += tint * fresnel * (0.42 + 0.50 * top + 0.35 * through * light);
    gel += tint * through * light * 0.16;
    gel += mix(tint, thin_film(n.w * 1.1 + cyto * 0.5 + seed), 0.30) * fresnel * 0.16;
    var a = mix(0.40, 0.76, fresnel) + 0.10 * cyto;
    gel *= vigour;

    // Venom: warning spots seated just under the skin.
    let toxin = smoothstep(0.16, 0.92, in.traits.x) * anat;
    if (toxin > 0.01) {
        let spots = smoothstep(0.62, 0.76, vnoise(local * 3.1 + seed * 71.0)) * smoothstep(0.15, 0.55, n.w);
        let tox = mix(vec3<f32>(0.42, 1.00, 0.02), vec3<f32>(0.90, 0.05, 0.75), step(0.5, fract(seed * 13.7)));
        gel += tox * spots * toxin * (0.52 + 0.14 * sin(uniforms.time * 2.6 + seed * 12.0));
    }
    // Infection: sour turbid blooms spreading through the cytoplasm.
    let infection = clamp(in.ecology.x, 0.0, 1.0);
    if (infection > 0.04) {
        let bloom = smoothstep(0.48, 0.74, fbm2(local * 2.4 + vec2<f32>(seed * 7.0, uniforms.time * 0.06)));
        gel = mix(gel, vec3<f32>(0.22, 0.24, 0.05), infection * (0.24 + 0.50 * bloom));
        a = mix(a, 0.86, infection * bloom * 0.7);
    }
    // Wounds bruise the surrounding tissue.
    gel = mix(gel, vec3<f32>(0.42, 0.05, 0.05), clamp(f.wound, 0.0, 1.0) * 0.42);

    // Social states read as a coloured rim: courtship rose, territory amber, symbiosis teal.
    let rim_line = exp(-pow(f.dist / (rad * 0.16), 2.0));
    let social = vec3<f32>(1.00, 0.36, 0.60) * smoothstep(0.14, 0.7, in.ecology.y)
        + vec3<f32>(1.00, 0.40, 0.08) * smoothstep(0.15, 0.8, in.ecology.z) * 0.7
        + vec3<f32>(0.10, 0.90, 0.68) * smoothstep(0.12, 0.7, in.ecology.w) * 0.8;
    gel += social * rim_line * 0.36 * anat;

    // Singing creatures light up from within while their note sounds.
    gel += tint * voice * (0.42 + 0.95 * fresnel);

    // Camouflage thins the body toward clear glass.
    let camo = smoothstep(0.12, 0.95, in.traits.y) * anat * select(1.0, 0.25, in.core.w > 0.35);
    a *= 1.0 - camo * 0.62;
    gel *= 1.0 - camo * 0.66;

    // Outer light: soft aura, a fringe of beating cilia, and the voice halo.
    let out_d = max(f.dist, 0.0) / rad;
    let around = atan2(local.y, local.x);
    let cilia = smoothstep(0.30, 0.95, sin(around * 46.0 + sin(uniforms.time * 3.0 + around * 5.0) * 0.8))
        * smoothstep(0.20, 0.0, out_d);
    var outer = tint * (exp(-out_d * 4.2) * 0.075 + cilia * 0.11) * vigour * (1.0 - camo);
    outer += tint * voice * exp(-out_d * 1.9) * 0.46;
    // Newborns emerge inside a fading pearl of light.
    outer += mix(tint, vec3<f32>(1.0), 0.5) * (1.0 - in.traits.z) * exp(-out_d * 3.4) * 0.30;

    // Selection outline follows the body; kin get a quieter one, ancestors a dashed gold one.
    let ff = smoothstep(0.0, 1.0, clamp(uniforms.focus_fade, 0.0, 1.0));
    let line_w = max(uniforms.px_world * 0.9, rad * 0.045);
    if (in.core.w > 0.75) {
        let line = smoothstep(line_w * 1.6, line_w * 0.4, abs(f.dist - rad * mix(1.05, 0.58, ff)));
        let march = 0.55 + 0.45 * smoothstep(-0.2, 0.2, sin(around * 12.0 - uniforms.time * 1.6));
        outer += vec3<f32>(0.80, 0.96, 1.0) * line * march * ff * 1.1;
    } else if (in.core.w > 0.55) {
        // The family being followed stays marked after the selection is cleared.
        outer += vec3<f32>(0.80, 0.96, 1.0) * smoothstep(line_w * 1.5, line_w * 0.4, abs(f.dist - rad * 0.50)) * 0.85;
    } else if (in.core.w > 0.35) {
        outer += mix(tint, vec3<f32>(1.0), 0.35) * smoothstep(line_w * 1.4, line_w * 0.3, abs(f.dist - rad * 0.42)) * ff * 0.55;
    }
    if (in.traits.w > 0.5) {
        let dash = smoothstep(-0.1, 0.1, sin(around * 14.0 + uniforms.time * 0.9));
        outer += vec3<f32>(1.0, 0.80, 0.42) * smoothstep(line_w * 1.6, line_w * 0.4, abs(f.dist - rad * 0.72)) * dash * 0.7;
    }

    let fade = in.misc.w;
    let alpha = clamp(a, 0.0, 0.94) * inside;
    return vec4<f32>((gel * inside + outer * (1.0 - inside)) * fade, alpha * fade);
}

// Wet sheen drawn over the organs so they sit inside the body rather than on it.
@fragment
fn body_gloss_fs(in: BodyOut) -> @location(0) vec4<f32> {
    let rad = in.misc.z;
    let f = body_field(in.world, in.range, rad, in.misc.x);
    let aa = max(uniforms.px_world * 0.85, rad * 0.012);
    let inside = smoothstep(aa, -aa, f.dist);
    if (inside < 0.004) {
        discard;
    }
    let n = body_normal(f, rad);
    let half_ws = max(uniforms.world_size * 0.5, 1.0);
    let light = habitat_light(in.world.x / half_ws, in.world.y / half_ws);
    let half_v = normalize(vec3<f32>(-0.30, -0.72, 0.82));
    let ndh = max(dot(n.xyz, half_v), 0.0);
    let window = pow(ndh, 70.0) * 0.55 + pow(ndh, 14.0) * 0.075;
    let film = thin_film(n.w * 1.3 + in.misc.x * 3.0 + uniforms.time * 0.02);
    let edge = pow(n.w, 5.0);
    let camo = smoothstep(0.12, 0.95, in.traits.y) * anatomy_weight();
    var gloss = mix(vec3<f32>(0.80, 0.95, 1.0), in.tint.rgb, 0.25) * window * (0.35 + 0.75 * light);
    gloss += mix(in.tint.rgb, film, 0.38) * edge * (0.20 + 0.25 * max(-n.y, 0.0));
    gloss *= (1.0 - camo * 0.55) * (1.0 - clamp(in.ecology.x, 0.0, 1.0) * 0.5) * (0.6 + 0.4 * in.tint.w);
    return vec4<f32>(gloss * inside * in.misc.w, 0.0);
}

// ---------------------------------------------------------------------------
// 8. Nerve Cords (Locked 12-float / 48-byte bond ABI)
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
    @location(3) @interpolate(flat) phase: f32,
}

@vertex
fn bond_vs(inst: BondInput, @builtin(vertex_index) vi: u32) -> BondOut {
    var out: BondOut;
    let q = QUAD_VERTICES[vi];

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

    let half_w = max(raw_w, 0.0) * uniforms.creature_scale * 0.62;
    let world_p = (p0 + p1) * 0.5 + dir * (q.x * len * 0.5) + perp * (q.y * half_w);
    out.pos = vec4<f32>(world_to_screen(world_p, aspect_scale()), 0.0, 1.0);
    out.uv = q;
    out.color = inst.color_meta.xyz; // already linear RGB
    out.alpha = hi_mul * clamp(raw_w, 0.0, 1.0);
    out.phase = hash21(inst.color_meta.xy * 7.0 + raw_w);
    return out;
}

@fragment
fn bond_fs(in: BondOut) -> @location(0) vec4<f32> {
    // A luminous thread with one signal travelling outward from the core.
    let along = in.uv.x * 0.5 + 0.5;
    let y = in.uv.y + sin(along * 9.0 + in.phase * 6.28) * 0.18;
    let ends = smoothstep(1.0, 0.7, abs(in.uv.x));
    let cord = exp(-y * y * 16.0) * ends;
    let signal_x = fract(uniforms.time * 0.55 + in.phase) * 1.5 - 0.25;
    let signal = exp(-pow((along - signal_x) * 7.0, 2.0)) * exp(-y * y * 7.0) * ends;
    let col = mix(in.color, vec3<f32>(0.85, 0.97, 1.0), 0.35);
    return vec4<f32>(col * (cord * 0.20 + signal * 0.34) * in.alpha, cord * 0.10 * min(in.alpha, 1.0));
}

// ---------------------------------------------------------------------------
// 9. Organs (Core / Photo / Flagellum / Eye / Jaw / Armor), drawn inside the membrane
// ---------------------------------------------------------------------------

struct CellOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>, // local cell coords oriented with +x along organ world_angle
    @location(1) color: vec3<f32>,
    @location(2) organ_a: vec4<f32>, // cell_type, world_angle, health, neural_activity
    @location(3) organ_b: vec4<f32>, // phase_drive, birth_progress, highlight, ancestor_flag
    @location(4) extra: vec4<f32>,   // age_frac, org_seed, squash, damage/debris
    @location(5) dic_dir: vec2<f32>, // screen-consistent oblique DIC light vector in local UV space
    @location(6) traits: vec4<f32>,  // toxin, camouflage, toxin_resist, voice_glow
    @location(7) @interpolate(flat) scale: f32, // world units per local unit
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

    let birth_scale = birth_growth(birth);

    // Quad padding per organ: only what protrudes through the membrane needs extra room.
    var pad = 1.20;
    if (ctype > 1.5 && ctype < 2.5) {
        pad = 4.20; // beating flagellum
    } else if (ctype > 2.5 && ctype < 3.5 && hi > 0.35) {
        pad = 3.85; // sight cone of an inspected eye
    } else if (ctype > 3.5 && ctype < 4.5) {
        pad = 2.20; // mandibles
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
    out.scale = r_world / pad;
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

    let age = clamp(in.extra.x, 0.0, 1.0);
    let old = smoothstep(0.58, 1.0, age);
    let seed = in.extra.y;
    let sq = clamp(in.extra.z, -0.35, 0.35);
    let raw_dmg = in.extra.w;
    let is_debris = raw_dmg > 1.0;
    // A creature that starved or grew old sinks whole; only a killed one is torn.
    let is_remains = raw_dmg > 2.0;
    let debris_fade = select(1.0, clamp(raw_dmg - select(1.0, 2.0, is_remains), 0.0, 1.0), is_debris);
    let dmg = select(clamp(raw_dmg, 0.0, 1.0), select(1.0, 0.0, is_remains), is_debris);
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

    // Every organ is shaded as a small solid lit from above through the gel.
    let ball_z = sqrt(max(1.0 - min(r * r, 1.0), 0.0));
    let lamp = clamp(dot(p, in.dic_dir) * 0.55 + ball_z * 0.72, 0.0, 1.2);
    let px = uniforms.px_world / max(in.scale, 1.0e-3); // one screen pixel in local units
    let t = uniforms.time;

    var rgb = vec3<f32>(0.0);
    var alpha = 0.0;

    if (ctype < 0.5) {
        // 0: CORE — a glowing nucleus whose brightness is the creature's live neural activity.
        let think = 0.35 + 0.65 * smoothstep(0.05, 0.75, neural);
        let beat = 0.92 + 0.08 * sin(t * 2.1 + seed * 25.0);
        let off = vec2<f32>(cos(seed * 6.28318), sin(seed * 6.28318)) * 0.07;
        let nr = length(p - off) / (0.56 * beat);
        let shell = smoothstep(1.0 + px * 2.0, 0.90, nr);
        let chromatin = fbm2((p - off) * 5.2 + vec2<f32>(seed * 11.0 + t * 0.10, seed * 7.0));
        let kernel = smoothstep(0.46, 0.10, length(p - off * 2.2 - vec2<f32>(0.10, 0.04)) / 0.62);
        let nuc_col = mix(col, white, 0.10);
        rgb = nuc_col * shell * (0.16 + 0.34 * chromatin) * (0.45 + 0.75 * lamp);
        rgb += nuc_col * pow(clamp(nr, 0.0, 1.0), 5.0) * shell * 0.32;
        rgb += mix(col, white, 0.60) * kernel * (0.35 + 1.75 * think);
        rgb += col * exp(-nr * nr * 1.5) * think * 0.34;
        alpha = shell * 0.52 + kernel * 0.30;
        for (var i = 0; i < 3; i++) {
            let a0 = seed * 40.0 + f32(i) * 2.1 + t * (0.10 + 0.04 * f32(i));
            let vd = length(p - vec2<f32>(cos(a0), sin(a0)) * 0.72) / (0.10 + 0.035 * f32(i));
            rgb += mix(col, white, 0.55) * smoothstep(1.0, 0.75, vd) * (0.05 + 0.20 * smoothstep(0.4, 1.0, vd));
        }
        rgb *= lum_aged;
    } else if (ctype < 1.5) {
        // 1: CHLOROPLASTS — a slowly cycling cluster of leaf-green grains with bright grana.
        let green = mix(srgb_to_linear(vec3<f32>(0.24, 0.96, 0.34)), srgb_to_linear(vec3<f32>(0.74, 0.96, 0.22)), fract(seed * 5.3));
        let leaf = mix(green, col, 0.24 + 0.60 * (1.0 - anat_weight));
        for (var i = 0; i < 7; i++) {
            let fi = f32(i);
            let ring = select(0.56, 0.0, i == 0);
            let a0 = fi * 1.0472 + seed * 6.28 + t * 0.07;
            let c0 = vec2<f32>(cos(a0), sin(a0)) * ring;
            let tilt = a0 * 1.7 + fi;
            let v = p - c0;
            let e = vec2<f32>(v.x * cos(tilt) + v.y * sin(tilt), -v.x * sin(tilt) + v.y * cos(tilt)) / vec2<f32>(0.31, 0.225);
            let ed = length(e);
            let grain = smoothstep(1.0 + px * 4.0, 0.86, ed);
            let dome = sqrt(max(1.0 - min(ed * ed, 1.0), 0.0));
            let grana = 0.72 + 0.28 * sin(e.x * 9.0 + fi);
            let g_rgb = leaf * (0.16 + 0.52 * dome * grana + 0.24 * lamp) + mix(leaf, white, 0.4) * pow(dome, 9.0) * 0.18;
            rgb = mix(rgb, g_rgb, grain);
            alpha = max(alpha, grain * 0.88);
        }
        rgb += leaf * exp(-r * r * 2.2) * 0.07;
        rgb *= lum_aged;
    } else if (ctype < 2.5) {
        // 2: FLAGELLUM — a basal motor and one long smooth tapering whip.
        let motor = smoothstep(0.52 + px * 2.0, 0.44, r);
        let tail_t = clamp((p.x - 0.20) / 3.75, 0.0, 1.0);
        let env = smoothstep(0.0, 0.35, tail_t) * (0.22 + 0.42 * tail_t);
        let wave_arg = tail_t * 9.5 - t * 7.5 + seed * 40.0;
        let amp = env * (0.55 + 0.75 * phase_drive);
        let slope = cos(wave_arg) * amp * 9.5 / 3.75;
        let td = abs(p.y - sin(wave_arg) * amp) / sqrt(1.0 + slope * slope);
        let width = mix(0.155, 0.022, pow(tail_t, 0.75));
        let span = smoothstep(0.10, 0.30, p.x) * smoothstep(3.95, 3.55, p.x);
        let soft = max(px * 0.9, width * 0.30);
        // Below one pixel wide the tail fades instead of breaking into dashes.
        let cover = clamp(width / max(px * 0.8, 1.0e-4), 0.25, 1.0);
        let whip = smoothstep(width + soft, width - soft * 0.5, td) * span * cover;
        let haze = exp(-pow(td / (width * 2.6 + px), 2.0)) * span * (1.0 - tail_t);
        let silk = mix(mix(col, srgb_to_linear(vec3<f32>(0.42, 0.94, 1.00)), 0.38 * anat_weight), white, 0.26);
        rgb = silk * (whip * (0.42 + 0.22 * phase_drive) + haze * 0.075);
        rgb += mix(silk, col, 0.6) * motor * (0.10 + 0.26 * lamp) + white * smoothstep(0.24, 0.10, r) * 0.28 * (0.4 + phase_drive);
        rgb *= lum_aged;
        alpha = clamp(max(whip * 0.80, motor * 0.70) + haze * 0.05, 0.0, 0.92);
    } else if (ctype < 3.5) {
        // 3: EYE — a wet eyeball looking along its own axis, which now and then blinks.
        let er = r / 0.86;
        let ball = smoothstep(1.0 + px * 2.0, 0.93, er);
        let gaze = vec2<f32>(0.26 + 0.05 * sin(t * 0.7 + seed * 30.0), 0.07 * sin(t * 0.9 + seed * 50.0));
        let id = length(p - gaze);
        let ia = atan2(p.y - gaze.y, p.x - gaze.x);
        let iris = smoothstep(0.50 + px * 1.5, 0.45, id);
        let fibres = 0.72 + 0.28 * sin(ia * 17.0 + seed * 20.0) * smoothstep(0.18, 0.45, id);
        let pupil_r = 0.235 - 0.055 * neural;
        let pupil = smoothstep(pupil_r + px * 1.5, pupil_r - 0.03, id);
        let gold = mix(srgb_to_linear(vec3<f32>(1.00, 0.72, 0.18)), srgb_to_linear(vec3<f32>(0.36, 0.95, 0.80)), step(0.62, fract(seed * 7.3)));
        let sclera = mix(vec3<f32>(0.62, 0.70, 0.72), col, 0.26) * (0.22 + 0.72 * lamp);
        var eye = mix(sclera, mix(gold, col, 0.16) * fibres * (0.45 + 0.70 * lamp), iris);
        eye = mix(eye, eye * 0.35, smoothstep(0.42, 0.50, id) * iris);
        eye = mix(eye, vec3<f32>(0.004, 0.006, 0.012), pupil);
        eye *= 0.55 + 0.45 * smoothstep(1.0, 0.70, er);
        let glint = smoothstep(0.125, 0.06, length(p - gaze - in.dic_dir * 0.21));
        let glint2 = smoothstep(0.06, 0.02, length(p - gaze + in.dic_dir * 0.17));
        eye += vec3<f32>(1.0) * (glint * 1.25 + glint2 * 0.35);
        // A lid sweeps across every few seconds, at a different moment for each creature.
        let blink_t = fract(t * 0.17 + seed * 9.0) * 5.9;
        let lid = smoothstep(0.0, 0.09, blink_t) * smoothstep(0.26, 0.13, blink_t);
        let lid_mask = smoothstep(0.90 - lid * 0.96, 0.96 - lid * 0.96, abs(p.y));
        eye = mix(eye, col * (0.18 + 0.46 * lamp), lid_mask * step(0.001, lid));
        rgb = eye * ball * lum_aged;
        alpha = ball * 0.97;

        if (hi > 0.35 && raw_p.x > 0.35) {
            let cone_t = clamp((raw_p.x - 0.35) / 3.35, 0.0, 1.0);
            let cone_half = 0.22 + cone_t * 1.42;
            let cone_mask = smoothstep(cone_half, cone_half * 0.35, abs(raw_p.y)) * pow(1.0 - cone_t, 1.6);
            let beam = cone_mask * (0.12 + 0.12 * neural) * ff * (1.0 - ball);
            rgb += srgb_to_linear(vec3<f32>(1.0, 0.90, 0.45)) * beam;
            alpha = max(alpha, beam * 0.12);
        }
    } else if (ctype < 4.5) {
        // 4: JAW — two solid curved mandibles that gape and snap shut on a bite.
        let bite = clamp(phase_drive, 0.0, 1.0);
        let gape = mix(0.34 + 0.09 * sin(t * 2.2 + seed * 30.0), -0.05, smoothstep(0.0, 0.6, bite));
        let q = vec2<f32>(p.x - 0.12, abs(p.y));
        let hinge = vec2<f32>(q.x * cos(gape) + q.y * sin(gape), -q.x * sin(gape) + q.y * cos(gape));
        let jt = clamp(hinge.x / 1.72, 0.0, 1.0);
        let spine = 0.10 + 0.50 * sin(jt * 3.0) * (1.0 - 0.32 * jt);
        let half = 0.225 * pow(1.0 - jt, 0.62) + 0.012;
        let across = (hinge.y - spine) / half;
        let blade = smoothstep(1.0 + px / half, 1.0 - px / half - 0.06, abs(across))
            * smoothstep(-0.06, 0.02, hinge.x) * smoothstep(1.74, 1.66, hinge.x);
        let muscle = smoothstep(0.80 + px * 2.0, 0.62, r);
        let blood = mix(srgb_to_linear(vec3<f32>(0.92, 0.16, 0.18)), col, 0.24 + 0.50 * (1.0 - anat_weight));
        let ivory = srgb_to_linear(vec3<f32>(1.00, 0.88, 0.70));
        let round = sqrt(max(1.0 - across * across, 0.0));
        let enamel = mix(blood * 0.40, ivory, smoothstep(0.12, 0.80, jt)) * (0.16 + 0.72 * round);
        let edge = smoothstep(-0.45, -0.95, across) * blade;
        rgb = blood * muscle * (0.13 + 0.36 * lamp + 0.40 * bite) * (0.80 + 0.20 * sin(p.y * 24.0));
        alpha = muscle * 0.82;
        rgb = mix(rgb, enamel + ivory * edge * (0.24 + 0.7 * bite), blade);
        alpha = max(alpha, blade * 0.98);
        rgb *= lum_aged;
    } else {
        // 5: ARMOR — a domed carapace of overlapping scales with an oil-slick sheen.
        let shell = smoothstep(0.98 + px * 2.0, 0.93, r);
        let g = p * 3.1 + vec2<f32>(4.0, 0.0);
        let row = floor(g.x);
        let sv = vec2<f32>(fract(g.x), fract(g.y + 0.5 * (row - 2.0 * floor(row * 0.5))) - 0.5);
        let scale_d = length(vec2<f32>(sv.x * 0.92, sv.y * 1.12));
        let ridge = smoothstep(0.62, 0.90, scale_d);
        let sheen = thin_film(dot(p, in.dic_dir) * 0.55 + seed + scale_d * 0.25 + t * 0.015);
        let steel = mix(srgb_to_linear(vec3<f32>(0.46, 0.62, 0.70)), col, 0.34 + 0.5 * (1.0 - anat_weight));
        rgb = steel * (0.10 + 0.62 * lamp) * (1.0 - 0.55 * ridge) + sheen * steel * 0.34 * lamp;
        rgb += white * pow(clamp(lamp, 0.0, 1.0), 12.0) * 0.32;
        rgb += mix(steel, white, 0.3) * smoothstep(0.80, 0.95, r) * shell * 0.16;
        rgb *= shell * lum_aged;
        alpha = shell * 0.93;
    }

    // Venom resistance: amber detox granules around the nucleus and jaw muscle.
    if (resist > 0.20 && (ctype < 0.5 || (ctype > 3.5 && ctype < 4.5))) {
        let beads = smoothstep(0.55, 0.95, sin(atan2(p.y, p.x) * 7.0 - t * 0.5 + seed * 8.0))
            * smoothstep(0.10, 0.03, abs(r - 0.80));
        let detox = beads * smoothstep(0.20, 0.85, resist) * anat_weight;
        rgb += srgb_to_linear(vec3<f32>(1.00, 0.68, 0.18)) * detox * 0.60;
        alpha = max(alpha, detox * 0.6);
    }
    // Old age leaves amber lipofuscin specks among the organs.
    if (old > 0.01) {
        let specks = smoothstep(0.70, 0.86, vnoise(p * 7.5 + seed * 19.7)) * smoothstep(1.0, 0.6, r) * old;
        rgb = mix(rgb, srgb_to_linear(vec3<f32>(0.62, 0.44, 0.22)) * 0.5, specks * 0.6);
        alpha = max(alpha, specks * 0.5);
    }
    // Camouflage turns organs to glass along with the membrane.
    let clear = smoothstep(0.12, 0.95, camo_vis) * anat_weight * select(1.0, 0.25, hi > 0.35) * select(1.0, 0.0, is_debris);
    rgb = mix(rgb, vec3<f32>(dot(rgb, vec3<f32>(0.21, 0.72, 0.07))), clear * 0.55) * (1.0 - clear * 0.58);
    alpha *= 1.0 - clear * 0.60;
    // Loose tissue has no membrane pass, so torn cells carry their own scrap of gel.
    if (is_debris) {
        let gel = smoothstep(1.04, 0.80, r);
        rgb = rgb * 0.8 + col * gel * (0.10 + 0.30 * pow(clamp(r, 0.0, 1.0), 3.0));
        alpha = max(alpha, gel * 0.55);
    }
    // The voice of a singing creature carries through its organs.
    rgb += rgb * clamp(in.traits.w, 0.0, 1.0) * 0.9;

    // Progressive rupture fissures & torn-open bilayer edges on wounded / dismembered cells.
    if (dmg > 0.02) {
        let wound_n = fbm2(p * 3.8 + vec2<f32>(seed * 9.1, seed * 4.7));
        let fissure = smoothstep(0.11 * dmg + 0.02, 0.0, abs(wound_n - 0.50)) * smoothstep(1.02, 0.22, r)
            * select(1.0, 0.22, is_debris);
        let bruise = smoothstep(0.45, 0.85, wound_n) * dmg * 0.38;
        let hot_wound = mix(col, srgb_to_linear(vec3<f32>(1.00, 0.55, 0.38)), 0.52);
        rgb = rgb * (1.0 - bruise) + hot_wound * fissure * (0.85 + 0.45 * dmg) * lum;
        alpha = max(alpha, fissure * 0.55 * dmg);
    }
    if (is_remains) {
        let husk = mix(vec3<f32>(dot(rgb, vec3<f32>(0.21, 0.72, 0.07))), rgb, 0.22 + 0.45 * debris_fade);
        let d_fade = smoothstep(0.0, 0.85, debris_fade);
        rgb = husk * vec3<f32>(0.62, 0.74, 0.86) * d_fade;
        alpha = min(alpha, 0.80) * d_fade;
    } else if (is_debris) {
        // Progressively rip open a jagged chunk from the severed cell, then dissolve smoothly into the water.
        let tear_prog = smoothstep(1.0, 0.76, debris_fade);
        let tear_n = vnoise(p * 1.7 + vec2<f32>(seed * 14.3, -seed * 6.9));
        let tear_cut = p.x * 0.55 + (tear_n - 0.5) * 0.92;
        let dissolve_shift = (1.0 - debris_fade) * 0.95;
        let cut_mask = smoothstep(0.18 - dissolve_shift, 0.42 - dissolve_shift, -tear_cut);
        let keep_mask = mix(1.0, cut_mask, tear_prog);
        let rip_edge = smoothstep(0.11, 0.0, abs(-tear_cut - (0.30 - dissolve_shift))) * smoothstep(1.05, 0.15, r) * tear_prog;
        let hot_lip = mix(col, vec3<f32>(1.0, 0.72, 0.52), 0.30);
        let d_fade = smoothstep(0.0, 0.65, debris_fade);
        let d_a = (alpha * keep_mask * 0.72 + rip_edge * 0.24) * d_fade;
        rgb = (rgb * keep_mask * (0.72 + 0.28 * d_fade) + hot_lip * rip_edge * 0.34) * d_fade;
        alpha = clamp(d_a, 0.0, 0.95);
    }

    alpha = clamp(alpha * fade_a, 0.0, 0.98);
    if (alpha < 0.004) {
        discard;
    }
    return vec4<f32>(rgb * fade_a, alpha);
}

// ---------------------------------------------------------------------------
// 10. Organic Microscopic Events (Phagocytosis Siphon, Cytoplasmic Lysis Spray,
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
        let is_wide_strand = (kind > 5.5 && kind < 6.5);
        let half_w = select(4.0 * (1.0 - life * 0.35), 7.2 * (1.0 - life * 0.24), is_wide_strand) * c_scale;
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

    // 10 = Bioluminescent courtship filament (delicate pearl-rose wisps)
    if (kind > 9.5 && kind < 10.5) {
        let u = in.uv.x * 0.5 + 0.5;
        let env_x = smoothstep(0.0, 0.16, u) * smoothstep(1.0, 0.84, u);
        let wave = sin(u * 9.42478 + life * 5.0 + seed * 6.28) * 0.24 * sin(u * 3.14159265);
        let d1 = abs(in.uv.y - wave);
        let d2 = abs(in.uv.y + wave);
        let strand = (exp(-d1 * d1 * 22.0) + exp(-d2 * d2 * 22.0)) * env_x * 0.26;
        let pearl = srgb_to_linear(vec3<f32>(1.00, 0.72, 0.88));
        let gold = srgb_to_linear(vec3<f32>(1.00, 0.92, 0.74));
        let col = mix(pearl, gold, 0.35 + 0.35 * sin(u * 6.28 - life * 4.0));
        let a = clamp(strand * fade * 0.72, 0.0, 0.42);
        if (a < 0.004) {
            discard;
        }
        return vec4<f32>(col * a * 0.78, a);
    }

    // 12 = Mutualistic golden-teal symbiosis bridge (gossamer filament + soft energy pearls)
    if (kind > 11.5 && kind < 12.5) {
        let u = in.uv.x * 0.5 + 0.5;
        let env_x = smoothstep(0.0, 0.14, u) * smoothstep(1.0, 0.86, u);
        let thread = exp(-in.uv.y * in.uv.y * 22.0) * env_x * 0.18;
        var beads = 0.0;
        for (var k = 0; k < 4; k++) {
            let kf = f32(k);
            let dir_u = select(fract(kf * 0.25 + life * 0.85 + seed), 1.0 - fract(kf * 0.25 + life * 0.85 + seed), (k & 1) == 1);
            let bd = length(vec2<f32>((u - dir_u) * 4.2, in.uv.y));
            beads += smoothstep(0.20, 0.04, bd) * env_x;
        }
        let teal = srgb_to_linear(vec3<f32>(0.32, 0.94, 0.82));
        let warm = srgb_to_linear(vec3<f32>(0.98, 0.86, 0.48));
        let col = mix(teal, warm, smoothstep(0.2, 0.9, beads));
        let a = clamp((thread + beads * 0.30) * fade * 0.72, 0.0, 0.44);
        if (a < 0.004) {
            discard;
        }
        return vec4<f32>(col * a * 0.72, a);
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

    // 11 = Territorial threat standoff directional ripple (quiet whisper)
    if (kind > 10.5 && kind < 11.5) {
        let ang = atan2(p.y, p.x);
        let warp = (fbm2(vec2<f32>(cos(ang), sin(ang)) * 3.0 + vec2<f32>(seed * 0.5, life * 1.2)) - 0.5) * 0.05;
        let arc_mask = smoothstep(-0.10, 0.60, p.x / max(r, 0.001));
        let ring = exp(-pow((r - (0.36 + 0.44 * in.life_pow + warp)) * 20.0, 2.0)) * arc_mask;
        let terr_col = mix(base_col, srgb_to_linear(vec3<f32>(1.00, 0.64, 0.22)), 0.50);
        let a = ring * fade * 0.18;
        if (a < 0.004) {
            discard;
        }
        return vec4<f32>(terr_col * a * 0.72, clamp(a, 0.0, 0.24));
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

    // 8 = Aposematic venom discharge: curling acid-chartreuse & electric-violet mist (no neon ring)
    if (kind > 7.5) {
        let acid = srgb_to_linear(vec3<f32>(0.68, 1.00, 0.18));
        let violet = srgb_to_linear(vec3<f32>(0.92, 0.22, 0.86));
        let n = fbm2(p * 3.8 + vec2<f32>(seed * 1.9 + life * 1.8, -seed * 1.1 + life * 1.3));
        let haze = exp(-r * r * 3.8) * (0.35 + 0.65 * n) * fade * 0.42;
        var stings = 0.0;
        for (var i = 0; i < 6; i++) {
            let fi = f32(i);
            let h1 = hash21(vec2<f32>(fi * 4.13 + seed, 17.3));
            let s_ang = fi * 1.0472 + (h1 - 0.5) * 0.55;
            let s_dist = 0.16 + (0.32 + 0.42 * h1) * in.life_pow;
            let d = length(p - vec2<f32>(cos(s_ang), sin(s_ang)) * s_dist);
            stings += smoothstep(0.085, 0.015, d);
        }
        let swirl = mix(acid, violet, smoothstep(0.35, 0.72, n + r * 0.25));
        let rgb = (swirl * haze + acid * stings * 0.58 * fade);
        let a = clamp(haze + stings * 0.48 * fade, 0.0, 0.68);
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

    // 3 = Speciation / structural breakthrough: quiet non-blooming refractive shimmer
    if (kind > 2.5) {
        let ang = atan2(p.y, p.x);
        let dir = vec2<f32>(cos(ang), sin(ang));
        let warp = fbm2(dir * 2.2 + vec2<f32>(seed * 0.65, life * 1.1)) - 0.5;
        let ring_r = 0.22 + 0.58 * in.life_pow + warp * 0.10;
        let outer_d = (r - ring_r) * 18.0;
        let inner_d = (r - ring_r * 0.78) * 20.0;
        let outer_ripple = exp(-outer_d * outer_d) * (0.78 + 0.22 * warp);
        let inner_ripple = exp(-inner_d * inner_d) * 0.28;
        let irid_srgb = 0.55 + 0.45 * cos(6.2831853 * (ang * 0.15915494 + r * 0.75 - life * 0.55
            + vec3<f32>(0.0, 0.33, 0.67)));
        let irid_col = srgb_to_linear(clamp(irid_srgb, vec3<f32>(0.0), vec3<f32>(1.0)));
        let col = mix(base_col, irid_col, 0.48);
        let a = (outer_ripple * 0.30 + inner_ripple * 0.12) * fade;
        if (a < 0.004) {
            discard;
        }
        return vec4<f32>(col * a * 0.65, clamp(a, 0.0, 0.36));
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
