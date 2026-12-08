use crate::models::{EtagCache, LauncherState};
use directories::BaseDirs;
use std::fs;
use std::path::{Path, PathBuf};

pub fn app_data_dir() -> PathBuf {
    if let Some(base) = BaseDirs::new() {
        let dir = base.data_local_dir().join("FlitzfaLauncher");
        let _ = fs::create_dir_all(&dir);
        return dir;
    }
    let fallback = PathBuf::from(".flitzfa-launcher");
    let _ = fs::create_dir_all(&fallback);
    fallback
}

pub fn apps_install_root() -> PathBuf {
    let dir = app_data_dir().join("apps");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn downloads_apk_dir() -> PathBuf {
    if let Some(base) = BaseDirs::new() {
        let dir = base.home_dir().join("Downloads").join("FlitzfaApps");
        let _ = fs::create_dir_all(&dir);
        return dir;
    }
    let dir = app_data_dir().join("apks");
    let _ = fs::create_dir_all(&dir);
    dir
}

fn state_path() -> PathBuf {
    app_data_dir().join("state.json")
}

fn cache_path() -> PathBuf {
    app_data_dir().join("etag_cache.json")
}

pub fn load_state() -> LauncherState {
    let path = state_path();
    let mut state: LauncherState = fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();

    // Prune entries whose executable no longer exists on disk
    state.installed.retain(|_, rec| Path::new(&rec.executable_path).exists());
    state
}

pub fn save_state(state: &LauncherState) -> Result<(), String> {
    let path = state_path();
    let json = serde_json::to_string_pretty(state).map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| e.to_string())
}

pub fn load_etag_cache() -> EtagCache {
    let path = cache_path();
    fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_etag_cache(cache: &EtagCache) {
    if let Ok(json) = serde_json::to_string_pretty(cache) {
        let _ = fs::write(cache_path(), json);
    }
}
