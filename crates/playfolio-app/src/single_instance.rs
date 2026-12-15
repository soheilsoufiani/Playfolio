//! Single-instance enforcement via named Win32 mutex + loopback `SHOW` wakeup (`FR-L01`, `C-06`).

use std::io::{BufRead, BufReader, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::thread;

use anyhow::Result;

/// Guard holding the single-instance mutex and loopback wakeup listener.
pub struct SingleInstanceGuard {
    port_file: PathBuf,
    #[cfg(target_os = "windows")]
    mutex_handle: windows_sys::Win32::Foundation::HANDLE,
}

impl SingleInstanceGuard {
    /// Attempts to acquire the single-instance lock.
    ///
    /// Returns `Ok(Some(guard))` if this is the primary instance, or `Ok(None)` if an existing
    /// instance was found and notified with `SHOW` (caller must exit immediately).
    pub fn acquire<F>(runtime_root: &Path, on_show_requested: F) -> Result<Option<Self>>
    where
        F: Fn() + Send + Sync + 'static,
    {
        std::fs::create_dir_all(runtime_root)?;
        let port_file = runtime_root.join("instance.port");

        #[cfg(target_os = "windows")]
        let mutex_handle = {
            use std::ffi::OsStr;
            use std::os::windows::ffi::OsStrExt;
            use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
            use windows_sys::Win32::System::Threading::CreateMutexW;

            let name: Vec<u16> = OsStr::new("Local\\PlayfolioSingleInstanceMutex")
                .encode_wide()
                .chain(Some(0))
                .collect();
            // SAFETY: `name` is null-terminated; default security attributes.
            let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
            if handle.is_null() {
                return Err(std::io::Error::last_os_error().into());
            }
            // SAFETY: `GetLastError` checks whether the named mutex already existed.
            if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
                // SAFETY: Closing duplicate handle before notifying existing instance.
                unsafe { windows_sys::Win32::Foundation::CloseHandle(handle) };
                notify_existing_instance(&port_file);
                return Ok(None);
            }
            handle
        };

        let bind_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
        let listener = TcpListener::bind(bind_addr)?;
        let port = listener.local_addr()?.port();
        std::fs::write(&port_file, port.to_string())?;

        thread::Builder::new()
            .name("playfolio-single-instance".to_owned())
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    let mut reader = BufReader::new(stream);
                    let mut line = String::new();
                    if reader.read_line(&mut line).is_ok() && line.trim() == "SHOW" {
                        on_show_requested();
                    }
                }
            })?;

        Ok(Some(Self {
            port_file,
            #[cfg(target_os = "windows")]
            mutex_handle,
        }))
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.port_file);
        #[cfg(target_os = "windows")]
        if !self.mutex_handle.is_null() {
            // SAFETY: `mutex_handle` was created in `acquire` and not yet closed.
            unsafe { windows_sys::Win32::Foundation::CloseHandle(self.mutex_handle) };
        }
    }
}

fn notify_existing_instance(port_file: &Path) {
    if let Ok(raw) = std::fs::read_to_string(port_file)
        && let Ok(port) = raw.trim().parse::<u16>()
        && let Ok(mut stream) = TcpStream::connect((Ipv4Addr::LOCALHOST, port))
    {
        let _ = stream.write_all(b"SHOW\n");
    }
}
