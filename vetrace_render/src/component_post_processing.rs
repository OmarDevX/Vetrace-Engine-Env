use vetrace_core::{Engine, Entity};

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

/// How the finished picture looks. The one on an object in the scene comes before the
/// engine's resource, which is for games without any.
#[derive(Clone, Debug, Serialize, Deserialize, vetrace_core::VetraceComponent)]
#[serde(default)]
#[vetrace_component(id = "vetrace.render.post_processing", display_name = "Post Processing", category = "Rendering")]
pub struct PostProcessing {
    /// Brightens or darkens the picture, on top of auto exposure.
    #[vetrace(group = "Exposure", min = 0.0, step = 0.01)]
    pub exposure: f32,
    /// Get used to how bright the scene is, as eyes and cameras do.
    pub auto_exposure: bool,
    /// The most that auto exposure darkens bright scenes.
    #[vetrace(min = 0.0, step = 0.01)]
    pub min_exposure: f32,
    /// The most that auto exposure brightens dark scenes. Lower keeps nights dark.
    #[vetrace(min = 0.0, step = 0.05)]
    pub max_exposure: f32,
    /// How quickly auto exposure adapts.
    #[vetrace(min = 0.0, step = 0.05)]
    pub adaptation_speed: f32,

    /// How bright light becomes colours that a screen can show.
    #[vetrace(group = "Color", enum_options)]
    pub tone_mapper: ToneMapper,
    /// 2.2 leaves the picture as it is.
    #[vetrace(min = 1.0, max = 3.0, step = 0.01)]
    pub gamma: f32,
    /// -1 is cold and blue, 1 is warm and orange.
    #[vetrace(min = -1.0, max = 1.0, step = 0.01)]
    pub temperature: f32,
    /// -1 is green, 1 is magenta.
    #[vetrace(min = -1.0, max = 1.0, step = 0.01)]
    pub tint: f32,
    /// How strong colours are. 0 is black and white, 1 leaves them as they are.
    #[vetrace(min = 0.0, max = 2.0, step = 0.01)]
    pub saturation: f32,
    /// How far bright and dark are apart. 1 leaves them as they are.
    #[vetrace(min = 0.5, max = 2.0, step = 0.01)]
    pub contrast: f32,

    /// Glow around bright things.
    pub bloom: Bloom,
    /// Blur in front of and behind what the camera focuses on.
    pub depth_of_field: DepthOfField,
    /// Streaks behind what moves, and when the camera does.
    pub motion_blur: MotionBlur,

    /// Set by the project, so only the resource has it.
    #[serde(skip)]
    #[vetrace(skip)]
    pub gi_mode: GlobalIlluminationMode,
}

impl Default for PostProcessing {
    fn default() -> Self {
        Self {
            exposure: 1.0,
            auto_exposure: false,
            min_exposure: 0.1,
            max_exposure: 16.0,
            adaptation_speed: 2.0,
            tone_mapper: ToneMapper::default(),
            gamma: 2.2,
            temperature: 0.0,
            tint: 0.0,
            saturation: 1.0,
            contrast: 1.0,
            bloom: Bloom::default(),
            depth_of_field: DepthOfField::default(),
            motion_blur: MotionBlur::default(),
            gi_mode: GlobalIlluminationMode::default(),
        }
    }
}

/// The curves of `Aces` and `Neutral`: (a x² + b x) / (c x² + d x + e).
const ACES: [f32; 5] = [2.51, 0.03, 2.43, 0.59, 0.14];
const NEUTRAL: [f32; 5] = [6.2, 0.5, 6.2, 1.7, 0.06];

/// As in `tone_mapping.wgsl`, without the grading of `tone_map_pass.wgsl`.
impl PostProcessing {
    /// The colour on screen, before sRGB, of light that has the exposure in it already.
    pub fn shown(&self, light: Vec3) -> Vec3 {
        let curve = |x: f32, [a, b, c, d, e]: [f32; 5]| x * (a * x + b) / (x * (c * x + d) + e);
        let channel = |light: f32| {
            let x = light.clamp(0.0, 65000.0);
            let color = match self.tone_mapper {
                ToneMapper::Off => x,
                ToneMapper::Aces => curve(x, ACES),
                ToneMapper::Neutral => curve((x - 0.004).max(0.0), NEUTRAL),
                ToneMapper::Reinhard => x / (1.0 + x),
            };
            color.clamp(0.0, 1.0).powf(2.2 / self.gamma.clamp(1.0, 3.0))
        };
        Vec3::from_array(light.to_array().map(channel))
    }

    /// The light that is [`Self::shown`] as this colour. White could be anything, so it
    /// stops just short of it.
    pub fn light_for(&self, color: Vec3) -> Vec3 {
        let undo = |y: f32, [a, b, c, d, e]: [f32; 5]| {
            let (p, q) = (a - c * y, b - d * y);
            ((q * q + 4.0 * p * e * y).sqrt() - q) / (2.0 * p)
        };
        let channel = |color: f32| {
            let y = color.max(0.0).powf(self.gamma.clamp(1.0, 3.0) / 2.2).min(0.99);
            match self.tone_mapper {
                ToneMapper::Off => y,
                ToneMapper::Aces => undo(y, ACES),
                ToneMapper::Neutral => undo(y, NEUTRAL) + 0.004,
                ToneMapper::Reinhard => y / (1.0 - y),
            }
        };
        Vec3::from_array(color.to_array().map(channel))
    }
}

