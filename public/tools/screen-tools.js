/* Step 24 Screen Tools Overlay: Eyedropper (9x9 loupe), Pixel Ruler, and 2-Click Markup Snip.
   Standard HTML 2D <canvas> only (zero WebGL/WebGPU, zero external assets). */
(() => {
  'use strict';

  const root = document.getElementById('st-root');
  const canvas = document.getElementById('st-canvas');
  const ctx = canvas.getContext('2d', { willReadFrequently: true });
  const bannerMode = document.getElementById('st-banner-mode');
  const bannerHint = document.getElementById('st-banner-hint');
  const loupe = document.getElementById('st-loupe');
  const loupeCanvas = document.getElementById('st-loupe-canvas');
  const loupeCtx = loupeCanvas.getContext('2d');
  const loupeSwatch = document.getElementById('st-loupe-swatch');
  const loupeValue = document.getElementById('st-loupe-value');
  const loupeFormat = document.getElementById('st-loupe-format');
  const rulerReadout = document.getElementById('st-ruler-readout');
  const rulerDims = document.getElementById('st-ruler-dims');
  const rulerDiag = document.getElementById('st-ruler-diag');
  const toolbar = document.getElementById('st-toolbar');
  const undoBtn = document.getElementById('st-undo');
  const copyBtn = document.getElementById('st-copy');
  const saveBtn = document.getElementById('st-save');
  const cancelBtn = document.getElementById('st-cancel');
  const errorBox = document.getElementById('st-error');

  const srcCanvas = document.createElement('canvas');
  const srcCtx = srcCanvas.getContext('2d', { willReadFrequently: true });

  const FORMATS = ['HEX', 'RGB', 'HSL'];

  const state = {
    mode: 'eyedropper',
    phase: 'idle', // idle | selecting | annotating
    scaleFactor: 1,
    imgW: 0,
    imgH: 0,
    ready: false,
    formatIndex: 0,
    pointerX: 0,
    pointerY: 0,
    lastColor: { r: 0, g: 0, b: 0, hex: '#000000' },
    rulerStart: null,
    rulerEnd: null,
    rulerDragging: false,
    snipRect: null, // { x, y, w, h } in CSS viewport px
    snipDragOrigin: null,
    activeTool: 'callout', // callout | highlight | redact
    annotations: [], // { type: 'callout', x, y, n } | { type: 'highlight', points: [[x,y],...] } | { type: 'redact', x, y, w, h }
    draftStroke: null,
    draftRedact: null,
    busy: false,
  };

  function showError(msg) {
    if (!msg) {
      errorBox.hidden = true;
      errorBox.textContent = '';
      return;
    }
    errorBox.textContent = String(msg);
    errorBox.hidden = false;
  }

  function invoke(cmd, args = {}) {
    const t = window.__TAURI__;
    if (!t?.core?.invoke) {
      return Promise.reject(new Error('Desktop bridge unavailable'));
    }
    return t.core.invoke(cmd, args);
  }

  function rgbToHex(r, g, b) {
    return (
      '#' +
      [r, g, b]
        .map((n) => Math.max(0, Math.min(255, n | 0)).toString(16).padStart(2, '0'))
        .join('')
        .toUpperCase()
    );
  }

  function rgbToHsl(r, g, b) {
    const rf = r / 255;
    const gf = g / 255;
    const bf = b / 255;
    const max = Math.max(rf, gf, bf);
    const min = Math.min(rf, gf, bf);
    const l = (max + min) * 0.5;
    const d = max - min;
    if (d === 0) return [0, 0, Math.round(l * 100)];
    const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
    let h = 0;
    if (max === rf) h = (gf - bf) / d + (gf < bf ? 6 : 0);
    else if (max === gf) h = (bf - rf) / d + 2;
    else h = (rf - gf) / d + 4;
    h = Math.round(h * 60);
    if (h < 0) h += 360;
    return [h % 360, Math.round(s * 100), Math.round(l * 100)];
  }

  function formatColor(r, g, b, idx) {
    const hex = rgbToHex(r, g, b);
    if (idx === 1) return `rgb(${r}, ${g}, ${b})`;
    if (idx === 2) {
      const [h, s, l] = rgbToHsl(r, g, b);
      return `hsl(${h}, ${s}%, ${l}%)`;
    }
    return hex;
  }

  function resizeCanvas() {
    const w = Math.max(1, window.innerWidth);
    const h = Math.max(1, window.innerHeight);
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
    }
  }

  function viewToImage(vx, vy) {
    const vw = Math.max(1, canvas.width);
    const vh = Math.max(1, canvas.height);
    const ix = Math.max(0, Math.min(state.imgW - 1, Math.floor((vx / vw) * state.imgW)));
    const iy = Math.max(0, Math.min(state.imgH - 1, Math.floor((vy / vh) * state.imgH)));
    return [ix, iy];
  }

  function samplePixel(ix, iy) {
    if (!state.ready || state.imgW <= 0 || state.imgH <= 0) return [0, 0, 0];
    const x = Math.max(0, Math.min(state.imgW - 1, ix));
    const y = Math.max(0, Math.min(state.imgH - 1, iy));
    const d = srcCtx.getImageData(x, y, 1, 1).data;
    return [d[0], d[1], d[2]];
  }

  function updateLoupe(vx, vy) {
    if (state.mode !== 'eyedropper' || !state.ready) {
      loupe.hidden = true;
      return;
    }
    const [ix, iy] = viewToImage(vx, vy);
    const [r, g, b] = samplePixel(ix, iy);
    const hex = rgbToHex(r, g, b);
    state.lastColor = { r, g, b, hex };

    // Draw 9x9 magnified grid (each pixel = 18x18 CSS px on 162x162 canvas).
    loupeCtx.clearRect(0, 0, 162, 162);
    const cell = 18;
    for (let dy = -4; dy <= 4; dy++) {
      for (let dx = -4; dx <= 4; dx++) {
        const px = ix + dx;
        const py = iy + dy;
        let cr = 11;
        let cg = 13;
        let cb = 20;
        if (px >= 0 && px < state.imgW && py >= 0 && py < state.imgH) {
          const d = srcCtx.getImageData(px, py, 1, 1).data;
          cr = d[0];
          cg = d[1];
          cb = d[2];
        }
        loupeCtx.fillStyle = `rgb(${cr},${cg},${cb})`;
        loupeCtx.fillRect((dx + 4) * cell, (dy + 4) * cell, cell, cell);
      }
    }
    loupeCtx.strokeStyle = 'rgba(255,255,255,0.16)';
    loupeCtx.lineWidth = 1;
    for (let i = 1; i < 9; i++) {
      const p = i * cell + 0.5;
      loupeCtx.beginPath();
      loupeCtx.moveTo(p, 0);
      loupeCtx.lineTo(p, 162);
      loupeCtx.moveTo(0, p);
      loupeCtx.lineTo(162, p);
      loupeCtx.stroke();
    }

    loupeSwatch.style.backgroundColor = hex;
    loupeValue.textContent = formatColor(r, g, b, state.formatIndex);
    loupeFormat.textContent = FORMATS[state.formatIndex];

    const lw = 176;
    const lh = 206;
    let lx = vx + 22;
    let ly = vy + 22;
    if (lx + lw > window.innerWidth - 10) lx = vx - lw - 22;
    if (ly + lh > window.innerHeight - 10) ly = vy - lh - 22;
    lx = Math.max(10, Math.min(window.innerWidth - lw - 10, lx));
    ly = Math.max(10, Math.min(window.innerHeight - lh - 10, ly));
    loupe.style.transform = `translate(${Math.round(lx)}px, ${Math.round(ly)}px)`;
    loupe.hidden = false;
  }

  function computeRuler() {
    if (!state.rulerStart || !state.rulerEnd) return null;
    const sx = state.imgW / Math.max(1, canvas.width);
    const sy = state.imgH / Math.max(1, canvas.height);
    const dx = Math.abs(state.rulerEnd.x - state.rulerStart.x) * sx;
    const dy = Math.abs(state.rulerEnd.y - state.rulerStart.y) * sy;
    const w = Math.round(dx);
    const h = Math.round(dy);
    const diag = Math.round(Math.hypot(dx, dy) * 10) / 10;
    return { w, h, diag };
  }

  function applyPixelate(targetCtx, x, y, w, h, block = 12) {
    const rx = Math.max(0, Math.floor(x));
    const ry = Math.max(0, Math.floor(y));
    const rw = Math.max(1, Math.floor(w));
    const rh = Math.max(1, Math.floor(h));
    if (rw <= 0 || rh <= 0) return;
    const imgData = targetCtx.getImageData(rx, ry, rw, rh);
    const data = imgData.data;
    for (let by = 0; by < rh; by += block) {
      for (let bx = 0; bx < rw; bx += block) {
        const bw = Math.min(block, rw - bx);
        const bh = Math.min(block, rh - by);
        let rSum = 0;
        let gSum = 0;
        let bSum = 0;
        let count = 0;
        for (let py = 0; py < bh; py++) {
          for (let px = 0; px < bw; px++) {
            const idx = ((by + py) * rw + (bx + px)) * 4;
            rSum += data[idx];
            gSum += data[idx + 1];
            bSum += data[idx + 2];
            count++;
          }
        }
        const rAvg = Math.round(rSum / count);
        const gAvg = Math.round(gSum / count);
        const bAvg = Math.round(bSum / count);
        for (let py = 0; py < bh; py++) {
          for (let px = 0; px < bw; px++) {
            const idx = ((by + py) * rw + (bx + px)) * 4;
            data[idx] = rAvg;
            data[idx + 1] = gAvg;
            data[idx + 2] = bAvg;
            data[idx + 3] = 255;
          }
        }
      }
    }
    targetCtx.putImageData(imgData, rx, ry);
  }

  function drawAnnotation(targetCtx, ann, offsetX, offsetY, scaleX, scaleY) {
    if (['redact','pixelate'].includes(ann.type)) {
      const rx = (ann.x - offsetX) * scaleX;
      const ry = (ann.y - offsetY) * scaleY;
      const rw = ann.w * scaleX;
      const rh = ann.h * scaleY;
      if (ann.type === 'redact') {
        targetCtx.save();
        targetCtx.globalAlpha = 1;
        targetCtx.fillStyle = '#000';
        const x = Math.floor(rx), y = Math.floor(ry);
        targetCtx.fillRect(x, y, Math.ceil(rx + rw) - x, Math.ceil(ry + rh) - y);
        targetCtx.restore();
      } else if (rw >= 2 && rh >= 2) {
        applyPixelate(targetCtx, rx, ry, rw, rh, Math.max(8, Math.round(12 * scaleX)));
      }
      return;
    }
    if (ann.type === 'highlight') {
      if (!ann.points || ann.points.length < 2) return;
      targetCtx.save();
      targetCtx.strokeStyle = 'rgba(255, 224, 66, 0.44)';
      targetCtx.lineWidth = Math.max(12, 18 * scaleX);
      targetCtx.lineCap = 'round';
      targetCtx.lineJoin = 'round';
      targetCtx.beginPath();
      ann.points.forEach(([px, py], i) => {
        const tx = (px - offsetX) * scaleX;
        const ty = (py - offsetY) * scaleY;
        if (i === 0) targetCtx.moveTo(tx, ty);
        else targetCtx.lineTo(tx, ty);
      });
      targetCtx.stroke();
      targetCtx.restore();
      return;
    }
    if (ann.type === 'callout') {
      const cx = (ann.x - offsetX) * scaleX;
      const cy = (ann.y - offsetY) * scaleY;
      const r = Math.max(12, 14 * scaleX);
      targetCtx.save();
      targetCtx.beginPath();
      targetCtx.arc(cx, cy, r, 0, Math.PI * 2);
      targetCtx.fillStyle = '#ff4d6d';
      targetCtx.fill();
      targetCtx.lineWidth = Math.max(2, 2.2 * scaleX);
      targetCtx.strokeStyle = '#ffffff';
      targetCtx.stroke();
      targetCtx.fillStyle = '#ffffff';
      targetCtx.font = `700 ${Math.round(13 * scaleX)}px "Segoe UI", system-ui, sans-serif`;
      targetCtx.textAlign = 'center';
      targetCtx.textBaseline = 'middle';
      targetCtx.fillText(String(ann.n), cx, cy + 0.5);
      targetCtx.restore();
    }
  }

  function positionToolbar() {
    if (state.mode !== 'snip' || state.phase !== 'annotating' || !state.snipRect) {
      toolbar.hidden = true;
      return;
    }
    toolbar.hidden = false;
    const tb = toolbar.getBoundingClientRect();
    const r = state.snipRect;
    const pad = 10;
    let left = r.x;
    let top = r.y + r.h + pad;
    if (top + tb.height > window.innerHeight - pad) {
      top = r.y - tb.height - pad;
    }
    if (top < pad) {
      top = Math.min(window.innerHeight - tb.height - pad, Math.max(pad, r.y + pad));
    }
    left = Math.max(pad, Math.min(window.innerWidth - tb.width - pad, left));
    toolbar.style.left = Math.round(left) + 'px';
    toolbar.style.top = Math.round(top) + 'px';
    undoBtn.disabled = state.annotations.length === 0;
  }

  function render() {
    resizeCanvas();
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    if (state.ready) {
      ctx.drawImage(srcCanvas, 0, 0, canvas.width, canvas.height);
    } else {
      ctx.fillStyle = '#0b0d14';
      ctx.fillRect(0, 0, canvas.width, canvas.height);
    }

    if (state.mode === 'ruler' && state.rulerStart && state.rulerEnd) {
      const a = state.rulerStart;
      const b = state.rulerEnd;
      const x = Math.min(a.x, b.x);
      const y = Math.min(a.y, b.y);
      const w = Math.abs(b.x - a.x);
      const h = Math.abs(b.y - a.y);

      ctx.save();
      ctx.fillStyle = 'rgba(150, 175, 255, 0.14)';
      ctx.fillRect(x, y, w, h);
      ctx.strokeStyle = '#96afff';
      ctx.lineWidth = 1.5;
      ctx.strokeRect(x + 0.5, y + 0.5, w, h);

      ctx.setLineDash([5, 4]);
      ctx.strokeStyle = '#ffffff';
      ctx.beginPath();
      ctx.moveTo(a.x, a.y);
      ctx.lineTo(b.x, b.y);
      ctx.stroke();
      ctx.setLineDash([]);

      for (const pt of [a, b]) {
        ctx.beginPath();
        ctx.arc(pt.x, pt.y, 4, 0, Math.PI * 2);
        ctx.fillStyle = '#ffffff';
        ctx.fill();
        ctx.strokeStyle = '#0b0d14';
        ctx.lineWidth = 1.5;
        ctx.stroke();
      }
      ctx.restore();

      const m = computeRuler();
      if (m) {
        rulerDims.textContent = `${m.w} × ${m.h} px`;
        rulerDiag.textContent = `Diag: ${m.diag.toFixed(1)} px (physical)`;
        const rx = Math.max(12, Math.min(window.innerWidth - 190, Math.max(a.x, b.x) + 12));
        const ry = Math.max(12, Math.min(window.innerHeight - 66, Math.min(a.y, b.y) - 8));
        rulerReadout.style.transform = `translate(${Math.round(rx)}px, ${Math.round(ry)}px)`;
        rulerReadout.hidden = false;
      }
    } else {
      rulerReadout.hidden = true;
    }

    if (['snip','ocr','pin'].includes(state.mode)) {
      ctx.save();
      ctx.fillStyle = 'rgba(6, 8, 14, 0.52)';
      ctx.fillRect(0, 0, canvas.width, canvas.height);
      if (state.snipRect && state.snipRect.w >= 2 && state.snipRect.h >= 2) {
        const r = state.snipRect;
        ctx.save();
        ctx.beginPath();
        ctx.rect(r.x, r.y, r.w, r.h);
        ctx.clip();
        if (state.ready) {
          ctx.drawImage(srcCanvas, 0, 0, canvas.width, canvas.height);
        }
        for (const ann of state.annotations) {
          drawAnnotation(ctx, ann, 0, 0, 1, 1);
        }
        if (state.draftStroke) {
          drawAnnotation(ctx, state.draftStroke, 0, 0, 1, 1);
        }
        if (state.draftRedact) {
          drawAnnotation(ctx, state.draftRedact, 0, 0, 1, 1);
          ctx.strokeStyle = 'rgba(255, 255, 255, 0.85)';
          ctx.setLineDash([4, 3]);
          ctx.strokeRect(state.draftRedact.x, state.draftRedact.y, state.draftRedact.w, state.draftRedact.h);
        }
        ctx.restore();

        ctx.strokeStyle = '#96afff';
        ctx.lineWidth = 2;
        ctx.strokeRect(r.x + 1, r.y + 1, Math.max(0, r.w - 2), Math.max(0, r.h - 2));
      }
      ctx.restore();
      positionToolbar();
    } else {
      toolbar.hidden = true;
    }
  }

  function nextCalloutNumber() {
    let max = 0;
    for (const ann of state.annotations) {
      if (ann.type === 'callout' && ann.n > max) max = ann.n;
    }
    return max + 1;
  }

  function exportSnipBase64() {
    if (!state.snipRect || !state.ready) return null;
    const r = state.snipRect;
    const sx = state.imgW / Math.max(1, canvas.width);
    const sy = state.imgH / Math.max(1, canvas.height);
    const outW = Math.max(1, Math.min(state.imgW, Math.round((r.x+r.w)*sx)) - Math.round(r.x*sx));
    const outH = Math.max(1, Math.min(state.imgH, Math.round((r.y+r.h)*sy)) - Math.round(r.y*sy));
    const out = document.createElement('canvas');
    out.width = outW;
    out.height = outH;
    const octx = out.getContext('2d', { willReadFrequently: true });
    octx.drawImage(
      srcCanvas,
      Math.round(r.x * sx),
      Math.round(r.y * sy),
      outW,
      outH,
      0,
      0,
      outW,
      outH,
    );
    for (const ann of state.annotations) {
      drawAnnotation(octx, ann, r.x, r.y, sx, sy);
    }
    const dataUrl = out.toDataURL('image/png');
    return dataUrl.replace(/^data:image\/png;base64,/, '');
  }

  function setMode(mode) {
    state.mode = ['eyedropper', 'ruler', 'snip', 'ocr', 'pin'].includes(mode) ? mode : 'eyedropper';
    state.phase = 'idle';
    state.rulerStart = null;
    state.rulerEnd = null;
    state.rulerDragging = false;
    state.snipRect = null;
    state.snipDragOrigin = null;
    state.annotations = [];
    state.draftStroke = null;
    state.draftRedact = null;
    root.dataset.mode = state.mode;
    root.dataset.phase = state.phase;
    showError('');

    if (state.mode === 'eyedropper') {
      bannerMode.textContent = 'Eyedropper';
      bannerHint.textContent = 'Click to copy · Tab to cycle HEX/RGB/HSL · Esc to cancel';
    } else if (state.mode === 'ruler') {
      bannerMode.textContent = 'Pixel Ruler';
      bannerHint.textContent = 'Drag to measure · Release or press Enter/C to copy · Esc to cancel';
    } else {
      if (state.mode !== 'snip') {
        bannerMode.textContent = state.mode === 'ocr' ? 'OCR' : 'Pin Snip';
        bannerHint.textContent = state.mode === 'ocr' ? 'Drag to copy text · Esc to cancel' : 'Drag to pin a reference · Esc to cancel';
        render();
        return;
      }
      bannerMode.textContent = 'Markup Snip';
      bannerHint.textContent = 'Drag a region to annotate · Esc to cancel';
    }
    render();
  }

  let decodeGeneration = 0;
  function loadSession(session) {
    if (!session) return;
    const generation = ++decodeGeneration;
    state.ready = false;
    state.generation = session.generation;
    state.scaleFactor = Number(session.scale_factor) || 1;
    setMode(session.mode);
    const img = new Image();
    img.onload = () => {
      if (generation !== decodeGeneration) return;
      state.imgW = img.naturalWidth || session.width_px || window.innerWidth;
      state.imgH = img.naturalHeight || session.height_px || window.innerHeight;
      srcCanvas.width = state.imgW;
      srcCanvas.height = state.imgH;
      srcCtx.clearRect(0, 0, state.imgW, state.imgH);
      srcCtx.drawImage(img, 0, 0, state.imgW, state.imgH);
      state.ready = true;
      render();
      if (state.mode === 'eyedropper') {
        updateLoupe(window.innerWidth * 0.5, window.innerHeight * 0.5);
      }
    };
    img.onerror = () => {
      if (generation !== decodeGeneration) return;
      showError('Could not decode frozen monitor capture.');
      void invoke('screen_tools_close').catch(() => {});
    };
    img.src = session.image_data_url;
  }

  function insideSnip(x, y) {
    const r = state.snipRect;
    return !!r && x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h;
  }

  canvas.addEventListener('pointerdown', (e) => {
    if (e.button !== 0 || state.busy) return;
    const x = e.clientX;
    const y = e.clientY;
    state.pointerX = x;
    state.pointerY = y;

    if (state.mode === 'eyedropper') {
      if (!state.ready) return;
      updateLoupe(x, y);
      const { r, g, b, hex } = state.lastColor;
      const formatted = formatColor(r, g, b, state.formatIndex);
      state.busy = true;
      void invoke('screen_tools_commit_color', { hex, formatted }).catch((err) => {
        state.busy = false;
        showError(err);
      });
      return;
    }

    if (state.mode === 'ruler') {
      state.rulerStart = { x, y };
      state.rulerEnd = { x, y };
      state.rulerDragging = true;
      render();
      return;
    }

    if (['snip','ocr','pin'].includes(state.mode)) {
      if (state.phase === 'idle') {
        state.phase = 'selecting';
        root.dataset.phase = 'selecting';
        state.snipDragOrigin = { x, y };
        state.snipRect = { x, y, w: 0, h: 0 };
        render();
      } else if (state.phase === 'annotating' && insideSnip(x, y)) {
        if (state.activeTool === 'callout') {
          state.annotations.push({ type: 'callout', x, y, n: nextCalloutNumber() });
          render();
        } else if (state.activeTool === 'highlight') {
          state.draftStroke = { type: 'highlight', points: [[x, y]] };
          render();
        } else if (['redact','pixelate'].includes(state.activeTool)) {
          state.draftRedact = { type: state.activeTool, originX: x, originY: y, x, y, w: 0, h: 0 };
          render();
        }
      }
    }
  });

  window.addEventListener('pointermove', (e) => {
    const x = e.clientX;
    const y = e.clientY;
    state.pointerX = x;
    state.pointerY = y;

    if (state.mode === 'eyedropper') {
      updateLoupe(x, y);
      return;
    }

    if (state.mode === 'ruler' && state.rulerDragging) {
      state.rulerEnd = { x, y };
      render();
      return;
    }

    if (['snip','ocr','pin'].includes(state.mode)) {
      if (state.phase === 'selecting' && state.snipDragOrigin) {
        const ox = state.snipDragOrigin.x;
        const oy = state.snipDragOrigin.y;
        state.snipRect = {
          x: Math.min(ox, x),
          y: Math.min(oy, y),
          w: Math.abs(x - ox),
          h: Math.abs(y - oy),
        };
        render();
      } else if (state.draftStroke) {
        state.draftStroke.points.push([x, y]);
        render();
      } else if (state.draftRedact) {
        const ox = state.draftRedact.originX;
        const oy = state.draftRedact.originY;
        state.draftRedact.x = Math.min(ox, x);
        state.draftRedact.y = Math.min(oy, y);
        state.draftRedact.w = Math.abs(x - ox);
        state.draftRedact.h = Math.abs(y - oy);
        render();
      }
    }
  });

  window.addEventListener('pointerup', () => {
    if (state.mode === 'ruler' && state.rulerDragging) {
      state.rulerDragging = false;
      const m = computeRuler();
      if (m && (m.w > 0 || m.h > 0)) {
        const text = `${m.w}×${m.h} px`;
        state.busy = true;
        void invoke('screen_tools_commit_ruler', { text }).catch((err) => {
          state.busy = false;
          showError(err);
        });
      }
      return;
    }

    if (['snip','ocr','pin'].includes(state.mode)) {
      if (state.phase === 'selecting') {
        if (state.snipRect && state.snipRect.w >= 8 && state.snipRect.h >= 8) {
          if (state.mode !== 'snip') {
            state.snipDragOrigin = null;
            state.phase = 'idle';
            submitCrop();
            return;
          }
          state.phase = 'annotating';
          root.dataset.phase = 'annotating';
          bannerHint.textContent = 'Annotate your snip · Copy PNG or Save to Shelf · Esc to cancel';
        } else {
          state.phase = 'idle';
          root.dataset.phase = 'idle';
          state.snipRect = null;
        }
        state.snipDragOrigin = null;
        render();
        return;
      }
      if (state.draftStroke) {
        if (state.draftStroke.points.length >= 2) {
          state.annotations.push(state.draftStroke);
        }
        state.draftStroke = null;
        render();
      }
      if (state.draftRedact) {
        if (state.draftRedact.w >= 4 && state.draftRedact.h >= 4) {
          state.annotations.push({
            type: state.draftRedact.type,
            x: state.draftRedact.x,
            y: state.draftRedact.y,
            w: state.draftRedact.w,
            h: state.draftRedact.h,
          });
        }
        state.draftRedact = null;
        render();
      }
    }
  });

  toolbar.querySelectorAll('[data-tool]').forEach((btn) => {
    btn.addEventListener('click', () => {
      state.activeTool = btn.dataset.tool;
      toolbar.querySelectorAll('[data-tool]').forEach((b) => {
        b.dataset.active = String(b === btn);
      });
    });
  });

  undoBtn.addEventListener('click', () => {
    if (state.annotations.length > 0) {
      state.annotations.pop();
      render();
    }
  });

  function submitCrop() {
    if (state.busy) return;
    const pngBase64 = exportSnipBase64();
    if (!pngBase64) return;
    const x = Math.round(state.snipRect.x * state.imgW / canvas.width);
    const y = Math.round(state.snipRect.y * state.imgH / canvas.height);
    state.busy = true;
    void invoke('screen_tools_crop', {generation: state.generation, pngBase64, x, y}).catch(err => {
      state.busy = false;
      showError(err);
    });
  }
  document.getElementById('st-pin').addEventListener('click', submitCrop);

  copyBtn.addEventListener('click', () => {
    if (state.busy) return;
    const pngBase64 = exportSnipBase64();
    if (!pngBase64) return;
    state.busy = true;
    void invoke('screen_tools_copy_snip', { pngBase64 }).catch((err) => {
      state.busy = false;
      showError(err);
    });
  });

  saveBtn.addEventListener('click', () => {
    if (state.busy) return;
    const pngBase64 = exportSnipBase64();
    if (!pngBase64) return;
    state.busy = true;
    void invoke('screen_tools_save_snip', { pngBase64 }).catch((err) => {
      state.busy = false;
      showError(err);
    });
  });

  cancelBtn.addEventListener('click', () => {
    void invoke('screen_tools_close').catch(() => {});
  });

  window.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      void invoke('screen_tools_close').catch(() => {});
      return;
    }
    if (state.mode === 'eyedropper' && e.key === 'Tab') {
      e.preventDefault();
      state.formatIndex = (state.formatIndex + 1) % FORMATS.length;
      updateLoupe(state.pointerX, state.pointerY);
      return;
    }
    if (state.mode === 'ruler' && (e.key === 'Enter' || e.key.toLowerCase() === 'c')) {
      const m = computeRuler();
      if (m && (m.w > 0 || m.h > 0) && !state.busy) {
        e.preventDefault();
        state.busy = true;
        void invoke('screen_tools_commit_ruler', { text: `${m.w}×${m.h} px` }).catch((err) => {
          state.busy = false;
          showError(err);
        });
      }
      return;
    }
    if (state.mode === 'snip' && (e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') {
      if (state.annotations.length > 0) {
        e.preventDefault();
        state.annotations.pop();
        render();
      }
    }
  });

  window.addEventListener('resize', render);

  // Bootstrap from active native session and subscribe to targeted init updates.
  async function boot() {
    const t = window.__TAURI__;
    if (t?.event?.listen) {
      try {
        await t.event.listen('screen-tools:init', (evt) => {
          if (evt?.payload) loadSession(evt.payload);
        });
      } catch {
        // Ignore if listener unavailable in browser preview.
      }
    }
    if (t?.core?.invoke) {
      try {
        const session = await t.core.invoke('screen_tools_session');
        if (session) loadSession(session);
      } catch (err) {
        showError(err);
      }
    }
  }

  window.ScreenToolsDebug = {
    get state() {
      return state;
    },
    loadSession,
  };

  void boot();
})();
