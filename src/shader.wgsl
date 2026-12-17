// Uniforms for the simulation
struct SimulationUniforms {
    world_size: f32,
    interpolation_factor: f32,
    camera_zoom: f32,
    camera_x: f32,
    camera_y: f32,
    creature_scale: f32, // global creature-size multiplier ("Size" slider)
    color_mode: f32,     // trait lens: 0=lineage hue, 1=speed, 2=health, 3=behaviour
    aspect: f32,         // viewport width / height for isotropic world projection
    time: f32,           // elapsed seconds for organic swimming, tendrils & caustics
    _pad1: f32,
    _pad2: f32,
    _pad3: f32,
};

// Isotropic NDC scale so circles and anatomies stay proportioned on any screen.
fn aspect_scale() -> vec2<f32> {
    let a = max(uniforms.aspect, 0.001);
    return vec2<f32>(min(1.0, 1.0 / a), min(1.0, a));
}

// Lightweight 2D value noise + FBM for swirling bioluminescent plankton clouds.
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

// HSV→RGB for the trait-lens heatmaps.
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

// Cold (blue) → hot (red) ramp for a trait in 0..1.
fn heat(t: f32) -> vec3<f32> {
    return hsv2rgb((1.0 - clamp(t, 0.0, 1.0)) * 0.66, 0.9, 1.0);
}

// Distinct colour per movement style for the "behaviour" lens.
fn style_color(s: f32) -> vec3<f32> {
    if (s > 3.5) { return vec3<f32>(0.24, 1.00, 0.56); } // grazing — emerald medusa
    if (s > 2.5) { return vec3<f32>(1.00, 0.30, 0.36); } // predatory — crimson hunter
    if (s > 1.5) { return vec3<f32>(0.76, 0.42, 1.00); } // solitary — violet radiolarian
    if (s > 0.5) { return vec3<f32>(0.30, 0.72, 1.00); } // flocking — electric cyan minnow
    return vec3<f32>(0.88, 0.84, 0.74);                  // random — warm ivory amoeba
}

@group(0) @binding(0)
var<uniform> uniforms: SimulationUniforms;

struct InstanceInput {
    @location(0) prev_curr_pos: vec4<f32>, // xy = prev_pos, zw = curr_pos
    @location(1) radius_color: vec4<f32>,  // x = radius, yzw = color (rgb)
    @location(2) state: vec4<f32>,         // x=health, y=style id, z=speed gene, w=sense gene
}

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) motion_shape: vec4<f32>, // xy=dir, z=motion(0..1), w=stable seed
    @location(3) state: vec4<f32>,        // x=health, y=style id, z=speed gene, w=sense gene
}

