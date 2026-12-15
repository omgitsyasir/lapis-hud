//! The sums behind the windows, apart from them so that they can be tested anywhere.

use super::super::render::theme::Rgb;

/// A rectangle on the desktop, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Bounds {
    pub fn covers(&self, other: &Bounds) -> bool {
        self.x <= other.x
            && self.y <= other.y
            && self.x + self.width >= other.x + other.width
            && self.y + self.height >= other.y + other.height
    }
}

/// Where toasts may go on a monitor: all of it if the window in front covers it, as a
/// full-screen game does, and otherwise what the taskbar leaves free.
pub fn toast_area(monitor: Bounds, work: Bounds, in_front: Option<Bounds>) -> Bounds {
    match in_front {
        Some(window) if window.covers(&monitor) => monitor,
        _ => work,
    }
}

/// The top left of a window of this size in the bottom right corner of `area`.
pub fn placement(area: Bounds, width: u32, height: u32) -> (i32, i32) {
    let x = area.x + area.width - width as i32;
    let y = area.y + area.height - height as i32;
    (x, y)
}

/// The size of a picture that covers `monitor`, as the quick menu does. Never zero.
pub fn screen_size(monitor: Bounds) -> (u32, u32) {
    (monitor.width.max(1) as u32, monitor.height.max(1) as u32)
}

/// Premultiplied RGBA as the blue, green, red, alpha both window systems want.
pub fn bgra(rgba: &[u8]) -> Vec<u8> {
    let mut bytes = rgba.to_vec();
    for pixel in bytes.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    bytes
}

/// Makes premultiplied RGBA opaque over `colour`, for a desktop that can't blend.
pub fn flatten(rgba: &mut [u8], colour: Rgb) {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let under = 255 - u16::from(pixel[3]);
        for (value, base) in pixel.iter_mut().zip([colour.0, colour.1, colour.2]) {
            let shown = u16::from(*value) + (u16::from(base) * under + 127) / 255;
            *value = shown.min(255) as u8;
        }
        pixel[3] = 255;
    }
}

/// The scale from the `Xft.dpi` line of the X resources; 1 without a usable one.
pub fn scale_from_resources(resources: &str) -> f32 {
    let dpi = resources
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.trim() == "Xft.dpi")
        .and_then(|(_, value)| value.trim().parse::<f32>().ok());
    match dpi {
        Some(dpi) if (48.0..=384.0).contains(&dpi) => dpi / 96.0,
        _ => 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(x: i32, y: i32, width: i32, height: i32) -> Bounds {
        Bounds {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn a_full_screen_window_gives_the_whole_monitor() {
        let monitor = bounds(1920, 0, 2560, 1440);
        let work = bounds(1920, 0, 2560, 1392);
        assert_eq!(toast_area(monitor, work, Some(monitor)), monitor);
        // A maximized window stops at the taskbar, a little past its sides.
        let maximized = bounds(1912, -8, 2576, 1408);
        assert_eq!(toast_area(monitor, work, Some(maximized)), work);
        assert_eq!(toast_area(monitor, work, None), work);
    }

    #[test]
    fn the_window_goes_in_the_bottom_right_corner() {
        let left_of_the_primary = bounds(-1280, 100, 1280, 720);
        assert_eq!(placement(left_of_the_primary, 380, 200), (-380, 620));
    }

    #[test]
    fn the_menu_covers_the_monitor() {
        assert_eq!(screen_size(bounds(-1280, 0, 1280, 720)), (1280, 720));
        assert_eq!(screen_size(bounds(0, 0, 0, -5)), (1, 1));
    }

    #[test]
    fn red_and_blue_change_places() {
        assert_eq!(bgra(&[1, 2, 3, 4, 5, 6, 7, 8]), [3, 2, 1, 4, 7, 6, 5, 8]);
    }

    #[test]
    fn flattening_puts_the_colour_behind() {
        let mut pixels = [0, 0, 0, 0, 100, 0, 0, 100, 9, 8, 7, 255];
        flatten(&mut pixels, Rgb(20, 40, 255));
        assert_eq!(pixels, [20, 40, 255, 255, 112, 24, 155, 255, 9, 8, 7, 255]);
    }

    #[test]
    fn the_scale_follows_xft_dpi() {
        assert_eq!(scale_from_resources("Xft.dpi:\t144\nXft.rgba: rgb"), 1.5);
        assert_eq!(scale_from_resources("Xcursor.size: 24"), 1.0);
        assert_eq!(scale_from_resources("Xft.dpi: nonsense"), 1.0);
        assert_eq!(scale_from_resources("Xft.dpi: 0"), 1.0);
    }
}
