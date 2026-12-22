/* ========================================================
   Start Up Notch — Main JavaScript Module
   Page state machine (system controls / power / phone /
   files / clipboard / todo / focus), dock-hover dots,
   spring entrance animation, and Tauri bridge.

   When opened in a plain browser (no Tauri IPC) every
   control works in demo mode with simulated state.
   ======================================================== */

const invoke = window.__TAURI_INTERNALS__?.invoke || window.__TAURI__?.core?.invoke || null;
const isDemo = !invoke;

/* ------------------------------------------------------------------ */
/* Pages                                                               */
/* ------------------------------------------------------------------ */
const PAGES = ['sys', 'power', 'phone', 'shelf', 'todo', 'clip', 'pomo'];
const DOT_ICONS = {
  sys: 'sliders', power: 'power', phone: 'phone', shelf: 'folder',
  todo: 'checklist', clip: 'clipboard', pomo: 'target',
};
const DOT_TITLES = {
  sys: 'System Controls', power: 'Power', phone: 'Phone Link',
  shelf: 'Files', todo: 'To-Do', clip: 'Clipboard', pomo: 'Focus',
};

const state = {
  expanded: false,
  page: 'sys',
  lastPage: 'sys',
  pinned: false,
  dock: false,
  collapseTimer: null,
  dockTimer: null,
  settings: {},

  /* sys page local state (real when Tauri, simulated in demo) */
  sys: {
    battery: null,
    volume: 65, muted: false,
    brightness: null, brightnessSupported: true,
    wifiOn: true, wifiName: 'Wi-Fi',
    btOn: false,
    plane: false,
  },

  /* phone demo state */
  phone: { connected: false, name: 'No phone', battery: 82 },

  /* todo / pomo */
  pomoMin: 25,
  pomoLeft: null,   // seconds remaining
  pomoTotal: 0,
  pomoRunning: false,
  pomoTimer: null,
};

const island = document.getElementById('island');
const $ = (sel, root = document) => root.querySelector(sel);
const $$ = (sel, root = document) => Array.from(root.querySelectorAll(sel));

/* ------------------------------------------------------------------ */
/* Animations                                                          */
/* ------------------------------------------------------------------ */
const SPRING = 'cubic-bezier(0.34, 1.32, 0.5, 1)';
const RISE = [
  { opacity: 0, transform: 'translateY(10px)' },
  { opacity: 1, transform: 'translateY(0)' },
];

function anim(el, keyframes, opts = {}) {
  if (!el || !el.animate) return;
  try {
    el.animate(keyframes, Object.assign({
      easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
      fill: 'backwards',
    }, opts));
  } catch (e) { /* not critical */ }
}

function enterPage(layer) {
  const els = $$('.a', layer);
  els.forEach((el, i) => {
    el.style.animation = 'none';
    void el.offsetWidth;
    anim(el, RISE, { delay: 90 + i * 45, duration: 520, easing: SPRING });
  });
}

/* ------------------------------------------------------------------ */
/* Expand / collapse                                                   */
/* ------------------------------------------------------------------ */
function notchState(s) {
  if (!invoke) return;
  invoke('notch_state', { state: s }).catch(() => {});
}

function setDock(on) {
  if (state.dock === on) return;
  state.dock = on;
  island.dataset.dock = on ? '1' : '';
}

function openPage(p) {
  if (!PAGES.includes(p)) p = 'sys';
  if (!state.expanded) expand(p);
  else setPage(p);
}

function setPage(p) {
  const prev = state.page;
  if (p === prev) return;
  state.page = p;
  state.lastPage = p;
  island.dataset.s = p;
  island.dataset.p = p;

  showPageLayer(p);

  $$('#pageDots i').forEach((d) => d.classList.toggle('on', d.dataset.p === p));

  onEnterPage(p);
}

/* remove `off` (display:none) from the active layer before animating it in,
   and hide the others so they cost nothing */
function showPageLayer(p) {
  $$('.ly').forEach((l) => {
    if (l.classList.contains('l-idle')) return;
    if (l.id === p + 'Layer') l.classList.remove('off');
    else l.classList.add('off');
  });
}

