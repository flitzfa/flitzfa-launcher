use crate::github::{build_http_client, fetch_latest_release, is_newer_version};
use crate::installer::download_file_with_progress;
use crate::models::LauncherUpdateInfo;
use crate::storage::{load_etag_cache, save_etag_cache};
use std::env;
use std::fs;
use std::process::Command;
use tauri::AppHandle;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const LAUNCHER_VERSION: &str = env!("CARGO_PKG_VERSION");

pub async fn check_launcher_update(launcher_repo: &str) -> LauncherUpdateInfo {
    let current = format!("v{LAUNCHER_VERSION}");
    let Ok(client) = build_http_client() else {
        return LauncherUpdateInfo {
            current_version: current,
            latest_version: None,
            update_available: false,
            download_url: None,
            release_notes: String::new(),
            html_url: None,
        };
    };

    let mut cache = load_etag_cache();
    let res = fetch_latest_release(&client, launcher_repo, ".exe", &mut cache).await;
    save_etag_cache(&cache);

    match res {
        Ok(rel) => {
            let newer = is_newer_version(&current, &rel.tag_name);
            LauncherUpdateInfo {
                current_version: current,
                latest_version: Some(rel.tag_name),
                update_available: newer,
                download_url: Some(rel.asset_url),
                release_notes: rel.notes,
                html_url: Some(rel.html_url),
            }
        }
        Err(_) => LauncherUpdateInfo {
            current_version: current,
            latest_version: None,
            update_available: false,
            download_url: None,
            release_notes: String::new(),
            html_url: None,
        },
    }
}

pub async fn apply_launcher_update(app: &AppHandle, download_url: &str) -> Result<(), String> {
    let current_exe =
        env::current_exe().map_err(|e| format!("No se pudo ubicar el ejecutable actual: {e}"))?;
    let temp_dir = env::temp_dir();
    let new_exe = temp_dir.join("flitzfa-launcher-update.exe");
    let updater_script = temp_dir.join("flitzfa-launcher-updater.ps1");

    download_file_with_progress(app, "__launcher__", download_url, &new_exe, 0).await?;

    let pid = std::process::id();
    let cur_str = current_exe.to_string_lossy().replace('\'', "''");
    let new_str = new_exe.to_string_lossy().replace('\'', "''");

    let script = format!(
        "Wait-Process -Id {pid} -ErrorAction SilentlyContinue; \
         Start-Sleep -Milliseconds 400; \
         Copy-Item -Path '{new_str}' -Destination '{cur_str}' -Force; \
         Remove-Item -Path '{new_str}' -Force -ErrorAction SilentlyContinue; \
         Start-Process -FilePath '{cur_str}'"
    );

    fs::write(&updater_script, script)
        .map_err(|e| format!("Error creando script de actualización: {e}"))?;

    let mut cmd = Command::new("powershell");
    cmd.args([
        "-NoProfile",
        "-ExecutionPolicy",
        "Bypass",
        "-WindowStyle",
        "Hidden",
        "-File",
        &updater_script.to_string_lossy(),
    ]);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    cmd.spawn()
        .map_err(|e| format!("Error lanzando actualizador: {e}"))?;

    app.exit(0);
    Ok(())
}
