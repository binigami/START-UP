/* Living-Glass Phone Bridge HUD + collapsed notification/clipboard peek pill. */
(() => {
  'use strict';

  const FALLBACK_QR_SVG =
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 29 29" shape-rendering="crispEdges" role="img" aria-label="Phone pairing QR code">' +
    '<rect width="29" height="29" rx="2" fill="#ffffff"/>' +
    '<path fill="#0b0e16" d="M2,2h7v7h-7zM3,3v5h5v-5zM4,4h3v3h-3zM20,2h7v7h-7zM21,3v5h5v-5zM22,4h3v3h-3zM2,20h7v7h-7zM3,21v5h5v-5zM4,22h3v3h-3z' +
    'M11,2h2v2h-2zM15,2h3v1h-3zM12,5h2v2h-2zM16,5h2v3h-2zM10,8h4v2h-4zM2,11h3v2h-3zM7,11h2v3h-2zM11,11h3v3h-3zM16,11h2v2h-2zM20,11h4v2h-4z' +
    'M25,11h2v3h-2zM3,15h3v2h-3zM8,15h4v2h-4zM14,15h3v3h-3zM19,15h2v2h-2zM23,15h4v2h-4zM11,19h2v3h-2zM15,19h4v2h-4zM21,19h3v2h-3zM12,23h3v4h-3zM17,22h2v5h-2zM21,23h6v2h-6zM23,26h4v1h-4z"/>' +
    '</svg>';

  const el = (tag, cls, text) => {
    const n = document.createElement(tag);
    if (cls) n.className = cls;
    if (text != null) n.textContent = text;
    return n;
  };

  function navIcon(name) {
    return window.MediaHUD?.icon ? window.MediaHUD.icon(name) : el('span', '', name[0].toUpperCase());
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
      const fallback = el('span', 'ph-qr-err', 'QR unavailable');
      container.append(fallback);
    }
  }

  function transportLabel(t) {
    if (t === 'wifi') return 'Wi-Fi';
    if (t === 'bluetooth') return 'BT';
    if (t === 'usb') return 'USB';
    return 'LINK';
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
    let toastTimer = null;
    let peekTimer = null;
    let unlisteners = [];

    let state = {
      enabled: true,
      connection: { status: 'unpaired' },
      paired: null,
      notifications: [],
      gallery: [],
      last_clipboard: null,
      qr_svg: FALLBACK_QR_SVG,
      manual_code: 'STARTUP-PAIR-PREVIEW',
      pc_name: 'This PC',
      port: 47821,
      adb_port: 47822,
    };

    const isQuiet = () => {
      const s = getSettings?.() || {};
      return (
        s.reduce_motion_mode === 'on' ||
        s.motion_profile === 'battery' ||
        document.documentElement.dataset.quiet === 'true' ||
        document.documentElement.dataset.coreReduced === 'true' ||
        matchMedia('(prefers-reduced-motion: reduce)').matches
      );
    };

    function flash(msg) {
      clearTimeout(toastTimer);
      root.querySelector('.ph-toast')?.remove();
      const t = el('span', 'ph-toast', String(msg));
      t.setAttribute('role', 'status');
      root.append(t);
      toastTimer = setTimeout(() => t.remove(), 2200);
    }

    function clearPeek() {
      clearTimeout(peekTimer);
      peekTimer = null;
      const opener = document.getElementById('bar-opener');
      if (opener) {
        opener.querySelector('.ph-peek')?.remove();
        delete opener.dataset.phonePeek;
      }
    }

    function showPeek({ title, subtitle, id }) {
      const s = getSettings?.() || {};
      if (s.phone_bridge_enabled === false) return;
      const island = document.getElementById('island');
      const opener = document.getElementById('bar-opener');
      if (!island || !opener || island.dataset.s !== 'idle') return;
      clearPeek();
      opener.dataset.phonePeek = 'true';
      const peek = el('div', 'ph-peek');
      peek.dataset.shellNoDrag = '';
      const dot = el('i', 'ph-peek-dot');
      const body = el('div', 'ph-peek-copy');
      body.append(
        el('strong', 'ph-peek-title', title || 'Phone'),
        el('span', 'ph-peek-sub', subtitle || '')
      );
      const dismiss = el('button', 'ph-peek-close', '×');
      dismiss.type = 'button';
      dismiss.setAttribute('aria-label', 'Dismiss peek');
      dismiss.onclick = e => {
        e.stopPropagation();
        clearPeek();
        if (id) void dispatch('dismiss_notification', { id });
      };
      peek.append(dot, body, dismiss);
      opener.append(peek);
      window.LivingGlass?.sweep?.(island);
      peekTimer = setTimeout(() => clearPeek(), 4200);
    }

    function applySnapshot(next) {
      if (!next || typeof next !== 'object') return;
      state = {
        ...state,
        ...next,
        notifications: Array.isArray(next.notifications) ? next.notifications : state.notifications,
        gallery: Array.isArray(next.gallery) ? next.gallery : state.gallery,
      };
      if (active) render();
    }

    async function dispatch(action, extra = {}) {
      if (native?.core?.invoke) {
        try {
          const snap = await native.core.invoke('phone_bridge_action', {
            action,
            id: extra.id ?? null,
            text: extra.text ?? null,
          });
          applySnapshot(snap);
          if (action === 'send_clipboard') flash('Clipboard sent to phone');
          else if (action === 'copy_phone_clipboard') flash('Copied to PC clipboard');
          else if (action === 'save_to_shelf') flash('Saving photo to Shelf…');
          else if (action === 'reconnect') flash('Reconnecting…');
        } catch (err) {
          flash(typeof err === 'string' ? err : err?.message || 'Action failed');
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
      } else if (action === 'send_clipboard') {
        flash('Clipboard sent to phone');
      } else if (action === 'copy_phone_clipboard') {
        flash('Copied to PC clipboard');
      } else if (action === 'save_to_shelf') {
        flash('Saved to File Shelf');
      } else if (action === 'reconnect') {
        flash('Retrying Wi-Fi, BT, USB…');
      } else if (action === 'regenerate_pairing') {
        flash('Pairing code refreshed');
      }
    }

    function render() {
      if (!active) return;
      const s = getSettings?.() || {};
      const quiet = isQuiet();
      const conn = state.connection || { status: 'unpaired' };
      root.dataset.quiet = String(quiet);
      root.dataset.status = conn.status || 'unpaired';
      root.replaceChildren();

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

      const badgeLabel =
        conn.status === 'connected'
          ? transportLabel(conn.transport)
          : conn.status === 'connecting'
            ? 'LINKING'
            : conn.status === 'disconnected'
              ? 'OFFLINE'
              : 'PAIR';
      const badge = el('span', 'ph-strip-badge', badgeLabel);
      if (conn.status === 'connected' && conn.transport) badge.dataset.transport = conn.transport;
      strip.append(badge);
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
        const stage = el('div', 'ph-pair-stage');
        const qrFrame = el('div', 'ph-qr-frame');
        qrFrame.dataset.phoneQr = 'true';
        mountSafeSvg(qrFrame, state.qr_svg);

        const copy = el('div', 'ph-pair-copy');
        copy.append(
          el('strong', 'ph-pair-title', 'Pair Android Companion'),
          el('p', 'ph-pair-desc', 'Scan offline QR over Wi-Fi, Hotspot, Bluetooth, or USB.')
        );
        const actions = el('div', 'ph-pair-actions');
        const copyBtn = el('button', 'ph-btn ph-btn-primary', 'Copy code');
        copyBtn.type = 'button';
        copyBtn.dataset.phoneAction = 'copy_code';
        copyBtn.onclick = async () => {
          try {
            await navigator.clipboard.writeText(state.manual_code || '');
            flash('Manual pairing code copied');
          } catch {
            flash('Code ready in Settings');
          }
        };
        const refreshBtn = el('button', 'ph-btn', 'Refresh');
        refreshBtn.type = 'button';
        refreshBtn.dataset.phoneAction = 'regenerate_pairing';
        refreshBtn.onclick = () => void dispatch('regenerate_pairing');
        actions.append(copyBtn, refreshBtn);
        copy.append(actions);
        stage.append(qrFrame, copy);
        root.append(stage);
        return;
      }

      if (conn.status === 'connecting') {
        const card = el('div', 'ph-card ph-disc-card');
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
        const retry = el('button', 'ph-btn ph-btn-primary', 'Retry');
        retry.type = 'button';
        retry.dataset.phoneAction = 'reconnect';
        retry.onclick = () => void dispatch('reconnect');
        const row = el('div', 'ph-disc-foot');
        row.append(pills, retry);
        card.append(row);
        root.append(card);
        return;
      }

      // Connected View
      const body = el('div', 'ph-conn-stage');
      const head = el('div', 'ph-conn-head');
      const idCol = el('div', 'ph-conn-id');
      const name = el('strong', 'ph-device-name', conn.phone_name || state.paired?.phone_name || 'Phone');
      const transport = el('span', 'ph-transport', transportLabel(conn.transport));
      transport.dataset.transport = conn.transport || 'wifi';
      const pct = Math.max(0, Math.min(100, Number(conn.battery_pct) || 0));
      const batt = el('span', 'ph-battery', `${conn.charging ? '⚡ ' : ''}${pct}%`);
      batt.dataset.charging = String(!!conn.charging);
      idCol.append(name, transport, batt);

      const quickActions = el('div', 'ph-conn-actions');
      const sendClip = el('button', 'ph-btn ph-btn-primary ph-btn-sm', 'Send Clipboard');
      sendClip.type = 'button';
      sendClip.dataset.phoneAction = 'send_clipboard';
      sendClip.onclick = () => void dispatch('send_clipboard');
      quickActions.append(sendClip);

      if (state.last_clipboard?.text) {
        const copyClip = el('button', 'ph-btn ph-btn-sm', 'Copy Phone');
        copyClip.type = 'button';
        copyClip.title = state.last_clipboard.text.slice(0, 120);
        copyClip.dataset.phoneAction = 'copy_phone_clipboard';
        copyClip.onclick = () => void dispatch('copy_phone_clipboard');
        quickActions.append(copyClip);
      }

      head.append(idCol, quickActions);
      body.append(head);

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
        mkTab('gallery', 'Recent Photos', state.gallery.length)
      );
      body.append(tabs);

      const content = el('div', 'ph-subcontent');
      if (subtab === 'notifications') {
        const list = el('div', 'ph-notif-list');
        if (!state.notifications.length) {
          list.append(el('div', 'ph-muted', 'No active phone notifications'));
        } else {
          for (const n of state.notifications.slice(0, 8)) {
            const item = el('div', 'ph-notif-item');
            const copy = el('div', 'ph-notif-copy');
            copy.append(
              el('span', 'ph-notif-app', n.app || 'Phone'),
              el('strong', 'ph-notif-title', n.title || ''),
              el('span', 'ph-notif-text', n.text || '')
            );
            const dis = el('button', 'ph-dismiss', '×');
            dis.type = 'button';
            dis.title = 'Dismiss notification';
            dis.setAttribute('aria-label', 'Dismiss notification');
            dis.dataset.phoneDismiss = n.id;
            dis.onclick = () => void dispatch('dismiss_notification', { id: n.id });
            item.append(copy, dis);
            list.append(item);
          }
        }
        content.append(list);
      } else {
        const grid = el('div', 'ph-gallery-grid');
        grid.dataset.phoneGallery = 'true';
        if (!state.gallery.length) {
          const empty = el('div', 'ph-muted', 'No recent photos synced yet');
          const ref = el('button', 'ph-btn ph-btn-sm', 'Refresh');
          ref.type = 'button';
          ref.onclick = () => void dispatch('refresh_gallery');
          grid.append(empty, ref);
        } else {
          for (const g of state.gallery.slice(0, 12)) {
            const tile = el('div', 'ph-thumb');
            if (/^data:image\/(jpeg|png|webp|gif);base64,/.test(g.thumb_data_url || '')) {
              const img = el('img');
              img.alt = g.name || 'Recent photo';
              img.src = g.thumb_data_url;
              tile.append(img);
            } else {
              tile.append(el('span', 'ph-thumb-fallback', g.name?.slice(0, 10) || 'IMG'));
            }
            const saveBtn = el('button', 'ph-thumb-save', 'Shelf');
            saveBtn.type = 'button';
            saveBtn.title = 'Save to File Shelf';
            saveBtn.dataset.phoneSave = g.id;
            saveBtn.onclick = () => void dispatch('save_to_shelf', { id: g.id });
            tile.append(saveBtn);
            grid.append(tile);
          }
        }
        content.append(grid);
      }

      body.append(content);
      root.append(body);
    }

    function open() {
      clearPeek();
      active = true;
      host.dataset.phonePanel = 'true';
      root.hidden = false;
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
      root.hidden = true;
      root.replaceChildren();
      delete host.dataset.phonePanel;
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
        back();
      }
    }, { capture: true, signal });

    if (native?.event?.listen) {
      Promise.all([
        native.event.listen('phone:updated', e => applySnapshot(e.payload)),
        native.event.listen('phone:notification', e => {
          const n = e.payload;
          if (n) showPeek({ title: `${n.app || 'Phone'} · ${n.title || ''}`.trim(), subtitle: n.text, id: n.id });
        }),
        native.event.listen('phone:clipboard', e => {
          const c = e.payload;
          showPeek({
            title: 'Phone clipboard received',
            subtitle: c?.auto_copied ? 'Copied to PC clipboard' : (c?.text || '').slice(0, 48),
          });
        }),
      ]).then(fns => {
        if (dead) fns.forEach(fn => typeof fn === 'function' && fn());
        else unlisteners = fns;
      });
      void native.core.invoke('phone_bridge_state').then(applySnapshot).catch(() => {});
    } else {
      window.addEventListener('phone-preview:state', e => applySnapshot(e.detail), { signal });
      window.addEventListener('phone-preview:notification', e => {
        const n = e.detail;
        if (n) showPeek({ title: `${n.app || 'Phone'} · ${n.title || ''}`.trim(), subtitle: n.text, id: n.id });
      }, { signal });
      window.addEventListener('phone-preview:clipboard', e => {
        const c = e.detail;
        showPeek({
          title: 'Phone clipboard received',
          subtitle: c?.auto_copied ? 'Copied to PC clipboard' : (c?.text || '').slice(0, 48),
        });
      }, { signal });
    }

    function destroy() {
      if (dead) return;
      dead = true;
      ac.abort();
      clearTimeout(toastTimer);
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
      destroy,
      get active() { return active; },
    };
  }

  window.PhoneHUD = Object.freeze({ mount });
})();
