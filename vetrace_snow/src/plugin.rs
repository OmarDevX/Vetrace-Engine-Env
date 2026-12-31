use std::any::Any;
use std::collections::HashMap;
use std::error::Error;

use glam::{Vec2, Vec3};
use vetrace_core::{ComponentManager, Engine, Entity, GlobalTransform, Plugin, Stage, Transform};
use vetrace_render::{Material, MeshAsset, MeshHandle, ModelPart, PrimitiveShape, RenderAssets, Renderable, Shape};

use crate::field::{Field, Mesh, Place};
use crate::{Print, Snow, Surface};

/// Covers the ground of every [`Snow`], and shows what presses into it.
#[derive(Default)]
pub struct SnowPlugin;

impl SnowPlugin {
    pub fn new() -> Self { Self }
}

/// What a `Snow` has made.
struct Cover {
    field: Field,
    of: Ground,
    snow: Snow,
    material: Material,
    /// `true` for tiles, `false` for blocks.
    pieces: HashMap<(bool, Place), (Entity, MeshHandle)>,
    /// Where bodies were when they last pressed it.
    #[cfg(feature = "physics")]
    bodies: HashMap<Entity, (Vec3, Vec3)>,
}

/// What snow lies on, and where that is.
type Ground = Vec<(Below, GlobalTransform)>;

#[derive(Clone, Copy, PartialEq)]
enum Below {
    /// A mesh and its revision.
    Mesh(MeshHandle, u64),
    /// Half the size of a cube, or of a plane, which has no height.
    Box(Vec3),
}

impl Below {
    fn triangles(self, assets: &RenderAssets) -> Vec<[Vec3; 3]> {
        match self {
            Self::Mesh(mesh, _) => {
                let Some(mesh) = assets.meshes.get(&mesh.0) else { return Vec::new(); };
                let corner = |i: u32| mesh.vertices.get(i as usize).map(|vertex| vertex.position);
                let all = (0..mesh.vertices.len() as u32).collect();
                let indices = if mesh.indices.is_empty() { &all } else { &mesh.indices };
                indices.chunks_exact(3).filter_map(|corners| Some([corner(corners[0])?, corner(corners[1])?, corner(corners[2])?])).collect()
            }
            Self::Box(half) => {
                let corner = |i: usize| half * Vec3::new(((i & 1) * 2) as f32 - 1.0, (i & 2) as f32 - 1.0, ((i & 4) / 2) as f32 - 1.0);
                let sides = [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]];
                sides.into_iter().flat_map(|side| { let [a, b, c, d] = side.map(corner); [[a, b, c], [a, c, d]] }).collect()
            }
        }
    }
}

/// A mesh that a `Snow` has made.
struct Piece(Entity, MeshHandle);

impl Plugin for SnowPlugin {
    fn name(&self) -> &'static str { "snow" }
    fn dependencies(&self) -> Vec<&'static str> { Vec::new() }
    /// After everything has moved.
    fn update_stage(&self) -> Stage { Stage::RenderExtract }

    fn initialize(&mut self, engine: &mut Engine) -> Result<(), Box<dyn Error>> {
        if let Some(components) = engine.get_resource_mut::<ComponentManager>() { components.register_reflected::<Snow>(); }
        Ok(())
    }

    fn update(&mut self, engine: &mut Engine, dt: f32) -> Result<(), Box<dyn Error>> {
        remove_leftovers(engine);
        let snowy: Vec<Entity> = engine.raw_world().query::<Snow>().into_iter().map(|(entity, _)| entity).collect();
        for entity in snowy {
            let Some(mut cover) = cover(engine, entity) else { continue; };
            #[cfg(feature = "physics")]
            press_bodies(engine, &mut cover);
            cover.field.snow_for(dt);
            show(engine, entity, &mut cover);
            engine.raw_world_mut().insert(entity, cover);
        }
        Ok(())
    }

    fn as_any_mut(&mut self) -> &mut dyn Any { self }
}