function expand(page) {
  clearTimeout(state.collapseTimer);
  clearTimeout(state.dockTimer);
  state.expanded = true;
  state.page = page || state.lastPage || 'sys';
  island.dataset.s = state.page;
  island.dataset.p = state.page;
  showPageLayer(state.page);
  notchState('expanded');
  if (window.catAnim) window.catAnim.pause();
  const layer = $('#' + state.page + 'Layer');
  if (layer) enterPage(layer);
  $$('#pageDots i').forEach((d) => d.classList.toggle('on', d.dataset.p === state.page));
  onEnterPage(state.page);
}

function collapse() {
  if (!state.expanded) return;
  clearTimeout(state.collapseTimer);
  state.collapseTimer = setTimeout(doCollapse, 850);
}

function doCollapse() {
  if (!state.expanded) return;
  state.expanded = false;
  setDock(false);
  island.dataset.s = 'idle';
  $$('.ly').forEach((l) => { if (!l.classList.contains('l-idle')) l.classList.add('off'); });
  notchState('idle');
  if (window.catAnim) window.catAnim.play();
}

island.addEventListener('mouseenter', () => {
  clearTimeout(state.collapseTimer);
  if (!state.expanded) expand();
  else cancelCollapse();
});
island.addEventListener('mouseleave', () => {
  if (state.pinned) return;
  collapse();
});

function cancelCollapse() {
  clearTimeout(state.collapseTimer);
  state.collapseTimer = null;
}

/* Pin */
$('#btnPin')?.addEventListener('click', () => {
  state.pinned = !state.pinned;
  $('#btnPin').classList.toggle('on', state.pinned);
  if (!state.pinned) collapse();
  else clearTimeout(state.collapseTimer);
});

/* ------------------------------------------------------------------ */
/* Dots — icons + dock hover (Demo-UI behavior: near the row the dots
   spring open into icon tiles)                                        */
/* ------------------------------------------------------------------ */
function initDots() {
  $$('#pageDots i').forEach((d) => {
    d.innerHTML = uiIconHtml(DOT_ICONS[d.dataset.p] || 'gear', d.dataset.p);
    d.title = DOT_TITLES[d.dataset.p] || d.dataset.p;
    d.addEventListener('click', (e) => {
      e.stopPropagation();
      openPage(d.dataset.p);
      clearTimeout(state.dockTimer);
      state.dockTimer = setTimeout(() => setDock(false), 2600);
    });
  });
}

function nearDots(e, pad) {
  const r = $('#pageDots').getBoundingClientRect();
  return e.clientX >= r.left - pad && e.clientX <= r.right + pad &&
         e.clientY >= r.top - pad && e.clientY <= r.bottom + pad;
}

island.addEventListener('mousemove', (e) => {
  if (!state.expanded) return;
  clearTimeout(state.dockTimer);
  const hit = nearDots(e, 14);
  if (hit && !state.dock) {
    state.dockTimer = setTimeout(() => setDock(true), 130);
  } else if (!hit && state.dock) {
    state.dockTimer = setTimeout(() => setDock(false), 260);
  }
});
island.addEventListener('mouseleave', () => {
  clearTimeout(state.dockTimer);
  if (state.dock) state.dockTimer = setTimeout(() => setDock(false), 260);
});

/* Wheel: page up/down navigation while expanded */
island.addEventListener('wheel', (e) => {
  if (!state.expanded) return;
  e.preventDefault();
  const i = PAGES.indexOf(state.page);
  const n = e.deltaY > 0 ? Math.min(i + 1, PAGES.length - 1) : Math.max(i - 1, 0);
  if (n !== i) setPage(PAGES[n]);
}, { passive: false });

/* ------------------------------------------------------------------ */
/* Toast                                                               */
/* ------------------------------------------------------------------ */
let toastTimer = null;
function toast(msg, err = false) {
  const t = $('#toast');
  t.textContent = msg;
  t.classList.toggle('err', err);
  t.classList.add('show');
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => t.classList.remove('show'), 2600);
}

/* ------------------------------------------------------------------ */
/* Page enter hooks                                                    */
/* ------------------------------------------------------------------ */
function onEnterPage(p) {
  if (p === 'sys') refreshSys();
  if (p === 'shelf') refreshShelf();
  if (p === 'clip') refreshClip();
  if (p === 'todo') refreshTodo();
  if (p === 'phone') renderPhone();
  if (p === 'power') renderPower();
}

