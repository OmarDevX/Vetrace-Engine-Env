use std::path::Path;

use vetrace_core::InputState;
use vetrace_project::{ProjectPath, VetraceProject};
use vetrace_render::Camera;
use vetrace_runtime::{RuntimeMode, VetraceRuntime};
use vetrace_ui::{UIButton, UILabel, UIPanel};

fn launch() -> VetraceRuntime {
    launch_on(Some("assets/scenes/watch_room.vscene"))
}

fn launch_on(scene: Option<&str>) -> VetraceRuntime {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/last_lantern");
    let mut project = VetraceProject::load(path).unwrap();
    if let Some(scene) = scene {
        project.manifest_mut().runtime.main_scene = ProjectPath::new(scene).unwrap();
    }
    let mut runtime = VetraceRuntime::builder(project).mode(RuntimeMode::Test).build().unwrap();
    runtime.start().unwrap();
    runtime.update(1.0 / 60.0).unwrap();
    runtime
}

/// A fresh save folder holding `profile` as Last Lantern's saved profile.
fn save_folder(profile: &str) -> std::path::PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "last-lantern-profile-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("last_lantern")).unwrap();
    std::fs::write(dir.join("last_lantern/profile.json"), profile).unwrap();
    dir
}

fn launch_with_saves(dir: &Path) -> VetraceRuntime {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/last_lantern");
    let mut project = VetraceProject::load(path).unwrap();
    project.manifest_mut().runtime.main_scene = ProjectPath::new("assets/scenes/watch_room.vscene").unwrap();
    let mut runtime = VetraceRuntime::builder(project)
        .mode(RuntimeMode::Test)
        .user_data_dir(dir)
        .build()
        .unwrap();
    runtime.start().unwrap();
    runtime.update(1.0 / 60.0).unwrap();
    runtime
}

fn guest_actor(engine: &vetrace_core::Engine, id: usize) -> vetrace_core::Actor {
    let name = if cfg!(feature = "gltf") { format!("Guest {id} character") } else { format!("Guest {id}") };
    engine.find_actor_by_name(&name).unwrap()
}

fn label<'a>(runtime: &'a VetraceRuntime, actor_name: &str) -> &'a str {
    let engine = runtime.engine();
    let actor = engine.find_actor_by_name(actor_name).unwrap();
    &actor.get_component::<UILabel>(engine).unwrap().text
}

fn blackout(runtime: &VetraceRuntime) -> f32 {
    let engine = runtime.engine();
    let actor = engine.find_actor_by_name("Blackout screen").unwrap();
    actor.get_component::<UIPanel>(engine).unwrap().alpha
}

fn key(runtime: &mut VetraceRuntime, name: &str) {
    let input = runtime.engine_mut().get_resource_mut::<InputState>().unwrap();
    input.begin_frame();
    input.set_key_down(name, false);
    input.set_key_down(name, true);
    runtime.update(1.0 / 60.0).unwrap();
}

fn click(runtime: &mut VetraceRuntime, x: f32, y: f32) {
    let input = runtime.engine_mut().get_resource_mut::<InputState>().unwrap();
    input.begin_frame();
    input.set_mouse_position(x, y);
    input.set_mouse_button_down("Left", true);
    input.set_mouse_button_down("Left", false);
    runtime.update(1.0 / 60.0).unwrap();
}

fn button<'a>(runtime: &'a VetraceRuntime, actor_name: &str) -> &'a UIButton {
    let engine = runtime.engine();
    engine.find_actor_by_name(actor_name).unwrap().get_component::<UIButton>(engine).unwrap()
}

/// Click the centre of a screen-space widget, on the 1280x720 design viewport.
fn press(runtime: &mut VetraceRuntime, actor_name: &str) {
    let (anchor, offset) = {
        let engine = runtime.engine();
        let actor = engine.find_actor_by_name(actor_name).unwrap();
        let r = actor.get_component::<vetrace_render::ScreenSpaceRect>(engine).unwrap();
        (r.anchor, r.offset_px)
    };
    click(runtime, anchor.x * 1280.0 + offset.x, anchor.y * 720.0 + offset.y);
}

/// Click the menu cell whose button reads `text`.
fn choose(runtime: &mut VetraceRuntime, text: &str) {
    let cell = (1..=20).map(|i| format!("Menu cell {i}"))
        .find(|name| button(runtime, name).text == text)
        .unwrap_or_else(|| panic!("no menu cell reads {text:?}"));
    press(runtime, &cell);
}

/// Start an offline practice round as `role` from the main menu.
fn practice(runtime: &mut VetraceRuntime, role: &str) {
    press(runtime, "Menu nav 2");
    choose(runtime, role);
    assert_eq!(button(runtime, "Menu confirm").text, format!("Play as {role}"));
    press(runtime, "Menu confirm");
}

/// Open a LAN lobby from the main menu: host when `address` is None.
fn lan(runtime: &mut VetraceRuntime, address: Option<&str>) {
    press(runtime, if address.is_some() { "Menu nav 4" } else { "Menu nav 3" });
    type_text(runtime, address.unwrap_or("127.0.0.1:0"));
    key(runtime, "Enter");
}