/// Presses something into all snow that is there, until it is refilled.
pub fn press(engine: &mut Engine, print: &Print) {
    let (sin, cos) = print.yaw.sin_cos();
    let half = print.size.abs() / 2.0;
    let round = half.min_element() * 0.9;
    let center = Vec2::new(print.position.x, print.position.z);
    let reach = Vec2::splat(half.length());
    let share = print.depth.clamp(0.0, 1.0);
    for (_, cover) in engine.raw_world_mut().query_mut::<Cover>() {
        cover.field.press(center - reach, center + reach, |at, ground, top| {
            let from = at - center;
            let across = Vec2::new(from.x * cos - from.y * sin, from.x * sin + from.y * cos).abs() - half + round;
            let inside = across.max(Vec2::ZERO).length() + across.max_element().min(0.0) < round;
            inside.then_some(top + (ground - top) * share)
        });
    }
}

/// The snow above and below a position, if there is any. The highest one counts.
pub fn surface(engine: &Engine, position: Vec3) -> Option<Surface> {
    let covers = engine.raw_world().query::<Cover>().into_iter();
    covers.filter_map(|(_, cover)| cover.field.surface(Vec2::new(position.x, position.z))).max_by(|a, b| a.height.total_cmp(&b.height))
}

/// Takes the cover of a `Snow` out of the world, made anew if something it depends on has
/// changed. None if there is no ground yet.
fn cover(engine: &mut Engine, entity: Entity) -> Option<Cover> {
    let ground = ground(engine, entity);
    let snow = engine.raw_world().get::<Snow>(entity)?.clone();
    let known = engine.raw_world_mut().remove::<Cover>(entity);
    if let Some(cover) = known {
        if cover.of == ground && cover.snow == snow { return Some(cover); }
        for (piece, _) in cover.pieces.into_values() { remove_piece(engine, piece); }
    }
    let assets = engine.get_resource::<RenderAssets>()?;
    let mut triangles = Vec::new();
    for (below, place) in &ground {
        let placed = |corner: Vec3| place.translation + place.rotation * (place.scale * corner);
        triangles.extend(below.triangles(assets).into_iter().map(|corners| corners.map(placed)));
    }
    Some(Cover {
        field: Field::cover(&snow, &triangles)?,
        of: ground,
        snow,
        material: Material::default(),
        pieces: HashMap::new(),
        #[cfg(feature = "physics")]
        bodies: HashMap::new(),
    })
}

/// What the parent of a `Snow` shows, or itself if it has none.
fn ground(engine: &Engine, entity: Entity) -> Ground {
    let world = engine.raw_world();
    let below = engine.actor(entity).and_then(|actor| actor.parent(engine)).map_or(entity, |parent| parent.entity());
    let parts = world.query::<ModelPart>().into_iter().filter(|(part, of)| of.0 == below && !world.has::<Piece>(*part)).map(|(part, _)| part);
    let Some(assets) = engine.get_resource::<RenderAssets>() else { return Vec::new(); };
    let shown = std::iter::once(below).chain(parts).filter_map(|part| {
        let what = match world.get::<Renderable>(part)?.mesh {
            Some(mesh) => Below::Mesh(mesh, assets.meshes.get(&mesh.0)?.revision),
            None => {
                let shape = world.get::<Shape>(part)?;
                let half = shape.size.abs() / 2.0;
                match shape.primitive {
                    PrimitiveShape::Cube => Below::Box(half),
                    PrimitiveShape::Plane | PrimitiveShape::Quad => Below::Box(Vec3::new(half.x, 0.0, half.z)),
                    PrimitiveShape::Sphere | PrimitiveShape::Capsule => return None,
                }
            }
        };
        Some((what, world.get::<GlobalTransform>(part)?.clone()))
    });
    let mut ground: Ground = shown.collect();
    ground.sort_by_key(|(what, _)| if let Below::Mesh(mesh, _) = what { mesh.0 } else { 0 });
    ground
}

