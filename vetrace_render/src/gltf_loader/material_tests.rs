use super::*;
use serde_json::{json, Value};

const CUBE: [[f32; 3]; 8] = [
    [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0],
    [0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0],
];
/// Counter-clockwise seen from outside.
const CUBE_FACES: [[usize; 4]; 6] = [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [3, 7, 6, 2], [0, 4, 7, 3], [1, 2, 6, 5]];

/// Loads a GLB with one mesh of `faces` cube sides, which share no vertices.
fn load(faces: usize, material: Value) -> (MeshAsset, Material) {
    let mut bytes = Vec::new();
    let mut views = Vec::new();
    let mut push = |data: Vec<f32>| {
        views.push(json!({ "buffer": 0, "byteOffset": bytes.len(), "byteLength": data.len() * 4 }));
        bytes.extend(data.iter().flat_map(|v| v.to_le_bytes()));
    };
    let corners = || CUBE_FACES[..faces].iter().flat_map(|f| [f[0], f[1], f[2], f[0], f[2], f[3]]);
    push(corners().flat_map(|corner| CUBE[corner]).collect());
    push(corners().flat_map(|corner| [CUBE[corner][0], CUBE[corner][1]]).collect());
    push(corners().flat_map(|corner| [CUBE[corner][0] + 5.0, CUBE[corner][1]]).collect());
    let count = faces * 6;
    let extensions = [
        "KHR_materials_emissive_strength", "KHR_materials_ior", "KHR_materials_transmission", "KHR_texture_transform",
    ];
    let json = json!({
        "asset": { "version": "2.0" },
        "extensionsUsed": extensions, "extensionsRequired": extensions,
        "scene": 0, "scenes": [{ "nodes": [0] }], "nodes": [{ "mesh": 0 }],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0, "TEXCOORD_0": 1, "TEXCOORD_1": 2 }, "material": 0 }] }],
        "materials": [material],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": count, "type": "VEC3", "min": [0, 0, 0], "max": [1, 1, 1] },
            { "bufferView": 1, "componentType": 5126, "count": count, "type": "VEC2" },
            { "bufferView": 2, "componentType": 5126, "count": count, "type": "VEC2" },
        ],
        "bufferViews": views,
        "buffers": [{ "byteLength": bytes.len() }],
        "textures": [{ "source": 0 }],
        "images": [{ "uri": "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==" }],
    });
    let mut json = serde_json::to_vec(&json).unwrap();
    json.resize(json.len().next_multiple_of(4), b' ');
    let mut glb = b"glTF\x02\0\0\0".to_vec();
    glb.extend((28 + json.len() as u32 + bytes.len() as u32).to_le_bytes());
    for (kind, chunk) in [(b"JSON", &json), (b"BIN\0", &bytes)] {
        glb.extend((chunk.len() as u32).to_le_bytes());
        glb.extend(kind);
        glb.extend(chunk);
    }

    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("vetrace-material-{}-{id}.glb", std::process::id()));
    std::fs::write(&path, glb).unwrap();
    let mut engine = Engine::new();
    let loaded = load_gltf_scene(&mut engine, &path);
    std::fs::remove_file(&path).unwrap();
    loaded.unwrap();

    let renderable = engine.raw_world().query::<Renderable>().into_iter().map(|(_, r)| r.clone()).find(|r| r.mesh.is_some()).unwrap();
    let assets = engine.get_resource::<RenderAssets>().unwrap();
    (assets.meshes[&renderable.mesh.unwrap().0].clone(), assets.materials[&renderable.material.unwrap().0].clone())
}

fn transmissive(extensions: Value) -> Value {
    let mut material = json!({
        "pbrMetallicRoughness": { "metallicFactor": 0.0, "roughnessFactor": 0.0 },
        "extensions": { "KHR_materials_transmission": { "transmissionFactor": 1.0 } },
    });
    material["extensions"].as_object_mut().unwrap().extend(extensions.as_object().unwrap().clone());
    material
}