fn advance(runtime: &mut VetraceRuntime, steps: usize) {
    let input = runtime.engine_mut().get_resource_mut::<InputState>().unwrap();
    for name in ["W", "G", "Enter", "E", "Digit1", "Digit4"] {
        input.set_key_down(name, false);
    }
    for _ in 0..steps {
        runtime.engine_mut().get_resource_mut::<InputState>().unwrap().begin_frame();
        runtime.update(0.25).unwrap();
    }
}

#[test]
fn mafia_walks_in_native_scene_and_emp_expires_without_input() {
    let mut runtime = launch();
    assert!(label(&runtime, "Menu version").contains("WATCH ROOM"), "{}", label(&runtime, "Menu version"));
    assert_eq!(button(&runtime, "Menu nav 1").text, "Play");
    practice(&mut runtime, "Mafia");
    assert_eq!(label(&runtime, "HUD heading"), "Mafia");
    assert_eq!(label(&runtime, "HUD role"), "ROLE ASSIGNMENT   /   MAFIA FACTION");
    assert_eq!(label(&runtime, "HUD badge"), "MAFIA");
    key(&mut runtime, "Enter");
    advance(&mut runtime,1);
    assert!(label(&runtime, "HUD phase").contains("FREE ROAM"));

    let z = runtime.engine().get_resource::<Camera>().unwrap().position.z;
    key(&mut runtime, "W");
    for _ in 0..4 {
        runtime.engine_mut().get_resource_mut::<InputState>().unwrap().begin_frame();
        runtime.update(0.05).unwrap();
    }
    assert!(runtime.engine().get_resource::<Camera>().unwrap().position.z < z);

    key(&mut runtime, "G");
    assert!(!label(&runtime, "HUD field clock").contains("EMP"));
    advance(&mut runtime, 62);
    assert!(label(&runtime, "HUD phase").contains("LIGHTS OUT"));
    key(&mut runtime, "G");
    advance(&mut runtime,1);
    assert!(label(&runtime, "HUD field clock").contains("EMP"));
    assert_eq!(blackout(&runtime), 0.0, "Mafia retains vision");

    advance(&mut runtime, 17);
    key(&mut runtime, "G");
    advance(&mut runtime, 16);
    assert!(!label(&runtime, "HUD field clock").contains("EMP"));
    assert_eq!(blackout(&runtime), 0.0);
    for _ in 0..375 {
        if label(&runtime,"HUD heading")=="FIRST LIGHT" { break; }
        advance(&mut runtime,1);
    }
    assert_eq!(label(&runtime, "HUD heading"), "FIRST LIGHT");
    assert!(label(&runtime, "HUD status").contains("No bodies"));

    key(&mut runtime, "Enter");
    advance(&mut runtime,1);
    assert_eq!(label(&runtime, "HUD heading"), "DISCUSSION");
    key(&mut runtime, "Enter");
    advance(&mut runtime,1);
    assert_eq!(label(&runtime, "HUD heading"), "AT THE TABLE");
    let engine = runtime.engine();
    let seat = engine.find_actor_by_name("Seat 2").unwrap();
    assert!(seat.get_component::<UIButton>(engine).unwrap().enabled);
}

#[test]
fn npc_emp_blacks_out_a_town_view_then_restores_it() {
    let mut runtime = launch();
    practice(&mut runtime, "Civilian");
    key(&mut runtime, "Enter");
    key(&mut runtime, "Enter");
    key(&mut runtime, "G");
    assert_eq!(blackout(&runtime), 0.0);
    assert!(!label(&runtime,"HUD field clock").contains("DAWN IN"));
    let mut began = false;
    let mut ended = false;
    for _ in 0..110 {
        advance(&mut runtime, 1);
        if blackout(&runtime) == 1.0 { began = true; }
        else if began { ended = true; break; }
    }
    assert!(began && ended, "the bot EMP must start and automatically clear");
    assert!(label(&runtime, "HUD phase").contains("LIGHTS OUT"));
}

fn type_text(runtime: &mut VetraceRuntime, text: &str) {
    let input = runtime.engine_mut().get_resource_mut::<InputState>().unwrap();
    input.begin_frame();
    input.push_text_input(text);
    runtime.update(1.0 / 60.0).unwrap();
}

fn pair(host: &mut VetraceRuntime, guest: &mut VetraceRuntime, steps: usize) {
    for _ in 0..steps {
        for runtime in [&mut *host, &mut *guest] {
            runtime.engine_mut().get_resource_mut::<InputState>().unwrap().begin_frame();
            runtime.update(0.1).unwrap();
        }
    }
}