/* keep battery/volume live while the sys page is open */
setInterval(() => {
  if (state.expanded && state.page === 'sys') refreshSys();
}, 10000);

/* ------------------------------------------------------------------ */
/* SYSTEM CONTROLS page                                                */
/* ------------------------------------------------------------------ */
function renderSys() {
  const s = state.sys;

  /* tiles */
  $('#ccPlane').classList.toggle('on', s.plane);
  $('#ccWifi').classList.toggle('on', s.wifiOn && !s.plane);
  $('#ccBt').classList.toggle('on', s.btOn && !s.plane);
  $('#ccMute').classList.toggle('on', s.muted);

  /* volume slider */
  const volPct = s.muted ? 0 : s.volume;
  $('#vslVolFill').style.height = volPct + '%';
  $('#vslVolVal').textContent = volPct + '%';
  $('#vslVolIc').innerHTML = uiIconHtml(s.muted ? 'mute' : 'volume1', '');
  $('#vslVol').classList.toggle('dis', s.muted && s.volume === 0 ? false : false);

  /* brightness */
  if (s.brightness != null && s.brightnessSupported) {
    $('#vslBriFill').style.height = s.brightness + '%';
    $('#vslBriVal').textContent = s.brightness + '%';
    $('#vslBri').classList.remove('dis');
  } else {
    $('#vslBriFill').style.height = '0%';
    $('#vslBriVal').textContent = 'n/a';
    $('#vslBri').classList.add('dis');
  }

  /* battery chip */
  const bat = $('#sysBat');
  if (s.battery) {
    bat.hidden = false;
    bat.classList.toggle('low', s.battery.percent <= 20 && !s.battery.charging);
    bat.classList.toggle('chg', !!s.battery.charging);
    $('#sysBatTxt').textContent = s.battery.charging ? 'Charging' : s.battery.percent + '%';
    $('#sysBatIc').innerHTML = s.battery.charging
      ? '<rect x="2.5" y="8" width="16" height="9" rx="2.2"/><path d="M21 11v3"/><path d="M12.8 10.2l-2.3 2.4h3l-2.3 2.4"/>'
      : '<rect x="2.5" y="8" width="16" height="9" rx="2.2"/><path d="M21 11v3"/>' +
        `<rect x="4.2" y="10" width="${Math.max(1, (s.battery.percent / 100) * 12.5)}" height="5" rx="1" fill="currentColor" stroke="none"/>`;
  } else {
    bat.hidden = true;
  }

  $('#ccWifi .nm').textContent = s.wifiName || 'Wi-Fi';
}

async function refreshSys() {
  if (!isDemo) {
    try {
      const st = await invoke('sys_state');
      Object.assign(state.sys, {
        battery: st.battery,
        volume: st.volume ?? state.sys.volume,
        muted: !!st.muted,
        brightness: st.brightness,
        brightnessSupported: st.brightness_supported !== false,
        wifiOn: st.wifi_on != null ? st.wifi_on : state.sys.wifiOn,
        wifiName: st.wifi_name || state.sys.wifiName,
        btOn: st.bt_on != null ? st.bt_on : state.sys.btOn,
      });
    } catch (e) {
      console.warn('sys_state failed', e);
    }
  }
  renderSys();
}

function setTile(el, busy) {
  el.classList.toggle('busy', busy);
}

