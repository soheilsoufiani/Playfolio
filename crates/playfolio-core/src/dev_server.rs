//! Built-in Developer Mode loopback HTTP server on `127.0.0.1` (`FR-D01..FR-D04`).

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::thread::{self, JoinHandle};

use axum::Router;
use tokio::sync::oneshot;
use tower_http::services::ServeDir;

use crate::error::{CoreError, Result};

/// Running loopback `axum` server serving the exact production export directory.
pub struct DevServerHandle {
    addr: SocketAddr,
    export_dir: PathBuf,
    shutdown_tx: Option<oneshot::Sender<()>>,
    join: Option<JoinHandle<()>>,
}

impl DevServerHandle {
    /// Starts the Developer Mode server bound strictly to `127.0.0.1` (ephemeral port).
    ///
    /// Never binds `0.0.0.0` (`FR-D01`, `FR-D03`).
    pub fn start(export_dir: &Path) -> Result<Self> {
        if !export_dir.is_dir() {
            return Err(CoreError::NotFound(format!(
                "export directory does not exist: {}",
                export_dir.display()
            )));
        }

        let dir = export_dir.to_path_buf();
        let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<Result<SocketAddr>>(1);
        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();

        let dir_for_thread = dir.clone();
        let join = thread::Builder::new()
            .name("playfolio-dev-server".to_owned())
            .spawn(move || {
                let rt = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt,
                    Err(err) => {
                        let _ = ready_tx.send(Err(CoreError::Io(err)));
                        return;
                    }
                };

                rt.block_on(async move {
                    let bind_addr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
                    let listener = match tokio::net::TcpListener::bind(bind_addr).await {
                        Ok(l) => l,
                        Err(err) => {
                            let _ = ready_tx.send(Err(CoreError::Io(err)));
                            return;
                        }
                    };
                    let local_addr = match listener.local_addr() {
                        Ok(a) => a,
                        Err(err) => {
                            let _ = ready_tx.send(Err(CoreError::Io(err)));
                            return;
                        }
                    };

                    let app = Router::new().fallback_service(ServeDir::new(&dir_for_thread));
                    let _ = ready_tx.send(Ok(local_addr));

                    let _ = axum::serve(listener, app)
                        .with_graceful_shutdown(async {
                            let _ = shutdown_rx.await;
                        })
                        .await;
                });
            })?;

        let addr = ready_rx
            .recv()
            .map_err(|_| CoreError::Io(std::io::Error::other("dev server thread exited early")))??;

        Ok(Self {
            addr,
            export_dir: dir,
            shutdown_tx: Some(shutdown_tx),
            join: Some(join),
        })
    }

    /// Returns the loopback preview URL (`http://127.0.0.1:<port>`).
    #[must_use]
    pub fn url(&self) -> String {
        format!("http://{}", self.addr)
    }

    /// Returns the bound loopback socket address.
    #[must_use]
    pub const fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Returns the served export directory path (`FR-D04`).
    #[must_use]
    pub fn export_dir(&self) -> &Path {
        &self.export_dir
    }

    /// Gracefully stops the loopback server.
    pub fn shutdown(mut self) {
        self.stop_inner();
    }

    fn stop_inner(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for DevServerHandle {
    fn drop(&mut self) {
        self.stop_inner();
    }
}
