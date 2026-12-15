use super::*;

pub(super) fn install(lua: &Lua, env: &Table) -> mlua::Result<()> {
    let model = lua.create_table()?;
    model.set("available", cfg!(feature = "gltf_models"))?;
    #[cfg(feature = "gltf_models")]
    {
        model.set("load", lua.create_function(|lua, (path, name): (String, String)| {
            if !path.to_ascii_lowercase().ends_with(".glb") {
                return Err(mlua::Error::external("Model.load requires an embedded GLB asset"));
            }
            with_context(|engine, _, _, _, _, _| {
                let context = engine.get_resource::<crate::LuaProjectContext>()
                    .ok_or_else(|| mlua::Error::external("No Lua project context"))?;
                let file = context.resolve_existing(&path).map_err(mlua::Error::external)?;
                let project = context.project().root().canonicalize().map_err(mlua::Error::external)?;
                if !file.starts_with(project.join("assets")) || !file.is_file() {
                    return Err(mlua::Error::external("Model.load requires a regular file under project assets/"));
                }
                verify_embedded_glb(&file)?;
                let options = vetrace_render::GltfLoadOptions {
                    root_name: Some(name), import_collisions: false, import_lights: false,
                    ..vetrace_render::GltfLoadOptions::default()
                };
                let report = vetrace_render::load_gltf_scene_with_options(engine, file, options)
                    .map_err(mlua::Error::external)?;
                lua.create_userdata(EntityProxy::live(report.root))
            })
        })?)?;
        model.set("play", lua.create_function(|_, (proxy, clip): (AnyUserData, String)| {
            let target = proxy.borrow::<EntityProxy>()?.target;
            with_live_actor(target, |engine, actor| {
                let Some(player) = actor.get_component_mut::<vetrace_animation::AnimationPlayer>(engine) else {
                    return Ok(false);
                };
                if player.active_clip().is_some_and(|current| current.name == clip) && player.playing {
                    return Ok(true);
                }
                Ok(player.play_named(&clip))
            })
        })?)?;
    }
    env.set("Model", model)
}

#[cfg(feature = "gltf_models")]
fn verify_embedded_glb(path: &std::path::Path) -> mlua::Result<()> {
    use std::io::Read;

    let fail = || mlua::Error::external("Model.load requires an entirely embedded GLB 2.0 asset");
    let mut file = std::fs::File::open(path).map_err(mlua::Error::external)?;
    let mut header = [0; 20];
    file.read_exact(&mut header).map_err(mlua::Error::external)?;
    if &header[..8] != b"glTF\x02\x00\x00\x00" || &header[16..20] != b"JSON" {
        return Err(fail());
    }
    let size = u32::from_le_bytes(header[12..16].try_into().unwrap()) as usize;
    if size > 4 * 1024 * 1024 { return Err(fail()); }
    let mut json = vec![0; size];
    file.read_exact(&mut json).map_err(mlua::Error::external)?;
    let doc: serde_json::Value = serde_json::from_slice(&json).map_err(mlua::Error::external)?;
    for field in ["buffers", "images"] {
        if doc[field].as_array().is_some_and(|items| items.iter().any(|item| item.get("uri").is_some())) {
            return Err(fail());
        }
    }
    Ok(())
}

#[cfg(all(test, feature = "gltf_models"))]
mod tests {
    use super::verify_embedded_glb;

    #[test]
    fn model_loader_rejects_external_buffer_and_image_uris() {
        let dir = std::env::temp_dir().join(format!("vetrace-model-sandbox-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("fixture.glb");
        for (json, expected) in [
            (r#"{"asset":{"version":"2.0"},"buffers":[{"byteLength":1}],"images":[{"bufferView":0}]}"#, true),
            (r#"{"asset":{"version":"2.0"},"buffers":[{"uri":"../../hidden.bin","byteLength":1}]}"#, false),
            (r#"{"asset":{"version":"2.0"},"images":[{"uri":"https://example.com/external.png"}]}"#, false),
        ] {
            let mut fixture = b"glTF\x02\x00\x00\x00".to_vec();
            fixture.extend_from_slice(&(20 + json.len() as u32).to_le_bytes());
            fixture.extend_from_slice(&(json.len() as u32).to_le_bytes());
            fixture.extend_from_slice(b"JSON");
            fixture.extend_from_slice(json.as_bytes());
            std::fs::write(&path, fixture).unwrap();
            assert_eq!(verify_embedded_glb(&path).is_ok(), expected);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
