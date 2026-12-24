"use strict";

(function () {
  const SVG_NS = "http://www.w3.org/2000/svg";
  const stage = document.getElementById("widgets-stage");
  const canvas = document.getElementById("widgets-canvas");
  if (!stage || !canvas) return;

  const DEFAULT_ITEMS = [
    { id: "clock", kind: "clock", enabled: true, x: 36, y: 48, w: 288, h: 156 },
    { id: "system", kind: "system", enabled: true, x: 36, y: 216, w: 288, h: 156 },
    { id: "media", kind: "media", enabled: true, x: 36, y: 384, w: 288, h: 144 },
    { id: "scratchpad", kind: "scratchpad", enabled: true, x: 336, y: 48, w: 312, h: 240 },
    { id: "focus", kind: "focus", enabled: true, x: 336, y: 300, w: 312, h: 168 },
  ];

  const TITLES = {
    clock: "Studio Clock",
    system: "System Glance",
    media: "Now Playing",
    scratchpad: "Quick Scratchpad",
    focus: "Focus Mini-Ring",
  };

  let state = {
    enabled: true,
    locked: false,
    snap_grid: 12,
    opacity: 0.92,
    edit_mode: false,
    occluded: false,
    reduce_motion: false,
    items: DEFAULT_ITEMS.map((x) => ({ ...x })),
    scratchpad_text: "",
    pinned_snippets: [],
    skin_id: "default",
    card_bg: "rgba(11, 13, 20, 0.82)",
    card_border: "rgba(255, 255, 255, 0.14)",
    accent: "#96afff",
    glow: "rgba(150, 175, 255, 0.36)",
    clock_style: "studio-clean",
    radius_scale: 1.0,
    tokens: {
      accent: "#96afff",
      accent_soft: "rgba(150, 175, 255, 0.20)",
      surface_bg: "#0b0d14",
      surface_border: "rgba(255, 255, 255, 0.14)",
      glow: "rgba(150, 175, 255, 0.36)",
      radius_scale: 1.0,
    },
  };

  let mediaState = {
    sessionId: null,
    title: "Nothing Playing",
    artist: "Open any media player",
    playing: false,
    art: null,
  };

  let focusState = {
    phase: "idle",
    preset: "25m",
    total_secs: 1500,
    remaining_secs: 1500,
    is_break: false,
  };

  let glanceState = {
    cpu_pct: 0,
    ram_pct: 0,
    ram_used_mb: 0,
    ram_total_mb: 0,
    battery_pct: null,
    battery_charging: false,
    on_battery: false,
  };

  let clockTimer = 0;
  let glanceTimer = 0;
  let scratchSaveTimer = 0;
  let scratchDraftVersion = 0;
  let scratchSavedVersion = 0;
  let copiedId = null;
  let copyErrId = null;
  let copiedTimer = 0;
  let addingSnippet = false;
  let draggingId = null;

  const cards = new Map();
  const refs = {};

  function invoke(cmd, args) {
    const fn =
      (window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke) ||
      (window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.invoke);
    if (typeof fn !== "function") return Promise.resolve(null);
    return Promise.resolve(fn(cmd, args || {}));
  }

  function listen(eventName, handler) {
    const fn = window.__TAURI__ && window.__TAURI__.event && window.__TAURI__.event.listen;
    if (typeof fn !== "function") return Promise.resolve(() => {});
    return Promise.resolve(fn(eventName, (ev) => handler(ev && ev.payload)));
  }

  function el(tag, className, text) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (typeof text === "string") node.textContent = text;
    return node;
  }

  function svgEl(tag, attrs) {
    const node = document.createElementNS(SVG_NS, tag);
    if (attrs) {
      for (const [k, v] of Object.entries(attrs)) {
        node.setAttribute(k, String(v));
      }
    }
    return node;
  }

  function snapValue(val, grid) {
    const g = Math.max(4, Math.min(48, Number(grid) || 12));
    return Math.round(val / g) * g;
  }

  function clampBounds(x, y, w, h) {
    const maxX = Math.max(0, (state.viewport?.[2] || window.innerWidth) - w);
    const maxY = Math.max(0, (state.viewport?.[3] || window.innerHeight) - h);
    return {
      x: Math.max(0, Math.min(maxX, x)),
      y: Math.max(0, Math.min(maxY, y)),
    };
  }

  function applyThemeTokens() {
    stage.dataset.skin = state.skin_id || "default";
    stage.dataset.clockStyle = state.clock_style || "studio-clean";
    stage.dataset.occluded = state.occluded ? "true" : "false";
    stage.dataset.locked = state.locked ? "true" : "false";
    stage.dataset.editMode = state.edit_mode ? "true" : "false";
    stage.dataset.reducedMotion = state.reduce_motion ? "true" : "false";

    stage.style.setProperty("--skin-card-bg", state.card_bg || state.tokens.surface_bg);
    stage.style.setProperty("--skin-card-border", state.card_border || state.tokens.surface_border);
    stage.style.setProperty("--skin-accent", state.accent || state.tokens.accent);
    stage.style.setProperty("--skin-accent-soft", state.tokens.accent_soft || "rgba(150, 175, 255, 0.20)");
    stage.style.setProperty("--skin-glow", state.glow || state.tokens.glow);
    stage.style.setProperty("--skin-radius-scale", String(state.radius_scale || state.tokens.radius_scale || 1));
    stage.style.setProperty("--widget-opacity", String(state.opacity ?? 0.92));
  }

  function buildClockBody(body) {
    const row = el("div", "wg-clock-row");
    const main = el("div", "wg-clock-main");
    const timeEl = el("div", "wg-clock-time", "00:00");
    timeEl.dataset.testid = "widget-clock-time";
    const dateEl = el("div", "wg-clock-date", "Monday, Jan 1");
    dateEl.dataset.testid = "widget-clock-date";
    main.append(timeEl, dateEl);

    const svg = svgEl("svg", { class: "wg-clock-ring", viewBox: "0 0 56 56", "aria-hidden": "true" });
    const track = svgEl("circle", { class: "wg-ring-track", cx: 28, cy: 28, r: 22 });
    const circ = 2 * Math.PI * 22;
    const arc = svgEl("circle", {
      class: "wg-ring-arc",
      cx: 28,
      cy: 28,
      r: 22,
      "stroke-dasharray": circ.toFixed(2),
      "stroke-dashoffset": circ.toFixed(2),
    });
    const secTxt = svgEl("text", { class: "wg-ring-sec", x: 28, y: 28 });
    secTxt.textContent = "00";
    svg.append(track, arc, secTxt);

    row.append(main, svg);
    body.append(row);
    refs.clockTime = timeEl;
    refs.clockDate = dateEl;
    refs.clockArc = arc;
    refs.clockMinute = secTxt;
    refs.clockCirc = circ;
  }

  function buildMetricRow(label, testId) {
    const row = el("div", "wg-metric-row");
    const head = el("div", "wg-metric-head");
    const lbl = el("span", "wg-metric-label", label);
    const val = el("span", "wg-metric-val", "0%");
    val.dataset.testid = testId;
    head.append(lbl, val);
    const track = el("div", "wg-bar-track");
    const fill = el("div", "wg-bar-fill");
    fill.style.width = "0%";
    track.append(fill);
    row.append(head, track);
    return { row, val, fill };
  }

  function buildSystemBody(body) {
    const wrap = el("div", "wg-metrics");
    const cpu = buildMetricRow("CPU", "widget-sys-cpu");
    const ram = buildMetricRow("Memory", "widget-sys-ram");
    const bat = buildMetricRow("Battery", "widget-sys-battery");
    wrap.append(cpu.row, ram.row, bat.row);
    body.append(wrap);
    refs.sysCpuVal = cpu.val;
    refs.sysCpuFill = cpu.fill;
    refs.sysRamVal = ram.val;
    refs.sysRamFill = ram.fill;
    refs.sysBatVal = bat.val;
    refs.sysBatFill = bat.fill;
  }

  function buildMediaBody(body) {
    const row = el("div", "wg-media-row");
    const artBox = el("div", "wg-media-art", "\u266B");
    const artImg = document.createElement("img");
    artImg.className = "wg-media-art";
    artImg.alt = "";
    artImg.hidden = true;

    const meta = el("div", "wg-media-meta");
    const title = el("div", "wg-media-title", mediaState.title);
    title.dataset.testid = "widget-media-title";
    const artist = el("div", "wg-media-artist", mediaState.artist);
    artist.dataset.testid = "widget-media-artist";

    const ctrls = el("div", "wg-media-controls");
    const sendMedia = (action) => {
      const args = { command: { action } };
      if (typeof mediaState.sessionId === "number") {
        args.sessionId = mediaState.sessionId;
      }
      void invoke("media_action", args).catch(() => {});
    };

    const prevBtn = el("button", "wg-btn", "Prev");
    prevBtn.type = "button";
    prevBtn.dataset.testid = "widget-media-prev";
    prevBtn.addEventListener("click", () => sendMedia("prev"));

    const playBtn = el("button", "wg-btn primary", "Play");
    playBtn.type = "button";
    playBtn.dataset.testid = "widget-media-toggle";
    playBtn.addEventListener("click", () => sendMedia("play"));

    const nextBtn = el("button", "wg-btn", "Next");
    nextBtn.type = "button";
    nextBtn.dataset.testid = "widget-media-next";
    nextBtn.addEventListener("click", () => sendMedia("next"));

    ctrls.append(prevBtn, playBtn, nextBtn);
    meta.append(title, artist, ctrls);
    row.append(artBox, artImg, meta);
    body.append(row);

    refs.mediaArtBox = artBox;
    refs.mediaArtImg = artImg;
    refs.mediaTitle = title;
    refs.mediaArtist = artist;
    refs.mediaPlayBtn = playBtn;
  }

  function flushScratchpadSave(saveSnippets = false) {
    window.clearTimeout(scratchSaveTimer);
    scratchSaveTimer = 0;
    const ver = scratchDraftVersion;
    const textToSave = state.scratchpad_text;
    const over = new TextEncoder().encode(textToSave).length > 16384;
    if (over && !saveSnippets) return;
    const snippetsToSave = state.pinned_snippets;
    void invoke("widgets_scratchpad_save", {
      text: over ? null : textToSave,
      snippets: snippetsToSave,
    })
      .then(() => {
        if (!over && ver > scratchSavedVersion) {
          scratchSavedVersion = ver;
        }
      })
      .catch(() => {});
  }

  function scheduleScratchpadSave() {
    window.clearTimeout(scratchSaveTimer);
    scratchSaveTimer = window.setTimeout(() => {
      flushScratchpadSave();
    }, 320);
  }

  function saveSnippetsImmediate() {
    flushScratchpadSave(true);
  }

  function renderSnippetsBar() {
    const bar = refs.snippetsBar;
    if (!bar) return;
    while (bar.firstChild) bar.removeChild(bar.firstChild);

    for (const snip of state.pinned_snippets || []) {
      const isCopied = copiedId === snip.id;
      const isErr = copyErrId === snip.id;
      const pill = el("span", "wg-snip-pill" + (isCopied ? " copied" : ""));
      pill.dataset.snippetId = snip.id;

      const labelText = isCopied ? "Copied \u2713" : isErr ? "Copy failed" : snip.label;
      const copyBtn = el("button", "wg-snip-copy", labelText);
      copyBtn.type = "button";
      copyBtn.style.border = "none";
      copyBtn.style.background = "transparent";
      copyBtn.style.color = "inherit";
      copyBtn.style.font = "inherit";
      copyBtn.style.padding = "0";
      copyBtn.style.cursor = "pointer";
      copyBtn.dataset.testid = "widget-snippet-copy-" + snip.id;
      copyBtn.addEventListener("click", () => {
        void invoke("widgets_copy_snippet", { value: snip.value })
          .then(() => {
            copyErrId = null;
            copiedId = snip.id;
            renderSnippetsBar();
            window.clearTimeout(copiedTimer);
            copiedTimer = window.setTimeout(() => {
              copiedId = null;
              renderSnippetsBar();
            }, 1400);
          })
          .catch(() => {
            copiedId = null;
            copyErrId = snip.id;
            renderSnippetsBar();
            window.clearTimeout(copiedTimer);
            copiedTimer = window.setTimeout(() => {
              copyErrId = null;
              renderSnippetsBar();
            }, 1800);
          });
      });

      const delBtn = el("button", "wg-snip-del", "\u00D7");
      delBtn.type = "button";
      delBtn.setAttribute("aria-label", "Remove snippet " + snip.label);
      delBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        state.pinned_snippets = state.pinned_snippets.filter((x) => x.id !== snip.id);
        renderSnippetsBar();
        saveSnippetsImmediate();
      });

      pill.append(copyBtn, delBtn);
      bar.append(pill);
    }

    const addBtn = el("button", "wg-snip-pill", "+ Add");
    addBtn.type = "button";
    addBtn.dataset.testid = "widget-snippet-add-toggle";
    addBtn.addEventListener("click", () => {
      addingSnippet = !addingSnippet;
      if (refs.snippetAddForm) refs.snippetAddForm.hidden = !addingSnippet;
    });
    bar.append(addBtn);
  }

  function buildScratchpadBody(body) {
    body.classList.add("wg-scratchpad-body");
    const ta = document.createElement("textarea");
    ta.className = "wg-textarea";
    ta.placeholder = "Quick notes, links, reminders\u2026";
    ta.setAttribute("aria-label", "Quick Scratchpad");
    ta.dataset.testid = "widget-scratchpad-textarea";
    ta.value = state.scratchpad_text || "";
    const count = el("small", "wg-byte-count");
    body.append(count);
    const measure = () => {
      const n = new TextEncoder().encode(ta.value).length;
      count.textContent = n > 16384 ? "Over 16 KiB limit — not saved" : n + " / 16384 bytes";
    };
    measure();
    ta.addEventListener("input", () => {
      measure();
      scratchDraftVersion += 1;
      state.scratchpad_text = ta.value;
      scheduleScratchpadSave();
    });
    ta.addEventListener("blur", () => {
      if (scratchDraftVersion !== scratchSavedVersion) {
        flushScratchpadSave();
      }
    });
    ta.addEventListener("keydown", (e) => {
      if (e.key === "Escape") {
        ta.blur();
      }
    });

    const bar = el("div", "wg-snippets-bar");
    bar.dataset.testid = "widget-snippets-bar";

    const form = el("form", "wg-snip-add-form");
    form.hidden = true;
    const lblIn = document.createElement("input");
    lblIn.className = "wg-snip-input";
    lblIn.placeholder = "Label";
    lblIn.setAttribute("aria-label", "Snippet label");
    const valIn = document.createElement("input");
    valIn.className = "wg-snip-input";
    valIn.placeholder = "Value to copy";
    valIn.setAttribute("aria-label", "Snippet value");
    const saveBtn = el("button", "wg-btn primary", "Add");
    saveBtn.type = "submit";
    form.append(lblIn, valIn, saveBtn);
    form.addEventListener("submit", (e) => {
      e.preventDefault();
      const label = lblIn.value.trim();
      const value = valIn.value.trim();
      if (!label || !value) return;
      const id = "snip-" + Date.now().toString(36);
      if (state.pinned_snippets.length >= 24) { count.textContent = "Limit reached (24/24) — remove a snippet first"; return; }
      state.pinned_snippets = [...(state.pinned_snippets || []), { id, label, value }];
      lblIn.value = "";
      valIn.value = "";
      addingSnippet = false;
      form.hidden = true;
      renderSnippetsBar();
      saveSnippetsImmediate();
    });

    body.append(ta, bar, form);
    refs.measureNote = measure;
    refs.scratchpadTa = ta;
    refs.snippetsBar = bar;
    refs.snippetAddForm = form;
    renderSnippetsBar();
  }

  function buildFocusBody(body) {
    const row = el("div", "wg-focus-row");
    const svg = svgEl("svg", { class: "wg-focus-ring", viewBox: "0 0 72 72", "aria-hidden": "true" });
    const track = svgEl("circle", { class: "wg-ring-track", cx: 36, cy: 36, r: 28 });
    const circ = 2 * Math.PI * 28;
    const arc = svgEl("circle", {
      class: "wg-ring-arc",
      cx: 36,
      cy: 36,
      r: 28,
      "stroke-dasharray": circ.toFixed(2),
      "stroke-dashoffset": "0",
    });
    const pctTxt = svgEl("text", { class: "wg-ring-sec", x: 36, y: 36 });
    pctTxt.textContent = "100%";
    svg.append(track, arc, pctTxt);

    const info = el("div", "wg-focus-info");
    const phase = el("div", "wg-focus-phase", "Focus \u00B7 Ready");
    phase.dataset.testid = "widget-focus-phase";
    const time = el("div", "wg-focus-time", "25:00");
    time.dataset.testid = "widget-focus-time";

    const acts = el("div", "wg-focus-actions");
    const toggleBtn = el("button", "wg-btn primary", "Start");
    toggleBtn.type = "button";
    toggleBtn.dataset.testid = "widget-focus-toggle";
    toggleBtn.addEventListener("click", () => {
      void invoke("focus_action", { action: "toggle" })
        .then((snap) => {
          if (snap) applyFocusState(snap);
        })
        .catch(() => {});
    });

    const resetBtn = el("button", "wg-btn", "Reset");
    resetBtn.type = "button";
    resetBtn.dataset.testid = "widget-focus-reset";
    resetBtn.addEventListener("click", () => {
      void invoke("focus_action", { action: "reset" })
        .then((snap) => {
          if (snap) applyFocusState(snap);
        })
        .catch(() => {});
    });

    acts.append(toggleBtn, resetBtn);
    info.append(phase, time, acts);
    row.append(svg, info);
    body.append(row);

    refs.focusArc = arc;
    refs.focusPct = pctTxt;
    refs.focusCirc = circ;
    refs.focusPhase = phase;
    refs.focusTime = time;
    refs.focusToggle = toggleBtn;
  }

  function attachDrag(card, handle, itemId) {
    handle.addEventListener("pointerdown", (ev) => {
      if (state.locked || ev.button !== 0) return;
      const item = state.items.find((x) => x.id === itemId);
      if (!item) return;

      ev.preventDefault();
      if (draggingId) return;
      draggingId = itemId;
      const expand = invoke("widgets_set_edit_mode", {editMode: state.edit_mode, dragging:true}).catch(()=>{});
      card.classList.add("dragging");
      try {
        handle.setPointerCapture(ev.pointerId);
      } catch {
        /* ignore */
      }

      const startX = ev.screenX;
      const startY = ev.screenY;
      const origX = item.x;
      const origY = item.y;

      function onMove(moveEv) {
        const dx = moveEv.screenX - startX;
        const dy = moveEv.screenY - startY;
        const snappedX = snapValue(origX + dx, state.snap_grid);
        const snappedY = snapValue(origY + dy, state.snap_grid);
        const clamped = clampBounds(snappedX, snappedY, item.w, item.h);
        item.x = clamped.x;
        item.y = clamped.y;
        card.style.left = "calc("+item.x+"px - var(--wg-origin-x, 0px))";
        card.style.top = "calc("+item.y+"px - var(--wg-origin-y, 0px))";
      }

      function onUp() {
        handle.removeEventListener("lostpointercapture", onUp);
        handle.removeEventListener("pointermove", onMove);
        handle.removeEventListener("pointerup", onUp);
        handle.removeEventListener("pointercancel", onUp);
        card.classList.remove("dragging");
        draggingId = null;
        const items = state.items;
        void expand.then(()=>invoke("widgets_update_layout", {items})).catch(()=>{}).finally(()=>{
          if (!draggingId) void invoke("widgets_set_edit_mode",{editMode:state.edit_mode,dragging:false}).catch(()=>{});
        });
      }

      handle.addEventListener("pointermove", onMove);
      handle.addEventListener("lostpointercapture", onUp);
      handle.addEventListener("pointerup", onUp);
      handle.addEventListener("pointercancel", onUp);
    });
  }

  function ensureCard(item) {
    let card = cards.get(item.id);
    if (!card) {
      card = el("section", "wg-card");
      card.dataset.widgetId = item.id;
      card.dataset.widgetKind = item.kind;
      card.setAttribute("aria-label", TITLES[item.kind] || item.kind);

      const handle = el("div", "wg-handle");
      handle.dataset.testid = "widget-handle-" + item.id;
      const title = el("span", "wg-title", TITLES[item.kind] || item.kind);
      const grip = el("span", "wg-grip");
      grip.setAttribute("aria-hidden", "true");
      handle.append(title, grip);

      const body = el("div", "wg-body");
      if (item.kind === "clock") buildClockBody(body);
      else if (item.kind === "system") buildSystemBody(body);
      else if (item.kind === "media") buildMediaBody(body);
      else if (item.kind === "scratchpad") buildScratchpadBody(body);
      else if (item.kind === "focus") buildFocusBody(body);

      card.append(handle, body);
      attachDrag(card, handle, item.id);
      canvas.append(card);
      cards.set(item.id, card);
    }

    card.hidden = !item.enabled;
    if (draggingId !== item.id) {
      card.style.left = "calc("+item.x+"px - var(--wg-origin-x, 0px))";
      card.style.top = "calc("+item.y+"px - var(--wg-origin-y, 0px))";
    }
    card.style.width = item.w + "px";
    card.style.height = item.h + "px";
  }

  function renderLayout() {
    for (const item of state.items) {
      ensureCard(item);
    }
  }

  function updateClock() {
    if (!refs.clockTime) return;
    const now = new Date();
    const hh = String(now.getHours()).padStart(2, "0");
    const mm = String(now.getMinutes()).padStart(2, "0");
    if (refs.clockTime.dataset.minute === hh + mm) return;
    refs.clockTime.dataset.minute = hh + mm;
    refs.clockTime.textContent = hh + ":" + mm;
    refs.clockDate.textContent = now.toLocaleDateString(undefined, {
      weekday: "short",
      month: "short",
      day: "numeric",
    });
    refs.clockMinute.textContent = mm;
    const offset = refs.clockCirc * (1 - Number(mm) / 60);
    refs.clockArc.setAttribute("stroke-dashoffset", offset.toFixed(2));
  }

  function applyGlance(g) {
    if (!g || typeof g !== "object") return;
    glanceState = { ...glanceState, ...g };
    if (refs.sysCpuVal) {
      const cpu = Math.max(0, Math.min(100, Number(glanceState.cpu_pct) || 0));
      refs.sysCpuVal.textContent = cpu + "%";
      refs.sysCpuFill.style.width = cpu + "%";
    }
    if (refs.sysRamVal) {
      const ram = Math.max(0, Math.min(100, Number(glanceState.ram_pct) || 0));
      const totalGb = glanceState.ram_total_mb ? (glanceState.ram_total_mb / 1024).toFixed(0) : "";
      const usedGb = glanceState.ram_used_mb ? (glanceState.ram_used_mb / 1024).toFixed(1) : "";
      refs.sysRamVal.textContent = totalGb ? ram + "% (" + usedGb + "/" + totalGb + " GB)" : ram + "%";
      refs.sysRamFill.style.width = ram + "%";
    }
    if (refs.sysBatVal) {
      if (typeof glanceState.battery_pct === "number") {
        const bp = Math.max(0, Math.min(100, glanceState.battery_pct));
        refs.sysBatVal.textContent = bp + "%" + (glanceState.battery_charging ? " \u26A1" : "");
        refs.sysBatFill.style.width = bp + "%";
      } else {
        refs.sysBatVal.textContent = "AC Power";
        refs.sysBatFill.style.width = "100%";
      }
    }
  }

  function applyMediaState(payload) {
    if (!payload || typeof payload !== "object") return;
    let track = null;
    if (Array.isArray(payload.sessions)) {
      const list = payload.sessions;
      track = list.find((t) => t && t.id === payload.selected) || list[0] || null;
    } else if (payload.track && typeof payload.track === "object") {
      track = payload.track;
    } else if (payload.title || payload.artist || typeof payload.playing === "boolean") {
      track = payload;
    }

    const sessionId = track && typeof track.id === "number" ? track.id : null;
    const title = (track && track.title) || "Nothing Playing";
    const artist = (track && (track.artist || track.source)) || "Open any media player";
    const playing = Boolean(track && (track.playing || track.status === "playing" || track.is_playing));
    const art = (track && (track.art || track.album_art || track.thumbnail)) || null;
    mediaState = { sessionId, title, artist, playing, art };

    if (refs.mediaTitle) refs.mediaTitle.textContent = title;
    if (refs.mediaArtist) refs.mediaArtist.textContent = artist;
    if (refs.mediaPlayBtn) refs.mediaPlayBtn.textContent = playing ? "Pause" : "Play";
    if (refs.mediaArtImg && refs.mediaArtBox) {
      if (typeof art === "string" && art.startsWith("data:image/")) {
        refs.mediaArtImg.src = art;
        refs.mediaArtImg.hidden = false;
        refs.mediaArtBox.hidden = true;
      } else {
        refs.mediaArtImg.hidden = true;
        refs.mediaArtBox.hidden = false;
      }
    }
  }

  function applyFocusState(snap) {
    if (!snap || typeof snap !== "object") return;
    focusState = { ...focusState, ...snap };
    if (!refs.focusTime) return;
    const rem = Math.max(0, Number(focusState.remaining_secs) || 0);
    const tot = Math.max(1, Number(focusState.total_secs) || 1);
    const mins = String(Math.floor(rem / 60)).padStart(2, "0");
    const secs = String(rem % 60).padStart(2, "0");
    refs.focusTime.textContent = mins + ":" + secs;

    const frac = Math.max(0, Math.min(1, rem / tot));
    refs.focusArc.setAttribute("stroke-dashoffset", (refs.focusCirc * (1 - frac)).toFixed(2));
    refs.focusPct.textContent = Math.round(frac * 100) + "%";

    const phaseMap = {
      idle: focusState.is_break ? "Break \u00B7 Ready" : "Focus \u00B7 Ready",
      running: focusState.is_break ? "Break \u00B7 Running" : "Focus \u00B7 Running",
      paused: "Paused",
      complete: "Complete",
    };
    refs.focusPhase.textContent = phaseMap[focusState.phase] || "Focus";
    refs.focusToggle.textContent = focusState.phase === "running" ? "Pause" : "Start";
  }

  let hostVisible = true;
  const dormant = () => !hostVisible || document.hidden || state.occluded;
  document.addEventListener("visibilitychange", syncTimers);
  function syncTimers() {
    window.clearInterval(clockTimer);
    window.clearInterval(glanceTimer);
    clockTimer = 0;
    glanceTimer = 0;
    if (dormant()) return;

    const clockEnabled = state.items.some((w) => w.kind === "clock" && w.enabled);
    const systemEnabled = state.items.some((w) => w.kind === "system" && w.enabled);

    if (clockEnabled) {
      updateClock();
      clockTimer = window.setInterval(updateClock, 5000);
    }

    if (systemEnabled) {
      const pollGlance = () => {
        if (dormant()) return;
        void invoke("widgets_system_glance")
          .then((g) => {
            if (g && !dormant()) applyGlance(g);
          })
          .catch(() => {});
      };
      pollGlance();
      glanceTimer = window.setInterval(pollGlance, 5000);
    }
  }

  function applyState(next) {
    if (!next || typeof next !== "object") return;
    const hasUnsavedDraft = scratchDraftVersion !== scratchSavedVersion;
    const scratchFocused = Boolean(refs.scratchpadTa && document.activeElement === refs.scratchpadTa);
    const preservedDraft = state.scratchpad_text;
    state = {
      ...state,
      ...next,
      items: draggingId ? state.items : Array.isArray(next.items) && next.items.length ? next.items : state.items,
      pinned_snippets: Array.isArray(next.pinned_snippets)
        ? next.pinned_snippets
        : state.pinned_snippets,
      tokens: next.tokens ? { ...state.tokens, ...next.tokens } : state.tokens,
    };
    if (hasUnsavedDraft || scratchFocused) {
      state.scratchpad_text = preservedDraft;
    }
    if (next.power_state && typeof next.power_state.occluded === "boolean") {
      state.occluded = next.power_state.occluded;
    }

    stage.style.setProperty("--wg-origin-x", (state.viewport?.[0] || 0)+"px");
    stage.style.setProperty("--wg-origin-y", (state.viewport?.[1] || 0)+"px");
    applyThemeTokens();
    renderLayout();

    if (refs.scratchpadTa && !hasUnsavedDraft && !scratchFocused) {
      refs.scratchpadTa.value = state.scratchpad_text || "";
      refs.measureNote();
    }
    renderSnippetsBar();
    syncTimers();
  }

  function applyPowerState(power) {
    const occluded = Boolean(power && power.occluded);
    state.occluded = occluded;
    stage.dataset.occluded = occluded ? "true" : "false";
    syncTimers();
  }

  // Pointer-tracking living-glass rim glow
  document.addEventListener(
    "pointermove",
    (ev) => {
      if (state.occluded || state.reduce_motion) return;
      const card = ev.target && ev.target.closest ? ev.target.closest(".wg-card") : null;
      if (!card) return;
      const rect = card.getBoundingClientRect();
      if (!rect.width || !rect.height) return;
      card.style.setProperty("--mx", Math.max(0, Math.min(rect.width, ev.clientX - rect.left)).toFixed(1) + "px");
      card.style.setProperty("--my", Math.max(0, Math.min(rect.height, ev.clientY - rect.top)).toFixed(1) + "px");
    },
    { passive: true },
  );

  // Expose controlled hook for QA harness
  window.__WIDGETS_SURFACE__ = {
    applyState,
    applyPowerState,
    applyGlance,
    applyMediaState,
    applyFocusState,
    getState: () => state,
  };

  window.addEventListener("pagehide", () => {
    if (scratchDraftVersion !== scratchSavedVersion) {
      flushScratchpadSave();
    }
  });

  async function syncPerformanceTier() {
    try {
      const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
      const res = await invoke("performance_tier", { reduced });
      if (res && typeof res.tier === "string") {
        document.documentElement.dataset.tier = res.tier;
      }
    } catch {
      /* ignore when mocked */
    }
  }

  async function boot() {
    stage.style.setProperty("--wg-origin-x", (state.viewport?.[0] || 0)+"px");
    stage.style.setProperty("--wg-origin-y", (state.viewport?.[1] || 0)+"px");
    applyThemeTokens();
    renderLayout();
    syncTimers();

    await Promise.all([
      listen("widgets:updated", applyState),
      listen("widgets:power_state", applyPowerState),
      listen("widgets:visibility", value => {
        hostVisible = typeof value === "boolean" ? value : value?.visible !== false && !value?.occluded;
        syncTimers();
      }),
      listen("skins:updated", () => {
        void invoke("widgets_state").then((st) => {
          if (st) applyState(st);
        });
      }),
      listen("media:state", applyMediaState),
      listen("focus:updated", applyFocusState),
      listen("performance:changed", () => {
        void syncPerformanceTier();
      }),
      listen("settings:updated", () => {
        void syncPerformanceTier();
      }),
    ]).catch(() => {});

    try {
      const initial = await invoke("widgets_state");
      if (initial) applyState(initial);
    } catch {
      /* ignore */
    }
    void syncPerformanceTier();
    try {
      const focusSnap = await invoke("focus_action", { action: "snapshot" });
      if (focusSnap) applyFocusState(focusSnap);
    } catch {
      /* ignore */
    }
    void invoke("media_action", { command: { action: "refresh" } }).catch(() => {});
  }

  void boot();
})();
