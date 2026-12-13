//! Good and bad icon files.

use std::path::PathBuf;

use image::{ImageFormat, Rgba, RgbaImage};

use super::*;

fn png(width: u32, height: u32) -> Vec<u8> {
    let image = RgbaImage::from_pixel(width, height, Rgba([200, 100, 50, 255]));
    let mut bytes = Cursor::new(Vec::new());
    image.write_to(&mut bytes, ImageFormat::Png).unwrap();
    bytes.into_inner()
}

fn file(folder: &tempfile::TempDir, name: &str, bytes: &[u8]) -> PathBuf {
    let path = folder.path().join(name);
    fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn an_image_is_scaled_and_its_corners_rounded() {
    let folder = tempfile::tempdir().unwrap();
    // Told by its content, whatever it is called.
    let path = file(&folder, "icon.jpg", &png(64, 96));

    let icon = load(&path, 48, 6.0).unwrap();

    assert_eq!((icon.width(), icon.height()), (48, 48));
    let middle = icon.pixel(24, 24).unwrap().demultiply();
    let colour = (middle.red(), middle.green(), middle.blue(), middle.alpha());
    assert_eq!(colour, (200, 100, 50, 255));
    assert_eq!(icon.pixel(0, 0).unwrap().alpha(), 0);
}

#[test]
fn what_is_not_a_readable_image_is_no_icon() {
    let folder = tempfile::tempdir().unwrap();
    let whole = png(32, 32);
    let mut oversize = whole.clone();
    oversize.resize(MAX_FILE as usize + 1, 0);
    let bad = [
        folder.path().join("missing.png"),
        folder.path().to_path_buf(),
        file(&folder, "text.png", b"not an image"),
        file(&folder, "empty.png", b""),
        file(&folder, "cut.png", &whole[..whole.len() / 2]),
        file(&folder, "heavy.png", &oversize),
        file(&folder, "wide.png", &png(MAX_SIDE + 1, 1)),
        file(&folder, "tall.png", &png(1, MAX_SIDE + 1)),
        PathBuf::from("relative.png"),
    ];

    for path in bad {
        assert!(load(&path, 48, 6.0).is_none(), "{path:?}");
    }
}

#[cfg(windows)]
#[test]
fn only_paths_on_a_drive_are_looked_at() {
    let remote = [
        r"\\server\share\icon.png",
        r"\\?\UNC\server\share\icon.png",
        r"\\.\pipe\icon",
        r"\\?\Volume{0}\icon.png",
        r"\icon.png",
        r"C:icon.png",
    ];
    for path in remote {
        assert!(!is_local(Path::new(path)), "{path}");
    }
    assert!(is_local(Path::new(r"C:\icon.png")));
    assert!(is_local(Path::new(r"\\?\C:\icon.png")));
}
