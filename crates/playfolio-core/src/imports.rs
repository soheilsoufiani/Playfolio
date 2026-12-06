//! Progress importers: manual hours/minutes, CSV, JSON, Steam VDF/JSON, and Playnite (`FR-I01..FR-I05`).

use std::collections::HashMap;

use serde::Deserialize;

use crate::error::{CoreError, Result};
use crate::models::{Game, ImportSource};
use crate::process::normalize_exe_path;
use crate::store::NewImportedSession;

/// Per-row error reported when importing CSV, JSON, or Steam files (`FR-I02`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportRowError {
    pub row_number: usize,
    pub identifier: String,
    pub reason: String,
}

/// Summary of a parsed progress import batch.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParsedImportBatch {
    pub valid_sessions: Vec<NewImportedSession>,
    pub row_errors: Vec<ImportRowError>,
}

/// Converts manual hours + minutes entry to integer seconds (`FR-I01`).
pub fn manual_hours_minutes_to_seconds(hours: u32, minutes: u32) -> Result<i64> {
    if minutes >= 60 {
        return Err(CoreError::Validation(
            "minutes must be between 0 and 59".to_owned(),
        ));
    }
    let total = i64::from(hours) * 3600 + i64::from(minutes) * 60;
    if total <= 0 {
        return Err(CoreError::Validation(
            "imported playtime must be greater than zero".to_owned(),
        ));
    }
    Ok(total)
}

/// Parses a CSV progress import (`identifier,duration_s` or `exe_path,display_name,duration_s`).
///
/// Invalid or unmatched rows are reported per-row and skipped without aborting (`FR-I02`).
pub fn parse_csv_import(
    csv_bytes: &[u8],
    games: &[Game],
    source: ImportSource,
) -> Result<ParsedImportBatch> {
    let lookup = GameLookup::from_games(games);
    let mut reader = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .flexible(true)
        .from_reader(csv_bytes);

    let headers = reader
        .headers()
        .map_err(|e| CoreError::Validation(format!("invalid CSV headers: {e}")))?
        .clone();

    let id_col = headers
        .iter()
        .position(|h| matches!(h.to_ascii_lowercase().as_str(), "identifier" | "exe_path" | "display_name" | "name"));
    let sec_col = headers
        .iter()
        .position(|h| matches!(h.to_ascii_lowercase().as_str(), "duration_s" | "seconds" | "playtime_s"));

    let (Some(id_idx), Some(sec_idx)) = (id_col, sec_col) else {
        return Err(CoreError::Validation(
            "CSV must include an identifier/exe_path/display_name column and a duration_s/seconds column".to_owned(),
        ));
    };

    let mut batch = ParsedImportBatch::default();
    for (idx, record) in reader.records().enumerate() {
        let row_num = idx + 2; // 1-based line number including header
        let Ok(rec) = record else {
            batch.row_errors.push(ImportRowError {
                row_number: row_num,
                identifier: String::new(),
                reason: "malformed CSV row".to_owned(),
            });
            continue;
        };

        let ident = rec.get(id_idx).unwrap_or("").trim();
        let raw_secs = rec.get(sec_idx).unwrap_or("").trim();

        if ident.is_empty() {
            batch.row_errors.push(ImportRowError {
                row_number: row_num,
                identifier: String::new(),
                reason: "empty game identifier".to_owned(),
            });
            continue;
        }

        let Ok(duration_s) = raw_secs.parse::<i64>() else {
            batch.row_errors.push(ImportRowError {
                row_number: row_num,
                identifier: ident.to_owned(),
                reason: format!("invalid seconds value: '{raw_secs}'"),
            });
            continue;
        };
        if duration_s <= 0 {
            batch.row_errors.push(ImportRowError {
                row_number: row_num,
                identifier: ident.to_owned(),
                reason: "duration_s must be positive".to_owned(),
            });
            continue;
        }

        let Some(game_id) = lookup.find(ident) else {
            batch.row_errors.push(ImportRowError {
                row_number: row_num,
                identifier: ident.to_owned(),
                reason: "no registered game matches this exe path or display name".to_owned(),
            });
            continue;
        };

        batch.valid_sessions.push(NewImportedSession {
            game_id: game_id.to_owned(),
            duration_s,
            import_source: source,
        });
    }

    Ok(batch)
}

#[derive(Deserialize)]
struct JsonImportRow {
    identifier: Option<String>,
    exe_path: Option<String>,
    display_name: Option<String>,
    name: Option<String>,
    duration_s: Option<i64>,
    seconds: Option<i64>,
    #[serde(alias = "Playtime")]
    playtime_s: Option<i64>,
}

