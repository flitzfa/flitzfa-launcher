use crate::github::build_download_client;
use crate::models::{AppEntry, InstalledRecord, ProgressEvent, ReleaseInfo};
use crate::storage::{apps_install_root, downloads_apk_dir, load_state, save_state};
use futures_util::StreamExt;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn emit_progress(
    app: &AppHandle,
    app_id: &str,
    phase: &str,
    downloaded: u64,
    total: u64,
    speed_bps: f64,
    message: &str,
) {
    let percent = if total > 0 {
        ((downloaded as f64 / total as f64) * 100.0).clamp(0.0, 100.0)
    } else if phase == "done" {
        100.0
    } else {
        0.0
    };
    let _ = app.emit(
        "download-progress",
        ProgressEvent {
            app_id: app_id.to_string(),
            phase: phase.to_string(),
            downloaded,
            total,
            percent,
            speed_bps,
            message: message.to_string(),
        },
    );
}

pub async fn download_file_with_progress(
    app: &AppHandle,
    app_id: &str,
    url: &str,
    dest: &Path,
    expected_size: u64,
) -> Result<u64, String> {
    let client = build_download_client()?;
    let resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("Error iniciando descarga: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Error HTTP {} al descargar", resp.status().as_u16()));
    }

    let total = resp.content_length().unwrap_or(expected_size);
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Error creando carpeta: {e}"))?;
    }

    let mut file = File::create(dest).map_err(|e| format!("Error creando archivo: {e}"))?;
    let mut stream = resp.bytes_stream();
    let mut downloaded: u64 = 0;
    let start = Instant::now();
    let mut last_emit = Instant::now();

    emit_progress(app, app_id, "downloading", 0, total, 0.0, "Descargando...");

    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| format!("Error leyendo descarga: {e}"))?;
        file.write_all(&bytes)
            .map_err(|e| format!("Error escribiendo archivo: {e}"))?;
        downloaded += bytes.len() as u64;

        if last_emit.elapsed().as_millis() >= 80 {
            let elapsed = start.elapsed().as_secs_f64().max(0.05);
            let speed = downloaded as f64 / elapsed;
            emit_progress(
                app,
                app_id,
                "downloading",
                downloaded,
                total,
                speed,
                "Descargando...",
            );
            last_emit = Instant::now();
        }
    }

    file.flush().map_err(|e| format!("Error cerrando archivo: {e}"))?;
    let elapsed = start.elapsed().as_secs_f64().max(0.05);
    emit_progress(
        app,
        app_id,
        "downloading",
        downloaded,
        total.max(downloaded),
        downloaded as f64 / elapsed,
        "Descarga completa",
    );

    Ok(downloaded)
}

fn extract_zip_safe(zip_path: &Path, dest_dir: &Path) -> Result<(), String> {
    let file = File::open(zip_path).map_err(|e| format!("Error abriendo zip: {e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("Archivo zip inválido: {e}"))?;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Error leyendo entrada zip: {e}"))?;
        let Some(rel_path) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let out_path = dest_dir.join(rel_path);
        if entry.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| format!("Error creando carpeta: {e}"))?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("Error creando carpeta: {e}"))?;
            }
            let mut outfile =
                File::create(&out_path).map_err(|e| format!("Error creando archivo: {e}"))?;
            io::copy(&mut entry, &mut outfile)
                .map_err(|e| format!("Error extrayendo archivo: {e}"))?;
        }
    }
    Ok(())
}

pub async fn install_or_update_windows_app(
    app: &AppHandle,
    entry: &AppEntry,
    release: &ReleaseInfo,
) -> Result<InstalledRecord, String> {
    let install_dir = apps_install_root().join(&entry.id);
    fs::create_dir_all(&install_dir).map_err(|e| format!("Error creando directorio: {e}"))?;

    let tmp_path = install_dir.join(format!("{}.download", release.asset_name));
    if let Err(e) = download_file_with_progress(
        app,
        &entry.id,
        &release.asset_url,
        &tmp_path,
        release.asset_size,
    )
    .await
    {
        let _ = fs::remove_file(&tmp_path);
        emit_progress(app, &entry.id, "error", 0, 0, 0.0, &e);
        return Err(e);
    }

    let final_exe: PathBuf = if entry.install_type == "zip" {
        emit_progress(
            app,
            &entry.id,
            "extracting",
            release.asset_size,
            release.asset_size,
            0.0,
            "Descomprimiendo archivos...",
        );
        let zip_clone = tmp_path.clone();
        let dir_clone = install_dir.clone();
        tokio::task::spawn_blocking(move || extract_zip_safe(&zip_clone, &dir_clone))
            .await
            .map_err(|e| format!("Error en tarea de extracción: {e}"))??;
        let _ = fs::remove_file(&tmp_path);
        install_dir.join(&entry.executable)
    } else {
        let exe_name = if entry.executable.is_empty() {
            release.asset_name.clone()
        } else {
            entry.executable.clone()
        };
        let target_exe = install_dir.join(exe_name);
        if target_exe.exists() {
            fs::remove_file(&target_exe).map_err(|e| {
                format!(
                    "No se pudo reemplazar el ejecutable (¿está {} abierto?): {e}",
                    entry.name
                )
            })?;
        }
        fs::rename(&tmp_path, &target_exe)
            .map_err(|e| format!("Error moviendo ejecutable: {e}"))?;
        target_exe
    };

    if !final_exe.exists() {
        let err = format!(
            "No se encontró el ejecutable esperado: {}",
            final_exe.display()
        );
        emit_progress(app, &entry.id, "error", 0, 0, 0.0, &err);
        return Err(err);
    }

    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_default();

    let record = InstalledRecord {
        version: release.tag_name.clone(),
        install_dir: install_dir.to_string_lossy().to_string(),
        executable_path: final_exe.to_string_lossy().to_string(),
        installed_at: ts,
    };

    let mut state = load_state();
    state.installed.insert(entry.id.clone(), record.clone());
    save_state(&state)?;

    emit_progress(
        app,
        &entry.id,
        "done",
        release.asset_size,
        release.asset_size,
        0.0,
        "Instalación completada",
    );

    Ok(record)
}