/// Lets what moves by physics press the snow down, except for characters, who have feet.
#[cfg(feature = "physics")]
fn press_bodies(engine: &Engine, cover: &mut Cover) {
    let Some(physics) = engine.get_resource::<vetrace_physics::PhysicsState>() else { return; };
    let mut bodies = HashMap::new();
    for body in physics.moving_colliders() {
        if engine.raw_world().has::<vetrace_physics::CharacterBody3D>(body.entity) { continue; }
        let place = (body.low, body.high);
        let still = |before: &(Vec3, Vec3)| before.0.distance(place.0).max(before.1.distance(place.1)) < 0.01;
        if let Some(before) = cover.bodies.get(&body.entity).filter(|before| still(before)) {
            bodies.insert(body.entity, *before);
            continue;
        }
        bodies.insert(body.entity, place);
        let flat = |at: Vec3| Vec2::new(at.x, at.z);
        let low = body.low.y;
        cover.field.press(flat(body.low), flat(body.high), |at, ground, top| {
            if low > top { return None; }
            // From a bit below, in case it has sunk in.
            let from = Vec3::new(at.x, ground - 0.1, at.y);
            body.above(from, top - from.y).map(|up| from.y + up)
        });
    }
    cover.bodies = bodies;
}

/// Makes the meshes of what has changed.
fn show(engine: &mut Engine, entity: Entity, cover: &mut Cover) {
    let tiles = std::mem::take(&mut cover.field.changed_tiles).into_iter().map(|place| (true, place));
    let blocks = std::mem::take(&mut cover.field.changed_blocks).into_iter().map(|place| (false, place));
    for key in blocks.chain(tiles).collect::<Vec<_>>() {
        let (tile, place) = key;
        let mesh = if tile { cover.field.tile_mesh(place) } else { Some(cover.field.block_mesh(place)) };
        let mesh = mesh.filter(|mesh| !mesh.indices.is_empty());
        match (mesh, cover.pieces.get(&key).copied()) {
            (Some(Mesh { vertices, indices }), known) => {
                let Some(assets) = engine.get_resource_mut::<RenderAssets>() else { return; };
                let mesh = MeshAsset { name: "snow".to_owned(), vertices, indices, revision: 0 };
                if let Some((_, handle)) = known {
                    assets.set_mesh(handle, mesh);
                    continue;
                }
                let handle = assets.insert_mesh(mesh);
                let renderable = Renderable { mesh: Some(handle), visible: true, ..Renderable::default() };
                let piece = engine
                    .spawn_actor("Snow")
                    .with(Transform::default())
                    .with(cover.material.clone())
                    .with(renderable)
                    .with(ModelPart(entity))
                    .with(Piece(entity, handle))
                    .build();
                cover.pieces.insert(key, (piece.entity(), handle));
            }
            (None, Some((piece, _))) => {
                remove_piece(engine, piece);
                cover.pieces.remove(&key);
            }
            (None, None) => {}
        }
    }

    let material = engine.raw_world().get::<Material>(entity).cloned().unwrap_or_default();
    if material == cover.material { return; }
    for (piece, _) in cover.pieces.values() { engine.raw_world_mut().insert(*piece, material.clone()); }
    cover.material = material;
}

fn remove_piece(engine: &mut Engine, piece: Entity) {
    let mesh = engine.raw_world().get::<Piece>(piece).map(|piece| piece.1);
    if let (Some(mesh), Some(assets)) = (mesh, engine.get_resource_mut::<RenderAssets>()) { assets.meshes.remove(&mesh.0); }
    if let Some(actor) = engine.actor(piece) { actor.despawn(engine); }
}

