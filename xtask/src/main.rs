//! Repository tasks. Usage: `cargo run -p xtask -- docs-check`.

mod docs_check;
mod markdown;
mod scan;

use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage: cargo run -p xtask -- docs-check";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args != ["docs-check"] {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    match docs_check::run(&root) {
        Ok(entries) => {
            println!("docs-check: ok ({entries} entries)");
            ExitCode::SUCCESS
        }
        Err(problems) => {
            for problem in &problems {
                eprintln!("{problem}");
            }
            eprintln!("docs-check: {} problem(s)", problems.len());
            ExitCode::FAILURE
        }
    }
}