impl PostProcessing {
    /// What `temperature` and `tint` multiply light with, as a camera's white balance does.
    /// Grey stays as bright as it was.
    pub(crate) fn white_balance(&self) -> Vec3 {
        let (warm, tint) = (self.temperature.clamp(-1.0, 1.0) * 0.5, self.tint.clamp(-1.0, 1.0) * 0.4);
        let gain = Vec3::from_array([warm, -tint, -warm].map(f32::exp2));
        gain / gain.dot(Vec3::new(0.2126, 0.7152, 0.0722))
    }

    fn in_scene(engine: &Engine) -> Option<Entity> {
        engine.raw_world().query::<Self>().into_iter().map(|(entity, _)| entity).min_by_key(|entity| entity.0)
    }

    /// What the picture is made with.
    pub fn current(engine: &Engine) -> Self {
        let resource = engine.get_resource::<Self>().cloned().unwrap_or_default();
        match Self::in_scene(engine).and_then(|entity| engine.raw_world().get::<Self>(entity)) {
            Some(component) => Self { gi_mode: resource.gi_mode, ..component.clone() },
            None => resource,
        }
    }

    /// The same with what auto exposure and auto focus make of it now.
    pub fn adapted(engine: &Engine) -> Self {
        let mut post = Self::current(engine);
        if let Some(auto) = engine.get_resource::<AutoExposure>() { post.exposure *= auto.0; }
        if let Some(auto) = engine.get_resource::<AutoFocus>() { post.depth_of_field.focus_distance = auto.0; }
        post
    }

    /// Changes [`Self::current`].
    pub fn change(engine: &mut Engine, change: impl FnOnce(&mut Self)) {
        if let Some(component) = Self::in_scene(engine).and_then(|entity| engine.raw_world_mut().get_mut::<Self>(entity)) {
            return change(component);
        }
        if !engine.contains_resource::<Self>() { engine.insert_resource(Self::default()); }
        if let Some(resource) = engine.get_resource_mut::<Self>() { change(resource); }
    }
}

/// What auto exposure multiplies the brightness of the picture with now. A resource,
/// while it is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AutoExposure(pub f32);

/// How far away auto focus makes things sharp now. A resource, while it is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AutoFocus(pub f32);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_can_be_turned_into_light_and_back() {
        for tone_mapper in [ToneMapper::Off, ToneMapper::Aces, ToneMapper::Neutral, ToneMapper::Reinhard] {
            for gamma in [1.8, 2.2] {
                let post = PostProcessing { tone_mapper, gamma, ..PostProcessing::default() };
                for color in [Vec3::new(0.0, 0.02, 0.2), Vec3::new(0.5, 0.8, 0.97)] {
                    let shown = post.shown(post.light_for(color));
                    assert!(shown.abs_diff_eq(color, 0.001), "{tone_mapper:?}: {color} came back as {shown}");
                }
            }
        }
    }

    #[test]
    fn white_balance_changes_the_colour_of_grey_but_not_how_bright_it_is() {
        let white = |temperature, tint| PostProcessing { temperature, tint, ..PostProcessing::default() }.white_balance();
        assert_eq!(white(0.0, 0.0), Vec3::ONE);
        let (warm, green) = (white(1.0, 0.0), white(0.0, -1.0));
        assert!(warm.x > 1.0 && warm.z < 1.0, "warm is {warm}");
        assert!(green.y > 1.0 && green.x < 1.0 && green.z < 1.0, "green is {green}");
        for gain in [warm, green] {
            assert!((gain.dot(Vec3::new(0.2126, 0.7152, 0.0722)) - 1.0).abs() < 0.0001, "{gain} isn't as bright as grey");
        }
    }

    #[test]
    fn the_scene_decides_before_the_game_and_the_project_about_gi() {
        let mut engine = Engine::new();
        PostProcessing::change(&mut engine, |post| {
            post.exposure = 2.0;
            post.gi_mode = GlobalIlluminationMode::Off;
        });
        assert_eq!(crate::build_render_frame(&engine).post_processing.exposure, 2.0);

        let camera = engine.spawn_actor("camera").with(PostProcessing { exposure: 3.0, ..PostProcessing::default() }).build();
        let frame = crate::build_render_frame(&engine);
        assert_eq!(frame.post_processing.exposure, 3.0);
        assert!(matches!(frame.post_processing.gi_mode, GlobalIlluminationMode::Off));

        PostProcessing::change(&mut engine, |post| post.exposure = 4.0);
        assert_eq!(camera.get_component::<PostProcessing>(&engine).unwrap().exposure, 4.0);
        engine.insert_resource(AutoExposure(0.5));
        engine.insert_resource(AutoFocus(7.0));
        let post = crate::build_render_frame(&engine).post_processing;
        assert_eq!((post.exposure, post.depth_of_field.focus_distance), (2.0, 7.0));
    }
}
