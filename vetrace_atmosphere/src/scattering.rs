//! Sunlight on its way through a planet's air, after Hillaire, "A Scalable and
//! Production Ready Sky and Atmosphere Rendering Technique" (2020).
//!
//! Distances are in kilometres, and light is measured in units of the sunlight
//! that arrives at the planet.

use std::f32::consts::PI;

use glam::Vec3;

use crate::table::Table;
use crate::Atmosphere;

/// Radius of the ground, and of the end of the air.
const GROUND: f32 = 6360.0;
const TOP: f32 = 6460.0;
/// Where the sky is seen from.
const EYE: f32 = GROUND + 0.2;

/// Strength of each kind of scattering on Earth, per kilometre at sea level.
const AIR: f32 = 0.0331;
const HAZE_SCATTERING: f32 = 0.003996;
const HAZE_ABSORPTION: f32 = 0.00044;
const OZONE_ABSORPTION: Vec3 = Vec3::new(0.00065, 0.001881, 0.000085);
/// Heights in which air and haze thin out to about a third.
const AIR_HEIGHT: f32 = 8.0;
const HAZE_HEIGHT: f32 = 1.2;

const TRANSMITTANCE_STEPS: usize = 40;
const SCATTERING_STEPS: usize = 20;
const SKY_STEPS: usize = 32;

/// What the air does with light, however high the sun is.
pub(crate) struct Air {
    air: Vec3,
    haze: f32,
    haze_focus: f32,
    ozone: Vec3,
    ground: Vec3,
    /// Light left after crossing the air, by height and direction.
    transmittance: Table<1>,
    /// Light that was scattered more than once, by height and the sun's.
    scattered: Table<1>,
}

/// The air at some height.
struct Local {
    air: Vec3,
    haze: f32,
    /// Share of light lost per kilometre.
    extinction: Vec3,
}

/// The sky for one height of the sun. `x` of its tables is the turn away from
/// the sun, and `y` the distance from the horizon.
pub(crate) struct Sky<'a> {
    air: &'a Air,
    sun: Vec3,
    above: Table<3>,
    below: Table<3>,
}

impl Air {
    pub fn new(atmosphere: &Atmosphere) -> Self {
        let empty = || Table::new(2, 2, |_, _| [Vec3::ZERO]);
        let mut air = Self {
            air: atmosphere.air_color.max(Vec3::ZERO) * AIR * atmosphere.air.max(0.0),
            haze: atmosphere.haze.max(0.0),
            haze_focus: atmosphere.haze_focus.clamp(0.0, 0.95),
            ozone: OZONE_ABSORPTION * atmosphere.ozone.max(0.0),
            ground: atmosphere.ground_color.clamp(Vec3::ZERO, Vec3::ONE),
            transmittance: empty(),
            scattered: empty(),
        };
        air.transmittance = Table::new(128, 48, |x, y| [air.cross(x, y)]);
        air.scattered = Table::new(32, 16, |x, y| [air.scatter_repeatedly(x, y)]);
        air
    }

    fn at(&self, radius: f32) -> Local {
        let height = (radius - GROUND).max(0.0);
        let air = self.air * (-height / AIR_HEIGHT).exp();
        let haze = self.haze * (-height / HAZE_HEIGHT).exp();
        let ozone = (1.0 - (height - 25.0).abs() / 15.0).max(0.0);
        Local {
            air,
            haze: haze * HAZE_SCATTERING,
            extinction: air + Vec3::splat(haze * (HAZE_SCATTERING + HAZE_ABSORPTION)) + self.ozone * ozone,
        }
    }

    /// Share of light that crosses the air. The table spends its entries near the
    /// horizon, where that changes fastest (Bruneton and Neyret, 2008).
    fn cross(&self, x: f32, y: f32) -> Vec3 {
        let horizon = (TOP * TOP - GROUND * GROUND).sqrt();
        let to_ground_horizon = horizon * y;
        let radius = (to_ground_horizon * to_ground_horizon + GROUND * GROUND).sqrt();
        let nearest = TOP - radius;
        let distance = nearest + x * (to_ground_horizon + horizon - nearest);
        let up = if distance <= 0.0 {
            1.0
        } else {
            let squared = horizon * horizon - to_ground_horizon * to_ground_horizon - distance * distance;
            (squared / (2.0 * radius * distance)).clamp(-1.0, 1.0)
        };
        let step = distance / TRANSMITTANCE_STEPS as f32;
        let depth: Vec3 = (0..TRANSMITTANCE_STEPS)
            .map(|index| self.at(radius_after(radius, up, (index as f32 + 0.5) * step)).extinction * step)
            .sum();
        exp(-depth)
    }

