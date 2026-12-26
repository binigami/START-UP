import { useEffect, useState, type CSSProperties } from "react";
import { BUILTIN_SKINS, defaultSkinSlots, skinsApi } from "../../../services/skins";
import { browserPreview } from "../../../services/tauri";
import {
  formatWallpaperStatus,
  wallpaperApi,
  type WallpaperFit,
  type WallpaperMode,
  type WallpaperPowerState,
  type WallpaperState,
} from "../../../services/wallpaper";
import type { Display, Patch, Settings } from "../types";
import { GlassButton, GlassToggle, SegmentedPill } from "./Glass";
import { Icon } from "./Icon";

function filenameFromPath(p: string | null | undefined): string | null {
  if (!p) return null;
  const parts = p.split(/[\\/]/);
  return parts[parts.length - 1] || p;
}

export function WallpaperStudio({
  s,
  change,
  sync,
  monitors,
}: {
  s: Settings;
  change: Patch;
  sync?: (snapshot: Partial<Settings>) => void;
  monitors: Display[];
}) {
  const [packs, setPacks] = useState(BUILTIN_SKINS);
  useEffect(() => {
    let live = true;
    const loadPacks = () => {
      void skinsApi.list().then((rows) => {
        if (live) setPacks(rows.filter((pack) => pack.id === "default" || pack.surfaces.includes("wallpaper")));
      });
    };
    loadPacks();
    const un = skinsApi.subscribe(loadPacks).catch(() => () => {});
    return () => {
      live = false;
      void un.then((f) => f());
    };
  }, []);
  const [liveState, setLiveState] = useState<WallpaperState | null>(null);
  const [power, setPower] = useState<WallpaperPowerState>({
    paused: false,
    reason: "active",
  });
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let mounted = true;
    void wallpaperApi.state().then((st) => {
      if (!mounted || !st) return;
      setLiveState(st);
      if (st.power_state) setPower(st.power_state);
    });
    const unUpd = wallpaperApi
      .subscribeUpdated((st) => {
        if (!mounted) return;
        setLiveState(st);
        if (st.power_state) setPower(st.power_state);
      })
      .catch(() => () => {});
    const unPow = wallpaperApi
      .subscribePowerState((p) => {
        if (mounted) setPower(p);
      })
      .catch(() => () => {});
    const unErr = wallpaperApi
      .subscribeError((msg) => {
        if (mounted) setError(msg || null);
      })
      .catch(() => () => {});
    return () => {
      mounted = false;
      void unUpd.then((f) => f());
      void unPow.then((f) => f());
      void unErr.then((f) => f());
    };
  }, []);

  const skinId = s.skin_slots?.wallpaper ?? "default";
  const activeSkin = packs.find((p) => p.id === skinId) ?? BUILTIN_SKINS[0];
  const preset = liveState?.preset ?? activeSkin.wallpaper?.builtin_preset ?? "default";
  const customFile = liveState?.custom_filename ?? filenameFromPath(s.wallpaper_custom_path);
  const statusText = formatWallpaperStatus(s.wallpaper_enabled, power);
  const statusTone = !s.wallpaper_enabled ? "off" : power.paused ? "paused" : "active";
  const dimPct = Math.round((s.wallpaper_dim ?? 0) * 100);

  async function onPickMedia() {
    setBusy(true);
    setError(null);
    try {
      const updated = await wallpaperApi.pickMedia<Partial<Settings>>();
      if (updated && typeof updated === "object") {
        const next: Partial<Settings> = {
          wallpaper_custom_path: updated.wallpaper_custom_path,
          wallpaper_mode: "custom",
        };
        if (sync) {
          sync(next);
        } else {
          change({ wallpaper_mode: "custom" });
        }
        const st = await wallpaperApi.state();
        if (st) {
          setLiveState(st);
          if (st.power_state) setPower(st.power_state);
        }
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  async function onClearMedia() {
    setBusy(true);
    setError(null);
    try {
      await wallpaperApi.clearMedia();
      const next = { wallpaper_custom_path: null, wallpaper_mode: "skin" as const };
      if (sync) {
        sync(next);
      } else {
        change({ wallpaper_mode: "skin" });
      }
      const st = await wallpaperApi.state();
      if (st) {
        setLiveState(st);
        if (st.power_state) setPower(st.power_state);
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  async function onToggleManualPause() {
    setError(null);
    const nextPaused = power.reason !== "manual";
    if (browserPreview) {
      setPower({ paused: nextPaused, reason: nextPaused ? "manual" : "active" });
      return;
    }
    try {
      const next = await wallpaperApi.setPaused(nextPaused);
      setPower(next);
    } catch (e) {
      setError(String(e));
    }
  }

  async function onChangeWallpaperSkin(nextSkinId: string) {
    const nextSlots = { ...(s.skin_slots ?? defaultSkinSlots), wallpaper: nextSkinId };
    if (browserPreview) {
      change({ skin_slots: nextSlots });
      return;
    }
    try {
      const updated = await skinsApi.applySlot("wallpaper", nextSkinId);
      if (sync) {
        sync({ skin_slots: updated });
      } else {
        change({ skin_slots: updated });
      }
    } catch {
      change({ skin_slots: nextSlots });
    }
  }

  return (
    <div className="wp-studio" data-testid="wallpaper-studio">
      <section className="cv-section wp-preview-card">
        <div className="wp-preview-head">
          <div>
            <div className="cv-kicker">LIVE DESKTOP WALLPAPER ENGINE</div>
            <h2>Desktop Backdrop</h2>
          </div>
          <span
            className={"wp-status-badge " + statusTone}
            role="status"
            data-testid="wallpaper-status-badge"
            data-status={statusTone}
          >
            <i aria-hidden="true" />
            {s.wallpaper_enabled && power.paused && power.reason !== "manual" ? "Paused by " + power.reason + " policy" : statusText}
          </span>
        </div>

        <div
          className="wp-mini-frame"
          data-testid="wallpaper-mini-preview"
          data-preset={preset}
          data-mode={s.wallpaper_mode}
          data-fit={s.wallpaper_fit}
          data-paused={(!s.wallpaper_enabled || power.paused) ? "true" : "false"}
          style={{ ["--wp-preview-dim" as string]: String(s.wallpaper_dim ?? 0) } as CSSProperties}
        >
          {s.wallpaper_mode === "custom" && liveState?.image_data_url ? (
            <img
              className="wp-mini-img"
              src={liveState.image_data_url}
              alt="Custom wallpaper preview"
            />
          ) : (
            <div className="wp-mini-css" aria-hidden="true">
              <i className="wp-mini-aura" />
              <i className="wp-mini-grid" />
            </div>
          )}
          <div className="wp-mini-scrim" aria-hidden="true" />
          <div className="wp-mini-overlay">
            <span className="wp-mini-label">
              {s.wallpaper_mode === "custom"
                ? customFile
                  ? `Custom · ${customFile}`
                  : "Custom · No file selected"
                : `${activeSkin.name} · ${activeSkin.wallpaper?.label ?? "Living Preset"}`}
            </span>
            <span className="wp-mini-meta">
              {s.wallpaper_fit.toUpperCase()} · DIM {dimPct}%
            </span>
          </div>
        </div>

        <GlassToggle
          label="Enable Live Wallpaper"
          hint="0 MB RAM when off — attaches behind desktop icons only while enabled"
          on={s.wallpaper_enabled}
          change={(v) => change({ wallpaper_enabled: v })}
        />

        {error && (
          <div className="skins-banner error" role="alert" data-testid="wallpaper-error">
            <Icon name="alert" size={14} />
            <span>{error}</span>
          </div>
        )}
      </section>

      <section className="cv-section wp-controls-card">
        <div className="cv-kicker">SOURCE &amp; MEDIA</div>
        <SegmentedPill
          label="Wallpaper source"
          options={[
            { id: "skin" as WallpaperMode, label: "Active Skin Wallpaper" },
            { id: "custom" as WallpaperMode, label: "Custom Video / Image" },
          ]}
          value={s.wallpaper_mode}
          change={(v) => change({ wallpaper_mode: v })}
        />

        {s.wallpaper_mode === "skin" ? (
          <div className="wp-skin-row">
            <label className="skins-slot-select">
              <span>Wallpaper Skin Pack</span>
              <select
                aria-label="Wallpaper skin preset"
                data-testid="wallpaper-skin-select"
                value={skinId}
                onChange={(e) => void onChangeWallpaperSkin(e.target.value)}
              >
                {packs.map((pack) => (
                  <option key={pack.id} value={pack.id}>
                    {pack.name} — {pack.wallpaper?.label ?? "Preset"}
                  </option>
                ))}
              </select>
            </label>
          </div>
        ) : (
          <div className="wp-custom-box">
            <div className="wp-custom-file">
              <span>Selected local media</span>
              <strong data-testid="wallpaper-custom-filename">
                {customFile ?? "No custom video or image chosen"}
              </strong>
            </div>
            <div className="wp-custom-actions">
              <GlassButton
                disabled={busy}
                onClick={() => void onPickMedia()}
              >
                <Icon name="spark" size={14} />
                Pick Video / Image
              </GlassButton>
              <GlassButton
                disabled={busy || !s.wallpaper_custom_path}
                onClick={() => void onClearMedia()}
              >
                <Icon name="reset" size={14} />
                Clear
              </GlassButton>
            </div>
          </div>
        )}
      </section>

      <section className="cv-section wp-controls-card">
        <div className="cv-kicker">FIT, READABILITY &amp; DISPLAY</div>
        <SegmentedPill
          label="Wallpaper fit"
          options={[
            { id: "cover" as WallpaperFit, label: "Cover" },
            { id: "contain" as WallpaperFit, label: "Contain" },
            { id: "fill" as WallpaperFit, label: "Fill" },
          ]}
          value={s.wallpaper_fit}
          change={(v) => change({ wallpaper_fit: v })}
        />

        <div className="wp-slider-row">
          <div className="wp-slider-head">
            <label htmlFor="wp-dim-slider">Icon Readability Dim</label>
            <span className="value-tag" data-testid="wallpaper-dim-value">
              {dimPct}%
            </span>
          </div>
          <input
            id="wp-dim-slider"
            type="range"
            min={0}
            max={60}
            step={5}
            value={dimPct}
            aria-label="Icon Readability Dim"
            onChange={(e) =>
              change({ wallpaper_dim: Number(e.target.value) / 100 }, true)
            }
          />
          <small>Adds a subtle dark scrim so desktop icon labels remain crisp.</small>
        </div>

        {monitors.length > 1 && (
          <label className="skins-slot-select">
            <span>Target Monitor</span>
            <select
              aria-label="Wallpaper monitor"
              value={s.wallpaper_monitor}
              onChange={(e) => change({ wallpaper_monitor: e.target.value })}
            >
              <option value="primary">Primary Display</option>
              {monitors.map((m) => (
                <option key={m.id} value={m.id}>
                  {m.label}
                </option>
              ))}
            </select>
          </label>
        )}

        <div className="wp-pause-row">
          <div>
            <strong>Playback Preview</strong>
            <small>Freeze or resume wallpaper motion manually.</small>
          </div>
          <GlassButton
            data-testid="wallpaper-pause-btn"
            aria-pressed={power.reason === "manual"}
            onClick={() => void onToggleManualPause()}
          >
            {power.reason === "manual" ? "Resume Motion" : "Pause Motion"}
          </GlassButton>
        </div>
      </section>

      <section className="cv-section wp-controls-card">
        <div className="cv-kicker">POWER &amp; AUTO-PAUSE</div>
        <GlassToggle
          label="Auto-Pause on Fullscreen"
          hint="Freezes video and animations whenever a fullscreen app or game is active"
          on={s.wallpaper_pause_fullscreen}
          change={(v) => change({ wallpaper_pause_fullscreen: v })}
        />
        <GlassToggle
          label="Auto-Pause on Maximized Window"
          hint="Pauses rendering when a maximized window covers the desktop"
          on={s.wallpaper_pause_maximized}
          change={(v) => change({ wallpaper_pause_maximized: v })}
        />
        <GlassToggle
          label="Auto-Pause on Battery"
          hint="Saves laptop battery automatically whenever AC power is unplugged"
          on={s.wallpaper_pause_battery}
          change={(v) => change({ wallpaper_pause_battery: v })}
        />
        <GlassToggle
          label="Mute Video Audio"
          hint="Keep video wallpapers strictly muted by default"
          on={s.wallpaper_muted}
          change={(v) => change({ wallpaper_muted: v })}
        />
      </section>
    </div>
  );
}
