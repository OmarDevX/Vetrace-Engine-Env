//! The shape of snow, apart from the engine.

use std::collections::{BTreeMap, BTreeSet};

use glam::{Vec2, Vec3, Vec4};
use vetrace_render::MeshVertex;

use crate::{Snow, Surface};

/// Size of the cells of untouched snow, in meters. Ground that is too large for
/// `MOST_CELLS` of them gets larger ones.
const CELL: f32 = 0.4;
const MOST_CELLS: f32 = 1024.0;
/// Pressed snow has this many smaller cells along each of those.
const FINE: i32 = 16;
/// A tile is the piece of snow that gets smaller cells at once.
const TILE_CELLS: i32 = 4;
const TILE: i32 = TILE_CELLS * FINE;
/// Cells along the side of a block, which is one mesh of untouched snow.
const BLOCK: i32 = 64;
const BLOCK_TILES: i32 = BLOCK / TILE_CELLS;
/// The tile that was pressed first is smoothed again when there are more.
const MOST_TILES: usize = 256;
/// What always stays below a foot.
const THINNEST: f32 = 0.02;
/// How far from what presses the snow still moves.
const REACH: f32 = 0.35;
/// Rise over run of the sides of a print.
const STEEPNESS: f32 = 2.4;
/// Height of the snow that is pushed out beside a print, for each meter of its depth.
const RIM: f32 = 0.22;
/// Prints are gone once they are this shallow.
const GONE: f32 = 0.004;

pub(crate) type Place = (i32, i32);

pub(crate) struct Mesh {
    pub vertices: Vec<MeshVertex>,
    pub indices: Vec<u32>,
}

struct Tile {
    /// How much higher each of its points is than untouched snow. Those on the far sides
    /// are in the next tiles.
    raised: Vec<f32>,
    touched: f64,
    filled: f64,
}

impl Tile {
    /// Counted from its corner, or from that of any other tile.
    fn raised_at(&self, x: i32, z: i32) -> f32 { self.raised[(z.rem_euclid(TILE) * TILE + x.rem_euclid(TILE)) as usize] }
}

pub(crate) struct Field {
    snow: Snow,
    cell: f32,
    origin: Vec2,
    /// How many cells there are.
    size: [i32; 2],
    /// Of each corner of a cell. NaN where there is no ground.
    top: Vec<f32>,
    depth: Vec<f32>,
    normals: Vec<Vec3>,
    tiles: BTreeMap<Place, Tile>,
    time: f64,
    /// What has to be shown anew.
    pub changed_tiles: BTreeSet<Place>,
    pub changed_blocks: BTreeSet<Place>,
}

fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Random but always the same, from 0 to 1.
fn random(x: i32, z: i32, seed: u32) -> f32 {
    let mut value = (x as u32).wrapping_mul(0x8da6_b343) ^ (z as u32).wrapping_mul(0xd816_3841) ^ seed.wrapping_mul(0xcb1a_b31f);
    value = (value ^ (value >> 13)).wrapping_mul(0x5bd1_e995);
    value = (value ^ (value >> 15)).wrapping_mul(0x27d4_eb2f);
    ((value ^ (value >> 16)) & 0xff_ffff) as f32 / 0xff_ffff as f32
}

/// The same, but it changes smoothly over a distance of 1.
fn noise(at: Vec2, seed: u32) -> f32 {
    let low = at.floor();
    let part = at - low;
    let part = part * part * (Vec2::splat(3.0) - part * 2.0);
    let (x, z) = (low.x as i32, low.y as i32);
    let row = |z| random(x, z, seed) + (random(x + 1, z, seed) - random(x, z, seed)) * part.x;
    row(z) + (row(z + 1) - row(z)) * part.y
}

