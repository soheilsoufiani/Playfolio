//! Cover art fetching, display-size disk thumbnail cache, and 2-worker decode pool (SRS §4.5).

use std::collections::VecDeque;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};

use image::ImageFormat;
use image::imageops::FilterType;
use reqwest::blocking::Client;
use serde::Deserialize;

use crate::error::{CoreError, Result};
use crate::models::CoverSource;
use crate::paths::RuntimePaths;
use crate::secrets::{SecretKey, SecretStore};

/// Maximum pixel dimension for library tile thumbnails (`FR-C02`, `FR-C03`).
pub const DEFAULT_THUMBNAIL_MAX_SIDE: u32 = 240;

/// Fixed worker pool size for off-UI-thread cover decoding (`FR-C02`).
pub const COVER_WORKER_COUNT: usize = 2;

/// Copies a user-selected local image into `%LOCALAPPDATA%\Playfolio\covers\<game_id>.<ext>`
/// and builds its 240 px disk thumbnail cache entry (`FR-C01`, `FR-C02`).
pub fn import_manual_cover(
    paths: &RuntimePaths,
    game_id: &str,
    source_file: &Path,
) -> Result<String> {
    if !source_file.is_file() {
        return Err(CoreError::NotFound(format!(
            "cover file not found: {}",
            source_file.display()
        )));
    }
    paths.ensure_dirs()?;

    let ext = source_file
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .filter(|e| matches!(e.as_str(), "png" | "jpg" | "jpeg" | "webp"))
        .unwrap_or_else(|| "png".to_owned());

    let rel_path = format!("covers/{game_id}.{ext}");
    let dest = paths.root().join(&rel_path);
    std::fs::copy(source_file, &dest)?;

    let _ = ensure_thumbnail_cached(paths, game_id, &dest, DEFAULT_THUMBNAIL_MAX_SIDE)?;
    Ok(rel_path)
}

/// Fetches a cover for a game following the exact SRS priority (`FR-C01`):
/// (1) Steam CDN if `steam_app_id` is set, (2) SteamGridDB with user's API key.
/// Returns `Ok(None)` if auto-fetch is disabled or no source succeeded.
pub fn fetch_cover_for_game(
    paths: &RuntimePaths,
    secrets: &dyn SecretStore,
    game_id: &str,
    display_name: &str,
    steam_app_id: Option<i64>,
    cover_auto_fetch: bool,
) -> Result<Option<(String, CoverSource)>> {
    if !cover_auto_fetch {
        return Ok(None);
    }
    paths.ensure_dirs()?;

    let client = Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .user_agent("Playfolio/1.0")
        .build()
        .map_err(|e| CoreError::Network(e.to_string()))?;

    if let Some(app_id) = steam_app_id
        && let Some(bytes) = try_fetch_steam_cdn(&client, app_id)?
    {
        let rel = save_fetched_cover(paths, game_id, &bytes)?;
        return Ok(Some((rel, CoverSource::SteamCdn)));
    }

    if let Some(api_key) = secrets.get(SecretKey::SteamGridDbApiKey)?
        && let Some(bytes) = try_fetch_steamgriddb(&client, display_name, api_key.expose())?
    {
        let rel = save_fetched_cover(paths, game_id, &bytes)?;
        return Ok(Some((rel, CoverSource::Steamgriddb)));
    }

    Ok(None)
}

fn try_fetch_steam_cdn(client: &Client, app_id: i64) -> Result<Option<Vec<u8>>> {
    let urls = [
        format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{app_id}/library_600x900_2x.jpg"),
        format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{app_id}/library_600x900.jpg"),
    ];
    for url in urls {
        let resp = client
            .get(&url)
            .send()
            .map_err(|e| CoreError::Network(e.to_string()))?;
        if resp.status().is_success() {
            let bytes = resp
                .bytes()
                .map_err(|e| CoreError::Network(e.to_string()))?;
            if !bytes.is_empty() {
                return Ok(Some(bytes.to_vec()));
            }
        }
    }
    Ok(None)
}

#[derive(Deserialize)]
struct SgdbSearchResp {
    data: Vec<SgdbGame>,
}

#[derive(Deserialize)]
struct SgdbGame {
    id: u64,
}

#[derive(Deserialize)]
struct SgdbGridsResp {
    data: Vec<SgdbGrid>,
}

#[derive(Deserialize)]
struct SgdbGrid {
    url: String,
}

