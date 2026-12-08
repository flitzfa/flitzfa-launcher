import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import QRCode from 'qrcode';
import { TelemetryVisualizer } from './visualizer.js';

const state = {
  snapshot: null,
  selectedId: null,
  filter: 'all',
  busyApps: new Set(),
  progressByApp: new Map(),
  adbStatus: null,
  launcherUpdate: null,
};

const els = {
  projectList: document.getElementById('project-list'),
  catalogSourceLabel: document.getElementById('catalog-source-label'),
  visCode: document.getElementById('vis-code'),
  appName: document.getElementById('app-name'),
  appTagline: document.getElementById('app-tagline'),
  appDescription: document.getElementById('app-description'),
  specPlatform: document.getElementById('spec-platform'),
  specInstalled: document.getElementById('spec-installed'),
  specLatest: document.getElementById('spec-latest'),
  specSize: document.getElementById('spec-size'),
  actionBar: document.getElementById('action-bar'),
  detailGrid: document.getElementById('detail-grid'),
  qrCard: document.getElementById('qr-card'),
  qrCanvas: document.getElementById('qr-canvas'),
  adbModule: document.getElementById('adb-module'),
  adbSelect: document.getElementById('adb-device-select'),
  adbHint: document.getElementById('adb-hint'),
  adbInstallBtn: document.getElementById('btn-adb-install'),
  adbRefreshBtn: document.getElementById('btn-adb-refresh'),
  progressModule: document.getElementById('progress-module'),
  progressPhase: document.getElementById('progress-phase'),
  progressMetrics: document.getElementById('progress-metrics'),
  ledMeter: document.getElementById('led-meter'),
  notesTitle: document.getElementById('notes-title'),
  notesDate: document.getElementById('notes-date'),
  notesBody: document.getElementById('notes-body'),
  launcherVersion: document.getElementById('launcher-version'),
  launcherUpdateBanner: document.getElementById('launcher-update-banner'),
  launcherUpdateTitle: document.getElementById('launcher-update-title'),
  btnUpdateLauncher: document.getElementById('btn-update-launcher'),
  btnRefresh: document.getElementById('btn-refresh'),
  btnOpenRoot: document.getElementById('btn-open-root'),
  btnOpenRepo: document.getElementById('btn-open-repo'),
  toastStack: document.getElementById('toast-stack'),
};

// Build 32 discrete LED segments for progress meter
const LED_COUNT = 32;
const ledSegments = [];
for (let i = 0; i < LED_COUNT; i++) {
  const seg = document.createElement('div');
  seg.className = 'led-seg';
  els.ledMeter.appendChild(seg);
  ledSegments.push(seg);
}

const visualizer = new TelemetryVisualizer(
  document.getElementById('telemetry-canvas'),
  document.getElementById('frame-counter'),
  document.getElementById('hex-telemetry')
);
visualizer.start();

function formatBytes(bytes) {
  if (!bytes || bytes <= 0) return '—';
  const mb = bytes / (1024 * 1024);
  if (mb >= 1) return `${mb.toFixed(1)} MB`;
  return `${(bytes / 1024).toFixed(0)} KB`;
}

function formatDate(iso) {
  if (!iso) return '—';
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleDateString('es-AR', { day: '2-digit', month: 'short', year: 'numeric' });
}

function showToast(message, type = 'info') {
  const el = document.createElement('div');
  el.className = `toast ${type === 'ok' ? 'toast--ok' : type === 'err' ? 'toast--err' : ''}`;
  el.textContent = message;
  els.toastStack.appendChild(el);
  setTimeout(() => {
    el.remove();
  }, 4200);
}

function updateLedMeter(percent) {
  const litCount = Math.round((Math.max(0, Math.min(100, percent)) / 100) * LED_COUNT);
  ledSegments.forEach((seg, idx) => {
    seg.className = 'led-seg';
    if (idx < litCount) {
      if (idx < 14) seg.classList.add('is-lit-green');
      else if (idx < 22) seg.classList.add('is-lit-yellow');
      else if (idx < 28) seg.classList.add('is-lit-orange');
      else seg.classList.add('is-lit-cyan');
    }
  });
}

function getSelectedItem() {
  if (!state.snapshot) return null;
  return state.snapshot.apps.find((item) => item.app.id === state.selectedId) || null;
}

