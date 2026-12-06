//! Playfolio desktop application entrypoint (Phase 1 minimal shell).

use anyhow::Result;

fn main() -> Result<()> {
    // Full Slint UI, tray lifecycle, and single-instance wakeup are implemented in Phase 4.
    let paths = playfolio_core::RuntimePaths::resolve_default()?;
    paths.ensure_dirs()?;
    let _conn = playfolio_core::store::open_writer_connection(paths.db_path())?;
    Ok(())
}