const QUAD_VERTICES: array<vec2<f32>, 6> = array<vec2<f32>, 6>(
    vec2<f32>(-1.0, -1.0),
    vec2<f32>(1.0, -1.0),
    vec2<f32>(-1.0, 1.0),
    vec2<f32>(1.0, -1.0),
    vec2<f32>(1.0, 1.0),
    vec2<f32>(-1.0, 1.0),
);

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

    let radius = instance.radius_color.x;
    let world_size = uniforms.world_size;

    let world_to_screen_x = (world_pos.x + world_size * 0.5) / world_size * 2.0 - 1.0;
    let world_to_screen_y = -((world_pos.y + world_size * 0.5) / world_size * 2.0 - 1.0);
    let screen_pos = vec2<f32>(
        world_to_screen_x + uniforms.camera_x,
        world_to_screen_y + uniforms.camera_y,
    ) * uniforms.camera_zoom * ascale;

    // Generous body presence so distinct living anatomies (jellyfish tendrils,
    // predator fins & whip tails, schooling spines, radiolarian stars) read clearly.
    let norm = radius / world_size * 2.0;
    let screen_radius = clamp(0.0052 + sqrt(max(norm, 0.0)) * 0.23, 0.0085, 0.044)
        * uniforms.camera_zoom * uniforms.creature_scale;

    // Extended quad envelope (2.35x body radius) gives space for flowing tails,
    // tendrils, fins, and sensory bioluminescent halos without clipping.
    let quad_extent = 2.35;
    let quad_size = screen_radius * quad_extent;

    let motion = curr_pos - prev_pos;
    let motion_len = length(motion);
    var motion_dir = vec2<f32>(1.0, 0.0);
    if (motion_len > 0.001) {
        motion_dir = vec2<f32>(motion.x, -motion.y) / motion_len;
    }

    // Genotype-stable seed so silhouettes never jitter on spawns/despawns.
    let seed = fract(
        sin(
            dot(instance.radius_color.yzw, vec3<f32>(12.9898, 78.233, 37.719))
                + instance.state.z * 91.7
                + instance.state.w * 53.3
        ) * 43758.5453
    );

    let lineage = instance.radius_color.yzw;
    let mode = uniforms.color_mode;
    var disp = lineage;
    if (mode > 2.5) {
        disp = style_color(instance.state.y);
    } else if (mode > 1.5) {
        disp = heat(instance.state.x);
    } else if (mode > 0.5) {
        disp = heat(instance.state.z);
    }

    out.position = vec4<f32>(screen_pos + quad_pos * quad_size * ascale, 0.0, 1.0);
    out.color = disp;
    // Scale UV to [-2.35, +2.35] so unit radius 1.0 = organism body rim.
    out.uv = quad_pos * quad_extent;
    out.motion_shape = vec4<f32>(motion_dir, clamp(motion_len * 0.45, 0.0, 1.0), seed);
    out.state = instance.state;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let dir = in.motion_shape.xy;
    let tangent = vec2<f32>(-dir.y, dir.x);
    let motion = in.motion_shape.z;
    let seed = in.motion_shape.w;
    let health = clamp(in.state.x, 0.0, 1.0);
    let style = in.state.y;
    let speed_gene = clamp(in.state.z, 0.0, 1.0);
    let sense_gene = clamp(in.state.w, 0.0, 1.0);

    // Local organism axes: `along` points forward (+head, -tail), `across` is lateral.
    let along = dot(in.uv, dir);
    let across = dot(in.uv, tangent);
    let t = uniforms.time;
    let phase = t * (2.2 + speed_gene * 3.0 + motion * 2.8) + seed * 6.28318;
    let heartbeat = 0.88 + 0.12 * sin(t * (2.0 + health * 1.8) + seed * 12.56);

    // Vivid HDR base colour scaled by vitality so healthy life blooms softly.
    let vitality = (0.36 + health * 1.18) * heartbeat;
    let vivid = pow(max(in.color, vec3<f32>(0.002)), vec3<f32>(0.78)) * vitality;
    let rim_tint = mix(vivid, vec3<f32>(0.85, 0.97, 1.0), 0.48);

    var body = 0.0;
    var membrane = 0.0;
    var core_glow = 0.0;
    var appendage = 0.0;
    var accent_rgb = vec3<f32>(0.0);

    if (style > 3.5) {
        // --- 4: GRAZING — Pulsing Bioluminescent Jellyfish (Medusa) ---
        let contract = sin(phase * 0.85) * 0.14;
        let bell_w = 0.94 - contract;
        let bell_h = 0.72 + contract * 0.6;
        // Dome bell sitting slightly forward; flat/scalloped underside near along = -0.15
        let bp = vec2<f32>((along - 0.12) / bell_h, across / bell_w);
        let bell_r = length(bp);
        let dome_cut = smoothstep(-0.32, 0.15, along + 0.10 * cos(across * 5.0));
        body = smoothstep(1.04, 0.56, bell_r) * dome_cut;
        membrane = (smoothstep(1.08, 0.84, bell_r) - smoothstep(0.84, 0.55, bell_r)) * dome_cut;
        // Translucent glowing radial canals inside the bell
        let radial = pow(0.5 + 0.5 * cos(atan2(bp.y, bp.x) * 6.0), 3.0);
        core_glow = smoothstep(0.76, 0.05, bell_r) * (0.45 + 0.55 * radial) * dome_cut;

        // 3 flowing bioluminescent tendrils trailing smoothly behind the bell
        let tail_mask = smoothstep(0.05, -0.25, along) * smoothstep(-2.15, -0.35, along);
        let wave_amp = 0.14 + 0.12 * motion;
        for (var ti = -1; ti <= 1; ti = ti + 1) {
            let fi = f32(ti);
            let sway = sin(along * 3.8 + phase * 1.15 + fi * 1.3) * wave_amp * (-along);
            let td = abs(across - fi * 0.28 - sway);
            let width = mix(0.09, 0.03, clamp(-along * 0.5, 0.0, 1.0));
            appendage += smoothstep(width, 0.0, td) * tail_mask * (0.72 - abs(fi) * 0.18);
        }
        accent_rgb = mix(vivid, vec3<f32>(0.55, 1.0, 0.88), 0.35) * core_glow * 0.65;
    } else if (style > 2.5) {
        // --- 3: PREDATORY — Finned Abyssal Leviathan Dart with Whip Tail ---
        let streamline = clamp(0.45 + speed_gene * 0.55, 0.0, 1.0);
        let sway = sin(phase * 1.45 - along * 3.6) * 0.085 * (0.35 + motion) * smoothstep(0.3, -1.2, along);
        let lat = across + sway;
        // Sharp hydrodynamic dart body
        let taper = 1.0 - 0.52 * smoothstep(-0.1, 1.05, along) * streamline;
        let torso_w = max(0.56 * taper, 0.14);
        let torso_d = length(vec2<f32>((along - 0.10) / 1.08, lat / torso_w));
        body = smoothstep(1.02, 0.52, torso_d);
        membrane = smoothstep(1.06, 0.80, torso_d) - smoothstep(0.80, 0.48, torso_d);

        // Swept-back translucent pectoral manta fins
        let fin_along = along + 0.12 + abs(lat) * 0.58;
        let fin_mask = smoothstep(0.35, 0.05, fin_along) * smoothstep(-0.55, -0.10, fin_along)
            * smoothstep(1.25, 0.35, abs(lat));
        let fin = fin_mask * smoothstep(0.28, 0.02, abs(fin_along + 0.14));

        // Whip tail streaming behind (-0.6 to -2.1)
        let whip_sway = sin(along * 4.8 + phase * 1.85) * (0.16 + 0.14 * motion) * clamp(-along - 0.4, 0.0, 1.6);
        let whip_d = abs(across - whip_sway);
        let whip_w = mix(0.14, 0.022, clamp((-along - 0.55) / 1.5, 0.0, 1.0));
        let whip = smoothstep(whip_w, 0.0, whip_d)
            * smoothstep(-0.45, -0.75, along)
            * smoothstep(-2.15, -0.85, along);
        appendage = clamp(fin * 0.72 + whip * 0.92, 0.0, 1.0);

        // Fierce amber-gold dual eyespots / predatory prow core
        let eye_l = smoothstep(0.16, 0.0, length(vec2<f32>(along - 0.48, lat - 0.14)));
        let eye_r = smoothstep(0.16, 0.0, length(vec2<f32>(along - 0.48, lat + 0.14)));
        let prow = smoothstep(0.55, 0.0, length(vec2<f32>(along - 0.25, lat * 1.4)));
        core_glow = prow * 0.65;
        accent_rgb = vec3<f32>(1.35, 0.92, 0.42) * (eye_l + eye_r) * 1.15;
    } else if (style > 1.5) {
        // --- 2: SOLITARY — Crystalline Rotating Radiolarian Star ---
        let spin = t * (0.55 + speed_gene * 0.5) * select(-1.0, 1.0, seed > 0.5);
        let ca = cos(spin);
        let sa = sin(spin);
        let rp = vec2<f32>(along * ca - across * sa, along * sa + across * ca);
        let r = length(rp);
        let ang = atan2(rp.y, rp.x);
        let spikes = 7.0;
        let ray = pow(max(0.0, cos(ang * spikes + seed * 6.28318)), 4.0);
        let star_r = 0.66 + 0.62 * ray * (0.85 + 0.15 * sin(phase));
        let dist = r / star_r;
        body = smoothstep(1.04, 0.54, dist);
        membrane = smoothstep(1.08, 0.80, dist) - smoothstep(0.80, 0.45, dist);
        // Glowing outer spine tips
        let tips = ray * smoothstep(0.55, 0.95, r) * smoothstep(1.55, 0.95, r);
        appendage = tips * 0.85;
        // Suspended jewel-bright central glass sphere
        core_glow = smoothstep(0.46, 0.0, r);
        accent_rgb = mix(vec3<f32>(1.0, 0.94, 1.0), vivid, 0.35) * core_glow * 0.9;
    } else if (style > 0.5) {
        // --- 1: FLOCKING — Neon Glass Minnow with Glowing Spine & Tail Fin ---
        let swim = sin(phase * 1.5 - along * 3.2) * 0.095 * (0.3 + motion) * smoothstep(0.35, -1.1, along);
        let lat = across + swim;
        let width = mix(0.64, 0.44, speed_gene) * (1.0 - 0.36 * smoothstep(0.0, 0.95, along));
        let d = length(vec2<f32>((along - 0.06) / 1.02, lat / max(width, 0.18)));
        body = smoothstep(1.04, 0.56, d);
        membrane = smoothstep(1.08, 0.82, d) - smoothstep(0.82, 0.52, d);

        // Glowing iridescent dorsal spine stripe
        let spine = exp(-abs(lat) * 9.5) * smoothstep(-0.85, -0.2, along) * smoothstep(0.85, 0.25, along);
        core_glow = spine * 0.85;

        // Fluttering forked caudal tail fin behind (-0.75 to -1.75)
        let tail_x = -along - 0.72;
        let tail_spread = clamp(tail_x * 0.55, 0.05, 0.58);
        let lobe_a = smoothstep(0.16, 0.02, abs(lat - tail_spread * 0.65));
        let lobe_b = smoothstep(0.16, 0.02, abs(lat + tail_spread * 0.65));
        let tail_len = smoothstep(0.0, 0.22, tail_x) * smoothstep(1.05, 0.25, tail_x);
        appendage = clamp((lobe_a + lobe_b) * tail_len * 0.85, 0.0, 1.0);
        accent_rgb = mix(vivid, vec3<f32>(0.78, 0.98, 1.0), 0.55) * spine * 0.65;
    } else {
        // --- 0: RANDOM — Translucent Morphing Amoeba with Organelles ---
        let ang = atan2(across, along);
        let morph =
            sin(ang * 3.0 + phase * 0.65 + seed * 6.28) * 0.14 +
            sin(ang * 5.0 - phase * 0.45 + seed * 11.3) * 0.08;
        let dist = length(vec2<f32>(along, across)) / (0.88 + morph);
        body = smoothstep(1.04, 0.56, dist);
        membrane = smoothstep(1.08, 0.82, dist) - smoothstep(0.82, 0.50, dist);
        // Drifting nucleus + two glowing cytoplasmic vacuoles
        let nuc_pos = vec2<f32>(cos(phase * 0.35 + seed * 6.28), sin(phase * 0.35 + seed * 6.28)) * 0.20;
        let nuc = smoothstep(0.32, 0.0, length(vec2<f32>(along, across) - nuc_pos));
        let vac1 = smoothstep(0.16, 0.0, length(vec2<f32>(along, across) + nuc_pos * 1.4));
        core_glow = nuc * 0.75 + vac1 * 0.45;
        // Subtle cilia shimmer rim
        appendage = membrane * (0.45 + 0.45 * sin(ang * 14.0 + phase * 1.5)) * 0.5;
        accent_rgb = vec3<f32>(1.0, 0.96, 0.86) * (nuc * 0.35 + vac1 * 0.22);
    }

    // Sensory bioluminescent aura widened by the sense_radius gene.
    let radial_d = length(in.uv) / (1.35 + sense_gene * 0.55);
    let halo = pow(max(0.0, 1.0 - radial_d), 2.8) * (0.28 + sense_gene * 0.45);

    // Subtle specular glass wetness highlight near the front-top of the organism.
    let spec = smoothstep(0.34, 0.0, length(vec2<f32>(along - 0.24, across + 0.18))) * body * 0.32;

    // Combine translucent glass-jelly interior + glowing Fresnel membrane + appendages.
    let interior = vivid * (body * 0.58 + core_glow * 0.78 + halo * 0.42);
    let rim = rim_tint * (membrane * 0.95 + appendage * 0.72);
    let rgb = interior + rim + accent_rgb + vec3<f32>(1.0, 0.98, 0.92) * spec;

    let shape_alpha = clamp(body * 0.88 + membrane * 0.7 + appendage * 0.65 + halo * 0.22, 0.0, 1.0);
    let alpha = shape_alpha * (0.38 + health * 0.58);
    if (alpha < 0.004) {
        discard;
    }

    return vec4<f32>(rgb, alpha);
}