function renderSidebar() {
  if (!state.snapshot) return;
  const filtered = state.snapshot.apps.filter((item) => {
    if (state.filter === 'all') return true;
    return item.app.platform === state.filter;
  });

  if (filtered.length > 0 && !filtered.some((i) => i.app.id === state.selectedId)) {
    state.selectedId = filtered[0].app.id;
  }

  els.projectList.innerHTML = '';
  for (const item of filtered) {
    const { app, release, installed, update_available } = item;
    const isBusy = state.busyApps.has(app.id);
    const isSelected = app.id === state.selectedId;

    const btn = document.createElement('button');
    btn.className = `project-row ${isSelected ? 'is-selected' : ''}`;
    btn.style.setProperty('--row-accent', app.accent);
    btn.setAttribute('role', 'option');
    btn.setAttribute('aria-selected', String(isSelected));

    let dotClass = 'led-dot';
    let statusText = 'Disponible';
    let statusClass = 'project-row-status';

    if (isBusy) {
      dotClass += ' led-dot--busy';
      const prog = state.progressByApp.get(app.id);
      statusText = prog ? `${Math.round(prog.percent)}%` : 'Procesando...';
      statusClass += ' is-busy';
    } else if (app.platform === 'android') {
      dotClass += ' led-dot--android';
      statusText = 'Android APK';
    } else if (update_available) {
      dotClass += ' led-dot--update';
      statusText = 'Actualización';
      statusClass += ' is-update';
    } else if (installed) {
      dotClass += ' led-dot--ok';
      statusText = 'Instalada';
      statusClass += ' is-ok';
    }

    const verLabel = release ? release.tag_name : installed ? installed.version : '—';

    btn.innerHTML = `
      <div class="project-row-top">
        <span class="project-row-name">
          <span class="${dotClass}"></span>
          <span>${app.name}</span>
        </span>
        <span class="project-row-ver tabular">${verLabel}</span>
      </div>
      <div class="project-row-meta">
        <span>${app.code} · ${app.platform === 'windows' ? 'WIN' : 'APK'}</span>
        <span class="${statusClass}">${statusText}</span>
      </div>
    `;

    btn.addEventListener('click', () => {
      state.selectedId = app.id;
      renderSidebar();
      renderDetail();
    });

    els.projectList.appendChild(btn);
  }
}

async function renderQr(url) {
  if (!url) return;
  try {
    await QRCode.toCanvas(els.qrCanvas, url, {
      width: 184,
      margin: 1,
      color: {
        dark: '#000000',
        light: '#FFFFFF',
      },
    });
  } catch (err) {
    console.error('QR render error:', err);
  }
}

function renderAdbPanel() {
  const adb = state.adbStatus;
  els.adbSelect.innerHTML = '';

  if (!adb || !adb.available) {
    const opt = document.createElement('option');
    opt.value = '';
    opt.textContent = 'ADB no detectado en esta PC';
    els.adbSelect.appendChild(opt);
    els.adbInstallBtn.disabled = true;
    els.adbHint.textContent =
      'Si querés instalar por cable USB, instalá Android Platform Tools (adb.exe). Igual podés usar el QR o descargar el APK.';
    return;
  }

  const readyDevices = adb.devices.filter((d) => d.state === 'device');
  if (readyDevices.length === 0) {
    const opt = document.createElement('option');
    opt.value = '';
    opt.textContent =
      adb.devices.length > 0
        ? 'Dispositivo no autorizado (aceptá en el celu)'
        : 'Ningún celular conectado por USB';
    els.adbSelect.appendChild(opt);
    els.adbInstallBtn.disabled = true;
    els.adbHint.textContent =
      'Conectá tu Android por USB con Depuración USB activada y tocá "Detectar celular".';
    return;
  }

  for (const dev of readyDevices) {
    const opt = document.createElement('option');
    opt.value = dev.serial;
    opt.textContent = `${dev.model} (${dev.serial})`;
    els.adbSelect.appendChild(opt);
  }
  const item = getSelectedItem();
  els.adbInstallBtn.disabled = !item || !item.release || state.busyApps.has(item.app.id);
  els.adbHint.textContent = `${readyDevices.length} dispositivo(s) listo(s) para instalar directamente con adb install -r.`;
}

