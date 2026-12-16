//! Runs the specs for the engine's built-in Lua modules (`lua/tests`).
use std::path::Path;

#[test]
fn builtin_lua_modules_pass_their_specs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("lua");
    let results = vetrace_scripting_lua::spec::run_dir(&root, "tests");
    for result in &results {
        print!("{}: {}", result.file.display(), result.output);
    }
    vetrace_scripting_lua::spec::assert_all_passed(&results);
}

#[test]
fn spec_runner_reports_failures_with_the_file_name() {
    let dir = std::env::temp_dir().join(format!("vetrace-spec-runner-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("tests")).unwrap();
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    std::fs::write(dir.join("assets/answer.lua"), "return 42").unwrap();
    std::fs::write(dir.join("assets/data.txt"), "seven").unwrap();
    std::fs::write(
        dir.join("tests/good_spec.lua"),
        "assert(dofile('assets/answer.lua') == 42)\n\
         assert(Modules.require('assets/answer.lua') == 42)\n\
         assert(io.open('assets/data.txt'):read('a') == 'seven')\n\
         assert(Modules.require('vetrace/timers.lua').countdown)\n\
         print('fine')",
    )
    .unwrap();
    std::fs::write(dir.join("tests/bad_spec.lua"), "assert(false, 'expected failure')").unwrap();
    std::fs::write(dir.join("tests/helper.lua"), "error('not a spec')").unwrap();
    let results = vetrace_scripting_lua::spec::run_dir(&dir, "tests");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(results.len(), 2);
    let bad = results.iter().find(|r| r.file.ends_with("bad_spec.lua")).unwrap();
    assert!(bad.error.as_deref().unwrap().contains("expected failure"));
    let good = results.iter().find(|r| r.file.ends_with("good_spec.lua")).unwrap();
    assert!(good.passed(), "{:?}", good.error);
    assert_eq!(good.output, "fine\n");
    assert!(std::panic::catch_unwind(|| vetrace_scripting_lua::spec::assert_all_passed(&results)).is_err());
}
