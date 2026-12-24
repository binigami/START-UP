(function () {
  "use strict";

  const stage = document.getElementById("ti-stage");
  const island = document.getElementById("taskbar-island");
  const slimStrip = document.getElementById("ti-slim-strip");
  const waveSvg = document.getElementById("ti-wave-svg");
  const wavePath = document.getElementById("ti-wave-path");
  const waveRim = document.getElementById("ti-wave-rim");
  const tooltip = document.getElementById("ti-tooltip");
  const ctxMenu = document.getElementById("ti-context-menu");
  const ctxPin = document.getElementById("ti-ctx-pin");
  const ctxClose = document.getElementById("ti-ctx-close");
  const startBtn = document.getElementById("ti-start-btn");
  const appsStrip = document.getElementById("ti-apps-strip");
  const mediaDivider = document.getElementById("ti-media-divider");
  const mediaPill = document.getElementById("ti-media-pill");
  const mediaArt = document.getElementById("ti-media-art");
  const mediaFallback = document.getElementById("ti-media-fallback");
  const mediaToggle = document.getElementById("ti-media-toggle");
  const mediaPlayIcon = document.getElementById("ti-media-play-icon");
  const mediaPauseIcon = document.getElementById("ti-media-pause-icon");
  const statusCluster = document.getElementById("ti-status-cluster");
  const flyout = document.getElementById("ti-flyout");
  const trayBtn = document.getElementById("ti-tray-btn");
  const wifiBtn = document.getElementById("ti-wifi-icon");
  const volumeBtn = document.getElementById("ti-volume-btn");
  const batteryBtn = document.getElementById("ti-battery-icon");
  const clockBtn = document.getElementById("ti-clock");
  const volWave = document.getElementById("ti-vol-wave");
  const volMute = document.getElementById("ti-vol-mute");
  const batteryFill = document.getElementById("ti-battery-fill");
  const batteryBolt = document.getElementById("ti-battery-bolt");
  const timeEl = document.getElementById("ti-time");
  const dateEl = document.getElementById("ti-date");
  const notifBtn = document.getElementById("ti-notif-btn");
  const notifBadge = document.getElementById("ti-notif-badge");

  const PREVIEW_PINNED = [
    { name: "File Explorer", target: "C:\\Windows\\explorer.exe", icon_data_url: null },
    { name: "Visual Studio Code", target: "C:\\ProgramData\\Start\\VSCode.lnk", icon_data_url: null },
    { name: "Windows Terminal", target: "C:\\ProgramData\\Start\\Terminal.lnk", icon_data_url: null },
    { name: "Spotify", target: "C:\\ProgramData\\Start\\Spotify.lnk", icon_data_url: null },
  ];

  const PREVIEW_RUNNING = [
    {
      hwnd: 1001,
      pid: 4100,
      title: "taskbar-island.js - Visual Studio Code",
      exe_path: "C:\\ProgramData\\Start\\VSCode.lnk",
      app_name: "Visual Studio Code",
      is_active: true,
      is_minimized: false,
      icon_data_url: null,
    },
    {
      hwnd: 1002,
      pid: 4200,
      title: "Spotify Premium",
      exe_path: "C:\\ProgramData\\Start\\Spotify.lnk",
      app_name: "Spotify",
      is_active: false,
      is_minimized: false,
      icon_data_url: null,
    },
  ];

  const state = {
    skinId: "default",
    mode: "floating",
    autoSlim: true,
    slimIndicatorVisible: true,
    notificationAction: "windows",
    slimmed: false,
    pointerInside: false,
    slimTimer: 0,
    iconStyle: "original",
    shape: "island",
    style: "acrylic",
    opacity: 0.55,
    waveEffect: true,
    reduceMotion: false,
    showMedia: true,
    startOpen: false,
    pinned: [],
    running: [],
    merged: [],
    media: {
      sessionId: null,
      playing: false,
      title: "Now Playing",
      art: "",
    },
    unreadCount: 0,
    status: {
      wifi_connected: true,
      volume_pct: 90,
      muted: false,
      battery_pct: 85,
      charging: true,
      time_label: "",
      date_label: "",
    },
    ctxTarget: null,
  };

  // Liquid-glass cursor wave spring state
  const wave = {
    active: false,
    targetX: 0,
    currentX: 0,
    targetAmp: 0,
    currentAmp: 0,
    rafId: 0,
  };

  function tauriInvoke(cmd, args) {
    if (window.__TAURI__ && window.__TAURI__.core && typeof window.__TAURI__.core.invoke === "function") {
      return window.__TAURI__.core.invoke(cmd, args || {});
    }
    if (window.__TAURI_INTERNALS__ && typeof window.__TAURI_INTERNALS__.invoke === "function") {
      return window.__TAURI_INTERNALS__.invoke(cmd, args || {});
    }
    return null;
  }

  function tauriListen(eventName, cb) {
    if (window.__TAURI__ && window.__TAURI__.event && typeof window.__TAURI__.event.listen === "function") {
      return window.__TAURI__.event.listen(eventName, function (evt) {
        cb(evt && evt.payload);
      });
    }
    return Promise.resolve(function () {});
  }

  function clearNode(el) {
    while (el.firstChild) {
      el.removeChild(el.firstChild);
    }
  }

  function initials(name) {
    const clean = String(name || "A").trim();
    return clean ? clean.charAt(0).toUpperCase() : "A";
  }

  function appKey(name, path) {
    const p = String(path || "").trim().toLowerCase();
    const parts = p.split(/[\\/]/);
    const base = parts[parts.length - 1] || "";
    const stem = base.replace(/\.(exe|lnk)$/i, "");
    return stem || String(name || "").trim().toLowerCase();
  }

  function displayKey(name) {
    const key = (name || "").toLowerCase().replace(/\s+/g, "");
    return key === "windowsterminal" ? "terminal" : key === "windowspowershell" ? "powershell" : key;
  }

  function mergeApps() {
    if (state.running.some(row => typeof row.pinned === "boolean")) {
      state.merged = state.running;
      renderApps();
      return;
    }
    const groups = new Map();
    for (const row of state.running) {
      const key = row.windows?.length ? row.hwnd : row.exe_path?.trim().toLowerCase() || row.hwnd;
      const group = groups.get(key) || { ...row, windows: [] };
      group.windows.push(...(row.windows?.length ? row.windows : [row]));
      group.is_active ||= row.is_active;
      group.is_minimized &&= row.is_minimized;
      groups.set(key, group);
    }
    const running = Array.from(groups.values());
    const out = [];
    const matched = new Set();

    state.pinned.forEach(function (pin) {
      const pTarget = String(pin.target || "").toLowerCase();
      const pKey = appKey(pin.name, pin.target);
      const pName = displayKey(pin.name);
      let foundIdx = -1;

      for (let i = 0; i < running.length; i += 1) {
        if (matched.has(i)) continue;
        const r = running[i];
        const rExe = String(r.exe_path || "").toLowerCase();
        const rKey = appKey(r.app_name, r.exe_path);
        const rName = displayKey(r.app_name);
        if ((rExe && rExe === pTarget) || (pKey && pKey === rKey) || (pName && pName === rName)) {
          foundIdx = i;
          break;
        }
      }

      if (foundIdx >= 0) {
        matched.add(foundIdx);
        const r = running[foundIdx];
        out.push({
          id: "pin:" + pTarget,
          name: pin.name,
          title: r.title || pin.name,
          target: pin.target,
          pinned: true,
          running: true,
          is_active: Boolean(r.is_active),
          is_minimized: Boolean(r.is_minimized),
          hwnd: r.hwnd, pid: r.pid, windows: r.windows,
          icon_data_url: r.icon_data_url || pin.icon_data_url || null,
        });
      } else {
        out.push({
          id: "pin:" + pTarget,
          name: pin.name,
          title: pin.name,
          target: pin.target,
          pinned: true,
          running: false,
          is_active: false,
          is_minimized: false,
          hwnd: null,
          icon_data_url: pin.icon_data_url || null,
        });
      }
    });

    running.forEach(function (r, idx) {
      if (matched.has(idx)) return;
      out.push({
        id: "win:" + r.hwnd,
        name: r.app_name || r.title || "App",
        title: r.title || r.app_name || "App",
        target: r.exe_path || "",
        pinned: false,
        running: true,
        is_active: Boolean(r.is_active),
        is_minimized: Boolean(r.is_minimized),
        hwnd: r.hwnd, pid: r.pid, windows: r.windows,
        icon_data_url: r.icon_data_url || null,
      });
    });

    state.merged = out;
    renderApps();
  }

  function showTooltip(text, anchorEl) {
    if (!text) {
      tooltip.hidden = true;
      return;
    }
    tooltip.textContent = text;
    tooltip.hidden = false;
    if (anchorEl) {
      const rect = anchorEl.getBoundingClientRect();
      const center = rect.left + rect.width / 2;
      const clamped = Math.max(84, Math.min(window.innerWidth - 84, center));
      tooltip.style.left = clamped.toFixed(1) + "px";
    }
  }

  function hideTooltip() {
    tooltip.hidden = true;
  }

  function statusSummaryText() {
    const parts = [];
    if (state.status.wifi_connected != null) parts.push(state.status.wifi_connected ? "Wi-Fi" : "Offline");
    if (typeof state.status.volume_pct === "number") {
      parts.push(state.status.muted ? "Volume Muted" : "Volume " + state.status.volume_pct + "%");
    } else {
      parts.push("Audio unavailable");
    }
    if (typeof state.status.battery_pct === "number") {
      parts.push("Battery " + state.status.battery_pct + "%");
      if (state.status.charging) parts.push("Charging");
    }
    return parts.join(" · ");
  }

  function renderNotifBadge() {
    if (!notifBadge) return;
    const count = Math.max(0, Math.floor(Number(state.unreadCount) || 0));
    if (count <= 0) {
      notifBadge.hidden = true;
      notifBadge.textContent = "0";
    } else {
      notifBadge.hidden = false;
      notifBadge.textContent = count > 99 ? "99+" : String(count);
    }
  }

  // Report the SVG body (excluding its wave headroom) and interactive menus
  // relative to the HWND. The native watcher can wake a fully transparent window.
  function reportSurfaces() {
    const surfaces = [];
    const scale = window.devicePixelRatio;
    function add(el, top, radius) {
      if (el.hidden) return;
      const r = el.getBoundingClientRect();
      const sy = r.height / (el.offsetHeight || 1);
      surfaces.push([r.left, r.top + top * sy, r.right, r.bottom, radius * sy].map(n => n * scale));
    }
    if (!state.slimmed) {
      const dock = state.shape === "docked";
      add(island, dock ? 16 : 20, dock ? 0 : state.shape === "compact" ? 18 : 22);
      add(ctxMenu, 0, 12);
      add(flyout, 0, 12);
    }
    tauriInvoke("taskbar_set_slim", { slim: state.slimmed, surfaces })?.catch(console.warn);
  }

  function closeFlyout() {
    flyout.hidden = true;
    trayBtn.setAttribute("aria-expanded", "false");
    reportSurfaces();
    scheduleAutoSlim();
  }

  function openFlyout(anchor, heading) {
    closeContextMenu();
    clearSlimTimer();
    hideTooltip();
    clearNode(flyout);
    trayBtn.setAttribute("aria-expanded", "false");
    const title = document.createElement("strong");
    title.textContent = heading;
    flyout.append(title);
    const rect = anchor.getBoundingClientRect();
    const left = Math.max(8, Math.min(innerWidth - 276, rect.left + rect.width / 2 - 134));
    flyout.style.left = left + "px";
    flyout.hidden = false;
    flyout.setAttribute("aria-label", heading);
  }

  function actionButton(label, cmd, args) {
    const btn = document.createElement("button");
    btn.className = "ti-ctx-btn";
    btn.textContent = label;
    btn.addEventListener("click", () => {
      closeFlyout();
      tauriInvoke(cmd, args)?.catch(err => showTooltip(String(err), trayBtn));
    });
    return btn;
  }

  function showWindows(item, btn) {
    openFlyout(btn, item.name);
    for (const win of item.windows) {
      const row = document.createElement("div");
      row.className = "ti-window-row";
      const focus = actionButton(win.title, "taskbar_focus_window", { pid: win.pid, hwnd: win.hwnd, focusOnly: true });
      focus.title = win.title;
      const close = actionButton("\u00d7", "taskbar_close_window", { pid: win.pid, hwnd: win.hwnd });
      close.setAttribute("aria-label", "Close " + win.title);
      row.append(focus, close);
      flyout.append(row);
    }
    reportSurfaces();
  }

  function closeContextMenu() {
    ctxMenu.hidden = true;
    state.ctxTarget = null;
    reportSurfaces();
    scheduleAutoSlim();
  }

  function openContextMenu(item, x) {
    closeFlyout();
    clearSlimTimer();
    state.ctxTarget = item;
    ctxPin.textContent = item.pinned ? "Unpin from Taskbar" : "Pin to Taskbar";
    ctxPin.hidden = !item.target;
    ctxClose.hidden = !item.running || !item.hwnd;
    const clamped = Math.max(12, Math.min(window.innerWidth - 168, x - 70));
    ctxMenu.style.left = clamped.toFixed(1) + "px";
    ctxMenu.hidden = false;
    reportSurfaces();
  }

  function renderApps() {
    clearNode(appsStrip);
    state.merged.forEach(function (item) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className =
        "ti-app-btn" +
        (item.running ? " is-running" : "") +
        (item.is_active ? " is-active" : "");
      btn.setAttribute("role", "listitem");
      btn.setAttribute("aria-label", item.title || item.name);
      btn.setAttribute("data-app-name", item.name);
      btn.setAttribute("data-running", item.running ? "true" : "false");
      btn.setAttribute("data-active", item.is_active ? "true" : "false");

      if (item.icon_data_url && String(item.icon_data_url).startsWith("data:image/")) {
        const img = document.createElement("img");
        img.className = "ti-app-icon-img";
        img.src = item.icon_data_url;
        img.alt = "";
        btn.appendChild(img);
      } else {
        const badge = document.createElement("span");
        badge.className = "ti-app-initial";
        badge.textContent = initials(item.name);
        btn.appendChild(badge);
      }

      if (item.windows?.length > 1) {
        btn.dataset.count = String(item.windows.length);
        btn.setAttribute("aria-label", item.name + ", " + item.windows.length + " windows");
      }
      if (item.running) {
        const dot = document.createElement("span");
        dot.className = "ti-app-indicator";
        dot.setAttribute("aria-hidden", "true");
        btn.appendChild(dot);
      }

      btn.addEventListener("pointerenter", function () {
        showTooltip(item.title || item.name, btn);
      });
      btn.addEventListener("pointerleave", hideTooltip);

      btn.addEventListener("click", function () {
        closeContextMenu();
        if (item.windows?.length > 1) {
          showWindows(item, btn);
        } else if (item.running && item.hwnd) {
          const call = tauriInvoke("taskbar_focus_window", { hwnd: item.hwnd, pid: item.pid });
          call?.catch(err => showTooltip(String(err), btn));
        } else if (item.target) {
          tauriInvoke("start_drawer_launch", { target: item.target })?.catch(err => showTooltip(String(err), btn));
        }
      });

      btn.addEventListener("contextmenu", function (e) {
        e.preventDefault();
        openContextMenu(item, e.clientX);
      });

      appsStrip.appendChild(btn);
    });
    window.requestAnimationFrame(drawWaveSvg);
  }

  function renderMedia() {
    const visible = Boolean(state.showMedia);
    mediaPill.hidden = !visible;
    mediaDivider.hidden = !visible;
    mediaToggle.setAttribute("data-playing", state.media.playing ? "true" : "false");
    mediaPlayIcon.hidden = state.media.playing;
    mediaPauseIcon.hidden = !state.media.playing;
    if (state.media.art && String(state.media.art).startsWith("data:image/")) {
      mediaArt.src = state.media.art;
      mediaArt.hidden = false;
      mediaFallback.hidden = true;
    } else {
      mediaArt.hidden = true;
      mediaFallback.hidden = false;
    }
  }

  function renderStatus() {
    const hasVol = typeof state.status.volume_pct === "number";
    const muted = Boolean(state.status.muted || (hasVol && state.status.volume_pct === 0));
    volWave.hidden = muted;
    volMute.hidden = !muted;

    const pct = typeof state.status.battery_pct === "number" ? state.status.battery_pct : 0;
    batteryFill.ownerSVGElement.style.display = state.status.battery_pct == null ? "none" : "";
    const fillWidth = Math.max(2, Math.round((pct / 100) * 13));
    batteryFill.setAttribute("width", String(fillWidth));
    batteryBolt.hidden = !state.status.charging;

    updateClockText();
  }

  function writeClock(node, value) {
    if (node.textContent !== value) node.textContent = value;
  }
  function updateClockText() {
    if (state.status.time_label && state.status.date_label) {
      writeClock(timeEl, state.status.time_label);
      writeClock(dateEl, state.status.date_label);
      return;
    }
    const now = new Date();
    let h = now.getHours();
    const ampm = h >= 12 ? "pm" : "am";
    h = h % 12 || 12;
    const min = String(now.getMinutes()).padStart(2, "0");
    writeClock(timeEl, h + ":" + min + " " + ampm);
    const dd = String(now.getDate()).padStart(2, "0");
    const mm = String(now.getMonth() + 1).padStart(2, "0");
    writeClock(dateEl, dd + "/" + mm + "/" + now.getFullYear());
  }

  function buildWaveSvgPaths(w, h, topBase, radius, cx, amp) {
    const r = Math.min(radius, (h - topBase) / 2, w / 4);
    const spread = Math.min(72, Math.max(44, w * 0.14));
    const safeCx = Math.max(r + spread * 0.65, Math.min(w - r - spread * 0.65, cx));
    const x1 = Math.max(r + 2, safeCx - spread);
    const x2 = Math.min(w - r - 2, safeCx + spread);
    const peakY = topBase - amp;

    let topEdge;
    if (amp > 0.25 && x2 - x1 > 16) {
      const c1 = x1 + (safeCx - x1) * 0.45;
      const c2 = x1 + (safeCx - x1) * 0.55;
      const c3 = safeCx + (x2 - safeCx) * 0.45;
      const c4 = safeCx + (x2 - safeCx) * 0.55;
      topEdge =
        "L " + x1.toFixed(1) + " " + topBase.toFixed(1) +
        " C " + c1.toFixed(1) + " " + topBase.toFixed(1) +
        " " + c2.toFixed(1) + " " + peakY.toFixed(1) +
        " " + safeCx.toFixed(1) + " " + peakY.toFixed(1) +
        " C " + c3.toFixed(1) + " " + peakY.toFixed(1) +
        " " + c4.toFixed(1) + " " + topBase.toFixed(1) +
        " " + x2.toFixed(1) + " " + topBase.toFixed(1) +
        " L " + (w - r).toFixed(1) + " " + topBase.toFixed(1);
    } else {
      topEdge = "L " + (w - r).toFixed(1) + " " + topBase.toFixed(1);
    }

    const bodyD =
      "M " + r.toFixed(1) + " " + topBase.toFixed(1) + " " +
      topEdge +
      " Q " + w.toFixed(1) + " " + topBase.toFixed(1) + " " + w.toFixed(1) + " " + (topBase + r).toFixed(1) +
      " L " + w.toFixed(1) + " " + (h - r).toFixed(1) +
      " Q " + w.toFixed(1) + " " + h.toFixed(1) + " " + (w - r).toFixed(1) + " " + h.toFixed(1) +
      " L " + r.toFixed(1) + " " + h.toFixed(1) +
      " Q 0 " + h.toFixed(1) + " 0 " + (h - r).toFixed(1) +
      " L 0 " + (topBase + r).toFixed(1) +
      " Q 0 " + topBase.toFixed(1) + " " + r.toFixed(1) + " " + topBase.toFixed(1) + " Z";

    const rimD =
      "M " + r.toFixed(1) + " " + (topBase + 0.6).toFixed(1) + " " + topEdge;

    return { bodyD: bodyD, rimD: rimD };
  }

  function drawWaveSvg() {
    const w = island.offsetWidth || 620;
    const h = island.offsetHeight || 76;
    const topBase = state.shape === "docked" ? 16 : 20;
    const radius = state.shape === "docked" ? 0 : state.shape === "compact" ? 18 : 22;

    waveSvg.setAttribute("viewBox", "0 0 " + w.toFixed(1) + " " + h.toFixed(1));
    const amp = state.waveEffect && !state.reduceMotion ? wave.currentAmp : 0;
    const paths = buildWaveSvgPaths(w, h, topBase, radius, wave.currentX || w / 2, amp);
    wavePath.setAttribute("d", paths.bodyD);
    waveRim.setAttribute("d", paths.rimD);

    const activeAttr = amp > 0.6 ? "true" : "false";
    island.setAttribute("data-wave-active", activeAttr);
    stage.setAttribute("data-wave-active", activeAttr);
    island.setAttribute("data-wave-x", String(Math.round(wave.currentX || 0)));
  }

  function stepWave() {
    wave.rafId = 0;
    const lerp = state.reduceMotion ? 1 : 0.24;
    wave.currentX += (wave.targetX - wave.currentX) * lerp;
    wave.currentAmp += (wave.targetAmp - wave.currentAmp) * lerp;
    if (Math.abs(wave.targetAmp - wave.currentAmp) < 0.08) {
      wave.currentAmp = wave.targetAmp;
    }
    drawWaveSvg();
    if (Math.abs(wave.targetAmp - wave.currentAmp) > 0.08 || Math.abs(wave.targetX - wave.currentX) > 0.5) {
      wave.rafId = window.requestAnimationFrame(stepWave);
    }
  }

  function scheduleWave() {
    if (!state.pointerInside) { wave.currentAmp = wave.targetAmp = 0; drawWaveSvg(); return; }
    if (!wave.rafId) {
      wave.rafId = window.requestAnimationFrame(stepWave);
    }
  }

  function clearSlimTimer() {
    if (state.slimTimer) {
      window.clearTimeout(state.slimTimer);
      state.slimTimer = 0;
    }
  }

  function setSlimState(nextSlim, notifyHost) {
    const allowed = state.mode === "floating" && state.autoSlim && !state.startOpen && ctxMenu.hidden && flyout.hidden;
    const effective = Boolean(nextSlim && allowed);
    if (state.slimmed === effective) {
      return;
    }
    state.slimmed = effective;
    const val = effective ? "true" : "false";
    stage.setAttribute("data-slim", val);
    island.setAttribute("data-slim", val);
    if (effective) {
      hideTooltip();
      wave.active = false;
      wave.targetAmp = 0;
      scheduleWave();
    }
    if (notifyHost !== false || !effective) reportSurfaces();
  }

  function scheduleAutoSlim(delayMs) {
    clearSlimTimer();
    if (state.mode !== "floating" || !state.autoSlim || state.startOpen || !ctxMenu.hidden || !flyout.hidden || state.pointerInside) {
      return;
    }
    const ms = typeof delayMs === "number" ? delayMs : 2000;
    state.slimTimer = window.setTimeout(function () {
      state.slimTimer = 0;
      setSlimState(true, true);
    }, ms);
  }

  function applyState(st) {
    if (!st) return;
    state.skinId = st.skin_id || "default";
    state.mode = st.mode === "docked" || st.shape === "docked" ? "docked" : "floating";
    state.autoSlim = st.auto_slim !== false;
    state.slimIndicatorVisible = st.slim_indicator_visible !== false;
    state.notificationAction = st.notification_action === "notch" ? "notch" : "windows";
    state.iconStyle = st.icon_style === "monochrome" ? "monochrome" : "original";
    state.shape = state.mode === "docked" ? "docked" : (st.shape || "island");
    // The maximized drawer preset must not override the selected island finish.
    state.style = st.style || st.effective_style || "acrylic";
    state.opacity = typeof st.opacity === "number" ? Math.max(0, Math.min(1, st.opacity)) : 0.55;
    state.waveEffect = st.wave_effect !== false;
    state.reduceMotion = Boolean(st.reduce_motion);
    state.showMedia = st.show_media !== false;
    state.startOpen = Boolean(st.start_drawer_open);

    stage.setAttribute("data-skin", state.skinId);
    stage.setAttribute("data-mode", state.mode);
    stage.setAttribute("data-shape", state.shape);
    stage.setAttribute("data-style", state.style);
    stage.setAttribute("data-finish", state.style);
    stage.setAttribute("data-icon-style", state.iconStyle);
    stage.setAttribute("data-reduced-motion", state.reduceMotion ? "true" : "false");
    stage.setAttribute("data-wave-enabled", state.waveEffect ? "true" : "false");
    stage.setAttribute("data-slim-indicator", state.slimIndicatorVisible ? "true" : "false");
    stage.setAttribute("data-notif-action", state.notificationAction);
    if (slimStrip) {
      slimStrip.hidden = !state.slimIndicatorVisible;
    }

    island.setAttribute("data-skin", state.skinId);
    island.setAttribute("data-mode", state.mode);
    island.setAttribute("data-shape", state.shape);
    island.setAttribute("data-style", state.style);
    island.setAttribute("data-finish", state.style);
    island.setAttribute("data-icon-style", state.iconStyle);
    startBtn.setAttribute("aria-expanded", state.startOpen ? "true" : "false");

    const root = island.style;
    const stageStyle = stage.style;
    const tokens = st.tokens || {};
    root.setProperty("--ti-opacity", String(state.opacity));
    root.setProperty("--tb-alpha", String(state.opacity));
    stageStyle.setProperty("--tb-alpha", String(state.opacity));
    if (st.rim_accent || tokens.accent) {
      root.setProperty("--skin-accent", st.rim_accent || tokens.accent);
      stageStyle.setProperty("--skin-accent", st.rim_accent || tokens.accent);
    }
    if (tokens.accent_soft) {
      root.setProperty("--skin-accent-soft", tokens.accent_soft);
      stageStyle.setProperty("--skin-accent-soft", tokens.accent_soft);
    }
    if (st.glow || tokens.glow) {
      root.setProperty("--skin-glow", st.glow || tokens.glow);
      stageStyle.setProperty("--skin-glow", st.glow || tokens.glow);
    }
    if (st.effective_tint_hex || tokens.surface_bg) {
      root.setProperty("--skin-surface-bg", st.effective_tint_hex || tokens.surface_bg);
      stageStyle.setProperty("--skin-surface-bg", st.effective_tint_hex || tokens.surface_bg);
    }
    if (st.drawer_border || tokens.surface_border) {
      root.setProperty("--skin-surface-border", st.drawer_border || tokens.surface_border);
      stageStyle.setProperty("--skin-surface-border", st.drawer_border || tokens.surface_border);
    }

    if (state.mode !== "floating" || !state.autoSlim || state.startOpen) {
      clearSlimTimer();
      setSlimState(false, true);
    } else if (!state.pointerInside && !state.slimmed) {
      scheduleAutoSlim(2000);
    }

    if (Array.isArray(st.start_drawer_pinned)) {
      state.pinned = st.start_drawer_pinned;
      mergeApps();
    }
    renderMedia();
    drawWaveSvg();
    reportSurfaces();
  }

  island.addEventListener("pointerenter", function () {
    state.pointerInside = true;
    clearSlimTimer();
    if (state.slimmed) {
      setSlimState(false, true);
    }
  });

  if (slimStrip) {
    slimStrip.addEventListener("pointerenter", function () {
      state.pointerInside = true;
      clearSlimTimer();
      setSlimState(false, true);
    });
    slimStrip.addEventListener("click", function () {
      state.pointerInside = true;
      clearSlimTimer();
      setSlimState(false, true);
    });
  }

  island.addEventListener("pointermove", function (e) {
    state.pointerInside = true;
    clearSlimTimer();
    if (state.slimmed) {
      setSlimState(false, true);
    }
    if (!state.waveEffect || state.reduceMotion) return;
    const rect = island.getBoundingClientRect();
    if (!rect.width) return;
    wave.active = true;
    wave.targetX = e.clientX - rect.left;
    wave.targetAmp = state.shape === "docked" ? 10 : 13;
    if (!wave.currentX) wave.currentX = wave.targetX;
    scheduleWave();
  });

  island.addEventListener("pointerleave", function () {
    state.pointerInside = false;
    wave.active = false;
    if (wave.rafId) window.cancelAnimationFrame(wave.rafId);
    wave.rafId = 0;
    wave.currentAmp = wave.targetAmp = 0;
    wave.currentX = wave.targetX;
    hideTooltip();
    drawWaveSvg();
    scheduleAutoSlim(2000);
  });

  appsStrip.addEventListener("wheel", function (e) {
    if (appsStrip.scrollWidth > appsStrip.clientWidth && Math.abs(e.deltaY) > Math.abs(e.deltaX)) {
      e.preventDefault();
      appsStrip.scrollLeft += e.deltaY;
    }
  });

  startBtn.addEventListener("pointerenter", function () {
    showTooltip("Start Menu (Win / Alt+Space)", startBtn);
  });
  startBtn.addEventListener("pointerleave", hideTooltip);
  startBtn.addEventListener("click", function () {
    closeContextMenu();
    const call = tauriInvoke("start_drawer_toggle");
    if (call && typeof call.catch === "function") call.catch(function () {});
  });

  mediaToggle.addEventListener("click", function () {
    state.media.playing = !state.media.playing;
    renderMedia();
    const args = { command: { action: "play" } };
    if (typeof state.media.sessionId === "number") {
      args.sessionId = state.media.sessionId;
    }
    const call = tauriInvoke("media_action", args);
    if (call && typeof call.catch === "function") call.catch(function () {});
  });
  mediaPill.addEventListener("pointerenter", function () {
    showTooltip(state.media.title || "Now Playing", mediaPill);
  });
  mediaPill.addEventListener("pointerleave", hideTooltip);

  function openUtilityMenu(anchor) {
    if (!flyout.hidden && trayBtn.getAttribute("aria-expanded") === "true") return closeFlyout();
    openFlyout(anchor || trayBtn, "Start Up Controls");
    trayBtn.setAttribute("aria-expanded", "true");
    for (const [action, label] of [
      ["settings", "Open Start Up Settings"],
      ["restore", "Restore Native Windows Taskbar"],
      ["quit", "Quit Start Up"],
    ]) {
      flyout.append(actionButton(label, "taskbar_tray_action", { action }));
    }
    reportSurfaces();
  }

  // Left-click `^` opens Windows 11's real native System Tray Overflow directly.
  trayBtn.addEventListener("click", function () {
    closeFlyout();
    closeContextMenu();
    tauriInvoke("taskbar_tray_action", { action: "overflow" })?.catch(err => showTooltip(String(err), trayBtn));
  });

  // Right-click `^` or right-click empty taskbar pill area opens Start Up utility menu.
  trayBtn.addEventListener("contextmenu", function (e) {
    e.preventDefault();
    e.stopPropagation();
    openUtilityMenu(trayBtn);
  });

  island.addEventListener("contextmenu", function (e) {
    if (e.target && e.target.closest && e.target.closest(".ti-app-btn")) return;
    e.preventDefault();
    openUtilityMenu(trayBtn);
  });

  function openQuickSettings() {
    closeFlyout();
    closeContextMenu();
    tauriInvoke("taskbar_tray_action", { action: "quick_settings" })?.catch(err => showTooltip(String(err), statusCluster));
  }

  if (wifiBtn) wifiBtn.addEventListener("click", openQuickSettings);
  if (batteryBtn) batteryBtn.addEventListener("click", openQuickSettings);
  volumeBtn.addEventListener("click", openQuickSettings);

  if (clockBtn) {
    clockBtn.addEventListener("click", function () {
      closeFlyout();
      closeContextMenu();
      tauriInvoke("taskbar_tray_action", { action: "calendar" })?.catch(err => showTooltip(String(err), clockBtn));
    });
  }

  volumeBtn.addEventListener("wheel", function (e) {
    e.preventDefault();
    const delta = e.deltaY < 0 ? 5 : -5;
    if (typeof state.status.volume_pct === "number") {
      state.status.volume_pct = Math.max(0, Math.min(100, state.status.volume_pct + delta));
      state.status.muted = state.status.volume_pct === 0;
    }
    renderStatus();
    showTooltip(statusSummaryText(), statusCluster);
    const call = tauriInvoke("media_action", {
      command: { action: delta > 0 ? "up" : "down" },
    });
    if (call && typeof call.catch === "function") call.catch(function () {});
  });

  statusCluster.addEventListener("pointerenter", function () {
    showTooltip(statusSummaryText(), statusCluster);
  });
  statusCluster.addEventListener("pointerleave", hideTooltip);

  notifBtn.addEventListener("click", function () {
    state.unreadCount = 0;
    renderNotifBadge();
    const call = tauriInvoke("taskbar_open_notifications");
    if (call && typeof call.catch === "function") call.catch(function () {});
  });

  ctxPin.addEventListener("click", function () {
    const item = state.ctxTarget;
    closeContextMenu();
    if (!item || !item.target) return;
    const call = tauriInvoke("start_drawer_pin_toggle", { name: item.name, target: item.target });
    if (call && typeof call.catch === "function") call.catch(function () {});
  });

  ctxClose.addEventListener("click", function () {
    const item = state.ctxTarget;
    closeContextMenu();
    if (!item || !item.hwnd) return;
    const call = tauriInvoke("taskbar_close_window", { hwnd: item.hwnd, pid: item.pid });
    call?.catch(err => showTooltip(String(err), trayBtn));
  });

  window.addEventListener("mousedown", function (e) {
    if (!flyout.hidden && !flyout.contains(e.target) && !trayBtn.contains(e.target)) closeFlyout();
    if (!ctxMenu.hidden && !ctxMenu.contains(e.target)) {
      closeContextMenu();
    }
  });
  window.addEventListener("resize", () => { drawWaveSvg(); reportSurfaces(); });
  island.addEventListener("transitionrun", e => {
    if (e.target !== island || e.propertyName !== "transform" || state.slimmed) return;
    const track = () => {
      reportSurfaces();
      if (state.pointerInside && !state.slimmed && island.getAnimations().some(a => a.transitionProperty === "transform")) {
        requestAnimationFrame(track);
      }
    };
    if (state.pointerInside) requestAnimationFrame(track);
  });
  island.addEventListener("transitionend", e => {
    if (e.target === island && e.propertyName === "transform") reportSurfaces();
  });
  const observer = new ResizeObserver(reportSurfaces);
  [island, ctxMenu, flyout].forEach(el => observer.observe(el));
  window.addEventListener("keydown", e => {
    if (e.key === "Escape") { closeFlyout(); closeContextMenu(); }
  });

  async function bootstrap() {
    const stCall = tauriInvoke("taskbar_state");
    if (stCall && typeof stCall.then === "function") {
      try {
        const st = await stCall;
        if (st) applyState(st);
      } catch (_) {}
    } else {
      state.pinned = PREVIEW_PINNED.slice();
    }

    const appsCall = tauriInvoke("taskbar_running_apps");
    if (appsCall && typeof appsCall.then === "function") {
      try {
        const list = await appsCall;
        if (Array.isArray(list)) state.running = list;
      } catch (_) {}
    } else {
      state.running = PREVIEW_RUNNING.slice();
    }
    mergeApps();

    const statusCall = tauriInvoke("taskbar_system_status");
    if (statusCall && typeof statusCall.then === "function") {
      try {
        const s = await statusCall;
        if (s) state.status = s;
      } catch (_) {}
    }
    renderStatus();
    renderMedia();
    renderNotifBadge();
    drawWaveSvg();

    const mediaRefresh = tauriInvoke("media_action", { command: { action: "refresh" } });
    if (mediaRefresh && typeof mediaRefresh.catch === "function") {
      mediaRefresh.catch(function () {});
    }
    tauriInvoke("taskbar_phone_count")?.then(n => {
      state.unreadCount = n;
      renderNotifBadge();
    }).catch(console.warn);
  }

  tauriListen("taskbar:updated", function (payload) {
    applyState(payload);
  });

  tauriListen("taskbar:slim", function (payload) {
    const slim = typeof payload === "boolean" ? payload : Boolean(payload && payload.slim);
    clearSlimTimer();
    setSlimState(slim, false);
    if (!slim && !state.pointerInside) {
      scheduleAutoSlim(2000);
    }
  });

  tauriListen("taskbar:dismiss", () => {
    closeFlyout();
    closeContextMenu();
  });

  tauriListen("taskbar:apps", function (payload) {
    if (Array.isArray(payload)) {
      state.running = payload;
      mergeApps();
    }
  });

  tauriListen("taskbar:status", function (payload) {
    if (payload && typeof payload === "object") {
      state.status = payload;
      renderStatus();
    }
  });

  tauriListen("skins:updated", function () {
    const stCall = tauriInvoke("taskbar_state");
    if (stCall && typeof stCall.then === "function") {
      stCall.then(applyState).catch(function () {});
    }
  });

  function applyMediaState(payload) {
    if (!payload || typeof payload !== "object") return;
    if (Array.isArray(payload.sessions)) {
      const list = payload.sessions;
      const track =
        list.find(function (t) {
          return t && t.id === payload.selected;
        }) ||
        list[0] ||
        null;
      if (track) {
        state.media.sessionId = typeof track.id === "number" ? track.id : null;
        state.media.playing = Boolean(track.playing);
        state.media.title = track.title || "Now Playing";
        state.media.art = track.art || "";
      } else {
        state.media.sessionId = null;
        state.media.playing = false;
        state.media.title = "Now Playing";
        state.media.art = "";
      }
    } else {
      state.media.playing = Boolean(payload.playing || payload.status === "playing");
      if (payload.title) state.media.title = payload.title;
      if (payload.art || payload.artwork) state.media.art = payload.art || payload.artwork;
    }
    renderMedia();
  }

  tauriListen("media:state", applyMediaState);

  tauriListen("phone:count", n => {
    state.unreadCount = n;
    renderNotifBadge();
  });
  tauriListen("taskbar:pc-notification", () => {
    state.unreadCount += 1;
    renderNotifBadge();
  });

  function syncPerformanceTier() {
    const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const call = tauriInvoke("performance_tier", { reduced });
    if (call && typeof call.then === "function") {
      call.then(function (res) {
        if (res && typeof res.tier === "string") {
          document.documentElement.dataset.tier = res.tier;
        }
      }).catch(function () {});
    }
  }
  tauriListen("performance:changed", syncPerformanceTier);
  tauriListen("settings:updated", function (settings) {
    syncPerformanceTier(settings);
    if (typeof settings?.taskbar_slim_indicator_visible === "boolean") {
      state.slimIndicatorVisible = settings.taskbar_slim_indicator_visible;
      stage.dataset.slimIndicator = String(state.slimIndicatorVisible);
      if (slimStrip) slimStrip.hidden = !state.slimIndicatorVisible;
    }
  });
  syncPerformanceTier();

  let clockTimer;
  function scheduleClock() {
    clearTimeout(clockTimer);
    if (document.hidden) return;
    updateClockText();
    clockTimer = setTimeout(scheduleClock, 60000 - Date.now() % 60000 + 10);
  }
  document.addEventListener("visibilitychange", scheduleClock);
  scheduleClock();
  void bootstrap().then(() => requestAnimationFrame(() => requestAnimationFrame(() => {
    const ready = () => tauriInvoke("taskbar_island_ready")?.catch(() => {});
    ready();
    setInterval(ready, 2000);
  })));
})();
