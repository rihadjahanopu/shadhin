struct Parameters {
    primary: vec4<f32>,
    secondary: vec4<f32>,
    backdrop: vec4<f32>,
    glow_pos: vec2<f32>,
    intensity: f32,
    corner_radius: f32,
}

fn rounded_sdf(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r, r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0, 0.0))) - r;
}

fn paint(input: PaintInput) -> vec4<f32> {
    let uv = input.uv;
    let d1 = length(uv - parameters.glow_pos);
    let d2 = length(uv - vec2<f32>(1.0 - parameters.glow_pos.x, 0.85));

    let w1 = exp(-d1 * d1 * 4.2) * parameters.intensity;
    let w2 = exp(-d2 * d2 * 3.8) * (parameters.intensity * 0.72);

    var col = parameters.backdrop.rgb;
    col = mix(col, parameters.primary.rgb, clamp(w1, 0.0, 0.55));
    col = mix(col, parameters.secondary.rgb, clamp(w2, 0.0, 0.42));

    // Subtle crisp hairline highlight near top edge
    let top_sheen = exp(-uv.y * 18.0) * 0.08 * parameters.intensity;
    col = col + vec3<f32>(top_sheen, top_sheen, top_sheen);

    let center = input.size * 0.5;
    let dist = rounded_sdf(input.position - center, center, parameters.corner_radius);
    let edge_alpha = 1.0 - smoothstep(-1.0, 1.0, dist);
    return vec4<f32>(col, parameters.backdrop.a * edge_alpha);
}
