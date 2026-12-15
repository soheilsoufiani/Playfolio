//! Native Windows system tray icon (`Shell_NotifyIconW`) with Show, Pause tracking, and Quit
//! (`FR-TR01`, zero third-party tray crates, survives Slint window destruction).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Commands emitted from the system tray icon / context menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    Show,
    TogglePause,
    Quit,
}

/// Handle controlling the background system tray icon thread.
pub struct TrayHandle {
    paused: Arc<AtomicBool>,
    #[cfg(target_os = "windows")]
    hwnd_raw: isize,
}

impl TrayHandle {
    /// Updates the displayed Pause/Resume menu state.
    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Release);
    }

    /// Removes the tray icon and closes the tray message loop.
    pub fn shutdown(&self) {
        #[cfg(target_os = "windows")]
        if self.hwnd_raw != 0 {
            // SAFETY: `PostMessageW(WM_CLOSE)` safely signals the tray window thread to exit.
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
                    self.hwnd_raw as windows_sys::Win32::Foundation::HWND,
                    windows_sys::Win32::UI::WindowsAndMessaging::WM_CLOSE,
                    0,
                    0,
                );
            }
        }
    }
}

/// Spawns the Windows system tray icon thread (menu: Show, Pause tracking, Quit).
#[cfg(target_os = "windows")]
pub fn spawn_tray<F>(initial_paused: bool, on_command: F) -> anyhow::Result<TrayHandle>
where
    F: Fn(TrayCommand) + Send + Sync + 'static,
{
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::{mpsc, OnceLock};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows_sys::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
        DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, IDI_APPLICATION, LoadIconW,
        MF_CHECKED, MF_STRING, MF_UNCHECKED, MSG, PostQuitMessage, RegisterClassW,
        SetForegroundWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TrackPopupMenu, TranslateMessage,
        WM_APP, WM_CLOSE, WM_DESTROY, WM_LBUTTONDBLCLK, WM_RBUTTONUP, WNDCLASSW,
    };

    const WM_TRAY_ICON: u32 = WM_APP + 1;
    const CMD_SHOW: usize = 1001;
    const CMD_PAUSE: usize = 1002;
    const CMD_QUIT: usize = 1003;

    struct TrayCtx {
        paused: Arc<AtomicBool>,
        on_command: Box<dyn Fn(TrayCommand) + Send + Sync>,
    }

    static TRAY_CTX: OnceLock<TrayCtx> = OnceLock::new();
    let paused_flag = Arc::new(AtomicBool::new(initial_paused));
    let _ = TRAY_CTX.set(TrayCtx {
        paused: Arc::clone(&paused_flag),
        on_command: Box::new(on_command),
    });

    unsafe extern "system" fn tray_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_TRAY_ICON => {
                let ev = lparam as u32;
                if ev == WM_LBUTTONDBLCLK {
                    if let Some(ctx) = TRAY_CTX.get() {
                        (ctx.on_command)(TrayCommand::Show);
                    }
                } else if ev == WM_RBUTTONUP {
                    // SAFETY: Standard Win32 context menu lifecycle.
                    unsafe {
                        let menu = CreatePopupMenu();
                        if !menu.is_null() {
                            let show_w: Vec<u16> =
                                OsStr::new("Show Playfolio").encode_wide().chain(Some(0)).collect();
                            let pause_w: Vec<u16> =
                                OsStr::new("Pause tracking").encode_wide().chain(Some(0)).collect();
                            let quit_w: Vec<u16> =
                                OsStr::new("Quit").encode_wide().chain(Some(0)).collect();

                            let is_paused = TRAY_CTX
                                .get()
                                .map(|c| c.paused.load(Ordering::Acquire))
                                .unwrap_or(false);
                            let pause_flags = MF_STRING
                                | if is_paused { MF_CHECKED } else { MF_UNCHECKED };

                            AppendMenuW(menu, MF_STRING, CMD_SHOW, show_w.as_ptr());
                            AppendMenuW(menu, pause_flags, CMD_PAUSE, pause_w.as_ptr());
                            AppendMenuW(menu, MF_STRING, CMD_QUIT, quit_w.as_ptr());

                            let mut pt = POINT { x: 0, y: 0 };
                            GetCursorPos(&mut pt);
                            SetForegroundWindow(hwnd);
                            let chosen = TrackPopupMenu(
                                menu,
                                TPM_LEFTALIGN | TPM_BOTTOMALIGN | 0x0100, // TPM_RETURNCMD
                                pt.x,
                                pt.y,
                                0,
                                hwnd,
                                std::ptr::null(),
                            );
                            DestroyMenu(menu);

                            if let Some(ctx) = TRAY_CTX.get() {
                                match chosen as usize {
                                    CMD_SHOW => (ctx.on_command)(TrayCommand::Show),
                                    CMD_PAUSE => (ctx.on_command)(TrayCommand::TogglePause),
                                    CMD_QUIT => (ctx.on_command)(TrayCommand::Quit),
                                    _ => {}
                                }
                            }
                        }
                    }
                }
                0
            }
            WM_CLOSE => {
                // SAFETY: `hwnd` is destroyed cleanly on shutdown.
                unsafe { DestroyWindow(hwnd) };
                0
            }
            WM_DESTROY => {
                // SAFETY: Exits the tray thread message loop.
                unsafe { PostQuitMessage(0) };
                0
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    let (ready_tx, ready_rx) = mpsc::sync_channel::<anyhow::Result<isize>>(1);
    std::thread::Builder::new()
        .name("playfolio-tray".to_owned())
        .spawn(move || {
            let class_w: Vec<u16> = OsStr::new("PlayfolioTrayWnd")
                .encode_wide()
                .chain(Some(0))
                .collect();

            // SAFETY: Registers a minimal hidden message window class for the tray icon.
            let wc = WNDCLASSW {
                lpfnWndProc: Some(tray_wnd_proc),
                lpszClassName: class_w.as_ptr(),
                ..unsafe { std::mem::zeroed() }
            };
            unsafe { RegisterClassW(&wc) };

            // SAFETY: Hidden window created exclusively for `Shell_NotifyIconW`.
            let hwnd = unsafe {
                CreateWindowExW(
                    0,
                    class_w.as_ptr(),
                    class_w.as_ptr(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                )
            };
            if hwnd.is_null() {
                let _ = ready_tx.send(Err(anyhow::anyhow!(std::io::Error::last_os_error())));
                return;
            }

            let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = hwnd;
            nid.uID = 1;
            nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            nid.uCallbackMessage = WM_TRAY_ICON;
            nid.hIcon = unsafe { LoadIconW(std::ptr::null_mut(), IDI_APPLICATION) };
            for (dst, src) in nid.szTip.iter_mut().zip("Playfolio".encode_utf16()) {
                *dst = src;
            }
            unsafe { Shell_NotifyIconW(NIM_ADD, &nid) };
            let _ = ready_tx.send(Ok(hwnd as isize));

            let mut msg: MSG = unsafe { std::mem::zeroed() };
            while unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
                unsafe {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }

            unsafe { Shell_NotifyIconW(NIM_DELETE, &nid) };
        })?;

    let hwnd_raw = ready_rx
        .recv()
        .map_err(|_| anyhow::anyhow!("tray thread exited early"))??;

    Ok(TrayHandle {
        paused: paused_flag,
        hwnd_raw,
    })
}

#[cfg(not(target_os = "windows"))]
pub fn spawn_tray<F>(_initial_paused: bool, _on_command: F) -> anyhow::Result<TrayHandle>
where
    F: Fn(TrayCommand) + Send + Sync + 'static,
{
    Ok(TrayHandle {
        paused: Arc::new(AtomicBool::new(_initial_paused)),
    })
}
