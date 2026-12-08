/**
 * Binary Telemetry 60 FPS Conformal / Spectral Instrument Canvas
 * Renders obsidian grid, dashed reticles, orbiting field nodes,
 * and chromatic layered waveforms tuned per project.
 */
export class TelemetryVisualizer {
  constructor(canvas, frameCounterEl, hexContainerEl) {
    this.canvas = canvas;
    this.ctx = canvas.getContext('2d');
    this.frameCounterEl = frameCounterEl;
    this.hexBytes = hexContainerEl ? Array.from(hexContainerEl.querySelectorAll('.hex-byte')) : [];

    this.accent = '#00CCF0';
    this.mode = 'harmonic';
    this.intensity = 1.0;
    this.targetIntensity = 1.0;
    this.frame = 0;
    this.t = 0;
    this.running = false;
    this.reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches;

    this.resizeObserver = new ResizeObserver(() => this.resize());
    this.resizeObserver.observe(canvas.parentElement);
    this.resize();
  }

  resize() {
    const rect = this.canvas.parentElement.getBoundingClientRect();
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    this.width = Math.max(1, Math.floor(rect.width));
    this.height = Math.max(1, Math.floor(rect.height));
    this.canvas.width = Math.floor(this.width * dpr);
    this.canvas.height = Math.floor(this.height * dpr);
    this.ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  }

  setProfile(accent, mode = 'harmonic') {
    this.accent = accent || '#00CCF0';
    this.mode = mode || 'harmonic';
    this.targetIntensity = 1.5;
    setTimeout(() => {
      this.targetIntensity = 1.0;
    }, 320);
  }

  setBusy(isBusy) {
    this.targetIntensity = isBusy ? 2.1 : 1.0;
  }

  start() {
    if (this.running) return;
    this.running = true;
    const loop = () => {
      if (!this.running) return;
      this.draw();
      if (!this.reducedMotion) {
        requestAnimationFrame(loop);
      }
    };
    requestAnimationFrame(loop);
  }