async function sysToggle(key, el) {
  const s = state.sys;
  /* optimistic flip */
  if (key === 'plane') { s.plane = !s.plane; s.wifiOn = !s.plane && s.wifiOn; }
  if (key === 'wifi') s.wifiOn = !s.wifiOn;
  if (key === 'bt') s.btOn = !s.btOn;
  if (key === 'mute') s.muted = !s.muted;
  renderSys();

  if (isDemo) { toast('Demo: ' + el.querySelector('.nm').textContent + ' toggled'); return; }
  setTile(el, true);
  try {
    if (key === 'mute') await invoke('sys_mute_set', { on: s.muted });
    else if (key === 'wifi') await invoke('sys_wifi_set', { on: s.wifiOn });
    else if (key === 'bt') await invoke('sys_bt_set', { on: s.btOn });
    else if (key === 'plane') {
      /* airplane = wifi off + bt off */
      await invoke('sys_wifi_set', { on: false });
      await invoke('sys_bt_set', { on: false });
      s.wifiOn = false; s.btOn = false; s.plane = false;
      renderSys();
      setTile(el, false);
      toast('Airplane mode: Wi-Fi & Bluetooth off');
      return;
    }
    setTile(el, false);
    refreshSys();
  } catch (e) {
    setTile(el, false);
    renderSys();
    toast(String(e).replace(/^.*System error: /, '') || 'Toggle failed', true);
  }
}

['ccPlane', 'ccWifi', 'ccBt', 'ccMute'].forEach((id) => {
  $('#' + id)?.addEventListener('click', (e) => sysToggle(id.slice(2).toLowerCase(), $('#' + id)));
});

/* vertical slider dragging (pointer events, live + throttled apply) */
function bindVSlider(id, apply, getValue) {
  const el = $('#' + id);
  if (!el) return;
  let dragging = false;
  let lastCall = 0;
  let lastVal = null;

  const posToVal = (clientY) => {
    const track = $('.vsl-track', el);
    const r = track.getBoundingClientRect();
    const t = 1 - (clientY - r.top) / r.height;
    return Math.round(Math.max(0, Math.min(1, t)) * 100);
  };

  el.addEventListener('pointerdown', (e) => {
    if (el.classList.contains('dis')) return;
    dragging = true;
    el.setPointerCapture(e.pointerId);
    const v = posToVal(e.clientY);
    apply(v, false);
  });
  el.addEventListener('pointermove', (e) => {
    if (!dragging) return;
    const v = posToVal(e.clientY);
    apply(v, false);
    const now = Date.now();
    if (now - lastCall > 120) { lastCall = now; lastVal = v; apply(v, true); }
  });
  const end = (e) => {
    if (!dragging) return;
    dragging = false;
    if (lastVal != null) { lastVal = null; apply(posToVal(e.clientY), true); }
  };
  el.addEventListener('pointerup', end);
  el.addEventListener('pointercancel', end);
}

function volumeApply(v, commit) {
  state.sys.volume = v;
  if (v > 0 && state.sys.muted) state.sys.muted = false;
  renderSys();
  if (commit) {
    if (isDemo) { toast('Demo: volume ' + v + '%'); return; }
    invoke('sys_volume_set', { pct: v }).catch((e) => toast(String(e), true));
  }
}
function brightnessApply(v, commit) {
  state.sys.brightness = v;
  renderSys();
  if (commit) {
    if (isDemo) { toast('Demo: brightness ' + v + '%'); return; }
    if (!state.sys.brightnessSupported) { toast('Brightness not supported by this display', true); return; }
    invoke('sys_brightness_set', { pct: v }).catch((e) => toast(String(e), true));
  }
}
bindVSlider('vslVol', volumeApply);
bindVSlider('vslBri', brightnessApply);

/* circular quick actions */
async function quickAction(key) {
  const btn = $('#cc' + key.charAt(0).toUpperCase() + key.slice(1));
  if (btn) setTile(btn, true);
  if (isDemo) {
    toast('Demo: ' + key + (key === 'snap' ? ' captured' : ''));
    if (btn) setTile(btn, false);
    return;
  }
  try {
    if (key === 'lock') await invoke('power_action', { action: 'lock' });
    else if (key === 'sleep') await invoke('power_action', { action: 'sleep' });
    else if (key === 'snap') {
      const r = await invoke('sys_capture');
      toast('Screenshot saved: ' + r.path);
    }
  } catch (e) {
    toast(String(e), true);
    if (btn) setTile(btn, false);
  }
}
$('#ccLock')?.addEventListener('click', () => quickAction('lock'));
$('#ccSnap')?.addEventListener('click', () => quickAction('snap'));
$('#ccSleep')?.addEventListener('click', () => quickAction('sleep'));