impl Field {
    /// Snow on top of triangles, unless there are none.
    pub fn cover(snow: &Snow, triangles: &[[Vec3; 3]]) -> Option<Self> {
        let corners = || triangles.iter().flatten().map(|corner| Vec2::new(corner.x, corner.z)).filter(|corner| corner.is_finite());
        let low = corners().reduce(Vec2::min)?;
        let extent = corners().reduce(Vec2::max)? - low;
        if extent.min_element() <= 0.0 { return None; }
        let cell = CELL.max(extent.max_element() / MOST_CELLS);
        let cells = |length: f32| ((length / cell - 0.001).ceil() as i32).max(1);
        let size = [cells(extent.x), cells(extent.y)];
        let nodes = ((size[0] + 1) * (size[1] + 1)) as usize;
        let mut field = Self {
            snow: snow.clone(),
            cell,
            origin: low,
            size,
            top: vec![f32::NAN; nodes],
            depth: vec![0.0; nodes],
            normals: vec![Vec3::Y; nodes],
            tiles: BTreeMap::new(),
            time: 0.0,
            changed_tiles: BTreeSet::new(),
            changed_blocks: BTreeSet::new(),
        };
        for triangle in triangles { field.lay_on(triangle); }
        field.let_it_snow();
        let blocks = |cells: i32| (cells + BLOCK - 1) / BLOCK;
        field.changed_blocks = (0..blocks(size[1])).flat_map(|z| (0..blocks(size[0])).map(move |x| (x, z))).collect();
        Some(field)
    }

    /// Takes in the height of a triangle of the ground. The highest one counts.
    fn lay_on(&mut self, [a, b, c]: &[Vec3; 3]) {
        let flat = |corner: &Vec3| (Vec2::new(corner.x, corner.z) - self.origin) / self.cell;
        let (fa, fb, fc) = (flat(a), flat(b), flat(c));
        let area = (fb - fa).perp_dot(fc - fa);
        if !(area.abs() > 1.0e-9) { return; }
        // Corners that are just beside an edge count, so that no gaps stay between triangles.
        let low = (fa.min(fb).min(fc) - 0.001).ceil().max(Vec2::ZERO);
        let high = (fa.max(fb).max(fc) + 0.001).floor().min(Vec2::new(self.size[0] as f32, self.size[1] as f32));
        for z in low.y as i32..=high.y as i32 {
            for x in low.x as i32..=high.x as i32 {
                let at = Vec2::new(x as f32, z as f32);
                let (v, w) = ((at - fa).perp_dot(fc - fa) / area, (fb - fa).perp_dot(at - fa) / area);
                if v < -0.001 || w < -0.001 || v + w > 1.001 { continue; }
                let height = a.y + (b.y - a.y) * v + (c.y - a.y) * w;
                let node = self.node(x, z);
                self.top[node] = self.top[node].max(height);
            }
        }
    }

    /// Turns the height of the ground into that of the snow.
    fn let_it_snow(&mut self) {
        let ground = self.top.clone();
        let limit = self.snow.max_slope.to_radians().tan().min(1.0e6);
        for z in 0..=self.size[1] {
            for x in 0..=self.size[0] {
                let node = self.node(x, z);
                if ground[node].is_nan() { continue; }
                let slope = self.slope(&ground, x, z).length();
                let at = self.origin + Vec2::new(x as f32, z as f32) * self.cell;
                // Wide drifts, and long ripples across the wind.
                let drift = noise(at / 5.0, self.snow.seed) * 0.6
                    + noise(at / 1.7 + 40.0, self.snow.seed) * 0.25
                    + noise(Vec2::new(at.x * 0.9 + at.y * 0.5, at.y * 0.25 - at.x * 0.4) + 90.0, self.snow.seed) * 0.15;
                let depth = self.snow.depth.max(0.0)
                    * (1.0 + (drift * 2.0 - 1.0) * self.snow.drifts.clamp(0.0, 1.0))
                    * (1.0 - smooth(limit * 0.6, limit, slope))
                    * smooth(0.0, 0.25, ground[node] - self.snow.lowest);
                self.depth[node] = depth;
                // Where it ends, it dips into the ground.
                self.top[node] = ground[node] + depth - 0.06 * (1.0 - smooth(0.0, 0.05, depth));
            }
        }
        for z in 0..=self.size[1] {
            for x in 0..=self.size[0] {
                let slope = self.slope(&self.top, x, z);
                let node = self.node(x, z);
                self.normals[node] = Vec3::new(-slope.x, 1.0, -slope.y).normalize();
            }
        }
    }