fn try_fetch_steamgriddb(
    client: &Client,
    display_name: &str,
    api_key: &str,
) -> Result<Option<Vec<u8>>> {
    let search_url = format!(
        "https://www.steamgriddb.com/api/v2/search/autocomplete/{}",
        percent_encode_segment(display_name)
    );
    let search_resp = client
        .get(&search_url)
        .bearer_auth(api_key)
        .send()
        .map_err(|e| CoreError::Network(e.to_string()))?;
    if !search_resp.status().is_success() {
        return Ok(None);
    }
    let parsed: SgdbSearchResp = search_resp
        .json()
        .map_err(|e| CoreError::Network(e.to_string()))?;
    let Some(first) = parsed.data.first() else {
        return Ok(None);
    };

    let grids_url = format!("https://www.steamgriddb.com/api/v2/grids/game/{}", first.id);
    let grids_resp = client
        .get(&grids_url)
        .bearer_auth(api_key)
        .send()
        .map_err(|e| CoreError::Network(e.to_string()))?;
    if !grids_resp.status().is_success() {
        return Ok(None);
    }
    let grids: SgdbGridsResp = grids_resp
        .json()
        .map_err(|e| CoreError::Network(e.to_string()))?;
    let Some(grid) = grids.data.first() else {
        return Ok(None);
    };

    let img_resp = client
        .get(&grid.url)
        .send()
        .map_err(|e| CoreError::Network(e.to_string()))?;
    if !img_resp.status().is_success() {
        return Ok(None);
    }
    let bytes = img_resp
        .bytes()
        .map_err(|e| CoreError::Network(e.to_string()))?;
    Ok(Some(bytes.to_vec()))
}

fn save_fetched_cover(paths: &RuntimePaths, game_id: &str, raw_bytes: &[u8]) -> Result<String> {
    let rel_path = format!("covers/{game_id}.jpg");
    let dest = paths.root().join(&rel_path);
    std::fs::write(&dest, raw_bytes)?;
    let _ = ensure_thumbnail_cached(paths, game_id, &dest, DEFAULT_THUMBNAIL_MAX_SIDE)?;
    Ok(rel_path)
}

/// Decodes `source_path` at display size (`max_side`, e.g. 240 px) and writes PNG bytes into
/// `%LOCALAPPDATA%\Playfolio\cache\<game_id>.png` (`FR-C02`, `FR-C03`).
pub fn ensure_thumbnail_cached(
    paths: &RuntimePaths,
    game_id: &str,
    source_path: &Path,
    max_side: u32,
) -> Result<PathBuf> {
    let cache_path = paths.cache_dir().join(format!("{game_id}.png"));
    if cache_path.is_file() {
        return Ok(cache_path);
    }
    if !source_path.is_file() {
        return Err(CoreError::NotFound(format!(
            "cover file missing: {}",
            source_path.display()
        )));
    }

    let img = image::open(source_path).map_err(|e| CoreError::Image(e.to_string()))?;
    let thumb = img.resize(max_side.max(1), max_side.max(1), FilterType::Triangle);
    let mut encoded = Cursor::new(Vec::new());
    thumb
        .write_to(&mut encoded, ImageFormat::Png)
        .map_err(|e| CoreError::Image(e.to_string()))?;
    std::fs::write(&cache_path, encoded.into_inner())?;
    Ok(cache_path)
}

/// Loads cached display-size thumbnail bytes if available, returning `Ok(None)` cleanly if
/// the local cover file is absent (e.g., after a DB-only backup restore, `FR-B03`).
pub fn load_thumbnail_bytes_if_available(
    paths: &RuntimePaths,
    game_id: &str,
    cover_path: Option<&str>,
    max_side: u32,
) -> Result<Option<Vec<u8>>> {
    let cache_path = paths.cache_dir().join(format!("{game_id}.png"));
    if cache_path.is_file() {
        return Ok(Some(std::fs::read(cache_path)?));
    }
    let Some(rel) = cover_path else {
        return Ok(None);
    };
    let full = resolve_media_path(paths, rel);
    if !full.is_file() {
        return Ok(None);
    }
    let built = ensure_thumbnail_cached(paths, game_id, &full, max_side)?;
    Ok(Some(std::fs::read(built)?))
}

/// Resolves a stored relative media path (e.g. `"covers/<id>.png"`) or absolute path.
#[must_use]
pub fn resolve_media_path(paths: &RuntimePaths, stored: &str) -> PathBuf {
    let p = Path::new(stored);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        paths.root().join(p)
    }
}