/// The pieces of snow that is gone.
fn remove_leftovers(engine: &mut Engine) {
    let world = engine.raw_world();
    let gone = world.query::<Piece>().into_iter().filter(|(_, piece)| !world.has::<Snow>(piece.0)).map(|(entity, _)| entity);
    for piece in gone.collect::<Vec<_>>() { remove_piece(engine, piece); }
    let bare = engine.raw_world().query::<Cover>().into_iter().filter(|(entity, _)| !engine.raw_world().has::<Snow>(*entity));
    for entity in bare.map(|(entity, _)| entity).collect::<Vec<_>>() { engine.raw_world_mut().remove::<Cover>(entity); }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pieces(engine: &Engine) -> usize {
        let world = engine.raw_world();
        let shown = world.query::<Piece>();
        let assets = engine.get_resource::<RenderAssets>().unwrap();
        // Shown in the same frame, so that nothing is missing when it takes over.
        assert!(shown.iter().all(|(entity, piece)| assets.meshes.contains_key(&piece.1.0) && world.has::<GlobalTransform>(*entity)));
        shown.len()
    }

    #[test]
    fn snow_covers_its_parent_and_goes_with_it() {
        let mut engine = Engine::new();
        let mut assets = RenderAssets::default();
        let corner = |x: f32, z: f32| vetrace_render::MeshVertex { position: Vec3::new(x, 0.0, z), ..Default::default() };
        let vertices = vec![corner(-5.0, -5.0), corner(5.0, -5.0), corner(-5.0, 5.0), corner(5.0, 5.0)];
        let mesh = assets.insert_mesh(MeshAsset { name: "ground".into(), vertices, indices: vec![0, 2, 1, 1, 2, 3], revision: 0 });
        engine.insert_resource(assets);
        let place = Transform { translation: Vec3::new(20.0, 3.0, 0.0), ..Default::default() };
        let ground = engine.spawn_actor("Ground").with(place).with(Renderable { mesh: Some(mesh), visible: true, ..Default::default() }).build();
        let snow = engine.spawn_actor("Snow").with(Snow { drifts: 0.0, ..Snow::default() }).with(Material { roughness: 0.7, ..Default::default() }).build();
        snow.set_parent(&mut engine, ground).unwrap();
        let mut plugin = SnowPlugin::new();
        let mut frame = |engine: &mut Engine| plugin.update(engine, 0.01).unwrap();

        frame(&mut engine);
        assert_eq!(pieces(&engine), 1);
        let at = Vec3::new(20.8, 0.0, 0.9);
        assert!((surface(&engine, at).unwrap().height - 3.25).abs() < 0.001);
        assert_eq!(surface(&engine, Vec3::ZERO), None);
        let materials = engine.raw_world().query::<Piece>();
        assert_eq!(engine.raw_world().get::<Material>(materials[0].0).unwrap().roughness, 0.7);

        press(&mut engine, &Print { position: at, size: Vec2::new(0.1, 0.3), depth: 0.8, ..Print::default() });
        frame(&mut engine);
        assert!(pieces(&engine) > 1);
        let depth = |engine: &Engine, x: f32, z: f32| surface(engine, at + Vec3::new(x, 0.0, z)).unwrap().depth;
        assert!((depth(&engine, 0.0, 0.0) - 0.05).abs() < 0.002);
        assert!(depth(&engine, 0.0, 0.12) < 0.06 && depth(&engine, 0.12, 0.0) > 0.12, "a print is longer than wide");

        // Deeper snow is new snow, and without any, nothing stays.
        snow.get_component_mut::<Snow>(&mut engine).unwrap().depth = 0.5;
        frame(&mut engine);
        assert_eq!(pieces(&engine), 1);
        assert!((depth(&engine, 0.0, 0.0) - 0.5).abs() < 0.001);
        ground.despawn(&mut engine);
        frame(&mut engine);
        assert_eq!(pieces(&engine), 0);
        assert_eq!(engine.get_resource::<RenderAssets>().unwrap().meshes.len(), 1);
    }

    #[test]
    fn snow_lies_on_cubes_and_planes() {
        for (primitive, top) in [(PrimitiveShape::Cube, 1.5), (PrimitiveShape::Plane, 1.0)] {
            let mut engine = Engine::new();
            engine.insert_resource(RenderAssets::default());
            let place = Transform { translation: Vec3::Y, ..Default::default() };
            let shown = Renderable { visible: true, ..Default::default() };
            let shape = Shape { primitive, size: Vec3::new(6.0, 1.0, 4.0) };
            engine.spawn_actor("Ground").with(place).with(shown).with(shape).with(Snow { drifts: 0.0, ..Snow::default() }).build();
            SnowPlugin::new().update(&mut engine, 0.0).unwrap();
            let height = surface(&engine, Vec3::new(2.0, 0.0, -1.0)).unwrap().height;
            assert!((height - top - 0.25).abs() < 0.001, "{primitive:?}: {height}");
            assert_eq!(surface(&engine, Vec3::new(2.0, 0.0, 3.0)), None);
        }
    }
}