    fn slope(&self, heights: &[f32], x: i32, z: i32) -> Vec2 {
        let along = |low: Place, high: Place| {
            let at = |(x, z): Place| self.inside(x, z).then(|| heights[self.node(x, z)]).filter(|height| !height.is_nan());
            let here = at((x, z));
            match (at(low).or(here), at(high).or(here)) {
                (Some(a), Some(b)) => (b - a) / self.cell / if at(low).is_some() && at(high).is_some() { 2.0 } else { 1.0 },
                _ => 0.0,
            }
        };
        Vec2::new(along((x - 1, z), (x + 1, z)), along((x, z - 1), (x, z + 1)))
    }

    fn inside(&self, x: i32, z: i32) -> bool { x >= 0 && z >= 0 && x <= self.size[0] && z <= self.size[1] }

    fn node(&self, x: i32, z: i32) -> usize { (z * (self.size[0] + 1) + x) as usize }

    /// Whether a cell has any snow to show.
    fn snowy(&self, x: i32, z: i32) -> bool {
        if x < 0 || z < 0 || x >= self.size[0] || z >= self.size[1] { return false; }
        let corners = [self.node(x, z), self.node(x + 1, z), self.node(x, z + 1), self.node(x + 1, z + 1)];
        corners.iter().all(|corner| !self.top[*corner].is_nan()) && corners.iter().any(|corner| self.depth[*corner] > 0.0)
    }

    fn step(&self) -> f32 { self.cell / FINE as f32 }

    /// Something of untouched snow at a small cell's corner, on the triangles that show it.
    fn untouched<T>(&self, of: &[T], x: i32, z: i32) -> T
    where
        T: Copy + std::ops::Add<Output = T> + std::ops::Sub<Output = T> + std::ops::Mul<f32, Output = T>,
    {
        let cell = |at: i32, size: i32| at.div_euclid(FINE).clamp(0, size - 1);
        let (cx, cz) = (cell(x, self.size[0]), cell(z, self.size[1]));
        let (u, v) = ((x - cx * FINE) as f32 / FINE as f32, (z - cz * FINE) as f32 / FINE as f32);
        // Corners on an edge only take what is there: there may be no ground beyond it.
        let corner = |right, down| of[self.node(cx + if u > 0.0 { right } else { 0 }, cz + if v > 0.0 { down } else { 0 })];
        let [a, b, c, d] = [corner(0, 0), corner(1, 0), corner(0, 1), corner(1, 1)];
        if u + v <= 1.0 { a + (b - a) * u + (c - a) * v } else { d + (c - d) * (1.0 - u) + (b - d) * (1.0 - v) }
    }

    fn raised(&self, x: i32, z: i32) -> f32 {
        let tile = self.tiles.get(&(x.div_euclid(TILE), z.div_euclid(TILE)));
        tile.map_or(0.0, |tile| tile.raised_at(x, z))
    }

    /// The snow at a place, if it has any.
    pub fn surface(&self, at: Vec2) -> Option<Surface> {
        let fine = (at - self.origin) / self.step();
        let nearest = fine.round();
        let (x, z) = (nearest.x as i32, nearest.y as i32);
        if !fine.is_finite() || !self.snowy(x.div_euclid(FINE), z.div_euclid(FINE)) { return None; }
        let raised = self.raised(x, z);
        Some(Surface {
            height: self.untouched(&self.top, x, z) + raised,
            depth: (self.untouched(&self.depth, x, z) + raised).max(0.0),
        })
    }

