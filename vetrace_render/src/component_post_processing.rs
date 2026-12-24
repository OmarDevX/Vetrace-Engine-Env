use super::*;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, vetrace_core::VetraceEnum)]
pub enum GlobalIlluminationMode {
    Off,
    Ambient,
    Ddgi,
}

impl Default for GlobalIlluminationMode {
    fn default() -> Self { Self::Ambient }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, vetrace_core::VetraceEnum)]
pub enum ToneMapper {
    Off,
    Aces,
    Neutral,
    Reinhard,
}

impl ToneMapper {
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::Aces,
            Self::Aces => Self::Neutral,
            Self::Neutral => Self::Reinhard,
            Self::Reinhard => Self::Off,
        }
    }

    pub(crate) fn shader_value(self) -> f32 {
        match self {
            Self::Off => 0.0,
            Self::Aces => 1.0,
            Self::Neutral => 2.0,
            Self::Reinhard => 3.0,
        }
    }
}

impl Default for ToneMapper {
    fn default() -> Self { Self::Aces }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PostProcessing {
    pub bloom: Bloom,
    pub exposure: f32,
    pub gamma: f32,
    #[serde(default)]
    pub tone_mapper: ToneMapper,
    pub gi_mode: GlobalIlluminationMode,
}

impl Default for PostProcessing {
    fn default() -> Self {
        Self {
            bloom: Bloom::default(),
            exposure: 1.0,
            gamma: 2.2,
            tone_mapper: ToneMapper::default(),
            gi_mode: GlobalIlluminationMode::default(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Atmosphere {
    pub sun_direction: Vec3,
    pub sky_tint: Vec3,
    pub ground_tint: Vec3,
    pub intensity: f32,
}

impl Default for Atmosphere {
    fn default() -> Self {
        Self {
            sun_direction: Vec3::new(0.0, 1.0, 0.0),
            sky_tint: Vec3::new(0.45, 0.65, 1.0),
            ground_tint: Vec3::new(0.35, 0.30, 0.25),
            intensity: 1.0,
        }
    }
}