/// Parses a JSON array progress import (`FR-I02`, `FR-I04` Playnite mapping).
pub fn parse_json_import(
    json_bytes: &[u8],
    games: &[Game],
    source: ImportSource,
) -> Result<ParsedImportBatch> {
    let rows: Vec<serde_json::Value> = serde_json::from_slice(json_bytes)?;
    let lookup = GameLookup::from_games(games);
    let mut batch = ParsedImportBatch::default();

    for (idx, val) in rows.into_iter().enumerate() {
        let row_num = idx + 1;
        let Ok(row) = serde_json::from_value::<JsonImportRow>(val) else {
            batch.row_errors.push(ImportRowError {
                row_number: row_num,
                identifier: String::new(),
                reason: "invalid JSON row object".to_owned(),
            });
            continue;
        };

        let ident = row
            .identifier
            .or(row.exe_path)
            .or(row.display_name)
            .or(row.name)
            .unwrap_or_default();
        let ident = ident.trim();

        if ident.is_empty() {
            batch.row_errors.push(ImportRowError {
                row_number: row_num,
                identifier: String::new(),
                reason: "missing game identifier".to_owned(),
            });
            continue;
        }

        let duration_s = row.duration_s.or(row.seconds).or(row.playtime_s);
        let Some(secs) = duration_s else {
            batch.row_errors.push(ImportRowError {
                row_number: row_num,
                identifier: ident.to_owned(),
                reason: "missing duration_s".to_owned(),
            });
            continue;
        };
        if secs <= 0 {
            batch.row_errors.push(ImportRowError {
                row_number: row_num,
                identifier: ident.to_owned(),
                reason: "duration_s must be positive".to_owned(),
            });
            continue;
        }

        let Some(game_id) = lookup.find(ident) else {
            batch.row_errors.push(ImportRowError {
                row_number: row_num,
                identifier: ident.to_owned(),
                reason: "no registered game matches this exe path or display name".to_owned(),
            });
            continue;
        };

        batch.valid_sessions.push(NewImportedSession {
            game_id: game_id.to_owned(),
            duration_s: secs,
            import_source: source,
        });
    }

    Ok(batch)
}

#[derive(Deserialize)]
struct SteamResponseWrapper {
    response: Option<SteamGamesList>,
    games: Option<Vec<SteamJsonGame>>,
}

#[derive(Deserialize)]
struct SteamGamesList {
    games: Vec<SteamJsonGame>,
}

#[derive(Deserialize)]
struct SteamJsonGame {
    appid: i64,
    playtime_forever: i64,
}

/// Parses a Steam Web API / export JSON containing `playtime_forever` (in minutes, `FR-I03`).
pub fn parse_steam_json_import(json_bytes: &[u8], games: &[Game]) -> Result<ParsedImportBatch> {
    let wrapper: SteamResponseWrapper = serde_json::from_slice(json_bytes)?;
    let steam_games = wrapper
        .response
        .map(|r| r.games)
        .or(wrapper.games)
        .ok_or_else(|| {
            CoreError::Validation("Steam JSON must contain 'response.games' or 'games'".to_owned())
        })?;

    let by_appid: HashMap<i64, &str> = games
        .iter()
        .filter_map(|g| g.steam_app_id.map(|id| (id, g.id.as_str())))
        .collect();

    let mut batch = ParsedImportBatch::default();
    for (idx, item) in steam_games.into_iter().enumerate() {
        let row_num = idx + 1;
        if item.playtime_forever <= 0 {
            continue;
        }
        let Some(&game_id) = by_appid.get(&item.appid) else {
            batch.row_errors.push(ImportRowError {
                row_number: row_num,
                identifier: format!("steam_app_id={}", item.appid),
                reason: "no registered game has this Steam App ID".to_owned(),
            });
            continue;
        };
        batch.valid_sessions.push(NewImportedSession {
            game_id: game_id.to_owned(),
            duration_s: item.playtime_forever * 60,
            import_source: ImportSource::Steam,
        });
    }
    Ok(batch)
}

