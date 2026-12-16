//! Core's IPC conformance fixtures, read from the very `lapis-core` checkout cargo built
//! `lapis-ipc-types` from, so that fixtures and types are always of one revision.

use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

/// Fewer means the wrong folder, or a broken checkout.
const AT_LEAST: usize = 44;

/// `protocol/v1/fixtures/ipc` beside the `lapis-ipc-types` that Cargo.lock names.
fn folder() -> PathBuf {
    let output = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--locked", "--offline"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("cargo metadata could not be run");
    assert!(
        output.status.success(),
        "cargo metadata failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let metadata: Value = serde_json::from_slice(&output.stdout).expect("cargo metadata's JSON");
    let packages = metadata["packages"]
        .as_array()
        .expect("cargo metadata's packages");
    let types = packages
        .iter()
        .find(|package| package["name"] == "lapis-ipc-types")
        .expect("lapis-ipc-types is not in the dependency graph");
    let manifest = PathBuf::from(types["manifest_path"].as_str().expect("its manifest_path"));
    // crates/lapis-ipc-types/Cargo.toml -> the repository's root.
    let root = manifest
        .ancestors()
        .nth(3)
        .expect("lapis-ipc-types is not two folders deep in its repository");
    root.join("protocol/v1/fixtures/ipc")
}

/// Every fixture as `(file stem, JSON)`, by name. Panics when they can't be found.
pub(crate) fn all() -> Vec<(String, Value)> {
    let folder = folder();
    let entries = std::fs::read_dir(&folder).unwrap_or_else(|error| {
        panic!("no IPC fixtures at {}: {error}", folder.display());
    });
    let mut fixtures: Vec<(String, Value)> = entries
        .map(|entry| entry.expect("a readable fixture folder").path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .map(|path| {
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            let text = std::fs::read_to_string(&path).expect("a readable fixture");
            let json = serde_json::from_str(&text).unwrap_or_else(|error| {
                panic!("{}: {error}", path.display());
            });
            (name, json)
        })
        .collect();
    fixtures.sort_by(|a, b| a.0.cmp(&b.0));
    assert!(
        fixtures.len() >= AT_LEAST,
        "only {} IPC fixtures at {}",
        fixtures.len(),
        folder.display()
    );
    fixtures
}

/// One fixture by its file stem.
pub(crate) fn named(name: &str) -> Value {
    let found = all().into_iter().find(|(stem, _)| stem == name);
    found.unwrap_or_else(|| panic!("no fixture {name}")).1
}

/// A fixture's steps: `("send" | "expect" | "expectClosed", value)`. An `expect` step may
/// also carry `"arrival": true` (IPC 1.3), read by [`arrivals`].
pub(crate) fn steps(fixture: &Value) -> Vec<(&'static str, Value)> {
    let exchange = fixture["exchange"].as_array().expect("an exchange");
    exchange
        .iter()
        .map(|step| {
            for kind in ["send", "expect", "expectClosed"] {
                if let Some(value) = step.get(kind) {
                    return (kind, value.clone());
                }
            }
            panic!("a step of no known kind: {step}");
        })
        .collect()
}

/// Per step of [`steps`], its `arrival` member: a notification the engine sends right after
/// the `hello` answer (IPC 1.3). Absent is false; it must be a bool, on an `expect` step.
pub(crate) fn arrivals(fixture: &Value) -> Vec<bool> {
    let exchange = fixture["exchange"].as_array().expect("an exchange");
    exchange
        .iter()
        .map(|step| {
            let Some(arrival) = step.get("arrival") else {
                return false;
            };
            let arrival = arrival
                .as_bool()
                .unwrap_or_else(|| panic!("an arrival that is not a bool: {step}"));
            assert!(
                step.get("expect").is_some(),
                "an arrival on a step that is not an expect: {step}"
            );
            arrival
        })
        .collect()
}
