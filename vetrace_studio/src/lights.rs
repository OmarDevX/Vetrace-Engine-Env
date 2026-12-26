//! The lights that Studio adds, ready to be seen: bright enough, and with shadows.
//! And the exposure that suits them.

use glam::Vec3;
use vetrace_atmosphere::Atmosphere;
use vetrace_core::{Actor, Engine, Transform};
use vetrace_render::{DirectionalLight, PointLight, PostProcessing, ShadowMode, SpotLight};
use vetrace_scene::{SceneComponent, SceneNode, SceneTransform};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightKind {
    Sky,
    Directional,
    Point,
    Spot,
}

impl LightKind {
    pub const ALL: [Self; 4] = [Self::Sky, Self::Directional, Self::Point, Self::Spot];

    pub fn label(self) -> &'static str {
        match self {
            Self::Sky => "Sun and Sky",
            Self::Directional => "Directional Light",
            Self::Point => "Point Light",
            Self::Spot => "Spot Light",
        }
    }
}

fn sun() -> DirectionalLight {
    DirectionalLight {
        direction: Vec3::new(-0.5, -0.7, -0.6),
        color: Vec3::ONE,
        intensity: 4.0,
        shadow_mode: ShadowMode::Soft,
    }
}

/// Adds a light. A scene that has a sun already only gets the sky for it.
pub(crate) fn spawn_light(engine: &mut Engine, kind: LightKind) -> Actor {
    let has_sun = !engine.raw_world().query::<DirectionalLight>().is_empty();
    let name = if kind == LightKind::Sky && has_sun { "Sky" } else { kind.label() };
    let above = Transform { translation: Vec3::new(0.0, 3.0, 0.0), ..Transform::default() };
    match kind {
        LightKind::Sky if has_sun => engine.spawn_actor(name).with(Transform::default()).with(Atmosphere::default()).build(),
        LightKind::Sky => engine.spawn_actor(name).with(Transform::default()).with(Atmosphere::default()).with(sun()).build(),
        LightKind::Directional => engine.spawn_actor(name).with(Transform::default()).with(sun()).build(),
        LightKind::Point => {
            let light = PointLight { intensity: 20.0, shadow_mode: ShadowMode::Soft, ..PointLight::default() };
            engine.spawn_actor(name).with(above).with(light).build()
        }
        LightKind::Spot => {
            let light = SpotLight {
                direction: Vec3::NEG_Y,
                intensity: 40.0,
                shadow_mode: ShadowMode::Soft,
                ..SpotLight::default()
            };
            engine.spawn_actor(name).with(above).with(light).build()
        }
    }
}

pub(crate) const POST_PROCESSING: &str = "Post Processing";

pub(crate) fn post_processing() -> PostProcessing {
    PostProcessing { auto_exposure: true, ..PostProcessing::default() }
}

/// What new 3D scenes start with, so that they can be seen.
pub(crate) fn light_nodes() -> [SceneNode; 2] {
    let node = |name: &str, components| SceneNode {
        id: uuid::Uuid::new_v4().to_string(),
        name: name.to_owned(),
        transform: SceneTransform::default(),
        components,
        children: Vec::new(),
    };
    [
        node(LightKind::Sky.label(), vec![
            SceneComponent::new("vetrace.render.directional_light", sun()),
            SceneComponent::new("vetrace.atmosphere", Atmosphere::default()),
        ]),
        node(POST_PROCESSING, vec![SceneComponent::new("vetrace.render.post_processing", post_processing())]),
    ]
}
