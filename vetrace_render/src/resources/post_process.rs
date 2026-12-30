use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PostProcessInput {
    /// Bind the current scene color to the custom full-screen shader.
    SceneColor,
    /// Bind scene color plus sampled scene depth. This uses the same bind layout
    /// as `SceneColor`; shaders can simply ignore depth when they do not need it.
    SceneColorDepth,
    /// Scene color and depth plus the renderer's surface buffer at binding 5
    /// (octahedral world normal, roughness, metallic). Requesting it makes the
    /// renderer draw that buffer for the frame; `info.w` is 1 once it is valid.
    SceneColorDepthSurface,
}

impl PostProcessInput {
    pub fn needs_surface_buffer(self) -> bool { matches!(self, Self::SceneColorDepthSurface) }
}

impl Default for PostProcessInput {
    fn default() -> Self { Self::SceneColor }
}

/// Public, renderer-neutral description of a custom full-screen post-process pass. It
/// comes after tone mapping, and works on the colours that the player sees.
///
/// The WGPU backend expects a WGSL module with `vs_main` and `fs_main` entry
/// points. Bind group 0 uses this ABI:
///
/// - binding 0: `texture_2d<f32>` the picture so far
/// - binding 1: `sampler` screen sampler
/// - binding 2: `texture_depth_2d` scene depth
/// - binding 3: `CustomPostProcessUniform` uniform buffer
/// - binding 4: optional temporal-history `texture_2d<f32>`; generic passes may ignore it
/// - binding 5: surface buffer `texture_2d<f32>` (see `PostProcessInput::SceneColorDepthSurface`)
///
/// This stays engine-side as a specific render feature. Games own the policy:
/// which passes exist, what they are called, how they are exposed in menus/CLI,
/// and which parameter values they use.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomPostProcessPass {
    pub pass_id: String,
    pub asset_path: Option<String>,
    pub wgsl_source: Option<String>,
    pub params: Vec<f32>,
    pub order: i32,
    pub enabled: bool,
    pub input: PostProcessInput,
}

