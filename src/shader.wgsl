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
    time: f32,           // elapsed seconds for subtle swimming & food shimmer
    _pad1: f32,
    _pad2: f32,
    _pad3: f32,
};

// Isotropic NDC scale so circles and teardrops stay round on any aspect ratio
// (widescreen, square, or portrait mobile).
fn aspect_scale() -> vec2<f32> {
    let a = max(uniforms.aspect, 0.001);
    return vec2<f32>(min(1.0, 1.0 / a), min(1.0, a));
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
    if (s > 3.5) { return vec3<f32>(0.30, 1.00, 0.45); } // grazing — green
    if (s > 2.5) { return vec3<f32>(1.00, 0.32, 0.32); } // predatory — red
    if (s > 1.5) { return vec3<f32>(0.72, 0.42, 1.00); } // solitary — purple
    if (s > 0.5) { return vec3<f32>(0.34, 0.62, 1.00); } // flocking — blue
    return vec3<f32>(0.78, 0.78, 0.82);                  // random — grey
}

@group(0) @binding(0)
var<uniform> uniforms: SimulationUniforms;

// Instance data: prev_pos (xy), curr_pos (xy), radius, color (rgb), and per-
// creature state (health + movement-style id) so the look reflects what the
// organism is *doing* and how it's faring.
struct InstanceInput {
    @location(0) prev_curr_pos: vec4<f32>, // xy = prev_pos, zw = curr_pos
    @location(1) radius_color: vec4<f32>, // x = radius, yzw = color (rgb)
    @location(2) state: vec4<f32>, // x=health(0..1), y=style id(0..4), z=speed gene(0..1), w=sense gene(0..1)
}

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) motion_shape: vec4<f32>,
    @location(3) state: vec4<f32>, // x=health, y=style id, z=speed gene, w=sense gene
}

