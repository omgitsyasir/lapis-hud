//! Repository tasks. Usage: `cargo run -p xtask -- docs-check` or `... -- mod-check`.
//!
//! - `docs-check`: docs/reference/ against the names the code really has.
//! - `mod-check`: every `.rs` file under crates/*/ and xtask/ is reached from a crate root by
//!   `mod` or `#[path]` (cfg ignored, so every platform's modules are checked on every OS).

mod docs_check;
mod markdown;
mod mod_check;
mod mod_decls;
mod scan;

#[cfg(test)]
mod mod_check_tests;

use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage: cargo run -p xtask -- docs-check | mod-check";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let (task, result, unit) = match args.as_slice() {
        [task] if task == "docs-check" => ("docs-check", docs_check::run(&root), "entries"),
        [task] if task == "mod-check" => ("mod-check", mod_check::run(&root), "files"),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(count) => {
            println!("{task}: ok ({count} {unit})");
            ExitCode::SUCCESS
        }
        Err(problems) => {
            for problem in &problems {
                eprintln!("{problem}");
            }
            eprintln!("{task}: {} problem(s)", problems.len());
            ExitCode::FAILURE
        }
    }
}
