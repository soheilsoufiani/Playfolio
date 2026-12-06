//! Windows-only Win32 process enumeration, monotonic clock, and foreground hook adapters.
//!
//! Uses ONLY the allowed Win32 APIs in SRS §7.3 (`NF-S02`).

use std::ffi::OsString;
use std::mem::size_of;
use std::os::windows::ffi::OsStringExt;
use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HWND, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EVENT_SYSTEM_FOREGROUND, GA_ROOT, GetAncestor, GetForegroundWindow, GetWindowThreadProcessId,
    IsIconic, MSG, PM_REMOVE, PeekMessageW, TranslateMessage, DispatchMessageW,
    WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
};

use crate::error::{CoreError, Result};
use crate::process::{MonotonicClock, ProcessEnumerator, ProcessInfo, normalize_exe_path};

static FOREGROUND_DIRTY: AtomicBool = AtomicBool::new(false);

/// Production monotonic clock backed by Win32 `GetTickCount64`.
#[derive(Debug, Default, Clone, Copy)]
pub struct Win32MonotonicClock;

impl MonotonicClock for Win32MonotonicClock {
    fn now_ms(&self) -> u64 {
        // SAFETY: `GetTickCount64` takes no pointers and has no preconditions.
        unsafe { GetTickCount64() }
    }
}

/// Production process enumerator using `CreateToolhelp32Snapshot` + `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)`.
#[derive(Debug, Default)]
pub struct Win32ProcessEnumerator;

impl ProcessEnumerator for Win32ProcessEnumerator {
    fn snapshot(&mut self) -> Result<Vec<ProcessInfo>> {
        // SAFETY: `CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)` returns a valid handle or `INVALID_HANDLE_VALUE`.
        let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if snap == INVALID_HANDLE_VALUE {
            return Err(CoreError::Io(std::io::Error::last_os_error()));
        }

        let mut processes = Vec::with_capacity(256);
        let mut entry: PROCESSENTRY32W = unsafe {
            // SAFETY: `PROCESSENTRY32W` is a plain Win32 C struct; `dwSize` is initialized before use.
            let mut e: PROCESSENTRY32W = std::mem::zeroed();
            e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            e
        };

        // SAFETY: `snap` is a valid snapshot handle and `entry.dwSize` is initialized.
        let mut has_next = unsafe { Process32FirstW(snap, &mut entry) } != 0;
        while has_next {
            let pid = entry.th32ProcessID;
            if pid != 0 {
                let exe_name = utf16_z_to_string(&entry.szExeFile).to_ascii_lowercase();
                let (exe_path, creation_time) = query_limited_process_info(pid);
                processes.push(ProcessInfo {
                    pid,
                    parent_pid: entry.th32ParentProcessID,
                    creation_time,
                    exe_path,
                    exe_name,
                });
            }
            // SAFETY: `snap` and `entry` remain valid for iteration.
            has_next = unsafe { Process32NextW(snap, &mut entry) } != 0;
        }

        // SAFETY: `snap` was returned by `CreateToolhelp32Snapshot` and not yet closed.
        unsafe { CloseHandle(snap) };
        Ok(processes)
    }
}

fn query_limited_process_info(pid: u32) -> (Option<String>, u64) {
    // SAFETY: `OpenProcess` with `PROCESS_QUERY_LIMITED_INFORMATION` is standard-user safe.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return (None, 0);
    }

    let mut creation_ft: FILETIME = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let mut exit_ft = creation_ft;
    let mut kernel_ft = creation_ft;
    let mut user_ft = creation_ft;

    // SAFETY: `handle` is valid and all four `FILETIME` pointers are stack-allocated and aligned.
    let times_ok = unsafe {
        GetProcessTimes(
            handle,
            &mut creation_ft,
            &mut exit_ft,
            &mut kernel_ft,
            &mut user_ft,
        )
    } != 0;

    let creation_time = if times_ok {
        (u64::from(creation_ft.dwHighDateTime) << 32) | u64::from(creation_ft.dwLowDateTime)
    } else {
        0
    };

    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: `handle` is valid and `buf` has capacity `len` u16 elements.
    let name_ok = unsafe { QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len) } != 0;

    // SAFETY: `handle` is valid and no longer needed after queries complete.
    unsafe { CloseHandle(handle) };

    let exe_path = if name_ok && len > 0 {
        let raw = OsString::from_wide(&buf[..len as usize])
            .to_string_lossy()
            .into_owned();
        Some(normalize_exe_path(&raw))
    } else {
        None
    };

    (exe_path, creation_time)
}