// Quad vertices (generated in shader)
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

    // GPU Interpolation
    let prev_pos = instance.prev_curr_pos.xy;
    let curr_pos = instance.prev_curr_pos.zw;
    let world_pos = mix(prev_pos, curr_pos, uniforms.interpolation_factor);

    let radius = instance.radius_color.x;
    let world_size = uniforms.world_size;

    // GPU Coordinate Transformation (world -> isotropic NDC)
    let world_to_screen_x = (world_pos.x + world_size / 2.0) / world_size * 2.0 - 1.0;
    let world_to_screen_y = -((world_pos.y + world_size / 2.0) / world_size * 2.0 - 1.0);

    // Apply camera transformation (pan and zoom) with isotropic aspect scale
    let screen_pos = vec2<f32>(
        world_to_screen_x + uniforms.camera_x,
        world_to_screen_y + uniforms.camera_y,
    ) * uniforms.camera_zoom * ascale;

    // Restore real size variation: a sqrt mapping spreads the [min,max] radius
    // range across a visible on-screen span so a giant predator dwarfs a runt,
    // while the clamp keeps dense clusters legible. Alpha-blended soft bodies
    // (not additive) stop overlaps from blowing out.
    let norm = radius / world_size * 2.0;
    let screen_radius = clamp(0.0034 + sqrt(max(norm, 0.0)) * 0.16, 0.005, 0.03)
        * uniforms.camera_zoom * uniforms.creature_scale;

    // A soft halo margin around the body; the bloom pass turns it into a
    // bioluminescent bleed for healthy creatures.
    let glow_extension = screen_radius * 0.9;
    let quad_size = screen_radius + glow_extension;

    let motion = curr_pos - prev_pos;
    let motion_len = length(motion);
    var motion_dir = vec2<f32>(1.0, 0.0);
    if (motion_len > 0.001) {
        motion_dir = vec2<f32>(motion.x, -motion.y) / motion_len;
    }
    // Stable per-genotype visual seed (independent of instance_index so spawns
    // and despawns never cause 1-frame silhouette jitter).
    let seed = fract(
        sin(
            dot(instance.radius_color.yzw, vec3<f32>(12.9898, 78.233, 37.719))
                + instance.state.z * 91.7
                + instance.state.w * 53.3
        ) * 43758.5453
    );

    // Trait lens: recolour by a chosen trait so selection is visible at a glance.
    // 0 = lineage hue (the genetic colour), 1 = speed gene, 2 = health, 3 = style.
    let lineage = instance.radius_color.yzw;
    let mode = uniforms.color_mode;
    var disp = lineage;
    if (mode > 2.5) {
        disp = style_color(instance.state.y);
    } else if (mode > 1.5) {
        disp = heat(instance.state.x); // health
    } else if (mode > 0.5) {
        disp = heat(instance.state.z); // speed gene
    }

    out.position = vec4<f32>(screen_pos + quad_pos * quad_size * ascale, 0.0, 1.0);
    out.color = disp;
    out.uv = quad_pos;  // -1 to 1 range
    out.motion_shape = vec4<f32>(motion_dir, clamp(motion_len * 0.4, 0.0, 1.0), seed);
    out.state = instance.state;

    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let dir = in.motion_shape.xy;
    let tangent = vec2<f32>(-dir.y, dir.x);
    let motion = in.motion_shape.z;          // 0..1 movement speed this frame
    let seed = in.motion_shape.w;
    let health = clamp(in.state.x, 0.0, 1.0);
    let style = in.state.y;
    let speed_gene = clamp(in.state.z, 0.0, 1.0);
    let sense_gene = clamp(in.state.w, 0.0, 1.0);

    // Body axes: along the motion vector, and across it.
    let along = dot(in.uv, dir);
    let across = dot(in.uv, tangent);

    // Streamlining: a fast genotype (and fast motion) narrows the body into a
    // dart; a slow one stays round. Width only ever shrinks, so the silhouette
    // stays inside the quad. This makes the speed gene visible as form.
    let streamline = clamp(speed_gene * 0.75 + motion * 0.25, 0.0, 1.0);
    var width = mix(1.0, 0.55, streamline);

    // Archetype by movement style — each behaviour gets its own body plan, so
    // speciation reads as visibly different creatures, not just colours:
    //   grazer = round & soft, predator = sharp dart, solitary = spiky star,
    //   flocker = streamlined, random = neutral.
    var spike_freq = 4.0;
    var spike_amp = 0.07;
    if (style > 3.5) {            // Grazing
        width = mix(width, 1.0, 0.6);
        spike_amp = 0.03;
    } else if (style > 2.5) {     // Predatory
        width = width * 0.82;
        spike_freq = 3.0;
        spike_amp = 0.05;
    } else if (style > 1.5) {     // Solitary
        spike_freq = 7.0;
        spike_amp = 0.20;
    } else if (style > 0.5) {     // Flocking
        width = width * 0.9;
        spike_freq = 5.0;
        spike_amp = 0.06;
    }

    // Teardrop + gentle swimming undulation along the body axis so moving
    // creatures subtly wiggle as they propel themselves.
    let swim_phase = uniforms.time * (1.8 + speed_gene * 2.8 + motion * 2.5) + seed * 6.28318;
    let tail_wave = sin(swim_phase - along * 4.5) * 0.065 * motion * smoothstep(0.2, -0.7, along);
    let taper = 1.0 - 0.35 * smoothstep(0.0, 0.9, along) * streamline;
    let eff_width = max(width * taper, 0.22);
    let shaped = vec2<f32>(along, (across + tail_wave) / eff_width);

    let angle = atan2(shaped.y, shaped.x);
    let breathe = uniforms.time * (1.1 + speed_gene * 1.4);
    let wobble =
        sin(angle * spike_freq + seed * 6.28318 + breathe) * spike_amp +
        sin(angle * (spike_freq + 2.0) - seed * 9.1 - breathe * 0.7) * spike_amp * 0.5;
    // Start spiky shapes from a smaller base so their points fit the quad.
    let base = 0.92 - spike_amp;
    let dist = length(shaped) / max(0.6, base + wobble);

    let body = smoothstep(1.04, 0.60, dist);
    let soft_edge = smoothstep(1.10, 0.84, dist);
    let inner = smoothstep(0.74, 0.12, dist);
    // Bioluminescent halo, widened for far-sighted (high-sense) genotypes so a
    // keen perceiver wears a visible aura — the sense gene made visible.
    let halo = pow(max(0.0, 1.0 - dist), 2.3) * (0.65 + sense_gene * 0.8);

    let nucleus_offset = vec2<f32>(cos(seed * 6.28318), sin(seed * 6.28318)) * 0.18;
    let nucleus = smoothstep(0.26, 0.0, length(shaped - nucleus_offset));
    let highlight_offset = vec2<f32>(-0.22, -0.28) + nucleus_offset * 0.28;
    let highlight = smoothstep(0.32, 0.0, length(shaped - highlight_offset));

    // Vitality drives luminance: a thriving cell glows brightly (and blooms), a
    // starving one dims to a faint ember. Newborns spawn at low energy and
    // brighten as they feed; the dying fade toward dark.
    let vitality = 0.34 + health * 1.02;
    // Predators (style id 3) carry a hotter, tighter nucleus — a hungry glint.
    let is_pred = step(2.5, style) * step(style, 3.5);

    let vivid = pow(max(in.color, vec3<f32>(0.001)), vec3<f32>(0.80)) * vitality;
    let cytoplasm = vivid * (body * 0.86 + inner * 0.50 + halo * 0.55);
    let membrane = mix(vivid, vec3<f32>(0.9, 0.98, 1.0), 0.40) * soft_edge * 0.42;
    let nucleus_tint = mix(vec3<f32>(0.12, 0.16, 0.22), vec3<f32>(1.0, 0.86, 0.6), is_pred);
    let nucleus_rgb = mix(vivid, nucleus_tint, 0.30) * nucleus * (0.28 + is_pred * 0.55);
    let highlight_rgb = vec3<f32>(1.0, 0.96, 0.84) * highlight * 0.26;
    let rgb = cytoplasm + membrane + nucleus_rgb + highlight_rgb;

    // Fade the whole organism with vitality so the dying dissolve into the dark.
    let alpha = body * (0.45 + health * 0.5);

    return vec4<f32>(rgb, alpha);
}