/* ------------------------------------------------------------------ */
/* POWER page                                                          */
/* ------------------------------------------------------------------ */
const PWR_ICONS = {
  sleep: 'moon', screenoff: 'monitor', lock: 'lock',
  signout: 'signout', restart: 'restart', shutdown: 'power',
};

function renderPower() {
  $$('#pwrGrid .ltile').forEach((b) => {
    b.querySelector('.ic').innerHTML = uiIconHtml(PWR_ICONS[b.dataset.k], b.dataset.k);
  });
}

$('#pwrGrid')?.addEventListener('click', (e) => {
  const btn = e.target.closest('.ltile');
  if (!btn) return;
  doPower(btn.dataset.k, btn);
});

async function doPower(action, btn) {
  const names = { sleep: 'Sleep', screenoff: 'Screen off', lock: 'Lock', signout: 'Sign out', restart: 'Restart', shutdown: 'Shut down' };
  if (isDemo) {
    toast('Demo: ' + names[action]);
    return;
  }
  if ((action === 'shutdown' || action === 'restart') &&
      !confirm(names[action] + ' this computer?')) return;
  setTile(btn, true);
  toast(names[action] + '…');
  try {
    await invoke('power_action', { action });
  } catch (e) {
    setTile(btn, false);
    toast(String(e), true);
  }
}

/* ------------------------------------------------------------------ */
/* PHONE page (demo link)                                              */
/* ------------------------------------------------------------------ */
function renderPhone() {
  const p = state.phone;
  $('#phOrbIc').innerHTML = uiIconHtml('phone', '');
  $('#phName').textContent = p.connected ? p.name : 'No phone';
  $('#phStatus').textContent = p.connected
    ? 'connected · demo · battery ' + p.battery + '%'
    : 'not connected — demo mode';
  $('#phConnect').classList.toggle('on', p.connected);
  $('#phConnect').textContent = p.connected ? 'Connected' : 'Connect';
  $('#phActSms').innerHTML = uiIconHtml('chat', '');
  $('#phActFiles').innerHTML = uiIconHtml('folder', '');
  $('#phActMirror').innerHTML = uiIconHtml('monitor', '');
}

$('#phConnect')?.addEventListener('click', () => {
  state.phone.connected = !state.phone.connected;
  state.phone.name = state.phone.connected ? 'Galaxy S25' : 'No phone';
  renderPhone();
  toast(state.phone.connected ? 'Demo: phone linked' : 'Demo: phone unlinked');
});

$$('.ph-act').forEach((b) => b.addEventListener('click', () => {
  const a = b.dataset.a;
  const msgs = {
    sms: state.phone.connected ? 'Demo: SMS panel coming soon' : 'Connect a phone first (demo)',
    files: state.phone.connected ? 'Demo: transfer panel coming soon' : 'Connect a phone first (demo)',
    mirror: state.phone.connected ? 'Demo: mirror coming soon' : 'Connect a phone first (demo)',
  };
  toast(msgs[a] || 'Demo');
}));

/* ------------------------------------------------------------------ */
/* FILES (shelf) page                                                  */
/* ------------------------------------------------------------------ */
async function refreshShelf() {
  let items = [];
  if (!isDemo) {
    try { items = await invoke('shelf_list'); } catch (e) { items = []; }
  }
  const list = $('#shelfList');
  list.innerHTML = '';
  $('#shelfEmpty').style.display = items.length ? 'none' : '';
  $('#shelfCount').textContent = items.length || '';
  items.slice(0, 30).forEach((it) => {
    const name = it.kind === 'file' ? (it.text.split(/[\\/]/).pop() || it.text) : it.text.slice(0, 28);
    const row = document.createElement('div');
    row.className = 'trow file' + (it.pinned ? ' pinned' : '');
    row.innerHTML =
      '<span class="uic" data-ic="' + (it.kind === 'file' ? 'file' : 'note') + '"></span>' +
      '<span class="tx" title="' + escapeHtml(name) + '">' + escapeHtml(name) + '</span>' +
      '<span class="ts">' + (it.size_bytes ? humanSize(it.size_bytes) : '') + '</span>' +
      '<span class="tx-del" title="Remove"><svg viewBox="0 0 24 24"><path d="M6 6l12 12M18 6L6 18"/></svg></span>';
    row.querySelector('.uic').outerHTML = uiIconHtml(it.kind === 'file' ? 'file' : 'note', '');
    row.addEventListener('click', (e) => {
      if (e.target.closest('.tx-del')) {
        e.stopPropagation();
        shelfRemove(it.id);
        return;
      }
      openShelf(it.id);
    });
    list.appendChild(row);
  });
}