impl Default for CustomPostProcessPass {
    fn default() -> Self {
        Self {
            pass_id: "custom_post_process".to_string(),
            asset_path: None,
            wgsl_source: None,
            params: Vec::new(),
            order: 0,
            enabled: true,
            input: PostProcessInput::SceneColor,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomPostProcessStack {
    pub passes: Vec<CustomPostProcessPass>,
}

pub(crate) const BLOOM_PASS_ID: &str = "vetrace_bloom";
pub(crate) const MOTION_BLUR_PASS_ID: &str = "vetrace_motion_blur";
pub(crate) const DEPTH_OF_FIELD_PASS_ID: &str = "vetrace_depth_of_field";

/// Stable pass identifier used by the built-in screen-space reflection layer.
pub const SCREEN_SPACE_REFLECTIONS_PASS_ID: &str = "vetrace_screen_space_reflections";

/// Reusable hybrid SSR settings.
///
/// The WGPU backend converts this resource into a normal custom post-process
/// pass internally. Games get a typed, serializable API while the generic
/// custom-pass system remains available for project-specific effects.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreenSpaceReflections {
    pub enabled: bool,
    pub intensity: f32,
    pub max_distance: f32,
    pub thickness: f32,
    pub stride: f32,
    pub max_steps: u32,
    pub edge_fade: f32,
    pub start_distance: f32,
    pub origin_bias: f32,
    /// Fraction of `max_distance` where confidence starts fading to the probe.
    pub distance_fade_start: f32,
    /// Minimum hit-surface facing confidence. Higher values reject more grazing hits.
    pub normal_rejection: f32,
    pub max_confidence: f32,
    /// Reuse the previous SSR result to reduce shimmer and short-lived holes.
    pub temporal_enabled: bool,
    /// Maximum history blend for reliable, non-disoccluded pixels.
    pub temporal_weight: f32,
    /// RGB neighborhood expansion used while clamping history.
    pub history_clamp: f32,
    /// Reject history when its color differs strongly from the current result.
    pub disocclusion_threshold: f32,
    /// Material roughness at which reflections have faded out completely.
    /// Each pixel's own roughness and metallic come from the renderer's
    /// surface buffer: polished floors, water and metal reflect, matte walls
    /// and fabric do not. Reflections start fading at half this value.
    pub max_roughness: f32,
    pub order: i32,
}

impl Default for ScreenSpaceReflections {
    fn default() -> Self {
        Self {
            enabled: false,
            intensity: 0.5,
            max_distance: 8.0,
            thickness: 0.22,
            stride: 0.16,
            max_steps: 56,
            edge_fade: 0.10,
            start_distance: 0.24,
            origin_bias: 0.035,
            distance_fade_start: 0.62,
            normal_rejection: 0.08,
            max_confidence: 0.88,
            temporal_enabled: true,
            temporal_weight: 0.18,
            history_clamp: 0.08,
            disocclusion_threshold: 0.22,
            max_roughness: 0.6,
            order: 10,
        }
    }
}

impl ScreenSpaceReflections {
    pub fn as_custom_post_process_pass(&self) -> CustomPostProcessPass {
        CustomPostProcessPass {
            pass_id: SCREEN_SPACE_REFLECTIONS_PASS_ID.to_string(),
            wgsl_source: Some(concat!(include_str!("../wgpu_window/post_process.wgsl"), include_str!("../wgpu_window/screen_space_reflections.wgsl")).to_string()),
            params: vec![
                self.intensity.max(0.0),
                self.max_distance.max(0.1),
                self.thickness.max(0.001),
                self.stride.max(0.01),
                self.max_steps.clamp(4, 96) as f32,
                self.edge_fade.clamp(0.001, 0.5),
                self.start_distance.max(0.0),
                if self.enabled { 1.0 } else { 0.0 },
                self.origin_bias.max(0.0),
                self.distance_fade_start.clamp(0.0, 0.99),
                self.normal_rejection.clamp(0.0, 0.99),
                self.max_confidence.clamp(0.0, 1.0),
                if self.temporal_enabled { 1.0 } else { 0.0 },
                self.temporal_weight.clamp(0.0, 0.95),
                self.history_clamp.max(0.0),
                self.disocclusion_threshold.max(0.001),
                self.max_roughness.clamp(0.01, 1.0),
            ],
            order: self.order,
            enabled: self.enabled,
            input: PostProcessInput::SceneColorDepthSurface,
            ..CustomPostProcessPass::default()
        }
    }
}

pub const SCREEN_SPACE_OUTLINES_PASS_ID: &str = "vetrace_screen_space_outlines";

/// Reusable screen-space ink outlines for stylized (toon/anime) looks.
///
/// Edges come from depth discontinuities (silhouettes) and from the surface
/// buffer's normals (creases, where one object meets another). Each edge is
/// drawn in a darkened, saturated version of the colour underneath, so
/// outlines stay coloured like hand-inked line art instead of flat black.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ScreenSpaceOutlines {
    pub enabled: bool,
    /// Line width in pixels at 720p; scales with the output height.
    pub thickness: f32,
    /// 0 = invisible, 1 = black. How much darker the line is than its surface.
    pub darkness: f32,
    /// Extra saturation for the line colour (0 = plain darkening).
    pub saturation: f32,
    /// Relative depth jump (fraction of view distance) that counts as an edge.
    pub depth_threshold: f32,
    /// Normal change (1 - cos angle) that counts as a crease.
    pub normal_threshold: f32,
    /// Lines fade out between these view distances (metres).
    pub fade_start: f32,
    pub fade_end: f32,
    pub order: i32,
}

impl Default for ScreenSpaceOutlines {
    fn default() -> Self {
        Self {
            enabled: false,
            thickness: 1.25,
            darkness: 0.62,
            saturation: 0.35,
            depth_threshold: 0.06,
            normal_threshold: 0.35,
            fade_start: 25.0,
            fade_end: 60.0,
            order: 15,
        }
    }
}

impl ScreenSpaceOutlines {
    pub fn as_custom_post_process_pass(&self) -> CustomPostProcessPass {
        CustomPostProcessPass {
            pass_id: SCREEN_SPACE_OUTLINES_PASS_ID.to_string(),
            wgsl_source: Some(concat!(include_str!("../wgpu_window/post_process.wgsl"), include_str!("../wgpu_window/screen_space_outlines.wgsl")).to_string()),
            params: vec![
                self.thickness.clamp(0.25, 6.0),
                self.darkness.clamp(0.0, 1.0),
                self.saturation.clamp(0.0, 2.0),
                if self.enabled { 1.0 } else { 0.0 },
                self.depth_threshold.clamp(0.001, 1.0),
                self.normal_threshold.clamp(0.01, 2.0),
                self.fade_start.max(0.0),
                self.fade_end.max(self.fade_start + 0.1),
            ],
            order: self.order,
            enabled: self.enabled,
            input: PostProcessInput::SceneColorDepthSurface,
            ..CustomPostProcessPass::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_ssr_builds_stable_custom_pass() {
        let settings = ScreenSpaceReflections {
            enabled: true,
            max_steps: 200,
            max_roughness: 3.0,
            ..ScreenSpaceReflections::default()
        };
        let pass = settings.as_custom_post_process_pass();
        assert_eq!(pass.pass_id, SCREEN_SPACE_REFLECTIONS_PASS_ID);
        assert!(pass.enabled);
        assert_eq!(pass.input, PostProcessInput::SceneColorDepthSurface);
        assert!(pass.input.needs_surface_buffer());
        assert_eq!(pass.params.len(), 17);
        assert_eq!(pass.params[4], 96.0);
        assert_eq!(pass.params[16], 1.0);
        assert!(pass.wgsl_source.as_deref().is_some_and(|source| source.contains("depth_continuity")));
    }

    #[test]
    fn outlines_build_a_surface_reading_pass() {
        let outlines = ScreenSpaceOutlines { enabled: true, thickness: 40.0, ..ScreenSpaceOutlines::default() };
        let pass = outlines.as_custom_post_process_pass();
        assert_eq!(pass.pass_id, SCREEN_SPACE_OUTLINES_PASS_ID);
        assert!(pass.enabled && pass.input.needs_surface_buffer());
        assert_eq!(pass.params[0], 6.0, "thickness is clamped");
        assert!(pass.params[7] > pass.params[6]);
        assert!(pass.wgsl_source.as_deref().is_some_and(|source| source.contains("fs_main")));
    }
}