// ---------------------------------------------------------------------------
// Food patches: a separate instanced draw of large, soft, dim teal blobs into
// the HDR scene BEFORE the creatures, so the viewer reads the food structure as
// ambient nourishment. Low brightness keeps it from competing with the bloom,
// and it shares the same world→screen + camera transform as the creatures.
// ---------------------------------------------------------------------------

struct FoodInstance {
    // x = world x, y = world y, z = radius (world units), w = intensity fraction (0..1)
    @location(0) data: vec4<f32>,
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

    let world_to_screen_x = (world_pos.x + world_size / 2.0) / world_size * 2.0 - 1.0;
    let world_to_screen_y = -((world_pos.y + world_size / 2.0) / world_size * 2.0 - 1.0);
    let screen_pos = vec2<f32>(
        world_to_screen_x + uniforms.camera_x,
        world_to_screen_y + uniforms.camera_y,
    ) * uniforms.camera_zoom * ascale;

    // Shrink the rendered radius as a patch is grazed down (data.w = intensity
    // fraction), so consumed food visibly shrinks rather than only dimming.
    let screen_radius =
        radius / world_size * 2.0 * uniforms.camera_zoom * (0.4 + 0.6 * instance.data.w);

    out.position = vec4<f32>(screen_pos + quad_pos * screen_radius * ascale, 0.0, 1.0);
    out.uv = quad_pos;
    out.intensity = instance.data.w;
    // Stable per-patch seed from initial radius so drifting patches never jump.
    out.seed = fract(sin(radius * 37.719 + instance.data.w * 0.01) * 43758.5453);
    return out;
}

@fragment
fn food_fs(in: FoodVertexOutput) -> @location(0) vec4<f32> {
    let intensity = in.intensity; // 0..1 fraction of the patch's capacity
    let angle = atan2(in.uv.y, in.uv.x);
    let t = uniforms.time * 0.42;
    // Low-frequency organic wobble + gentle plankton shimmer so the field reads
    // as a living bioluminescent nutrient bloom rather than a static disc.
    let wobble =
        sin(angle * 3.0 + in.seed * 6.28318 + t) * 0.065 +
        sin(angle * 5.0 - in.seed * 11.0 - t * 0.7) * 0.035;
    let dist = length(in.uv) / (1.0 + wobble);

    let glow = max(0.0, 1.0 - dist);
    let soft = glow * glow;       // broad soft halo
    let core = pow(glow, 4.0);    // tight inner core that blooms when rich
    let shimmer = 0.93 + 0.07 * sin(uniforms.time * 1.15 + in.seed * 6.28318 + dist * 3.0);

    // Lush patches glow warm green-gold; grazed-out ones cool to a faint teal, so
    // a glance tells you which fields are feeding the swarm and which are spent.
    let lush = vec3<f32>(0.24, 0.86, 0.42);
    let spent = vec3<f32>(0.05, 0.20, 0.24);
    let tint = mix(spent, lush, intensity);

    // Scale the WHOLE field by intensity (not just the core) so a grazed patch
    // fades overall — you can watch food being eaten and dropped food vanish. A
    // full patch's core still pushes past the bloom threshold (a luminous
    // feeding ground); a depleted one cools and dims to almost nothing.
    let field = (soft * 0.5 + core * 1.05) * intensity * shimmer;
    let rgb = tint * field;

    return vec4<f32>(rgb, soft);
}