// ---------------------------------------------------------------------------
// Food patches: swirling bioluminescent plankton / algae nebulae with
// multi-octave animated FBM tendrils and microscopic spore glints.
// ---------------------------------------------------------------------------

struct FoodInstance {
    @location(0) data: vec4<f32>, // x, y, radius, intensity fraction (0..1)
}

struct FoodVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) intensity: f32,
    @location(2) seed: f32,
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
    let world_size = uniforms.world_size;

    let world_to_screen_x = (world_pos.x + world_size * 0.5) / world_size * 2.0 - 1.0;
    let world_to_screen_y = -((world_pos.y + world_size * 0.5) / world_size * 2.0 - 1.0);
    let screen_pos = vec2<f32>(
        world_to_screen_x + uniforms.camera_x,
        world_to_screen_y + uniforms.camera_y,
    ) * uniforms.camera_zoom * ascale;

    let screen_radius =
        radius / world_size * 2.0 * uniforms.camera_zoom * (0.42 + 0.58 * instance.data.w);

    out.position = vec4<f32>(screen_pos + quad_pos * screen_radius * ascale, 0.0, 1.0);
    out.uv = quad_pos;
    out.intensity = instance.data.w;
    // Smooth, slowly varying phase per patch (no chaotic hash jump during grazing).
    out.seed = fract(radius * 0.137 + sin(world_pos.x * 0.017 + world_pos.y * 0.023) * 0.5 + 0.5);
    return out;
}