function renderProgressForSelected() {
  const item = getSelectedItem();
  if (!item) {
    els.progressModule.classList.remove('is-visible');
    visualizer.setBusy(false);
    return;
  }
  const prog = state.progressByApp.get(item.app.id);
  const isBusy = state.busyApps.has(item.app.id);

  if (isBusy && prog) {
    els.progressModule.classList.add('is-visible');
    els.progressPhase.textContent = prog.message || 'Procesando...';
    const speedMb = prog.speed_bps > 0 ? `${(prog.speed_bps / (1024 * 1024)).toFixed(1)} MB/s` : '';
    const bytesInfo = prog.total > 0 ? `${formatBytes(prog.downloaded)} / ${formatBytes(prog.total)}` : '';
    els.progressMetrics.textContent = [
      `${Math.round(prog.percent)}%`,
      bytesInfo,
      speedMb,
    ]
      .filter(Boolean)
      .join(' · ');
    updateLedMeter(prog.percent);
    visualizer.setBusy(true);
  } else {
    els.progressModule.classList.remove('is-visible');
    visualizer.setBusy(false);
  }
}

function renderDetail() {
  const item = getSelectedItem();
  if (!item) return;

  const { app, release, release_error, installed, update_available } = item;
  const isBusy = state.busyApps.has(app.id);

  visualizer.setProfile(app.accent, app.waveform);

  els.visCode.textContent = `${app.code} // ${app.repo.toUpperCase()}`;
  els.appName.textContent = app.name;
  els.appTagline.textContent = app.tagline;
  els.appDescription.textContent = app.description;

  els.specPlatform.textContent = app.platform === 'windows' ? 'Windows x64' : 'Android APK';
  els.specInstalled.textContent =
    app.platform === 'android' ? 'Móvil' : installed ? installed.version : 'No instalada';
  els.specInstalled.className = `spec-value ${
    installed && !update_available ? 'spec-value--ok' : installed && update_available ? 'spec-value--warn' : ''
  }`;
  els.specLatest.textContent = release ? release.tag_name : 'Sin release';
  els.specSize.textContent = release ? formatBytes(release.asset_size) : '—';

  // Notes
  els.notesTitle.textContent = release ? `Notas de ${release.title}` : 'Notas de la versión';
  els.notesDate.textContent = release ? formatDate(release.published_at) : '—';
  els.notesBody.textContent = release_error
    ? `No se pudo consultar GitHub: ${release_error}`
    : release?.notes?.trim() || 'Release lista para descargar desde GitHub.';

  // Actions
  els.actionBar.innerHTML = '';

  if (app.platform === 'windows') {
    els.detailGrid.classList.add('is-windows');
    els.qrCard.style.display = 'none';
    els.adbModule.style.display = 'none';

    if (installed && !update_available) {
      const launchBtn = document.createElement('button');
      launchBtn.className = 'bt-btn bt-btn--primary';
      launchBtn.textContent = '▶ Ejecutar';
      launchBtn.disabled = isBusy;
      launchBtn.addEventListener('click', () => handleLaunch(app));
      els.actionBar.appendChild(launchBtn);
    } else if (installed && update_available) {
      const updBtn = document.createElement('button');
      updBtn.className = 'bt-btn bt-btn--primary';
      updBtn.textContent = `↑ Actualizar a ${release.tag_name}`;
      updBtn.disabled = isBusy || !release;
      updBtn.addEventListener('click', () => handleInstallOrUpdate(item));
      els.actionBar.appendChild(updBtn);

      const launchBtn = document.createElement('button');
      launchBtn.className = 'bt-btn';
      launchBtn.textContent = '▶ Ejecutar actual';
      launchBtn.disabled = isBusy;
      launchBtn.addEventListener('click', () => handleLaunch(app));
      els.actionBar.appendChild(launchBtn);
    } else {
      const instBtn = document.createElement('button');
      instBtn.className = 'bt-btn bt-btn--primary';
      instBtn.textContent = isBusy ? 'Instalando...' : '↓ Instalar';
      instBtn.disabled = isBusy || !release;
      instBtn.addEventListener('click', () => handleInstallOrUpdate(item));
      els.actionBar.appendChild(instBtn);
    }

    if (installed) {
      const scBtn = document.createElement('button');
      scBtn.className = 'bt-btn';
      scBtn.textContent = '+ Acceso directo';
      scBtn.disabled = isBusy;
      scBtn.addEventListener('click', () => handleCreateShortcut(app));
      els.actionBar.appendChild(scBtn);

      const folderBtn = document.createElement('button');
      folderBtn.className = 'bt-btn';
      folderBtn.textContent = 'Abrir carpeta';
      folderBtn.addEventListener('click', () =>
        invoke('open_folder', { path: installed.install_dir, selectFile: false }).catch((e) =>
          showToast(String(e), 'err')
        )
      );
      els.actionBar.appendChild(folderBtn);

      const uninstBtn = document.createElement('button');
      uninstBtn.className = 'bt-btn bt-btn--danger';
      uninstBtn.textContent = 'Desinstalar';
      uninstBtn.disabled = isBusy;
      uninstBtn.addEventListener('click', () => handleUninstall(app));
      els.actionBar.appendChild(uninstBtn);
    }
  } else {
    // Android
    els.detailGrid.classList.remove('is-windows');
    els.qrCard.style.display = release ? 'flex' : 'none';
    els.adbModule.style.display = 'flex';

    const dlBtn = document.createElement('button');
    dlBtn.className = 'bt-btn bt-btn--primary';
    dlBtn.textContent = isBusy ? 'Descargando APK...' : '↓ Descargar APK en PC';
    dlBtn.disabled = isBusy || !release;
    dlBtn.addEventListener('click', () => handleDownloadApk(item));
    els.actionBar.appendChild(dlBtn);

    if (release) {
      renderQr(release.asset_url);
    }
    renderAdbPanel();
  }

  // Always offer GitHub link
  const ghBtn = document.createElement('button');
  ghBtn.className = 'bt-btn';
  ghBtn.textContent = 'Ver en GitHub ↗';
  ghBtn.addEventListener('click', () => {
    const url = release?.html_url || `https://github.com/${app.repo}`;
    invoke('open_external_url', { url }).catch((e) => showToast(String(e), 'err'));
  });
  els.actionBar.appendChild(ghBtn);

  renderProgressForSelected();
}

