(function () {
  "use strict";

  const stage = document.getElementById("ti-stage");
  const island = document.getElementById("taskbar-island");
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
  const trayBtn = document.getElementById("ti-tray-btn");
  const volumeBtn = document.getElementById("ti-volume-btn");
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
    shape: "island",
    style: "acrylic",
    opacity: 0.78,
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

  function mergeApps() {
    const out = [];
    const matched = new Set();

    state.pinned.forEach(function (pin) {
      const pTarget = String(pin.target || "").toLowerCase();
      const pKey = appKey(pin.name, pin.target);
      const pName = String(pin.name || "").trim().toLowerCase();
      let foundIdx = -1;

      for (let i = 0; i < state.running.length; i += 1) {
        if (matched.has(i)) continue;
        const r = state.running[i];
        const rExe = String(r.exe_path || "").toLowerCase();
        const rKey = appKey(r.app_name, r.exe_path);
        const rName = String(r.app_name || "").trim().toLowerCase();
        if ((rExe && rExe === pTarget) || (pKey && pKey === rKey) || (pName && pName === rName)) {
          foundIdx = i;
          break;
        }
      }

      if (foundIdx >= 0) {
        matched.add(foundIdx);
        const r = state.running[foundIdx];
        out.push({
          id: "pin:" + pTarget,
          name: pin.name,
          title: r.title || pin.name,
          target: pin.target,
          pinned: true,
          running: true,
          is_active: Boolean(r.is_active),
          is_minimized: Boolean(r.is_minimized),
          hwnd: r.hwnd,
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

    state.running.forEach(function (r, idx) {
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
        hwnd: r.hwnd,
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
    parts.push(state.status.wifi_connected ? "Wi-Fi" : "Offline");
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

  function closeContextMenu() {
    ctxMenu.hidden = true;
    state.ctxTarget = null;
  }

  function openContextMenu(item, x) {
    state.ctxTarget = item;
    ctxPin.textContent = item.pinned ? "Unpin from Taskbar" : "Pin to Taskbar";
    ctxPin.hidden = !item.target;
    ctxClose.hidden = !item.running || !item.hwnd;
    const clamped = Math.max(12, Math.min(window.innerWidth - 168, x - 70));
    ctxMenu.style.left = clamped.toFixed(1) + "px";
    ctxMenu.hidden = false;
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
        if (item.running && item.hwnd) {
          const call = tauriInvoke("taskbar_focus_window", { hwnd: item.hwnd });
          if (call && typeof call.catch === "function") call.catch(function () {});
        } else if (item.target) {
          const call = tauriInvoke("start_drawer_launch", { target: item.target });
          if (call && typeof call.catch === "function") call.catch(function () {});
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

    const pct = typeof state.status.battery_pct === "number" ? state.status.battery_pct : 100;
    const fillWidth = Math.max(2, Math.round((pct / 100) * 13));
    batteryFill.setAttribute("width", String(fillWidth));
    batteryBolt.hidden = !state.status.charging;

    updateClockText();
  }

  function updateClockText() {
    if (state.status.time_label && state.status.date_label) {
      timeEl.textContent = state.status.time_label;
      dateEl.textContent = state.status.date_label;
      return;
    }
    const now = new Date();
    let h = now.getHours();
    const ampm = h >= 12 ? "pm" : "am";
    h = h % 12 || 12;
    const min = String(now.getMinutes()).padStart(2, "0");
    timeEl.textContent = h + ":" + min + " " + ampm;
    const dd = String(now.getDate()).padStart(2, "0");
    const mm = String(now.getMonth() + 1).padStart(2, "0");
    dateEl.textContent = dd + "/" + mm + "/" + now.getFullYear();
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
    const rect = island.getBoundingClientRect();
    const w = Math.max(240, rect.width || 620);
    const h = Math.max(66, rect.height || 76);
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
    if (!wave.rafId) {
      wave.rafId = window.requestAnimationFrame(stepWave);
    }
  }

  function applyState(st) {
    if (!st) return;
    state.skinId = st.skin_id || "default";
    state.shape = st.shape || "island";
    state.style = st.effective_style || st.style || "acrylic";
    state.opacity = typeof st.opacity === "number" ? Math.max(0.25, Math.min(1, st.opacity)) : 0.78;
    state.waveEffect = st.wave_effect !== false;
    state.reduceMotion = Boolean(st.reduce_motion);
    state.showMedia = st.show_media !== false;
    state.startOpen = Boolean(st.start_drawer_open);

    stage.setAttribute("data-skin", state.skinId);
    stage.setAttribute("data-shape", state.shape);
    stage.setAttribute("data-style", state.style);
    stage.setAttribute("data-reduced-motion", state.reduceMotion ? "true" : "false");
    stage.setAttribute("data-wave-enabled", state.waveEffect ? "true" : "false");

    island.setAttribute("data-skin", state.skinId);
    island.setAttribute("data-shape", state.shape);
    island.setAttribute("data-style", state.style);
    startBtn.setAttribute("aria-expanded", state.startOpen ? "true" : "false");

    const root = island.style;
    const tokens = st.tokens || {};
    root.setProperty("--ti-opacity", String(state.opacity));
    if (st.rim_accent || tokens.accent) {
      root.setProperty("--skin-accent", st.rim_accent || tokens.accent);
    }
    if (tokens.accent_soft) {
      root.setProperty("--skin-accent-soft", tokens.accent_soft);
    }
    if (st.glow || tokens.glow) {
      root.setProperty("--skin-glow", st.glow || tokens.glow);
    }
    if (st.effective_tint_hex || tokens.surface_bg) {
      root.setProperty("--skin-surface-bg", st.effective_tint_hex || tokens.surface_bg);
    }
    if (st.drawer_border || tokens.surface_border) {
      root.setProperty("--skin-surface-border", st.drawer_border || tokens.surface_border);
    }

    if (Array.isArray(st.start_drawer_pinned)) {
      state.pinned = st.start_drawer_pinned;
      mergeApps();
    }
    renderMedia();
    drawWaveSvg();
  }

  island.addEventListener("pointermove", function (e) {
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
    wave.active = false;
    wave.targetAmp = 0;
    hideTooltip();
    scheduleWave();
  });

  startBtn.addEventListener("pointerenter", function () {
    showTooltip("Start Menu (Alt+Space)", startBtn);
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

  trayBtn.addEventListener("click", function () {
    const call = tauriInvoke("start_drawer_open_settings");
    if (call && typeof call.catch === "function") call.catch(function () {});
  });

  volumeBtn.addEventListener("click", function () {
    state.status.muted = !state.status.muted;
    renderStatus();
    const call = tauriInvoke("media_action", { command: { action: "mute" } });
    if (call && typeof call.catch === "function") call.catch(function () {});
  });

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
    const call = tauriInvoke("taskbar_close_window", { hwnd: item.hwnd });
    if (call && typeof call.catch === "function") call.catch(function () {});
  });

  window.addEventListener("mousedown", function (e) {
    if (!ctxMenu.hidden && !ctxMenu.contains(e.target)) {
      closeContextMenu();
    }
  });
  window.addEventListener("resize", drawWaveSvg);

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
    const phoneSnap = tauriInvoke("phone_bridge_state");
    if (phoneSnap && typeof phoneSnap.then === "function") {
      phoneSnap
        .then(function (snap) {
          if (snap && Array.isArray(snap.notifications)) {
            state.unreadCount = snap.notifications.length;
            renderNotifBadge();
          }
        })
        .catch(function () {});
    }
  }

  tauriListen("taskbar:updated", function (payload) {
    applyState(payload);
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

  tauriListen("phone:updated", function (payload) {
    if (payload && Array.isArray(payload.notifications)) {
      state.unreadCount = payload.notifications.length;
      renderNotifBadge();
    }
  });

  tauriListen("phone:notification", function () {
    state.unreadCount += 1;
    renderNotifBadge();
  });

  tauriListen("notch:notification", function () {
    state.unreadCount += 1;
    renderNotifBadge();
  });

  window.setInterval(updateClockText, 15000);
  void bootstrap();
})();
