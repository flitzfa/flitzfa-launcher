mod adb;
mod github;
mod installer;
mod models;
mod self_update;
mod storage;

use crate::models::{
    AdbStatus, AppEntry, AppFullStatus, CatalogSnapshot, InstalledRecord, LauncherUpdateInfo,
    ReleaseInfo,
};
use tauri::AppHandle;

#[tauri::command]
async fn get_catalog_snapshot() -> Result<CatalogSnapshot, String> {
    let client = github::build_http_client()?;
    let (catalog, source) = github::fetch_catalog(&client).await;
    let state = storage::load_state();
    let mut etag_cache = storage::load_etag_cache();

    let mut apps = Vec::with_capacity(catalog.apps.len());
    for app in catalog.apps {
        let installed = state.installed.get(&app.id).cloned();
        let (release, release_error) =
            match github::fetch_latest_release(&client, &app.repo, &app.asset_pattern, &mut etag_cache)
                .await
            {
                Ok(rel) => (Some(rel), None),
                Err(err) => (None, Some(err)),
            };

        let update_available = match (&installed, &release) {
            (Some(inst), Some(rel)) => github::is_newer_version(&inst.version, &rel.tag_name),
            _ => false,
        };

        apps.push(AppFullStatus {
            app,
            release,
            release_error,
            installed,
            update_available,
        });
    }

    storage::save_etag_cache(&etag_cache);

    Ok(CatalogSnapshot {
        launcher_version: format!("v{}", self_update::LAUNCHER_VERSION),
        launcher_repo: catalog.launcher_repo,
        catalog_source: source,
        install_root: storage::apps_install_root().to_string_lossy().to_string(),
        apps,
    })
}

#[tauri::command]
async fn install_or_update_app(
    app: AppHandle,
    entry: AppEntry,
    release: ReleaseInfo,
) -> Result<InstalledRecord, String> {
    installer::install_or_update_windows_app(&app, &entry, &release).await
}

#[tauri::command]
async fn download_apk(
    app: AppHandle,
    entry: AppEntry,
    release: ReleaseInfo,
) -> Result<String, String> {
    installer::download_android_apk(&app, &entry, &release).await
}

#[tauri::command]
fn launch_app(app_id: String) -> Result<(), String> {
    installer::launch_windows_app(&app_id)
}

#[tauri::command]
fn uninstall_app(app_id: String) -> Result<(), String> {
    installer::uninstall_windows_app(&app_id)
}

#[tauri::command]
fn open_folder(path: String, select_file: bool) -> Result<(), String> {
    installer::open_path_in_explorer(&path, select_file)
}

#[tauri::command]
fn create_shortcut(app_id: String, app_name: String) -> Result<String, String> {
    installer::create_desktop_shortcut(&app_id, &app_name)
}

#[tauri::command]
fn open_external_url(url: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("cmd")
            .args(["/C", "start", "", &url])
            .creation_flags(0x0800_0000)
            .spawn()
            .map_err(|e| format!("Error abriendo enlace: {e}"))?;
        return Ok(());
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = url;
        Err("No soportado en esta plataforma".to_string())
    }
}

#[tauri::command]
fn get_adb_status() -> AdbStatus {
    adb::get_adb_status()
}

#[tauri::command]
async fn adb_install_apk(
    app: AppHandle,
    entry: AppEntry,
    release: ReleaseInfo,
    serial: Option<String>,
) -> Result<String, String> {
    adb::install_apk_via_adb(&app, &entry, &release, serial).await
}

#[tauri::command]
async fn check_launcher_update(launcher_repo: String) -> LauncherUpdateInfo {
    self_update::check_launcher_update(&launcher_repo).await
}

#[tauri::command]
async fn apply_launcher_update(app: AppHandle, download_url: String) -> Result<(), String> {
    self_update::apply_launcher_update(&app, &download_url).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            get_catalog_snapshot,
            install_or_update_app,
            download_apk,
            launch_app,
            uninstall_app,
            open_folder,
            create_shortcut,
            open_external_url,
            get_adb_status,
            adb_install_apk,
            check_launcher_update,
            apply_launcher_update,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Flitzfa Launcher");
}
