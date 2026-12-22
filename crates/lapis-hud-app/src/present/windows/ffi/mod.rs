//! The only `unsafe` in the workspace: the Win32 calls behind the HUD's window.
//!
//! Nothing calls `SetFocus`, `SetActiveWindow` or `SetForegroundWindow`: the window never
//! becomes active, so the game keeps focus and never minimizes when the quick menu opens.
//! While the menu is open its keys are registered as temporary hotkeys and its clicks are
//! swallowed without activating the window.

mod input;
mod monitor;

pub(super) use input::Pumped;

use std::ffi::c_void;
use std::marker::PhantomData;
use std::ptr::{null, null_mut};

use windows_sys::core::w;
use windows_sys::Win32::Foundation::{GetLastError, ERROR_CLASS_ALREADY_EXISTS, HWND, POINT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, AC_SRC_ALPHA,
    AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, RGBQUAD,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, LoadCursorW, PeekMessageW, RegisterClassW,
    SetWindowPos, ShowWindow, UpdateLayeredWindow, HWND_TOPMOST, IDC_ARROW, MSG, PM_REMOVE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WNDCLASSW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

pub(super) use monitor::{animations_enabled, set_dpi_aware, surroundings};

/// The HUD's window. It stays on the thread that made it, as its messages must.
pub(super) struct Window {
    handle: HWND,
    /// The window that was in front when the quick menu opened (the game). It is only watched
    /// to close the menu when the user switches away; focus is never moved.
    previous: HWND,
    hotkey: bool,
    /// Keeps the type from moving to another thread.
    _thread: PhantomData<*const ()>,
}

impl Window {
    pub(super) fn create() -> Result<Self, String> {
        let name = w!("LapisHudToast");
        // SAFETY: a null name asks for this program's own module.
        let instance = unsafe { GetModuleHandleW(null()) };
        let class = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(input::procedure),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: null_mut(),
            // An explicit arrow: with a null class cursor the game's busy cursor could stick
            // over the menu while it is interactive.
            hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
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
            previous: null_mut(),
            hotkey: false,
            _thread: PhantomData,
        })
    }

    /// Handles waiting messages and says what they were.
    pub(super) fn pump(&mut self) -> Pumped {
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
        input::pending(self.previous)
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

    /// Whether the quick-menu hotkey is registered right now.
    pub(in crate::present::windows) fn hotkey_registered(&self) -> bool {
        self.hotkey
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        self.release();
        self.unregister_hotkey();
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
