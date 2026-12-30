use super::*;
use crate::components::DepthOfField;
use crate::resources::{BLOOM_PASS_ID, DEPTH_OF_FIELD_PASS_ID, MOTION_BLUR_PASS_ID};

pub(super) fn bloom_pass(bloom: &Bloom) -> CustomPostProcessPass {
    CustomPostProcessPass {
        pass_id: BLOOM_PASS_ID.to_string(),
        wgsl_source: Some(concat!(include_str!("../wgpu_window/post_process.wgsl"), include_str!("../wgpu_window/bloom.wgsl")).to_string()),
        params: vec![bloom.threshold, bloom.intensity, bloom.radius],
        ..CustomPostProcessPass::default()
    }
}

pub(super) fn depth_of_field_pass(lens: &DepthOfField, camera: &Camera) -> CustomPostProcessPass {
    // Half the lens, as it shows on a picture whose height is 1.
    let blur = 0.5 * lens.lens_width / (2.0 * (0.5 * camera.fov_y_radians).tan());
    CustomPostProcessPass {
        pass_id: DEPTH_OF_FIELD_PASS_ID.to_string(),
        wgsl_source: Some(concat!(include_str!("../wgpu_window/post_process.wgsl"), include_str!("../wgpu_window/depth_of_field.wgsl")).to_string()),
        params: vec![lens.focus_distance.max(0.01), blur, camera.near, camera.far],
        ..CustomPostProcessPass::default()
    }
}

pub(super) fn motion_blur_pass(shutter_time: f32, camera: &Camera) -> CustomPostProcessPass {
    CustomPostProcessPass {
        pass_id: MOTION_BLUR_PASS_ID.to_string(),
        wgsl_source: Some(concat!(include_str!("../wgpu_window/post_process.wgsl"), include_str!("../wgpu_window/motion_blur.wgsl")).to_string()),
        params: vec![shutter_time, camera.near, camera.far],
        ..CustomPostProcessPass::default()
    }
}

pub(super) fn upsert_custom_post_process_pass(
    passes: &mut Vec<CustomPostProcessPass>,
    pass: CustomPostProcessPass,
) {
    if let Some(existing) = passes.iter_mut().find(|existing| existing.pass_id == pass.pass_id) {
        *existing = pass;
    } else {
        passes.push(pass);
    }
}
