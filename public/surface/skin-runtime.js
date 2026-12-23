/* Step 20: Shared declarative .startskin runtime for Notch & Dock surfaces.
   Pure CSS custom properties + safe DOM-API rendering (zero innerHTML, zero eval). */
(() => {
  'use strict';

  const NS = 'http://www.w3.org/2000/svg';

  const BUILTINS = {
    default: {
      skin_id: 'default',
      name: 'Obsidian Studio',
      builtin: true,
      tokens: {
        accent: '#96afff',
        accent_soft: 'rgba(150, 175, 255, 0.20)',
        surface_bg: '#0b0d14',
        surface_border: 'rgba(255, 255, 255, 0.14)',
        glow: 'rgba(150, 175, 255, 0.36)',
        radius_scale: 1.0,
      },
      builtin_mascot: null,
      builtin_emblem: null,
      wheel_style: 'studio-glass',
      rim_accent: '#96afff',
    },
    'apex-gt': {
      skin_id: 'apex-gt',
      name: 'Apex GT',
      builtin: true,
      tokens: {
        accent: '#ff3b4e',
        accent_soft: 'rgba(255, 59, 78, 0.22)',
        surface_bg: '#121015',
        surface_border: 'rgba(255, 72, 92, 0.36)',
        glow: 'rgba(255, 59, 78, 0.48)',
        radius_scale: 0.92,
      },
      builtin_mascot: 'apex-gt',
      builtin_emblem: 'apex-gt',
      wheel_style: 'alloy-caliper',
      rim_accent: '#ff3b4e',
      label: 'RPM Tachometer',
    },
    'solar-ki': {
      skin_id: 'solar-ki',
      name: 'Solar Ki',
      builtin: true,
      tokens: {
        accent: '#ffb326',
        accent_soft: 'rgba(255, 179, 38, 0.24)',
        surface_bg: '#131022',
        surface_border: 'rgba(255, 190, 64, 0.38)',
        glow: 'rgba(255, 146, 24, 0.52)',
        radius_scale: 1.05,
      },
      builtin_mascot: 'solar-ki',
      builtin_emblem: 'solar-ki',
      wheel_style: 'star-core',
      rim_accent: '#ffb326',
      label: 'Ki Energy Orb',
    },
    'chrono-core': {
      skin_id: 'chrono-core',
      name: 'Chrono Core',
      builtin: true,
      tokens: {
        accent: '#3df58a',
        accent_soft: 'rgba(61, 245, 138, 0.22)',
        surface_bg: '#08140e',
        surface_border: 'rgba(74, 248, 148, 0.36)',
        glow: 'rgba(61, 245, 138, 0.48)',
        radius_scale: 1.0,
      },
      builtin_mascot: 'chrono-core',
      builtin_emblem: 'chrono-core',
      wheel_style: 'chrono-dial',
      rim_accent: '#3df58a',
      label: 'Reactor Core',
    },
    'neon-cyber': {
      skin_id: 'neon-cyber',
      name: 'Neon Cyber',
      builtin: true,
      tokens: {
        accent: '#00f0ff',
        accent_soft: 'rgba(0, 240, 255, 0.24)',
        surface_bg: '#0b0818',
        surface_border: 'rgba(255, 43, 214, 0.42)',
        glow: 'rgba(0, 240, 255, 0.52)',
        radius_scale: 0.96,
      },
      builtin_mascot: 'neon-cyber',
      builtin_emblem: 'neon-cyber',
      wheel_style: 'synth-grid',
      rim_accent: '#ff2bd6',
      label: 'Cyber Visor',
    },
    'nord-frost': {
      skin_id: 'nord-frost',
      name: 'Nord Frost',
      builtin: true,
      tokens: {
        accent: '#88c0d0',
        accent_soft: 'rgba(136, 192, 208, 0.22)',
        surface_bg: '#141923',
        surface_border: 'rgba(136, 192, 208, 0.34)',
        glow: 'rgba(129, 161, 193, 0.42)',
        radius_scale: 1.04,
      },
      builtin_mascot: 'nord-frost',
      builtin_emblem: 'nord-frost',
      wheel_style: 'arctic-ring',
      rim_accent: '#88c0d0',
      label: 'Frost Crystal',
    },
  };

  function svgEl(tag, attrs = {}, children = []) {
    const el = document.createElementNS(NS, tag);
    for (const [k, v] of Object.entries(attrs)) {
      el.setAttribute(k, String(v));
    }
    for (const c of children) el.append(c);
    return el;
  }

  function isSafeColor(val) {
    if (typeof val !== 'string') return false;
    const t = val.trim();
    if (!t || t.length > 64) return false;
    if (/[;{}@<>'"\\]|url\(|expression\(|javascript:/i.test(t)) return false;
    return /^#([0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})$/i.test(t) ||
      /^rgba?\(\s*\d{1,3}\s*,\s*\d{1,3}\s*,\s*\d{1,3}(\s*,\s*(0|1|0?\.\d+))?\s*\)$/i.test(t);
  }

  function isSafeImageDataUrl(val) {
    return typeof val === 'string' && /^data:image\/(png|jpeg|webp);base64,[A-Za-z0-9+/=]+$/.test(val);
  }

  function applyTokens(target, tokens, extras = {}) {
    if (!target) return;
    const pairs = [
      ['--skin-accent', tokens?.accent],
      ['--skin-accent-soft', tokens?.accent_soft],
      ['--skin-surface-bg', tokens?.surface_bg],
      ['--skin-surface-border', tokens?.surface_border],
      ['--skin-glow', tokens?.glow],
      ['--skin-rim-accent', extras.rim_accent],
      ['--skin-card-tint', extras.card_tint],
    ];
    for (const [prop, val] of pairs) {
      if (isSafeColor(val)) target.style.setProperty(prop, val.trim());
      else target.style.removeProperty(prop);
    }
    const rs = Number(tokens?.radius_scale);
    if (Number.isFinite(rs) && rs >= 0.5 && rs <= 2.0) {
      target.style.setProperty('--skin-radius-scale', String(rs));
    } else {
      target.style.removeProperty('--skin-radius-scale');
    }
  }

  function clearTokens(target) {
    if (!target) return;
    for (const prop of [
      '--skin-accent',
      '--skin-accent-soft',
      '--skin-surface-bg',
      '--skin-surface-border',
      '--skin-glow',
      '--skin-radius-scale',
      '--skin-rim-accent',
      '--skin-card-tint',
    ]) {
      target.style.removeProperty(prop);
    }
  }

  function buildNotchMascotSvg(kind) {
    if (kind === 'apex-gt') {
      // Carbon-crimson RPM tachometer + sleek sports-coupe silhouette
      return svgEl('svg', { viewBox: '0 0 108 28', class: 'skin-mascot-svg', 'aria-hidden': 'true' }, [
        svgEl('path', {
          d: 'M12 21 A12 12 0 1 1 36 21',
          fill: 'none',
          stroke: 'rgba(255,255,255,0.22)',
          'stroke-width': '2.2',
          'stroke-linecap': 'round',
        }),
        svgEl('path', {
          d: 'M29 10.5 A12 12 0 0 1 36 21',
          fill: 'none',
          stroke: '#ff3b4e',
          'stroke-width': '2.5',
          'stroke-linecap': 'round',
        }),
        svgEl('line', {
          class: 'sk-rpm-needle',
          x1: '24', y1: '20', x2: '32', y2: '12',
          stroke: '#ff5263', 'stroke-width': '2', 'stroke-linecap': 'round',
        }),
        svgEl('circle', { cx: '24', cy: '20', r: '2.2', fill: '#f5f5f7' }),
        // Sleek sports-coupe silhouette
        svgEl('path', {
          d: 'M46 19 L51 19 L55 13.5 Q62 10.5 74 11 L85 14 L96 15.5 Q99 16.2 98.5 19 L95 19',
          fill: 'none',
          stroke: '#f2f4f8',
          'stroke-width': '1.6',
          'stroke-linecap': 'round',
          'stroke-linejoin': 'round',
        }),
        svgEl('line', {
          x1: '52', y1: '19', x2: '94', y2: '19',
          stroke: '#ff3b4e', 'stroke-width': '1.6', 'stroke-linecap': 'round',
        }),
        svgEl('circle', { cx: '58', cy: '19.5', r: '3.2', fill: '#121015', stroke: '#ff3b4e', 'stroke-width': '1.4' }),
        svgEl('circle', { cx: '87', cy: '19.5', r: '3.2', fill: '#121015', stroke: '#ff3b4e', 'stroke-width': '1.4' }),
      ]);
    }
    if (kind === 'solar-ki') {
      // Pulsing radiant amber-gold Ki energy orb + plasma rings
      return svgEl('svg', { viewBox: '0 0 108 28', class: 'skin-mascot-svg', 'aria-hidden': 'true' }, [
        svgEl('ellipse', {
          class: 'sk-ki-aura',
          cx: '54', cy: '14', rx: '22', ry: '9',
          fill: 'rgba(255, 179, 38, 0.16)',
          stroke: 'rgba(255, 179, 38, 0.55)',
          'stroke-width': '1.1',
        }),
        svgEl('circle', {
          class: 'sk-ki-aura',
          cx: '54', cy: '14', r: '8.5',
          fill: 'rgba(255, 146, 24, 0.35)',
          stroke: '#ffb326',
          'stroke-width': '1.5',
        }),
        svgEl('circle', { cx: '54', cy: '14', r: '4.4', fill: '#fff4cf' }),
        svgEl('path', {
          d: 'M32 14 L41 14 M67 14 L76 14 M54 3 L54 7 M54 21 L54 25',
          stroke: '#ffd166', 'stroke-width': '1.4', 'stroke-linecap': 'round',
        }),
      ]);
    }
    if (kind === 'neon-cyber') {
      // Geometric cyber-visor with electric cyan scanline & hot magenta rails
      return svgEl('svg', { viewBox: '0 0 108 28', class: 'skin-mascot-svg', 'aria-hidden': 'true' }, [
        svgEl('polygon', {
          points: '24,9 84,9 92,14 84,19 24,19 16,14',
          fill: 'rgba(11, 8, 24, 0.88)',
          stroke: '#ff2bd6',
          'stroke-width': '1.5',
          'stroke-linejoin': 'round',
        }),
        svgEl('line', {
          class: 'sk-cyber-scan',
          x1: '26', y1: '14', x2: '82', y2: '14',
          stroke: '#00f0ff', 'stroke-width': '2.2', 'stroke-linecap': 'round',
        }),
        svgEl('polygon', {
          points: '48,11 60,11 63,14 60,17 48,17 45,14',
          fill: 'rgba(0, 240, 255, 0.3)',
          stroke: '#00f0ff',
          'stroke-width': '1.1',
        }),
        svgEl('line', { x1: '8', y1: '14', x2: '14', y2: '14', stroke: '#00f0ff', 'stroke-width': '1.4', 'stroke-linecap': 'round' }),
        svgEl('line', { x1: '94', y1: '14', x2: '100', y2: '14', stroke: '#00f0ff', 'stroke-width': '1.4', 'stroke-linecap': 'round' }),
      ]);
    }
    if (kind === 'nord-frost') {
      // Minimalist crystalline diamond with calm frost facets
      return svgEl('svg', { viewBox: '0 0 108 28', class: 'skin-mascot-svg', 'aria-hidden': 'true' }, [
        svgEl('polygon', {
          class: 'sk-frost-crystal',
          points: '54,4 66,14 54,24 42,14',
          fill: 'rgba(136, 192, 208, 0.22)',
          stroke: '#88c0d0',
          'stroke-width': '1.5',
          'stroke-linejoin': 'round',
        }),
        svgEl('polygon', {
          points: '54,8 60,14 54,20 48,14',
          fill: 'rgba(216, 222, 233, 0.35)',
          stroke: '#d8dee9',
          'stroke-width': '1',
        }),
        svgEl('line', { x1: '28', y1: '14', x2: '38', y2: '14', stroke: 'rgba(136,192,208,0.55)', 'stroke-width': '1.2', 'stroke-linecap': 'round' }),
        svgEl('line', { x1: '70', y1: '14', x2: '80', y2: '14', stroke: 'rgba(136,192,208,0.55)', 'stroke-width': '1.2', 'stroke-linecap': 'round' }),
      ]);
    }
    // chrono-core: Emerald-core hourglass/reactor idle emblem
    return svgEl('svg', { viewBox: '0 0 108 28', class: 'skin-mascot-svg', 'aria-hidden': 'true' }, [
      svgEl('circle', {
        class: 'sk-chrono-ring',
        cx: '54', cy: '14', r: '10.5',
        fill: 'rgba(11, 27, 19, 0.85)',
        stroke: '#3df58a',
        'stroke-width': '1.6',
        'stroke-dasharray': '5 3',
      }),
      svgEl('polygon', {
        points: '47,8 61,8 55.5,14 61,20 47,20 52.5,14',
        fill: '#3df58a',
        stroke: '#c6ffdd',
        'stroke-width': '0.9',
        'stroke-linejoin': 'round',
      }),
      svgEl('line', { x1: '26', y1: '14', x2: '39', y2: '14', stroke: 'rgba(61,245,138,0.5)', 'stroke-width': '1.2', 'stroke-linecap': 'round' }),
      svgEl('line', { x1: '69', y1: '14', x2: '82', y2: '14', stroke: 'rgba(61,245,138,0.5)', 'stroke-width': '1.2', 'stroke-linecap': 'round' }),
    ]);
  }

  function buildDockEmblemSvg(kind) {
    if (kind === 'apex-gt') {
      // Alloy-spoke wheel dial with anodized crimson brake caliper highlight
      const spokes = [0, 60, 120, 180, 240, 300].map(angle =>
        svgEl('line', {
          x1: '50', y1: '50', x2: '50', y2: '16',
          stroke: '#d6dce6', 'stroke-width': '3.4', 'stroke-linecap': 'round',
          transform: `rotate(${angle} 50 50)`,
        })
      );
      return svgEl('svg', { viewBox: '0 0 100 100', class: 'skin-dock-emblem-svg', 'aria-hidden': 'true' }, [
        svgEl('circle', { cx: '50', cy: '50', r: '42', fill: '#121015', stroke: '#464a56', 'stroke-width': '3' }),
        // Anodized crimson caliper arc on right
        svgEl('path', {
          d: 'M78 27 A36 36 0 0 1 78 73',
          fill: 'none', stroke: '#ff3b4e', 'stroke-width': '7.5', 'stroke-linecap': 'round',
        }),
        ...spokes,
        svgEl('circle', { cx: '50', cy: '50', r: '12', fill: '#1a1c23', stroke: '#ff3b4e', 'stroke-width': '2.4' }),
        svgEl('circle', { cx: '50', cy: '50', r: '4.2', fill: '#ff3b4e' }),
      ]);
    }
    if (kind === 'solar-ki') {
      // Luminous golden star-core orb
      return svgEl('svg', { viewBox: '0 0 100 100', class: 'skin-dock-emblem-svg', 'aria-hidden': 'true' }, [
        svgEl('circle', { cx: '50', cy: '50', r: '42', fill: '#1b132e', stroke: '#ffb326', 'stroke-width': '3.2' }),
        svgEl('circle', { cx: '50', cy: '50', r: '31', fill: 'rgba(255, 179, 38, 0.24)', stroke: '#ffd166', 'stroke-width': '1.6' }),
        svgEl('polygon', {
          points: '50,24 56,42 75,42 60,53 66,72 50,60 34,72 40,53 25,42 44,42',
          fill: '#ffb326', stroke: '#fff3c4', 'stroke-width': '1.4', 'stroke-linejoin': 'round',
        }),
        svgEl('circle', { cx: '50', cy: '50', r: '6', fill: '#fff8dc' }),
      ]);
    }
    if (kind === 'neon-cyber') {
      // Synthwave cyber-visor hexagon emblem
      return svgEl('svg', { viewBox: '0 0 100 100', class: 'skin-dock-emblem-svg', 'aria-hidden': 'true' }, [
        svgEl('circle', { cx: '50', cy: '50', r: '42', fill: '#0b0818', stroke: '#ff2bd6', 'stroke-width': '2.8' }),
        svgEl('polygon', {
          points: '50,18 78,34 78,66 50,82 22,66 22,34',
          fill: 'rgba(0, 240, 255, 0.14)',
          stroke: '#00f0ff',
          'stroke-width': '2.2',
          'stroke-linejoin': 'round',
        }),
        svgEl('line', { x1: '28', y1: '50', x2: '72', y2: '50', stroke: '#ff2bd6', 'stroke-width': '3', 'stroke-linecap': 'round' }),
        svgEl('circle', { cx: '50', cy: '50', r: '6', fill: '#00f0ff' }),
      ]);
    }
    if (kind === 'nord-frost') {
      // Minimalist arctic crystalline diamond emblem
      return svgEl('svg', { viewBox: '0 0 100 100', class: 'skin-dock-emblem-svg', 'aria-hidden': 'true' }, [
        svgEl('circle', { cx: '50', cy: '50', r: '42', fill: '#141923', stroke: '#88c0d0', 'stroke-width': '2.6' }),
        svgEl('polygon', {
          points: '50,20 74,50 50,80 26,50',
          fill: 'rgba(136, 192, 208, 0.22)',
          stroke: '#d8dee9',
          'stroke-width': '2',
          'stroke-linejoin': 'round',
        }),
        svgEl('polygon', {
          points: '50,33 63,50 50,67 37,50',
          fill: '#88c0d0',
        }),
      ]);
    }
    // chrono-core: Signature emerald-core sci-fi dial
    const ticks = [0, 60, 120, 180, 240, 300].map(angle =>
      svgEl('line', {
        x1: '50', y1: '11', x2: '50', y2: '18',
        stroke: '#3df58a', 'stroke-width': '3.2', 'stroke-linecap': 'round',
        transform: `rotate(${angle} 50 50)`,
      })
    );
    return svgEl('svg', { viewBox: '0 0 100 100', class: 'skin-dock-emblem-svg', 'aria-hidden': 'true' }, [
      svgEl('circle', { cx: '50', cy: '50', r: '43', fill: '#07140d', stroke: '#3df58a', 'stroke-width': '2.8' }),
      ...ticks,
      svgEl('circle', { cx: '50', cy: '50', r: '27', fill: '#0d2618', stroke: 'rgba(61, 245, 138, 0.55)', 'stroke-width': '1.8' }),
      svgEl('polygon', {
        points: '34,31 66,31 53,50 66,69 34,69 47,50',
        fill: '#3df58a', stroke: '#d8ffe7', 'stroke-width': '1.5', 'stroke-linejoin': 'round',
      }),
    ]);
  }

  function resolveFallback(surface, skinId) {
    const base = BUILTINS[skinId] || BUILTINS.default;
    return { surface, ...base };
  }

  function mount(surface, opts = {}) {
    const native = !!window.__TAURI__?.core?.invoke;
    const root = opts.root || document.documentElement;
    const tokenTargets = opts.tokenTargets || [root];
    const mascotHost = opts.mascotHost || null;
    const emblemHost = opts.emblemHost || null;
    const backdropHost = opts.backdropHost || null;
    const wheelHost = opts.wheelHost || null;
    const orbEl = opts.orbEl || null;

    let currentResolved = resolveFallback(surface, 'default');
    let lottiePlayer = null;
    let backdropImg = null;
    let unlisten = null;
    let dead = false;
    let quiet = false;
    let lastRequestedId = 'default';

    function destroyLottie() {
      if (lottiePlayer) {
        try { lottiePlayer.destroy(); } catch {}
        lottiePlayer = null;
      }
    }

    function clearBackdrop() {
      if (backdropImg) {
        backdropImg.remove();
        backdropImg = null;
      }
    }

    function render(resolved) {
      if (dead || !resolved) return;
      currentResolved = resolved;
      const skinId = resolved.skin_id || 'default';
      const isDefault = skinId === 'default';

      if (isDefault) {
        delete root.dataset.skinPack;
        for (const el of tokenTargets) {
          delete el.dataset.skinPack;
          clearTokens(el);
        }
        if (wheelHost) {
          delete wheelHost.dataset.skinPack;
          delete wheelHost.dataset.skinWheelStyle;
          clearTokens(wheelHost);
        }
        clearBackdrop();
        destroyLottie();
        if (mascotHost) mascotHost.replaceChildren();
        if (surface === 'notch') delete root.dataset.skinMascot;
        if (emblemHost) emblemHost.replaceChildren();
        if (orbEl) delete orbEl.dataset.skinEmblem;
        opts.onApplied?.(resolved);
        return;
      }

      root.dataset.skinPack = skinId;
      for (const el of tokenTargets) {
        el.dataset.skinPack = skinId;
        applyTokens(el, resolved.tokens, {
          rim_accent: resolved.rim_accent,
          card_tint: resolved.card_tint,
        });
      }

      if (backdropHost) {
        clearBackdrop();
        if (isSafeImageDataUrl(resolved.backdrop_data_url)) {
          backdropImg = document.createElement('img');
          backdropImg.className = 'skin-backdrop-img';
          backdropImg.alt = '';
          backdropImg.src = resolved.backdrop_data_url;
          backdropHost.append(backdropImg);
        }
      }

      if (surface === 'notch' && mascotHost) {
        destroyLottie();
        mascotHost.replaceChildren();
        let hasMascot = false;
        if (resolved.mascot_kind === 'lottie' && resolved.mascot_lottie && window.lottie) {
          const holder = document.createElement('div');
          holder.className = 'skin-mascot-lottie';
          mascotHost.append(holder);
          lottiePlayer = window.lottie.loadAnimation({
            container: holder,
            renderer: 'svg',
            loop: true,
            autoplay: !quiet,
            animationData: structuredClone(resolved.mascot_lottie),
          });
          if (quiet) lottiePlayer.goToAndStop(0, true);
          hasMascot = true;
        } else if (resolved.mascot_kind === 'image' && isSafeImageDataUrl(resolved.mascot_data_url)) {
          const img = document.createElement('img');
          img.className = 'skin-mascot-img';
          img.alt = '';
          img.src = resolved.mascot_data_url;
          mascotHost.append(img);
          hasMascot = true;
        } else if (resolved.builtin_mascot) {
          mascotHost.append(buildNotchMascotSvg(resolved.builtin_mascot));
          hasMascot = true;
        }
        if (hasMascot) root.dataset.skinMascot = 'true';
        else delete root.dataset.skinMascot;
      }

      if (surface === 'dock') {
        if (wheelHost) {
          wheelHost.dataset.skinPack = skinId;
          if (resolved.wheel_style) wheelHost.dataset.skinWheelStyle = resolved.wheel_style;
          else delete wheelHost.dataset.skinWheelStyle;
          applyTokens(wheelHost, resolved.tokens, { rim_accent: resolved.rim_accent });
        }
        if (emblemHost && orbEl) {
          emblemHost.replaceChildren();
          let hasEmblem = false;
          if (isSafeImageDataUrl(resolved.center_data_url)) {
            const img = document.createElement('img');
            img.className = 'skin-dock-emblem-img';
            img.alt = '';
            img.src = resolved.center_data_url;
            emblemHost.append(img);
            hasEmblem = true;
          } else if (resolved.builtin_emblem) {
            emblemHost.append(buildDockEmblemSvg(resolved.builtin_emblem));
            hasEmblem = true;
          }
          if (hasEmblem) orbEl.dataset.skinEmblem = 'true';
          else delete orbEl.dataset.skinEmblem;
        }
      }

      opts.onApplied?.(resolved);
    }

    let revision=0;
    async function refresh(skinIdHint) {
      const request=++revision;
      if (dead) return;
      if (typeof skinIdHint === 'string' && skinIdHint.trim()) {
        lastRequestedId = skinIdHint.trim();
      }
      if (native) {
        try {
          const resolved = await window.__TAURI__.core.invoke('skins_resolved_surface', { surface });
          if (!dead && resolved && typeof resolved === 'object' && resolved.skin_id) {
            if (request !== revision) return;
            if (surface === 'notch' && resolved.mascot_kind === 'lottie' && resolved.mascot_lottie && !window.lottie) {
              await window.NotchPets.loadPlayer();
            }
            if (!dead && request === revision) render(resolved);
            return;
          }
        } catch {
          // Fall back to built-in resolver if mock/preview host doesn't implement skins_resolved_surface
        }
      }
      if (!dead && request === revision) render(resolveFallback(surface, lastRequestedId));
    }

    function syncFromSettings(settings, isQuiet = false) {
      quiet = Boolean(isQuiet);
      if (lottiePlayer) {
        if (quiet) lottiePlayer.pause();
        else lottiePlayer.play();
      }
      const nextId = settings?.skin_slots?.[surface] || 'default';
      if (nextId !== lastRequestedId || currentResolved.skin_id !== nextId) {
        lastRequestedId = nextId;
        void refresh(nextId);
      }
    }

    if (native && window.__TAURI__?.event?.listen) {
      void window.__TAURI__.event
        .listen('skins:updated', e => {
          if (dead) return;
          const nextId = e?.payload?.[surface] || lastRequestedId;
          void refresh(nextId);
        })
        .then(stop => {
          if (dead) stop();
          else unlisten = stop;
        })
        .catch(() => {});
    }

    return {
      syncFromSettings,
      refresh,
      current: () => currentResolved,
      destroy() {
        dead = true;
        destroyLottie();
        clearBackdrop();
        if (unlisten) {
          try { unlisten(); } catch {}
          unlisten = null;
        }
      },
    };
  }

  window.SkinRuntime = Object.freeze({ mount, builtins: Object.freeze(BUILTINS) });
})();