async function openShelf(id) {
  if (isDemo) { toast('Demo: open file'); return; }
  try {
    const r = await invoke('shelf_open', { id });
    if (r && r.ok === false) throw new Error(r.msg || 'Could not open file');
    toast('Opening…');
  } catch (e) { toast(String(e), true); }
}

async function shelfRemove(id) {
  if (isDemo) { toast('Demo: removed'); refreshShelf(); return; }
  try {
    await invoke('shelf_remove', { id });
    refreshShelf();
  } catch (e) { toast(String(e), true); }
}

$('#shelfClear')?.addEventListener('click', async () => {
  if (isDemo) { toast('Demo: cleared'); refreshShelf(); return; }
  try { await invoke('shelf_clear'); refreshShelf(); } catch (e) { toast(String(e), true); }
});

/* ------------------------------------------------------------------ */
/* CLIPBOARD page                                                      */
/* ------------------------------------------------------------------ */
async function refreshClip() {
  let items = [];
  if (!isDemo) {
    try { items = await invoke('clip_list', { limit: 40 }); } catch (e) { items = []; }
  }
  const list = $('#clipList');
  list.innerHTML = '';
  $('#clipEmpty').style.display = items.length ? 'none' : '';
  $('#clipCount').textContent = items.length || '';
  items.slice(0, 40).forEach((it) => {
    const row = document.createElement('div');
    row.className = 'trow clip' + (it.pinned ? ' pinned' : '');
    row.innerHTML =
      uiIconHtml('copy', '') +
      '<span class="tx" title="' + escapeHtml(it.text) + '">' + escapeHtml(it.text.slice(0, 90)) + '</span>' +
      '<span class="ts">' + timeAgo(it.created_at) + '</span>';
    row.addEventListener('click', () => copyClip(it.id));
    list.appendChild(row);
  });
}

async function copyClip(id) {
  if (isDemo) { toast('Demo: copied to clipboard'); return; }
  try {
    await invoke('clip_copy', { id });
    toast('Copied to clipboard');
  } catch (e) { toast(String(e), true); }
}

$('#clipClear')?.addEventListener('click', async () => {
  if (isDemo) { toast('Demo: cleared'); refreshClip(); return; }
  try { await invoke('clip_clear'); refreshClip(); } catch (e) { toast(String(e), true); }
});

/* ------------------------------------------------------------------ */
/* TO-DO page                                                          */
/* ------------------------------------------------------------------ */
async function refreshTodo() {
  let items = [];
  if (!isDemo) {
    try { items = await invoke('todo_list'); } catch (e) { items = []; }
  }
  const list = $('#todoList');
  list.innerHTML = '';
  $('#todoEmpty').style.display = items.length ? 'none' : '';
  $('#todoCount').textContent = items.filter((i) => i.done).length + '/' + items.length || '';
  items.slice(0, 30).forEach((it) => {
    const row = document.createElement('div');
    row.className = 'trow todo' + (it.done ? ' done' : '');
    row.innerHTML =
      '<span class="chk' + (it.done ? ' on' : '') + '"><svg viewBox="0 0 24 24"><path d="M5 12.5l4.5 4.5L19 7.5"/></svg></span>' +
      '<span class="tx" title="' + escapeHtml(it.text) + '">' + escapeHtml(it.text) + '</span>' +
      '<span class="tx-del" title="Delete"><svg viewBox="0 0 24 24"><path d="M6 6l12 12M18 6L6 18"/></svg></span>';
    row.querySelector('.chk').addEventListener('click', () => toggleTodo(it.id, !it.done));
    row.querySelector('.tx').addEventListener('click', () => toggleTodo(it.id, !it.done));
    row.querySelector('.tx-del').addEventListener('click', () => removeTodo(it.id));
    list.appendChild(row);
  });
}

