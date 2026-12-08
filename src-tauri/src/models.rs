use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Catalog {
    pub schema_version: u32,
    pub launcher_repo: String,
    pub apps: Vec<AppEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppEntry {
    pub id: String,
    pub name: String,
    pub tagline: String,
    pub description: String,
    pub platform: String, // "windows" | "android"
    pub repo: String,
    pub asset_pattern: String,
    pub install_type: String, // "portable_exe" | "zip" | "apk"
    #[serde(default)]
    pub executable: String,
    pub accent: String,
    pub code: String,
    #[serde(default = "default_waveform")]
    pub waveform: String,
}

fn default_waveform() -> String {
    "harmonic".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseInfo {
    pub tag_name: String,
    pub title: String,
    pub notes: String,
    pub published_at: String,
    pub html_url: String,
    pub asset_name: String,
    pub asset_url: String,
    pub asset_size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledRecord {
    pub version: String,
    pub install_dir: String,
    pub executable_path: String,
    pub installed_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LauncherState {
    pub installed: HashMap<String, InstalledRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedRelease {
    pub etag: Option<String>,
    pub release: ReleaseInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EtagCache {
    pub repos: HashMap<String, CachedRelease>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppFullStatus {
    pub app: AppEntry,
    pub release: Option<ReleaseInfo>,
    pub release_error: Option<String>,
    pub installed: Option<InstalledRecord>,
    pub update_available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogSnapshot {
    pub launcher_version: String,
    pub launcher_repo: String,
    pub catalog_source: String, // "remote" | "bundled"
    pub install_root: String,
    pub apps: Vec<AppFullStatus>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProgressEvent {
    pub app_id: String,
    pub phase: String, // "downloading" | "extracting" | "installing_adb" | "done" | "error"
    pub downloaded: u64,
    pub total: u64,
    pub percent: f64,
    pub speed_bps: f64,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdbDevice {
    pub serial: String,
    pub state: String,
    pub model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdbStatus {
    pub available: bool,
    pub adb_path: Option<String>,
    pub devices: Vec<AdbDevice>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LauncherUpdateInfo {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub download_url: Option<String>,
    pub release_notes: String,
    pub html_url: Option<String>,
}
