# Flitzfa Launcher

Launcher de escritorio en **Tauri v2 (Rust + HTML/CSS/Canvas)** con estética **Binary Telemetry** para descargar, instalar y mantener actualizados todos los proyectos de `flitzfa`.

## Proyectos incluidos (`catalog.json`)

- **Kick-Lite** (Windows) — Cliente liviano de Kick con `mpv` y chat con emotes animados.
- **SyncJam** (Windows) — Salas P2P de música sincronizada y voz de baja latencia.
- **Cliphy** (Windows) — Grabador y editor de clips de League of Legends con audio WASAPI, Whisper y formato 9:16.
- **Cruchigramma** (Android) — Crucigrama diario, modo infinito y 13 juegos de letras, números y lógica (QR + descarga APK + instalación USB por ADB).
- **Contapuntos** (Android) — Contador de puntos con cámara e IA YOLO11/ONNX (QR + descarga APK + instalación USB por ADB).
- **Avisador** (Windows) — Bot de WhatsApp portable en bandeja del sistema con comandos personalizados, stickers y avisos programados.
- **QuickPad** (Windows) — Editor instantáneo en bandeja del sistema activado con doble Ctrl en el Explorador.
- **Rift Switch** (Windows) — Cambio de cuentas de Riot Games con un clic, sesiones cifradas con DPAPI y estadísticas de LoL.

## Cómo agregar un proyecto nuevo

Editá [`catalog.json`](./catalog.json) en este repositorio y pusheá a `main`. El launcher lee el catálogo remoto automáticamente al iniciar sin necesidad de recompilar.

## Desarrollo y compilación

```bash
npm install
npm run tauri dev
npm run tauri build -- --no-bundle
```