/// Removes unreferenced cover & thumbnail files when a game is hard-deleted (`FR-G04`).
pub fn cleanup_game_media_files(
    paths: &RuntimePaths,
    game_id: &str,
    cover_path: Option<&str>,
    cover_still_referenced: bool,
) {
    let cache_file = paths.cache_dir().join(format!("{game_id}.png"));
    let _ = std::fs::remove_file(cache_file);

    if !cover_still_referenced && let Some(rel) = cover_path {
        let full = resolve_media_path(paths, rel);
        if full.starts_with(paths.covers_dir()) {
            let _ = std::fs::remove_file(full);
        }
    }
}

/// Cancellation token for scrolled-away thumbnail decode requests (`FR-C02`).
#[derive(Debug, Default, Clone)]
pub struct CancelToken {
    cancelled: Arc<AtomicBool>,
}

impl CancelToken {
    /// Marks this request as cancelled so a worker skips decoding it.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    /// Returns `true` if the request was cancelled.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
}

type CoverCallback = Box<dyn FnOnce(Result<Option<Vec<u8>>>) + Send>;

struct CoverJob {
    paths: RuntimePaths,
    game_id: String,
    cover_path: Option<String>,
    max_side: u32,
    cancel: CancelToken,
    on_done: CoverCallback,
}

#[derive(Default)]
struct PoolQueue {
    jobs: VecDeque<CoverJob>,
    shutdown: bool,
}

/// Bounded 2-worker thumbnail decode pool (`FR-C02`: never one thread per image).
pub struct CoverWorkerPool {
    queue: Arc<(Mutex<PoolQueue>, Condvar)>,
    workers: Vec<JoinHandle<()>>,
}

impl CoverWorkerPool {
    /// Starts the bounded 2-worker cover decode pool.
    #[must_use]
    pub fn new(worker_count: usize) -> Self {
        let count = worker_count.clamp(1, COVER_WORKER_COUNT);
        let queue = Arc::new((Mutex::new(PoolQueue::default()), Condvar::new()));
        let mut workers = Vec::with_capacity(count);

        for idx in 0..count {
            let q = Arc::clone(&queue);
            if let Ok(handle) = thread::Builder::new()
                .name(format!("playfolio-cover-{idx}"))
                .spawn(move || worker_loop(q))
            {
                workers.push(handle);
            }
        }

        Self { queue, workers }
    }

    /// Enqueues a thumbnail decode job; returns a [`CancelToken`] for scroll cancellation.
    pub fn submit<F>(
        &self,
        paths: RuntimePaths,
        game_id: String,
        cover_path: Option<String>,
        max_side: u32,
        on_done: F,
    ) -> CancelToken
    where
        F: FnOnce(Result<Option<Vec<u8>>>) + Send + 'static,
    {
        let cancel = CancelToken::default();
        let job = CoverJob {
            paths,
            game_id,
            cover_path,
            max_side,
            cancel: cancel.clone(),
            on_done: Box::new(on_done),
        };
        let (lock, cv) = &*self.queue;
        if let Ok(mut guard) = lock.lock() {
            guard.jobs.push_back(job);
            cv.notify_one();
        }
        cancel
    }
}

impl Drop for CoverWorkerPool {
    fn drop(&mut self) {
        let (lock, cv) = &*self.queue;
        if let Ok(mut guard) = lock.lock() {
            guard.shutdown = true;
            guard.jobs.clear();
            cv.notify_all();
        }
        for handle in self.workers.drain(..) {
            let _ = handle.join();
        }
    }
}

fn worker_loop(queue: Arc<(Mutex<PoolQueue>, Condvar)>) {
    let (lock, cv) = &*queue;
    loop {
        let job = {
            let Ok(mut guard) = lock.lock() else {
                return;
            };
            while guard.jobs.is_empty() && !guard.shutdown {
                let Ok(next) = cv.wait(guard) else {
                    return;
                };
                guard = next;
            }
            if guard.shutdown {
                return;
            }
            guard.jobs.pop_front()
        };

        let Some(job) = job else {
            continue;
        };
        if job.cancel.is_cancelled() {
            continue;
        }
        let result = load_thumbnail_bytes_if_available(
            &job.paths,
            &job.game_id,
            job.cover_path.as_deref(),
            job.max_side,
        );
        if !job.cancel.is_cancelled() {
            (job.on_done)(result);
        }
    }
}

fn percent_encode_segment(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}
