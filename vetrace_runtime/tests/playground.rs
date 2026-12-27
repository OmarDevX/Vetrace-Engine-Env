//! Runs `examples/playground` without a window until its own checks are through.
#![cfg(all(feature = "gltf", feature = "render_2d", feature = "physics_2d"))]

use std::path::Path;

use vetrace_core::storage::UserStorage;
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