    /// Presses the snow from `low` to `high` down to the height that `under` gives, if that
    /// is lower. It gets the place, the height of the ground and that of the snow.
    pub fn press(&mut self, low: Vec2, high: Vec2, under: impl Fn(Vec2, f32, f32) -> Option<f32>) {
        let step = self.step();
        let from = ((low - self.origin - REACH) / step).floor().max(Vec2::ZERO);
        let to = ((high - self.origin + REACH) / step).ceil().min(Vec2::new((self.size[0] * FINE) as f32, (self.size[1] * FINE) as f32));
        if !(to.x > from.x && to.y > from.y) { return; }
        let (left, near) = (from.x as i32, from.y as i32);
        let (width, length) = (to.x as i32 - left + 1, to.y as i32 - near + 1);

        // Of the points around it: how far it is to one that was pressed down, and how deep
        // that one is.
        let mut raised = vec![0.0_f32; (width * length) as usize];
        let mut away = vec![(f32::INFINITY, 0.0_f32); raised.len()];
        let mut pressed = false;
        for z in 0..length {
            for x in 0..width {
                let (fx, fz, i) = (left + x, near + z, (z * width + x) as usize);
                raised[i] = self.raised(fx, fz);
                let depth = self.untouched(&self.depth, fx, fz);
                if !(depth > THINNEST) { continue; }
                let top = self.untouched(&self.top, fx, fz);
                let at = self.origin + Vec2::new(fx as f32, fz as f32) * step;
                let Some(down_to) = under(at, top - depth, top + raised[i]) else { continue; };
                let lower = (down_to - top).max(THINNEST - depth);
                if lower < raised[i] - 0.0005 {
                    raised[i] = lower;
                    away[i] = (0.0, -lower);
                    pressed = true;
                }
            }
        }
        if !pressed { return; }
        measure(&mut away, width, length, step);

        for z in 0..length {
            for x in 0..width {
                let i = (z * width + x) as usize;
                let (fx, fz, (far, deep)) = (left + x, near + z, away[i]);
                if far > 0.0 && far < REACH && deep > 0.0 && self.untouched(&self.depth, fx, fz) > THINNEST {
                    let at = self.origin + Vec2::new(fx as f32, fz as f32) * step;
                    let crumbs = noise(at / 0.045, 7) * 0.65 + noise(at / 0.02, 8) * 0.35;
                    // The side crumbles into a slope, and what was pushed out lies beside it.
                    let slope = far * (STEEPNESS * (0.7 + 0.6 * crumbs)) - deep;
                    if slope < raised[i] { raised[i] = slope; }
                    let beside = far - deep / STEEPNESS;
                    if beside > 0.0 && raised[i] > -0.01 {
                        let width = 0.03 + deep * 0.14;
                        let rim = deep * RIM * (0.35 + 1.3 * crumbs) * (beside / width) * (1.0 - beside / width).exp();
                        raised[i] = raised[i].max(rim * smooth(REACH, REACH * 0.6, far));
                    }
                }
                self.raise(fx, fz, raised[i]);
            }
        }
        while self.tiles.len() > MOST_TILES {
            let Some(oldest) = self.tiles.iter().min_by(|a, b| a.1.touched.total_cmp(&b.1.touched)).map(|(place, _)| *place) else { break; };
            self.smooth_over(oldest);
        }
    }

    fn raise(&mut self, x: i32, z: i32, to: f32) {
        if (to - self.raised(x, z)).abs() < 0.0002 { return; }
        // Points on the edge show in the tile before it as well, which has to be as fine.
        let tile = |at: i32| at.div_euclid(TILE);
        for tz in tile(z - 1).max(0)..=tile(z + 1) {
            for tx in tile(x - 1).max(0)..=tile(x + 1) {
                let place = (tx, tz);
                let shows_it = (tx == tile(x) || x == (tx + 1) * TILE) && (tz == tile(z) || z == (tz + 1) * TILE);
                if shows_it && !self.tiles.contains_key(&place) {
                    self.tiles.insert(place, Tile { raised: vec![0.0; (TILE * TILE) as usize], touched: self.time, filled: self.time });
                    self.changed_blocks.insert((tx.div_euclid(BLOCK_TILES), tz.div_euclid(BLOCK_TILES)));
                }
                if self.tiles.contains_key(&place) { self.changed_tiles.insert(place); }
            }
        }
        let time = self.time;
        if let Some(tile) = self.tiles.get_mut(&(tile(x), tile(z))) {
            tile.raised[(z.rem_euclid(TILE) * TILE + x.rem_euclid(TILE)) as usize] = to;
            tile.touched = time;
        }
    }

