//! The package manifests, against the rules of `lapis-core` they can break.

use std::path::Path;

use serde_json::{json, Value};

const WINDOWS: &str = "packaging/lapis-extension.windows.json";
const LINUX: &str = "packaging/lapis-extension.linux.json";

fn manifest(path: &str) -> Value {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let text = std::fs::read_to_string(root.join(path)).unwrap();
    serde_json::from_str(&text).unwrap()
}

/// The schema's pattern for an id or a version: these characters, without a dot at either
/// end.
fn well_formed(text: &str, extra: &[char]) -> bool {
    let allowed = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c) || extra.contains(&c);
    !text.is_empty()
        && text.len() <= 64
        && text.chars().all(allowed)
        && !text.starts_with('.')
        && !text.ends_with('.')
}

#[test]
fn both_manifests_describe_this_companion() {
    let platforms = [
        (WINDOWS, "windows", "bin/lapis-hud.exe"),
        (LINUX, "linux", "bin/lapis-hud"),
    ];
    for (path, platform, entry) in platforms {
        let manifest = manifest(path);

        let id = manifest["id"].as_str().unwrap();
        let version = manifest["version"].as_str().unwrap();
        assert!(well_formed(id, &[]), "{path}: {id}");
        assert!(well_formed(version, &['+']), "{path}: {version}");
        assert_eq!(version, env!("CARGO_PKG_VERSION"), "{path}");
        assert_eq!(manifest["schemaVersion"], 1, "{path}");
        assert_eq!(manifest["kind"], "Companion", "{path}");
        assert_eq!(manifest["provides"], json!(["companion:hud"]), "{path}");
        assert_eq!(manifest["entryPoints"], json!([entry]), "{path}");
        assert_eq!(manifest["platforms"], json!([platform]), "{path}");
        assert!(manifest["displayName"].is_string(), "{path}");
    }
}

/// Files, key and signature come with packaging; made-up ones must not slip in before.
#[test]
fn the_templates_are_unsigned() {
    for path in [WINDOWS, LINUX] {
        let manifest = manifest(path);
        for member in ["files", "publisherKey", "signature"] {
            assert!(manifest.get(member).is_none(), "{path}: {member}");
        }
    }
}

/// The release workflow substitutes `{platform}` into the template path.
#[test]
fn the_templates_follow_the_release_naming() {
    for platform in ["windows", "linux"] {
        let path = format!("packaging/lapis-extension.{platform}.json");
        let manifest = manifest(&path);
        assert_eq!(manifest["platforms"], json!([platform]), "{path}");
    }
}
