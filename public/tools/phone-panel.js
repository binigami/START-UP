/* Living-Glass Phone Bridge HUD + NotchPixel-grade collapsed notification/clipboard peek. */
(() => {
  'use strict';

  const FALLBACK_QR_SVG =
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 29 29" shape-rendering="crispEdges" role="img" aria-label="Phone pairing QR code">' +
    '<rect width="29" height="29" rx="2" fill="#ffffff"/>' +
    '<path fill="#0b0e16" d="M2,2h7v7h-7zM3,3v5h5v-5zM4,4h3v3h-3zM20,2h7v7h-7zM21,3v5h5v-5zM22,4h3v3h-3zM2,20h7v7h-7zM3,21v5h5v-5zM4,22h3v3h-3z' +
    'M11,2h2v2h-2zM15,2h3v1h-3zM12,5h2v2h-2zM16,5h2v3h-2zM10,8h4v2h-4zM2,11h3v2h-3zM7,11h2v3h-2zM11,11h3v3h-3zM16,11h2v2h-2zM20,11h4v2h-4z' +
    'M25,11h2v3h-2zM3,15h3v2h-3zM8,15h4v2h-4zM14,15h3v3h-3zM19,15h2v2h-2zM23,15h4v2h-4zM11,19h2v3h-2zM15,19h4v2h-4zM21,19h3v2h-3zM12,23h3v4h-3zM17,22h2v5h-2zM21,23h6v2h-6zM23,26h4v1h-4z"/>' +
    '</svg>';

  const SAFE_ICON_RE = /^data:image\/(png|webp);base64,[A-Za-z0-9+/=]+$/;
  const SAFE_HEX_RE = /^#[0-9a-fA-F]{6}$/;
  const PEEK_DURATION_MS = 5500;

  const el = (tag, cls, text) => {
    const n = document.createElement(tag);
    if (cls) n.className = cls;
    if (text != null) n.textContent = text;
    return n;
  };

  function navIcon(name) {
    return window.MediaHUD?.icon ? window.MediaHUD.icon(name) : el('span', '', name[0].toUpperCase());
  }

  function safeIconUrl(raw) {
    if (typeof raw !== 'string' || raw.length > 24576) return null;
    const s = raw.trim();
    return SAFE_ICON_RE.test(s) ? s : null;
  }

  function safeAccentHex(raw) {
    if (typeof raw !== 'string') return null;
    const s = raw.trim();
    return SAFE_HEX_RE.test(s) ? s : null;
  }

  function formatRelTime(ts) {
    if (!ts) return 'now';
    const sec = Math.max(0, Math.floor(Date.now() / 1000) - Number(ts));
    if (sec < 45) return 'now';
    if (sec < 3600) return `${Math.floor(sec / 60)}m`;
    if (sec < 86400) return `${Math.floor(sec / 3600)}h`;
    return `${Math.floor(sec / 86400)}d`;
  }

  function mountSafeSvg(container, svgText) {
    container.replaceChildren();
    const raw = typeof svgText === 'string' && svgText.trim().startsWith('<svg') ? svgText : FALLBACK_QR_SVG;
    try {
      const parsed = new DOMParser().parseFromString(raw, 'image/svg+xml');
      const svg = parsed.documentElement;
      if (!svg || svg.tagName.toLowerCase() !== 'svg' || parsed.querySelector('parsererror')) {
        throw new Error('invalid svg');
      }
      const clean = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
      for (const attr of ['viewBox', 'shape-rendering', 'role', 'aria-label']) {
        if (svg.hasAttribute(attr)) clean.setAttribute(attr, svg.getAttribute(attr));
      }
      clean.setAttribute('class', 'ph-qr-svg');
      for (const child of svg.children) {
        const tag = child.tagName.toLowerCase();
        if (tag !== 'rect' && tag !== 'path') continue;
        const copy = document.createElementNS('http://www.w3.org/2000/svg', tag);
        for (const a of ['width', 'height', 'x', 'y', 'rx', 'ry', 'fill', 'd']) {
          if (child.hasAttribute(a)) copy.setAttribute(a, child.getAttribute(a));
        }
        clean.append(copy);
      }
      container.append(clean);
    } catch {
      container.append(el('span', 'ph-qr-err', 'QR unavailable'));
    }
  }

  function makeBatteryRing(pct, charging) {
    const clamped = Math.max(0, Math.min(100, Math.round(Number(pct) || 0)));
    const wrap = el('div', 'ph-batt-ring');
    wrap.dataset.charging = String(!!charging);
    wrap.dataset.low = String(clamped <= 20 && !charging);
    wrap.title = `Battery ${clamped}%${charging ? ' (Charging)' : ''}`;

    const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    svg.setAttribute('viewBox', '0 0 24 24');
    svg.setAttribute('class', 'ph-batt-svg');
    svg.setAttribute('aria-hidden', 'true');

    const r = 9;
    const circ = 2 * Math.PI * r;
    const track = document.createElementNS('http://www.w3.org/2000/svg', 'circle');
    track.setAttribute('cx', '12');
    track.setAttribute('cy', '12');
    track.setAttribute('r', String(r));
    track.setAttribute('class', 'ph-batt-track');

    const arc = document.createElementNS('http://www.w3.org/2000/svg', 'circle');
    arc.setAttribute('cx', '12');
    arc.setAttribute('cy', '12');
    arc.setAttribute('r', String(r));
    arc.setAttribute('class', 'ph-batt-arc');
    arc.setAttribute('stroke-dasharray', circ.toFixed(2));
    arc.setAttribute('stroke-dashoffset', (circ * (1 - clamped / 100)).toFixed(2));

    svg.append(track, arc);
    const label = el('span', 'ph-battery', `${charging ? '⚡' : ''}${clamped}%`);
    wrap.append(svg, label);
    return wrap;
  }

  function makeAppIconBadge(appName, iconB64, accentHex, sizeClass = '') {
    const wrap = el('div', `ph-app-icon ${sizeClass}`.trim());
    const accent = safeAccentHex(accentHex);
    if (accent) wrap.style.setProperty('--app-accent', accent);
    const url = safeIconUrl(iconB64);
    if (url) {
      const img = el('img', 'ph-app-img');
      img.alt = appName || 'App';
      img.src = url;
      wrap.append(img);
    } else {
      const letter = (appName || 'P').trim().charAt(0).toUpperCase() || 'P';
      wrap.append(el('span', 'ph-app-glyph', letter));
    }
    return wrap;
  }

  function mount(host, getSettings, hooks = {}) {
    const root = el('section', 'ph-panel');
    root.hidden = true;
    root.dataset.shellNoDrag = '';
    root.setAttribute('aria-label', 'Phone bridge');
    host.append(root);

    const native = window.__TAURI__;
    const ac = new AbortController();
    const signal = ac.signal;
    let active = false;
    let dead = false;
    let subtab = 'notifications'; // 'notifications' | 'gallery'
    let qrEnlarged = false;
    let photoSaveState = new Map(); // id -> 'saving' | 'saved'
    let clipStatusText = '';
    let clipStatusTimer = null;
    let toastTimer = null;
    let peekTimer = null;
    let peekRemainingMs = 0;
    let peekStartedAt = 0;
    let peekPaused = false;
    let otpTickTimer = null;
    let unlisteners = [];

    let state = {
      enabled: true,
      connection: { status: 'unpaired' },
      transports: { wifi_ready: true, bt_ready: false, usb_ready: false, active: 'none' },
      bt_verified: false,
      paired: null,
      notifications: [],
      gallery: [],
      gallery_has_more: false,
      last_clipboard: null,
      qr_svg: FALLBACK_QR_SVG,
      manual_code: 'STARTUP-PAIR-PREVIEW',
      otp: null,
      pc_name: 'This PC',
      port: 47821,
      adb_port: 47822,
    };

    const isQuiet = () => {
      const s = getSettings?.() || {};
      const mode = s.reduce_motion_mode ?? document.documentElement.dataset.motionMode;
      return (
        mode === 'on' ||
        s.motion_profile === 'battery' ||
        document.documentElement.dataset.quiet === 'true' ||
        document.documentElement.dataset.coreReduced === 'true' ||
        (mode !== 'off' && matchMedia('(prefers-reduced-motion: reduce)').matches)
      );
    };

    function bindSpotlight(node) {
      node.addEventListener('pointermove', e => {
        const r = node.getBoundingClientRect();
        node.style.setProperty('--mx', `${(e.clientX - r.left).toFixed(1)}px`);
        node.style.setProperty('--my', `${(e.clientY - r.top).toFixed(1)}px`);
      }, { passive: true });
    }

    function flash(msg) {
      clearTimeout(toastTimer);
      root.querySelector('.ph-toast')?.remove();
      const t = el('span', 'ph-toast', String(msg));
      t.setAttribute('role', 'status');
      root.append(t);
      toastTimer = setTimeout(() => t.remove(), 2400);
    }

    function setClipStatus(msg) {
      clearTimeout(clipStatusTimer);
      clipStatusText = msg;
      if (active) render();
      clipStatusTimer = setTimeout(() => {
        clipStatusText = '';
        if (active) render();
      }, 3200);
    }

    function syncIslandMode() {
      if (!active) {
        hooks.onModeChange?.(null);
        return;
      }
      const status = state.connection?.status || 'unpaired';
      if (status === 'unpaired') {
        hooks.onModeChange?.(qrEnlarged ? 'qr-large' : 'pairing');
      } else if (status === 'connected') {
        hooks.onModeChange?.('connected');
      } else {
        hooks.onModeChange?.(null);
      }
    }

    function clearPeek() {
      clearTimeout(peekTimer);
      peekTimer = null;
      peekRemainingMs = 0;
      peekPaused = false;
      const opener = document.getElementById('bar-opener');
      if (opener) {
        opener.querySelector('.ph-peek')?.remove();
        delete opener.dataset.phonePeek;
      }
      hooks.onPeekChange?.(false);
    }

    function schedulePeekDismiss(ms) {
      clearTimeout(peekTimer);
      peekRemainingMs = Math.max(800, ms);
      peekStartedAt = Date.now();
      peekTimer = setTimeout(() => clearPeek(), peekRemainingMs);
    }

    function peekHover(inside) {
      const opener = document.getElementById('bar-opener');
      if (!opener || opener.dataset.phonePeek !== 'true') return;
      if (inside) {
        if (!peekPaused && peekTimer) {
          peekPaused = true;
          const elapsed = Date.now() - peekStartedAt;
          peekRemainingMs = Math.max(1200, peekRemainingMs - elapsed);
          clearTimeout(peekTimer);
          peekTimer = null;
        }
      } else if (peekPaused) {
        peekPaused = false;
        schedulePeekDismiss(peekRemainingMs || 2200);
      }
    }

    function showPeek({ app, title, text, timestamp, id, icon_b64, accent_hex, isClipboard, canCopy }) {
      const s = getSettings?.() || {};
      if (s.phone_bridge_enabled === false) return;
      const island = document.getElementById('island');
      const opener = document.getElementById('bar-opener');
      if (!island || !opener || island.dataset.s !== 'idle') return;
      clearPeek();

      opener.dataset.phonePeek = 'true';
      hooks.onPeekChange?.(true);

      const peek = el('div', 'ph-peek');
      peek.dataset.shellNoDrag = '';
      peek.dataset.peekKind = isClipboard ? 'clipboard' : 'notification';
      const accent = safeAccentHex(accent_hex);
      if (accent) peek.style.setProperty('--peek-accent', accent);
      bindSpotlight(peek);

      const iconWrap = makeAppIconBadge(app || (isClipboard ? '📋' : 'Phone'), icon_b64, accent_hex, 'ph-peek-icon');

      const body = el('div', 'ph-peek-copy');
      const headRow = el('div', 'ph-peek-head');
      headRow.append(
        el('strong', 'ph-peek-title', title || app || 'Phone'),
        el('span', 'ph-peek-meta', `${app || 'Phone'} · ${formatRelTime(timestamp)}`)
      );
      const msgEl = el('span', 'ph-peek-sub', text || '');
      body.append(headRow, msgEl);

      body.onclick = e => {
        e.stopPropagation();
        clearPeek();
        subtab = 'notifications';
        hooks.onOpenFromPeek?.();
      };

      const rightCol = el('div', 'ph-peek-actions');
      if (canCopy) {
        const copyBtn = el('button', 'ph-peek-copy-btn', 'Copy');
        copyBtn.type = 'button';
        copyBtn.onclick = e => {
          e.stopPropagation();
          void dispatch('copy_phone_clipboard');
          clearPeek();
        };
        rightCol.append(copyBtn);
      }
      const dismiss = el('button', 'ph-peek-close', '×');
      dismiss.type = 'button';
      dismiss.setAttribute('aria-label', 'Dismiss notification');
      dismiss.onclick = e => {
        e.stopPropagation();
        clearPeek();
        if (id) void dispatch('dismiss_notification', { id });
      };
      rightCol.append(dismiss);

      peek.addEventListener('pointerenter', () => peekHover(true));
      peek.addEventListener('pointerleave', () => peekHover(false));

      peek.append(iconWrap, body, rightCol);
      opener.append(peek);
      window.LivingGlass?.sweep?.(island);
      schedulePeekDismiss(PEEK_DURATION_MS);
    }

    function updateOtpTicker() {
      clearInterval(otpTickTimer);
      otpTickTimer = null;
      if (!active || !state.otp?.expires_at) return;
      otpTickTimer = setInterval(() => {
        const left = Math.max(0, Number(state.otp?.expires_at || 0) - Math.floor(Date.now() / 1000));
        const badge = root.querySelector('.ph-otp-ttl');
        if (badge) badge.textContent = left > 0 ? `${left}s` : 'Expired';
        if (left <= 0) {
          clearInterval(otpTickTimer);
          otpTickTimer = null;
        }
      }, 1000);
    }

    function applySnapshot(next) {
      if (!next || typeof next !== 'object') return;
      const redactedBroadcast =
        next.connection?.status === 'unpaired' &&
        !next.qr_svg &&
        !next.manual_code &&
        next.otp == null;
      state = {
        ...state,
        ...next,
        qr_svg: redactedBroadcast ? state.qr_svg : (next.qr_svg ?? state.qr_svg),
        manual_code: redactedBroadcast ? state.manual_code : (next.manual_code ?? state.manual_code),
        otp: redactedBroadcast ? state.otp : next.otp,
        transports: next.transports || state.transports,
        notifications: Array.isArray(next.notifications) ? next.notifications : state.notifications,
        gallery: Array.isArray(next.gallery) ? next.gallery : state.gallery,
        gallery_has_more: typeof next.gallery_has_more === 'boolean' ? next.gallery_has_more : state.gallery_has_more,
      };
      if (state.connection?.status !== 'unpaired') qrEnlarged = false;
      if (state.connection?.status === 'unpaired') photoSaveState.clear();
      if (active) {
        syncIslandMode();
        render();
      }
    }

    function handleGallerySaveResult(res) {
      if (!res || !res.id) return;
      if (res.ok) {
        photoSaveState.set(res.id, 'saved');
        if (active) render();
        flash('Saved to File Shelf ✓');
      } else {
        photoSaveState.delete(res.id);
        if (active) render();
        flash(res.reason || 'Failed to save photo');
      }
    }

    async function dispatch(action, extra = {}) {
      const phoneName = state.connection?.phone_name || state.paired?.phone_name || 'Phone';
      if (native?.core?.invoke) {
        if (action === 'save_to_shelf' && extra.id) {
          photoSaveState.set(extra.id, 'saving');
          if (active) render();
        }
        try {
          const snap = await native.core.invoke('phone_bridge_action', {
            action,
            id: extra.id ?? null,
            text: extra.text ?? null,
            offset: extra.offset ?? null,
          });
          applySnapshot(snap);
          if (action === 'send_clipboard') {
            const snippet = (snap?.last_clipboard?.text || '').trim().slice(0, 32);
            setClipStatus(`Sent to ${phoneName} ✓${snippet ? ` · ${snippet}` : ''}`);
          } else if (action === 'copy_phone_clipboard') {
            setClipStatus('Copied to PC clipboard ✓');
          } else if (action === 'reconnect') {
            flash('Trying Wi-Fi → BT → USB…');
          } else if (action === 'verify_bt') {
            flash('Checked Bluetooth backup');
          }
        } catch (err) {
          if (action === 'save_to_shelf' && extra.id) {
            photoSaveState.delete(extra.id);
            if (active) render();
          }
          const msg = typeof err === 'string' ? err : err?.message || 'Action failed';
          if (action === 'send_clipboard') setClipStatus(msg);
          else flash(msg);
        }
        return;
      }

      // Browser preview / test fallback
      if (action === 'dismiss_notification' && extra.id) {
        state = {
          ...state,
          notifications: state.notifications.filter(n => n.id !== extra.id),
        };
        render();
      } else if (action === 'generate_otp') {
        const code = String(Math.floor(100000 + Math.random() * 900000));
        state = {
          ...state,
          otp: {
            code,
            formatted: `${code.slice(0, 3)} ${code.slice(3)}`,
            expires_at: Math.floor(Date.now() / 1000) + 120,
          },
        };
        render();
      } else if (action === 'send_clipboard') {
        setClipStatus(`Sent to ${phoneName} ✓`);
      } else if (action === 'copy_phone_clipboard') {
        setClipStatus('Copied to PC clipboard ✓');
      } else if (action === 'save_to_shelf' && extra.id) {
        photoSaveState.set(extra.id, 'saving');
        render();
      } else if (action === 'load_more_gallery') {
        flash('Loading more photos…');
      } else if (action === 'reconnect') {
        flash('Retrying Wi-Fi, BT, USB…');
      } else if (action === 'regenerate_pairing') {
        state = { ...state, otp: null };
        render();
        flash('Pairing QR refreshed');
      }
    }

    function renderTierStrip() {
      const t = state.transports || { wifi_ready: false, bt_ready: false, usb_ready: false, active: 'none' };
      const conn = state.connection || {};
      const activeKind = conn.status === 'connected' ? (conn.transport || t.active) : 'none';
      const strip = el('div', 'ph-tier-strip');
      strip.setAttribute('aria-label', 'Transport link status');
      for (const [key, label, ready] of [
        ['wifi', 'Wi-Fi', !!t.wifi_ready],
        ['bluetooth', 'BT', !!t.bt_ready || !!state.bt_verified],
        ['usb', 'USB', !!t.usb_ready],
      ]) {
        const stateTag = activeKind === key ? 'active' : ready ? 'ready' : 'off';
        const pill = el('span', 'ph-tier-dot');
        pill.dataset.tier = key;
        pill.dataset.state = stateTag;
        pill.title =
          stateTag === 'active'
            ? `${label}: Active link`
            : stateTag === 'ready'
              ? `${label}: Armed backup`
              : `${label}: Unavailable`;
        pill.append(el('i', 'ph-dot-pip'), el('span', '', label));
        strip.append(pill);
      }
      return strip;
    }

    function render() {
      if (!active) return;
      const s = getSettings?.() || {};
      const quiet = isQuiet();
      const conn = state.connection || { status: 'unpaired' };
      root.dataset.quiet = String(quiet);
      root.dataset.status = conn.status || 'unpaired';
      root.replaceChildren();

      // Clean icon-only top navigation strip (ZERO duplicate transport badges)
      const strip = el('nav', 'ph-strip');
      strip.setAttribute('aria-label', 'Phone bridge navigation');
      const addTab = (glyph, label, fn, current = false) => {
        const b = el('button');
        b.type = 'button';
        b.title = label;
        b.setAttribute('aria-label', label);
        if (current) b.setAttribute('aria-current', 'page');
        b.append(navIcon(glyph));
        b.onclick = fn;
        strip.append(b);
      };
      addTab('grid', 'Quick menu', () => back());
      if (s.media_enabled !== false) addTab('music', 'Media', () => hooks.onTab?.('media'));
      if (s.shelf_enabled !== false) addTab('shelf', 'Shelf', () => hooks.onTab?.('shelf'));
      if (s.clipboard_enabled !== false) addTab('clipboard', 'Clipboard', () => hooks.onTab?.('clipboard'));
      if (s.focus_enabled !== false) addTab('focus', 'Focus', () => hooks.onTab?.('focus'));
      addTab('phone', 'Phone', () => {}, true);
      addTab('settings', 'Settings', () => hooks.onSettings?.());
      root.append(strip);

      if (s.phone_bridge_enabled === false) {
        const msg = el('div', 'ph-empty-card');
        msg.append(el('span', '', 'Phone Bridge is turned off in Settings.'));
        const btn = el('button', 'ph-btn', 'Open Settings');
        btn.type = 'button';
        btn.onclick = () => hooks.onSettings?.();
        msg.append(btn);
        root.append(msg);
        return;
      }

      if (conn.status === 'unpaired') {
        if (qrEnlarged) {
          const large = el('div', 'ph-qr-enlarged');
          const qrBox = el('div', 'ph-qr-frame ph-qr-frame-lg');
          qrBox.dataset.phoneQr = 'true';
          mountSafeSvg(qrBox, state.qr_svg);
          const bar = el('div', 'ph-qr-lg-bar');
          const backBtn = el('button', 'ph-btn ph-btn-sm', 'Done');
          backBtn.type = 'button';
          backBtn.dataset.phoneAction = 'toggle_enlarge_qr';
          backBtn.onclick = () => {
            qrEnlarged = false;
            syncIslandMode();
            render();
          };
          const setBtn = el('button', 'ph-btn ph-btn-sm', 'Open in Settings');
          setBtn.type = 'button';
          setBtn.onclick = () => hooks.onSettings?.();
          bar.append(el('span', 'ph-qr-lg-hint', `Scan with Start Up Companion · ${state.pc_name}`), backBtn, setBtn);
          large.append(qrBox, bar);
          root.append(large);
          return;
        }

        const stage = el('div', 'ph-pair-stage');
        const qrCol = el('div', 'ph-qr-col');
        const qrFrame = el('div', 'ph-qr-frame');
        qrFrame.dataset.phoneQr = 'true';
        mountSafeSvg(qrFrame, state.qr_svg);

        const enlargeBtn = el('button', 'ph-qr-enlarge-btn', 'Enlarge QR');
        enlargeBtn.type = 'button';
        enlargeBtn.dataset.phoneAction = 'toggle_enlarge_qr';
        enlargeBtn.onclick = () => {
          qrEnlarged = true;
          syncIslandMode();
          render();
        };
        qrCol.append(qrFrame, enlargeBtn);

        const copy = el('div', 'ph-pair-copy');
        copy.append(
          el('strong', 'ph-pair-title', 'Pair Android Companion'),
          el('p', 'ph-pair-desc', 'Scan QR or enter a 6-digit code over Wi-Fi, Hotspot, or Bluetooth.')
        );

        // 6-Digit Manual OTP block
        const otpBox = el('div', 'ph-otp-box');
        bindSpotlight(otpBox);
        if (state.otp && state.otp.formatted) {
          const ttl = Math.max(0, Number(state.otp.expires_at || 0) - Math.floor(Date.now() / 1000));
          const row = el('div', 'ph-otp-row');
          const digits = el('span', 'ph-otp-digits', state.otp.formatted);
          digits.dataset.phoneOtp = 'true';
          const ttlEl = el('span', 'ph-otp-ttl', `${ttl}s`);
          row.append(digits, ttlEl);
          const regenOtp = el('button', 'ph-btn ph-btn-sm', 'New Code');
          regenOtp.type = 'button';
          regenOtp.dataset.phoneAction = 'generate_otp';
          regenOtp.onclick = () => void dispatch('generate_otp');
          otpBox.append(row, regenOtp);
        } else {
          const otpLabel = el('span', 'ph-otp-hint', 'Or pair with 6-digit code');
          const showOtpBtn = el('button', 'ph-btn ph-btn-primary ph-btn-sm', 'Show Code');
          showOtpBtn.type = 'button';
          showOtpBtn.dataset.phoneAction = 'generate_otp';
          showOtpBtn.onclick = () => void dispatch('generate_otp');
          otpBox.append(otpLabel, showOtpBtn);
        }
        copy.append(otpBox);

        // Wi-Fi / BT readiness checklist + Refresh
        const foot = el('div', 'ph-pair-foot');
        const t = state.transports || {};
        const checks = el('div', 'ph-ready-checks');
        const wPill = el('span', 'ph-ready-pill', t.wifi_ready ? 'Wi-Fi Ready' : 'Wi-Fi Off');
        wPill.dataset.ready = String(!!t.wifi_ready);
        const bPill = el('span', 'ph-ready-pill', t.bt_ready ? 'BT Ready' : 'BT Off');
        bPill.dataset.ready = String(!!t.bt_ready);
        checks.append(wPill, bPill);

        const refreshBtn = el('button', 'ph-btn ph-btn-sm', 'Refresh');
        refreshBtn.type = 'button';
        refreshBtn.dataset.phoneAction = 'regenerate_pairing';
        refreshBtn.onclick = () => void dispatch('regenerate_pairing');
        foot.append(checks, refreshBtn);
        copy.append(foot);

        stage.append(qrCol, copy);
        root.append(stage);
        updateOtpTicker();
        return;
      }

      if (conn.status === 'connecting') {
        const card = el('div', 'ph-card ph-disc-card');
        bindSpotlight(card);
        card.append(
          el('strong', 'ph-disc-title', 'Connecting to phone…'),
          el('span', 'ph-disc-sub', 'Trying Wi-Fi → Bluetooth → USB')
        );
        root.append(card);
        return;
      }

      if (conn.status === 'disconnected') {
        const tried = conn.tried || {};
        const card = el('div', 'ph-card ph-disc-card');
        bindSpotlight(card);
        card.append(
          el('strong', 'ph-disc-title', conn.reason || 'Phone disconnected — no way to reach phone')
        );
        const pills = el('div', 'ph-tried-row');
        for (const [label, detail] of [
          ['Wi-Fi', tried.wifi || 'Unavailable'],
          ['BT', tried.bluetooth || 'Unavailable'],
          ['USB', tried.usb || 'Unavailable'],
        ]) {
          const p = el('span', 'ph-tried-pill', label);
          p.title = `${label}: ${detail}`;
          pills.append(p);
        }
        const retry = el('button', 'ph-btn ph-btn-primary', 'Reconnect');
        retry.type = 'button';
        retry.dataset.phoneAction = 'reconnect';
        retry.onclick = () => void dispatch('reconnect');
        const row = el('div', 'ph-disc-foot');
        row.append(pills, retry);
        card.append(row);
        root.append(card);
        return;
      }

      // Connected View — Studio-Hardware Split Layout
      const body = el('div', 'ph-conn-stage');
      const phoneName = conn.phone_name || state.paired?.phone_name || 'Phone';

      // 1. Compact Header Bar
      const head = el('div', 'ph-conn-head');
      const idCol = el('div', 'ph-conn-id');
      const phoneGlyph = el('span', 'ph-phone-glyph');
      phoneGlyph.append(navIcon('phone'));
      const name = el('strong', 'ph-device-name', phoneName);
      idCol.append(phoneGlyph, name);

      const statusCol = el('div', 'ph-conn-status');
      statusCol.append(
        renderTierStrip(),
        makeBatteryRing(conn.battery_pct, conn.charging)
      );
      head.append(idCol, statusCol);
      body.append(head);

      // 2. Live Clipboard Strip (Always Useful, Kills Empty Void)
      const clipBar = el('div', 'ph-clip-bar');
      clipBar.dataset.phoneClipboardBar = 'true';
      bindSpotlight(clipBar);

      const clipMeta = el('div', 'ph-clip-meta');
      if (clipStatusText) {
        const tag = el('span', 'ph-clip-tag ph-clip-tag-ok', 'Synced');
        const txt = el('span', 'ph-clip-text', clipStatusText);
        clipMeta.append(tag, txt);
      } else if (state.last_clipboard?.text) {
        const dir = state.last_clipboard.direction === 'from_pc' ? 'From PC' : 'From Phone';
        const tag = el('span', 'ph-clip-tag', dir);
        const txt = el('span', 'ph-clip-text', state.last_clipboard.text.replace(/\s+/g, ' ').trim());
        txt.title = state.last_clipboard.text.slice(0, 240);
        clipMeta.append(tag, txt);
      } else {
        const tag = el('span', 'ph-clip-tag', 'Clipboard');
        const txt = el('span', 'ph-clip-text ph-clip-placeholder', `Shared clipboard ready with ${phoneName}`);
        clipMeta.append(tag, txt);
      }

      const clipActions = el('div', 'ph-clip-actions');
      const sendClip = el('button', 'ph-btn ph-btn-primary ph-btn-sm', 'Send PC');
      sendClip.type = 'button';
      sendClip.dataset.phoneAction = 'send_clipboard';
      sendClip.onclick = () => void dispatch('send_clipboard');
      clipActions.append(sendClip);

      if (state.last_clipboard?.text) {
        const copyClip = el('button', 'ph-btn ph-btn-sm', 'Copy');
        copyClip.type = 'button';
        copyClip.dataset.phoneAction = 'copy_phone_clipboard';
        copyClip.onclick = () => void dispatch('copy_phone_clipboard');
        clipActions.append(copyClip);
      }
      clipBar.append(clipMeta, clipActions);
      body.append(clipBar);

      // 3. Segmented Sub-tabs (Notifications | Photos)
      const tabs = el('div', 'ph-subtabs');
      tabs.setAttribute('role', 'tablist');
      const mkTab = (id, label, count) => {
        const b = el('button', 'ph-subtab');
        b.type = 'button';
        b.setAttribute('role', 'tab');
        b.dataset.phoneSubtab = id;
        b.setAttribute('aria-selected', String(subtab === id));
        b.append(el('span', '', label), el('b', 'ph-count', String(count)));
        b.onclick = () => {
          subtab = id;
          render();
        };
        return b;
      };
      tabs.append(
        mkTab('notifications', 'Notifications', state.notifications.length),
        mkTab('gallery', 'Photos', state.gallery.length)
      );
      body.append(tabs);

      // 4. Content Area
      const content = el('div', 'ph-subcontent');
      if (subtab === 'notifications') {
        const list = el('div', 'ph-notif-list');
        if (!state.notifications.length) {
          const calm = el('div', 'ph-calm-empty');
          calm.append(
            el('span', 'ph-calm-ring'),
            el('span', 'ph-calm-copy', `All caught up — notifications from ${phoneName} will appear here`)
          );
          list.append(calm);
        } else {
          for (const n of state.notifications.slice(0, 12)) {
            const item = el('div', 'ph-notif-item');
            bindSpotlight(item);
            const icon = makeAppIconBadge(n.app, n.icon_b64, n.accent_hex, 'ph-notif-icon');
            const copy = el('div', 'ph-notif-copy');
            const topRow = el('div', 'ph-notif-top');
            topRow.append(
              el('strong', 'ph-notif-title', n.title || n.app || 'Notification'),
              el('span', 'ph-notif-app', `${n.app || 'Phone'} · ${formatRelTime(n.timestamp)}`)
            );
            copy.append(topRow, el('span', 'ph-notif-text', n.text || ''));
            const dis = el('button', 'ph-dismiss', '×');
            dis.type = 'button';
            dis.title = 'Dismiss notification';
            dis.setAttribute('aria-label', 'Dismiss notification');
            dis.dataset.phoneDismiss = n.id;
            dis.onclick = () => void dispatch('dismiss_notification', { id: n.id });
            item.append(icon, copy, dis);
            list.append(item);
          }
        }
        content.append(list);
      } else {
        const wrap = el('div', 'ph-gallery-wrap');
        const grid = el('div', 'ph-gallery-grid');
        grid.dataset.phoneGallery = 'true';
        if (!state.gallery.length) {
          const calm = el('div', 'ph-calm-empty');
          calm.append(
            el('span', 'ph-calm-copy', 'No recent photos synced yet'),
          );
          const ref = el('button', 'ph-btn ph-btn-sm', 'Refresh');
          ref.type = 'button';
          ref.onclick = () => void dispatch('refresh_gallery');
          calm.append(ref);
          wrap.append(calm);
        } else {
          for (const g of state.gallery) {
            const tile = el('div', 'ph-thumb');
            bindSpotlight(tile);
            if (/^data:image\/(jpeg|png|webp|gif);base64,/.test(g.thumb_data_url || '')) {
              const img = el('img');
              img.alt = g.name || 'Recent photo';
              img.src = g.thumb_data_url;
              tile.append(img);
            } else {
              tile.append(el('span', 'ph-thumb-fallback', g.name?.slice(0, 10) || 'IMG'));
            }
            const saveStatus = photoSaveState.get(g.id);
            const isSaving = saveStatus === 'saving';
            const isSaved = saveStatus === 'saved';
            const saveBtn = el('button', 'ph-thumb-save', isSaving ? 'Saving…' : isSaved ? '✓ Saved' : 'Shelf');
            saveBtn.type = 'button';
            saveBtn.disabled = isSaving;
            saveBtn.dataset.saving = String(isSaving);
            saveBtn.dataset.saved = String(isSaved);
            saveBtn.title = isSaving ? 'Saving to File Shelf…' : 'Save to File Shelf';
            saveBtn.dataset.phoneSave = g.id;
            saveBtn.onclick = () => void dispatch('save_to_shelf', { id: g.id });
            tile.append(saveBtn);
            grid.append(tile);
          }
          wrap.append(grid);
          if (state.gallery_has_more) {
            const moreBtn = el('button', 'ph-btn ph-load-more', 'Load more photos');
            moreBtn.type = 'button';
            moreBtn.dataset.phoneAction = 'load_more_gallery';
            moreBtn.onclick = () => void dispatch('load_more_gallery', { offset: state.gallery.length });
            wrap.append(moreBtn);
          }
        }
        content.append(wrap);
      }

      body.append(content);
      root.append(body);
    }

    function open() {
      clearPeek();
      active = true;
      host.dataset.phonePanel = 'true';
      root.hidden = false;
      syncIslandMode();
      window.LivingGlass?.sweep?.(document.getElementById('island'));
      render();
      if (native?.core?.invoke) {
        if ((state.connection?.status || 'unpaired') === 'unpaired') {
          void dispatch('begin_pairing');
        } else {
          void dispatch('snapshot');
        }
      }
    }

    function close() {
      if (!active) return;
      active = false;
      qrEnlarged = false;
      clearInterval(otpTickTimer);
      otpTickTimer = null;
      root.hidden = true;
      root.replaceChildren();
      delete host.dataset.phonePanel;
      hooks.onModeChange?.(null);
      if (native?.core?.invoke && (state.connection?.status || 'unpaired') === 'unpaired') {
        void dispatch('stop_pairing');
      }
    }

    function back() {
      close();
      host.querySelector('[data-kind="phone"]')?.focus({ preventScroll: true });
    }

    function sync() {
      if (active) render();
    }

    window.addEventListener('keydown', e => {
      if (active && e.key === 'Escape') {
        e.preventDefault();
        e.stopImmediatePropagation();
        if (qrEnlarged) {
          qrEnlarged = false;
          syncIslandMode();
          render();
        } else {
          back();
        }
      }
    }, { capture: true, signal });

    function handleIncomingNotification(n) {
      if (!n) return;
      showPeek({
        app: n.app || 'Phone',
        title: n.title || n.app || 'Notification',
        text: n.text || '',
        timestamp: n.timestamp,
        id: n.id,
        icon_b64: n.icon_b64,
        accent_hex: n.accent_hex,
        isClipboard: false,
        canCopy: false,
      });
    }

    function handleIncomingClipboard(c) {
      if (!c) return;
      const from = c.phone_name || state.connection?.phone_name || state.paired?.phone_name || 'Phone';
      const title = c.auto_copied ? `Copied from ${from}` : `Clipboard from ${from}`;
      const preview = String(c.text || '').replace(/\s+/g, ' ').trim().slice(0, 84);
      showPeek({
        app: 'Clipboard',
        title,
        text: preview || 'Text snippet received',
        timestamp: c.timestamp,
        isClipboard: true,
        canCopy: !c.auto_copied,
      });
      if (active) {
        setClipStatus(c.auto_copied ? `Copied from ${from} ✓` : `Received from ${from}`);
      }
    }

    if (native?.event?.listen) {
      Promise.all([
        native.event.listen('phone:updated', e => applySnapshot(e.payload)),
        native.event.listen('phone:notification', e => handleIncomingNotification(e.payload)),
        native.event.listen('phone:clipboard', e => handleIncomingClipboard(e.payload)),
        native.event.listen('phone:gallery_save_result', e => handleGallerySaveResult(e.payload)),
      ]).then(fns => {
        if (dead) fns.forEach(fn => typeof fn === 'function' && fn());
        else unlisteners = fns;
      });
      void native.core.invoke('phone_bridge_state').then(applySnapshot).catch(() => {});
    } else {
      window.addEventListener('phone-preview:state', e => applySnapshot(e.detail), { signal });
      window.addEventListener('phone-preview:notification', e => handleIncomingNotification(e.detail), { signal });
      window.addEventListener('phone-preview:clipboard', e => handleIncomingClipboard(e.detail), { signal });
      window.addEventListener('phone-preview:gallery_save_result', e => handleGallerySaveResult(e.detail), { signal });
    }

    function destroy() {
      if (dead) return;
      dead = true;
      ac.abort();
      clearTimeout(toastTimer);
      clearTimeout(clipStatusTimer);
      clearInterval(otpTickTimer);
      clearPeek();
      close();
      unlisteners.forEach(fn => typeof fn === 'function' && fn());
      unlisteners = [];
      root.remove();
    }

    return {
      open,
      close,
      back,
      sync,
      clearPeek,
      peekHover,
      destroy,
      get active() { return active; },
    };
  }

  window.PhoneHUD = Object.freeze({ mount });
})();