    /// Lets it snow for some seconds.
    pub fn snow_for(&mut self, seconds: f32) {
        self.time += f64::from(seconds.max(0.0));
        if self.snow.refill_minutes <= 0.0 { return; }
        // One tile at a time, since each has to be shown anew.
        let next = self.tiles.iter().min_by(|a, b| a.1.filled.total_cmp(&b.1.filled)).map(|(place, tile)| (*place, tile.filled));
        let Some((place, filled)) = next else { return; };
        let passed = (self.time - filled) as f32;
        if passed < 2.0 { return; }
        let fallen = self.snow.depth * passed / (self.snow.refill_minutes * 60.0);
        let soften = (fallen / self.snow.depth.max(0.01) * 4.0).min(0.2);
        let mut raised = Vec::with_capacity((TILE * TILE) as usize);
        for z in place.1 * TILE..(place.1 + 1) * TILE {
            for x in place.0 * TILE..(place.0 + 1) * TILE {
                let around = (self.raised(x - 1, z) + self.raised(x + 1, z) + self.raised(x, z - 1) + self.raised(x, z + 1)) / 4.0;
                let now = self.raised(x, z);
                let softer = now + (around - now) * soften;
                // More of it falls into holes than stays on what sticks out.
                raised.push(if softer < 0.0 { (softer + fallen).min(0.0) } else { (softer - fallen * 0.3).max(0.0) });
            }
        }
        let gone = raised.iter().all(|height| height.abs() < GONE);
        if let Some(tile) = self.tiles.get_mut(&place) {
            tile.raised = raised;
            tile.filled = self.time;
        }
        for z in place.1 - 1..=place.1 + 1 {
            for x in place.0 - 1..=place.0 + 1 {
                if self.tiles.contains_key(&(x, z)) { self.changed_tiles.insert((x, z)); }
            }
        }
        if gone { self.smooth_over(place); }
    }

    /// Takes the small cells away again.
    fn smooth_over(&mut self, place: Place) {
        // Nothing may stick out along its edges, which others show too.
        for i in 0..=TILE {
            for (x, z) in [(i, 0), (i, TILE), (0, i), (TILE, i)] { self.set(place.0 * TILE + x, place.1 * TILE + z, 0.0); }
        }
        self.tiles.remove(&place);
        self.changed_tiles.insert(place);
        self.changed_blocks.insert((place.0.div_euclid(BLOCK_TILES), place.1.div_euclid(BLOCK_TILES)));
    }

    /// Like `raise`, but only where there are small cells already.
    fn set(&mut self, x: i32, z: i32, to: f32) {
        let place = (x.div_euclid(TILE), z.div_euclid(TILE));
        let Some(tile) = self.tiles.get_mut(&place) else { return; };
        let height = &mut tile.raised[(z.rem_euclid(TILE) * TILE + x.rem_euclid(TILE)) as usize];
        if *height == to { return; }
        *height = to;
        for tz in (z - 1).div_euclid(TILE)..=(z + 1).div_euclid(TILE) {
            for tx in (x - 1).div_euclid(TILE)..=(x + 1).div_euclid(TILE) {
                if self.tiles.contains_key(&(tx, tz)) { self.changed_tiles.insert((tx, tz)); }
            }
        }
    }

