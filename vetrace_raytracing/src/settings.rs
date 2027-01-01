use serde::{Deserialize, Serialize};

/// How the traced image is built up over frames.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RaytracingMode {
    /// Average every sample while nothing changes, and restart on any change.
    #[default]
    Reference,
    /// One new sample per pixel each frame with no history, to show the noise
    /// a single frame has.
    Raw,
    /// One sample per pixel, filtered over space and time. Stays usable while
    /// the camera and objects move, at the price of some blur and lag.
    Denoised,
    /// Denoised and upscaled by NVIDIA DLSS Ray Reconstruction. Needs the
    /// `dlss` feature and a GPU that supports it; otherwise this is
    /// [`Self::Denoised`]. See [`RaytracingStats::dlss`].
    Dlss,
}

/// How much of the picture [`RaytracingMode::Dlss`] traces, and how much DLSS makes up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DlssQuality {
    /// Two thirds of the width and height.
    #[default]
    Quality,
    /// 58 percent of them.
    Balanced,
    /// Half of them.
    Performance,
}

/// What [`RaytracingMode::Dlss`] puts on screen: its picture, or one of the
/// textures DLSS is given, to check them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DlssView {
    #[default]
    Output,
    /// The noisy colour traced this frame.
    Color,
    DiffuseAlbedo,
    SpecularAlbedo,
    Normals,
    Roughness,
    Depth,
    Motion,
    SpecularMotion,
    /// Where shadows moved, which DLSS should not remember.
    Responsivity,
}

impl DlssView {
    pub const ALL: [Self; 10] = [
        Self::Output,
        Self::Color,
        Self::DiffuseAlbedo,
        Self::SpecularAlbedo,
        Self::Normals,
        Self::Roughness,
        Self::Depth,
        Self::Motion,
        Self::SpecularMotion,
        Self::Responsivity,
    ];

    /// Which input texture shows this view.
    pub(crate) fn input(self) -> usize {
        match self {
            Self::Output | Self::Color => 0,
            Self::DiffuseAlbedo => 1,
            Self::SpecularAlbedo => 2,
            Self::Normals | Self::Roughness => 3,
            Self::Depth => 4,
            Self::Motion => 5,
            Self::SpecularMotion => 6,
            Self::Responsivity => 7,
        }
    }

    /// How `resolve.wgsl` is to draw that texture.
    pub(crate) fn shown_as(self) -> u32 {
        match self {
            Self::Output | Self::Color => 0,
            Self::DiffuseAlbedo | Self::SpecularAlbedo => 1,
            Self::Normals => 2,
            Self::Roughness => 3,
            Self::Depth => 4,
            Self::Motion | Self::SpecularMotion => 5,
            Self::Responsivity => 6,
        }
    }
}

/// Runtime controls, stored as an engine resource.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RaytracingSettings {
    /// Off keeps the normal renderer.
    pub enabled: bool,
    pub mode: RaytracingMode,
    pub dlss_quality: DlssQuality,
    pub dlss_view: DlssView,
    /// Paths traced per pixel each frame. Higher is smoother and slower.
    pub samples_per_frame: u32,
    /// Stop refining after this many samples per pixel; 0 never stops.
    pub max_samples: u32,
    /// Bounces after the first hit. 1 is direct light plus one bounce.
    pub max_bounces: u32,
    /// Brightest value one bounced path may add to a pixel, which removes
    /// fireflies at the cost of slightly darker highlights. A strong sun raises it. 0
    /// turns it off.
    pub firefly_clamp: f32,
    /// Scales how much the sky or background colour lights the scene.
    pub sky_light: f32,
    /// Sun size as a radius in radians. Larger gives softer shadows.
    pub sun_angular_radius: f32,
    /// Radius in world units used for point and spot light shadows.
    pub light_radius: f32,
    /// Trace shadows even for lights whose `shadow_mode` is `None`.
    pub force_light_shadows: bool,
    /// Remember the light that falls on surfaces from frame to frame, instead of
    /// following every path to its end. That is faster, and finds light that bounces
    /// more than `max_bounces` times. In return, bounced light takes a moment to follow
    /// lights that change. Only for modes that show motion: [`RaytracingMode::Reference`]
    /// stays exact.
    pub light_cache: bool,
    /// Experimental: also follow light from lamps and the sun through glass and off
    /// polished metal, for the bright patterns (caustics) that it makes. Costs more
    /// the more `photons` there are.
    pub caustics: bool,
    /// How many rays of light [`Self::caustics`] sends each frame, up to 4 million. More
    /// are smoother and sharper.
    pub photons: u32,
}

impl Default for RaytracingSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            mode: RaytracingMode::Reference,
            dlss_quality: DlssQuality::Quality,
            dlss_view: DlssView::Output,
            samples_per_frame: 1,
            max_samples: 4096,
            max_bounces: 6,
            firefly_clamp: 10.0,
            sky_light: 1.0,
            sun_angular_radius: 0.005,
            light_radius: 0.05,
            force_light_shadows: false,
            light_cache: false,
            caustics: false,
            photons: 262_144,
        }
    }
}

impl RaytracingSettings {
    /// The mode in use, or `None` for the normal renderer.
    pub fn active_mode(&self) -> Option<RaytracingMode> { self.enabled.then_some(self.mode) }

    /// Switches to a mode, or with `None` to the normal renderer.
    pub fn set_active_mode(&mut self, mode: Option<RaytracingMode>) {
        self.enabled = mode.is_some();
        self.mode = mode.unwrap_or(self.mode);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RaytracingStatus {
    /// The renderer has not created a GPU device yet, or it runs headless.
    #[default]
    Waiting,
    /// Supported, but switched off in [`RaytracingSettings`].
    Disabled,
    Active,
    /// The GPU, driver, or platform cannot ray trace.
    Unsupported,
}

/// Whether [`RaytracingMode::Dlss`] can use DLSS.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DlssSupport {
    /// Built without the `dlss` feature.
    #[default]
    NotBuilt,
    /// The GPU, driver or DLSS libraries do not allow it.
    Unsupported,
    Supported,
}

/// Published every frame as an engine resource.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RaytracingStats {
    pub status: RaytracingStatus,
    pub dlss: DlssSupport,
    /// Samples per pixel in the current image. Restarts when anything moves.
    pub accumulated_samples: u32,
    pub instances: u32,
    pub triangles: u64,
    pub emissive_triangles: u32,
    pub lights: u32,
    /// Rays of light sent this frame for caustics.
    pub photons: u32,
    pub textures: u32,
    /// Traced image size in pixels.
    pub size: (u32, u32),
    /// GPU time of path tracing in a recent frame, in microseconds. `None` if the
    /// GPU has no timestamp queries or nothing has been measured yet.
    pub trace_us: Option<u32>,
    /// Same for each of its steps, in [`crate::TRACE_STEPS`] order. Next to nothing for
    /// those that had nothing to do.
    pub trace_steps_us: Option<[u32; crate::TRACE_STEPS.len()]>,
    /// Same for the tone mapping pass.
    pub resolve_us: Option<u32>,
    /// Same for each denoiser pass, in [`crate::DENOISE_PASSES`] order.
    /// `None` unless the denoiser ran.
    pub denoise_us: Option<[u32; crate::DENOISE_PASSES.len()]>,
    /// Same for DLSS. `None` unless it ran.
    pub dlss_us: Option<u32>,
}