@fragment
fn food_fs(in: FoodVertexOutput) -> @location(0) vec4<f32> {
    let intensity = in.intensity;
    let t = uniforms.time * 0.24;
    let p = in.uv;
    let r = length(p);
    if (r >= 0.99) {
        discard;
    }

    // Slow swirling domain-warped FBM gives the cloud living oceanic filaments.
    let swirl_ang = (1.0 - r) * 1.15 + t * 0.55 + in.seed * 6.28318;
    let ca = cos(swirl_ang * 0.35);
    let sa = sin(swirl_ang * 0.35);
    let sp = vec2<f32>(p.x * ca - p.y * sa, p.x * sa + p.y * ca);
    let n1 = fbm2(sp * 3.2 + vec2<f32>(in.seed * 9.0 + t * 0.6, -t * 0.45));
    let n2 = fbm2(sp * 5.8 + vec2<f32>(n1 * 1.6 - t * 0.4, n1 * 1.4 + t * 0.5));

    // Keep the organic boundary strictly inside the inscribed circle (<= 0.92)
    // and apply a smooth outer mask so the cloud never touches the square quad edge.
    let edge_wobble = 0.72 + 0.20 * n1;
    let radial_mask = smoothstep(0.98, 0.72, r);
    let falloff = max(0.0, 1.0 - r / edge_wobble) * radial_mask;
    let cloud = falloff * falloff * (0.48 + 0.85 * n2);
    let core = pow(falloff, 3.4) * (0.65 + 0.55 * n1);

    // Subtle microscopic bioluminescent plankton spores twinkling inside lush clouds.
    let spore_cell = floor(sp * 11.0 + vec2<f32>(in.seed * 17.0, 0.0));
    let spore_rnd = hash21(spore_cell);
    let spore_f = fract(sp * 11.0 + vec2<f32>(in.seed * 17.0, 0.0)) - 0.5;
    let spore_d = length(spore_f - (vec2<f32>(spore_rnd, fract(spore_rnd * 13.7)) - 0.5) * 0.5);
    let spore_twinkle = 0.5 + 0.5 * sin(uniforms.time * 2.2 + spore_rnd * 19.0);
    let spores = step(0.80, spore_rnd) * smoothstep(0.18, 0.0, spore_d) * falloff * radial_mask * spore_twinkle;

    // Lush emerald-turquoise reef glow; grazed patches cool to deep abyssal teal.
    let lush = vec3<f32>(0.14, 0.78, 0.54);
    let gold_core = vec3<f32>(0.42, 0.96, 0.68);
    let spent = vec3<f32>(0.04, 0.16, 0.24);
    let tint = mix(spent, lush, intensity);

    let field = (cloud * 0.36 + core * 0.68) * intensity;
    let rgb = tint * field + gold_core * (core * 0.26 + spores * 0.55) * intensity;

    return vec4<f32>(rgb, cloud * intensity);
}