// ---------------------------------------------------------------------------
// Transient effects: expanding glowing rings for predation flashes (kind 0),
// bloom/seed bursts (kind 1), and cull shockwaves (kind 2). Drawn additively
// into the HDR scene AFTER the creatures so they read as flashes on top. The
// ring animation is interpolated between sim ticks via the shared
// interpolation_factor, so it stays smooth even though effects age at the
// (slower) tick rate.
// ---------------------------------------------------------------------------

struct EffectInstance {
    // x = world x, y = world y, z = base radius (world), w = life (age/max_age, 0..1)
    @location(0) a: vec4<f32>,
    // x = life_step (1/max_age), y = kind (0..2)
    @location(1) b: vec2<f32>,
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
    // Interpolate life between ticks for a smooth 60fps expansion.
    let life = clamp(instance.a.w + uniforms.interpolation_factor * instance.b.x, 0.0, 1.0);
    let world_size = uniforms.world_size;

    let world_to_screen_x = (world_pos.x + world_size / 2.0) / world_size * 2.0 - 1.0;
    let world_to_screen_y = -((world_pos.y + world_size / 2.0) / world_size * 2.0 - 1.0);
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
    let life = in.life;
    // A ring expanding from centre to rim over its life, widening as it goes.
    let r = life;
    let thickness = 0.10 + 0.12 * life;
    let ring = exp(-pow((d - r) / thickness, 2.0));
    // Dissolve as it reaches the rim.
    let fade = pow(1.0 - life, 1.5);
    let intensity = ring * fade;

    // Colour and intensity by kind. Predation flashes fire on every kill, so they
    // are kept small and subtle (a gentle spark); bloom bursts and cull
    // shockwaves are deliberate user/world events, so they stay bold.
    var col = vec3<f32>(1.0, 0.85, 0.5); // predation: warm gold
    var bright = 0.45;
    if (in.kind > 1.5) {
        col = vec3<f32>(1.0, 0.4, 0.45); // cull: alarm red
        bright = 1.7;
    } else if (in.kind > 0.5) {
        col = vec3<f32>(0.5, 1.0, 0.6); // bloom/seed: life green
        bright = 1.5;
    }

    let rgb = col * intensity * bright;
    return vec4<f32>(rgb, intensity);
}

// ---------------------------------------------------------------------------
// Marine snow: subtle bioluminescent plankton motes drawn purely from
// instance_index (zero vertex buffer) and advected along the same
// divergence-free curl current as the simulation, making the ocean eddies
// quietly visible without competing with the creatures or bloom.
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

    // Quasirandom R2 distribution across [-0.5, 0.5]^2 so motes space evenly.
    let idx = f32(instance_index) + 1.0;
    let bx = fract(idx * 0.7548776662) - 0.5;
    let by = fract(idx * 0.5698402910) - 0.5;
    let seed = fract(idx * 0.3819660113);
    let size_var = fract(idx * 0.6180339887);

    // Local curl-noise current tangent (matches ocean_current in forces.rs).
    let phase = uniforms.time * 0.10;
    let nx = bx * 6.2831853;
    let ny = by * 6.2831853;
    let u = -(sin(nx + phase) * sin(ny - phase * 0.73 - 1.3))
        - 0.45 * cos(2.0 * nx - ny + phase * 0.51 + 2.7);
    let v = -(cos(nx + phase) * cos(ny - phase * 0.73 - 1.3))
        - 0.90 * cos(2.0 * nx - ny + phase * 0.51 + 2.7);

    // Smooth lifecycle fade so motes glide along the eddy and dissolve with no pop.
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

    let screen_radius = (0.0020 + size_var * 0.0024) * uniforms.camera_zoom;
    let twinkle = 0.75 + 0.25 * sin(uniforms.time * (1.2 + size_var * 1.4) + seed * 6.28318);

    out.position = vec4<f32>(screen_pos + quad_pos * screen_radius * ascale, 0.0, 1.0);
    out.uv = quad_pos;
    out.alpha = life_fade * twinkle;
    out.tint = seed;
    return out;
}

@fragment
fn mote_fs(in: MoteVertexOutput) -> @location(0) vec4<f32> {
    let soft = pow(max(0.0, 1.0 - length(in.uv)), 2.2);
    let col = mix(vec3<f32>(0.24, 0.48, 0.80), vec3<f32>(0.24, 0.72, 0.68), in.tint);
    let intensity = soft * in.alpha * 0.22;
    return vec4<f32>(col * intensity, intensity);
}