#[test]
fn native_udp_lobby_connects_two_players_and_syncs_movement() {
    let mut host = launch();
    let mut guest = launch();

    lan(&mut host, None);
    pair(&mut host, &mut guest, 2);
    let address = label(&host, "HUD status").strip_prefix("Address: ").unwrap().to_owned();

    lan(&mut guest, Some(&address));
    pair(&mut host, &mut guest, 20);
    assert!(label(&host, "HUD hint").contains("2/6 humans connected"));
    assert!(label(&guest, "HUD hint").contains("2/6 humans connected"));

    key(&mut host, "Enter");
    pair(&mut host, &mut guest, 10);
    assert!(label(&host, "HUD phase").contains("FREE ROAM"));
    assert!(label(&guest, "HUD phase").contains("FREE ROAM"));
    let before = guest.engine().get_resource::<Camera>().unwrap().position;
    key(&mut guest, "S");
    pair(&mut host, &mut guest, 6);
    let after = guest.engine().get_resource::<Camera>().unwrap().position;
    assert!(before.distance(after) > 0.4, "host did not apply remote movement");
    let engine = host.engine();
    let slot = guest_actor(engine,2);
    let actor_pos = slot.get_component::<vetrace_core::Transform>(engine).unwrap().translation;
    assert!((actor_pos.x - after.x).abs() < 0.55);
    assert!((actor_pos.z - after.z).abs() < 0.55);

    pair(&mut host, &mut guest, 145);
    assert!(label(&host, "HUD phase").contains("LIGHTS OUT"));
    assert!(label(&guest, "HUD phase").contains("LIGHTS OUT"));
    for _ in 0..1000 {
        if label(&guest, "HUD heading") == "DISCUSSION" { break; }
        pair(&mut host, &mut guest, 1);
    }
    assert_eq!(label(&guest, "HUD heading"), "DISCUSSION");
    let engine = host.engine();
    let host_slot = guest_actor(engine,1);
    let host_alive = host_slot.get_component::<vetrace_core::Transform>(engine).unwrap().translation.y > -1.0;
    let guest_slot = guest_actor(engine,2);
    let guest_alive = guest_slot.get_component::<vetrace_core::Transform>(engine).unwrap().translation.y > -1.0;
    let host_can=host_alive && !label(&host,"HUD hint").contains("silenced");
    let guest_can=guest_alive && !label(&guest,"HUD hint").contains("silenced");
    if !host_can && !guest_can { return; }
    let speaker = if host_can { &mut host } else { &mut guest };
    key(speaker, "T");
    type_text(speaker, "I was by the lantern.");
    key(speaker, "Enter");
    pair(&mut host, &mut guest, 5);
    assert!(label(&host, "HUD evidence").contains("I was by the lantern."));
    assert!(label(&guest, "HUD evidence").contains("I was by the lantern."));
}


#[test]
fn native_udp_local_camera_and_remote_model_move_between_packets() {
    const DT: f32 = 1.0 / 60.0;
    fn frame(runtime: &mut VetraceRuntime, dt: f32) {
        runtime.engine_mut().get_resource_mut::<InputState>().unwrap().begin_frame();
        runtime.update(dt).unwrap();
    }
    fn movement(runtime: &mut VetraceRuntime, down: bool) {
        runtime.engine_mut().get_resource_mut::<InputState>().unwrap().set_key_down("S", down);
    }
    let mut host=launch();
    let mut guest=launch();
    lan(&mut host, None);
    pair(&mut host,&mut guest,2);
    let address=label(&host,"HUD status").strip_prefix("Address: ").unwrap().to_owned();
    lan(&mut guest, Some(&address));
    pair(&mut host,&mut guest,16);
    key(&mut host,"Enter");
    pair(&mut host,&mut guest,8);
    assert!(label(&guest,"HUD phase").contains("FREE ROAM"));
    let remote=|runtime: &VetraceRuntime| {
        let engine=runtime.engine();
        guest_actor(engine,1).get_component::<vetrace_core::Transform>(engine).unwrap().translation
    };
    let camera=|runtime: &VetraceRuntime| runtime.engine().get_resource::<Camera>().unwrap().position;
    let old=camera(&guest);
    movement(&mut guest,true);
    frame(&mut guest,DT); // No host tick or acknowledgement yet.
    assert!(camera(&guest).distance(old)>0.025,"joiner input waited for the host");
    movement(&mut guest,false);
    let stopped=camera(&guest);
    frame(&mut guest,DT);
    assert!(camera(&guest).distance(stopped)<0.01,"release should stop the predicted camera");
    key(&mut guest,"F");
    pair(&mut host,&mut guest,3);
    let engine=host.engine();
    let beam=engine.find_actor_by_name("Guest flashlight 1").unwrap();
    assert!(beam.get_component::<vetrace_render::SpotLight>(engine).unwrap().intensity>0.0,
        "a joiner's flashlight must light the host's scene too");

    movement(&mut host,true);
    let mut previous=remote(&guest);
    let mut moving_frames=0;
    let mut biggest=0.0f32;
    // Run the receiver at 60 Hz while the host alternates 50/67 ms updates.
    // Most frames have no packet but still need to show smooth remote motion.
    let mut since_send=0;
    for n in 0..36 {
        since_send+=1;
        let interval=if n%7<4 { 3 } else { 4 };
        if since_send>=interval {
            frame(&mut host,DT*since_send as f32);
            since_send=0;
        }
        frame(&mut guest,DT);
        let next=remote(&guest);
        let step=next.distance(previous);
        if n>=12 {
            if step>0.01 { moving_frames+=1; }
            biggest=biggest.max(step);
        }
        previous=next;
    }
    assert!(moving_frames>=18,"only {moving_frames} frames moved the remote guest");
    assert!(biggest<0.14,"remote guest visibly jumped {biggest} metres in one frame");
}


