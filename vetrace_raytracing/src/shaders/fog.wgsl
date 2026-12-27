// Same view fog as the raster materials, applied to what the camera sees.
fn view_fog(color: vec3<f32>, direction: vec3<f32>, distance: f32,
            fog: vec4<f32>, sun_direction: vec4<f32>, sun_color: vec4<f32>) -> vec3<f32> {
    if (fog.w <= 0.0) { return color; }
    let amount = clamp(1.0 - exp(-fog.w * distance), 0.0, 0.96);
    let g = clamp(sun_direction.w, -0.95, 0.95);
    let cosine = clamp(dot(direction, sun_direction.xyz), -1.0, 1.0);
    let phase = (1.0 - g * g) / max(pow(max(1.0 + g * g - 2.0 * g * cosine, 0.0001), 1.5), 0.0001);
    let scattered = fog.rgb * (0.45 + sun_color.w * 0.55)
        + sun_color.rgb * fog.rgb * clamp(phase, 0.25, 3.0) * 0.18;
    return mix(color, scattered, amount);
}