/// Foreground root window inspection result using allowed Win32 APIs (`NF-S02`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Win32ForegroundInfo {
    pub pid: u32,
    pub is_minimized: bool,
    pub is_cloaked: bool,
}

/// Inspects the current foreground root window (`GetForegroundWindow`, `GetAncestor`, `IsIconic`,
/// `DwmGetWindowAttribute(DWMWA_CLOAKED)`).
#[must_use]
pub fn inspect_foreground_window() -> Option<Win32ForegroundInfo> {
    // SAFETY: `GetForegroundWindow` takes no arguments and returns an HWND or null.
    let fg: HWND = unsafe { GetForegroundWindow() };
    if fg.is_null() {
        return None;
    }

    // SAFETY: `fg` is non-null; `GA_ROOT` returns the root window or null.
    let root: HWND = unsafe { GetAncestor(fg, GA_ROOT) };
    let target = if root.is_null() { fg } else { root };

    // SAFETY: `target` is a valid HWND from `GetForegroundWindow`/`GetAncestor`.
    let is_minimized = unsafe { IsIconic(target) } != 0;

    let mut cloaked: u32 = 0;
    // SAFETY: `cloaked` is a `u32` matching `size_of::<u32>()` for `DWMWA_CLOAKED`.
    let hr = unsafe {
        DwmGetWindowAttribute(
            target,
            DWMWA_CLOAKED as u32,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        )
    };
    let is_cloaked = hr == 0 && cloaked != 0;

    let mut pid: u32 = 0;
    // SAFETY: `pid` is a valid mutable `u32` pointer.
    unsafe { GetWindowThreadProcessId(target, &mut pid) };
    if pid == 0 {
        return None;
    }

    Some(Win32ForegroundInfo {
        pid,
        is_minimized,
        is_cloaked,
    })
}

/// Out-of-context `SetWinEventHook` + optional `WTSRegisterSessionNotification` handle guard.
pub struct WinEventHookGuard {
    hook: HWINEVENTHOOK,
    wts_hwnd: Option<HWND>,
}

impl WinEventHookGuard {
    /// Installs `SetWinEventHook(EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS)`.
    pub fn install(wts_hwnd: Option<HWND>) -> Result<Self> {
        // SAFETY: Out-of-context WinEvent callback only sets an atomic flag (`FOREGROUND_DIRTY`).
        let hook = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                std::ptr::null_mut(),
                Some(win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            )
        };
        if hook.is_null() {
            return Err(CoreError::Io(std::io::Error::last_os_error()));
        }

        if let Some(hwnd) = wts_hwnd {
            // SAFETY: `hwnd` is owned by the caller for session lock/unlock notifications.
            let ok = unsafe { WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) };
            if ok == 0 {
                unsafe { UnhookWinEvent(hook) };
                return Err(CoreError::Io(std::io::Error::last_os_error()));
            }
        }

        Ok(Self { hook, wts_hwnd })
    }

    /// Pumps any queued Win32 messages on the hook thread so out-of-context callbacks fire.
    pub fn pump_messages(&self) -> bool {
        let mut msg: MSG = unsafe { std::mem::zeroed() };
        // SAFETY: Standard Win32 `PeekMessageW` loop on the thread that installed the hook.
        while unsafe { PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) } != 0 {
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        FOREGROUND_DIRTY.swap(false, Ordering::AcqRel)
    }
}

impl Drop for WinEventHookGuard {
    fn drop(&mut self) {
        if let Some(hwnd) = self.wts_hwnd {
            // SAFETY: Unregisters the session notification registered in `install`.
            unsafe { WTSUnRegisterSessionNotification(hwnd) };
        }
        if !self.hook.is_null() {
            // SAFETY: Unhooks the `HWINEVENTHOOK` installed in `install`.
            unsafe { UnhookWinEvent(self.hook) };
        }
    }
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    // Never call UI/window functions from the WinEvent callback (`FR-TR04`).
    FOREGROUND_DIRTY.store(true, Ordering::Release);
}

fn utf16_z_to_string(slice: &[u16]) -> String {
    let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    OsString::from_wide(&slice[..end])
        .to_string_lossy()
        .into_owned()
}
