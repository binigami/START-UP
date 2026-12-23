import { useEffect, useState, type CSSProperties } from "react";
import { BUILTIN_SKINS, defaultSkinSlots, skinsApi } from "../../../services/skins";
import { browserPreview } from "../../../services/tauri";
import {
  taskbarApi,
  type TaskbarAlignment,
  type TaskbarIconStyle,
  type TaskbarMode,
  type TaskbarNotificationAction,
  type TaskbarShape,
  type TaskbarState,
  type TaskbarStyle,
} from "../../../services/taskbar";
import type { Patch, Settings } from "../types";
import { GlassButton, GlassToggle, SegmentedPill } from "./Glass";
import { Icon } from "./Icon";

const MODE_OPTIONS: { id: TaskbarMode; label: string }[] = [
  { id: "floating", label: "Floating Island" },
  { id: "docked", label: "Docked Glass" },
];

const ICON_STYLE_OPTIONS: { id: TaskbarIconStyle; label: string }[] = [
  { id: "original", label: "Original Colors" },
  { id: "monochrome", label: "Monochrome" },
];

const STYLE_OPTIONS: { id: Exclude<TaskbarStyle, "normal">; label: string }[] = [
  { id: "clear", label: "Clear" },
  { id: "blur", label: "Blur" },
  { id: "acrylic", label: "Acrylic" },
  { id: "opaque", label: "Opaque" },
];

const ALIGNMENT_OPTIONS: { id: TaskbarAlignment; label: string }[] = [
  { id: "center", label: "Center" },
  { id: "left", label: "Left" },
];

const NOTIFICATION_ACTION_OPTIONS: { id: TaskbarNotificationAction; label: string }[] = [
  { id: "windows", label: "Windows Panel" },
  { id: "notch", label: "Notch Panel" },
];

const TINT_SWATCHES = [
  { hex: "#0d1016", label: "Obsidian" },
  { hex: "#1c0c12", label: "Crimson Carbon" },
  { hex: "#1c1528", label: "Twilight Gold" },
  { hex: "#081911", label: "Emerald Core" },
  { hex: "#0d1828", label: "Midnight Blue" },
];

