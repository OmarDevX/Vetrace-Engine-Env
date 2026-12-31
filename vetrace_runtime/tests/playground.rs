//! Runs `examples/playground` without a window until its own checks are through, and
//! presses the keys of `examples/effects_lab` and `examples/winter_cabin`.
#![cfg(all(feature = "gltf", feature = "render_2d", feature = "physics_2d"))]

use std::path::Path;

use vetrace_core::storage::UserStorage;
use vetrace_core::{InputState, Name, Transform};
use vetrace_render::PostProcessing;
use vetrace_project::VetraceProject;
use vetrace_runtime::{RuntimeMode, VetraceRuntime};

#[test]
fn everything_in_the_playground_works() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/playground");
    let project = VetraceProject::load(root).unwrap();
    let mut runtime = VetraceRuntime::load(project, RuntimeMode::Test).unwrap();
    runtime.start().unwrap();

    let mut report = serde_json::Value::Null;
    for _ in 0..60 {
        runtime.run_frames(30, 1.0 / 60.0).unwrap();
        let storage = runtime.engine().get_resource::<UserStorage>().unwrap();
        report = storage.read_json("checks.json").ok().flatten().unwrap_or_default();
        if report["done"] == true { break; }
    }

    let checks = report["checks"].as_array().expect("the playground wrote no checks");
    let broken: Vec<_> = checks
        .iter()
        .filter(|check| check["state"] != "passed")
        .map(|check| format!("{}: {} ({}) {}", check["booth"], check["name"], check["state"], check["detail"]))
        .collect();
    assert!(checks.len() > 20, "only {} checks ran", checks.len());
    assert!(broken.is_empty(), "{} of {} checks failed: {broken:#?}", broken.len(), checks.len());
}

#[test]
fn every_key_of_the_effects_lab_works() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/effects_lab");
    // Its scripts stop at the first error.
    let mut runtime = VetraceRuntime::load(VetraceProject::load(root).unwrap(), RuntimeMode::Test).unwrap();
    runtime.start().unwrap();
    for key in ["Digit1", "Digit2", "Digit3", "Digit4", "Digit5", "Digit6", "Digit7", "Digit8", "Digit9", "Digit0", "V", "H"] {
        // At least once through all of the choices.
        for down in [true, false].repeat(7) {
            let input = runtime.engine_mut().get_resource_mut::<InputState>().unwrap();
            input.begin_frame();
            input.set_key_down(key, down);
            runtime.run_frames(1, 1.0 / 60.0).unwrap();
        }
    }
    // The second of three choices.
    let post = PostProcessing::current(runtime.engine());
    assert!(post.depth_of_field.enabled && post.motion_blur.enabled && !post.auto_exposure, "the keys change nothing");
    assert!(post.temperature > 0.0, "the colors stay as they are");
}

#[test]
fn one_can_walk_through_the_snow_to_the_winter_cabin() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/winter_cabin");
    // Its script stops at the first error.
    let mut runtime = VetraceRuntime::load(VetraceProject::load(root).unwrap(), RuntimeMode::Test).unwrap();
    runtime.start().unwrap();
    let frame = |runtime: &mut VetraceRuntime, keys: &[&str], down: bool| {
        let input = runtime.engine_mut().get_resource_mut::<InputState>().unwrap();
        input.begin_frame();
        for key in keys { input.set_key_down(*key, down); }
        runtime.run_frames(1, 1.0 / 60.0).unwrap();
    };
    let player = |runtime: &VetraceRuntime| {
        let world = runtime.engine().raw_world();
        let player = world.query::<Name>().into_iter().find(|(_, name)| name.0 == "Player").unwrap().0;
        world.get::<Transform>(player).unwrap().translation
    };
    let depth = |runtime: &VetraceRuntime, x: f32, z: f32| {
        let mut at = player(runtime);
        (at.x, at.z) = (x, z);
        vetrace_snow::surface(runtime.engine(), at).unwrap().depth
    };
    for _ in 0..30 { frame(&mut runtime, &[], true); }
    let start = player(&runtime);
    let untouched = depth(&runtime, start.x, start.z - 1.0);
    for _ in 0..70 { frame(&mut runtime, &["W", "Shift"], true); }
    frame(&mut runtime, &["W", "Shift"], false);
    let end = player(&runtime);
    assert!(start.z - end.z > 2.5, "walked from {start} to {end}");
    let along = (0..200).map(|i| start.lerp(end, i as f32 / 200.0));
    let deepest = along.flat_map(|at| [-0.1, 0.1].map(|side| depth(&runtime, at.x + side, at.z))).fold(f32::MAX, f32::min);
    assert!(deepest < untouched / 2.0, "the snow is {untouched} deep, and {deepest} in the footprints");

    for key in ["Digit1", "Digit2", "Digit3", "Digit4", "Digit5", "Digit6", "E", "H"] {
        for down in [true, false] { frame(&mut runtime, &[key], down); }
    }
}