pub async fn download_android_apk(
    app: &AppHandle,
    entry: &AppEntry,
    release: &ReleaseInfo,
) -> Result<String, String> {
    let dir = downloads_apk_dir();
    let filename = if release.asset_name.to_lowercase().ends_with(".apk") {
        release.asset_name.clone()
    } else {
        format!("{}-{}.apk", entry.id, release.tag_name)
    };
    let dest = dir.join(&filename);

    download_file_with_progress(
        app,
        &entry.id,
        &release.asset_url,
        &dest,
        release.asset_size,
    )
    .await?;

    emit_progress(
        app,
        &entry.id,
        "done",
        release.asset_size,
        release.asset_size,
        0.0,
        &format!("APK guardado en {}", dest.display()),
    );

    Ok(dest.to_string_lossy().to_string())
}

pub fn launch_windows_app(app_id: &str) -> Result<(), String> {
    let state = load_state();
    let rec = state
        .installed
        .get(app_id)
        .ok_or_else(|| "La aplicación no está instalada".to_string())?;
    let exe_path = Path::new(&rec.executable_path);
    if !exe_path.exists() {
        return Err("El ejecutable ya no existe en disco".to_string());
    }
    let work_dir = exe_path.parent().unwrap_or_else(|| Path::new(&rec.install_dir));
    Command::new(exe_path)
        .current_dir(work_dir)
        .spawn()
        .map_err(|e| format!("Error iniciando aplicación: {e}"))?;
    Ok(())
}

pub fn uninstall_windows_app(app_id: &str) -> Result<(), String> {
    let mut state = load_state();
    if let Some(rec) = state.installed.remove(app_id) {
        let dir = Path::new(&rec.install_dir);
        if dir.exists() {
            fs::remove_dir_all(dir)
                .map_err(|e| format!("No se pudo eliminar carpeta (¿está la app abierta?): {e}"))?;
        }
        save_state(&state)?;
    }
    Ok(())
}

pub fn open_path_in_explorer(path: &str, select_file: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let mut cmd = Command::new("explorer.exe");
        if select_file {
            cmd.arg(format!("/select,{path}"));
        } else {
            cmd.arg(path);
        }
        cmd.spawn()
            .map_err(|e| format!("Error abriendo Explorador: {e}"))?;
        return Ok(());
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (path, select_file);
        Err("Solo soportado en Windows".to_string())
    }
}

pub fn create_desktop_shortcut(app_id: &str, app_name: &str) -> Result<String, String> {
    let state = load_state();
    let rec = state
        .installed
        .get(app_id)
        .ok_or_else(|| "Instalala primero para crear un acceso directo".to_string())?;

    let target = rec.executable_path.replace('\'', "''");
    let work_dir = Path::new(&rec.executable_path)
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| rec.install_dir.clone())
        .replace('\'', "''");
    let safe_name = app_name.replace('\'', "''");

    let script = format!(
        "$ws = New-Object -ComObject WScript.Shell; \
         $desktop = [Environment]::GetFolderPath('Desktop'); \
         $lnkPath = Join-Path $desktop '{safe_name}.lnk'; \
         $s = $ws.CreateShortcut($lnkPath); \
         $s.TargetPath = '{target}'; \
         $s.WorkingDirectory = '{work_dir}'; \
         $s.IconLocation = '{target},0'; \
         $s.Save(); \
         Write-Output $lnkPath"
    );

    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script]);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let out = cmd
        .output()
        .map_err(|e| format!("Error ejecutando PowerShell: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("Error creando acceso directo: {stderr}"));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}
