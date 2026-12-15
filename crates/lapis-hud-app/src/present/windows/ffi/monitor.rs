//! Which monitor, at which scale, and whether the user lets windows animate.

use std::ffi::c_void;

use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
};
use windows_sys::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    MDT_EFFECTIVE_DPI,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetDesktopWindow, GetForegroundWindow, GetShellWindow, GetWindowRect,
    SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION,
};

use crate::present::geometry::Bounds;

/// What is around the window the user is using.
pub(in crate::present::windows) struct Surroundings {
    pub(in crate::present::windows) monitor: Bounds,
    pub(in crate::present::windows) work: Bounds,
    /// Nothing when the desktop itself is in front.
    pub(in crate::present::windows) in_front: Option<Bounds>,
    pub(in crate::present::windows) dpi: u32,
}

pub(in crate::present::windows) fn set_dpi_aware() {
    // SAFETY: the argument is a documented constant. It fails only if awareness was
    // already set, which leaves nothing to do.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// Whether the user lets windows animate. True if Windows won't say.
pub(in crate::present::windows) fn animations_enabled() -> bool {
    let mut enabled: i32 = 1;
    // SAFETY: this query writes one BOOL, which `enabled` has room for.
    unsafe {
        let target = std::ptr::from_mut(&mut enabled).cast::<c_void>();
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, target, 0);
    }
    enabled != 0
}

fn bounds(rect: RECT) -> Bounds {
    Bounds {
        x: rect.left,
        y: rect.top,
        width: rect.right - rect.left,
        height: rect.bottom - rect.top,
    }
}

/// Whether `window` is the desktop, which covers its monitor without being full screen.
fn is_desktop(window: HWND) -> bool {
    // SAFETY: both calls take no arguments.
    let (shell, desktop) = unsafe { (GetShellWindow(), GetDesktopWindow()) };
    if window == shell || window == desktop {
        return true;
    }
    let mut name = [0u16; 16];
    // SAFETY: the length given is the buffer's.
    let length = unsafe { GetClassNameW(window, name.as_mut_ptr(), name.len() as i32) };
    let name = String::from_utf16_lossy(&name[..length.max(0) as usize]);
    name == "WorkerW" || name == "Progman"
}

/// The monitor of the window in front, or the primary one.
pub(in crate::present::windows) fn surroundings() -> Option<Surroundings> {
    let empty = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        rcMonitor: empty,
        rcWork: empty,
        dwFlags: 0,
    };
    let (mut horizontal, mut vertical) = (96, 96);
    // SAFETY: a window handle may be null or stale in these calls, which then fail or
    // fall back to the primary monitor. `info` has its size set, and every out pointer is
    // to a local of the right type.
    let (window, found, mut rect, rect_found, dpi_found) = unsafe {
        let window = GetForegroundWindow();
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTOPRIMARY);
        let found = GetMonitorInfoW(monitor, &mut info);
        let mut rect = empty;
        let rect_found = !window.is_null() && GetWindowRect(window, &mut rect) != 0;
        let dpi = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut horizontal, &mut vertical);
        (window, found, rect, rect_found, dpi == 0)
    };
    if found == 0 {
        return None;
    }
    if !rect_found || is_desktop(window) {
        rect = empty;
    }
    Some(Surroundings {
        monitor: bounds(info.rcMonitor),
        work: bounds(info.rcWork),
        in_front: (rect.right > rect.left).then(|| bounds(rect)),
        dpi: if dpi_found { horizontal } else { 96 },
    })
}