// ---------------------------------------------------------------------------
// Transient effects: luminous double-harmonic expanding underwater shockwaves.
// ---------------------------------------------------------------------------

struct EffectInstance {
    @location(0) a: vec4<f32>, // x, y, base_radius, life (0..1)
    @location(1) b: vec2<f32>, // life_step, kind (0=predation, 1=bloom, 2=cull)
}

struct EffectVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) life: f32,
    @location(2) kind: f32,
}

@vertex
fn effect_vs(
    instance: EffectInstance,
    @builtin(vertex_index) vertex_index: u32,
) -> EffectVertexOutput {
    var out: EffectVertexOutput;

    let quad_pos = QUAD_VERTICES[vertex_index];
    let ascale = aspect_scale();
    let world_pos = instance.a.xy;
    let base_radius = instance.a.z;
    let life = clamp(instance.a.w + uniforms.interpolation_factor * instance.b.x, 0.0, 1.0);
    let world_size = uniforms.world_size;

    let world_to_screen_x = (world_pos.x + world_size * 0.5) / world_size * 2.0 - 1.0;
    let world_to_screen_y = -((world_pos.y + world_size * 0.5) / world_size * 2.0 - 1.0);
    let screen_pos = vec2<f32>(
        world_to_screen_x + uniforms.camera_x,
        world_to_screen_y + uniforms.camera_y,
    ) * uniforms.camera_zoom * ascale;

    let screen_radius = base_radius / world_size * 2.0 * uniforms.camera_zoom;

    out.position = vec4<f32>(screen_pos + quad_pos * screen_radius * ascale, 0.0, 1.0);
    out.uv = quad_pos;
    out.life = life;
    out.kind = instance.b.y;
    return out;
}

