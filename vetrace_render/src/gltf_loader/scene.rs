use super::*;

pub fn load_gltf_scene(engine: &mut Engine, path: impl AsRef<Path>) -> Result<Entity> {
    Ok(load_gltf_scene_with_options(engine, path, GltfLoadOptions::default())?.root)
}

/// Actor-first GLTF scene loader.
pub fn load_gltf_actor(engine: &mut Engine, path: impl AsRef<Path>) -> Result<Actor> {
    let entity = load_gltf_scene(engine, path)?;
    engine.actor(entity).context("GLTF loader returned a dead root actor")
}

/// Convenience loader for map/blockout assets: imports visuals, authored collision
/// helper nodes, and auto static triangle-mesh colliders for visible meshes.
/// Use this only for static level geometry, not animated/dynamic props.
pub fn load_gltf_static_map(engine: &mut Engine, path: impl AsRef<Path>) -> Result<Entity> {
    Ok(load_gltf_scene_with_options(engine, path, GltfLoadOptions::static_map())?.root)
}

/// Actor-first static-map GLTF loader.
pub fn load_gltf_static_map_actor(engine: &mut Engine, path: impl AsRef<Path>) -> Result<Actor> {
    let entity = load_gltf_static_map(engine, path)?;
    engine.actor(entity).context("GLTF static-map loader returned a dead root actor")
}

pub fn load_gltf_scene_with_options(
    engine: &mut Engine,
    path: impl AsRef<Path>,
    options: GltfLoadOptions,
) -> Result<GltfLoadReport> {
    let path = path.as_ref();
    let mut file = GltfFile::read(engine, path, &options)?;
    let root_name = options
        .root_name
        .clone()
        .or_else(|| select_scene(&file.document, options.scene_index).ok()?.name().map(ToOwned::to_owned))
        .or_else(|| path.file_stem().and_then(|stem| stem.to_str()).map(ToOwned::to_owned))
        .unwrap_or_else(|| "gltf_scene".to_string());
    let root = engine
        .spawn_actor(root_name)
        .with(Transform::default())
        .tag("gltf")
        .source(path.display().to_string())
        .build();
    file.spawn(engine, root.entity(), &options)
}

/// A glTF file that was read, and what it added to `RenderAssets`. Every scene that is
/// spawned from it shares that.
pub(crate) struct GltfFile {
    path: PathBuf,
    document: gltf::Document,
    assets: GltfAssets,
    textures_loaded: usize,
}

pub(crate) struct GltfAssets {
    pub buffers: Vec<gltf::buffer::Data>,
    pub materials: Vec<MaterialHandle>,
    pub default_material: MaterialHandle,
    /// By glTF mesh and primitive, once something shows them.
    pub meshes: HashMap<(usize, usize), MeshHandle>,
}

impl GltfFile {
    pub fn read(engine: &mut Engine, path: &Path, options: &GltfLoadOptions) -> Result<Self> {
        let context = || format!("import glTF `{}`", path.display());
        let folder = path.parent();
        let gltf::Gltf { document, blob } = gltf::Gltf::open(path).with_context(context)?;
        let buffers = gltf::import_buffers(&document, folder, blob).with_context(context)?;
        select_scene(&document, options.scene_index)?;

        let default_material = render_assets_mut(engine).insert_material(Material { double_sided: false, ..Material::default() });
        let textures = if options.import_textures {
            import_textures(engine, &document, folder, &buffers)
        } else {
            Vec::new()
        };
        let materials = if options.import_materials {
            import_materials(engine, &document, &buffers, &textures)
        } else {
            Vec::new()
        };
        Ok(Self {
            path: path.to_path_buf(),
            document,
            assets: GltfAssets { buffers, materials, default_material, meshes: HashMap::new() },
            textures_loaded: textures.iter().flatten().count(),
        })
    }

    /// Adds the scene below `root`.
    pub fn spawn(&mut self, engine: &mut Engine, root: Entity, options: &GltfLoadOptions) -> Result<GltfLoadReport> {
        let Self { path, document, assets, textures_loaded } = self;
        let scene = select_scene(document, options.scene_index)?;
        let mut report = GltfLoadReport {
            root,
            path: path.clone(),
            nodes_spawned: 1,
            mesh_primitives_loaded: 0,
            materials_loaded: assets.materials.len() + 1,
            textures_loaded: *textures_loaded,
            lights_loaded: 0,
            collision_nodes_loaded: 0,
            auto_colliders_loaded: 0,
            skipped_primitives: 0,
            #[cfg(feature = "gltf_animation")]
            animations_loaded: 0,
            #[cfg(feature = "gltf_animation")]
            animation_channels_loaded: 0,
        };

        #[cfg(feature = "gltf_animation")]
        let mut node_entities = HashMap::new();

        for node in scene.nodes() {
            spawn_node(
                engine,
                node,
                root,
                assets,
                options,
                &mut report,
                #[cfg(feature = "gltf_animation")]
                &mut node_entities,
            )?;
        }

        #[cfg(feature = "gltf_animation")]
        if options.import_animations {
            import_skins(engine, document, &assets.buffers, &node_entities);
            import_animations(engine, document, &assets.buffers, root, &node_entities, &mut report)?;
        }

        // Make imported hierarchy immediately renderable even in apps that do not run
        // the optional hierarchy plugin before the first frame.
        propagate_global_transforms(engine);
        Ok(report)
    }
}
