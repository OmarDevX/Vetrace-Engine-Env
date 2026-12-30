use super::*;
use crate::resources::BLOOM_PASS_ID;

pub(super) fn bloom_pass(bloom: &Bloom) -> CustomPostProcessPass {
    CustomPostProcessPass {
        pass_id: BLOOM_PASS_ID.to_string(),
        wgsl_source: Some(concat!(include_str!("../wgpu_window/post_process.wgsl"), include_str!("../wgpu_window/bloom.wgsl")).to_string()),
        params: vec![bloom.threshold, bloom.intensity, bloom.radius],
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
