use crate::models::{CachedRelease, Catalog, EtagCache, ReleaseInfo};
use reqwest::header::{ETAG, IF_NONE_MATCH, USER_AGENT};
use semver::Version;
use serde::Deserialize;
use std::time::Duration;

const REMOTE_CATALOG_URL: &str =
    "https://raw.githubusercontent.com/flitzfa/flitzfa-launcher/main/catalog.json";

const BUNDLED_CATALOG_JSON: &str = include_str!("../../catalog.json");

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    published_at: Option<String>,
    html_url: String,
    assets: Vec<GhAsset>,
}

pub fn build_http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent("flitzfa-launcher/0.1.0")
        .build()
        .map_err(|e| format!("Error creando cliente HTTP: {e}"))
}

pub fn build_download_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .user_agent("flitzfa-launcher/0.1.0")
        .build()
        .map_err(|e| format!("Error creando cliente de descarga: {e}"))
}

pub async fn fetch_catalog(client: &reqwest::Client) -> (Catalog, String) {
    if let Ok(resp) = client.get(REMOTE_CATALOG_URL).send().await {
        if resp.status().is_success() {
            if let Ok(catalog) = resp.json::<Catalog>().await {
                return (catalog, "remote".to_string());
            }
        }
    }
    let bundled: Catalog =
        serde_json::from_str(BUNDLED_CATALOG_JSON).expect("bundled catalog.json must be valid");
    (bundled, "bundled".to_string())
}

pub async fn fetch_latest_release(
    client: &reqwest::Client,
    repo: &str,
    asset_pattern: &str,
    cache: &mut EtagCache,
) -> Result<ReleaseInfo, String> {
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let mut req = client
        .get(&url)
        .header(USER_AGENT, "flitzfa-launcher/0.1.1")
        .header("Accept", "application/vnd.github+json");

    if let Some(entry) = cache.repos.get(repo) {
        if let Some(etag) = &entry.etag {
            req = req.header(IF_NONE_MATCH, etag);
        }
    }

    if let Ok(resp) = req.send().await {
        if resp.status().as_u16() == 304 {
            if let Some(entry) = cache.repos.get(repo) {
                return Ok(entry.release.clone());
            }
        }

        if resp.status().is_success() {
            let etag = resp
                .headers()
                .get(ETAG)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());

            if let Ok(gh) = resp.json::<GhRelease>().await {
                let pattern_lower = asset_pattern.to_lowercase();
                if let Some(asset) = gh
                    .assets
                    .iter()
                    .find(|a| a.name.to_lowercase().contains(&pattern_lower))
                    .or_else(|| gh.assets.first())
                {
                    let info = ReleaseInfo {
                        tag_name: gh.tag_name.clone(),
                        title: gh.name.unwrap_or_else(|| gh.tag_name.clone()),
                        notes: gh.body.unwrap_or_default(),
                        published_at: gh.published_at.unwrap_or_default(),
                        html_url: gh.html_url,
                        asset_name: asset.name.clone(),
                        asset_url: asset.browser_download_url.clone(),
                        asset_size: asset.size,
                    };

                    cache.repos.insert(
                        repo.to_string(),
                        CachedRelease {
                            etag,
                            release: info.clone(),
                        },
                    );
                    return Ok(info);
                }
            }
        }
    }

    // Fallback: GitHub Web (zero API rate limit!)
    match fetch_latest_release_via_web(client, repo, asset_pattern).await {
        Ok(info) => {
            cache.repos.insert(
                repo.to_string(),
                CachedRelease {
                    etag: None,
                    release: info.clone(),
                },
            );
            Ok(info)
        }
        Err(web_err) => {
            if let Some(entry) = cache.repos.get(repo) {
                return Ok(entry.release.clone());
            }
            Err(web_err)
        }
    }
}

async fn fetch_latest_release_via_web(
    client: &reqwest::Client,
    repo: &str,
    asset_pattern: &str,
) -> Result<ReleaseInfo, String> {
    let no_redirect = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .user_agent("flitzfa-launcher/0.1.1")
        .build()
        .map_err(|e| format!("Error creando cliente web: {e}"))?;

    let latest_url = format!("https://github.com/{repo}/releases/latest");
    let resp = no_redirect
        .get(&latest_url)
        .send()
        .await
        .map_err(|e| format!("Sin conexión a GitHub ({repo}): {e}"))?;

    let location = resp
        .headers()
        .get("location")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| format!("No se encontró release publicada en {repo}"))?;

    let tag = location
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty() && *s != "releases")
        .ok_or_else(|| format!("Tag inválido en redirect de {repo}"))?
        .to_string();

    let expanded_url = format!("https://github.com/{repo}/releases/expanded_assets/{tag}");
    let html = client
        .get(&expanded_url)
        .send()
        .await
        .map_err(|e| format!("Error leyendo assets de {repo}: {e}"))?
        .text()
        .await
        .map_err(|e| format!("Error decodificando assets de {repo}: {e}"))?;

    let prefix = format!("href=\"/{repo}/releases/download/");
    let mut assets: Vec<(String, String)> = Vec::new();
    let mut rest = html.as_str();
    while let Some(idx) = rest.find(&prefix) {
        let after = &rest[idx + 6..]; // skip `href="`
        if let Some(end) = after.find('"') {
            let rel_url = &after[..end];
            if let Some(fname) = rel_url.rsplit('/').next() {
                let full_url = format!("https://github.com{rel_url}");
                assets.push((fname.to_string(), full_url));
            }
            rest = &after[end..];
        } else {
            break;
        }
    }

    let pattern_lower = asset_pattern.to_lowercase();
    let (asset_name, asset_url) = assets
        .iter()
        .find(|(name, _)| name.to_lowercase().contains(&pattern_lower))
        .or_else(|| assets.first())
        .cloned()
        .ok_or_else(|| format!("La release {tag} de {repo} no tiene archivos adjuntos"))?;

    // Resolve exact asset size via HEAD (follows CDN redirect, zero API quota)
    let asset_size = match client.head(&asset_url).send().await {
        Ok(h) => h.content_length().unwrap_or(0),
        Err(_) => 0,
    };

    Ok(ReleaseInfo {
        tag_name: tag.clone(),
        title: format!("{repo} {tag}"),
        notes: format!("Release {tag} disponible para descargar desde GitHub."),
        published_at: String::new(),
        html_url: format!("https://github.com/{repo}/releases/tag/{tag}"),
        asset_name,
        asset_url,
        asset_size,
    })
}

fn parse_loose_semver(tag: &str) -> Option<Version> {
    let cleaned = tag.trim().trim_start_matches(['v', 'V']);
    if let Ok(v) = Version::parse(cleaned) {
        return Some(v);
    }
    let parts: Vec<&str> = cleaned.split('.').collect();
    match parts.len() {
        1 => Version::parse(&format!("{}.0.0", parts[0])).ok(),
        2 => Version::parse(&format!("{}.{}.0", parts[0], parts[1])).ok(),
        _ => None,
    }
}

pub fn is_newer_version(installed_tag: &str, latest_tag: &str) -> bool {
    if installed_tag.trim() == latest_tag.trim() {
        return false;
    }
    match (
        parse_loose_semver(installed_tag),
        parse_loose_semver(latest_tag),
    ) {
        (Some(inst), Some(lat)) => lat > inst,
        _ => installed_tag.trim() != latest_tag.trim(),
    }
}