@fragment
fn effect_fs(in: EffectVertexOutput) -> @location(0) vec4<f32> {
    let d = length(in.uv);
    if (d >= 0.99) {
        discard;
    }
    let life = in.life;
    // Keep expanding rings strictly inside the inscribed circle with a smooth
    // radial envelope so they never clip against the square quad edges.
    let ring_r = life * 0.76;
    let thickness = 0.065 + 0.085 * life;
    let primary = exp(-pow((d - ring_r) / thickness, 2.0));
    let echo = exp(-pow((d - ring_r * 0.66) / (thickness * 0.8), 2.0)) * 0.35;
    let edge_mask = smoothstep(0.98, 0.78, d);
    let fade = pow(1.0 - life, 1.6);
    let intensity = (primary + echo) * fade * edge_mask;

    var col = vec3<f32>(1.0, 0.82, 0.44); // predation: warm golden spark
    var bright = 0.52;
    if (in.kind > 1.5) {
        col = vec3<f32>(1.0, 0.34, 0.46); // cull: crimson tidal wave
        bright = 1.6;
    } else if (in.kind > 0.5) {
        col = vec3<f32>(0.42, 1.0, 0.72); // bloom/seed: bioluminescent aqua-green
        bright = 1.45;
    }

    let rgb = col * intensity * bright;
    return vec4<f32>(rgb, intensity);
}

// ---------------------------------------------------------------------------
// Marine snow: subtle bioluminescent plankton motes drawn purely from
// instance_index (zero vertex buffer) and advected along the same
// divergence-free curl current as the simulation.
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

    let world_to_screen_x = (world_pos.x + uniforms.world_size * 0.5) / uniforms.world_size * 2.0 - 1.0;
    let world_to_screen_y = -((world_pos.y + uniforms.world_size * 0.5) / uniforms.world_size * 2.0 - 1.0);
    let screen_pos = vec2<f32>(
        world_to_screen_x + uniforms.camera_x,
        world_to_screen_y + uniforms.camera_y,
    ) * uniforms.camera_zoom * ascale;

    let screen_radius = (0.0022 + size_var * 0.0026) * uniforms.camera_zoom;
    let twinkle = 0.72 + 0.28 * sin(uniforms.time * (1.2 + size_var * 1.4) + seed * 6.28318);

    out.position = vec4<f32>(screen_pos + quad_pos * screen_radius * ascale, 0.0, 1.0);
    out.uv = quad_pos;
    out.alpha = life_fade * twinkle;
    out.tint = seed;
    return out;
}

@fragment
fn mote_fs(in: MoteVertexOutput) -> @location(0) vec4<f32> {
    let soft = pow(max(0.0, 1.0 - length(in.uv)), 2.4);
    let col = mix(vec3<f32>(0.22, 0.52, 0.88), vec3<f32>(0.24, 0.78, 0.72), in.tint);
    let intensity = soft * in.alpha * 0.28;
    return vec4<f32>(col * intensity, intensity);
}
