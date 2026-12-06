//! Cloudflare Pages direct-upload publisher (SRS §4.7 `FR-W02..FR-W07`, §9.2).

use std::collections::BTreeMap;
use std::path::Path;

use reqwest::blocking::{Client, multipart};
use serde::Deserialize;

use crate::error::{CoreError, Result};
use crate::secrets::{SecretKey, SecretStore};

const CF_API_BASE: &str = "https://api.cloudflare.com/client/v4";

/// Plain-language error surfaced whenever the chosen `*.pages.dev` slug is unavailable (`FR-W03`).
pub const SLUG_TAKEN_MESSAGE: &str = "That address is taken — try another one.";

/// Cloudflare account returned by `GET /client/v4/accounts` (`FR-W02`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CloudflareAccount {
    pub id: String,
    pub name: String,
}

/// Non-intrusive publish status surfaced on the Publish screen (`FR-W07`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PublishStatus {
    #[default]
    Idle,
    Published {
        url: String,
    },
    BackgroundFailed {
        message: String,
    },
}

/// Successful publish output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishResult {
    pub url: String,
    pub files_uploaded: usize,
}

#[derive(Deserialize)]
struct CfEnvelope<T> {
    success: bool,
    result: Option<T>,
    #[serde(default)]
    errors: Vec<CfErrorItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CfErrorItem {
    pub code: Option<i64>,
    pub message: String,
}

#[derive(Deserialize)]
struct CfDeployment {
    url: Option<String>,
}

/// Queries `GET /client/v4/accounts` using the stored Cloudflare API token (`FR-W02`).
pub fn list_cloudflare_accounts(secrets: &dyn SecretStore) -> Result<Vec<CloudflareAccount>> {
    let token = secrets
        .get(SecretKey::CloudflareApiToken)?
        .ok_or_else(|| {
            CoreError::Validation(
                "Cloudflare API token is not configured in Windows Credential Manager".to_owned(),
            )
        })?;

    let client = build_client()?;
    let resp = client
        .get(format!("{CF_API_BASE}/accounts"))
        .bearer_auth(token.expose())
        .send()
        .map_err(|e| CoreError::Network(e.to_string()))?;

    let env: CfEnvelope<Vec<CloudflareAccount>> = resp
        .json()
        .map_err(|e| CoreError::Network(e.to_string()))?;

    if !env.success {
        return Err(CoreError::Network(format_cf_errors(&env.errors)));
    }
    Ok(env.result.unwrap_or_default())
}

/// Direct-uploads the deterministic export directory to the user's Cloudflare Pages project (`FR-W02`).
///
/// Creates the project on first publish if it does not yet exist, and translates slug collisions
/// into [`SLUG_TAKEN_MESSAGE`] (`FR-W03`).
pub fn publish_to_cloudflare_pages(
    secrets: &dyn SecretStore,
    account_id: &str,
    project_slug: &str,
    export_dir: &Path,
) -> Result<PublishResult> {
    let slug = project_slug.trim().to_ascii_lowercase();
    if slug.is_empty() {
        return Err(CoreError::Validation("page slug cannot be empty".to_owned()));
    }
    if !export_dir.is_dir() {
        return Err(CoreError::NotFound(format!(
            "export directory not found: {}",
            export_dir.display()
        )));
    }

    let token = secrets
        .get(SecretKey::CloudflareApiToken)?
        .ok_or_else(|| {
            CoreError::Validation(
                "Cloudflare API token is not configured in Windows Credential Manager".to_owned(),
            )
        })?;

    let client = build_client()?;
    ensure_pages_project(&client, token.expose(), account_id, &slug)?;

    let files = collect_export_files(export_dir)?;
    let mut manifest: BTreeMap<String, String> = BTreeMap::new();
    let mut form = multipart::Form::new();

    for (rel_web_path, bytes) in &files {
        let hash = blake3::hash(bytes);
        let hex_key = hash.to_hex()[..32].to_owned();
        manifest.insert(format!("/{rel_web_path}"), hex_key.clone());
        let part = multipart::Part::bytes(bytes.clone()).file_name(rel_web_path.clone());
        form = form.part(hex_key, part);
    }

    let manifest_json = serde_json::to_string(&manifest)?;
    form = form.text("manifest", manifest_json);

    let deploy_url = format!("{CF_API_BASE}/accounts/{account_id}/pages/projects/{slug}/deployments");
    let resp = client
        .post(&deploy_url)
        .bearer_auth(token.expose())
        .multipart(form)
        .send()
        .map_err(|e| CoreError::Network(e.to_string()))?;

    let env: CfEnvelope<CfDeployment> = resp
        .json()
        .map_err(|e| CoreError::Network(e.to_string()))?;

    if !env.success {
        return Err(CoreError::Network(map_cf_error_message(&env.errors)));
    }

    let published_url = env
        .result
        .and_then(|d| d.url)
        .unwrap_or_else(|| format!("https://{slug}.pages.dev"));

    Ok(PublishResult {
        url: published_url,
        files_uploaded: files.len(),
    })
}

fn ensure_pages_project(
    client: &Client,
    token: &str,
    account_id: &str,
    slug: &str,
) -> Result<()> {
    let get_url = format!("{CF_API_BASE}/accounts/{account_id}/pages/projects/{slug}");
    let get_resp = client
        .get(&get_url)
        .bearer_auth(token)
        .send()
        .map_err(|e| CoreError::Network(e.to_string()))?;

    if get_resp.status().is_success() {
        return Ok(());
    }

    let create_url = format!("{CF_API_BASE}/accounts/{account_id}/pages/projects");
    let body = serde_json::json!({
        "name": slug,
        "production_branch": "main"
    });
    let create_resp = client
        .post(&create_url)
        .bearer_auth(token)
        .json(&body)
        .send()
        .map_err(|e| CoreError::Network(e.to_string()))?;

    let env: CfEnvelope<serde_json::Value> = create_resp
        .json()
        .map_err(|e| CoreError::Network(e.to_string()))?;

    if !env.success {
        return Err(CoreError::Network(map_cf_error_message(&env.errors)));
    }
    Ok(())
}

/// Maps Cloudflare Pages API errors to plain-language messages (`FR-W03`, `NF-U03`).
#[must_use]
pub fn map_cf_error_message(errors: &[CfErrorItem]) -> String {
    let joined = format_cf_errors(errors);
    let lower = joined.to_ascii_lowercase();
    if lower.contains("already exists")
        || lower.contains("subdomain")
        || lower.contains("taken")
        || errors.iter().any(|e| matches!(e.code, Some(8000002 | 8000006)))
    {
        return SLUG_TAKEN_MESSAGE.to_owned();
    }
    joined
}

fn format_cf_errors(errors: &[CfErrorItem]) -> String {
    if errors.is_empty() {
        return "Cloudflare Pages request failed".to_owned();
    }
    errors
        .iter()
        .map(|e| e.message.as_str())
        .collect::<Vec<_>>()
        .join("; ")
}

fn build_client() -> Result<Client> {
    Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .user_agent("Playfolio/1.0")
        .build()
        .map_err(|e| CoreError::Network(e.to_string()))
}

fn collect_export_files(export_dir: &Path) -> Result<Vec<(String, Vec<u8>)>> {
    let mut out = Vec::new();
    walk_dir(export_dir, export_dir, &mut out)?;
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

fn walk_dir(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            walk_dir(root, &path, out)?;
        } else if path.is_file() {
            let rel = path
                .strip_prefix(root)
                .map_err(|e| CoreError::Io(std::io::Error::other(e)))?
                .to_string_lossy()
                .replace('\\', "/");
            out.push((rel, std::fs::read(&path)?));
        }
    }
    Ok(())
}