    /// The mesh of a tile, unless it is as smooth as the block around it.
    pub fn tile_mesh(&self, place: Place) -> Option<Mesh> {
        self.tiles.get(&place)?;
        let (left, near, step) = (place.0 * TILE, place.1 * TILE, self.step());
        let side = TILE + 1;
        // With one more point on each side, for the slopes.
        let wide = (side + 2) as usize;
        let around = [-1, 0, 1].map(|z| [-1, 0, 1].map(|x| self.tiles.get(&(place.0 + x, place.1 + z))));
        let mut raised = Vec::with_capacity(wide * wide);
        for z in -1..=side {
            let row = around[(z.div_euclid(TILE) + 1) as usize];
            raised.extend((-1..=side).map(|x| row[(x.div_euclid(TILE) + 1) as usize].map_or(0.0, |tile| tile.raised_at(x, z))));
        }
        let mut vertices = Vec::with_capacity((side * side) as usize);
        for z in 0..side {
            for x in 0..side {
                let i = (z + 1) as usize * wide + (x + 1) as usize;
                let slope = Vec3::new(raised[i + 1] - raised[i - 1], 0.0, raised[i + wide] - raised[i - wide]) / (2.0 * step);
                let (fx, fz) = (left + x, near + z);
                if fx > self.size[0] * FINE || fz > self.size[1] * FINE {
                    vertices.push(MeshVertex::default());
                    continue;
                }
                let normal: Vec3 = self.untouched(&self.normals, fx, fz);
                vertices.push(self.vertex(fx, fz, step, self.untouched(&self.top, fx, fz) + raised[i], normal - slope * normal.y));
            }
        }
        let mut indices = Vec::with_capacity((TILE * TILE * 6) as usize);
        for (x, z) in (0..TILE_CELLS).flat_map(|z| (0..TILE_CELLS).map(move |x| (x, z))) {
            if !self.snowy(place.0 * TILE_CELLS + x, place.1 * TILE_CELLS + z) { continue; }
            for z in z * FINE..(z + 1) * FINE {
                indices.extend((x * FINE..(x + 1) * FINE).flat_map(|x| two_triangles(x, z, side)));
            }
        }
        Some(Mesh { vertices, indices })
    }

    /// The mesh of a block, without the tiles that show their part of it themselves.
    pub fn block_mesh(&self, place: Place) -> Mesh {
        let (left, near) = (place.0 * BLOCK, place.1 * BLOCK);
        let side = BLOCK + 1;
        let mut vertices = Vec::with_capacity((side * side) as usize);
        for z in near..near + side {
            for x in left..left + side {
                let node = self.inside(x, z).then(|| self.node(x, z)).filter(|node| !self.top[*node].is_nan());
                vertices.push(node.map_or_else(MeshVertex::default, |node| self.vertex(x, z, self.cell, self.top[node], self.normals[node])));
            }
        }
        let cells = (0..BLOCK).flat_map(|z| (0..BLOCK).map(move |x| (x, z)));
        let shown = cells.filter(|(x, z)| {
            let (x, z) = (left + x, near + z);
            self.snowy(x, z) && !self.tiles.contains_key(&(x.div_euclid(TILE_CELLS), z.div_euclid(TILE_CELLS)))
        });
        Mesh { vertices, indices: shown.flat_map(|(x, z)| two_triangles(x, z, side)).collect() }
    }

    fn vertex(&self, x: i32, z: i32, step: f32, height: f32, normal: Vec3) -> MeshVertex {
        let at = self.origin + Vec2::new(x as f32, z as f32) * step;
        let normal = normal.normalize_or_zero();
        let tangent = (Vec3::X - normal * normal.x).normalize_or_zero();
        MeshVertex {
            position: Vec3::new(at.x, height, at.y),
            normal,
            // One picture for each meter.
            uv: at,
            tangent: Vec4::new(tangent.x, tangent.y, tangent.z, -1.0),
            ..MeshVertex::default()
        }
    }
}

/// Fills in how far each point is from those at 0, and what the nearest of them has.
fn measure(away: &mut [(f32, f32)], width: i32, length: i32, step: f32) {
    let mut look = |x: i32, z: i32, around: [(i32, i32); 4]| {
        for (dx, dz) in around {
            let (nx, nz) = (x + dx, z + dz);
            if nx < 0 || nz < 0 || nx >= width || nz >= length { continue; }
            let (far, deep) = away[(nz * width + nx) as usize];
            let far = far + step * if dx != 0 && dz != 0 { std::f32::consts::SQRT_2 } else { 1.0 };
            let here = &mut away[(z * width + x) as usize];
            if far < here.0 { *here = (far, deep); }
        }
    };
    for z in 0..length {
        for x in 0..width { look(x, z, [(-1, 0), (-1, -1), (0, -1), (1, -1)]); }
    }
    for z in (0..length).rev() {
        for x in (0..width).rev() { look(x, z, [(1, 0), (1, 1), (0, 1), (-1, 1)]); }
    }
}

