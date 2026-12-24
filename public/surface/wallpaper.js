"use strict";

(function () {
  const stage = document.getElementById("wallpaper-stage");
  const cssScene = document.getElementById("wp-css-scene");
  const videoEl = document.getElementById("wp-video");
  const imgEl = document.getElementById("wp-image");

  if (!stage || !cssScene || !videoEl || !imgEl) return;

  let currentVideoKey = "";
  let isPaused = false, privacyPaused=false, latestPower=null;
  let releaseTimer, still, savedTime = 0, savedSrc = "";
  // Keep one bounded still while releasing the decoder and its reference frames.
  function clearStill() {
    clearTimeout(releaseTimer);
    releaseTimer = null;
    videoEl.onloadedmetadata = null;
    savedSrc = "";
    still?.remove();
    still = null;
  }
  function syncDecoder() {
    if (!isPaused) {
      clearTimeout(releaseTimer);
      releaseTimer = null;
      if (still && savedSrc && savedSrc === currentVideoKey && !videoEl.hasAttribute("src")) {
        const src = savedSrc;
        videoEl.onloadedmetadata = () => {
          videoEl.onloadedmetadata = null;
          if (currentVideoKey !== src || !still) return;
          videoEl.currentTime = savedTime;
          if (!isPaused) playVideoSafely();
        };
        videoEl.src = src;
      }
      return;
    }
    if (releaseTimer || videoEl.hidden || !currentVideoKey || !videoEl.hasAttribute("src")) return;
    releaseTimer = setTimeout(() => {
      releaseTimer = null;
      if (!isPaused || videoEl.hidden || videoEl.readyState < 2) return;
      const frame = document.createElement("canvas");
      const ratio = Math.min(1,1920/videoEl.videoWidth,1080/videoEl.videoHeight);
      frame.width = Math.max(1, Math.round(videoEl.videoWidth*ratio));
      frame.height = Math.max(1, Math.round(videoEl.videoHeight*ratio));
      const ctx = frame.getContext("2d", {alpha:false});
      if (!ctx) return;
      try { ctx.drawImage(videoEl,0,0,frame.width,frame.height); } catch { return; }
      clearStill();
      still = frame;
      frame.className = "wp-media";
      videoEl.after(frame);
      savedTime = videoEl.currentTime;
      savedSrc = currentVideoKey;
      videoEl.pause();
      videoEl.removeAttribute("src");
      videoEl.load();
    },6000);
  }
  let lastReportedError = null;

  function reportError(message) {
    const cleaned = typeof message === "string" && message.trim() ? message.trim() : null;
    if (cleaned) {
      stage.dataset.error = cleaned;
    } else {
      delete stage.dataset.error;
    }
    if (lastReportedError === cleaned) return;
    lastReportedError = cleaned;
    const tauri = window.__TAURI__;
    if (tauri && tauri.core && typeof tauri.core.invoke === "function") {
      try {
        void Promise.resolve(tauri.core.invoke("wallpaper_report_error", { error: cleaned })).catch(function () {});
      } catch {
        /* ignore */
      }
    }
  }

  function toAssetUrl(path) {
    if (!path) return "";
    if (
      path.startsWith("asset:") ||
      path.startsWith("http://asset.localhost") ||
      path.startsWith("https://asset.localhost") ||
      path.startsWith("data:")
    ) {
      return path;
    }
    const conv = window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.convertFileSrc;
    if (typeof conv === "function") {
      try {
        return conv(path, "asset");
      } catch {
        return "";
      }
    }
    return path;
  }

  function teardownVideo() {
    clearStill();
    videoEl.onerror = null;
    videoEl.onloadeddata = null;
    videoEl.onplaying = null;
    try {
      if (!videoEl.paused) videoEl.pause();
    } catch {
      /* ignore */
    }
    videoEl.hidden = true;
    if (videoEl.hasAttribute("src") || videoEl.src) {
      videoEl.removeAttribute("src");
      try {
        videoEl.load();
      } catch {
        /* ignore */
      }
    }
    currentVideoKey = "";
  }

  function playVideoSafely() {
    if (isPaused || videoEl.onloadedmetadata || videoEl.hidden || !videoEl.getAttribute("src")) return;
    try {
      const p = videoEl.play();
      if (p && typeof p.catch === "function") {
        p.catch(function (err) {
          if (err && err.name === "AbortError") return;
          if (isPaused || err?.name === "AbortError") return;
          if (!videoEl.muted && err && err.name === "NotAllowedError") {
            videoEl.muted = true;
            videoEl.defaultMuted = true;
            videoEl.volume = 0;
            const retry = videoEl.play();
            if (retry && typeof retry.catch === "function") {
              retry.catch(function () {});
            }
            return;
          }
          const detail = (err && err.message) || String(err || "Playback blocked");
          console.error("[wallpaper] video play failed:", detail);
          reportError("Video wallpaper playback failed: " + detail);
        });
      }
    } catch (err) {
      const detail = (err && err.message) || String(err || "Playback error");
      console.error("[wallpaper] video play threw:", detail);
      reportError("Video wallpaper playback failed: " + detail);
    }
  }

  function applyPowerState(power) {
    latestPower=power;
    const paused = privacyPaused||Boolean(power && power.paused);
    const reason = (power && typeof power.reason === "string" && power.reason) || (paused ? "manual" : "active");
    isPaused = paused;
    syncDecoder();
    stage.dataset.paused = paused ? "true" : "false";
    stage.dataset.pauseReason = reason;

    if (paused) {
      if (!videoEl.paused) {
        try {
          videoEl.pause();
        } catch {
          /* ignore */
        }
      }
    } else if (!videoEl.hidden && videoEl.getAttribute("src")) {
      playVideoSafely();
    }
  }

  function applyState(state) {
    if (!state || typeof state !== "object") return;

    if (state.power_state) {
      latestPower=state.power_state;
      const paused = privacyPaused||Boolean(state.power_state.paused);
      const reason =
        (typeof state.power_state.reason === "string" && state.power_state.reason) ||
        (paused ? "manual" : "active");
      isPaused = paused;
      stage.dataset.paused = paused ? "true" : "false";
      stage.dataset.pauseReason = reason;
    }

    const preset = typeof state.preset === "string" && state.preset ? state.preset : "default";
    const fit =
      state.fit === "contain" || state.fit === "fill" ? state.fit : "cover";
    const dim =
      typeof state.dim === "number" && Number.isFinite(state.dim)
        ? Math.max(0, Math.min(0.6, state.dim))
        : 0;
    const sourceKind =
      state.source_kind === "video" || state.source_kind === "image"
        ? state.source_kind
        : "css";

    stage.dataset.preset = preset;
    stage.dataset.fit = fit;
    stage.dataset.source = sourceKind;
    stage.style.setProperty("--wallpaper-dim", dim.toFixed(3));

    if (state.tokens && typeof state.tokens === "object") {
      if (typeof state.tokens.accent === "string") {
        stage.style.setProperty("--wp-accent", state.tokens.accent);
      }
      if (typeof state.tokens.glow === "string") {
        stage.style.setProperty("--wp-glow", state.tokens.glow);
      }
      if (typeof state.tokens.surface_bg === "string") {
        stage.style.setProperty("--wp-bg", state.tokens.surface_bg);
      }
    }

    if (sourceKind === "video" && state.media_path) {
      const nextUrl = toAssetUrl(state.media_path);
      if (!nextUrl) {
        teardownVideo();
        cssScene.hidden = false;
        reportError("Could not resolve local video wallpaper URL.");
        return;
      }
      cssScene.hidden = true;
      imgEl.hidden = true;
      imgEl.removeAttribute("src");
      videoEl.hidden = false;
      const muted = state.muted !== false;
      videoEl.muted = muted;
      videoEl.defaultMuted = muted;
      videoEl.volume = muted ? 0 : 1;
      videoEl.autoplay = false;
      videoEl.preload = "metadata";
      videoEl.disablePictureInPicture = true;
      videoEl.disableRemotePlayback = true;
      videoEl.loop = true;
      videoEl.playsInline = true;
      videoEl.onloadeddata = function () {
        if (isPaused) syncDecoder();
        reportError(null);
      };
      videoEl.onplaying = function () {
        clearStill();
        if (isPaused) { videoEl.pause(); syncDecoder(); }
        reportError(null);
      };
      videoEl.onerror = function () {
        const mediaErr = videoEl.error;
        const code = mediaErr ? mediaErr.code : 0;
        const msg =
          code === 4
            ? "Unsupported video codec or unreadable local wallpaper file."
            : "Could not decode local video wallpaper (code " + code + ").";
        console.error("[wallpaper] video error:", msg, nextUrl);
        reportError(msg);
      };
      if (currentVideoKey !== nextUrl) {
        clearStill();
        currentVideoKey = nextUrl;
        videoEl.src = nextUrl;
        try {
          videoEl.load();
        } catch {
          /* ignore */
        }
      }
      syncDecoder();
      if (isPaused) {
        try {
          videoEl.pause();
        } catch {
          /* ignore */
        }
      } else {
        playVideoSafely();
      }
    } else if (sourceKind === "image" && state.image_data_url) {
      teardownVideo();
      reportError(null);
      cssScene.hidden = true;
      imgEl.hidden = false;
      if (imgEl.getAttribute("src") !== state.image_data_url) {
        imgEl.setAttribute("src", state.image_data_url);
      }
    } else {
      teardownVideo();
      reportError(null);
      imgEl.hidden = true;
      imgEl.removeAttribute("src");
      cssScene.hidden = false;
    }
  }

  window.__WALLPAPER_ENGINE__ = {
    applyState: applyState,
    applyPowerState: applyPowerState,
  };

  async function refreshFromHost() {
    const tauri = window.__TAURI__;
    if (!tauri || !tauri.core || typeof tauri.core.invoke !== "function") {
      return;
    }
    try {
      const fresh = await tauri.core.invoke("wallpaper_state");
      applyState(fresh);
    } catch {
      /* Browser preview or mocked host without wallpaper_state */
    }
  }

  async function syncPerformanceTier() {
    const tauri = window.__TAURI__;
    if (!tauri || !tauri.core || typeof tauri.core.invoke !== "function") return;
    try {
      const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
      const res = await tauri.core.invoke("performance_tier", { reduced });
      if (res && typeof res.tier === "string") {
        document.documentElement.dataset.tier = res.tier;
      }
    } catch {
      /* ignore when mocked */
    }
  }

  async function init() {
    const tauri = window.__TAURI__;
    if (!tauri || !tauri.core || typeof tauri.core.invoke !== "function") {
      return;
    }
    await refreshFromHost();
    void syncPerformanceTier();
    if (tauri.event && typeof tauri.event.listen === "function") {
      try {
        const privacy=on=>{privacyPaused=on===true;applyPowerState(latestPower)};
        await tauri.event.listen("privacy:changed",ev=>privacy(ev.payload));
        void tauri.core.invoke("safe_mode",{}).then(privacy).catch(()=>{});
        await tauri.event.listen("wallpaper:updated", function (ev) {
          applyState(ev && ev.payload);
        });
        await tauri.event.listen("wallpaper:power_state", function (ev) {
          applyPowerState(ev && ev.payload);
        });
        await tauri.event.listen("skins:updated", function () {
          void refreshFromHost();
        });
        await tauri.event.listen("performance:changed", function () {
          void syncPerformanceTier();
        });
        await tauri.event.listen("settings:updated", function () {
          void syncPerformanceTier();
        });
      } catch (err) {
        console.error("[wallpaper] event listen failed:", err);
      }
    }
  }

  void init();
})();
