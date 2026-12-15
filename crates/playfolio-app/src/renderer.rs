//! OpenGL probe, Slint renderer selection (FemtoVG default + software fallback), and fatal dialog
//! (SRS §8.1, NF-U04, FR-D04).

use std::path::Path;

/// Active Slint renderer selected for this process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveRenderer {
    FemtoVg,
    Software,
}

impl ActiveRenderer {
    /// Human-readable renderer label shown in diagnostics (`FR-D04`, `NF-U04`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FemtoVg => "femtovg",
            Self::Software => "software",
        }
    }
}

/// Probes OpenGL before creating any Slint window and sets `SLINT_BACKEND` if unset.
///
/// Falls back automatically to `winit-software` when no usable OpenGL driver is present
/// (e.g., Microsoft Basic Display Adapter, `NF-U04`).
pub fn select_and_log_renderer(logs_dir: &Path) -> ActiveRenderer {
    let selected = if let Ok(existing) = std::env::var("SLINT_BACKEND") {
        if existing.to_ascii_lowercase().contains("software") {
            ActiveRenderer::Software
        } else {
            ActiveRenderer::FemtoVg
        }
    } else if probe_opengl_available() {
        // SAFETY: Called on the main thread before Slint initializes its backend.
        unsafe { std::env::set_var("SLINT_BACKEND", "winit-femtovg") };
        ActiveRenderer::FemtoVg
    } else {
        // SAFETY: Called on the main thread before Slint initializes its backend.
        unsafe { std::env::set_var("SLINT_BACKEND", "winit-software") };
        ActiveRenderer::Software
    };

    let _ = std::fs::create_dir_all(logs_dir);
    let log_line = format!("active_renderer={}\n", selected.as_str());
    let _ = std::fs::write(logs_dir.join("renderer.log"), log_line);

    selected
}

#[cfg(target_os = "windows")]
fn probe_opengl_available() -> bool {
    use windows_sys::Win32::Graphics::OpenGL::{
        ChoosePixelFormat, PFD_DOUBLEBUFFER, PFD_DRAW_TO_WINDOW, PFD_MAIN_PLANE, PFD_SUPPORT_OPENGL,
        PFD_TYPE_RGBA, PIXELFORMATDESCRIPTOR,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetDC, ReleaseDC};

    // SAFETY: `GetDC(null)` returns the screen DC; released unconditionally below.
    let hdc = unsafe { GetDC(std::ptr::null_mut()) };
    if hdc.is_null() {
        return false;
    }

    let pfd = PIXELFORMATDESCRIPTOR {
        nSize: std::mem::size_of::<PIXELFORMATDESCRIPTOR>() as u16,
        nVersion: 1,
        dwFlags: PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER,
        iPixelType: PFD_TYPE_RGBA,
        cColorBits: 32,
        cAlphaBits: 8,
        cDepthBits: 24,
        cStencilBits: 8,
        iLayerType: PFD_MAIN_PLANE as u8,
        ..unsafe { std::mem::zeroed() }
    };

    // SAFETY: `hdc` is valid and `pfd` is properly initialized.
    let fmt = unsafe { ChoosePixelFormat(hdc, &pfd) };
    // SAFETY: `hdc` is released after probing.
    unsafe { ReleaseDC(std::ptr::null_mut(), hdc) };
    fmt != 0
}

#[cfg(not(target_os = "windows"))]
fn probe_opengl_available() -> bool {
    true
}

/// Shows a native Windows error dialog if no renderer can draw at all (`NF-U04`).
#[cfg(target_os = "windows")]
pub fn show_native_fatal_dialog(title: &str, message: &str) {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};

    let title_w: Vec<u16> = OsStr::new(title).encode_wide().chain(Some(0)).collect();
    let msg_w: Vec<u16> = OsStr::new(message).encode_wide().chain(Some(0)).collect();
    // SAFETY: Both wide strings are null-terminated.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            msg_w.as_ptr(),
            title_w.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

#[cfg(not(target_os = "windows"))]
pub fn show_native_fatal_dialog(title: &str, message: &str) {
    eprintln!("{title}: {message}");
}
