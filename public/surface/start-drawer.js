(function () {
  "use strict";

  const backdrop = document.getElementById("drawer-backdrop");
  const drawer = document.getElementById("start-drawer");
  const searchInput = document.getElementById("sd-search-input");
  const skinBadge = document.getElementById("sd-skin-badge");
  const sectionTitle = document.getElementById("sd-section-title");
  const viewToggle = document.getElementById("sd-view-toggle");
  const pinnedSection = document.getElementById("sd-pinned-section");
  const pinnedGrid = document.getElementById("sd-pinned-grid");
  const appsSection = document.getElementById("sd-apps-section");
  const appsList = document.getElementById("sd-apps-list");
  const shelfSection = document.getElementById("sd-shelf-section");
  const shelfStrip = document.getElementById("sd-shelf-strip");
  const shelfCount = document.getElementById("sd-shelf-count");
  const userAvatar = document.getElementById("sd-user-avatar");
  const userName = document.getElementById("sd-user-name");
  const pcName = document.getElementById("sd-pc-name");
  const explorerBtn = document.getElementById("sd-explorer-btn");
  const settingsBtn = document.getElementById("sd-settings-btn");
  const powerBtn = document.getElementById("sd-power-btn");
  const powerPopup = document.getElementById("sd-power-popup");
  const powerLock = document.getElementById("sd-power-lock");
  const powerSleep = document.getElementById("sd-power-sleep");
  const powerCancel = document.getElementById("sd-power-cancel");

  const PREVIEW_APPS = [
    { name: "Visual Studio Code", target: "C:\\ProgramData\\Start\\VSCode.lnk", category: "Development", icon_data_url: null },
    { name: "Windows Terminal", target: "C:\\ProgramData\\Start\\Terminal.lnk", category: "System", icon_data_url: null },
    { name: "File Explorer", target: "C:\\Windows\\explorer.exe", category: "System", icon_data_url: null },
    { name: "Spotify", target: "C:\\ProgramData\\Start\\Spotify.lnk", category: "Media", icon_data_url: null },
    { name: "Notepad", target: "C:\\Windows\\notepad.exe", category: "Utilities", icon_data_url: null },
    { name: "Calculator", target: "C:\\Windows\\System32\\calc.exe", category: "Utilities", icon_data_url: null },
  ];

  const PREVIEW_PINNED = [
    { name: "Visual Studio Code", target: "C:\\ProgramData\\Start\\VSCode.lnk", icon_data_url: null },
    { name: "Windows Terminal", target: "C:\\ProgramData\\Start\\Terminal.lnk", icon_data_url: null },
    { name: "File Explorer", target: "C:\\Windows\\explorer.exe", icon_data_url: null },
    { name: "Spotify", target: "C:\\ProgramData\\Start\\Spotify.lnk", icon_data_url: null },
  ];

  const state = {
    skinId: "default",
    skinName: "Obsidian Studio",
    view: "pinned", // "pinned" | "all"
    pinned: [],
    apps: [],
    filtered: [],
    shelf: [],
    selectedIndex: 0,
    powerOpen: false,
    wasOpen: true,
    searchTimer: 0,
    searchSeq: 0,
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

  function createIconEl(app, fallbackClass) {
    if (app.icon_data_url && String(app.icon_data_url).startsWith("data:image/")) {
      const img = document.createElement("img");
      img.className = "sd-app-icon-img";
      img.src = app.icon_data_url;
      img.alt = "";
      return img;
    }
    const badge = document.createElement("span");
    badge.className = fallbackClass;
    badge.textContent = initials(app.name);
    return badge;
  }

  function setPowerOpen(open) {
    state.powerOpen = Boolean(open);
    powerPopup.hidden = !state.powerOpen;
    powerBtn.setAttribute("aria-expanded", state.powerOpen ? "true" : "false");
  }

  function applySkinTokens(st) {
    if (!st) return;
    const skinId = st.skin_id || "default";
    const finish = st.effective_style || st.style || "acrylic";
    const iconStyle = st.icon_style === "monochrome" ? "monochrome" : "original";
    const alpha = typeof st.opacity === "number" ? Math.max(0, Math.min(1, st.opacity)) : 0.55;
    state.skinId = skinId;
    state.skinName = st.skin_name || "Obsidian Studio";
    drawer.setAttribute("data-skin", skinId);
    drawer.setAttribute("data-finish", finish);
    drawer.setAttribute("data-icon-style", iconStyle);
    backdrop.setAttribute("data-skin", skinId);
    backdrop.setAttribute("data-reduced-motion", st.reduce_motion ? "true" : "false");
    skinBadge.textContent = state.skinName;

    const root = drawer.style;
    const tokens = st.tokens || {};
    root.setProperty("--tb-alpha", String(alpha));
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
    if (st.drawer_bg || tokens.surface_bg) {
      root.setProperty("--skin-drawer-bg", st.drawer_bg || tokens.surface_bg);
    }
    if (st.drawer_border || tokens.surface_border) {
      root.setProperty("--skin-drawer-border", st.drawer_border || tokens.surface_border);
    }
    if (st.user_name) {
      userName.textContent = st.user_name;
      userAvatar.textContent = initials(st.user_name);
    }
    if (st.pc_name) {
      pcName.textContent = st.pc_name;
    }
    if (Array.isArray(st.start_drawer_pinned)) {
      state.pinned = st.start_drawer_pinned;
      renderView();
    }
  }

  function isPinned(target) {
    const key = String(target || "").toLowerCase();
    return state.pinned.some(function (p) {
      return String(p.target || "").toLowerCase() === key;
    });
  }

  function closeDrawer() {
    setPowerOpen(false);
    state.wasOpen = false;
    drawer.setAttribute("data-open", "false");
    const call = tauriInvoke("start_drawer_toggle", { open: false });
    if (call && typeof call.catch === "function") {
      call.catch(function () {});
    }
  }

  function launchApp(target) {
    if (!target) return;
    tauriInvoke("start_drawer_launch", { target })?.catch(err => {
      sectionTitle.textContent = String(err);
      sectionTitle.setAttribute("role", "alert");
    });
  }

  function togglePin(name, target) {
    const call = tauriInvoke("start_drawer_pin_toggle", { name: name, target: target });
    if (call && typeof call.then === "function") {
      call
        .then(function (updated) {
          if (updated && Array.isArray(updated.start_drawer_pinned)) {
            state.pinned = updated.start_drawer_pinned;
            renderView();
          }
        })
        .catch(function () {});
    } else {
      const key = String(target || "").toLowerCase();
      const idx = state.pinned.findIndex(function (p) {
        return String(p.target || "").toLowerCase() === key;
      });
      if (idx >= 0) {
        state.pinned.splice(idx, 1);
      } else if (state.pinned.length < 16) {
        state.pinned.push({ name: name, target: target, icon_data_url: null });
      }
      renderView();
    }
  }

  function activeItems() {
    const q = String(searchInput.value || "").trim();
    if (q || state.view === "all") {
      return state.filtered;
    }
    return state.pinned;
  }

  function renderView() {
    const q = String(searchInput.value || "").trim();
    const showingList = Boolean(q) || state.view === "all";
    drawer.setAttribute("data-view", showingList ? "all" : "pinned");
    pinnedSection.hidden = showingList;
    appsSection.hidden = !showingList;

    if (q) {
      sectionTitle.textContent = "Search results";
      viewToggle.textContent = "Clear";
      viewToggle.setAttribute("aria-pressed", "true");
    } else if (state.view === "all") {
      sectionTitle.textContent = "All apps";
      viewToggle.textContent = "‹ Back";
      viewToggle.setAttribute("aria-pressed", "true");
    } else {
      sectionTitle.textContent = "Pinned";
      viewToggle.textContent = "All apps ›";
      viewToggle.setAttribute("aria-pressed", "false");
    }

    renderPinned();
    renderApps();
  }

  function renderPinned() {
    clearNode(pinnedGrid);
    if (!state.pinned.length) {
      const empty = document.createElement("div");
      empty.className = "sd-empty";
      empty.textContent = "No pinned apps yet. Open All apps to pin your favorites.";
      pinnedGrid.appendChild(empty);
      return;
    }
    state.pinned.forEach(function (app, idx) {
      const card = document.createElement("div");
      card.className = "sd-pin-card" + (state.view === "pinned" && idx === state.selectedIndex ? " is-selected" : "");
      card.setAttribute("data-pinned-app", app.name);
      const launch = document.createElement("button");
      launch.type = "button";
      launch.className = "sd-pin-launch";
      launch.addEventListener("click", () => launchApp(app.target));
      launch.appendChild(createIconEl(app, "sd-pin-badge"));

      const label = document.createElement("span");
      label.className = "sd-pin-name";
      label.textContent = app.name;

      const unpin = document.createElement("button");
      unpin.type = "button";
      unpin.className = "sd-unpin-btn";
      unpin.setAttribute("aria-label", "Unpin " + app.name);
      unpin.textContent = "×";
      unpin.addEventListener("click", function (e) {
        e.stopPropagation();
        togglePin(app.name, app.target);
      });

      launch.appendChild(label);
      card.appendChild(launch);
      card.appendChild(unpin);
      pinnedGrid.appendChild(card);
    });
  }

  function applyFilter() {
    const q = String(searchInput.value || "").trim().toLowerCase();
    if (!q) {
      state.filtered = state.apps.slice(0, 80);
    } else {
      state.filtered = state.apps
        .filter(function (a) {
          return (
            String(a.name || "").toLowerCase().includes(q) ||
            String(a.category || "").toLowerCase().includes(q)
          );
        })
        .slice(0, 60);
    }
    state.selectedIndex = 0;
    renderView();
  }

  function renderApps() {
    clearNode(appsList);
    if (!state.filtered.length) {
      const empty = document.createElement("div");
      empty.className = "sd-empty";
      empty.textContent = "No matching apps found.";
      appsList.appendChild(empty);
      return;
    }
    state.filtered.forEach(function (app, index) {
      const row = document.createElement("div");
      row.className = "sd-app-row" + (index === state.selectedIndex ? " is-selected top-match" : "");
      row.setAttribute("data-app-row", app.name);

      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "sd-app-launch";
      btn.addEventListener("click", function () {
        launchApp(app.target);
      });

      btn.appendChild(createIconEl(app, "sd-app-dot"));

      const meta = document.createElement("span");
      meta.className = "sd-app-meta";
      const title = document.createElement("strong");
      title.textContent = app.name;
      const cat = document.createElement("small");
      cat.textContent = app.category || "Apps";
      meta.appendChild(title);
      meta.appendChild(cat);

      btn.appendChild(meta);

      const pinned = isPinned(app.target);
      const pinBtn = document.createElement("button");
      pinBtn.type = "button";
      pinBtn.className = "sd-pin-toggle" + (pinned ? " pinned" : "");
      pinBtn.setAttribute("aria-pressed", pinned ? "true" : "false");
      pinBtn.textContent = pinned ? "Pinned" : "Pin";
      pinBtn.addEventListener("click", function () {
        togglePin(app.name, app.target);
      });

      row.appendChild(btn);
      row.appendChild(pinBtn);
      appsList.appendChild(row);
    });
  }

  function renderShelf() {
    clearNode(shelfStrip);
    const items = state.shelf.filter(function (x) {
      return x && !x.missing;
    }).slice(0, 8);
    shelfCount.textContent = String(items.length);
    shelfSection.hidden = false;
    if (!items.length) {
      const empty = document.createElement("div");
      empty.className = "sd-empty";
      empty.textContent = "Drop files onto the Notch or Dock to stage recent Shelf items here.";
      shelfStrip.appendChild(empty);
      return;
    }
    items.forEach(function (item) {
      const chip = document.createElement("button");
      chip.type = "button";
      chip.className = "sd-shelf-chip";
      chip.textContent = item.name || "File";
      chip.title = item.name || "";
      chip.addEventListener("click", function () {
        const call = tauriInvoke("shelf_action", { action: "reveal", ids: [item.id] });
        if (call && typeof call.catch === "function") {
          call.catch(function () {});
        }
      });
      shelfStrip.appendChild(chip);
    });
  }

  async function refreshState() {
    const stCall = tauriInvoke("taskbar_state");
    if (stCall && typeof stCall.then === "function") {
      try {
        const st = await stCall;
        applySkinTokens(st);
        return;
      } catch (_) {}
    }
    state.pinned = PREVIEW_PINNED.slice();
    renderView();
  }

  async function refreshApps(query) {
    const q = typeof query === "string" ? query.trim() : "";
    const seq = ++state.searchSeq;
    const appsCall = tauriInvoke("start_drawer_apps", { query: q });
    if (appsCall && typeof appsCall.then === "function") {
      try {
        const list = await appsCall;
        if (seq !== state.searchSeq) return;
        const rows = Array.isArray(list) ? list : [];
        if (!q) {
          state.apps = rows;
          applyFilter();
        } else {
          state.filtered = rows.slice(0, 60);
          state.selectedIndex = 0;
          renderView();
        }
        return;
      } catch (_) {}
    }
    if (!q) {
      state.apps = PREVIEW_APPS.slice();
    }
    applyFilter();
  }

  async function refreshShelf() {
    const shelfCall = tauriInvoke("shelf_action", { action: "list", ids: [] });
    if (shelfCall && typeof shelfCall.then === "function") {
      try {
        const list = await shelfCall;
        state.shelf = Array.isArray(list) ? list : [];
        renderShelf();
        return;
      } catch (_) {}
    }
    state.shelf = [];
    renderShelf();
  }

  viewToggle.addEventListener("click", function () {
    if (String(searchInput.value || "").trim()) {
      state.searchSeq += 1;
      window.clearTimeout(state.searchTimer);
      searchInput.value = "";
      state.view = "pinned";
      applyFilter();
      return;
    }
    state.view = state.view === "pinned" ? "all" : "pinned";
    state.selectedIndex = 0;
    renderView();
  });

  const instant = document.createElement("button");
  instant.id = "sd-instant";
  instant.hidden = true;
  appsSection.prepend(instant);
  let expression = "";
  function updateInstant() {
    instant.hidden = true;
    expression = "";
    const query = searchInput.value.trim();
    if (!/\d/.test(query) || query.length > 180) return;
    void tauriInvoke("inline_calc", {query, copy:false}).then(value => {
      if (typeof value !== "string" || !value || query !== searchInput.value.trim()) return;
      expression = query;
      const display = value.replace(/^-?\d+(?:\.\d+)?(?= |$)/, n =>
        Number(n).toLocaleString("en-US", {maximumFractionDigits:10}));
      instant.textContent = "= " + display + "    ·    Press Enter or click to copy";
      instant.hidden = false;
    }).catch(()=>{});
  }
  instant.onclick = async () => {
    const query = expression;
    if (!query || query !== searchInput.value.trim()) return;
    try {
      await tauriInvoke("inline_calc", {query, copy:true});
      if (expression === query) instant.textContent = "Copied";
    } catch (_) { if (expression === query) instant.textContent = "Copy failed · Retry"; }
  };
  searchInput.addEventListener("input", function () {
    updateInstant();
    state.searchSeq += 1;
    applyFilter();
    const q = String(searchInput.value || "").trim();
    if (state.searchTimer) {
      window.clearTimeout(state.searchTimer);
      state.searchTimer = 0;
    }
    if (q) {
      state.searchTimer = window.setTimeout(function () {
        state.searchTimer = 0;
        void refreshApps(q);
      }, 120);
    }
  });

  backdrop.addEventListener("mousedown", function (e) {
    if (e.target === backdrop) {
      closeDrawer();
    } else if (state.powerOpen && !powerPopup.contains(e.target) && !powerBtn.contains(e.target)) {
      setPowerOpen(false);
    }
  });

  drawer.addEventListener("pointermove", function (e) {
    if (backdrop.getAttribute("data-reduced-motion") === "true") return;
    const rect = drawer.getBoundingClientRect();
    if (!rect.width || !rect.height) return;
    drawer.style.setProperty("--mx", (e.clientX - rect.left).toFixed(1) + "px");
    drawer.style.setProperty("--my", (e.clientY - rect.top).toFixed(1) + "px");
  });

  window.addEventListener("keydown", function (e) {
    if (e.defaultPrevented || (["Enter", " "].includes(e.key) && e.target.closest?.("button"))) return;
    if (e.key === "Escape") {
      e.preventDefault();
      if (state.powerOpen) {
        setPowerOpen(false);
      } else {
        closeDrawer();
      }
      return;
    }
    if (e.key === "Enter" && e.target === searchInput && !instant.hidden && expression === searchInput.value.trim()) {
      e.preventDefault();
      instant.click();
      return;
    }
    const items = activeItems();
    if (!items.length) return;

    const active = document.activeElement;
    const inSearch = active === searchInput;
    const onButton = active && active.tagName === "BUTTON";

    if (e.key === "ArrowDown" || (!inSearch && e.key === "ArrowRight")) {
      e.preventDefault();
      state.selectedIndex = (state.selectedIndex + 1) % items.length;
      renderView();
    } else if (e.key === "ArrowUp" || (!inSearch && e.key === "ArrowLeft")) {
      e.preventDefault();
      state.selectedIndex = (state.selectedIndex - 1 + items.length) % items.length;
      renderView();
    } else if (e.key === "Enter" && !onButton) {
      e.preventDefault();
      const target = items[state.selectedIndex] || items[0];
      if (target && target.target) launchApp(target.target);
    }
  });

  if (shelfStrip) {
    shelfStrip.addEventListener("wheel", function (e) {
      if (shelfStrip.scrollWidth > shelfStrip.clientWidth && Math.abs(e.deltaY) > Math.abs(e.deltaX)) {
        e.preventDefault();
        shelfStrip.scrollLeft += e.deltaY;
      }
    });
  }

  explorerBtn.addEventListener("click", function () {
    const call = tauriInvoke("taskbar_open_explorer");
    if (call && typeof call.catch === "function") call.catch(function () {});
  });

  settingsBtn.addEventListener("click", function () {
    const call = tauriInvoke("start_drawer_open_settings");
    if (call && typeof call.catch === "function") call.catch(function () {});
  });

  powerBtn.addEventListener("click", function () {
    setPowerOpen(!state.powerOpen);
  });

  powerCancel.addEventListener("click", function () {
    setPowerOpen(false);
  });

  powerLock.addEventListener("click", function () {
    setPowerOpen(false);
    const call = tauriInvoke("start_drawer_power", { action: "lock" });
    if (call && typeof call.catch === "function") call.catch(function () {});
  });

  powerSleep.addEventListener("click", function () {
    setPowerOpen(false);
    const call = tauriInvoke("start_drawer_power", { action: "sleep" });
    if (call && typeof call.catch === "function") call.catch(function () {});
  });

  tauriListen("taskbar:updated", function (payload) {
    applySkinTokens(payload);
    const isOpen = Boolean(payload && payload.start_drawer_open);
    if (isOpen && (!state.wasOpen || drawer.dataset.open !== "true")) {
      drawer.setAttribute("data-open", "true");
      state.searchSeq += 1;
      window.clearTimeout(state.searchTimer);
      searchInput.value = "";
      state.view = "pinned";
      applyFilter();
      window.setTimeout(function () {
        searchInput.focus();
      }, 20);
    } else if (!isOpen) {
      drawer.setAttribute("data-open", "false");
    }
    state.wasOpen = isOpen;
  });

  tauriListen("skins:updated", function () {
    void refreshState();
  });

  tauriListen("shelf:updated", function () {
    void refreshShelf();
  });

  tauriListen("shelf:changed", function () {
    void refreshShelf();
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
  tauriListen("settings:updated", syncPerformanceTier);
  syncPerformanceTier();

  drawer.setAttribute("data-open", "true");
  void refreshState();
  void refreshApps();
  void refreshShelf();
  window.setTimeout(function () {
    searchInput.focus();
  }, 30);
})();