  draw() {
    const ctx = this.ctx;
    const w = this.width;
    const h = this.height;
    if (!w || !h) return;

    this.intensity += (this.targetIntensity - this.intensity) * 0.08;
    this.frame = (this.frame + 1) % 720;
    this.t += 0.022 * this.intensity;

    if (this.frameCounterEl && this.frame % 2 === 0) {
      this.frameCounterEl.textContent = `F${String(this.frame).padStart(3, '0')}/720`;
    }

    if (this.hexBytes.length === 4 && this.frame % 18 === 0) {
      const hotIdx = Math.floor(this.frame / 18) % 4;
      this.hexBytes.forEach((el, idx) => {
        el.classList.toggle('is-hot', idx === hotIdx);
        if (idx === hotIdx) {
          const val = ((this.frame * 7 + idx * 53) & 0xff)
            .toString(16)
            .toUpperCase()
            .padStart(2, '0');
          el.textContent = val;
        }
      });
    }

    // 1. Pure obsidian void
    ctx.fillStyle = '#000000';
    ctx.fillRect(0, 0, w, h);

    // 2. Subtle precision dashed crosshair grid
    ctx.save();
    ctx.strokeStyle = '#18181E';
    ctx.lineWidth = 1;
    ctx.setLineDash([2, 4]);
    const gridStep = 44;
    for (let x = gridStep; x < w; x += gridStep) {
      ctx.beginPath();
      ctx.moveTo(x + 0.5, 0);
      ctx.lineTo(x + 0.5, h);
      ctx.stroke();
    }
    ctx.beginPath();
    ctx.moveTo(0, Math.floor(h * 0.5) + 0.5);
    ctx.lineTo(w, Math.floor(h * 0.5) + 0.5);
    ctx.stroke();
    ctx.restore();

    // 3. Right-side conformal reticle & orbiting particles
    const rx = w - 120;
    const ry = h * 0.5;
    const radius = Math.min(58, h * 0.34);

    ctx.save();
    ctx.strokeStyle = '#24242A';
    ctx.lineWidth = 1;
    ctx.setLineDash([2, 4]);
    ctx.beginPath();
    ctx.arc(rx, ry, radius, 0, Math.PI * 2);
    ctx.stroke();

    ctx.beginPath();
    ctx.arc(rx, ry, radius * 0.56, 0, Math.PI * 2);
    ctx.stroke();

    // Sweeping vector arc
    ctx.setLineDash([]);
    ctx.strokeStyle = this.accent;
    ctx.lineWidth = 1.5;
    ctx.beginPath();
    ctx.arc(rx, ry, radius, this.t * 0.9, this.t * 0.9 + 1.15);
    ctx.stroke();

    // Orbiting telemetry particles
    for (let i = 0; i < 6; i++) {
      const angle = this.t * (0.7 + i * 0.12) + (i * Math.PI) / 3;
      const orbitR = radius * (0.56 + 0.44 * Math.sin(this.t * 0.5 + i));
      const px = rx + Math.cos(angle) * orbitR;
      const py = ry + Math.sin(angle) * orbitR;
      ctx.fillStyle = i % 2 === 0 ? this.accent : '#F4F4F6';
      ctx.fillRect(px - 1.5, py - 1.5, 3, 3);
    }
    ctx.restore();

    // 4. Chromatic multi-layer spectral waveform
    const layers = [
      { color: '#F038B0', alpha: 0.35, phaseOffset: 0.35, ampScale: 0.72, lw: 1 },
      { color: '#F0D800', alpha: 0.28, phaseOffset: -0.35, ampScale: 0.62, lw: 1 },
      { color: this.accent, alpha: 0.92, phaseOffset: 0, ampScale: 1.0, lw: 1.6 },
    ];

    const startX = Math.floor(w * 0.26);
    const endX = w - 24;
    const span = Math.max(1, endX - startX);
    const midY = h * 0.5;
    const maxAmp = h * 0.26 * Math.min(this.intensity, 1.45);

    for (const layer of layers) {
      ctx.save();
      ctx.strokeStyle = layer.color;
      ctx.globalAlpha = layer.alpha;
      ctx.lineWidth = layer.lw;
      ctx.beginPath();

      for (let x = startX; x <= endX; x += 3) {
        const nx = (x - startX) / span; // 0..1
        const env = Math.sin(nx * Math.PI); // smooth envelope
        let yVal = 0;

        if (this.mode === 'pulse') {
          const s = Math.sin(nx * 18 - this.t * 2.4 + layer.phaseOffset);
          yVal = Math.sign(s) * Math.pow(Math.abs(s), 0.65) * 0.75 +
                 Math.sin(nx * 42 + this.t * 3.1) * 0.25;
        } else if (this.mode === 'spectral') {
          yVal = Math.sin(nx * 14 - this.t * 2.0 + layer.phaseOffset) * 0.55 +
                 Math.cos(nx * 29 + this.t * 2.8) * 0.3 +
                 Math.sin(nx * 55 - this.t * 4.0) * 0.15;
        } else if (this.mode === 'matrix') {
          const q = Math.round(Math.sin(nx * 16 - this.t * 1.8 + layer.phaseOffset) * 3) / 3;
          yVal = q * 0.85;
        } else if (this.mode === 'radar') {
          yVal = Math.sin(nx * 10 - this.t * 2.6 + layer.phaseOffset) *
                 Math.cos(nx * 22 + this.t * 1.2);
        } else {
          // harmonic default
          yVal = Math.sin(nx * 12 - this.t * 2.1 + layer.phaseOffset) * 0.65 +
                 Math.sin(nx * 24 + this.t * 1.6) * 0.35;
        }

        const y = midY + yVal * env * maxAmp * layer.ampScale;
        if (x === startX) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.stroke();
      ctx.restore();
    }
  }
}
