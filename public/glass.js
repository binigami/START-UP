












const LG = (() => {
  const NS = 'http://www.w3.org/2000/svg';
  let defs = null;
  const cache = new Map();           
  const MAX_FILTERS = 400;
  const supported = (() => {
    try { return !!(window.CSS && CSS.supports && (CSS.supports('backdrop-filter', 'url(#a)') || CSS.supports('-webkit-backdrop-filter', 'url(#a)'))); } catch (e) { return false; }
  })();

  function ensureDefs() {
    if (defs) return defs;
    const svg = document.createElementNS(NS, 'svg');
    svg.setAttribute('width', '0'); svg.setAttribute('height', '0');
    svg.setAttribute('aria-hidden', 'true');
    svg.style.cssText = 'position:absolute;width:0;height:0;overflow:hidden;pointer-events:none';
    defs = document.createElementNS(NS, 'defs');
    svg.appendChild(defs);
    document.body.appendChild(svg);
    return defs;
  }

  
  function sdRoundRect(px, py, w, h, r) {
    const cx = w / 2, cy = h / 2;
    const dx = px - cx, dy = py - cy;
    const qx = Math.abs(dx) - (cx - r), qy = Math.abs(dy) - (cy - r);
    const ox = Math.max(qx, 0), oy = Math.max(qy, 0);
    const outside = Math.hypot(ox, oy);
    const sd = outside + Math.min(Math.max(qx, qy), 0) - r;
    let nx, ny;
    if (qx > 0 || qy > 0) { const len = outside || 1; nx = Math.sign(dx) * ox / len; ny = Math.sign(dy) * oy / len; }
    else if (qx > qy) { nx = Math.sign(dx) || 1; ny = 0; }
    else { nx = 0; ny = Math.sign(dy) || 1; }
    return { sd, nx, ny };
  }

  
  const MAP_RES = 0.25;       
  function displacementMap(fw, fh, fr, fbezel, power) {
    const w = Math.max(2, Math.round(fw * MAP_RES)), h = Math.max(2, Math.round(fh * MAP_RES));
    const r = fr * MAP_RES, bezel = fbezel * MAP_RES;
    const c = document.createElement('canvas');
    c.width = w; c.height = h;
    
    
    const ctx = c.getContext('2d', { willReadFrequently: true });
    const img = ctx.createImageData(w, h);
    const d = img.data;
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < w; x++) {
        const { sd, nx, ny } = sdRoundRect(x + 0.5, y + 0.5, w, h, r);
        const depth = -sd;                                   
        let vx = 0, vy = 0;
        if (depth > 0 && depth < bezel) {
          const t = depth / bezel;                           
          const m = Math.pow(1 - t, power);                  
          vx = -nx * m; vy = -ny * m;                        
        }
        const i = (y * w + x) * 4;
        d[i] = 128 + 127 * vx; d[i + 1] = 128 + 127 * vy; d[i + 2] = 128; d[i + 3] = 255;
      }
    }
    ctx.putImageData(img, 0, 0);
    return c.toDataURL('image/png');
  }

  
  let idSeq = 0;
  function filterFor(w, h, o) {
    if (!supported) return null;
    w = Math.max(8, Math.ceil(w / 2) * 2); h = Math.max(8, Math.ceil(h / 2) * 2);
    const r = Math.min(o.radius == null ? Math.min(w, h) / 2 : o.radius, w / 2, h / 2);
    const wantBezel = o.bezel || Math.min(w, h) * 0.45;
    const bezel = Math.min(wantBezel, Math.min(w, h) / 2);
    let scale = o.scale == null ? 18 : o.scale;
    
    if (o.scaleRatio && bezel < wantBezel) scale = Math.min(scale, bezel * o.scaleRatio);
    const disp = o.dispersion == null ? 0.06 : o.dispersion;
    const power = o.power || 2.2;
    const key = [w, h, Math.round(r), Math.round(bezel), scale, disp, power].join('x');
    if (cache.has(key)) return cache.get(key);
    if (cache.size >= MAX_FILTERS) return null;              
    const id = 'lg' + (idSeq++) + '_' + w + 'x' + h;       
    const f = document.createElementNS(NS, 'filter');
    f.setAttribute('id', id);
    f.setAttribute('filterUnits', 'userSpaceOnUse'); f.setAttribute('primitiveUnits', 'userSpaceOnUse');
    f.setAttribute('x', '0'); f.setAttribute('y', '0'); f.setAttribute('width', String(w)); f.setAttribute('height', String(h));
    f.setAttribute('color-interpolation-filters', 'sRGB');
    const img = document.createElementNS(NS, 'feImage');
    img.setAttribute('href', displacementMap(w, h, r, bezel, power));
    img.setAttribute('x', '0'); img.setAttribute('y', '0'); img.setAttribute('width', String(w)); img.setAttribute('height', String(h));
    img.setAttribute('preserveAspectRatio', 'none'); img.setAttribute('result', 'map');
    f.appendChild(img);
    const channels = [['R', 1 + disp, '1 0 0 0 0  0 0 0 0 0  0 0 0 0 0  0 0 0 1 0'], ['G', 1, '0 0 0 0 0  0 1 0 0 0  0 0 0 0 0  0 0 0 1 0'], ['B', 1 - disp, '0 0 0 0 0  0 0 0 0 0  0 0 1 0 0  0 0 0 1 0']];
    for (const [name, k, matrix] of channels) {
      const dm = document.createElementNS(NS, 'feDisplacementMap');
      dm.setAttribute('in', 'SourceGraphic'); dm.setAttribute('in2', 'map'); dm.setAttribute('scale', String(scale * 2 * k));
      dm.setAttribute('xChannelSelector', 'R'); dm.setAttribute('yChannelSelector', 'G'); dm.setAttribute('result', 'd' + name);
      const cm = document.createElementNS(NS, 'feColorMatrix');
      cm.setAttribute('in', 'd' + name); cm.setAttribute('type', 'matrix'); cm.setAttribute('values', matrix); cm.setAttribute('result', 'c' + name);
      f.append(dm, cm);
    }
    const b1 = document.createElementNS(NS, 'feBlend'); b1.setAttribute('in', 'cR'); b1.setAttribute('in2', 'cG'); b1.setAttribute('mode', 'screen'); b1.setAttribute('result', 'rg');
    const b2 = document.createElementNS(NS, 'feBlend'); b2.setAttribute('in', 'rg'); b2.setAttribute('in2', 'cB'); b2.setAttribute('mode', 'screen');
    f.append(b1, b2);
    ensureDefs().appendChild(f);
    cache.set(key, id);
    return id;
  }

  
  const watched = new WeakMap();
  const appliers = new WeakMap();
  function lens(el, opts) {
    opts = opts || {};
    const apply = () => {
      
      
      const bb = el.getBoundingClientRect();
      const r = { width: el.offsetWidth || bb.width, height: el.offsetHeight || bb.height };
      if (r.width < 8 || r.height < 8) return;
      const o = Object.assign({}, opts);
      if (o.radius == null) {                                    
        const cs = getComputedStyle(el);
        let best = 0;
        for (const raw of [cs.borderTopLeftRadius, cs.borderTopRightRadius, cs.borderBottomLeftRadius, cs.borderBottomRightRadius]) {
          const n = parseFloat(raw);
          if (n > 0) best = Math.max(best, String(raw).indexOf('%') > -1 ? Math.min(r.width, r.height) * n / 100 : n);
        }
        if (best > 0) o.radius = best;           
      }
      const id = filterFor(r.width, r.height, o);
      const blur = opts.blur == null ? 1.2 : opts.blur;
      const base = `blur(${blur}px) saturate(${opts.saturate || 1.5}) brightness(${opts.brightness || 1.06})`;
      const v = id ? `blur(${blur}px) url(#${id}) saturate(${opts.saturate || 1.5}) brightness(${opts.brightness || 1.06})` : base;
      el.style.backdropFilter = v; el.style.webkitBackdropFilter = v;
    };
    appliers.set(el, apply);
    apply();
    if (!watched.has(el) && window.ResizeObserver) {
      let t = null;
      const ro = new ResizeObserver(() => { clearTimeout(el._lgT); el._lgT = setTimeout(apply, 60); });     
      ro.observe(el);
      watched.set(el, ro);
    }
    el.classList.add('lg');
  }

  
  function gc() {
    if (!defs) return;
    const used = new Set();
    document.querySelectorAll('.lg').forEach((el) => { const m = (el.style.backdropFilter || '').match(/#([\w-]+)/); if (m) used.add(m[1]); });
    const rs = document.documentElement.style;          
    for (let i = 0; i < rs.length; i++) { if (rs[i].indexOf('--lg-') === 0) { const m = (rs.getPropertyValue(rs[i]) || '').match(/#([\w-]+)/); if (m) used.add(m[1]); } }
    for (const [key, id] of Array.from(cache)) {
      if (used.has(id)) continue;
      const f = defs.querySelector('#' + id);
      if (f) f.remove();
      cache.delete(key);
    }
  }

  
  function reset() {
    cache.clear();
    if (defs) while (defs.firstChild) defs.removeChild(defs.firstChild);
  }

  
  function suspend(el) { el.style.backdropFilter = 'none'; el.style.webkitBackdropFilter = 'none'; }
  function refresh(el) { const f = appliers.get(el); if (f) f(); }
  function unlens(el) {
    const ro = watched.get(el); if (ro) { ro.disconnect(); watched.delete(el); }
    clearTimeout(el._lgT);          
    appliers.delete(el);
    el.style.backdropFilter = ''; el.style.webkitBackdropFilter = '';
    el.classList.remove('lg');
  }

  
  function defineStatic(name, w, h, o) {
    const id = filterFor(w, h, o);
    if (id) document.documentElement.style.setProperty('--lg-' + name, `url(#${id})`);
    return id;
  }

  
  let pointerBound = false;
  function bindPointerGlow() {
    if (pointerBound) return;
    pointerBound = true;
    let raf = 0, last = null;
    document.addEventListener('pointermove', (e) => {
      last = e;
      if (raf) return;
      raf = requestAnimationFrame(() => {
        raf = 0;
        const el = last.target.closest && last.target.closest('.lg');
        if (!el) return;
        const r = el.getBoundingClientRect();
        el.style.setProperty('--mx', `${last.clientX - r.left}px`);
        el.style.setProperty('--my', `${last.clientY - r.top}px`);
      });
    }, { passive: true });
  }

  
  function stretch(el, axis, ms) {
    if (!el.animate || (document.documentElement.dataset.anim === 'off')) return;
    const k = axis === 'y' ? ['.94 1.14', '1 1'] : ['1.16 .93', '1 1'];
    el.animate([{ scale: '1 1' }, { scale: k[0], offset: 0.42 }, { scale: k[1] }], { duration: ms || 520, easing: 'cubic-bezier(0.34, 1.3, 0.5, 1)' });
  }

  return { supported, filterFor, lens, unlens, suspend, refresh, reset, gc, defineStatic, bindPointerGlow, stretch, displacementMap, sdRoundRect };
})();

if (typeof module !== 'undefined') module.exports = { LG };