#[test]
fn closed_transmissive_shapes_are_solid_glass() {
    let (_, material) = load(6, transmissive(json!({ "KHR_materials_ior": { "ior": 1.33 } })));
    assert!(material.is_glass && !material.thin_glass);
    assert_eq!(material.ior, 1.33);
    // Renderers without refraction have to see through it too.
    assert_eq!(material.alpha_mode, AlphaMode::Blend);
    assert!(material.alpha < 0.5);
}

#[test]
fn open_transmissive_sheets_are_thin_unless_they_have_a_thickness() {
    let (_, sheet) = load(1, transmissive(json!({})));
    assert!(sheet.is_glass && sheet.thin_glass);
    let (_, box_without_a_side) = load(5, transmissive(json!({})));
    assert!(box_without_a_side.thin_glass);
    let (_, thick) = load(1, transmissive(json!({ "KHR_materials_volume": { "thicknessFactor": 0.1 } })));
    assert!(thick.is_glass && !thick.thin_glass);
}

#[test]
fn metal_and_partly_transmissive_materials_stay_opaque() {
    let mut metal = transmissive(json!({}));
    metal["pbrMetallicRoughness"]["metallicFactor"] = json!(1.0);
    let mut masked = transmissive(json!({}));
    masked["extensions"]["KHR_materials_transmission"]["transmissionTexture"] = json!({ "index": 0 });
    let mut slight = transmissive(json!({}));
    slight["extensions"]["KHR_materials_transmission"]["transmissionFactor"] = json!(0.2);
    for material in [metal, masked, slight, json!({})] {
        let (_, material) = load(6, material);
        assert!(!material.is_glass);
        assert_eq!((material.alpha_mode, material.alpha), (AlphaMode::Opaque, 1.0));
    }
}

#[test]
fn emission_keeps_its_strength() {
    let (_, lamp) = load(6, json!({
        "emissiveFactor": [1.0, 0.5, 0.0],
        "extensions": { "KHR_materials_emissive_strength": { "emissiveStrength": 12.0 } },
    }));
    assert_eq!(lamp.emissive, Vec3::new(12.0, 6.0, 0.0));
    let (_, plain) = load(6, json!({ "emissiveFactor": [1.0, 0.5, 0.0] }));
    assert_eq!(plain.emissive, Vec3::new(1.0, 0.5, 0.0));
}

#[test]
fn texture_transforms_and_uv_sets_move_the_mesh_coordinates() {
    let textured = |info: Value| json!({ "pbrMetallicRoughness": { "baseColorTexture": info } });
    let uvs = |info: Value| load(1, textured(info)).0.vertices.iter().map(|v| v.uv).collect::<Vec<_>>();
    // The first side's corners, in the order `load` writes them.
    let plain = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [0.0, 0.0], [1.0, 1.0], [1.0, 0.0]].map(Vec2::from_array);
    assert_eq!(uvs(json!({ "index": 0 })), plain);
    assert_eq!(uvs(json!({ "index": 0, "texCoord": 1 })), plain.map(|uv| uv + Vec2::X * 5.0));

    let turned = uvs(json!({ "index": 0, "extensions": { "KHR_texture_transform": {
        "offset": [0.5, 0.25], "rotation": std::f32::consts::FRAC_PI_2, "scale": [2.0, 3.0],
    } } }));
    for (uv, before) in turned.iter().zip(plain) {
        // A quarter turn counter-clockwise takes right to up, which is -V.
        let expected = Vec2::new(0.5 + before.y * 3.0, 0.25 - before.x * 2.0);
        assert!((*uv - expected).length() < 1.0e-5, "{before} became {uv}, not {expected}");
    }
    let replaced = uvs(json!({ "index": 0, "extensions": { "KHR_texture_transform": { "texCoord": 1 } } }));
    assert_eq!(replaced, plain.map(|uv| uv + Vec2::X * 5.0));
}