async function handleInstallOrUpdate(item) {
  const { app, release } = item;
  if (!release) return;
  state.busyApps.add(app.id);
  state.progressByApp.set(app.id, { percent: 0, message: 'Conectando...', downloaded: 0, total: release.asset_size, speed_bps: 0 });
  renderSidebar();
  renderDetail();

  try {
    const record = await invoke('install_or_update_app', { entry: app, release });
    item.installed = record;
    item.update_available = false;
    showToast(`${app.name} ${record.version} lista para usar.`, 'ok');
  } catch (err) {
    showToast(`Error instalando ${app.name}: ${err}`, 'err');
  } finally {
    state.busyApps.delete(app.id);
    state.progressByApp.delete(app.id);
    renderSidebar();
    renderDetail();
  }
}

async function handleDownloadApk(item) {
  const { app, release } = item;
  if (!release) return;
  state.busyApps.add(app.id);
  state.progressByApp.set(app.id, { percent: 0, message: 'Descargando APK...', downloaded: 0, total: release.asset_size, speed_bps: 0 });
  renderSidebar();
  renderDetail();

  try {
    const savedPath = await invoke('download_apk', { entry: app, release });
    showToast(`APK descargado en Descargas\\FlitzfaApps`, 'ok');
    await invoke('open_folder', { path: savedPath, selectFile: true });
  } catch (err) {
    showToast(`Error descargando APK: ${err}`, 'err');
  } finally {
    state.busyApps.delete(app.id);
    state.progressByApp.delete(app.id);
    renderSidebar();
    renderDetail();
  }
}

async function handleAdbInstall() {
  const item = getSelectedItem();
  if (!item || !item.release) return;
  const serial = els.adbSelect.value || null;
  state.busyApps.add(item.app.id);
  state.progressByApp.set(item.app.id, { percent: 5, message: 'Preparando instalación ADB...', downloaded: 0, total: item.release.asset_size, speed_bps: 0 });
  renderSidebar();
  renderDetail();

  try {
    const msg = await invoke('adb_install_apk', {
      entry: item.app,
      release: item.release,
      serial,
    });
    showToast(msg, 'ok');
  } catch (err) {
    showToast(String(err), 'err');
  } finally {
    state.busyApps.delete(item.app.id);
    state.progressByApp.delete(item.app.id);
    renderSidebar();
    renderDetail();
  }
}

async function handleLaunch(app) {
  try {
    await invoke('launch_app', { appId: app.id });
    showToast(`Iniciando ${app.name}...`, 'ok');
  } catch (err) {
    showToast(`No se pudo abrir ${app.name}: ${err}`, 'err');
  }
}

async function handleCreateShortcut(app) {
  try {
    await invoke('create_shortcut', { appId: app.id, appName: app.name });
    showToast(`Acceso directo de ${app.name} creado en el Escritorio.`, 'ok');
  } catch (err) {
    showToast(String(err), 'err');
  }
}