/// The two triangles of a cell, seen from above.
fn two_triangles(x: i32, z: i32, side: i32) -> [u32; 6] {
    let [a, b, c, d] = [z * side + x, z * side + x + 1, (z + 1) * side + x, (z + 1) * side + x + 1].map(|corner| corner as u32);
    [a, c, b, b, c, d]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square of ground of 12 meters, whose height is that of `ground`.
    fn field(snow: Snow, ground: impl Fn(f32, f32) -> f32) -> Field {
        let corner = |x: i32, z: i32| Vec3::new(x as f32, ground(x as f32, z as f32), z as f32);
        let cells = (-6..6).flat_map(|z| (-6..6).map(move |x| (x, z)));
        let triangles = cells.flat_map(|(x, z)| {
            let [a, b, c, d] = [corner(x, z), corner(x + 1, z), corner(x, z + 1), corner(x + 1, z + 1)];
            [[a, c, b], [b, c, d]]
        });
        Field::cover(&snow, &triangles.collect::<Vec<_>>()).unwrap()
    }

    fn even() -> Snow { Snow { drifts: 0.0, ..Snow::default() } }

    fn press_ball(field: &mut Field, center: Vec3, radius: f32) {
        let at = Vec2::new(center.x, center.z);
        field.press(at - radius, at + radius, |place, _, _| {
            let inside = radius * radius - place.distance_squared(at);
            (inside > 0.0).then(|| center.y - inside.sqrt())
        });
    }

    /// Every edge of all shown triangles must be shared, or lie on the edge of the ground.
    fn holes(field: &Field) -> usize {
        let blocks = [(0, 0)].into_iter().map(|place| field.block_mesh(place));
        let tiles = field.tiles.keys().filter_map(|place| field.tile_mesh(*place));
        let mut covered = 0.0_f64;
        let mut lowest = f32::MAX;
        for mesh in blocks.chain(tiles) {
            for corners in mesh.indices.chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|i| mesh.vertices[corners[i] as usize].position);
                let up = (b - a).cross(c - a);
                assert!(up.y > 0.0, "a triangle faces down");
                covered += f64::from(up.y) / 2.0;
                lowest = lowest.min(a.y);
            }
        }
        assert!(lowest > -0.7, "something is at {lowest}");
        ((covered - 144.0).abs() * 1000.0) as usize
    }

    #[test]
    fn snow_lies_on_flat_ground_but_not_on_steep_slopes_and_low_places() {
        let field = field(Snow { lowest: 0.0, ..even() }, |x, _| if x < -2.0 { -1.0 } else if x > 2.0 { (x - 2.0) * 3.0 } else { 1.0 });
        let at = |x: f32| field.surface(Vec2::new(x, 0.0));
        let flat = at(0.0).unwrap();
        assert!((flat.height - 1.25).abs() < 0.001 && (flat.depth - 0.25).abs() < 0.001, "{flat:?}");
        for bare in [-4.0, 4.0] { assert!(at(bare).is_none_or(|snow| snow.depth < 0.001), "at {bare}: {:?}", at(bare)); }
        assert_eq!(at(20.0), None);
    }

    #[test]
    fn a_ball_leaves_its_shape_and_a_rim() {
        let mut field = field(even(), |_, _| 0.0);
        assert_eq!(field.tiles.len(), 0);
        press_ball(&mut field, Vec3::new(0.3, 0.35, 0.2), 0.3);
        let at = |x: f32| field.surface(Vec2::new(x, 0.2)).unwrap().height;
        assert!((at(0.3) - 0.05).abs() < 0.004, "below the ball: {}", at(0.3));
        assert!((at(0.45) - 0.0902).abs() < 0.01, "beside its middle: {}", at(0.45));
        let rim = (60..90).map(|x| at(x as f32 / 100.0)).fold(0.0, f32::max);
        assert!(rim > 0.255 && rim < 0.33, "the rim is at {rim}");
        assert!((at(1.5) - 0.25).abs() < 0.0001);
        // The same ball doesn't push out more and more.
        press_ball(&mut field, Vec3::new(0.3, 0.35, 0.2), 0.3);
        let again = (60..90).map(|x| field.surface(Vec2::new(x as f32 / 100.0, 0.2)).unwrap().height).fold(0.0, f32::max);
        assert!((again - rim).abs() < 0.001, "{rim}, then {again}");
    }

    #[test]
    fn pressed_snow_has_no_holes_where_tiles_meet() {
        let mut field = field(Snow::default(), |x, z| (x * 0.4).sin() * 0.3 + z * 0.05);
        assert_eq!(holes(&field), 0);
        for i in 0..40 {
            let along = i as f32 * 0.21 - 4.0;
            press_ball(&mut field, Vec3::new(along, 0.3 + (along * 0.4).sin() * 0.3 + along * 0.04, along * 0.8), 0.25);
        }
        assert!(field.tiles.len() > 5);
        assert_eq!(holes(&field), 0);
        // Tiles show the same heights along the edges that they share, and those next to
        // untouched snow end where that does.
        for (x, z) in field.tiles.keys().copied().collect::<Vec<_>>() {
            let mesh = field.tile_mesh((x, z)).unwrap();
            for i in 0..=TILE {
                let edge = mesh.vertices[(i * (TILE + 1) + TILE) as usize].position;
                let next = field.tile_mesh((x + 1, z)).map(|next| next.vertices[(i * (TILE + 1)) as usize].position);
                let untouched = field.untouched(&field.top, (x + 1) * TILE, z * TILE + i);
                assert!((edge.y - next.map_or(untouched, |next| next.y)).abs() < 0.0001, "{x} {z} at {i}");
            }
        }
    }

    #[test]
    fn snow_has_all_its_points_where_the_ground_ends_in_steps() {
        let mut field = Field::cover(&even(), &[[Vec3::ZERO, Vec3::new(0.0, 0.0, 8.0), Vec3::new(8.0, 0.0, 0.0)]]).unwrap();
        press_ball(&mut field, Vec3::new(3.8, 0.3, 3.8), 0.4);
        assert!(!field.tiles.is_empty());
        for place in field.tiles.keys() {
            let mesh = field.tile_mesh(*place).unwrap();
            assert!(mesh.indices.iter().all(|corner| mesh.vertices[*corner as usize].position.is_finite()), "in tile {place:?}");
        }
    }

    #[test]
    fn falling_snow_fills_prints_until_nothing_is_left_of_them() {
        let mut field = field(Snow { refill_minutes: 1.0, ..even() }, |_, _| 0.0);
        press_ball(&mut field, Vec3::new(0.8, 0.3, 0.8), 0.25);
        let depth = |field: &Field| field.surface(Vec2::splat(0.8)).unwrap().depth;
        let fresh = depth(&field);
        for _ in 0..400 { field.snow_for(0.05); }
        let later = depth(&field);
        assert!(later > fresh + 0.04 && later < 0.2, "{fresh}, then {later}");
        for _ in 0..1600 { field.snow_for(0.05); }
        assert_eq!(field.tiles.len(), 0);
        assert!((depth(&field) - 0.25).abs() < 0.001);
        assert_eq!(holes(&field), 0);
    }

    #[test]
    fn long_tracks_smooth_their_oldest_part() {
        let ground = [[Vec3::ZERO, Vec3::new(0.0, 0.0, 400.0), Vec3::new(400.0, 0.0, 0.0)]];
        let mut field = Field::cover(&even(), &ground).unwrap();
        let tracks = (0..MOST_TILES + 60).map(|i| Vec2::new(0.8 + (i % 100) as f32 * 1.6, 0.8 + (i / 100) as f32 * 3.2));
        for at in tracks.clone() {
            field.snow_for(0.1);
            press_ball(&mut field, Vec3::new(at.x, 0.3, at.y), 0.25);
        }
        assert_eq!(field.tiles.len(), MOST_TILES);
        let (first, last) = (tracks.clone().next().unwrap(), tracks.last().unwrap());
        let depth = |at: Vec2| field.surface(at).unwrap().depth;
        assert!(depth(first) > 0.24 && depth(last) < 0.1, "{} and {}", depth(first), depth(last));
    }
}
