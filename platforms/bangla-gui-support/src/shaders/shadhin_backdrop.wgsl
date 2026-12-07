struct Parameters {
    primary: vec4<f32>,
    secondary: vec4<f32>,
    backdrop: vec4<f32>,
    glow_pos: vec2<f32>,
    intensity: f32,
    corner_radius: f32,
    phase: f32,
    pulse: f32,
}

fn rounded_sdf(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r, r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0, 0.0))) - r;
}

fn screen_dither(pos: vec2<f32>) -> f32 {
    let n = fract(sin(dot(pos, vec2<f32>(12.9898, 78.233))) * 43758.5453);
    return (n - 0.5) / 255.0;
}

fn paint(input: PaintInput) -> vec4<f32> {
    let uv = input.uv;
    let angle = parameters.phase * 6.2831853;
    let orbit = vec2<f32>(cos(angle) * 0.06, sin(angle) * 0.04);

    let lobe1 = parameters.glow_pos + orbit;
    let lobe2 = vec2<f32>(1.0 - parameters.glow_pos.x, 0.84) - orbit * 0.7;

    let d1 = length(uv - lobe1);
    let d2 = length(uv - lobe2);

    let w1 = exp(-d1 * d1 * 4.0) * parameters.intensity;
    let w2 = exp(-d2 * d2 * 3.6) * (parameters.intensity * 0.72);

    // Reactive radial harmonic pulse for live voice RMS or key hover gleams.
    let ring_dist = abs(d1 - (0.14 + 0.04 * sin(angle * 2.0)));
    let pulse_glow = exp(-ring_dist * ring_dist * 110.0) * clamp(parameters.pulse, 0.0, 1.0) * 0.24;

    var col = parameters.backdrop.rgb;
    col = mix(col, parameters.primary.rgb, clamp(w1 + pulse_glow, 0.0, 0.60));
    col = mix(col, parameters.secondary.rgb, clamp(w2, 0.0, 0.45));

    // Directional top sheen & SDF perimeter specular rim reflection.
    let top_sheen = exp(-uv.y * 16.0) * 0.075 * parameters.intensity;
    let center = input.size * 0.5;
    let dist = rounded_sdf(input.position - center, center, parameters.corner_radius);
    let rim = smoothstep(-3.2, -0.4, dist) * (1.0 - smoothstep(-0.4, 0.6, dist));
    let rim_tint = mix(parameters.primary.rgb, vec3<f32>(1.0, 1.0, 1.0), 0.45);
    col = col + vec3<f32>(top_sheen, top_sheen, top_sheen);
    col = mix(col, rim_tint, rim * (0.14 + 0.20 * clamp(parameters.pulse, 0.0, 1.0)));

    // Fine anti-banding micro-dither for dark frosted themes.
    col = clamp(col + vec3<f32>(screen_dither(input.position)), vec3<f32>(0.0), vec3<f32>(1.0));

    let edge_alpha = 1.0 - smoothstep(-1.0, 1.0, dist);
    return vec4<f32>(col, parameters.backdrop.a * edge_alpha);
}
