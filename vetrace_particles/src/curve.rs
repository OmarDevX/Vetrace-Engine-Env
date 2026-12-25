use glam::Vec4;
use serde::{Deserialize, Serialize};

/// A number that changes over a particle's life, drawn through points of
/// `[moment, value]`. Moments go from 0, when it appears, to 1, when it dies.
///
/// ```
/// use vetrace_particles::Curve;
///
/// let grow_then_shrink = Curve::new([[0.0, 0.0], [0.2, 1.0], [1.0, 0.0]]);
/// assert_eq!(grow_then_shrink.at(0.1), 0.5);
/// ```
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "Vec<[f32; 2]>")]
pub struct Curve(Vec<[f32; 2]>);

/// A color that changes over a particle's life, blended between stops of
/// `[moment, red, green, blue, alpha]`.
///
/// ```
/// use vetrace_particles::Gradient;
///
/// let red_that_fades = Gradient::new([[0.0, 1.0, 0.0, 0.0, 1.0], [1.0, 1.0, 0.0, 0.0, 0.0]]);
/// assert_eq!(red_that_fades.at(0.5).w, 0.5);
/// ```
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "Vec<[f32; 5]>")]
pub struct Gradient(Vec<[f32; 5]>);

impl Curve {
    /// Points may come in any order. Without any, the value is 1.
    pub fn new(points: impl Into<Vec<[f32; 2]>>) -> Self { Self(in_order(points.into())) }

    pub fn constant(value: f32) -> Self { Self(vec![[0.0, value]]) }

    pub fn points(&self) -> &[[f32; 2]] { &self.0 }

    pub fn at(&self, moment: f32) -> f32 {
        between(&self.0, moment).map_or(1.0, |(a, b, share)| a[1] + (b[1] - a[1]) * share)
    }
}

impl Gradient {
    /// Stops may come in any order. Without any, the color is white.
    pub fn new(stops: impl Into<Vec<[f32; 5]>>) -> Self { Self(in_order(stops.into())) }

    pub fn constant(color: Vec4) -> Self {
        let [red, green, blue, alpha] = color.to_array();
        Self(vec![[0.0, red, green, blue, alpha]])
    }

    pub fn stops(&self) -> &[[f32; 5]] { &self.0 }

    pub fn at(&self, moment: f32) -> Vec4 {
        let color = |stop: &[f32; 5]| Vec4::new(stop[1], stop[2], stop[3], stop[4]);
        between(&self.0, moment).map_or(Vec4::ONE, |(a, b, share)| color(a).lerp(color(b), share))
    }
}

impl From<Vec<[f32; 2]>> for Curve {
    fn from(points: Vec<[f32; 2]>) -> Self { Self::new(points) }
}

impl From<Vec<[f32; 5]>> for Gradient {
    fn from(stops: Vec<[f32; 5]>) -> Self { Self::new(stops) }
}

fn in_order<const N: usize>(mut points: Vec<[f32; N]>) -> Vec<[f32; N]> {
    points.sort_by(|a, b| a[0].total_cmp(&b[0]));
    points
}

/// The points on both sides of a moment, and how far it is from the first to
/// the second. The ends carry on beyond the outermost points.
fn between<const N: usize>(points: &[[f32; N]], moment: f32) -> Option<(&[f32; N], &[f32; N], f32)> {
    let (first, last) = (points.first()?, points.last()?);
    let after = points.iter().position(|point| point[0] > moment);
    Some(match after {
        Some(0) => (first, first, 0.0),
        None => (last, last, 0.0),
        Some(after) => {
            let (a, b) = (&points[after - 1], &points[after]);
            (a, b, (moment - a[0]) / (b[0] - a[0]))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_blend_between_points_and_hold_beyond_them() {
        let curve = Curve::new([[0.8, 0.0], [0.2, 2.0]]);
        assert_eq!([0.0, 0.2, 0.5, 0.8, 1.0].map(|moment| curve.at(moment)), [2.0, 2.0, 1.0, 0.0, 0.0]);
        assert_eq!(Curve::new([]).at(0.3), 1.0);
        let step = Curve::new([[0.0, 0.0], [0.5, 0.0], [0.5, 1.0]]);
        assert_eq!((step.at(0.49), step.at(0.5)), (0.0, 1.0));
        assert_eq!(Gradient::constant(Vec4::new(0.1, 0.2, 0.3, 0.4)).at(0.9), Vec4::new(0.1, 0.2, 0.3, 0.4));
    }

    #[test]
    fn scenes_store_plain_lists_of_points() {
        let curve = Curve::new([[0.0, 0.5], [1.0, 0.25]]);
        assert_eq!(serde_json::to_string(&curve).unwrap(), "[[0.0,0.5],[1.0,0.25]]");
        assert_eq!(serde_json::from_str::<Curve>("[[1,0.25],[0,0.5]]").unwrap(), curve);
    }
}
