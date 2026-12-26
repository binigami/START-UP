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
  const SAFE_THUMB_RE = /^data:image\/(jpeg|png|webp|gif);base64,[A-Za-z0-9+/=]+$/;
  const SAFE_HEX_RE = /^#[0-9a-fA-F]{6}$/;
  const PEEK_DURATION_MS = 4500;
  const MAX_PEEK_QUEUE = 12;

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
    let subtab = 'notifications'; // 'notifications' | 'clipboard' | 'gallery'
    let notifFilter = 'all'; // 'all' | 'pc' | 'phone'
    let alertsOnly = false;
    let qrEnlarged = false;
    let confirmForget = false;
    let photoSaveState = new Map(); // id -> 'saving' | 'saved'
    let clipStatusText = '';
    let clipStatusTimer = null;
    let copyHoldUntil=0,copyHoldTimer=null;
    let toastTimer = null;
    let peekTimer = null;
    let peekRemainingMs = 0;
    let peekStartedAt = 0;
    let peekPaused = false;
    let peekQueue = [];
    let activePeek = null;
    let recentPeekIds = new Map(); // id -> ms timestamp
    let activeCall = null;
    let activeBeam = null;
    let beamDismissTimer = null;
    let otpTickTimer = null;
    let unlisteners = [];
    let snapshotRevision=0,latestServerRevision=0,dispatchRevision=0,privacyPending=!!native?.core?.invoke,pendingScroll=null;

    let state = {
      enabled: true,
      connection: { status: 'unpaired' },
      transports: { wifi_ready: true, bt_ready: false, usb_ready: false, active: 'none' },
      bt_verified: false,
      paired: null,
      notifications: [],
      pc_notifications: [],
      gallery: [],
      gallery_has_more: false,
      last_clipboard: null,
      phone_clipboard_history: [],
      qr_svg: FALLBACK_QR_SVG,
      manual_code: 'STARTUP-PAIR-PREVIEW',
      otp: null,
      pc_name: 'This PC',
      port: 47821,
      adb_port: 47822,
      ringing: false,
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
      if(safe())return;
      clearTimeout(toastTimer);
      root.querySelector('.ph-toast')?.remove();
      const t = el('span', 'ph-toast', String(msg));
      t.setAttribute('role', 'status');
      root.append(t);
      toastTimer = setTimeout(() => t.remove(), 2400);
    }

    function holdCopy(){
      copyHoldUntil=performance.now()+1100;clearTimeout(copyHoldTimer);
      hooks.onEditChange?.(true);
      copyHoldTimer=setTimeout(()=>{copyHoldUntil=0;hooks.onEditChange?.(!!editor?.isConnected)},1100);
    }
    function setClipStatus(msg) {
      if(safe())return;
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

    function formatTimestampSec(sec) {
      const n = Math.max(0, Math.floor(Number(sec) || 0));
      const hrs = Math.floor(n / 3600);
      const mins = Math.floor((n % 3600) / 60);
      const secs = n % 60;
      const pad = v => String(v).padStart(2, '0');
      return hrs > 0 ? `${hrs}:${pad(mins)}:${pad(secs)}` : `${pad(mins)}:${pad(secs)}`;
    }

    function clearPrivate(){
      ++snapshotRevision;editor=null;clipStatusText='';clearTimeout(clipStatusTimer);
      copyHoldUntil=0;clearTimeout(copyHoldTimer);
      state={...state,last_clipboard:null,phone_clipboard_history:[],notifications:[],pc_notifications:[],gallery:[],pending_handoffs:[]};
      peekQueue.length=0;clearPeek(false);clearCallBanner();clearBeamBanner();pendingScroll=null;
      root.querySelector('.ph-toast')?.remove();
      if(active)render();
    }
    document.addEventListener('privacy-clear',clearPrivate,{signal});
    document.addEventListener('privacy-state',e=>{
      privacyPending=false;
      if(e.detail===true)clearPrivate();
      else void dispatch('snapshot');
    },{signal});
    function clearCallBanner() {
      activeCall = null;
      const opener = document.getElementById('bar-opener');
      if (opener) {
        opener.querySelector('.ph-call-capsule')?.remove();
        delete opener.dataset.phoneCall;
      }
      hooks.onCallChange?.(false);
    }

    function clearBeamBanner() {
      clearTimeout(beamDismissTimer);
      beamDismissTimer = null;
      activeBeam = null;
      const opener = document.getElementById('bar-opener');
      if (opener) {
        opener.querySelector('.ph-beam-capsule')?.remove();
        delete opener.dataset.phoneBeam;
      }
      hooks.onBeamChange?.(false);
    }

    function renderCallBanner(info) {
      if(safe())return;
      const island = document.getElementById('island');
      const opener = document.getElementById('bar-opener');
      if (!island || !opener) return;
      if (!info || info.state === 'ended') {
        clearCallBanner();
        return;
      }
      activeCall = info;
      opener.querySelector('.ph-call-capsule')?.remove();

      const cap = el('div', 'ph-call-capsule');
      cap.dataset.shellNoDrag = '';
      cap.dataset.callState = info.state || 'ringing';
      cap.dataset.mediaPaused = String(!!info.media_paused);
      cap.setAttribute('role', 'status');
      bindSpotlight(cap);

      const pulseWrap = el('div', 'ph-call-pulse');
      pulseWrap.append(
        el('span', 'ph-call-ring ph-call-ring-1'),
        el('span', 'ph-call-ring ph-call-ring-2'),
        el('span', 'ph-call-core')
      );
      pulseWrap.querySelector('.ph-call-core').append(navIcon('phone'));

      const copy = el('div', 'ph-call-copy');
      const caller = String(info.caller_name || '').trim() || String(info.number_hint || '').trim() || 'Incoming Call';
      const hint = String(info.number_hint || '').trim();
      const head = el('div', 'ph-call-head');
      head.append(el('strong', 'ph-call-name', caller));
      if (hint && hint !== caller) {
        head.append(el('span', 'ph-call-number', hint));
      }
      const statusLabel =
        info.state === 'disconnected_during_call' ? 'Phone disconnected during call' : info.state === 'active'
          ? (info.media_paused ? 'On Call · Media Paused' : 'On Call')
          : (info.media_paused ? 'Incoming Call · Media Paused' : 'Incoming Call');
      const badge = el('span', 'ph-call-badge', statusLabel);
      badge.dataset.callBadge = 'true';
      copy.append(head, badge);

      const dismiss = el('button', 'ph-peek-close ph-call-dismiss', '×');
      dismiss.type = 'button';
      dismiss.title = 'Dismiss call banner';
      dismiss.setAttribute('aria-label', 'Dismiss call banner');
      dismiss.dataset.callAction = 'dismiss';
      dismiss.onclick = e => {
        e.stopPropagation();
        clearCallBanner();
      };

      cap.append(pulseWrap, copy, dismiss);
      opener.append(cap);
      opener.dataset.phoneCall = 'true';
      hooks.onCallChange?.(true);
      window.LivingGlass?.sweep?.(island);
    }

    function renderBeamBanner(prog) {
      if(safe())return;
      const island = document.getElementById('island');
      const opener = document.getElementById('bar-opener');
      if (!island || !opener || !prog) return;
      clearTimeout(beamDismissTimer);
      beamDismissTimer = null;
      activeBeam = prog;

      const phoneName = prog.phone_name || state.connection?.phone_name || state.paired?.phone_name || 'Phone';
      const pct = Math.max(0, Math.min(100, Math.round(Number(prog.pct) || 0)));
      const st = prog.state || 'sending';
      const fileName = String(prog.name || 'file').trim();

      let cap = opener.querySelector('.ph-beam-capsule');
      if (!cap) {
        cap = el('div', 'ph-beam-capsule');
        cap.dataset.shellNoDrag = '';
        cap.setAttribute('role', 'status');
        bindSpotlight(cap);
        opener.append(cap);
      }
      cap.dataset.beamState = st;
      cap.dataset.transferId = prog.transfer_id || '';
      cap.replaceChildren();

      const orb = el('div', 'ph-beam-orb');
      orb.append(el('span', 'ph-beam-ring'), navIcon('phone'));

      const copy = el('div', 'ph-beam-copy');
      let labelText;
      if (st === 'sent') {
        labelText = `Sent to ${phoneName} ✓`;
      } else if (st === 'cancelled') {
        labelText = prog.reason || 'Transfer cancelled';
      } else if (st === 'failed') {
        labelText = prog.reason || 'Beam failed';
      } else {
        labelText = `Beaming ${fileName} · ${pct}%`;
      }
      const titleEl = el('strong', 'ph-beam-title', labelText);
      titleEl.dataset.beamLabel = 'true';
      const barTrack = el('div', 'ph-beam-track');
      const barFill = el('div', 'ph-beam-fill');
      barFill.style.width = `${st === 'sent' ? 100 : pct}%`;
      barTrack.append(barFill);
      copy.append(titleEl, barTrack);

      cap.append(orb, copy);

      if (st === 'sending') {
        const cancelBtn = el('button', 'ph-peek-copy-btn ph-beam-cancel', 'Cancel');
        cancelBtn.type = 'button';
        cancelBtn.dataset.beamAction = 'cancel';
        cancelBtn.onclick = e => {
          e.stopPropagation();
          void dispatch('cancel_file_beam', { id: prog.transfer_id });
        };
        cap.append(cancelBtn);
      } else {
        const closeBtn = el('button', 'ph-peek-close', '×');
        closeBtn.type = 'button';
        closeBtn.setAttribute('aria-label', 'Dismiss transfer');
        closeBtn.onclick = e => {
          e.stopPropagation();
          clearBeamBanner();
        };
        cap.append(closeBtn);
        if (st === 'sent') {
          window.LivingGlass?.sweep?.(island);
        }
        beamDismissTimer = setTimeout(() => clearBeamBanner(), st === 'sent' ? 2600 : 3200);
      }

      opener.dataset.phoneBeam = 'true';
      hooks.onBeamChange?.(true);
    }

    function clearPeek(drainQueue = true) {
      clearTimeout(peekTimer);
      peekTimer = null;
      peekRemainingMs = 0;
      peekPaused = false;
      activePeek = null;
      if (drainQueue) peekQueue = [];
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
      peekTimer = setTimeout(() => advancePeekQueue(), peekRemainingMs);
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

    function updatePeekQueueBadge() {
      const opener = document.getElementById('bar-opener');
      const peekEl = opener?.querySelector('.ph-peek');
      if (!peekEl || !activePeek) return;
      const total = 1 + peekQueue.length;
      let pill = peekEl.querySelector('.ph-peek-queue');
      let nextBtn = peekEl.querySelector('.ph-peek-next');
      const actions = peekEl.querySelector('.ph-peek-actions');
      if (total > 1) {
        if (!pill) {
          pill = el('span', 'ph-peek-queue', `1 / ${total}`);
          pill.dataset.peekQueue = 'true';
          peekEl.querySelector('.ph-peek-head')?.append(pill);
        } else {
          pill.textContent = `1 / ${total}`;
        }
        if (!nextBtn && actions) {
          nextBtn = el('button', 'ph-peek-next', '›');
          nextBtn.type = 'button';
          nextBtn.title = 'Next notification';
          nextBtn.setAttribute('aria-label', 'Next notification');
          nextBtn.onclick = e => {
            e.stopPropagation();
            advancePeekQueue();
          };
          actions.prepend(nextBtn);
        }
      } else {
        pill?.remove();
        nextBtn?.remove();
      }
    }

    let editor = null;
    const safe = () => privacyPending||document.documentElement.classList.contains('share-safe');
    function replyButton(parent, n, peek = false) {
      if (!n.can_reply || !n.id || !n.action_revision || n.source === 'pc' || safe()) return;
      const b = el('button', peek ? 'ph-peek-copy-btn' : 'ph-btn ph-btn-sm', 'Reply');
      b.dataset.reply = 'true';
      b.onclick = async e => {
        e.stopPropagation();
        if (peek) {
          clearPeek(true);
          await hooks.onOpenFromPeek?.('notifications');
        }
        if (!active || safe()) return;
        notifFilter = 'phone';
        const form = el('div', 'ph-reply');
        const input = el('input');
        input.placeholder = 'Reply to ' + (n.title || n.app || 'phone');
        input.setAttribute('aria-label', 'Reply');
        const send = el('button','ph-btn ph-btn-sm','Send');
        const status = el('span');
        status.role = 'status';
        const cancel = el('button','ph-btn ph-btn-sm','×');
        cancel.title = 'Cancel reply';
        cancel.onclick = endReply;
        input.onkeydown = ev => {
          ev.stopPropagation();
          if (ev.key === 'Enter' && !ev.isComposing) send.click();
          if (ev.key === 'Escape') endReply();
        };
        send.onclick = async () => {
          const text = input.value.trim();
          if (!text || [...text].length > 1024) { status.textContent = 'Enter 1–1024 characters'; return; }
          if (safe()) return endReply();
          send.disabled = input.disabled = true;
          status.textContent = 'Sending…';
          try {
            await native.core.invoke('phone_bridge_action',{action:'notification_reply',id:n.id,text,offset:null,actionRevision:n.action_revision});
            status.textContent = 'Sent';
            setTimeout(() => { if (editor === form) endReply(); }, 1300);
          } catch (err) {
            status.textContent = String(err);
            input.disabled = send.disabled = false;
            input.focus();
          }
        };
        form.append(input,send,status,cancel);
        editor = form;
        editor.dataset.notificationId = n.id;
        editor.dataset.actionRevision = n.action_revision;
        hooks.onEditChange?.(true);
        render();
        input.focus();
      };
      parent.append(b);
    }
    function endReply() {
      editor = null;
      render();
      hooks.onEditChange?.(false);
    }
    function openOnPhone(parent, text) {
      if (!/^https?:\/\/[^\s]+$/i.test(text?.trim() || '') || safe()) return;
      const b = el('button','ph-btn ph-btn-sm','Open on Phone');
      b.onclick = async e => {
        e.stopPropagation();
        try {
          await native.core.invoke('phone_bridge_action',{action:'open_on_phone',text,id:null,offset:null});
          flash('Opened on Phone');
        } catch (err) { flash(String(err)); }
      };
      parent.append(b);
    }

    function renderActivePeek(item) {
      const island = document.getElementById('island');
      const opener = document.getElementById('bar-opener');
      if (!island || !opener || island.dataset.s !== 'idle') {
        clearPeek(true);
        return false;
      }

      const cleanTitle = String(item.title || '').trim();
      const cleanText = String(item.text || '').trim();
      const cleanApp = String(item.app || (item.source === 'pc' ? 'Windows' : 'Phone')).trim();
      if (!cleanTitle && !cleanText) {
        return false;
      }

      opener.querySelector('.ph-peek')?.remove();

      const peek = el('div', 'ph-peek');
      peek.dataset.shellNoDrag = '';
      peek.dataset.peekKind = item.isHandoff ? 'handoff' : item.isClipboard ? 'clipboard' : 'notification';
      peek.dataset.source = item.source === 'pc' ? 'pc' : 'phone';
      const accent = safeAccentHex(item.accent_hex);
      if (accent) peek.style.setProperty('--peek-accent', accent);
      bindSpotlight(peek);

      let iconWrap;
      if (item.thumb_data_url && SAFE_THUMB_RE.test(item.thumb_data_url)) {
        iconWrap = el('div', 'ph-app-icon ph-peek-icon');
        const img = el('img', 'ph-app-img');
        img.alt = cleanTitle || 'Clipboard image';
        img.src = item.thumb_data_url;
        iconWrap.append(img);
      } else if (item.isHandoff) {
        iconWrap = el('div', 'ph-app-icon ph-peek-icon ph-handoff-icon');
        iconWrap.append(navIcon('reveal'));
      } else {
        iconWrap = makeAppIconBadge(
          cleanApp || (item.isClipboard ? 'C' : 'P'),
          item.icon_b64,
          item.accent_hex,
          'ph-peek-icon'
        );
      }

      const body = el('div', 'ph-peek-copy');
      const headRow = el('div', 'ph-peek-head');
      const sourceBadge = el(
        'span',
        'ph-peek-source',
        item.isHandoff ? (item.handoffBadge || 'Link') : (item.source === 'pc' ? 'PC' : 'Phone')
      );
      sourceBadge.dataset.source = item.isHandoff ? 'handoff' : (item.source === 'pc' ? 'pc' : 'phone');
      headRow.append(
        sourceBadge,
        el('strong', 'ph-peek-title', cleanTitle || cleanApp),
        el('span', 'ph-peek-meta', item.isHandoff ? (item.domain || cleanApp) : `${cleanApp} · ${formatRelTime(item.timestamp)}`)
      );
      const msgEl = el('span', 'ph-peek-sub', cleanText || cleanTitle);
      body.append(headRow, msgEl);

      body.onclick = e => {
        e.stopPropagation();
        if (item.isHandoff && item.url) {
          void dispatch('open_handoff_url', { text: item.url });
          advancePeekQueue();
          return;
        }
        const target = item.isClipboard ? 'clipboard' : 'notifications';
        clearPeek(true);
        hooks.onOpenFromPeek?.(target);
      };

      const rightCol = el('div', 'ph-peek-actions');
      if (item.isHandoff && item.url && !item.autoOpened) {
        const openBtn = el('button', 'ph-peek-open-btn', 'Open');
        openBtn.type = 'button';
        openBtn.dataset.handoffAction = 'open';
        openBtn.onclick = e => {
          e.stopPropagation();
          void dispatch('open_handoff_url', { text: item.url });
          advancePeekQueue();
        };
        const copyUrlBtn = el('button', 'ph-peek-copy-btn', 'Copy');
        copyUrlBtn.type = 'button';
        copyUrlBtn.dataset.handoffAction = 'copy';
        copyUrlBtn.onclick = e => {
          e.stopPropagation();
          void dispatch('copy_handoff_url', { text: item.url });
          advancePeekQueue();
        };
        rightCol.append(openBtn, copyUrlBtn);
      } else if (item.canCopy) {
        const copyBtn = el('button', 'ph-peek-copy-btn', 'Copy');
        copyBtn.type = 'button';
        copyBtn.onclick = e => {
          e.stopPropagation();
          void dispatch('copy_phone_clipboard', { id: item.clipId });
          advancePeekQueue();
        };
        rightCol.append(copyBtn);
      }
      const dismiss = el('button', 'ph-peek-close', '×');
      dismiss.type = 'button';
      dismiss.setAttribute('aria-label', 'Dismiss notification');
      dismiss.onclick = e => {
        e.stopPropagation();
        if (item.id && item.source !== 'pc') void dispatch('dismiss_notification', { id: item.id });
        advancePeekQueue();
      };
      replyButton(rightCol,item,true);
      rightCol.append(dismiss);

      peek.addEventListener('pointerenter', () => peekHover(true));
      peek.addEventListener('pointerleave', () => peekHover(false));

      peek.append(iconWrap, body, rightCol);
      opener.append(peek);

      // Hard guarantee: never expand phonePeek unless a non-empty peek node is mounted.
      if (!peek.isConnected || !peek.textContent.trim()) {
        peek.remove();
        clearPeek(false);
        return false;
      }

      activePeek = item;
      opener.dataset.phonePeek = 'true';
      hooks.onPeekChange?.(true);
      updatePeekQueueBadge();
      window.LivingGlass?.sweep?.(island);
      schedulePeekDismiss(PEEK_DURATION_MS);
      return true;
    }

    function advancePeekQueue() {
      clearTimeout(peekTimer);
      peekTimer = null;
      peekPaused = false;
      activePeek = null;
      while (peekQueue.length > 0) {
        const next = peekQueue.shift();
        if (renderActivePeek(next)) return;
      }
      clearPeek(true);
    }

    function showPeek(payload) {
      if(safe())return;
      if (!payload || typeof payload !== 'object') return;
      const source = payload.source === 'pc' ? 'pc' : 'phone';
      const s = getSettings?.() || {};
      if (source === 'pc' && s.pc_notifications_enabled === false) return;
      if (source === 'phone' && s.phone_bridge_enabled === false) return;

      const cleanTitle = String(payload.title || '').trim();
      const cleanText = String(payload.text || '').trim();
      if (!cleanTitle && !cleanText) return;

      const island = document.getElementById('island');
      const opener = document.getElementById('bar-opener');
      if (!island || !opener || island.dataset.s !== 'idle') return;

      // Deduplicate by id across unified notch:notification + legacy phone:notification
      const nowMs = Date.now();
      for (const [k, ts] of recentPeekIds.entries()) {
        if (nowMs - ts > 8000) recentPeekIds.delete(k);
      }
      if (payload.id) {
        if (recentPeekIds.has(payload.id)) return;
        recentPeekIds.set(payload.id, nowMs);
      }

      const item = { ...payload, source, title: cleanTitle, text: cleanText };
      if (!activePeek) {
        renderActivePeek(item);
      } else {
        if (peekQueue.length >= MAX_PEEK_QUEUE) {
          peekQueue.shift();
        }
        peekQueue.push(item);
        updatePeekQueueBadge();
      }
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
      if (dead || !next || typeof next !== 'object') return;
      if(Number.isSafeInteger(next.snapshot_revision)){
        if(next.snapshot_revision<latestServerRevision)return;
        latestServerRevision=next.snapshot_revision;
      }
      if(safe())next={...next,last_clipboard:null,phone_clipboard_history:[],notifications:[],pc_notifications:[],gallery:[],pending_handoffs:[]};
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
        pc_notifications: Array.isArray(next.pc_notifications) ? next.pc_notifications : state.pc_notifications,
        gallery: Array.isArray(next.gallery) ? next.gallery : state.gallery,
        gallery_has_more: typeof next.gallery_has_more === 'boolean' ? next.gallery_has_more : state.gallery_has_more,
        phone_clipboard_history: Array.isArray(next.phone_clipboard_history)
          ? next.phone_clipboard_history
          : state.phone_clipboard_history,
        ringing: typeof next.ringing === 'boolean' ? next.ringing : state.ringing,
      };
      if (safe()) editor = null;
      if (next.connection && next.connection.status !== 'connected') editor = null;
      if (editor && Array.isArray(next.notifications) && !next.notifications.some(n => n.id === editor.dataset.notificationId && n.can_reply && n.action_revision === editor.dataset.actionRevision)) editor = null;
      if (next.ring_error) flash(next.ring_error);
      if (state.connection?.status !== 'unpaired') qrEnlarged = false;
      if (state.connection?.status === 'unpaired') {
        photoSaveState.clear();
        confirmForget = false;
      }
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
      if(safe()&&!['snapshot','stop_pairing'].includes(action))return;
      if(action==='copy_phone_clipboard')holdCopy();
      const phoneName = state.connection?.phone_name || state.paired?.phone_name || 'Phone';
      if (native?.core?.invoke) {
        if (action === 'save_to_shelf' && extra.id) {
          photoSaveState.set(extra.id, 'saving');
          if (active) render();
        }
        const ticket=++dispatchRevision,epoch=snapshotRevision;
        try {
          const snap = await native.core.invoke('phone_bridge_action', {
            action,
            id: extra.id ?? null,
            text: extra.text ?? null,
            offset: extra.offset ?? null,
          });
          if(dead)return;
          if(ticket===dispatchRevision&&(epoch===snapshotRevision||
            Number.isSafeInteger(snap?.snapshot_revision)&&snap.snapshot_revision>=latestServerRevision))applySnapshot(snap);
          else if(ticket===dispatchRevision&&!safe()&&!Number.isSafeInteger(snap?.snapshot_revision)&&state.connection?.status==='unpaired'&&snap?.connection?.status==='unpaired'&&['begin_pairing','generate_otp','show_otp','regenerate_pairing','unpair'].includes(action)){
            // Routine broadcasts intentionally omit pairing secrets. Only their
            // authenticated request may update those fields, never stale rows.
            applySnapshot({qr_svg:snap.qr_svg,manual_code:snap.manual_code,otp:snap.otp});
          }
          if(safe())return;
          if (action === 'send_clipboard') {
            const snippet = snap?.last_clipboard?.sensitive ? 'Sensitive phone clip' : (snap?.last_clipboard?.text || '').trim().slice(0, 32);
            setClipStatus(`Sent to ${phoneName} ✓${snippet ? ` · ${snippet}` : ''}`);
          } else if (action === 'copy_phone_clipboard') {
            holdCopy();
            setClipStatus('Copied to PC clipboard ✓');
          } else if (action === 'paste_phone_clipboard') {
            setClipStatus(`Pasted from ${phoneName} ✓`);
          } else if (action === 'clear_phone_clipboard') {
            setClipStatus('Phone clipboard cleared');
          } else if (action === 'reconnect') {
            flash('Trying Wi-Fi → BT → USB…');
          } else if (action === 'verify_bt') {
            flash('Checked Bluetooth backup');
          } else if (action === 'ring_start') {
            flash('Ring requested');
          } else if (action === 'ring_stop') {
            flash('Stop requested');
          } else if (action === 'copy_handoff_url') {
            flash('Link copied ✓');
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
        if (String(extra.id).startsWith('pc-')) {
          state = {
            ...state,
            pc_notifications: state.pc_notifications.filter(n => n.id !== extra.id),
          };
        } else {
          state = {
            ...state,
            notifications: state.notifications.filter(n => n.id !== extra.id),
          };
        }
        render();
      } else if (action === 'clear_notifications') {
        const scope = String(extra.text || 'all').toLowerCase();
        state = {
          ...state,
          pc_notifications: (scope === 'all' || scope === 'pc') ? [] : state.pc_notifications,
          notifications: (scope === 'all' || scope === 'phone') ? [] : state.notifications,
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
      } else if (action === 'paste_phone_clipboard') {
        setClipStatus(`Pasted from ${phoneName} ✓`);
      } else if (action === 'remove_phone_clipboard') {
        state={...state,phone_clipboard_history:state.phone_clipboard_history.filter(e=>e.id!==extra.id)};
        render();
      } else if (action === 'clear_phone_clipboard') {
        state = { ...state, phone_clipboard_history: [], last_clipboard: null };
        render();
      } else if (action === 'unpair') {
        state = {
          ...state,
          paired: null,
          connection: { status: 'unpaired' },
          notifications: [],
          gallery: [],
          phone_clipboard_history: [],
          last_clipboard: null,
          otp: null,
        };
        confirmForget = false;
        syncIslandMode();
        render();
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
      } else if (action === 'ring_start') {
        state = { ...state, ringing: true };
        render();
        flash('Ring requested');
      } else if (action === 'ring_stop') {
        state = { ...state, ringing: false };
        render();
        flash('Stop requested');
      } else if (action === 'cancel_file_beam') {
        if (activeBeam) {
          renderBeamBanner({ ...activeBeam, state: 'cancelled', reason: 'Cancelled by user' });
        }
      } else if (action === 'copy_handoff_url' && extra.text) {
        try { void navigator.clipboard?.writeText(extra.text); } catch { /* ignore */ }
        flash('Link copied ✓');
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
      const previous=root.querySelector('.ph-subcontent'),stripBefore=root.querySelector('.ph-vault-list');
      const oldScroll=root.dataset.subtab===subtab?{top:previous?.scrollTop||0,left:stripBefore?.scrollLeft||0}:null;
      const activeControl=document.activeElement;
      const focusId=root.contains(activeControl)?activeControl.closest('[data-clip-id]')?.dataset.clipId:null;
      const focusAction=focusId?activeControl.dataset.phoneAction:null;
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
      if (s.phone_bridge_enabled !== false) addTab('phone', 'Phone', () => hooks.onTab?.('phone'), !alertsOnly);
      addTab('settings', 'Settings', () => hooks.onSettings?.());
      root.append(strip);
      if(safe()){
        root.append(el('div','ph-empty-card','Phone content hidden in Screen-Share Safe Mode'));
        return;
      }

      if (!alertsOnly && s.phone_bridge_enabled === false) {
        const msg = el('div', 'ph-empty-card');
        msg.append(el('span', '', 'Phone Bridge is turned off in Settings.'));
        const btn = el('button', 'ph-btn', 'Open Settings');
        btn.type = 'button';
        btn.onclick = () => hooks.onSettings?.();
        msg.append(btn);
        root.append(msg);
        return;
      }

      function unifiedNotifications() {
        const phoneItems = (state.notifications || []).map(n => ({ ...n, source: 'phone' }));
        const pcItems = (state.pc_notifications || []).map(n => ({ ...n, source: 'pc' }));
        return [...pcItems, ...phoneItems].sort((a, b) => (Number(b.timestamp) || 0) - (Number(a.timestamp) || 0));
      }

      function renderUnifiedNotificationsView(phoneLabel) {
        const wrap = el('div', 'ph-notif-wrap');
        if (editor && !safe()) {
          wrap.append(editor);
          const field = editor.querySelector('input');
          queueMicrotask(() => { if (field.isConnected) field.focus(); });
        }
        const allItems = unifiedNotifications();
        const pcCount = (state.pc_notifications || []).length;
        const phoneCount = (state.notifications || []).length;
        const filtered = notifFilter === 'pc'
          ? allItems.filter(n => n.source === 'pc')
          : notifFilter === 'phone'
            ? allItems.filter(n => n.source === 'phone')
            : allItems;

        const filterBar = el('div', 'ph-notif-filters');
        filterBar.setAttribute('role', 'tablist');
        filterBar.setAttribute('aria-label', 'Notification source filter');
        for (const [fid, flabel, fcount] of [
          ['all', 'All', allItems.length],
          ['pc', 'PC', pcCount],
          ['phone', 'Phone', phoneCount],
        ]) {
          const pill = el('button', 'ph-notif-filter');
          pill.type = 'button';
          pill.setAttribute('role', 'tab');
          pill.dataset.notifFilter = fid;
          pill.setAttribute('aria-selected', String(notifFilter === fid));
          pill.append(el('span', '', flabel), el('b', 'ph-filter-count', String(fcount)));
          pill.onclick = () => {
            notifFilter = fid;
            render();
          };
          filterBar.append(pill);
        }
        if (filtered.length > 0) {
          const clr = el('button', 'ph-btn ph-btn-sm ph-notif-clear', 'Clear');
          clr.type = 'button';
          clr.dataset.phoneAction = 'clear_notifications';
          clr.onclick = () => void dispatch('clear_notifications', { text: notifFilter });
          filterBar.append(clr);
        }
        wrap.append(filterBar);
        if (notifFilter !== 'phone' && !pcCount) {
          const hint = el('div', 'ph-notif-app', s.pc_notifications_enabled === false
            ? 'Enable Windows PC notifications in Settings. '
            : 'Missing PC alerts? Check Windows notification access. ');
          const access = el('button', 'ph-btn ph-btn-sm', 'Notification privacy');
          access.type = 'button';
          access.onclick = () => void dispatch('notification_privacy');
          hint.append(access);
          wrap.append(hint);
        }

        const list = el('div', 'ph-notif-list');
        if (notifFilter !== 'pc') {
          for (const link of (state.pending_handoffs || []).slice(0, 10)) {
            const row = el('div', 'ph-notif-item');
            row.dataset.handoffInbox = link.op_id;
            row.dataset.source = 'phone';
            const label = el('span', 'ph-notif-copy', link.title || link.url);
            label.title = link.url;
            const openBtn = el('button', 'ph-btn ph-btn-sm', 'Open');
            openBtn.onclick = () => void dispatch('open_handoff_url', { text: link.url });
            const copyBtn = el('button', 'ph-btn ph-btn-sm', 'Copy');
            copyBtn.title = link.url;
            copyBtn.onclick = () => void dispatch('copy_handoff_url', { text: link.url });
            row.append(label, openBtn, copyBtn);
            openOnPhone(row,link.url);
            list.append(row);
          }
        }
        if (!filtered.length && (notifFilter === 'pc' || !state.pending_handoffs?.length)) {
          const calm = el('div', 'ph-calm-empty');
          const emptyMsg = notifFilter === 'pc'
            ? 'All caught up — Windows PC notifications will appear here'
            : notifFilter === 'phone'
              ? `All caught up — notifications from ${phoneLabel} will appear here`
              : 'All caught up — PC and Phone notifications will appear here';
          calm.append(
            el('span', 'ph-calm-ring'),
            el('span', 'ph-calm-copy', emptyMsg)
          );
          list.append(calm);
        } else {
          for (const n of filtered.slice(0, 24)) {
            const item = el('div', 'ph-notif-item');
            item.dataset.source = n.source === 'pc' ? 'pc' : 'phone';
            bindSpotlight(item);
            const icon = makeAppIconBadge(n.app, n.icon_b64, n.accent_hex, 'ph-notif-icon');
            const copy = el('div', 'ph-notif-copy');
            const topRow = el('div', 'ph-notif-top');
            const srcBadge = el('span', 'ph-peek-source', n.source === 'pc' ? 'PC' : 'Phone');
            srcBadge.dataset.source = n.source === 'pc' ? 'pc' : 'phone';
            topRow.append(
              srcBadge,
              el('strong', 'ph-notif-title', n.title || n.app || 'Notification'),
              el('span', 'ph-notif-app', `${n.app || (n.source === 'pc' ? 'Windows' : 'Phone')} · ${formatRelTime(n.timestamp)}`)
            );
            copy.append(topRow, el('span', 'ph-notif-text', n.text || ''));
            const dis = el('button', 'ph-dismiss', '×');
            dis.type = 'button';
            dis.title = 'Dismiss notification';
            dis.setAttribute('aria-label', 'Dismiss notification');
            dis.dataset.phoneDismiss = n.id;
            dis.onclick = () => void dispatch('dismiss_notification', { id: n.id });
            item.append(icon, copy);
            openOnPhone(copy,n.text);
            replyButton(item,n);
            item.append(dis);
            list.append(item);
          }
        }
        wrap.append(list);
        return wrap;
      }

      if (alertsOnly) {
        const body = el('div', 'ph-conn-stage ph-unpaired-alerts');
        const head = el('div', 'ph-conn-head');
        const idCol = el('div', 'ph-conn-id');
        idCol.append(el('strong', 'ph-device-name', 'Notifications'));
        const pairBtn = el('button', 'ph-btn ph-btn-sm', 'Pair Phone');
        pairBtn.type = 'button';
        pairBtn.onclick = () => {
          hooks.onTab?.('phone');
        };
        head.append(idCol);
        if (conn.status === 'unpaired' && s.phone_bridge_enabled !== false) head.append(pairBtn);
        body.append(head, renderUnifiedNotificationsView('Phone'));
        root.append(body);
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
        const forgetBtn = el('button', 'ph-btn ph-btn-sm', 'Forget / Pair New');
        forgetBtn.type = 'button';
        forgetBtn.dataset.phoneAction = 'forget_prompt';
        forgetBtn.onclick = () => {
          confirmForget = !confirmForget;
          render();
        };
        const discActions = el('div', 'ph-clip-actions');
        discActions.append(forgetBtn, retry);
        const row = el('div', 'ph-disc-foot');
        row.append(pills, discActions);
        card.append(row);
        if (confirmForget) {
          const phoneName = state.paired?.phone_name || 'this phone';
          const bar = el('div', 'ph-forget-bar');
          bar.append(el('span', '', `Forget ${phoneName} and pair a new phone?`));
          const acts = el('div', 'ph-forget-actions');
          const yes = el('button', 'ph-btn ph-btn-sm ph-btn-danger', 'Confirm');
          yes.type = 'button';
          yes.dataset.phoneAction = 'confirm_forget';
          yes.onclick = () => void forgetAndPairNew();
          const no = el('button', 'ph-btn ph-btn-sm', 'Cancel');
          no.type = 'button';
          no.dataset.phoneAction = 'cancel_forget';
          no.onclick = () => {
            confirmForget = false;
            render();
          };
          acts.append(yes, no);
          bar.append(acts);
          card.append(bar);
        }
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
      const ringBtn = el('button', 'ph-ring-btn');
      ringBtn.type = 'button';
      ringBtn.dataset.phoneAction = 'ring_toggle';
      ringBtn.dataset.ringing = String(!!state.ringing);
      ringBtn.setAttribute('aria-pressed', String(!!state.ringing));
      ringBtn.title = state.ringing ? `Stop ringing ${phoneName}` : `Ring ${phoneName}`;
      ringBtn.setAttribute('aria-label', ringBtn.title);
      ringBtn.append(
        el('span', 'ph-ring-sonar ph-ring-sonar-1'),
        el('span', 'ph-ring-sonar ph-ring-sonar-2'),
        navIcon('output')
      );
      ringBtn.onclick = () => void dispatch(state.ringing ? 'ring_stop' : 'ring_start');

      const forgetConn = el('button', 'ph-btn ph-btn-sm', 'Forget');
      forgetConn.type = 'button';
      forgetConn.title = 'Forget phone and pair a new phone';
      forgetConn.dataset.phoneAction = 'forget_prompt';
      forgetConn.onclick = () => {
        confirmForget = !confirmForget;
        render();
      };
      statusCol.append(
        renderTierStrip(),
        conn.battery_pct == null ? document.createTextNode("Waiting for phone…") : makeBatteryRing(conn.battery_pct, conn.charging),
        ringBtn,
        forgetConn
      );
      head.append(idCol, statusCol);
      body.append(head);

      if (confirmForget) {
        const bar = el('div', 'ph-forget-bar');
        bar.append(el('span', '', `Forget ${phoneName} and pair new?`));
        const acts = el('div', 'ph-forget-actions');
        const yes = el('button', 'ph-btn ph-btn-sm ph-btn-danger', 'Confirm');
        yes.type = 'button';
        yes.dataset.phoneAction = 'confirm_forget';
        yes.onclick = () => void forgetAndPairNew();
        const no = el('button', 'ph-btn ph-btn-sm', 'Cancel');
        no.type = 'button';
        no.dataset.phoneAction = 'cancel_forget';
        no.onclick = () => {
          confirmForget = false;
          render();
        };
        acts.append(yes, no);
        bar.append(acts);
        body.append(bar);
      }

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
        const latest = state.last_clipboard.sensitive ? 'Sensitive phone clip' : state.last_clipboard.text;
        const txt = el('span', 'ph-clip-text', latest.replace(/\s+/g, ' ').trim());
        txt.title = latest.slice(0, 240);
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
      if (!state.last_clipboard?.sensitive) openOnPhone(clipActions,state.last_clipboard?.text);

      if (state.last_clipboard?.id && state.last_clipboard.direction !== 'from_pc') {
        const latestId = state.last_clipboard.id;
        const copyClip = el('button', 'ph-btn ph-btn-sm', 'Copy');
        copyClip.type = 'button';
        copyClip.dataset.phoneAction = 'copy_phone_clipboard';
        copyClip.onclick = () => void dispatch('copy_phone_clipboard', { id: latestId });
        clipActions.append(copyClip);
      }
      clipBar.append(clipMeta, clipActions);
      body.append(clipBar);

      // 3. Segmented Sub-tabs (Notifications | Clipboard | Photos)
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
          editor = null;
          subtab = id;
          render();
        };
        return b;
      };
      const vaultItems = Array.isArray(state.phone_clipboard_history) ? state.phone_clipboard_history : [];
      const combinedNotifCount = (state.notifications || []).length + (state.pc_notifications || []).length;
      tabs.append(
        mkTab('notifications', 'Notifications', combinedNotifCount),
        mkTab('clipboard', 'Clipboard', vaultItems.length),
        mkTab('gallery', 'Photos', state.gallery.length)
      );
      body.append(tabs);

      // 4. Content Area
      const content = el('div', 'ph-subcontent');
      if (subtab === 'notifications') {
        content.append(renderUnifiedNotificationsView(phoneName));
      } else if (subtab === 'clipboard') {
        const wrap = el('div', 'ph-vault-wrap');
        wrap.dataset.phoneClipboardVault = 'true';
        const vHead = el('div', 'ph-vault-head');
        vHead.append(el('span', '', s.phone_auto_clipboard?'Unified: latest copy syncs to Windows Ctrl+V. Select a clip or copy it.':'Separate: choose a clip to paste without replacing Windows Ctrl+V.'));
        if(window.ClipboardView){
          const pill=el('div','ph-vault-toggle');
          pill.setAttribute('role','group');pill.setAttribute('aria-label','Clipboard view');
          for(const [k,label] of [['list','List'],['large','Large Icons']]){
            const b=el('button','ph-btn ph-btn-sm',label);b.type='button';
            b.setAttribute('aria-pressed',String(ClipboardView.mode()===k));
            b.onclick=()=>{ClipboardView.setMode(k);render()};pill.append(b);
          }
          vHead.append(pill);
        }
        if (vaultItems.length) {
          const clr = el('button', 'ph-btn ph-btn-sm', 'Clear');
          clr.type = 'button';
          clr.dataset.phoneAction = 'clear_phone_clipboard';
          clr.onclick = () => void dispatch('clear_phone_clipboard');
          vHead.append(clr);
        }
        wrap.append(vHead);
        if (!vaultItems.length) {
          const calm = el('div', 'ph-calm-empty');
          calm.append(
            el('span', 'ph-calm-copy', `Phone Clipboard Vault is empty — text & screenshots from ${phoneName} appear here`)
          );
          wrap.append(calm);
        } else {
          const list = el('div', 'ph-vault-list');
          list.classList.toggle('ph-vault-large',window.ClipboardView?.mode()==='large');
          list.addEventListener('wheel',e=>{if(list.classList.contains('ph-vault-large')&&Math.abs(e.deltaY)>Math.abs(e.deltaX)){e.preventDefault();list.scrollLeft+=e.deltaY}},{passive:false});
          for (const entry of vaultItems) {
            const row = el('div', 'ph-vault-item');
            row.dataset.clipKind = entry.kind || 'text';
            row.dataset.clipId = entry.id || '';
            bindSpotlight(row);
            row.onclick = () => void dispatch('paste_phone_clipboard', { id: entry.id });

            if (entry.kind === 'image') {
              const th = el('div', 'ph-vault-thumb');
              if (SAFE_THUMB_RE.test(entry.thumb_data_url || '')) {
                const img = el('img');
                img.alt = entry.source === 'screenshot' ? 'Phone screenshot' : 'Phone clipboard image';
                img.src = entry.thumb_data_url;
                th.append(img);
              } else {
                th.append(el('span', 'ph-thumb-fallback', 'IMG'));
              }
              const copy = el('div', 'ph-vault-copy');
              const label = entry.source === 'screenshot'
                ? `Screenshot · ${entry.width || 0}×${entry.height || 0}`
                : `Image · ${entry.width || 0}×${entry.height || 0}`;
              copy.append(
                el('span', 'ph-vault-text', label),
                el('span', 'ph-vault-meta', `${entry.source === 'screenshot' ? 'Screenshot' : 'Image'} · ${formatRelTime(entry.timestamp)}`)
              );
              row.append(th, copy);
            } else {
              const copy = el('div', 'ph-vault-copy');
              const cleanTxt = entry.sensitive
                ? '•••••••• (sensitive snippet)'
                : String(entry.text || '').replace(/\s+/g, ' ').trim();
              copy.append(
                el('span', 'ph-vault-text', cleanTxt || 'Text snippet'),
                el('span', 'ph-vault-meta', `Text · ${formatRelTime(entry.timestamp)}`)
              );
              row.append(copy);
            }

            const copyPcBtn = el('button', 'ph-btn ph-btn-sm', 'Copy to PC');
            copyPcBtn.type = 'button';
            copyPcBtn.dataset.phoneAction = 'copy_phone_clipboard';
            copyPcBtn.onclick = e => {
              e.stopPropagation();
              void dispatch('copy_phone_clipboard', { id: entry.id });
            };
            if (!entry.sensitive) openOnPhone(row,entry.text);
            row.append(copyPcBtn);
            if(entry.kind==='image'&&native?.core?.invoke){
              const drag=el('button','ph-btn ph-btn-sm','Drag');drag.type='button';drag.dataset.phoneAction='clipboard_start_drag';
              const start=()=>native.core.invoke('clipboard_start_drag',{id:entry.id}).catch(e=>flash(e));
              window.ShelfView?.draggable(drag,entry,{interact:()=>{},act:start});
              drag.onclick=e=>{e.stopPropagation();void start()};
              // Do not trigger the parent row's paste on a drag/click.
              drag.addEventListener('click',e=>e.stopPropagation());
              row.append(drag);
            }
            const remove=el('button','ph-btn ph-btn-sm','Delete');remove.type='button';remove.dataset.phoneAction='remove_phone_clipboard';
            remove.onclick=e=>{e.stopPropagation();void dispatch('remove_phone_clipboard',{id:entry.id})};row.append(remove);
            list.append(row);
          }
          wrap.append(list);
        }
        content.append(wrap);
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
            const clipBtn = el('button', 'ph-thumb-save ph-thumb-clip', 'Clipboard');
            clipBtn.type = 'button';
            clipBtn.title = 'Send to Phone Clipboard Vault for Ctrl+Shift+V';
            clipBtn.onclick = () => void dispatch('gallery_clipboard', { id: g.id });
            tile.append(clipBtn, saveBtn);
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
      root.dataset.subtab=subtab;
      const scroll=pendingScroll||oldScroll;
      if(scroll){
        content.scrollTop=scroll.top;
        const rail=content.querySelector('.ph-vault-list');if(rail)rail.scrollLeft=scroll.left;
        if(pendingScroll&&content.childElementCount)pendingScroll=null;
      }
      if(focusId&&focusAction){
        const row=[...root.querySelectorAll('[data-clip-id]')].find(e=>e.dataset.clipId===focusId);
        [...(row?.querySelectorAll('button')||[])].find(e=>e.dataset.phoneAction===focusAction)?.focus({preventScroll:true});
      }
    }

    async function forgetAndPairNew() {
      confirmForget = false;
      await dispatch('unpair');
      await dispatch('begin_pairing');
      await dispatch('generate_otp');
    }

    function setSubtab(nextTab) {
      if (['notifications', 'clipboard', 'gallery'].includes(nextTab)) {
        subtab = nextTab;
        if (nextTab === 'notifications' && (state.connection?.status || 'unpaired') === 'unpaired') {
          alertsOnly = true;
        }
        if (active) render();
      }
    }

    function open(alerts = false, remembered = null) {
      alertsOnly = alerts;
      if(!alerts&&remembered?.subtab)subtab=remembered.subtab;
      pendingScroll=remembered?.scroll||null;
      if (alerts) { subtab = 'notifications'; notifFilter = 'all'; }
      clearPeek();
      active = true;
      host.dataset.phonePanel = 'true';
      root.hidden = false;
      syncIslandMode();
      window.LivingGlass?.sweep?.(document.getElementById('island'));
      render();
      if (native?.core?.invoke) {
        if (!alertsOnly && (state.connection?.status || 'unpaired') === 'unpaired') {
          void dispatch('begin_pairing');
        } else {
          void dispatch('snapshot');
        }
      }
    }

    function close() {
      if (!active) return;
      active = false;
      copyHoldUntil=0;clearTimeout(copyHoldTimer);
      editor = null;
      const wasAlerts = alertsOnly;
      alertsOnly = false;
      qrEnlarged = false;
      clearInterval(otpTickTimer);
      otpTickTimer = null;
      root.hidden = true;
      root.replaceChildren();pendingScroll=null;
      delete host.dataset.phonePanel;
      hooks.onModeChange?.(null);
      if (!wasAlerts && native?.core?.invoke && (state.connection?.status || 'unpaired') === 'unpaired') {
        void dispatch('stop_pairing');
      }
    }

    function back() {
      if(editor) return endReply();
      const tab = alertsOnly ? 'alerts' : 'phone';
      close();
      host.querySelector('[data-kind="' + tab + '"]')?.focus({ preventScroll: true });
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
      if(safe())return;
      if (!n) return;
      const source = n.source === 'pc' ? 'pc' : 'phone';
      if (source === 'pc') {
        const entry = {
          id: n.id || `pc-${Date.now()}`,
          source: 'pc',
          app: n.app || 'Windows',
          title: n.title || n.app || 'Notification',
          text: n.text || '',
          timestamp: n.timestamp || Math.floor(Date.now() / 1000),
          timestamp_ms: n.timestamp_ms || Date.now(),
        };
        const rest = (state.pc_notifications || []).filter(item => item.id !== entry.id);
        state = { ...state, pc_notifications: [entry, ...rest].slice(0, 30) };
        if (active && subtab === 'notifications') render();
      }
      showPeek({
        source,
        app: n.app || (source === 'pc' ? 'Windows' : 'Phone'),
        title: n.title || n.app || (source === 'pc' ? 'Notification' : 'Phone'),
        text: n.text || '',
        timestamp: n.timestamp,
        id: n.id,
        can_reply:n.can_reply,
        action_revision:n.action_revision,
        icon_b64: n.icon_b64,
        accent_hex: n.accent_hex,
        isClipboard: false,
        canCopy: false,
      });
    }

    function handleIncomingClipboard(c) {
      if(safe())return;
      if (!c) return;
      const from = c.phone_name || state.connection?.phone_name || state.paired?.phone_name || 'Phone';
      const isImage = c.kind === 'image';
      const title = c.auto_copied
        ? `Copied from ${from}`
        : isImage
          ? `Screenshot from ${from}`
          : `Saved to Phone Vault`;
      const preview = c.sensitive ? 'Sensitive phone clip \u00b7 Ctrl+Shift+V to paste' : String(c.text || '').replace(/\s+/g, ' ').trim().slice(0, 84);
      showPeek({
        source: 'phone',
        app: from,
        title,
        text: preview || (isImage ? 'Image saved to Phone Clipboard Vault' : 'Press Ctrl+Shift+V to paste'),
        timestamp: c.timestamp,
        thumb_data_url: isImage ? c.thumb_data_url : null,
        clipId: c.id || null,
        isClipboard: true,
        canCopy: !c.auto_copied,
      });
      if (active) {
        setClipStatus(c.auto_copied ? `Copied from ${from} ✓` : `Saved to Phone Vault (${from})`);
      }
    }

    function handleIncomingToast(t) {
      if(safe())return;
      if (!t) return;
      showPeek({
        source: t.source === 'pc' ? 'pc' : 'phone',
        app: 'Clipboard',
        title: t.title || 'Phone Clipboard',
        text: t.text || 'Pasted from phone',
        timestamp: t.timestamp,
        isClipboard: true,
        canCopy: false,
      });
    }

    function handleIncomingHandoff(h) {
      if(safe())return;
      if (!h || !h.url) return;
      const from = h.phone_name || state.connection?.phone_name || state.paired?.phone_name || 'Phone';
      const domain = h.domain || (() => {
        try { return new URL(h.url).hostname.replace(/^www\./, ''); } catch { return 'Link'; }
      })();
      const appLabel = h.source_app || domain || 'Link';
      const tsBadge = Number.isFinite(Number(h.timestamp_sec)) && Number(h.timestamp_sec) > 0
        ? `${appLabel} · ${formatTimestampSec(h.timestamp_sec)}`
        : appLabel;
      const title = h.auto_opened
        ? `Opened from ${from}`
        : (h.title || domain || 'Link from phone');
      const text = h.auto_opened
        ? (h.title ? `${h.title} · ${domain}` : h.url)
        : h.url;
      showPeek({
        source: 'phone',
        app: appLabel,
        domain,
        title,
        text,
        url: h.url,
        id: h.op_id ? `handoff:${h.op_id}` : undefined,
        timestamp: h.timestamp,
        isHandoff: true,
        handoffBadge: tsBadge,
        autoOpened: !!h.auto_opened,
        accent_hex: '#38bdf8',
      });
    }

    if (native?.event?.listen) {
      const listen=(name,fn)=>Promise.resolve().then(()=>native.event.listen(name,e=>{if(!dead)fn(e)})).then(off=>{if(dead)off?.();else unlisteners.push(off)}).catch(()=>{});
      const initialEpoch=snapshotRevision;
      Promise.allSettled([
        listen('phone:updated', e => {++snapshotRevision;applySnapshot(e.payload)}),
        listen('phone:notification', e => {++snapshotRevision;handleIncomingNotification({ ...e.payload, source: 'phone' })}),
        listen('notch:notification', e => {++snapshotRevision;handleIncomingNotification(e.payload)}),
        listen('phone:clipboard', e => {++snapshotRevision;handleIncomingClipboard(e.payload)}),
        listen('phone:toast', e => handleIncomingToast(e.payload)),
        listen('phone:gallery_save_result', e => handleGallerySaveResult(e.payload)),
        listen('phone:open_clipboard_vault', () => hooks.onOpenClipboardVault?.()),
        listen('notch:open-notifications', () => hooks.onOpenNotifications?.()),
        listen('phone:beam_progress', e => renderBeamBanner(e.payload)),
        listen('phone:handoff', e => handleIncomingHandoff(e.payload)),
        listen('phone:call_state', e => renderCallBanner(e.payload)),
      ]).then(async()=>{
        try {
          const snap=await native.core.invoke('phone_bridge_state');
          if(!dead&&(snapshotRevision===initialEpoch||Number.isSafeInteger(snap?.snapshot_revision)&&snap.snapshot_revision>=latestServerRevision))applySnapshot(snap);
        }catch{}
      });
    } else {
      window.addEventListener('phone-preview:state', e => applySnapshot(e.detail), { signal });
      window.addEventListener('phone-preview:notification', e => handleIncomingNotification({ ...e.detail, source: 'phone' }), { signal });
      window.addEventListener('notch-preview:notification', e => handleIncomingNotification(e.detail), { signal });
      window.addEventListener('phone-preview:clipboard', e => handleIncomingClipboard(e.detail), { signal });
      window.addEventListener('phone-preview:toast', e => handleIncomingToast(e.detail), { signal });
      window.addEventListener('phone-preview:gallery_save_result', e => handleGallerySaveResult(e.detail), { signal });
      window.addEventListener('phone-preview:open_clipboard_vault', () => hooks.onOpenClipboardVault?.(), { signal });
      window.addEventListener('notch-preview:open-notifications', () => hooks.onOpenNotifications?.(), { signal });
      window.addEventListener('phone-preview:beam_progress', e => renderBeamBanner(e.detail), { signal });
      window.addEventListener('phone-preview:handoff', e => handleIncomingHandoff(e.detail), { signal });
      window.addEventListener('phone-preview:call_state', e => renderCallBanner(e.detail), { signal });
    }

    function destroy() {
      if (dead) return;
      dead = true;
      ac.abort();
      clearTimeout(toastTimer);
      clearTimeout(clipStatusTimer);
      clearInterval(otpTickTimer);
      clearPeek();
      clearCallBanner();
      clearBeamBanner();
      close();
      unlisteners.forEach(fn => typeof fn === 'function' && fn());
      unlisteners = [];
      root.remove();
    }

    return {
      open,
      remember(){const content=root.querySelector('.ph-subcontent'),list=root.querySelector('.ph-vault-list');return safe()?null:{subtab,scroll:{top:content?.scrollTop||0,left:list?.scrollLeft||0}}},
      get tab(){return alertsOnly?'alerts':'phone'},
      close,
      back,
      sync,
      setSubtab,
      clearPeek,
      peekHover,
      destroy,
      get copyHold() { return copyHoldUntil>performance.now(); },
      get editing() { return !!editor?.isConnected||copyHoldUntil>performance.now(); },
      get active() { return active; },
    };
  }

  window.PhoneHUD = Object.freeze({ mount });
})();
