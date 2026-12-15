//! What the source says that no table holds. Std only.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const IMPL_PRESENTER: &str = "impl Presenter for ";

/// Every type with `impl Presenter for` in the presenters' source, on every OS alike.
pub fn presenters(root: &Path) -> io::Result<BTreeSet<String>> {
    let mut found = BTreeSet::new();
    for file in rust_files(&root.join("crates/lapis-hud-app/src/present"))? {
        found.extend(presenters_in(&fs::read_to_string(file)?));
    }
    Ok(found)
}

/// The types `text` implements `Presenter` for.
pub fn presenters_in(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.trim_start().strip_prefix(IMPL_PRESENTER))
        .map(|rest| {
            let name = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_');
            name.collect::<String>()
        })
        .filter(|name| !name.is_empty())
        .collect()
}

/// A problem for each line of the crates' source that reads a variable by a literal name.
pub fn literal_env_reads(root: &Path) -> io::Result<Vec<String>> {
    let mut problems = Vec::new();
    for entry in fs::read_dir(root.join("crates"))? {
        let source = entry?.path().join("src");
        if !source.is_dir() {
            continue;
        }
        for file in rust_files(&source)? {
            let text = fs::read_to_string(&file)?;
            let shown = relative(root, &file);
            for (index, line) in text.lines().enumerate() {
                if line.contains("var_os(\"") || line.contains("env::var(\"") {
                    problems.push(format!(
                        "{shown}:{}: read the environment through a surface constant",
                        index + 1
                    ));
                }
            }
        }
    }
    Ok(problems)
}

/// The `.rs` files under `folder`, tests left out, in a stable order.
fn rust_files(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder)? {
            let path = entry?.path();
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("");
            if path.is_dir() {
                folders.push(path);
            } else if name.ends_with(".rs") && !name.ends_with("_tests.rs") {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

fn relative(root: &Path, file: &Path) -> String {
    let path = file.strip_prefix(root).unwrap_or(file);
    let parts: Vec<_> = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect();
    parts.join("/")
}