#[test]
fn second_scene_loads_and_wrong_map_lobby_shows_recovery_instruction() {
    let mut yard = launch_on(Some("assets/scenes/signal_yard.vscene"));
    assert!(label(&yard, "Menu version").contains("SIGNAL YARD"));
    practice(&mut yard, "Tracker");
    assert_eq!(label(&yard, "HUD heading"), "Tracker");
    assert_eq!(label(&yard, "HUD badge"), "TRACKER");
    key(&mut yard, "Enter");
    advance(&mut yard,1);
    assert!(label(&yard, "HUD phase").contains("FREE ROAM"));

    let mut host = launch_on(Some("assets/scenes/signal_yard.vscene"));
    let mut guest = launch();
    lan(&mut host, None);
    pair(&mut host, &mut guest, 2);
    let address = label(&host, "HUD status").strip_prefix("Address: ").unwrap().to_owned();
    lan(&mut guest, Some(&address));
    pair(&mut host, &mut guest, 15);
    assert!(label(&guest, "HUD hint").contains("Host is on Signal Yard."));
    assert!(label(&host, "HUD hint").contains("1/6 humans connected"));
}


#[test]
fn native_detective_and_poisoner_practice_controls() {
    let mut detective=launch();
    practice(&mut detective,"Detective");
    key(&mut detective,"Enter");
    key(&mut detective,"Enter");
    key(&mut detective,"V");
    advance(&mut detective,1);
    assert!(label(&detective,"HUD field status").contains("V night vision"));
    assert!((blackout(&detective)-0.65).abs()<0.01, "night vision dims the view");
    key(&mut detective,"V");
    advance(&mut detective,1);
    assert_eq!(blackout(&detective),0.0, "turning night vision off clears the dimming");

    let mut poisoner=launch();
    practice(&mut poisoner,"Poisoner");
    key(&mut poisoner,"Enter");
    advance(&mut poisoner,63);
    assert!(label(&poisoner,"HUD phase").contains("LIGHTS OUT"));
    key(&mut poisoner,"E");
    advance(&mut poisoner,1);
    let engine=poisoner.engine();
    let cloud=engine.find_actor_by_name("Veil prop 5").unwrap();
    assert!(cloud.get_component::<vetrace_core::Transform>(engine).unwrap().translation.y>0.0);
}

#[cfg(feature = "gltf")]
#[test]
fn midnight_mall_allows_ground_floor_movement() {
    let mut runtime=launch_on(Some("assets/scenes/midnight_mall.vscene"));
    practice(&mut runtime,"Civilian");
    key(&mut runtime,"Enter");
    advance(&mut runtime,1);
    assert!(label(&runtime,"HUD phase").contains("FREE ROAM"));
    let initial=runtime.engine().get_resource::<Camera>().unwrap().position;
    key(&mut runtime,"W");
    for _ in 0..4 {
        runtime.engine_mut().get_resource_mut::<InputState>().unwrap().begin_frame();
        runtime.update(0.05).unwrap();
    }
    let next=runtime.engine().get_resource::<Camera>().unwrap().position;
    assert!(next.z > initial.z + 0.1, "first step faces away from fountain: {initial:?} -> {next:?}");
    assert!((1.3..2.1).contains(&next.y), "camera stays at ground-floor eye height: {next:?}");
}

#[cfg(feature = "gltf")]
#[test]
fn lantern_town_is_the_default_map() {
    let runtime = launch_on(None);
    assert!(label(&runtime, "Menu version").contains("LANTERN TOWN"));
    let engine = runtime.engine();
    assert!(engine.find_actor_by_name("Map Lantern Town").is_some());
    assert!(engine.find_actor_by_name("Lantern Town level").is_some(), "the kit-built town model is mounted");
    assert!(engine.find_actor_by_name("Street lantern 1").is_some());
    let grass = engine.find_actor_by_name("Town grass").unwrap();
    assert!(grass.get_component::<vetrace_render::Renderable>(engine).is_some_and(|r| r.visible));
}

#[cfg(feature = "gltf")]
#[test]
fn lantern_town_spawn_walks_out_along_its_street() {
    let mut runtime = launch_on(None);
    practice(&mut runtime, "Civilian");
    key(&mut runtime, "Enter");
    advance(&mut runtime, 1);
    assert!(label(&runtime, "HUD phase").contains("FREE ROAM"));
    let initial = runtime.engine().get_resource::<Camera>().unwrap().position;
    let chair = runtime.engine().find_actor_by_name("Chair 1 back").unwrap()
        .get_component::<vetrace_core::GlobalTransform>(runtime.engine()).unwrap().translation;
    assert!(initial.z > chair.z + 0.3, "the guest starts past its chair back: {initial:?} vs {chair:?}");
    key(&mut runtime, "W");
    for _ in 0..20 {
        runtime.engine_mut().get_resource_mut::<InputState>().unwrap().begin_frame();
        runtime.update(0.05).unwrap();
    }
    let next = runtime.engine().get_resource::<Camera>().unwrap().position;
    assert!(next.distance(initial) > 1.0, "the guest walks: {initial:?} -> {next:?}");
}

#[cfg(feature = "gltf")]
#[test]
fn midnight_mall_boots_and_rejects_watch_room_lan_clients() {
    let mut host = launch_on(Some("assets/scenes/midnight_mall.vscene"));
    assert!(label(&host, "Menu version").contains("MIDNIGHT MALL"));
    assert!(host.engine().find_actor_by_name("Map Midnight Mall").is_some());
    let assets = host.engine().get_resource::<vetrace_render::RenderAssets>().unwrap();
    assert!(assets.materials.values().filter(|material| material.baked_rgb_ao).count() > 30);
    assert!(assets.meshes.values().any(|mesh| mesh.vertices.iter()
        .any(|vertex| vertex.lightmap_uv.x > 0.1 && vertex.lightmap_uv.y > 0.1)));
    lan(&mut host, None);

    let mut guest = launch();
    pair(&mut host, &mut guest, 2);
    let address = label(&host, "HUD status").strip_prefix("Address: ").unwrap().to_owned();
    lan(&mut guest, Some(&address));
    pair(&mut host, &mut guest, 15);
    assert!(label(&guest, "HUD hint").contains("Host is on Midnight Mall."));
    assert!(label(&host, "HUD hint").contains("1/6 humans connected"));
}