async function handleUninstall(app) {
  try {
    await invoke('uninstall_app', { appId: app.id });
    const item = state.snapshot.apps.find((i) => i.app.id === app.id);
    if (item) {
      item.installed = null;
      item.update_available = false;
    }
    showToast(`${app.name} desinstalada.`, 'ok');
    renderSidebar();
    renderDetail();
  } catch (err) {
    showToast(String(err), 'err');
  }
}

async function refreshAdb() {
  try {
    state.adbStatus = await invoke('get_adb_status');
    renderAdbPanel();
  } catch (err) {
    console.error('ADB error:', err);
  }
}

async function loadCatalog(silent = false) {
  els.btnRefresh.disabled = true;
  els.catalogSourceLabel.textContent = 'CATÁLOGO · SINCRONIZANDO';
  try {
    const snapshot = await invoke('get_catalog_snapshot');
    state.snapshot = snapshot;
    if (!state.selectedId && snapshot.apps.length > 0) {
      state.selectedId = snapshot.apps[0].app.id;
    }
    els.launcherVersion.textContent = snapshot.launcher_version;
    els.catalogSourceLabel.textContent =
      snapshot.catalog_source === 'remote'
        ? `CATÁLOGO · REMOTO (${snapshot.apps.length} APPS)`
        : `CATÁLOGO · LOCAL (${snapshot.apps.length} APPS)`;
    renderSidebar();
    renderDetail();
    if (!silent) showToast('Catálogo sincronizado con GitHub.', 'ok');

    // Check launcher self-update in background
    const upd = await invoke('check_launcher_update', { launcherRepo: snapshot.launcher_repo });
    state.launcherUpdate = upd;
    if (upd.update_available && upd.download_url) {
      els.launcherUpdateTitle.textContent = `Launcher ${upd.latest_version} disponible`;
      els.launcherUpdateBanner.classList.add('is-visible');
    }
  } catch (err) {
    showToast(`Error cargando catálogo: ${err}`, 'err');
  } finally {
    els.btnRefresh.disabled = false;
  }
}

// Wire window controls
const appWindow = getCurrentWindow();
document.getElementById('btn-minimize').addEventListener('click', () => appWindow.minimize());
document.getElementById('btn-maximize').addEventListener('click', () => appWindow.toggleMaximize());
document.getElementById('btn-close').addEventListener('click', () => appWindow.close());

// Wire filters
document.querySelectorAll('.filter-tab').forEach((tab) => {
  tab.addEventListener('click', () => {
    document.querySelectorAll('.filter-tab').forEach((t) => t.classList.remove('is-active'));
    tab.classList.add('is-active');
    state.filter = tab.dataset.filter;
    renderSidebar();
    renderDetail();
  });
});

els.btnRefresh.addEventListener('click', () => loadCatalog(false));
els.adbRefreshBtn.addEventListener('click', () => {
  refreshAdb();
  showToast('Escaneando dispositivos USB (ADB)...');
});
els.adbInstallBtn.addEventListener('click', handleAdbInstall);

els.btnOpenRoot.addEventListener('click', () => {
  if (!state.snapshot) return;
  invoke('open_folder', { path: state.snapshot.install_root, selectFile: false }).catch((e) =>
    showToast(String(e), 'err')
  );
});

els.btnOpenRepo.addEventListener('click', () => {
  const repo = state.snapshot?.launcher_repo || 'flitzfa/flitzfa-launcher';
  invoke('open_external_url', { url: `https://github.com/${repo}` });
});

els.btnUpdateLauncher.addEventListener('click', async () => {
  if (!state.launcherUpdate?.download_url) return;
  els.btnUpdateLauncher.disabled = true;
  els.btnUpdateLauncher.textContent = 'Actualizando...';
  try {
    await invoke('apply_launcher_update', { downloadUrl: state.launcherUpdate.download_url });
  } catch (err) {
    showToast(`Error actualizando launcher: ${err}`, 'err');
    els.btnUpdateLauncher.disabled = false;
    els.btnUpdateLauncher.textContent = 'Actualizar ahora';
  }
});

// Listen for Rust progress events
listen('download-progress', (event) => {
  const prog = event.payload;
  state.progressByApp.set(prog.app_id, prog);
  if (prog.app_id === state.selectedId) {
    renderProgressForSelected();
  }
  renderSidebar();
});

// Boot
loadCatalog(true);
refreshAdb();