    /// Sunlight that arrives at a height, with the sun at an angle whose cosine is
    /// `up`.
    fn sunlight(&self, radius: f32, up: f32) -> Vec3 {
        // The sun sets gradually, as it is not a point.
        const HALF_SUN: f32 = 0.005;
        let sine = (GROUND / radius).min(1.0);
        let horizon = -(1.0 - sine * sine).sqrt();
        let visible = smoothstep(-HALF_SUN, HALF_SUN, up - horizon);
        if visible == 0.0 { return Vec3::ZERO; }

        let up = up.max(horizon);
        let edge = (TOP * TOP - GROUND * GROUND).sqrt();
        let to_ground_horizon = (radius * radius - GROUND * GROUND).max(0.0).sqrt();
        let nearest = TOP - radius;
        let x = (distance_to(TOP, radius, up) - nearest) / (to_ground_horizon + edge - nearest);
        self.transmittance.at(x, to_ground_horizon / edge)[0] * visible
    }

    /// Light that arrives at a height after it was scattered more than once.
    fn rescattered(&self, radius: f32, up: f32) -> Vec3 {
        self.scattered.at(up * 0.5 + 0.5, (radius - GROUND) / (TOP - GROUND))[0]
    }

    fn scatter_repeatedly(&self, x: f32, y: f32) -> Vec3 {
        const RINGS: usize = 8;
        const PER_RING: usize = 4;
        let radius = GROUND + 0.01 + y * (TOP - GROUND - 0.02);
        let up = x * 2.0 - 1.0;
        let sun = Vec3::new((1.0 - up * up).max(0.0).sqrt(), up, 0.0);
        let mut twice = Vec3::ZERO;
        let mut kept = Vec3::ZERO;
        for index in 0..RINGS * PER_RING {
            let y = 1.0 - 2.0 * ((index / PER_RING) as f32 + 0.5) / RINGS as f32;
            // By symmetry, half a turn is enough.
            let angle = PI * ((index % PER_RING) as f32 + 0.5) / PER_RING as f32;
            let flat = (1.0 - y * y).sqrt();
            let direction = Vec3::new(flat * angle.cos(), y, flat * angle.sin());
            let path = self.march(radius, direction, sun, SCATTERING_STEPS, |local, sunlight, _| {
                let scattering = local.air + Vec3::splat(local.haze);
                [scattering * sunlight / (4.0 * PI), scattering]
            });
            twice += path.light[0] + path.end * self.ground / PI;
            kept += path.light[1];
        }
        let directions = (RINGS * PER_RING) as f32;
        // Each further time keeps the same share of the light: a geometric series.
        (twice / directions) / (Vec3::ONE - (kept / directions).min(Vec3::splat(0.99)))
    }

    /// Follows a ray until it leaves the air or meets the ground, adding up what
    /// `source` gives per kilometre.
    fn march<const N: usize>(
        &self,
        radius: f32,
        direction: Vec3,
        sun: Vec3,
        steps: usize,
        source: impl Fn(&Local, Vec3, Vec3) -> [Vec3; N],
    ) -> March<N> {
        let ground = distance_to_ground(radius, direction.y);
        let length = ground.unwrap_or_else(|| distance_to(TOP, radius, direction.y));
        let start = Vec3::new(0.0, radius, 0.0);
        let mut left = Vec3::ONE;
        let mut light = [Vec3::ZERO; N];
        let mut near = 0.0;
        for index in 1..=steps {
            // Shorter steps up close, where the air is thickest.
            let share = index as f32 / steps as f32;
            let far = length * share * share;
            let point = start + direction * (near + far) * 0.5;
            let radius = point.length();
            let up = point.dot(sun) / radius;
            let local = self.at(radius);
            let kept = exp(-local.extinction * (far - near));
            let step = left * (Vec3::ONE - kept) / local.extinction.max(Vec3::splat(1.0e-9));
            let sources = source(&local, self.sunlight(radius, up), self.rescattered(radius, up));
            for (light, source) in light.iter_mut().zip(sources) { *light += source * step; }
            left *= kept;
            near = far;
        }
        let end = ground.map_or(Vec3::ZERO, |distance| {
            let up = (start + direction * distance).normalize().dot(sun);
            left * (self.sunlight(GROUND, up) * up.max(0.0) + self.rescattered(GROUND, up) * PI)
        });
        March { light, end }
    }

    /// Share of the sun's light that reaches the scene.
    pub fn sun_transmittance(&self, sun: Vec3) -> Vec3 { self.sunlight(EYE, sun.y) }

    pub fn sky(&self, sun: Vec3) -> Sky<'_> {
        // Turned so that the sun is towards +X.
        let turned = Vec3::new((1.0 - sun.y * sun.y).max(0.0).sqrt(), sun.y, 0.0);
        let table = |side: f32| {
            Table::new(32, 64, move |x, y| {
                // The inverse of `Sky::radiance`.
                let away = 1.0 - 2.0 * x * x;
                let up = horizon() + side * (y * y).max(1.0e-6) * (1.0 - side * horizon());
                let flat = (1.0 - up * up).max(0.0).sqrt();
                let direction = Vec3::new(flat * away, up, flat * (1.0 - away * away).max(0.0).sqrt());
                let path = self.march(EYE, direction, turned, SKY_STEPS, |local, sunlight, rescattered| {
                    let scattering = local.air + Vec3::splat(local.haze);
                    [local.air * sunlight, Vec3::splat(local.haze) * sunlight, scattering * rescattered]
                });
                let [air, haze, rest] = path.light;
                [air, haze, rest + path.end * self.ground / PI]
            })
        };
        Sky { air: self, sun, above: table(1.0), below: table(-1.0) }
    }
}

