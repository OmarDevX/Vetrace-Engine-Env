
// The last thing that happens to light: p0.x is the tone mapper, p0.y the gamma.
@fragment
fn fs_main(input: VsOut) -> @location(0) vec4<f32> {
    let light = textureLoad(scene_color, vec2<i32>(input.position.xy), 0);
    return vec4<f32>(tone_map(light.rgb, i32(post.p0.x), post.p0.y), light.a);
}