/// Parses a local Steam `localconfig.vdf` file and extracts `apps/<appid>/Playtime` (minutes, `FR-I03`).
pub fn parse_steam_localconfig_vdf(vdf_text: &str, games: &[Game]) -> Result<ParsedImportBatch> {
    let apps = extract_vdf_apps_playtime(vdf_text)?;
    let by_appid: HashMap<i64, &str> = games
        .iter()
        .filter_map(|g| g.steam_app_id.map(|id| (id, g.id.as_str())))
        .collect();

    let mut batch = ParsedImportBatch::default();
    for (idx, (appid, minutes)) in apps.into_iter().enumerate() {
        let row_num = idx + 1;
        if minutes <= 0 {
            continue;
        }
        let Some(&game_id) = by_appid.get(&appid) else {
            batch.row_errors.push(ImportRowError {
                row_number: row_num,
                identifier: format!("steam_app_id={appid}"),
                reason: "no registered game has this Steam App ID".to_owned(),
            });
            continue;
        };
        batch.valid_sessions.push(NewImportedSession {
            game_id: game_id.to_owned(),
            duration_s: minutes * 60,
            import_source: ImportSource::Steam,
        });
    }
    Ok(batch)
}

struct GameLookup<'a> {
    by_path: HashMap<String, &'a str>,
    by_name: HashMap<String, &'a str>,
}

impl<'a> GameLookup<'a> {
    fn from_games(games: &'a [Game]) -> Self {
        let mut by_path = HashMap::new();
        let mut by_name = HashMap::new();
        for game in games {
            for p in &game.exe_paths {
                by_path.insert(normalize_exe_path(p), game.id.as_str());
            }
            by_name.insert(game.display_name.trim().to_ascii_lowercase(), game.id.as_str());
        }
        Self { by_path, by_name }
    }

    fn find(&self, identifier: &str) -> Option<&'a str> {
        let norm_path = normalize_exe_path(identifier);
        if let Some(&gid) = self.by_path.get(&norm_path) {
            return Some(gid);
        }
        let norm_name = identifier.trim().to_ascii_lowercase();
        self.by_name.get(&norm_name).copied()
    }
}

fn extract_vdf_apps_playtime(vdf: &str) -> Result<Vec<(i64, i64)>> {
    let tokens = tokenize_vdf(vdf);
    let mut pos = 0;
    let mut results = Vec::new();
    parse_vdf_section(&tokens, &mut pos, &[], &mut results)?;
    Ok(results)
}

#[derive(Debug, PartialEq, Eq)]
enum VdfTok {
    Str(String),
    LBrace,
    RBrace,
}

fn tokenize_vdf(input: &str) -> Vec<VdfTok> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '{' {
            tokens.push(VdfTok::LBrace);
            i += 1;
        } else if c == '}' {
            tokens.push(VdfTok::RBrace);
            i += 1;
        } else if c == '"' {
            i += 1;
            let mut s = String::new();
            while i < chars.len() && chars[i] != '"' {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    i += 1;
                }
                s.push(chars[i]);
                i += 1;
            }
            if i < chars.len() && chars[i] == '"' {
                i += 1;
            }
            tokens.push(VdfTok::Str(s));
        } else {
            let mut s = String::new();
            while i < chars.len()
                && !chars[i].is_whitespace()
                && chars[i] != '{'
                && chars[i] != '}'
            {
                s.push(chars[i]);
                i += 1;
            }
            tokens.push(VdfTok::Str(s));
        }
    }
    tokens
}

fn parse_vdf_section(
    tokens: &[VdfTok],
    pos: &mut usize,
    path: &[String],
    out: &mut Vec<(i64, i64)>,
) -> Result<()> {
    while *pos < tokens.len() {
        match &tokens[*pos] {
            VdfTok::RBrace => {
                *pos += 1;
                return Ok(());
            }
            VdfTok::Str(key) => {
                *pos += 1;
                if *pos >= tokens.len() {
                    break;
                }
                match &tokens[*pos] {
                    VdfTok::LBrace => {
                        *pos += 1;
                        let mut next_path = path.to_vec();
                        next_path.push(key.clone());
                        parse_vdf_section(tokens, pos, &next_path, out)?;
                    }
                    VdfTok::Str(val) => {
                        *pos += 1;
                        if key.eq_ignore_ascii_case("Playtime")
                            && path.len() >= 2
                            && path[path.len() - 2].eq_ignore_ascii_case("apps")
                            && let (Ok(appid), Ok(minutes)) = (
                                path[path.len() - 1].parse::<i64>(),
                                val.parse::<i64>(),
                            )
                        {
                            out.push((appid, minutes));
                        }
                    }
                    VdfTok::RBrace => {}
                }
            }
            VdfTok::LBrace => {
                *pos += 1;
            }
        }
    }
    Ok(())
}
