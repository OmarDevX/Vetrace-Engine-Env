// The last thing that happens to light. p0: tone mapper, gamma, saturation, contrast.
// p1: white balance.

// Works on light, before the tone mapper, so that bright things still fade to white softly.
fn grade(light: vec3<f32>) -> vec3<f32> {
    let grey = 0.18;
    let balanced = max(light * post.p1.rgb, vec3<f32>(0.0));
    let color = pow(balanced / grey, vec3<f32>(post.p0.w)) * grey;
    let brightness = dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
    return mix(vec3<f32>(brightness), color, post.p0.z);
}

@fragment
fn fs_main(input: VsOut) -> @location(0) vec4<f32> {
    let light = textureLoad(scene_color, vec2<i32>(input.position.xy), 0);
    return vec4<f32>(tone_map(grade(light.rgb), i32(post.p0.x), post.p0.y), light.a);
}