#[cfg(feature = "gltf")]
#[test]
fn imported_guests_play_authored_skeletal_clips() {
    use vetrace_animation::{AnimationPlayer, AnimationTargetProperty, Skin};
    use vetrace_core::Transform;

    for scene in [
        None, Some("assets/scenes/midnight_mall.vscene"),
        Some("assets/scenes/watch_room.vscene"), Some("assets/scenes/signal_yard.vscene"),
    ] {
        let mut runtime = launch_on(scene);
        let engine = runtime.engine();
        let root = guest_actor(engine, 2);
        let animation = root.get_component::<AnimationPlayer>(engine).unwrap();
        for name in ["Idle", "Walking_A", "Sit_Chair_Idle", "Death_A_Pose"] {
            assert!(animation.clips.iter().any(|clip| clip.name == name && !clip.channels.is_empty()));
        }
        assert_eq!(animation.active_clip().unwrap().name, "Sit_Chair_Idle");
        assert!(engine.raw_world().entities().any(|e|
            engine.raw_world().get::<Skin>(e).is_some_and(|skin| !skin.joints.is_empty())));
        // The anime guests borrow KayKit clips through retargeting, and every
        // drawn piece of their multi-material meshes is skinned.
        assert!(animation.clips.iter().find(|clip| clip.name == "Idle").unwrap().channels.iter()
            .all(|channel| engine.raw_world().get::<vetrace_core::Name>(channel.target)
                .is_some_and(|name| name.0.starts_with("J_Bip_"))));
        let primitives = engine.raw_world().query::<vetrace_render::Renderable>().into_iter()
            .filter(|(e, _)| engine.raw_world().get::<vetrace_core::Name>(*e)
                .is_some_and(|name| name.0.contains("_primitive_")))
            .filter(|(e, _)| engine.raw_world().get::<vetrace_core::Parent>(*e)
                .is_some_and(|parent| engine.raw_world().get::<Skin>(parent.0).is_some()))
            .collect::<Vec<_>>();
        assert!(!primitives.is_empty());
        assert!(primitives.iter().all(|(e, _)| engine.raw_world().get::<Skin>(*e).is_some()));
        assert!(engine.find_actor_by_name("Guest 2").unwrap()
            .get_component::<Transform>(engine).unwrap().translation.y < -20.0);

        let walking_targets = animation.clips.iter().find(|clip| clip.name == "Walking_A")
            .unwrap().channels.iter().filter(|channel| matches!(channel.property, AnimationTargetProperty::Rotation))
            .map(|channel| channel.target).collect::<Vec<_>>();
        root.get_component_mut::<AnimationPlayer>(runtime.engine_mut()).unwrap().play_named("Walking_A");
        runtime.update(1.0 / 60.0).unwrap();
        let before = walking_targets.iter().map(|target|
            runtime.engine().raw_world().get::<Transform>(*target).unwrap().rotation).collect::<Vec<_>>();
        let mut changed = false;
        for _ in 0..12 {
            runtime.update(1.0 / 60.0).unwrap();
            changed |= walking_targets.iter().zip(&before).any(|(target, before)| {
                let current = runtime.engine().raw_world().get::<Transform>(*target).unwrap().rotation;
                before.dot(current).abs() < 0.99999
            });
        }
        assert!(changed, "walking clip should change a joint transform");
        assert!(root.get_component::<AnimationPlayer>(runtime.engine()).unwrap().time_seconds > 0.0);
    }
}

