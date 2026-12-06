//! Deterministic pure HTML + CSS static-site exporter and Telegram link normalizer
//! (SRS §4.7, §4.8, §9.1–§9.3).

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use rusqlite::Connection;

use crate::covers::resolve_media_path;
use crate::error::Result;
use crate::models::{AppSettings, GameSummary, Profile};
use crate::paths::RuntimePaths;
use crate::store;

/// Summary returned after rebuilding the deterministic static-site export directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportSummary {
    pub export_dir: PathBuf,
    pub game_pages_written: usize,
    pub assets_copied: usize,
    pub missing_media_skipped: usize,
}

/// Normalizes a user-entered Telegram channel username or URL (`FR-TG01`, `FR-TG02`).
///
/// Strips whitespace, leading `@`, `https://t.me/`, `http://t.me/`, and trailing `/`.
/// Returns `None` if the normalized value is empty.
#[must_use]
pub fn normalize_telegram_username(raw: &str) -> Option<String> {
    let mut s = raw.trim();
    for prefix in ["https://t.me/", "http://t.me/", "t.me/"] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest;
            break;
        }
    }
    s = s.trim_start_matches('@').trim_end_matches('/').trim();
    if s.is_empty() {
        None
    } else {
        Some(s.to_owned())
    }
}

/// Returns `true` if a normalized Telegram string looks like a `+<phone-number>` link
/// that leaks a phone number (`FR-TG03`).
#[must_use]
pub fn looks_like_phone_telegram_link(normalized: &str) -> bool {
    let Some(rest) = normalized.strip_prefix('+') else {
        return false;
    };
    !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit() || c == '-' || c == ' ')
}

/// Rebuilds `%LOCALAPPDATA%\Playfolio\export\` from scratch (`FR-W01`, §9.1–§9.3).
///
/// Deterministic and idempotent: excludes `hidden = 1` games, keeps `paused = 1` games,
/// omits individual session timestamps, respects `disable_achievements`, and skips any
/// missing local cover/avatar files cleanly without erroring (`FR-B03`).
pub fn export_static_site(paths: &RuntimePaths, conn: &Connection) -> Result<ExportSummary> {
    paths.ensure_dirs()?;
    let export_dir = paths.export_dir().to_path_buf();

    if export_dir.exists() {
        std::fs::remove_dir_all(&export_dir)?;
    }
    let covers_out = export_dir.join("assets").join("covers");
    std::fs::create_dir_all(&covers_out)?;

    std::fs::write(
        export_dir.join("assets").join("style.css"),
        STATIC_STYLE_CSS,
    )?;

    let profile = store::get_profile(conn)?;
    let settings = store::get_settings(conn)?;
    let summaries = store::list_games_batched(conn)?;
    let full_games = store::list_all_games(conn)?;
    let comments_by_id: std::collections::HashMap<&str, &str> = full_games
        .iter()
        .map(|g| (g.id.as_str(), g.comment.as_str()))
        .collect();

    let mut assets_copied = 0usize;
    let mut missing_media_skipped = 0usize;

    let avatar_rel = copy_asset_if_present(
        paths,
        profile.avatar_path.as_deref(),
        "avatar",
        &covers_out,
        &mut assets_copied,
        &mut missing_media_skipped,
    )?;

    let visible_games: Vec<&GameSummary> = summaries.iter().filter(|g| !g.hidden).collect();

    let mut game_cover_rels: Vec<Option<String>> = Vec::with_capacity(visible_games.len());
    for g in &visible_games {
        let rel = copy_asset_if_present(
            paths,
            g.cover_path.as_deref(),
            &g.slug,
            &covers_out,
            &mut assets_copied,
            &mut missing_media_skipped,
        )?;
        game_cover_rels.push(rel);
    }

    let index_html = render_index_html(
        &profile,
        &settings,
        avatar_rel.as_deref(),
        &visible_games,
        &game_cover_rels,
    );
    std::fs::write(export_dir.join("index.html"), index_html)?;

    let mut game_pages_written = 0usize;
    for (g, cover_rel) in visible_games.iter().zip(game_cover_rels.iter()) {
        // Locked to canonical lowercase GUID (`games.id`, §9.1).
        let game_dir = export_dir.join("games").join(&g.slug);
        std::fs::create_dir_all(&game_dir)?;
        let comment = comments_by_id.get(g.id.as_str()).copied().unwrap_or("");
        let page_html = render_game_html(
            &profile,
            &settings,
            avatar_rel.as_deref(),
            g,
            cover_rel.as_deref(),
            comment,
        );
        std::fs::write(game_dir.join("index.html"), page_html)?;
        game_pages_written += 1;
    }

    Ok(ExportSummary {
        export_dir,
        game_pages_written,
        assets_copied,
        missing_media_skipped,
    })
}

