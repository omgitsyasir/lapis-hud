//! `mod-check`: every `.rs` file under `crates/*/` and `xtask/` is reached from a crate root
//! by a `mod` declaration (with or without `#[path]`), so no test file silently never runs.
//!
//! A static parse, not the compiler's dep-info: `cfg` is ignored on purpose, so the modules of
//! every platform are checked on every OS. Std only. Limits: `mod`s made by macros are not
//! seen; `#[path]` is resolved against the declaring file's directory; a `mod name;` inside
//! an inline `mod name { ... }` is reported instead of resolved.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::mod_decls::decls;

/// The folders of a crate whose `.rs` files must all be reached.
const SOURCE_FOLDERS: [&str; 4] = ["src", "tests", "benches", "examples"];
/// The folders whose direct `.rs` files (and `*/main.rs`) are crate roots of their own.
const TARGET_FOLDERS: [&str; 4] = ["src/bin", "tests", "benches", "examples"];

/// The number of files reached, or every problem found, sorted.
pub fn run(root: &Path) -> Result<usize, Vec<String>> {
    let root = normalize(root);
    let mut problems = BTreeSet::new();
    let crates = crate_folders(&root).map_err(|error| vec![format!("crates: {error}")])?;
    let mut candidates = BTreeSet::new();
    let mut queue = Vec::new();
    for folder in &crates {
        for sub in SOURCE_FOLDERS {
            rust_files(&folder.join(sub), &mut candidates)
                .map_err(|error| vec![format!("{}: {error}", shown(&root, folder))])?;
        }
        queue.extend(roots(folder).into_iter().map(|file| (file, true)));
    }
    let mut reached = BTreeSet::new();
    while let Some((file, mod_rs)) = queue.pop() {
        if !reached.insert(file.clone()) {
            continue;
        }
        let file_shown = shown(&root, &file);
        let text = match fs::read_to_string(&file) {
            Ok(text) => text,
            Err(error) => {
                problems.insert(format!("{file_shown}: {error}"));
                continue;
            }
        };
        let (found, unsupported) = decls(&text);
        problems.extend(
            unsupported
                .into_iter()
                .map(|p| format!("{file_shown}: {p}")),
        );
        for decl in found {
            match resolve(&file, mod_rs, &decl.name, decl.path.as_deref()) {
                Some(next) => queue.push(next),
                None => {
                    problems.insert(format!(
                        "{file_shown}:{}: mod {}; has no file",
                        decl.line, decl.name
                    ));
                }
            }
        }
    }
    for file in candidates.difference(&reached) {
        problems.insert(format!(
            "{}: not reached by any mod or #[path] (never compiled)",
            shown(&root, file)
        ));
    }
    if problems.is_empty() {
        Ok(reached.len())
    } else {
        Err(problems.into_iter().collect())
    }
}

/// Every `crates/*` folder, and `xtask` if there is one.
fn crate_folders(root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut folders = Vec::new();
    let crates = root.join("crates");
    if crates.is_dir() {
        for entry in fs::read_dir(&crates)? {
            let path = entry?.path();
            if path.is_dir() {
                folders.push(path);
            }
        }
    }
    let xtask = root.join("xtask");
    if xtask.is_dir() {
        folders.push(xtask);
    }
    folders.sort();
    Ok(folders)
}

/// The crate roots cargo finds in `folder`: lib, main, bins, build script, tests, benches,
/// examples.
fn roots(folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = ["src/lib.rs", "src/main.rs", "build.rs"]
        .iter()
        .map(|name| folder.join(name))
        .collect();
    for sub in TARGET_FOLDERS {
        let Ok(entries) = fs::read_dir(folder.join(sub)) else {
            continue;
        };
        for path in entries.flatten().map(|entry| entry.path()) {
            if path.is_dir() {
                found.push(path.join("main.rs"));
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                found.push(path);
            }
        }
    }
    found.retain(|path| path.is_file());
    found.into_iter().map(|path| normalize(&path)).collect()
}

/// The file of `mod name;` declared in `file`, and whether it owns its directory (is mod-rs).
fn resolve(file: &Path, mod_rs: bool, name: &str, path: Option<&str>) -> Option<(PathBuf, bool)> {
    let dir = file.parent()?;
    if let Some(path) = path {
        // rustc treats every `#[path]` file as a mod-rs file.
        let target = normalize(&dir.join(path));
        return target.is_file().then_some((target, true));
    }
    let name = name.strip_prefix("r#").unwrap_or(name);
    let base = if mod_rs {
        dir.to_path_buf()
    } else {
        dir.join(file.file_stem()?)
    };
    let flat = normalize(&base.join(format!("{name}.rs")));
    if flat.is_file() {
        return Some((flat, false));
    }
    let nested = normalize(&base.join(name).join("mod.rs"));
    nested.is_file().then_some((nested, true))
}

/// Adds the `.rs` files under `folder` (if it exists), `target` folders left out.
fn rust_files(folder: &Path, into: &mut BTreeSet<PathBuf>) -> io::Result<()> {
    if !folder.is_dir() {
        return Ok(());
    }
    let mut folders = vec![folder.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder)? {
            let path = entry?.path();
            if path.is_dir() {
                if path.file_name().is_none_or(|name| name != "target") {
                    folders.push(path);
                }
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                into.insert(normalize(&path));
            }
        }
    }
    Ok(())
}

/// `path` with `.` and `..` folded away, without touching the file system.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// `file` relative to `root`, with `/` separators on every OS.
fn shown(root: &Path, file: &Path) -> String {
    let path = file.strip_prefix(root).unwrap_or(file);
    let parts: Vec<_> = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect();
    parts.join("/")
}
