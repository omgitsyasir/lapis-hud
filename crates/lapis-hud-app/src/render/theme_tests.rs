use super::*;

#[test]
fn the_game_accent_uses_the_low_uuid_bits_and_the_title() {
    let accent = game_accent("Example Game", 0);
    assert!(
        ACCENT_SWATCHES.iter().any(|hex| {
            Rgb(
                ((hex >> 16) & 0xff) as u8,
                ((hex >> 8) & 0xff) as u8,
                (hex & 0xff) as u8,
            ) == accent
        }),
        "{accent:?}"
    );
    let id = "499837ee-e8ea-4b30-b6f9-182bf5425dd8";
    let title = "Order of the Sinking Star";
    assert_eq!(
        accent_for(Some(id), Some(title)),
        game_accent(title, 0xb6f9_182b_f542_5dd8)
    );
    assert_eq!(accent_for(None, Some(title)), ACCENT);
    assert_eq!(accent_for(Some(id), None), ACCENT);
    assert_eq!(accent_for(Some("not-a-uuid"), Some(title)), ACCENT);
}
