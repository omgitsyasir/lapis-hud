//! Tests of `mod-check` on small trees under the system temp folder.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::mod_check::run;

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A throwaway repository root, removed on drop.
struct Tree(PathBuf);

impl Tree {
    fn new(files: &[(&str, &str)]) -> Self {
        let unique = NEXT.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!(
            "lapis-hud-mod-check-{}-{unique}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        for (path, text) in files {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        Self(root)
    }

    fn check(&self) -> Result<usize, Vec<String>> {
        run(&self.0)
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_tree_where_every_file_is_declared_is_ok() {
    let tree = Tree::new(&[
        ("crates/a/src/lib.rs", "pub mod one;\nmod two;\n"),
        ("crates/a/src/one.rs", "pub fn f() {}\n"),
        ("crates/a/src/two.rs", ""),
        ("xtask/src/main.rs", "mod task;\nfn main() {}\n"),
        ("xtask/src/task.rs", ""),
    ]);
    assert_eq!(tree.check(), Ok(5));
}

#[test]
fn an_undeclared_file_is_reported() {
    let tree = Tree::new(&[
        ("crates/a/src/lib.rs", "mod one;\n"),
        ("crates/a/src/one.rs", ""),
        ("crates/a/src/orphan.rs", "#[test]\nfn never_runs() {}\n"),
    ]);
    assert_eq!(
        tree.check(),
        Err(vec![
            "crates/a/src/orphan.rs: not reached by any mod or #[path] (never compiled)".to_owned()
        ])
    );
}

#[test]
fn a_cfg_gated_module_counts_as_reached() {
    let tree = Tree::new(&[
        (
            "crates/a/src/lib.rs",
            "#[cfg(target_os = \"linux\")]\nmod x11;\n#[cfg(windows)]\npub(crate) mod windows;\n\
             #[cfg(test)]\nmod tests;\n",
        ),
        ("crates/a/src/x11.rs", ""),
        ("crates/a/src/windows.rs", ""),
        ("crates/a/src/tests.rs", ""),
    ]);
    assert_eq!(tree.check(), Ok(4));
}

#[test]
fn a_path_attribute_is_followed() {
    let tree = Tree::new(&[
        ("crates/a/src/lib.rs", "mod driver;\n"),
        (
            "crates/a/src/driver.rs",
            "#[cfg(test)]\n#[path = \"driver_tests.rs\"]\nmod tests;\n",
        ),
        (
            "crates/a/src/driver_tests.rs",
            "#[path = \"driver_menu_tests.rs\"]\nmod menu;\n",
        ),
        ("crates/a/src/driver_menu_tests.rs", ""),
    ]);
    assert_eq!(tree.check(), Ok(4));
}

#[test]
fn a_mod_in_a_comment_does_not_count() {
    let tree = Tree::new(&[
        (
            "crates/a/src/lib.rs",
            "// mod one;\n/// mod one;\n/* mod one; /* nested */ mod one; */\n\
             const S: &str = \"mod one;\";\nconst R: &str = r#\"mod one;\"#;\nconst C: char = '\"';\n",
        ),
        ("crates/a/src/one.rs", ""),
    ]);
    assert_eq!(
        tree.check(),
        Err(vec![
            "crates/a/src/one.rs: not reached by any mod or #[path] (never compiled)".to_owned()
        ])
    );
}

#[test]
fn a_declared_module_without_a_file_is_reported() {
    let tree = Tree::new(&[
        (
            "crates/a/src/lib.rs",
            "mod present;\n\n#[path = \"gone_tests.rs\"]\nmod tests;\nmod missing;\n",
        ),
        ("crates/a/src/present.rs", ""),
    ]);
    assert_eq!(
        tree.check(),
        Err(vec![
            "crates/a/src/lib.rs:4: mod tests; has no file".to_owned(),
            "crates/a/src/lib.rs:5: mod missing; has no file".to_owned(),
        ])
    );
}

#[test]
fn nested_mod_rs_and_non_mod_rs_files_resolve() {
    let tree = Tree::new(&[
        (
            "crates/a/src/main.rs",
            "mod present;\nmod render;\nfn main() {}\n",
        ),
        ("crates/a/src/present/mod.rs", "mod windows;\nmod null;\n"),
        (
            "crates/a/src/present/null.rs",
            "mod tests {\n    use super::*;\n}\n",
        ),
        ("crates/a/src/present/windows/mod.rs", "mod ffi;\n"),
        ("crates/a/src/present/windows/ffi/mod.rs", "mod input;\n"),
        ("crates/a/src/present/windows/ffi/input.rs", ""),
        ("crates/a/src/render.rs", "mod card;\n"),
        ("crates/a/src/render/card.rs", ""),
    ]);
    assert_eq!(tree.check(), Ok(8));
}

#[test]
fn integration_test_roots_and_their_support_modules_are_reached() {
    let tree = Tree::new(&[
        ("crates/ipc/src/lib.rs", ""),
        (
            "crates/ipc/tests/transport.rs",
            "#[path = \"support/engine.rs\"]\nmod engine;\n",
        ),
        ("crates/ipc/tests/support/engine.rs", "mod platform {\n}\n"),
        ("crates/ipc/tests/other.rs", "mod helpers;\n"),
        ("crates/ipc/tests/helpers/mod.rs", ""),
        ("crates/ipc/benches/speed.rs", ""),
        ("crates/ipc/examples/demo.rs", ""),
        ("crates/app/src/main.rs", "fn main() {}\n"),
        (
            "crates/app/tests/process.rs",
            "#[path = \"../../ipc/tests/support/engine.rs\"]\nmod engine;\n",
        ),
    ]);
    assert_eq!(tree.check(), Ok(9));
}

#[test]
fn an_out_of_line_mod_inside_an_inline_mod_is_reported() {
    let tree = Tree::new(&[("crates/a/src/lib.rs", "mod outer {\n    mod inner;\n}\n")]);
    let problems = tree.check().unwrap_err();
    assert_eq!(
        problems,
        ["crates/a/src/lib.rs: line 2: mod inner; inside an inline module is not supported"]
    );
}

#[test]
fn the_repository_itself_passes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    match run(&root) {
        Ok(files) => assert!(files >= 90, "only {files} files reached"),
        Err(problems) => panic!("{problems:#?}"),
    }
}
