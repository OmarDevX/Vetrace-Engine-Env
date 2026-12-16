//! Command-line runner for headless Lua tools and specs.
//!
//!     vetrace-tool run <project> <script.lua> [args...]
//!     vetrace-tool test <project> [dir]          (runs <dir>/*_spec.lua, default "tests")

use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage:
  vetrace-tool run <project> <script.lua> [args...]   run a Lua tool against a project
  vetrace-tool test <project> [dir]                   run <dir>/*_spec.lua (default: tests)";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("run") if args.len() >= 3 => {
            match vetrace_scripting_lua::tool::run(Path::new(&args[1]), Path::new(&args[2]), &args[3..]) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("{error}");
                    ExitCode::FAILURE
                }
            }
        }
        Some("test") if args.len() >= 2 => {
            let dir = args.get(2).map(String::as_str).unwrap_or("tests");
            let results = vetrace_scripting_lua::spec::run_dir(&args[1], dir);
            if results.is_empty() {
                eprintln!("no *_spec.lua files in {}/{dir}", args[1]);
                return ExitCode::FAILURE;
            }
            let mut failed = 0;
            for result in &results {
                match &result.error {
                    None => println!("ok    {}", result.file.display()),
                    Some(error) => {
                        failed += 1;
                        println!("FAIL  {}\n{error}", result.file.display());
                    }
                }
            }
            println!("{} passed, {failed} failed", results.len() - failed);
            if failed == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE }
        }
        Some("-h" | "--help") => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