#[test]
fn shared_rendering_profile_preserves_day_night_contrast_on_all_arenas() {
    use vetrace_render::{AntiAliasingMode, DirectionalLight, GlobalIlluminationMode,
        PostProcessing, RenderSettings, ShadowFilterMode};
    fn intensity(runtime: &VetraceRuntime) -> f32 {
        let engine=runtime.engine();
        engine.find_actor_by_name("Room light").unwrap()
            .get_component::<DirectionalLight>(engine).unwrap().intensity
    }

    for map in ["watch_room", "signal_yard", "midnight_mall", "lantern_town"] {
        if matches!(map, "midnight_mall" | "lantern_town") && !cfg!(feature = "gltf") { continue; }
        let mut runtime=launch_on(Some(&format!("assets/scenes/{map}.vscene")));
        let render=runtime.engine().get_resource::<RenderSettings>().unwrap();
        assert!(matches!(render.anti_aliasing_mode, AntiAliasingMode::Fxaa), "{map}");
        assert!(matches!(render.shadow_filter_mode, ShadowFilterMode::Pcf), "{map}");
        assert_eq!(render.shadow_soft_radius, 1.25, "{map}");
        let is_mall = map == "midnight_mall";
        let is_town = map == "lantern_town";
        let day_ambient = if is_mall { 0.90 } else if is_town { 0.48 } else { 0.72 };
        assert!((render.ambient_fallback_scale-day_ambient).abs()<0.001, "{map}");
        let baked_shadows = if is_mall { 0.7 } else { 0.0 };
        assert!((render.baked_shadow_strength-baked_shadows).abs()<0.001, "{map}: character shadows darken the baked mall");
        let post=runtime.engine().get_resource::<PostProcessing>().unwrap();
        assert!(matches!(post.gi_mode, GlobalIlluminationMode::Ambient), "{map}");

        fn fog(runtime: &VetraceRuntime) -> (bool, f32) {
            let engine=runtime.engine();
            let fog=engine.find_actor_by_name("Night fog").unwrap()
                .get_component::<vetrace_render::VolumetricFog>(engine).unwrap();
            (fog.enabled, fog.density)
        }
        assert!(!fog(&runtime).0, "{map}: no fog by day");
        let day=intensity(&runtime);
        practice(&mut runtime,"Mafia");
        key(&mut runtime,"Enter");
        advance(&mut runtime, 1);
        key(&mut runtime,"Enter"); // practice can advance immediately to Night
        advance(&mut runtime, 1);
        assert!(label(&runtime,"HUD phase").contains("LIGHTS OUT"), "{map}");
        assert!(intensity(&runtime)<day * 0.5, "{map} should dim at night");
        let (foggy, density)=fog(&runtime);
        assert!(foggy && density>0.01, "{map}: night fog is on");
        let render=runtime.engine().get_resource::<RenderSettings>().unwrap();
        let night_ambient = if is_mall { 0.29 } else if is_town { 0.26 } else { 0.30 };
        assert!((render.ambient_fallback_scale-night_ambient).abs()<0.001, "{map}");
        let night_baked_shadows = if is_mall { 0.45 } else { 0.0 };
        assert!((render.baked_shadow_strength-night_baked_shadows).abs()<0.001, "{map}");
    }
}

