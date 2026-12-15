//! Standard-user Windows startup registration (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`)
//! for Toggle #5 (`FR-S02`).

use anyhow::Result;

/// Registers or removes Playfolio from current-user Windows startup (`--minimized`).
#[cfg(target_os = "windows")]
pub fn sync_windows_autostart(enabled: bool) -> Result<()> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW,
        RegOpenKeyExW, RegSetValueExW,
    };

    let subkey: Vec<u16> = OsStr::new("Software\\Microsoft\\Windows\\CurrentVersion\\Run")
        .encode_wide()
        .chain(Some(0))
        .collect();
    let value_name: Vec<u16> = OsStr::new("Playfolio")
        .encode_wide()
        .chain(Some(0))
        .collect();

    let mut hkey: HKEY = std::ptr::null_mut();
    // SAFETY: Standard-user `HKCU` Run key open.
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        )
    };
    if status != 0 {
        return Err(anyhow::anyhow!(
            "failed to open HKCU Run registry key (code {status})"
        ));
    }

    let result = if enabled {
        let exe = std::env::current_exe()?;
        let cmd = format!("\"{}\" --minimized", exe.display());
        let cmd_w: Vec<u16> = OsStr::new(&cmd).encode_wide().chain(Some(0)).collect();
        let byte_len = (cmd_w.len() * std::mem::size_of::<u16>()) as u32;
        // SAFETY: `hkey` is open and `cmd_w` is null-terminated UTF-16.
        let set_status = unsafe {
            RegSetValueExW(
                hkey,
                value_name.as_ptr(),
                0,
                REG_SZ,
                cmd_w.as_ptr().cast(),
                byte_len,
            )
        };
        if set_status != 0 {
            Err(anyhow::anyhow!(
                "failed to set HKCU Run entry (code {set_status})"
            ))
        } else {
            Ok(())
        }
    } else {
        // SAFETY: Deleting value if present; ERROR_FILE_NOT_FOUND (2) is fine.
        let del_status = unsafe { RegDeleteValueW(hkey, value_name.as_ptr()) };
        if del_status != 0 && del_status != 2 {
            Err(anyhow::anyhow!(
                "failed to delete HKCU Run entry (code {del_status})"
            ))
        } else {
            Ok(())
        }
    };

    // SAFETY: `hkey` was opened above.
    unsafe { RegCloseKey(hkey) };
    result
}

#[cfg(not(target_os = "windows"))]
pub fn sync_windows_autostart(_enabled: bool) -> Result<()> {
    Ok(())
}