struct March<const N: usize> {
    light: [Vec3; N],
    /// Light on the ground where the ray meets it, less what is lost on the way.
    end: Vec3,
}

impl Sky<'_> {
    /// How much brighter than real everything in the sun and the sky's light should
    /// look to an eye that adapts by some share, from 0 to 1, to how dark it is.
    pub fn adapted(&self, share: f32) -> f32 {
        const RINGS: usize = 6;
        const PER_RING: usize = 8;
        let brightness = |light: Vec3| light.dot(Vec3::new(0.2126, 0.7152, 0.0722));
        // Light on level ground, from directions spread like a matt surface sees them.
        let sky: Vec3 = (0..RINGS * PER_RING)
            .map(|index| {
                let up = (((index / PER_RING) as f32 + 0.5) / RINGS as f32).sqrt();
                let (sine, cosine) = (2.0 * PI * (index % PER_RING) as f32 / PER_RING as f32).sin_cos();
                let flat = (1.0 - up * up).sqrt();
                self.radiance(Vec3::new(flat * cosine, up, flat * sine), 0.01) * PI / (RINGS * PER_RING) as f32
            })
            .sum();
        let now = brightness(self.air.sun_transmittance(self.sun) * self.sun.y.max(0.0) + sky);
        let noon = brightness(self.air.sun_transmittance(Vec3::Y));
        (noon / now.max(1.0e-6)).powf(share.clamp(0.0, 1.0)).clamp(1.0, 12.0)
    }

    /// Light from a direction, without the sun itself. `blur` is the height over
    /// which the horizon fades, as a sine.
    pub fn radiance(&self, direction: Vec3, blur: f32) -> Vec3 {
        let toward_sun = direction.dot(self.sun);
        let flat = ((1.0 - direction.y * direction.y) * (1.0 - self.sun.y * self.sun.y)).max(0.0).sqrt();
        let away = if flat < 1.0e-6 { 1.0 } else { ((toward_sun - direction.y * self.sun.y) / flat).clamp(-1.0, 1.0) };
        let x = ((1.0 - away) * 0.5).sqrt();
        let height = direction.y - horizon();
        let half = |table: &Table<3>, side: f32| {
            let y = ((side * height).max(0.0) / (1.0 - side * horizon())).sqrt();
            let [air, haze, rest] = table.at(x, y);
            air * air_phase(toward_sun) + haze * haze_phase(toward_sun, self.air.haze_focus) + rest
        };
        let sky = smoothstep(-blur, blur, height);
        let mut light = Vec3::ZERO;
        if sky > 0.0 { light += half(&self.above, 1.0) * sky; }
        if sky < 1.0 { light += half(&self.below, -1.0) * (1.0 - sky); }
        light
    }
}

/// Sine of the horizon's height, just below 0.
fn horizon() -> f32 {
    let sine = GROUND / EYE;
    -(1.0 - sine * sine).sqrt()
}

/// Shares of light that air and haze send into each direction.
fn air_phase(cosine: f32) -> f32 { 3.0 / (16.0 * PI) * (1.0 + cosine * cosine) }

fn haze_phase(cosine: f32, focus: f32) -> f32 {
    let squared = focus * focus;
    let spread = (1.0 + squared - 2.0 * focus * cosine).max(1.0e-4);
    3.0 / (8.0 * PI) * (1.0 - squared) * (1.0 + cosine * cosine) / ((2.0 + squared) * spread * spread.sqrt())
}

/// Distance from the centre after going `distance` in a direction whose cosine
/// with "up" is `up`.
fn radius_after(radius: f32, up: f32, distance: f32) -> f32 {
    (distance * distance + 2.0 * radius * up * distance + radius * radius).sqrt()
}

/// Distance to a sphere around the starting point.
fn distance_to(sphere: f32, radius: f32, up: f32) -> f32 {
    ((radius * radius * (up * up - 1.0) + sphere * sphere).max(0.0).sqrt() - radius * up).max(0.0)
}

fn distance_to_ground(radius: f32, up: f32) -> Option<f32> {
    let squared = radius * radius * (up * up - 1.0) + GROUND * GROUND;
    (up < 0.0 && squared >= 0.0).then(|| (-radius * up - squared.sqrt()).max(0.0))
}

fn exp(value: Vec3) -> Vec3 { Vec3::new(value.x.exp(), value.y.exp(), value.z.exp()) }

pub(crate) fn smoothstep(from: f32, to: f32, value: f32) -> f32 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
