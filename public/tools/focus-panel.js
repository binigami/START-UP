/* Living Focus & Pomodoro HUD + resting pill countdown badge. */
(() => {
  'use strict';
  const NS = 'http://www.w3.org/2000/svg';
  const PRESETS = [
    ['15m', '15m', 900, false],
    ['25m', '25m', 1500, false],
    ['50m', '50m', 3000, false],
    ['break', 'Break', 300, true],
  ];
  const R = 42;
  const CIRC = 2 * Math.PI * R;
  const MINI_R = 5.5;
  const MINI_CIRC = 2 * Math.PI * MINI_R;

  const el = (tag, cls, text) => {
    const n = document.createElement(tag);
    if (cls) n.className = cls;
    if (text != null) n.textContent = text;
    return n;
  };
  const svgEl = (tag, attrs, parent) => {
    const n = document.createElementNS(NS, tag);
    for (const [k, v] of Object.entries(attrs)) n.setAttribute(k, String(v));
    if (parent) parent.append(n);
    return n;
  };
  const formatClock = secs => {
    const clamped = Math.max(0, Math.floor(Number(secs) || 0));
    const m = Math.floor(clamped / 60);
    const s = clamped % 60;
    return String(m).padStart(2, '0') + ':' + String(s).padStart(2, '0');
  };

  function playChime() {
    try {
      const Ctx = window.AudioContext || window.webkitAudioContext;
      if (!Ctx) return;
      const ctx = new Ctx();
      const now = ctx.currentTime;
      const notes = [528, 792];
      notes.forEach((freq, i) => {
        const osc = ctx.createOscillator();
        const gain = ctx.createGain();
        osc.type = 'sine';
        osc.frequency.setValueAtTime(freq, now + i * 0.14);
        gain.gain.setValueAtTime(0.0001, now + i * 0.14);
        gain.gain.exponentialRampToValueAtTime(0.07, now + i * 0.14 + 0.03);
        gain.gain.exponentialRampToValueAtTime(0.0001, now + i * 0.14 + 0.65);
        osc.connect(gain);
        gain.connect(ctx.destination);
        osc.start(now + i * 0.14);
        osc.stop(now + i * 0.14 + 0.68);
      });
      setTimeout(() => { void ctx.close().catch(() => {}); }, 1000);
    } catch {
      /* AudioContext unavailable or blocked in headless environment. */
    }
  }

  function mount(host, getSettings, hooks = {}) {
    const root = el('section', 'fc-panel');
    root.hidden = true;
    root.dataset.shellNoDrag = '';
    root.setAttribute('aria-label', 'Focus timer');
    host.append(root);

    const native = window.__TAURI__;
    const ac = new AbortController();
    const signal = ac.signal;
    let active = false;
    let dead = false;
    let unlisten = null;
    let localTimer = null;
    let lastPhase = 'idle';
    let editing = null; // null | 'min' | 'sec'
    let draftMin = '25';
    let draftSec = '00';
    let switchingField = false;

    let state = {
      phase: 'idle',
      preset: '25m',
      total_secs: 1500,
      remaining_secs: 1500,
      is_break: false,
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

    function stopLocalTick() {
      if (localTimer) {
        clearInterval(localTimer);
        localTimer = null;
      }
    }

    function applySnapshot(next) {
      if (!next || typeof next !== 'object') return;
      const prevPhase = lastPhase;
      state = {
        phase: next.phase || 'idle',
        preset: next.preset || '25m',
        total_secs: Math.max(1, Number(next.total_secs) || 1500),
        remaining_secs: Math.max(0, Number(next.remaining_secs) ?? 0),
        is_break: !!next.is_break,
      };
      lastPhase = state.phase;
      if (prevPhase !== 'complete' && state.phase === 'complete') {
        const s = getSettings?.() || {};
        if (s.focus_chime_enabled !== false) playChime();
        window.LivingGlass?.sweep?.(document.getElementById('island'));
      }
      updateRestingPill();
      if (active && !editing) render();
    }

    function updateRestingPill() {
      const opener = document.getElementById('bar-opener');
      if (!opener) return;
      const s = getSettings?.() || {};
      const show = state.phase === 'running' && s.focus_enabled !== false;
      if ((opener.dataset.focus === 'running') !== show) {
        if (show) opener.dataset.focus = 'running';
        else delete opener.dataset.focus;
      }
      let mini = opener.querySelector('.fc-mini');
      if (!show) {
        mini?.remove();
        return;
      }
      if (!mini) {
        mini = el('div', 'fc-mini');
        const dot = el('i', 'fc-mini-dot');
        const arc = svgEl('svg', { class: 'fc-mini-arc', viewBox: '0 0 14 14', 'aria-hidden': 'true' });
        svgEl('circle', { class: 'fc-mini-track', cx: 7, cy: 7, r: MINI_R }, arc);
        svgEl('circle', {
          class: 'fc-mini-fill',
          cx: 7,
          cy: 7,
          r: MINI_R,
          transform: 'rotate(-90 7 7)',
          'stroke-dasharray': MINI_CIRC.toFixed(2),
          'stroke-dashoffset': '0',
        }, arc);
        const time = el('span', 'fc-mini-time');
        mini.append(dot, arc, time);
        opener.append(mini);
      }
      const frac = state.total_secs > 0 ? Math.min(1, Math.max(0, state.remaining_secs / state.total_secs)) : 0;
      const fill = mini.querySelector('.fc-mini-fill');
      if (fill) fill.setAttribute('stroke-dashoffset', String((MINI_CIRC * (1 - frac)).toFixed(2)));
      const timeNode = mini.querySelector('.fc-mini-time');
      if (timeNode) timeNode.textContent = formatClock(state.remaining_secs);
    }

    async function dispatch(action, preset, minutes, seconds) {
      if (native?.core?.invoke) {
        try {
          const snap = await native.core.invoke('focus_action', {
            action,
            preset: preset ?? null,
            minutes: minutes ?? null,
            seconds: seconds ?? null,
          });
          applySnapshot(snap);
        } catch {
          /* Backend rejected or disabled. */
        }
        return;
      }
      // In-memory browser preview fallback
      const next = { ...state };
      if (action === 'set_custom') {
        stopLocalTick();
        const cm = Math.max(0, Math.min(180, Math.floor(Number(minutes) || 0)));
        const cs = Math.max(0, Math.min(59, Math.floor(Number(seconds) || 0)));
        const total = Math.max(5, Math.min(180 * 60 + 59, cm * 60 + cs));
        next.phase = 'idle';
        next.preset = 'custom';
        next.total_secs = total;
        next.remaining_secs = total;
        next.is_break = false;
      } else if (action === 'preset' && preset) {
        const found = PRESETS.find(p => p[0] === preset);
        if (found) {
          stopLocalTick();
          next.phase = 'idle';
          next.preset = found[0];
          next.total_secs = found[2];
          next.remaining_secs = found[2];
          next.is_break = found[3];
        }
      } else if (action === 'start' || (action === 'toggle' && (next.phase === 'idle' || next.phase === 'complete'))) {
        if (next.phase === 'complete' || next.remaining_secs === 0) next.remaining_secs = next.total_secs;
        next.phase = 'running';
        stopLocalTick();
        localTimer = setInterval(() => {
          if (state.phase !== 'running') { stopLocalTick(); return; }
          const rem = Math.max(0, state.remaining_secs - 1);
          applySnapshot({ ...state, remaining_secs: rem, phase: rem === 0 ? 'complete' : 'running' });
          if (rem === 0) stopLocalTick();
        }, 1000);
      } else if (action === 'pause' || (action === 'toggle' && next.phase === 'running')) {
        stopLocalTick();
        next.phase = 'paused';
      } else if (action === 'resume' || (action === 'toggle' && next.phase === 'paused')) {
        next.phase = 'running';
        stopLocalTick();
        localTimer = setInterval(() => {
          if (state.phase !== 'running') { stopLocalTick(); return; }
          const rem = Math.max(0, state.remaining_secs - 1);
          applySnapshot({ ...state, remaining_secs: rem, phase: rem === 0 ? 'complete' : 'running' });
          if (rem === 0) stopLocalTick();
        }, 1000);
      } else if (action === 'reset' || action === 'dismiss') {
        stopLocalTick();
        next.phase = 'idle';
        next.remaining_secs = next.total_secs;
      }
      applySnapshot(next);
    }

    function beginEdit(part) {
      const clamped = Math.max(0, Math.floor(Number(state.remaining_secs) || 0));
      const m = Math.floor(clamped / 60);
      const s = clamped % 60;
      const wasEditing = !!editing;
      if (!editing) {
        draftMin = String(m).padStart(2, '0');
        draftSec = String(s).padStart(2, '0');
      }
      editing = part;
      if (!wasEditing) hooks.onEditChange?.(true);
      if (state.phase === 'running') {
        void dispatch('pause');
      }
      render();
      const inp = root.querySelector(`.fc-digit-input[data-focus-input="${part}"]`);
      if (inp) {
        inp.focus({ preventScroll: true });
        inp.select();
      }
    }

    function cancelEdit() {
      if (!editing) return;
      editing = null;
      switchingField = false;
      hooks.onEditChange?.(false);
      render();
    }

    function commitEdit() {
      if (!editing) return;
      const cm = Math.max(0, Math.min(180, parseInt(draftMin, 10) || 0));
      const cs = Math.max(0, Math.min(59, parseInt(draftSec, 10) || 0));
      const total = Math.max(5, Math.min(180 * 60 + 59, cm * 60 + cs));
      const finalMin = Math.floor(total / 60);
      const finalSec = total % 60;
      editing = null;
      switchingField = false;
      hooks.onEditChange?.(false);
      void dispatch('set_custom', null, finalMin, finalSec);
    }

    function navIcon(name) {
      return window.MediaHUD?.icon ? window.MediaHUD.icon(name) : el('span', '', name[0].toUpperCase());
    }

    function render() {
      if (!active) return;
      const s = getSettings?.() || {};
      const quiet = isQuiet();
      root.dataset.quiet = String(quiet);
      root.dataset.phase = state.phase;
      root.replaceChildren();

      const strip = el('nav', 'fc-strip');
      strip.setAttribute('aria-label', 'Focus navigation');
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
      addTab('focus', 'Focus', () => {}, true);
      if (s.phone_bridge_enabled !== false) addTab('phone', 'Phone', () => hooks.onTab?.('phone'));
      addTab('settings', 'Settings', () => hooks.onSettings?.());

      const badgeText = state.phase === 'complete'
        ? 'DONE'
        : state.is_break
          ? 'BREAK'
          : state.phase === 'running'
            ? 'LIVE'
            : state.phase === 'paused'
              ? 'PAUSED'
              : 'FOCUS';
      strip.append(el('span', 'fc-strip-badge', badgeText));
      root.append(strip);

      if (s.focus_enabled === false) {
        const msg = el('div', 'fc-disabled-msg');
        msg.append(el('span', '', 'Focus timer is turned off in Settings.'));
        const btn = el('button', 'fc-btn', 'Open Settings');
        btn.type = 'button';
        btn.onclick = () => hooks.onSettings?.();
        msg.append(btn);
        root.append(msg);
        return;
      }

      const stage = el('div', 'fc-stage');
      const ringWrap = el('div', 'fc-ring-wrap');
      ringWrap.append(el('div', 'fc-bloom'));

      const progress = state.total_secs > 0
        ? Math.min(1, Math.max(0, state.remaining_secs / state.total_secs))
        : 0;
      const offset = CIRC * (1 - progress);
      const angle = progress * Math.PI * 2;
      const orbX = 50 + R * Math.sin(angle);
      const orbY = 50 - R * Math.cos(angle);

      const svg = svgEl('svg', { class: 'fc-ring-svg', viewBox: '0 0 100 100', 'aria-hidden': 'true' });
      svgEl('circle', { class: 'fc-track', cx: 50, cy: 50, r: R }, svg);
      svgEl('circle', {
        class: 'fc-arc',
        cx: 50,
        cy: 50,
        r: R,
        transform: 'rotate(-90 50 50)',
        'stroke-dasharray': CIRC.toFixed(2),
        'stroke-dashoffset': offset.toFixed(2),
      }, svg);
      if (progress > 0.005) {
        svgEl('circle', { class: 'fc-orb-halo', cx: orbX.toFixed(2), cy: orbY.toFixed(2), r: 6.2 }, svg);
        svgEl('circle', { class: 'fc-orb', cx: orbX.toFixed(2), cy: orbY.toFixed(2), r: 3.1 }, svg);
      }
      ringWrap.append(svg);

      const readout = el('div', 'fc-readout');
      const timeBox = el('strong', 'fc-time');
      if (editing) timeBox.dataset.editing = editing;
      const clampedSecs = Math.max(0, Math.floor(Number(state.remaining_secs) || 0));
      const mmText = String(Math.floor(clampedSecs / 60)).padStart(2, '0');
      const ssText = String(clampedSecs % 60).padStart(2, '0');

      const makeDigitNode = (part, displayText, draftVal, maxLen) => {
        if (editing === part) {
          const inp = el('input', 'fc-digit-input');
          inp.type = 'text';
          inp.inputMode = 'numeric';
          inp.maxLength = maxLen;
          inp.value = draftVal;
          inp.dataset.focusInput = part;
          inp.setAttribute('aria-label', part === 'min' ? 'Custom minutes' : 'Custom seconds');
          inp.addEventListener('input', () => {
            const clean = inp.value.replace(/\D+/g, '').slice(0, maxLen);
            if (inp.value !== clean) inp.value = clean;
            if (part === 'min') draftMin = clean;
            else draftSec = clean;
          });
          inp.addEventListener('keydown', e => {
            if (e.key === 'Enter') {
              e.preventDefault();
              e.stopPropagation();
              commitEdit();
            } else if (e.key === 'Escape') {
              e.preventDefault();
              e.stopPropagation();
              cancelEdit();
            } else if (e.key === 'Tab') {
              if (part === 'min' && !e.shiftKey) {
                e.preventDefault();
                e.stopPropagation();
                switchingField = true;
                beginEdit('sec');
                switchingField = false;
              } else if (part === 'sec' && e.shiftKey) {
                e.preventDefault();
                e.stopPropagation();
                switchingField = true;
                beginEdit('min');
                switchingField = false;
              }
            }
          });
          inp.addEventListener('blur', e => {
            if (switchingField || !editing) return;
            const nextFocus = e.relatedTarget;
            if (nextFocus && timeBox.contains(nextFocus)) return;
            commitEdit();
          });
          return inp;
        }
        const btn = el('button', `fc-digit fc-${part}`, editing ? (part === 'min' ? draftMin.padStart(2, '0') : draftSec.padStart(2, '0')) : displayText);
        btn.type = 'button';
        btn.dataset.focusEdit = part;
        btn.title = part === 'min' ? 'Click to edit minutes' : 'Click to edit seconds';
        btn.setAttribute('aria-label', part === 'min' ? 'Edit minutes' : 'Edit seconds');
        btn.onpointerdown = e => {
          if (editing) {
            e.preventDefault();
            switchingField = true;
            beginEdit(part);
            switchingField = false;
          }
        };
        btn.onclick = () => {
          if (!editing) beginEdit(part);
        };
        return btn;
      };

      timeBox.append(
        makeDigitNode('min', mmText, draftMin, 3),
        el('span', 'fc-colon', ':'),
        makeDigitNode('sec', ssText, draftSec, 2)
      );
      readout.append(
        timeBox,
        el('span', 'fc-state', editing ? 'Enter · Esc' : state.phase === 'complete' ? 'Complete' : state.is_break ? 'Break' : state.phase === 'paused' ? 'Paused' : state.phase === 'running' ? 'Focusing' : 'Ready')
      );
      ringWrap.append(readout);

      const controls = el('div', 'fc-controls-col');
      const presets = el('div', 'fc-presets');
      presets.setAttribute('role', 'group');
      presets.setAttribute('aria-label', 'Focus presets');
      const isPresetActive = PRESETS.some(p => p[0] === state.preset);
      for (const [id, label] of PRESETS) {
        const b = el('button', 'fc-preset', label);
        b.type = 'button';
        b.dataset.preset = id;
        b.setAttribute('aria-pressed', String(!editing && state.preset === id));
        b.onclick = () => {
          if (editing) cancelEdit();
          void dispatch('preset', id);
        };
        presets.append(b);
      }
      const customBtn = el('button', 'fc-preset fc-preset-custom', 'Custom');
      customBtn.type = 'button';
      customBtn.dataset.preset = 'custom';
      customBtn.setAttribute('aria-pressed', String(!!editing || !isPresetActive || state.preset === 'custom'));
      customBtn.onclick = () => beginEdit('min');
      presets.append(customBtn);

      const actions = el('div', 'fc-actions');
      const primaryLabel = state.phase === 'running'
        ? 'Pause'
        : state.phase === 'paused'
          ? 'Resume'
          : state.phase === 'complete'
            ? 'Dismiss'
            : 'Start';
      const primary = el('button', 'fc-btn fc-btn-primary', primaryLabel);
      primary.type = 'button';
      primary.dataset.focusPrimary = 'true';
      primary.onclick = () => void dispatch(state.phase === 'complete' ? 'dismiss' : 'toggle');

      const reset = el('button', 'fc-btn', 'Reset');
      reset.type = 'button';
      reset.dataset.focusReset = 'true';
      reset.onclick = () => void dispatch('reset');

      actions.append(primary, reset);
      controls.append(presets, actions);
      stage.append(ringWrap, controls);
      root.append(stage);

      if (state.phase === 'complete') {
        root.append(el('div', 'fc-ripple'));
      }
    }

    function open() {
      active = true;
      host.dataset.focusPanel = 'true';
      root.hidden = false;
      window.LivingGlass?.sweep?.(document.getElementById('island'));
      render();
      root.querySelector('[data-focus-primary]')?.focus({ preventScroll: true });
    }

    function close() {
      if (!active) return;
      const wasEditing = !!editing;
      editing = null;
      switchingField = false;
      active = false;
      root.hidden = true;
      root.replaceChildren();
      delete host.dataset.focusPanel;
      if (wasEditing) hooks.onEditChange?.(false);
    }

    function back() {
      close();
      host.querySelector('[data-kind="focus"]')?.focus({ preventScroll: true });
    }

    function sync() {
      updateRestingPill();
      if (active && !editing) render();
    }

    window.addEventListener('keydown', e => {
      if (active && e.key === 'Escape') {
        e.preventDefault();
        e.stopImmediatePropagation();
        if (editing) cancelEdit();
        else back();
      }
    }, { capture: true, signal });

    if (native?.event?.listen) {
      native.event.listen('focus:updated', e => applySnapshot(e.payload)).then(fn => {
        if (dead) {
          if (typeof fn === 'function') fn();
        } else {
          unlisten = fn;
        }
      });
      void dispatch('snapshot');
    }

    function destroy() {
      if (dead) return;
      dead = true;
      ac.abort();
      stopLocalTick();
      close();
      if (typeof unlisten === 'function') unlisten();
      unlisten = null;
      document.getElementById('bar-opener')?.querySelector('.fc-mini')?.remove();
      document.getElementById('bar-opener')?.removeAttribute('data-focus');
      root.remove();
    }

    return {
      open,
      close,
      back,
      sync,
      destroy,
      get active() { return active; },
      get editing() { return !!editing; },
      get running() { return state.phase === 'running'; },
    };
  }

  window.FocusHUD = Object.freeze({ mount });
})();
