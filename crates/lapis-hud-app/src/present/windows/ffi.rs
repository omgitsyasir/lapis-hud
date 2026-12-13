//! The only `unsafe` in the workspace: the Win32 calls behind the toast window.
//!
//! Nothing here calls `SetForegroundWindow`, `SetFocus` or `SetActiveWindow`, and the
//! window is only ever shown without being activated.

use std::ffi::c_void;
use std::marker::PhantomData;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::core::w;
use windows_sys::Win32::Foundation::{
    GetLastError, ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetMonitorInfoW,
    MonitorFromWindow, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, MONITORINFO, MONITOR_DEFAULTTOPRIMARY, RGBQUAD,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    MDT_EFFECTIVE_DPI,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClassNameW,
    GetDesktopWindow, GetForegroundWindow, GetShellWindow, GetWindowRect, PeekMessageW,
    RegisterClassW, SetWindowPos, ShowWindow, SystemParametersInfoW, UpdateLayeredWindow,
    HTTRANSPARENT, HWND_TOPMOST, MA_NOACTIVATE, MSG, PM_REMOVE, SPI_GETCLIENTAREAANIMATION,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WM_ENDSESSION,
    WM_MOUSEACTIVATE, WM_NCHITTEST, WM_QUERYENDSESSION, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::present::geometry::Bounds;

static SESSION_ENDING: AtomicBool = AtomicBool::new(false);

/// What is around the window the user is using.
pub(super) struct Surroundings {
    pub(super) monitor: Bounds,
    pub(super) work: Bounds,
    /// Nothing when the desktop itself is in front.
    pub(super) in_front: Option<Bounds>,
    pub(super) dpi: u32,
}

/// The toast window. It stays on the thread that made it, as its messages must.
pub(super) struct Window {
    handle: HWND,
    /// Keeps the type from moving to another thread.
    _thread: PhantomData<*const ()>,
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_QUERYENDSESSION => 1,
        WM_ENDSESSION => {
            if wparam != 0 {
                SESSION_ENDING.store(true, Ordering::SeqCst);
            }
            0
        }
        // SAFETY: these are the arguments Windows gave this procedure.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

impl Window {
    pub(super) fn create() -> Result<Self, String> {
        let name = w!("LapisHudToast");
        // SAFETY: a null name asks for this program's own module.
        let instance = unsafe { GetModuleHandleW(null()) };
        let class = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(procedure),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: null_mut(),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: name,
        };
        // SAFETY: `class` is complete, and its name and procedure live as long as the
        // program.
        let registered = unsafe { RegisterClassW(&class) };
        // SAFETY: reads this thread's last error.
        if registered == 0 && unsafe { GetLastError() } != ERROR_CLASS_ALREADY_EXISTS {
            return Err(failure("can't register the window class"));
        }
        let styles =
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
        // SAFETY: the class is registered, both strings are static and nul-terminated, and
        // the null arguments are ones the call allows.
        let handle = unsafe {
            CreateWindowExW(
                styles,
                name,
                w!("Lapis HUD"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                instance,
                null(),
            )
        };
        if handle.is_null() {
            return Err(failure("can't create the window"));
        }
        Ok(Self {
            handle,
            _thread: PhantomData,
        })
    }

    /// Handles waiting messages. True once the session is ending.
    pub(super) fn pump(&mut self) -> bool {
        let mut message = MSG {
            hwnd: null_mut(),
            message: 0,
            wParam: 0,
            lParam: 0,
            time: 0,
            pt: POINT { x: 0, y: 0 },
        };
        // SAFETY: `message` is a valid MSG, filled before it is dispatched.
        unsafe {
            while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&message);
            }
        }
        SESSION_ENDING.load(Ordering::SeqCst)
    }

    /// Gives the window these premultiplied BGRA pixels, this size, at this place.
    pub(super) fn update(
        &mut self,
        pixels: &[u8],
        (width, height): (u32, u32),
        (x, y): (i32, i32),
    ) -> Result<(), String> {
        if pixels.len() != width as usize * height as usize * 4 {
            return Err("the picture has the wrong length".into());
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                // Negative: the first row is the top one.
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [RGBQUAD {
                rgbBlue: 0,
                rgbGreen: 0,
                rgbRed: 0,
                rgbReserved: 0,
            }],
        };
        // SAFETY: the DC and the bitmap are checked before use and released below on every
        // path. `bits` points to `width * height` 32-bit pixels, which is the length of
        // `pixels`, checked above. The bitmap is taken out of the DC before it is deleted,
        // and every pointer given to UpdateLayeredWindow outlives the call.
        unsafe {
            let memory = CreateCompatibleDC(null_mut());
            if memory.is_null() {
                return Err(failure("can't create a device context"));
            }
            let mut bits: *mut c_void = null_mut();
            let bitmap = CreateDIBSection(memory, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                let error = failure("can't create a bitmap");
                DeleteDC(memory);
                return Err(error);
            }
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast::<u8>(), pixels.len());
            let previous = SelectObject(memory, bitmap);
            let place = POINT { x, y };
            let size = SIZE {
                cx: width as i32,
                cy: height as i32,
            };
            let origin = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let updated = UpdateLayeredWindow(
                self.handle,
                null_mut(),
                &place,
                &size,
                memory,
                &origin,
                0,
                &blend,
                ULW_ALPHA,
            );
            let result = match updated {
                0 => Err(failure("can't update the window")),
                _ => Ok(()),
            };
            SelectObject(memory, previous);
            DeleteObject(bitmap);
            DeleteDC(memory);
            result
        }
    }

    /// Shows the window above the others without activating it.
    pub(super) fn show(&mut self) {
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        // SAFETY: the handle is this window's, alive until drop.
        unsafe {
            ShowWindow(self.handle, SW_SHOWNOACTIVATE);
            SetWindowPos(self.handle, HWND_TOPMOST, 0, 0, 0, 0, flags);
        }
    }

    pub(super) fn hide(&mut self) {
        // SAFETY: the handle is this window's, alive until drop.
        unsafe {
            ShowWindow(self.handle, SW_HIDE);
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: the window was made on this thread, as the type can't leave it, and is
        // destroyed only here.
        unsafe {
            DestroyWindow(self.handle);
        }
    }
}

fn failure(what: &str) -> String {
    // SAFETY: reads this thread's last error.
    let code = unsafe { GetLastError() };
    format!("{what} (error {code})")
}

pub(super) fn set_dpi_aware() {
    // SAFETY: the argument is a documented constant. It fails only if awareness was
    // already set, which leaves nothing to do.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// Whether the user lets windows animate. True if Windows won't say.
pub(super) fn animations_enabled() -> bool {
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
pub(super) fn surroundings() -> Option<Surroundings> {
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