async function toggleTodo(id, done) {
  if (isDemo) { toast('Demo: toggled'); return; }
  try { await invoke('todo_toggle', { id, done }); refreshTodo(); } catch (e) { toast(String(e), true); }
}

async function removeTodo(id) {
  if (isDemo) { toast('Demo: deleted'); return; }
  try { await invoke('todo_remove', { id }); refreshTodo(); } catch (e) { toast(String(e), true); }
}

$('#todoAdd')?.addEventListener('click', addTodo);
$('#todoIn')?.addEventListener('keydown', (e) => { if (e.key === 'Enter') addTodo(); });

async function addTodo() {
  const input = $('#todoIn');
  const text = input.value.trim();
  if (!text) return;
  input.value = '';
  if (isDemo) { toast('Demo: task added'); return; }
  try {
    await invoke('todo_add', { text, dueDate: null, dueTime: null });
    refreshTodo();
  } catch (e) { toast(String(e), true); }
}

/* ------------------------------------------------------------------ */
/* FOCUS TIMER (local pomodoro)                                        */
/* ------------------------------------------------------------------ */
function fmtTime(sec) {
  const m = Math.floor(sec / 60);
  const s = sec % 60;
  return String(m).padStart(2, '0') + ':' + String(s).padStart(2, '0');
}

function renderPomo() {
  const t = state.pomoLeft != null ? state.pomoLeft : state.pomoMin * 60;
  $('#pomoTime').textContent = fmtTime(t);
  $('#pomoTime').classList.toggle('run', state.pomoRunning);
  $('#pomoMin').textContent = state.pomoMin;
  $('#pomoState').textContent = state.pomoRunning ? 'focus' : 'ready';
  $('#pomoStartText').textContent = state.pomoRunning ? 'Pause' : 'Start';
  $('#pomoStartIcon').setAttribute('d', state.pomoRunning
    ? 'M7 5h4v14H7zM13 5h4v14h-4z'
    : 'M8 5v14l11-7z');
  $('#pomoStart').classList.toggle('running', state.pomoRunning);
}

function startPomo() {
  state.pomoTotal = state.pomoMin * 60;
  state.pomoLeft = state.pomoTotal;
  state.pomoRunning = true;
  clearInterval(state.pomoTimer);
  state.pomoTimer = setInterval(() => {
    state.pomoLeft--;
    if (state.pomoLeft <= 0) {
      clearInterval(state.pomoTimer);
      state.pomoRunning = false;
      state.pomoLeft = null;
      toast('Focus session done — take a break');
      renderPomo();
      return;
    }
    renderPomo();
  }, 1000);
  renderPomo();
}

function pausePomo() {
  state.pomoRunning = false;
  clearInterval(state.pomoTimer);
  renderPomo();
}

$('#pomoMinus')?.addEventListener('click', () => {
  if (state.pomoRunning) return;
  state.pomoMin = Math.max(5, state.pomoMin - 5);
  state.pomoLeft = null;
  renderPomo();
});
$('#pomoPlus')?.addEventListener('click', () => {
  if (state.pomoRunning) return;
  state.pomoMin = Math.min(90, state.pomoMin + 5);
  state.pomoLeft = null;
  renderPomo();
});
$('#pomoStart')?.addEventListener('click', () => (state.pomoRunning ? pausePomo() : startPomo()));
$('#pomoReset')?.addEventListener('click', () => {
  clearInterval(state.pomoTimer);
  state.pomoRunning = false;
  state.pomoLeft = null;
  renderPomo();
});

/* ------------------------------------------------------------------ */
/* Context menu                                                        */
/* ------------------------------------------------------------------ */
function closeContextMenu() {
  const m = $('#contextMenu');
  if (m) m.style.display = 'none';
}

window.addEventListener('contextmenu', (e) => {
  e.preventDefault();
  const menu = $('#contextMenu');
  if (!menu) return;
  menu.style.left = Math.min(e.clientX, window.innerWidth - 170) + 'px';
  menu.style.top = Math.min(e.clientY, window.innerHeight - 90) + 'px';
  menu.style.display = 'block';
});
window.addEventListener('blur', closeContextMenu);
window.addEventListener('keydown', (e) => { if (e.key === 'Escape') closeContextMenu(); });
document.addEventListener('click', (e) => {
  if (!e.target.closest('#contextMenu')) closeContextMenu();
});

