// Cinema-grade HDR post-processing with world-space reprojected wake trails:
//   1. `fade_trails` — reproject previous half-res wake buffer by camera delta
//      with divergence-free curl advection and gentle water diffusion so wakes
//      swirl organically in world space instead of straight laser darts.
//   2. `composite_trails` — additive composite of soft wakes into freshly cleared
//      HDR scene underneath crisp full-res organisms.
//   3. 5-tap Karis-averaged soft-knee bright-pass (Full → 1/2) + 5-tap Gaussian H/V
//   4. 9-tap Jimenez radial tent downsample (1/2 → 1/4) + 5-tap Gaussian H/V
//   5. 9-tap radial tent downsample (1/4 → 1/8) for airy wide atmosphere
//   6. Multi-scale bloom combine + Punchy AgX filmic tonemap (shadow-preserving
//      linear decode & saturation) + monochrome optical micro-grain + dither.

struct PostParams {
    // a = (bloom_strength, trail_persistence, exposure, time)
    a: vec4<f32>,
    // b = (encode_srgb, zoom_ratio, shift_ndc_x, shift_ndc_y)
    b: vec4<f32>,
};

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

// Contiguous bind groups (zero gaps across all pipeline layouts):
//   group 0: primary input texture + linear sampler (all passes)
//   group 1: post params uniform (`fade_trails`, `composite`)
//   group 2: 3-tier bloom pyramid textures (`composite` only)
@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@group(1) @binding(0) var<uniform> post: PostParams;
@group(2) @binding(0) var bloom_half: texture_2d<f32>;
@group(2) @binding(1) var bloom_quarter: texture_2d<f32>;
@group(2) @binding(2) var bloom_eighth: texture_2d<f32>;

@vertex
fn fs_vert(@builtin(vertex_index) vi: u32) -> VsOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    let p = positions[vi];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 1.0 - (p.y * 0.5 + 0.5));
    return out;
}

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn karis_weight(c: vec3<f32>) -> f32 {
    return 1.0 / (1.0 + luma(max(c, vec3<f32>(0.0))));
}

// The backdrop is all soft light, so it is drawn at half resolution and enlarged into the scene.
@fragment
fn enlarge_backdrop(in: VsOut) -> @location(0) vec4<f32> {
    return vec4<f32>(textureSampleLevel(src, samp, in.uv, 0.0).rgb, 1.0);
}

