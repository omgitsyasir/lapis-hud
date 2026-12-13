//! Cutting and wrapping.

use super::*;

const SIZE: f32 = 12.0;

fn fonts() -> Fonts {
    Fonts::new().unwrap()
}

#[test]
fn outside_text_is_made_one_line() {
    assert_eq!(clean(" a\nb\tc\u{2028}d\0 "), "a b c d");
    assert_eq!(clean(&"é".repeat(10_000)).chars().count(), MAX_CHARS);
    assert_eq!(clean("\r\n"), "");
}

#[test]
fn text_that_fits_is_left_alone() {
    let fonts = fonts();
    assert_eq!(
        fonts.ellipsize("Short", Weight::Regular, SIZE, 250.0),
        "Short"
    );
    assert_eq!(fonts.ellipsize("", Weight::Regular, SIZE, 250.0), "");
    assert!(fonts.wrap("", Weight::Regular, SIZE, 250.0, 2).is_empty());
}

#[test]
fn a_long_line_ends_in_an_ellipsis_within_the_width() {
    let fonts = fonts();
    for text in ["word ".repeat(100), "ï".repeat(300), "漢".repeat(300)] {
        let cut = fonts.ellipsize(&text, Weight::SemiBold, 14.0, 250.0);

        assert!(cut.ends_with(ELLIPSIS), "{cut}");
        assert!(fonts.width(&cut, Weight::SemiBold, 14.0) <= 250.0, "{cut}");
    }
}

#[test]
fn a_description_takes_at_most_two_lines() {
    let fonts = fonts();
    let text = "Visit every place in the world, including the ones nobody goes to. ".repeat(4);

    let lines = fonts.wrap(&text, Weight::Regular, SIZE, 250.0, 2);

    assert_eq!(lines.len(), 2);
    assert!(lines[1].ends_with(ELLIPSIS));
    for line in &lines {
        assert!(fonts.width(line, Weight::Regular, SIZE) <= 250.0, "{line}");
    }
    // The first line ends between words.
    assert!(
        text.starts_with(&format!("{} ", lines[0])),
        "{:?}",
        lines[0]
    );
}

#[test]
fn a_word_longer_than_the_line_is_broken() {
    let fonts = fonts();
    let text = "ß".repeat(60);

    let lines = fonts.wrap(&text, Weight::Regular, SIZE, 250.0, 2);

    assert_eq!(lines.len(), 2);
    assert!(text.starts_with(&lines[0]));
    // Even a width too narrow for anything ends.
    assert_eq!(fonts.wrap("abc", Weight::Regular, SIZE, 0.0, 2).len(), 2);
}

#[test]
fn heavier_text_is_wider() {
    let fonts = fonts();
    let width = |weight| fonts.width("Achievement unlocked", weight, 14.0);

    assert!(width(Weight::SemiBold) > width(Weight::Regular));
}