$('#menuSettings')?.addEventListener('click', (e) => {
  e.stopPropagation();
  closeContextMenu();
  if (isDemo) { toast('Demo: settings window'); return; }
  invoke('settings_open').catch(() => toast('Could not open settings', true));
});

$('#menuExit')?.addEventListener('click', (e) => {
  e.stopPropagation();
  closeContextMenu();
  if (isDemo) { toast('Demo: exit'); return; }
  invoke('settings_restart_app').catch(() => {});
});

/* ------------------------------------------------------------------ */
/* Clock                                                               */
/* ------------------------------------------------------------------ */
function tick() {
  const now = new Date();
  let h = now.getHours();
  const mer = h >= 12 ? 'PM' : 'AM';
  h = h % 12 || 12;
  const m = String(now.getMinutes()).padStart(2, '0');
  const clockEl = $('#clock');
  if (clockEl) clockEl.innerHTML = h + '<i>:</i>' + m;
  const bdate = $('#bdate');
  if (bdate) {
    bdate.textContent = now.toLocaleDateString(undefined, { weekday: 'short', month: 'short', day: 'numeric' });
  }
}
tick();
setInterval(tick, 1000);

/* ------------------------------------------------------------------ */
/* Helpers                                                             */
/* ------------------------------------------------------------------ */
function escapeHtml(s) {
  return String(s).replace(/[&<>"']/g, (c) => ({
    '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;',
  }[c]));
}

function humanSize(n) {
  if (n == null) return '';
  const u = ['B', 'KB', 'MB', 'GB'];
  let i = 0;
  while (n >= 1024 && i < u.length - 1) { n /= 1024; i++; }
  return (i ? n.toFixed(1) : n) + ' ' + u[i];
}

function timeAgo(sec) {
  const d = new Date(sec * 1000);
  const now = Date.now();
  const mins = Math.floor((now - sec * 1000) / 60000);
  if (mins < 1) return 'now';
  if (mins < 60) return mins + 'm';
  const hrs = Math.floor(mins / 60);
  if (hrs < 24) return hrs + 'h';
  return d.toLocaleDateString(undefined, { month: 'short', day: 'numeric' });
}

/* ------------------------------------------------------------------ */
/* Boot                                                                */
/* ------------------------------------------------------------------ */
function injectSysIcons() {
  const tileIc = (id, name) => {
    const el = $('#' + id + ' .ic');
    if (el) el.innerHTML = uiIconHtml(name, '');
  };
  tileIc('ccPlane', 'plane');
  tileIc('ccWifi', 'wifi');
  tileIc('ccBt', 'bluetooth');
  tileIc('ccMute', 'mute');
  const q = (id, name) => {
    const el = $('#' + id);
    if (el) el.querySelector('.ic').innerHTML = uiIconHtml(name, '');
  };
  q('ccLock', 'lock');
  q('ccSnap', 'crop');
  q('ccSleep', 'power');
  const bri = $('#vslBriIc');
  if (bri) bri.innerHTML = uiIconHtml('sun', '');
}

function boot() {
  /* dot icons */
  initDots();

  /* sleeping cat */
  const catEl = document.getElementById('cat');
  if (catEl && window.lottie) {
    try {
      window.catAnim = window.lottie.loadAnimation({
        container: catEl,
        renderer: 'svg',
        loop: true,
        autoplay: true,
        path: 'cat_sleeping.json',
      });
    } catch (e) {
      console.error('cat animation failed', e);
    }
  }

  /* icon injection */
  injectSysIcons();
  renderSys();
  renderPower();
  renderPhone();
  renderPomo();

  /* settings */
  loadSettings();

  /* start in idle state; sync the window to the idle box */
  notchState('idle');
}

async function loadSettings() {
  if (isDemo) return;
  try {
    const r = await invoke('settings_get');
    state.settings = r;
    const s = r.settings;
    if (s?.theme) document.documentElement.dataset.theme = s.theme;
    if (s?.compact != null) island.classList.toggle('compact', s.compact);
  } catch (e) {
    console.error('settings load failed', e);
  }
}

if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', boot);
else boot();