// World-anchored wake trail reprojection + gentle water diffusion + decay.
// Uses explicit LOD (`textureSampleLevel`) and branchless bounds masking so
// WGSL uniformity validation succeeds across all WebGPU drivers.
@fragment
fn fade_trails(in: VsOut) -> @location(0) vec4<f32> {
    let curr_ndc = vec2<f32>(in.uv.x * 2.0 - 1.0, 1.0 - in.uv.y * 2.0);
    let prev_ndc = curr_ndc * post.b.y + post.b.zw;
    let prev_uv = vec2<f32>(prev_ndc.x * 0.5 + 0.5, 0.5 - prev_ndc.y * 0.5);

    let in_bounds = step(0.002, prev_uv.x)
        * step(prev_uv.x, 0.998)
        * step(0.002, prev_uv.y)
        * step(prev_uv.y, 0.998);
    let safe_uv = clamp(prev_uv, vec2<f32>(0.001), vec2<f32>(0.999));

    // Tiny divergence-free analytic curl advection (streamfunction rotated 90 deg)
    // so swimming wakes swirl like living micro-currents without pinching or drifting wildly.
    let t = post.a.w;
    let tex_inv = 1.0 / vec2<f32>(textureDimensions(src));
    let cp = safe_uv * vec2<f32>(11.0, 9.5) + vec2<f32>(t * 0.38, -t * 0.31);
    let cq = safe_uv.x * 17.0 - safe_uv.y * 14.0 - t * 0.52;
    let dpsi_dx = 11.0 * cos(cp.x) * cos(cp.y) + 9.35 * cos(cq);
    let dpsi_dy = -9.5 * sin(cp.x) * sin(cp.y) - 7.70 * cos(cq);
    let curl_v = vec2<f32>(dpsi_dy, -dpsi_dx) * 0.020;
    let adv_uv = clamp(safe_uv - curl_v * tex_inv, vec2<f32>(0.001), vec2<f32>(0.999));

    // Subtle 5-tap water diffusion turns wakes into gossamer glowing ribbons.
    let d = 0.65 * tex_inv;
    let c = textureSampleLevel(src, samp, adv_uv, 0.0).rgb * 0.64
        + (textureSampleLevel(src, samp, clamp(adv_uv + vec2<f32>(d.x, 0.0), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb
         + textureSampleLevel(src, samp, clamp(adv_uv - vec2<f32>(d.x, 0.0), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb
         + textureSampleLevel(src, samp, clamp(adv_uv + vec2<f32>(0.0, d.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb
         + textureSampleLevel(src, samp, clamp(adv_uv - vec2<f32>(0.0, d.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb) * 0.09;

    // Extra damping when zooming sharply so trails never stretch coarsely.
    let zoom_damp = clamp(1.0 - abs(1.0 - post.b.y) * 2.5, 0.45, 1.0);
    let keep = clamp(post.a.y, 0.0, 0.965) * zoom_damp * in_bounds;
    let decayed = max(c * keep - vec3<f32>(0.0005), vec3<f32>(0.0));
    return vec4<f32>(decayed, in_bounds);
}

// Composite the soft world-space wake trail layer additively onto the freshly
// cleared HDR scene right beneath the crisp organisms. Luminance-preserving
// shoulder compression keeps dense feeding clusters richly coloured instead of
// clipping to white.
@fragment
fn composite_trails(in: VsOut) -> @location(0) vec4<f32> {
    let w = textureSample(src, samp, in.uv).rgb;
    let peak = max(w.r, max(w.g, w.b));
    let compressed = select(w, w * (1.0 / (1.0 + peak * 0.75)), peak > 1e-4);
    return vec4<f32>(compressed * 0.65, 1.0);
}

// 5-tap Karis-averaged soft-knee bright-pass (Full → 1/2).
@fragment
fn bright_pass(in: VsOut) -> @location(0) vec4<f32> {
    let d = 1.0 / vec2<f32>(textureDimensions(src));
    let cc = textureSample(src, samp, in.uv).rgb;
    let c0 = textureSample(src, samp, in.uv + vec2<f32>(-d.x, -d.y)).rgb;
    let c1 = textureSample(src, samp, in.uv + vec2<f32>(d.x, -d.y)).rgb;
    let c2 = textureSample(src, samp, in.uv + vec2<f32>(-d.x, d.y)).rgb;
    let c3 = textureSample(src, samp, in.uv + vec2<f32>(d.x, d.y)).rgb;

    let wc = karis_weight(cc) * 0.40;
    let w0 = karis_weight(c0) * 0.15;
    let w1 = karis_weight(c1) * 0.15;
    let w2 = karis_weight(c2) * 0.15;
    let w3 = karis_weight(c3) * 0.15;
    let c = (cc * wc + c0 * w0 + c1 * w1 + c2 * w2 + c3 * w3)
        / max(wc + w0 + w1 + w2 + w3, 1e-4);

    let y = luma(c);
    let threshold = 0.60;
    let knee = 0.42;
    let soft = clamp(y - threshold + knee, 0.0, 2.0 * knee);
    let contrib = max(y - threshold, (soft * soft) / (4.0 * knee + 1e-5)) / max(y, 1e-4);
    return vec4<f32>(c * clamp(contrib, 0.0, 1.75), 1.0);
}

// 9-tap Jimenez radial tent downsample (smooth circular halo, zero box artifacts).
@fragment
fn downsample(in: VsOut) -> @location(0) vec4<f32> {
    let d = 1.0 / vec2<f32>(textureDimensions(src));
    let c = textureSample(src, samp, in.uv).rgb * 0.25;
    let e = (
        textureSample(src, samp, in.uv + vec2<f32>(-d.x, 0.0)).rgb
        + textureSample(src, samp, in.uv + vec2<f32>(d.x, 0.0)).rgb
        + textureSample(src, samp, in.uv + vec2<f32>(0.0, -d.y)).rgb
        + textureSample(src, samp, in.uv + vec2<f32>(0.0, d.y)).rgb
    ) * 0.125;
    let k = (
        textureSample(src, samp, in.uv + vec2<f32>(-d.x, -d.y)).rgb
        + textureSample(src, samp, in.uv + vec2<f32>(d.x, -d.y)).rgb
        + textureSample(src, samp, in.uv + vec2<f32>(-d.x, d.y)).rgb
        + textureSample(src, samp, in.uv + vec2<f32>(d.x, d.y)).rgb
    ) * 0.0625;
    return vec4<f32>(c + e + k, 1.0);
}

// 5-tap bilinear-folded Gaussian blur (exact 9-tap equivalence in 5 fetches).
fn gaussian(uv: vec2<f32>, dir: vec2<f32>) -> vec3<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(src));
    let d = dir * texel;
    var sum = textureSample(src, samp, uv).rgb * 0.22702703;
    sum += textureSample(src, samp, uv + d * 1.38461538).rgb * 0.31621622;
    sum += textureSample(src, samp, uv - d * 1.38461538).rgb * 0.31621622;
    sum += textureSample(src, samp, uv + d * 3.23076923).rgb * 0.07027027;
    sum += textureSample(src, samp, uv - d * 3.23076923).rgb * 0.07027027;
    return sum;
}

@fragment
fn blur_h(in: VsOut) -> @location(0) vec4<f32> {
    return vec4<f32>(gaussian(in.uv, vec2<f32>(1.0, 0.0)), 1.0);
}

@fragment
fn blur_v(in: VsOut) -> @location(0) vec4<f32> {
    return vec4<f32>(gaussian(in.uv, vec2<f32>(0.0, 1.0)), 1.0);
}

// Troy Sobotka AgX Punchy filmic tonemap with saturation applied in linear space.
fn agx_default_contrast(x: vec3<f32>) -> vec3<f32> {
    let x2 = x * x;
    let x4 = x2 * x2;
    return 15.5 * x4 * x2
        - 40.14 * x4 * x
        + 31.96 * x4
        - 6.868 * x2 * x
        + 0.4298 * x2
        + 0.1191 * x
        - 0.00232;
}

fn agx_tonemap(val: vec3<f32>) -> vec3<f32> {
    let agx_mat = mat3x3<f32>(
        vec3<f32>(0.84247906, 0.04232824, 0.04237565),
        vec3<f32>(0.07843360, 0.87846864, 0.07843360),
        vec3<f32>(0.07922375, 0.07916613, 0.87914297),
    );
    let agx_mat_inv = mat3x3<f32>(
        vec3<f32>(1.19687900, -0.05289685, -0.05297163),
        vec3<f32>(-0.09802088, 1.15190313, -0.09804345),
        vec3<f32>(-0.09902974, -0.09896118, 1.15107367),
    );
    var v = agx_mat * max(val, vec3<f32>(1e-6));
    let min_ev = -12.47393;
    let max_ev = 4.026069;
    v = clamp(log2(v), vec3<f32>(min_ev), vec3<f32>(max_ev));
    v = (v - min_ev) / (max_ev - min_ev);
    v = clamp(agx_default_contrast(v), vec3<f32>(0.0), vec3<f32>(1.0));
    v = max(agx_mat_inv * v, vec3<f32>(0.0));
    // Exact AgX 2.2 display-to-linear decode (avoids crushing deep abyss blues).
    v = pow(v, vec3<f32>(2.2));
    // Toe-safe Punchy power & saturation in linear space so deep abyss shadows stay velvety.
    let lum = luma(v);
    let punch = mix(v, pow(max(v, vec3<f32>(0.0)), vec3<f32>(1.16)), smoothstep(0.03, 0.25, lum));
    let p_lum = luma(punch);
    v = max(vec3<f32>(p_lum) + (punch - vec3<f32>(p_lum)) * 1.26, vec3<f32>(0.0));
    return clamp(v, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let clamped = max(c, vec3<f32>(0.0));
    let lo = clamped * 12.92;
    let hi = 1.055 * pow(clamped, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, clamped <= vec3<f32>(0.0031308));
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let clamped = max(c, vec3<f32>(0.0));
    let lo = clamped / 12.92;
    let hi = pow((clamped + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, clamped <= vec3<f32>(0.04045));
}

fn ign(pixel: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(pixel, vec2<f32>(0.06711056, 0.00583715))));
}

@fragment
fn composite(in: VsOut) -> @location(0) vec4<f32> {
    // A breath of lateral colour separation toward the corners, as through real glass.
    let lens = (in.uv - 0.5) * dot(in.uv - 0.5, in.uv - 0.5) * 0.0018;
    let scene = vec3<f32>(
        textureSample(src, samp, in.uv + lens).r,
        textureSample(src, samp, in.uv).g,
        textureSample(src, samp, in.uv - lens).b,
    );
    let b_half = textureSample(bloom_half, samp, in.uv).rgb;
    let b_quarter = textureSample(bloom_quarter, samp, in.uv).rgb;
    let b_eighth = textureSample(bloom_eighth, samp, in.uv).rgb;

    // 3-tier blurred multi-scale bloom: velvety inner halo + mid-glow + wide airy atmosphere.
    let bloom = b_half * 0.34 + b_quarter * 0.42 + b_eighth * 0.24;
    var hdr = scene + bloom * (post.a.x * 0.92);

    // Gentle deep-water vignette.
    let centered = in.uv * 2.0 - 1.0;
    let vig = 1.0 - 0.20 * dot(centered, centered);
    hdr *= max(vig, 0.66);

    // Subtle local light metering so rich blooms stay jewel-like without clipping.
    let surrounds = luma(b_eighth);
    let exposure = post.a.z * mix(1.26, 0.98, smoothstep(0.12, 2.2, surrounds));
    var col = agx_tonemap(hdr * exposure);

    // Subtle monochrome optical micro-grain (~0.35%) for dark-field film tactility
    // combined with luminance-exact triangular dither (~0.75 LSB) against gradient banding.
    let grain_t = fract(post.a.w * 7.31) * 19.7;
    let grain = (ign(in.pos.xy + vec2<f32>(grain_t, grain_t * 1.618)) - 0.5) * 0.0035;
    let grain_w = 0.55 + 0.45 * (1.0 - luma(col));
    let tri = ign(in.pos.xy) + ign(in.pos.xy + vec2<f32>(17.3, 41.7)) - 1.0;
    let srgb_dithered = clamp(
        linear_to_srgb(col) + grain * grain_w + tri * (0.75 / 255.0),
        vec3<f32>(0.0),
        vec3<f32>(1.0),
    );
    let encode_srgb = post.b.x > 0.5;
    col = select(srgb_to_linear(srgb_dithered), srgb_dithered, encode_srgb);

    return vec4<f32>(col, 1.0);
}