#[test]
fn graphics_presets_cycle_from_the_menu_and_f9_and_are_saved() {
    use vetrace_render::{AmbientOcclusionMode, AntiAliasingMode, PostProcessing, RenderSettings, ScreenSpaceReflections, ShadowFilterMode};
    fn ssr(runtime: &VetraceRuntime) -> (bool, u32, f32) {
        let ssr = runtime.engine().get_resource::<ScreenSpaceReflections>().unwrap();
        (ssr.enabled, ssr.max_steps, ssr.max_roughness)
    }
    fn get(runtime: &VetraceRuntime) -> (u32, u32, f32, bool, bool, bool, f32) {
        let s = runtime.engine().get_resource::<RenderSettings>().unwrap();
        let post = runtime.engine().get_resource::<PostProcessing>().unwrap();
        (s.shadow_map_size, s.shadow_cascade_count, s.shadow_max_distance,
         matches!(s.anti_aliasing_mode, AntiAliasingMode::Fxaa),
         matches!(s.ambient_occlusion_mode, AmbientOcclusionMode::Ssao), post.bloom.enabled, s.ambient_fallback_scale)
    }
    let saves = save_folder(r#"{"credits":0}"#);
    let mut runtime = launch_with_saves(&saves);
    let high = get(&runtime);
    assert_eq!(button(&runtime, "Menu graphics").text, "Graphics: High");
    assert_eq!((high.0, high.1, high.3, high.4, high.5), (2048, 3, true, true, true), "High is the default");
    let reflections = ssr(&runtime);
    assert!(reflections.0 && (reflections.2 - 0.6).abs() < 0.001, "High reflects polished materials: {reflections:?}");
    press(&mut runtime, "Menu graphics");
    assert_eq!(button(&runtime, "Menu graphics").text, "Graphics: Ultra");
    assert_eq!(get(&runtime).0, 4096);
    let ultra = ssr(&runtime);
    assert!(ultra.1 > reflections.1 && ultra.2 > reflections.2, "Ultra marches longer rays over rougher materials: {ultra:?}");
    assert!(matches!(runtime.engine().get_resource::<RenderSettings>().unwrap().shadow_filter_mode, ShadowFilterMode::Pcss));
    key(&mut runtime, "F9");
    let low = get(&runtime);
    assert_eq!((low.0, low.1, low.2, low.3, low.4, low.5), (1024, 1, 27.0, false, false, false));
    assert!(!ssr(&runtime).0, "Low turns reflections off");
    assert_eq!(high.6, low.6, "presets keep the map's ambient lighting");
    assert_eq!(button(&runtime, "Menu graphics").text, "Graphics: Low");
    drop(runtime);
    let saved = std::fs::read_to_string(saves.join("last_lantern/settings.json")).unwrap();
    assert!(saved.contains("\"low\""), "{saved}");
    let again = launch_with_saves(&saves);
    assert_eq!(button(&again, "Menu graphics").text, "Graphics: Low", "the preset survives a restart");
    assert_eq!(get(&again).0, 1024);
    drop(again);
    let _ = std::fs::remove_dir_all(saves);
}

#[test]
fn native_flashlight_follows_camera_and_emp_disables_it() {
    use vetrace_core::Transform;
    use vetrace_render::SpotLight;
    fn beam(runtime: &VetraceRuntime) -> (&SpotLight, &Transform) {
        let engine=runtime.engine();
        let actor=engine.find_actor_by_name("Guest flashlight 1").unwrap();
        (actor.get_component::<SpotLight>(engine).unwrap(),
         actor.get_component::<Transform>(engine).unwrap())
    }
    let mut runtime=launch();
    practice(&mut runtime,"Mafia");
    key(&mut runtime,"Enter");
    advance(&mut runtime,1);
    assert!(label(&runtime,"HUD phase").contains("FREE ROAM"));
    assert_eq!(beam(&runtime).0.intensity,0.0);
    key(&mut runtime,"F");
    let (light, pose)=beam(&runtime);
    assert!(light.intensity>0.0);
    assert!(light.range.unwrap()<16.0,"the table ahead shortens the beam");
    let orient=pose.rotation;
    key(&mut runtime,"ArrowRight");
    assert!(orient.dot(beam(&runtime).1.rotation).abs() < 0.99999);
    runtime.engine_mut().get_resource_mut::<InputState>().unwrap().set_key_down("ArrowRight",false);
    key(&mut runtime,"Enter");
    advance(&mut runtime,1);
    assert!(label(&runtime,"HUD phase").contains("LIGHTS OUT"));
    assert!(beam(&runtime).0.intensity>0.0);
    key(&mut runtime,"G");
    advance(&mut runtime,1);
    assert_eq!(beam(&runtime).0.intensity,0.0);
    assert_eq!(blackout(&runtime),0.0,"Mafia still sees without flashlight");
    advance(&mut runtime,34);
    assert!(beam(&runtime).0.intensity>0.0,"the beam returns after EMP");
    key(&mut runtime,"F");
    assert_eq!(beam(&runtime).0.intensity,0.0);
}

/// The cell whose button text starts with `prefix`, after the menu redraws.
fn cell(runtime: &VetraceRuntime, prefix: &str) -> String {
    (1..=20).map(|i| format!("Menu cell {i}"))
        .find(|name| button(runtime, name).text.starts_with(prefix))
        .unwrap_or_else(|| panic!("no menu cell starts with {prefix:?}"))
}

/// Reopen a menu screen with the mouse on the rail, so no cell hover hides the card's own detail.
fn reopen(runtime: &mut VetraceRuntime, nav: &str) {
    press(runtime, "Menu back");
    press(runtime, nav);
}

#[test]
fn perk_loadout_cycles_in_menu_and_shows_on_role_reveal() {
    let saves=save_folder(r#"{"credits":0,"owned":{"overcharge":true}}"#);
    let mut runtime=launch_with_saves(&saves);
    press(&mut runtime,"Menu nav 5");
    assert_eq!(label(&runtime,"Menu card title"),"Perks");
    assert!(label(&runtime,"Menu detail 2").contains("Mafia: Long Reach"), "{}", label(&runtime,"Menu detail 2"));
    choose(&mut runtime,"Overcharge");
    reopen(&mut runtime,"Menu nav 5");
    assert!(label(&runtime,"Menu detail 2").contains("Mafia: Overcharge"), "{}", label(&runtime,"Menu detail 2"));
    press(&mut runtime,"Menu back");
    practice(&mut runtime,"Mafia");
    let reveal=label(&runtime,"HUD evidence").to_owned();
    assert!(reveal.contains("PERK   Overcharge"), "{reveal}");
    key(&mut runtime,"Enter");
    key(&mut runtime,"Enter");
    advance(&mut runtime,63);
    assert!(label(&runtime,"HUD phase").contains("LIGHTS OUT"));
    key(&mut runtime,"G");
    advance(&mut runtime,1);
    assert!(label(&runtime,"HUD field clock").contains("EMP  12s"), "{}", label(&runtime,"HUD field clock"));
    assert!(label(&runtime,"HUD field status").contains("Q aims a loud shot"), "{}", label(&runtime,"HUD field status"));
    drop(runtime);
    let _ = std::fs::remove_dir_all(saves);
}

#[test]
fn modifiers_toggle_from_the_menu() {
    let mut runtime=launch();
    assert!(label(&runtime,"Menu status").contains("NO MODIFIERS"), "{}", label(&runtime,"Menu status"));
    press(&mut runtime,"Menu nav 7");
    choose(&mut runtime,"Long Night");
    assert!(label(&runtime,"Menu detail 1").contains("Long Night   /   on"), "{}", label(&runtime,"Menu detail 1"));
    assert!(label(&runtime,"Menu status").contains("1 MODIFIER"));
    choose(&mut runtime,"Sudden Death");
    assert!(label(&runtime,"Menu status").contains("2 MODIFIERS"), "{}", label(&runtime,"Menu status"));
    choose(&mut runtime,"Sudden Death");
    assert!(label(&runtime,"Menu detail 1").contains("Sudden Death   /   off"));
    assert!(label(&runtime,"Menu status").contains("1 MODIFIER"));
}

#[test]
fn locked_perks_stay_unequipped_on_a_fresh_profile() {
    let mut runtime=launch();
    assert!(label(&runtime,"Menu profile").starts_with("0 CREDITS"), "{}", label(&runtime,"Menu profile"));
    press(&mut runtime,"Menu nav 5");
    let detail=label(&runtime,"Menu detail 2").to_owned();
    assert!(detail.contains("Mafia: Long Reach") && detail.contains("Veil: Soft Soles"), "{detail}");
    let locked=cell(&runtime,"Overcharge  ");
    assert!(!button(&runtime,&locked).enabled, "locked perks are greyed out");
    press(&mut runtime,&locked);
    reopen(&mut runtime,"Menu nav 5");
    assert!(label(&runtime,"Menu detail 2").contains("Mafia: Long Reach"), "only the starter is owned");
}

#[test]
fn shop_claims_the_daily_reward_buys_a_perk_and_saves() {
    let saves=save_folder(r#"{"credits":1000}"#);
    let mut runtime=launch_with_saves(&saves);
    press(&mut runtime,"Menu nav 6");
    assert_eq!(label(&runtime,"Menu card title"), "Today's offers");
    assert!(label(&runtime,"Menu profile").starts_with("1000 CREDITS"), "{}", label(&runtime,"Menu profile"));
    let daily=cell(&runtime,"Daily");
    assert_eq!(button(&runtime,&daily).text, "Daily  +60c");
    press(&mut runtime,&daily);
    assert!(label(&runtime,"Menu profile").starts_with("1060 CREDITS"), "{}", label(&runtime,"Menu profile"));
    assert_eq!(button(&runtime,&daily).text, "Daily claimed");
    assert!(!button(&runtime,&daily).enabled);
    press(&mut runtime,"Menu cell 1");
    assert!(button(&runtime,"Menu confirm").text.starts_with("Buy for "), "{}", button(&runtime,"Menu confirm").text);
    key(&mut runtime,"Enter");
    assert!(label(&runtime,"Menu detail 3").starts_with("Bought "), "{}", label(&runtime,"Menu detail 3"));
    assert_eq!(button(&runtime,"Menu confirm").text, "Owned");
    let saved=std::fs::read_to_string(saves.join("last_lantern/profile.json")).unwrap();
    assert!(saved.contains("\"claimed_day\"") && !saved.contains("\"credits\": 1060"), "{saved}");
    key(&mut runtime,"Escape");
    assert_eq!(label(&runtime,"Menu card title"), "", "Escape returns to the home menu");
    let _ = std::fs::remove_dir_all(saves);
}

#[test]
fn lua_specs_pass_under_the_engine_spec_runner() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/last_lantern");
    let results = vetrace_scripting_lua::spec::run_dir(&root, "tests");
    assert!(results.len() >= 45, "found {} specs", results.len());
    vetrace_scripting_lua::spec::assert_all_passed(&results);
}

/// The authoring tools in `tools/` must reproduce the committed assets, so
/// the assets never drift from the scripts that made them. The tools run on
/// a copy of the project; nothing in the repository is written.
#[test]
fn authoring_tools_reproduce_the_committed_assets() {
    let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/last_lantern");
    let work = std::env::temp_dir().join(format!("last-lantern-tools-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    let copy = |relative: &str| {
        let (from, to) = (game.join(relative), work.join(relative));
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        if from.is_dir() {
            std::fs::create_dir_all(&to).unwrap();
            for entry in std::fs::read_dir(&from).unwrap() {
                let entry = entry.unwrap();
                if entry.file_type().unwrap().is_file() {
                    std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
                }
            }
        } else {
            std::fs::copy(&from, &to).unwrap();
        }
    };
    for relative in ["tools", "tools/lib", "assets/scenes", "assets/shaders", "assets/maps", "assets/scripts/world_layout.lua",
        "assets/scripts/ui_theme.lua",
        "assets/models/midnight_mall/shopping-mall-interior.glb"] {
        copy(relative);
    }
    let tool = |script: &str, args: &[&str]| {
        let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
        vetrace_scripting_lua::tool::run(&work, Path::new(script), &args)
            .unwrap_or_else(|error| panic!("{script} failed: {error}"));
    };
    tool("tools/rebuild_scenes.lua", &[]);
    tool("tools/build_midnight_mall_collision.lua", &[]);
    tool("tools/generate_audio.lua", &["audio"]);

    for relative in ["assets/scenes/watch_room.vscene", "assets/scenes/signal_yard.vscene",
        "assets/scenes/midnight_mall.vscene", "assets/scenes/lantern_town.vscene",
        "assets/maps/midnight_mall.json"] {
        let committed = std::fs::read_to_string(game.join(relative)).unwrap();
        let rebuilt = std::fs::read_to_string(work.join(relative)).unwrap();
        assert!(committed == rebuilt, "{relative} differs from what tools/ produce; rerun the tools and commit the result");
    }
    let mut cues = 0;
    for entry in std::fs::read_dir(game.join("assets/audio")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("wav") { continue; }
        let name = path.file_name().unwrap();
        let committed = vetrace_scripting_lua::tool::decode_wav(&std::fs::read(&path).unwrap()).unwrap();
        let rebuilt = vetrace_scripting_lua::tool::decode_wav(&std::fs::read(work.join("audio").join(name)).unwrap())
            .unwrap_or_else(|| panic!("generate_audio.lua did not write {name:?}"));
        assert_eq!((committed.0, committed.1, committed.2.len()), (rebuilt.0, rebuilt.1, rebuilt.2.len()), "{name:?}");
        // Allow one step of rounding for platform differences in sin/exp.
        let worst = committed.2.iter().zip(&rebuilt.2).map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap_or(0);
        assert!(worst <= 1, "{name:?} differs by up to {worst}");
        cues += 1;
    }
    assert_eq!(cues, 10);
    std::fs::remove_dir_all(&work).unwrap();
}