export function TaskbarStudio({
  s,
  change,
  sync,
}: {
  s: Settings;
  change: Patch;
  sync?: (snapshot: Partial<Settings>) => void;
}) {
  const [liveState, setLiveState] = useState<TaskbarState | null>(null);
  const [alignment, setAlignment] = useState<TaskbarAlignment>("center");
  const [status, setStatus] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let mounted = true;
    void taskbarApi.state().then((st) => {
      if (!mounted || !st) return;
      setLiveState(st);
      setAlignment(st.alignment);
    });
    const un = taskbarApi
      .subscribeUpdated((st) => {
        if (!mounted) return;
        setLiveState(st);
        setAlignment(st.alignment);
      })
      .catch(() => () => {});
    return () => {
      mounted = false;
      void un.then((f) => f());
    };
  }, []);

  const skinId = s.skin_slots?.taskbar ?? "default";
  const activeSkin = BUILTIN_SKINS.find((p) => p.id === skinId) ?? BUILTIN_SKINS[0];
  const opacityPct = Math.round((s.taskbar_opacity ?? 0.55) * 100);
  const effectiveTint = s.taskbar_use_skin_tint
    ? activeSkin.taskbar?.tint_hex ?? activeSkin.tokens.surface_bg
    : s.taskbar_tint_hex || "#0d1016";
  const rimAccent = activeSkin.taskbar?.rim_accent ?? activeSkin.tokens.accent;
  const activeMode: TaskbarMode =
    s.taskbar_mode === "docked" ? "docked" : "floating";
  const activeShape: TaskbarShape = activeMode === "docked" ? "docked" : "island";
  const activeIconStyle: TaskbarIconStyle =
    s.taskbar_icon_style === "monochrome" ? "monochrome" : "original";
  const activeNotifAction: TaskbarNotificationAction =
    s.taskbar_notification_action === "notch" ? "notch" : "windows";
  const activeStyle: Exclude<TaskbarStyle, "normal"> =
    s.taskbar_style === "clear" ||
    s.taskbar_style === "blur" ||
    s.taskbar_style === "acrylic" ||
    s.taskbar_style === "opaque"
      ? s.taskbar_style
      : "acrylic";

  async function onRestoreNative() {
    setError(null);
    setStatus(null);
    if (browserPreview) {
      change({ taskbar_enabled: false, taskbar_style: "normal" });
      setStatus("Native Windows taskbar restored.");
      return;
    }
    try {
      const updated = await taskbarApi.revertNow<Partial<Settings>>();
      if (updated && typeof updated === "object" && sync) {
        sync(updated);
      } else {
        change({ taskbar_enabled: false, taskbar_style: "normal" });
      }
      setStatus("Native Windows taskbar restored cleanly.");
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }

  async function onSetAlignment(next: TaskbarAlignment) {
    setError(null);
    setStatus(null);
    setAlignment(next);
    if (browserPreview) {
      setStatus(`Native Windows taskbar alignment preview set to ${next}.`);
      return;
    }
    try {
      const applied = await taskbarApi.setAlignment(next);
      setAlignment(applied);
      setStatus(`Windows 11 Taskbar aligned ${applied}.`);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }

  async function onChangeTaskbarSkin(nextSkinId: string) {
    const nextSlots = { ...(s.skin_slots ?? defaultSkinSlots), taskbar: nextSkinId };
    if (browserPreview) {
      change({ skin_slots: nextSlots });
      return;
    }
    try {
      const updated = await skinsApi.applySlot("taskbar", nextSkinId);
      if (sync) {
        sync({ skin_slots: updated });
      } else {
        change({ skin_slots: updated });
      }
    } catch {
      change({ skin_slots: nextSlots });
    }
  }

  async function onPreviewStartDrawer() {
    setError(null);
    setStatus(null);
    if (browserPreview) {
      setStatus("Start Menu preview opens in the desktop app (or visit /start-drawer.html).");
      return;
    }
    try {
      await taskbarApi.toggleStartDrawer(true);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }

  const previewBarStyle = {
    "--tb-tint": effectiveTint,
    "--tb-accent": rimAccent,
    "--tb-opacity": String(s.taskbar_enabled ? s.taskbar_opacity ?? 0.55 : 0.72),
    "--tb-alpha": String(s.taskbar_enabled ? s.taskbar_opacity ?? 0.55 : 0.72),
  } as CSSProperties;

  return (
    <div className="taskbar-studio" data-testid="taskbar-studio">
      <section className="cv-section">
        <div className="cv-kicker">LIVING-GLASS TASKBAR</div>
        <div className="wg-studio-head">
          <div>
            <h2>Island Taskbar &amp; Frosted Start Menu</h2>
            <p className="skins-sub">
              Update-proof Living-Glass Taskbar in Floating Island (notch-style auto-slim) or full-width Docked Glass mode with real full-color app icons and triple-failsafe native restore.
            </p>
          </div>
          <span
            className={"wg-status-pill " + (s.taskbar_enabled ? "on" : "off")}
            data-testid="taskbar-status-pill"
          >
            {s.taskbar_enabled
              ? `${activeMode === "docked" ? "Docked" : "Floating"} · ${activeStyle}`
              : liveState?.native_hidden
                ? "Restoring..."
                : "Off · Native"}
          </span>
        </div>

        <GlassToggle
          label="Enable Floating Island Taskbar"
          hint="Launch the Living-Glass Taskbar at the bottom of your primary display (0 MB RAM / 0% CPU when off)"
          on={s.taskbar_enabled}
          change={(v) =>
            change({
              taskbar_enabled: v,
              ...(v && s.taskbar_style === "normal" ? { taskbar_style: "acrylic" } : {}),
            })
          }
        />

        <SegmentedPill
          label="Taskbar Style Mode"
          options={MODE_OPTIONS}
          value={activeMode}
          change={(v) =>
            change({
              taskbar_mode: v,
              taskbar_shape: v === "docked" ? "docked" : "island",
            })
          }
        />

        {activeMode === "floating" && (
          <>
            <GlassToggle
              label="Auto-Slim Bottom Strip (Notch-style)"
              hint="After 2 seconds of idle, smoothly retract the Floating Island and wake from anywhere along the bottom screen edge while keeping bottom app controls 100% clickable"
              on={s.taskbar_auto_slim ?? true}
              change={(v) => change({ taskbar_auto_slim: v })}
            />
            {(s.taskbar_auto_slim ?? true) && (
              <GlassToggle
                label="Show Resting Bottom Strip"
                hint="Display the sleek centered resting pill while retracted, or hide it completely for an invisible full-width bottom-edge wake"
                on={s.taskbar_slim_indicator_visible ?? true}
                change={(v) => change({ taskbar_slim_indicator_visible: v })}
              />
            )}
            <GlassToggle
              label="Maximize Windows to Full Screen"
              hint="Reclaim the hidden native taskbar gap so maximized windows extend all the way to the bottom edge (always restored on disable, mode switch, or exit)"
              on={s.taskbar_reclaim_work_area ?? true}
              change={(v) => change({ taskbar_reclaim_work_area: v })}
            />
          </>
        )}

        <SegmentedPill
          label="Notification Bell Opens"
          options={NOTIFICATION_ACTION_OPTIONS}
          value={activeNotifAction}
          change={(v) => change({ taskbar_notification_action: v })}
        />

        <SegmentedPill
          label="App Icons"
          options={ICON_STYLE_OPTIONS}
          value={activeIconStyle}
          change={(v) => change({ taskbar_icon_style: v })}
        />

        <GlassToggle
          label="Hide Native Windows Taskbar"
          hint="Hide the Windows taskbar in Floating mode. Docked mode keeps the Windows work area."
          on={s.taskbar_hide_native ?? true}
          change={(v) => change({ taskbar_hide_native: v })}
        />

        <GlassToggle
          label="Cursor Wave Hover"
          hint="Liquid-glass top-edge wave crest that glides with your pointer across the Taskbar"
          on={s.taskbar_wave_effect ?? true}
          change={(v) => change({ taskbar_wave_effect: v })}
        />

        <GlassToggle
          label="Show Mini Media"
          hint="Display miniature album art and Play/Pause control inside the Taskbar"
          on={s.taskbar_show_media ?? true}
          change={(v) => change({ taskbar_show_media: v })}
        />

        <div className="tb-safety-row">
          <GlassButton
            onClick={() => void onRestoreNative()}
            data-testid="taskbar-restore-default"
          >
            <Icon name="reset" size={14} />
            Restore Native Taskbar
          </GlassButton>
        </div>

        {error && (
          <div className="skins-banner error" role="alert" data-testid="taskbar-error">
            <Icon name="alert" size={14} />
            <span>{error}</span>
          </div>
        )}
        {status && (
          <div className="skins-banner ok" role="status" data-testid="taskbar-status">
            <Icon name="check" size={14} />
            <span>{status}</span>
          </div>
        )}
      </section>

      <section className="cv-section">
        <div className="cv-kicker">LIVE TASKBAR PREVIEW · {activeSkin.name.toUpperCase()}</div>
        <div
          className="tb-preview-stage"
          data-testid="taskbar-live-preview"
          data-mode={activeMode}
          data-style={s.taskbar_enabled ? activeStyle : "normal"}
          data-finish={s.taskbar_enabled ? activeStyle : "normal"}
          data-icon-style={activeIconStyle}
          data-shape={activeShape}
          data-alignment={alignment}
          data-skin={activeSkin.id}
          style={previewBarStyle}
        >
          <div className="tb-preview-wallpaper" aria-hidden="true" />
          <div
            className={
              "tb-preview-bar style-" +
              (s.taskbar_enabled ? activeStyle : "normal") +
              " shape-" +
              activeShape
            }
          >
            <div className={"tb-preview-icons align-" + alignment}>
              <span className="tb-preview-start" title="Start" />
              <span className="tb-preview-app color-blue" />
              <span className="tb-preview-app color-green active" />
              <span className="tb-preview-app color-amber" />
            </div>
            <div className="tb-preview-tray">
              <span>{s.taskbar_enabled ? (activeMode === "docked" ? "DOCKED" : "FLOATING") : "NATIVE"}</span>
              <span>{s.taskbar_enabled ? `${opacityPct}%` : "100%"}</span>
            </div>
          </div>
        </div>
      </section>

      <section className="cv-section">
        <div className="cv-kicker">GLASS FINISH &amp; SKIN TINT</div>
        <SegmentedPill
          label="Taskbar Finish"
          options={STYLE_OPTIONS}
          value={activeStyle}
          change={(v) => change({ taskbar_style: v, taskbar_enabled: true })}
        />

        <div className="wp-slider-row">
          <div className="wp-slider-head">
            <label htmlFor="tb-opacity-slider">Glass Opacity</label>
            <strong data-testid="taskbar-opacity-value">{opacityPct}%</strong>
          </div>
          <input
            id="tb-opacity-slider"
            type="range"
            min={0}
            max={100}
            step={1}
            value={opacityPct}
            onChange={(e) =>
              change({ taskbar_opacity: Number(e.target.value) / 100 }, true)
            }
          />
          <small>Controls living-glass translucency for the Island Taskbar and Frosted Start Menu (0%–100%).</small>
        </div>

        <GlassToggle
          label="Match Active Skin Tint"
          hint={`Automatically inherit taskbar tint from the active .startskin Taskbar slot (${activeSkin.name})`}
          on={s.taskbar_use_skin_tint}
          change={(v) => change({ taskbar_use_skin_tint: v })}
        />

        <div className="wg-controls-row">
          <label className="skins-slot-select">
            <span>Taskbar Skin Slot</span>
            <select
              aria-label="Taskbar skin pack"
              data-testid="taskbar-skin-select"
              value={skinId}
              onChange={(e) => void onChangeTaskbarSkin(e.target.value)}
            >
              {BUILTIN_SKINS.map((pack) => (
                <option key={pack.id} value={pack.id}>
                  {pack.name}
                </option>
              ))}
            </select>
          </label>

          {!s.taskbar_use_skin_tint && (
            <div className="tb-tint-picker">
              <span>Custom Tint</span>
              <div className="tb-swatches">
                {TINT_SWATCHES.map((sw) => (
                  <button
                    key={sw.hex}
                    type="button"
                    className={"tb-swatch" + (s.taskbar_tint_hex === sw.hex ? " on" : "")}
                    title={sw.label}
                    aria-label={`Set tint ${sw.label}`}
                    style={{ background: sw.hex }}
                    onClick={() => change({ taskbar_tint_hex: sw.hex })}
                  />
                ))}
              </div>
            </div>
          )}
        </div>
      </section>

      <section className="cv-section">
        <div className="cv-kicker">NATIVE WINDOWS 11 SHELL</div>
        <SegmentedPill
          label="Windows 11 Taskbar Alignment"
          options={ALIGNMENT_OPTIONS}
          value={alignment}
          change={(v) => void onSetAlignment(v)}
        />
      </section>

      <section className="cv-section">
        <div className="cv-kicker">FROSTED LIVING-GLASS START MENU (WIN KEY / ALT+SPACE)</div>
        <GlassToggle
          label="Living-Glass Start Menu"
          hint="Lazy DWM-blurred Start Menu with instant app search, 6-column real app icons, and recent Shelf files (0 MB RAM when off)"
          on={s.start_drawer_enabled}
          change={(v) => change({ start_drawer_enabled: v })}
        />

        {s.start_drawer_enabled && (
          <>
            <GlassToggle
              label="Open with Windows Key (Win)"
              hint="Tap the solo Windows key to toggle the Living-Glass Start Menu while Win+D, Win+E, Win+R, Win+V, Win+L, and Win+Shift+S stay 100% native"
              on={s.start_menu_win_key ?? true}
              change={(v) => change({ start_menu_win_key: v })}
            />
            <GlassToggle
              label="Also enable Alt+Space"
              hint="Keep Alt+Space registered as a secondary keyboard shortcut for opening the Start Menu"
              on={s.start_menu_alt_space ?? true}
              change={(v) => change({ start_menu_alt_space: v })}
            />
          </>
        )}

        <div className="wg-action-row">
          <GlassButton
            onClick={() => void onPreviewStartDrawer()}
            data-testid="start-drawer-preview-btn"
          >
            <Icon name="spark" size={14} />
            Open Start Menu Preview
          </GlassButton>
        </div>
      </section>
    </div>
  );
}
