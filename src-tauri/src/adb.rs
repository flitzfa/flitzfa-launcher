use crate::installer::download_android_apk;
use crate::models::{AdbDevice, AdbStatus, AppEntry, ProgressEvent, ReleaseInfo};
use std::env;
use std::path::PathBuf;
use std::process::Command;
use tauri::{AppHandle, Emitter};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn find_adb() -> Option<PathBuf> {
    // 1. Try PATH
    let mut probe = Command::new("adb");
    probe.arg("version");
    #[cfg(target_os = "windows")]
    probe.creation_flags(CREATE_NO_WINDOW);
    if probe.output().map(|o| o.status.success()).unwrap_or(false) {
        return Some(PathBuf::from("adb"));
    }

    // 2. Common Windows Android SDK locations
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(local) = env::var("LOCALAPPDATA") {
        candidates.push(PathBuf::from(&local).join("Android\\Sdk\\platform-tools\\adb.exe"));
    }
    if let Ok(sdk) = env::var("ANDROID_HOME") {
        candidates.push(PathBuf::from(&sdk).join("platform-tools\\adb.exe"));
    }
    if let Ok(sdk) = env::var("ANDROID_SDK_ROOT") {
        candidates.push(PathBuf::from(&sdk).join("platform-tools\\adb.exe"));
    }
    if let Ok(profile) = env::var("USERPROFILE") {
        candidates.push(PathBuf::from(&profile).join("scoop\\shims\\adb.exe"));
        candidates.push(PathBuf::from(&profile).join("platform-tools\\adb.exe"));
    }
    candidates.push(PathBuf::from("C:\\platform-tools\\adb.exe"));

    candidates.into_iter().find(|p| p.exists())
}

pub fn get_adb_status() -> AdbStatus {
    let Some(adb) = find_adb() else {
        return AdbStatus {
            available: false,
            adb_path: None,
            devices: vec![],
        };
    };

    let mut cmd = Command::new(&adb);
    cmd.args(["devices", "-l"]);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let devices = match cmd.output() {
        Ok(out) if out.status.success() => {
            let text = String::from_utf8_lossy(&out.stdout);
            text.lines()
                .skip(1)
                .filter_map(|line| {
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        return None;
                    }
                    let mut parts = trimmed.split_whitespace();
                    let serial = parts.next()?.to_string();
                    let state = parts.next()?.to_string();
                    let mut model = serial.clone();
                    for token in parts {
                        if let Some(m) = token.strip_prefix("model:") {
                            model = m.replace('_', " ");
                        }
                    }
                    Some(AdbDevice {
                        serial,
                        state,
                        model,
                    })
                })
                .collect()
        }
        _ => vec![],
    };

    AdbStatus {
        available: true,
        adb_path: Some(adb.to_string_lossy().to_string()),
        devices,
    }
}

pub async fn install_apk_via_adb(
    app: &AppHandle,
    entry: &AppEntry,
    release: &ReleaseInfo,
    serial: Option<String>,
) -> Result<String, String> {
    let adb = find_adb().ok_or_else(|| {
        "ADB no encontrado. Instalá Android Platform Tools o agregá adb.exe al PATH.".to_string()
    })?;

    let apk_path = download_android_apk(app, entry, release).await?;

    let _ = app.emit(
        "download-progress",
        ProgressEvent {
            app_id: entry.id.clone(),
            phase: "installing_adb".to_string(),
            downloaded: release.asset_size,
            total: release.asset_size,
            percent: 95.0,
            speed_bps: 0.0,
            message: "Instalando APK en el celular vía ADB...".to_string(),
        },
    );

    let apk_clone = apk_path.clone();
    let res = tokio::task::spawn_blocking(move || {
        let mut cmd = Command::new(&adb);
        if let Some(s) = serial {
            if !s.is_empty() {
                cmd.args(["-s", &s]);
            }
        }
        cmd.args(["install", "-r", &apk_clone]);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let out = cmd.output().map_err(|e| format!("Error ejecutando adb: {e}"))?;
        let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if out.status.success() && stdout.contains("Success") {
            Ok("APK instalado correctamente en el dispositivo".to_string())
        } else {
            Err(format!(
                "ADB falló: {} {}",
                stdout, stderr
            ))
        }
    })
    .await
    .map_err(|e| format!("Error en tarea ADB: {e}"))?;

    match &res {
        Ok(msg) => {
            let _ = app.emit(
                "download-progress",
                ProgressEvent {
                    app_id: entry.id.clone(),
                    phase: "done".to_string(),
                    downloaded: release.asset_size,
                    total: release.asset_size,
                    percent: 100.0,
                    speed_bps: 0.0,
                    message: msg.clone(),
                },
            );
        }
        Err(err) => {
            let _ = app.emit(
                "download-progress",
                ProgressEvent {
                    app_id: entry.id.clone(),
                    phase: "error".to_string(),
                    downloaded: 0,
                    total: 0,
                    percent: 0.0,
                    speed_bps: 0.0,
                    message: err.clone(),
                },
            );
        }
    }

    res
}