fn copy_asset_if_present(
    paths: &RuntimePaths,
    stored: Option<&str>,
    target_stem: &str,
    covers_out: &Path,
    copied: &mut usize,
    skipped: &mut usize,
) -> Result<Option<String>> {
    let Some(raw) = stored else {
        return Ok(None);
    };
    let src = resolve_media_path(paths, raw);
    if !src.is_file() {
        *skipped += 1;
        return Ok(None);
    }
    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .filter(|e| matches!(e.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif"))
        .unwrap_or_else(|| "png".to_owned());
    let file_name = format!("{target_stem}.{ext}");
    std::fs::copy(&src, covers_out.join(&file_name))?;
    *copied += 1;
    Ok(Some(format!("assets/covers/{file_name}")))
}

fn render_index_html(
    profile: &Profile,
    settings: &AppSettings,
    avatar_rel: Option<&str>,
    games: &[&GameSummary],
    cover_rels: &[Option<String>],
) -> String {
    let display_name = profile
        .display_name
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Playfolio");
    let bio = profile.bio.as_deref().unwrap_or("");
    let title = format!("{display_name} — Playfolio");

    let mut html = String::with_capacity(4096);
    push_head(&mut html, &title, bio, avatar_rel, "assets/style.css");
    html.push_str("<body>\n<div class=\"container\">\n");
    push_profile_header(&mut html, display_name, bio, profile, avatar_rel, "");

    html.push_str("<main>\n<section class=\"grid\">\n");
    for (g, cover) in games.iter().zip(cover_rels.iter()) {
        let _ = writeln!(html, "<a class=\"card\" href=\"games/{}/\">", escape_html(&g.slug));
        if let Some(cov) = cover {
            let _ = writeln!(
                html,
                "  <img class=\"cover\" src=\"{}\" alt=\"{}\" loading=\"lazy\" />",
                escape_html(cov),
                escape_html(&g.display_name)
            );
        } else {
            html.push_str("  <div class=\"cover placeholder\">No Cover</div>\n");
        }
        html.push_str("  <div class=\"card-body\">\n");
        let _ = writeln!(html, "    <h2>{}</h2>", escape_html(&g.display_name));
        let _ = writeln!(
            html,
            "    <p class=\"meta\">{}</p>",
            escape_html(&format_playtime(g.playtime_s))
        );
        if !settings.disable_achievements && g.achievements_total > 0 {
            let pct = (u64::from(g.achievements_unlocked) * 100) / u64::from(g.achievements_total);
            let _ = writeln!(
                html,
                "    <p class=\"meta\">Achievements: {pct}% ({}/{})</p>",
                g.achievements_unlocked, g.achievements_total
            );
        }
        html.push_str("  </div>\n</a>\n");
    }
    html.push_str("</section>\n</main>\n");
    push_footer(&mut html);
    html.push_str("</div>\n</body>\n</html>\n");
    html
}

fn render_game_html(
    profile: &Profile,
    settings: &AppSettings,
    avatar_rel: Option<&str>,
    game: &GameSummary,
    cover_rel: Option<&str>,
    comment: &str,
) -> String {
    let display_name = profile
        .display_name
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("Playfolio");
    let bio = profile.bio.as_deref().unwrap_or("");
    let title = format!("{} — {display_name}", game.display_name);

    let og_img = cover_rel
        .map(|c| format!("../../{c}"))
        .or_else(|| avatar_rel.map(|a| format!("../../{a}")));

    let mut html = String::with_capacity(4096);
    push_head(
        &mut html,
        &title,
        comment,
        og_img.as_deref(),
        "../../assets/style.css",
    );
    html.push_str("<body>\n<div class=\"container\">\n");
    push_profile_header(&mut html, display_name, bio, profile, avatar_rel, "../../");

    html.push_str("<main class=\"game-detail\">\n");
    html.push_str("<p><a class=\"back-link\" href=\"../../\">&larr; Back to Library</a></p>\n");
    html.push_str("<article class=\"detail-card\">\n");
    if let Some(cov) = cover_rel {
        let _ = writeln!(
            html,
            "  <img class=\"detail-cover\" src=\"../../{}\" alt=\"{}\" />",
            escape_html(cov),
            escape_html(&game.display_name)
        );
    }
    html.push_str("  <div class=\"detail-info\">\n");
    let _ = writeln!(html, "    <h1>{}</h1>", escape_html(&game.display_name));
    let _ = writeln!(
        html,
        "    <p class=\"playtime\"><strong>{}</strong> — Runtime (like Steam: from game open to game close, even if you alt-tab or go AFK)</p>",
        escape_html(&format_playtime(game.playtime_s))
    );
    if !settings.disable_achievements && game.achievements_total > 0 {
        let pct = (u64::from(game.achievements_unlocked) * 100) / u64::from(game.achievements_total);
        let _ = writeln!(
            html,
            "    <p class=\"achievements\">Achievements (manual entry): {} of {} ({pct}%)</p>",
            game.achievements_unlocked, game.achievements_total
        );
    }
    if !comment.trim().is_empty() {
        let _ = writeln!(
            html,
            "    <blockquote class=\"comment\">{}</blockquote>",
            escape_html(comment)
        );
    }
    html.push_str("  </div>\n</article>\n</main>\n");
    push_footer(&mut html);
    html.push_str("</div>\n</body>\n</html>\n");
    html
}

fn push_head(
    html: &mut String,
    title: &str,
    description: &str,
    og_image: Option<&str>,
    css_href: &str,
) {
    html.push_str("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\" />\n");
    html.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\" />\n");
    let _ = writeln!(html, "<title>{}</title>", escape_html(title));
    let _ = writeln!(html, "<meta property=\"og:title\" content=\"{}\" />", escape_html(title));
    let _ = writeln!(
        html,
        "<meta property=\"og:description\" content=\"{}\" />",
        escape_html(description)
    );
    if let Some(img) = og_image {
        let _ = writeln!(
            html,
            "<meta property=\"og:image\" content=\"{}\" />",
            escape_html(img)
        );
    }
    let _ = writeln!(html, "<link rel=\"stylesheet\" href=\"{}\" />", escape_html(css_href));
    html.push_str("</head>\n");
}

fn push_profile_header(
    html: &mut String,
    display_name: &str,
    bio: &str,
    profile: &Profile,
    avatar_rel: Option<&str>,
    prefix: &str,
) {
    html.push_str("<header class=\"profile-header\">\n");
    if let Some(av) = avatar_rel {
        let _ = writeln!(
            html,
            "  <img class=\"avatar\" src=\"{}{}\" alt=\"{}\" />",
            prefix,
            escape_html(av),
            escape_html(display_name)
        );
    }
    html.push_str("  <div class=\"profile-meta\">\n");
    let _ = writeln!(html, "    <h1>{}</h1>", escape_html(display_name));
    if !bio.trim().is_empty() {
        let _ = writeln!(html, "    <p class=\"bio\">{}</p>", escape_html(bio));
    }
    if let Some(tg_raw) = &profile.telegram_username
        && let Some(tg) = normalize_telegram_username(tg_raw)
    {
        let _ = writeln!(
            html,
            "    <a class=\"telegram-btn\" href=\"https://t.me/{}\" rel=\"noopener noreferrer\">Telegram Channel</a>",
            escape_html(&tg)
        );
    }
    html.push_str("  </div>\n</header>\n");
}

fn push_footer(html: &mut String) {
    html.push_str(
        "<footer class=\"site-footer\"><p>Personal playtime record exported from Playfolio. All data belongs to the page owner.</p></footer>\n",
    );
}

fn format_playtime(total_s: i64) -> String {
    let s = total_s.max(0);
    let hours = s / 3600;
    let mins = (s % 3600) / 60;
    let secs = s % 60;
    if hours > 0 {
        format!("{hours}h {mins}m")
    } else if mins > 0 {
        format!("{mins}m {secs}s")
    } else {
        format!("{secs}s")
    }
}

fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

const STATIC_STYLE_CSS: &str = r#":root {
  --bg: #1e1e2e;
  --surface: #2a2b3d;
  --text: #cdd6f4;
  --muted: #a6adc8;
  --accent: #89b4fa;
  --border: #313244;
}
* { box-sizing: border-box; }
body {
  margin: 0;
  font-family: system-ui, -apple-system, Segoe UI, Roboto, sans-serif;
  background: var(--bg);
  color: var(--text);
  line-height: 1.5;
}
.container {
  max-width: 1080px;
  margin: 0 auto;
  padding: 24px 16px;
}
.profile-header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 16px;
  padding-bottom: 20px;
  border-bottom: 1px solid var(--border);
  margin-bottom: 24px;
}
.avatar {
  width: 72px;
  height: 72px;
  border-radius: 50%;
  object-fit: cover;
}
.profile-meta h1 { margin: 0 0 4px 0; font-size: 1.5rem; }
.bio { margin: 0 0 10px 0; color: var(--muted); }
.telegram-btn {
  display: inline-block;
  padding: 6px 14px;
  border-radius: 6px;
  background: var(--accent);
  color: #11111b;
  font-weight: 600;
  text-decoration: none;
}
.grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(190px, 1fr));
  gap: 16px;
}
.card {
  display: flex;
  flex-direction: column;
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: 10px;
  overflow: hidden;
  text-decoration: none;
  color: inherit;
}
.cover {
  width: 100%;
  aspect-ratio: 2 / 3;
  object-fit: cover;
  background: #181825;
}
.cover.placeholder {
  display: flex;
  align-items: center;
  justify-content: center;
  color: var(--muted);
  font-size: 0.9rem;
}
.card-body { padding: 12px; }
.card-body h2 { margin: 0 0 6px 0; font-size: 1rem; }
.meta { margin: 2px 0; color: var(--muted); font-size: 0.875rem; }
.back-link { color: var(--accent); text-decoration: none; }
.detail-card {
  display: flex;
  flex-wrap: wrap;
  gap: 24px;
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: 12px;
  padding: 20px;
}
.detail-cover { width: 220px; border-radius: 8px; object-fit: cover; }
.detail-info { flex: 1; min-width: 240px; }
.comment {
  margin: 16px 0 0 0;
  padding: 12px 16px;
  border-left: 3px solid var(--accent);
  background: rgba(0, 0, 0, 0.15);
}
.site-footer {
  margin-top: 32px;
  padding-top: 16px;
  border-top: 1px solid var(--border);
  color: var(--muted);
  font-size: 0.85rem;
}
@media (max-width: 600px) {
  .detail-cover { width: 100%; max-width: 280px; }
}
"#;
