import { useEffect, useRef, useState, type CSSProperties } from "react";
import { BUILTIN_SKINS, defaultSkinSlots, skinsApi } from "../../../services/skins";
import { browserPreview } from "../../../services/tauri";
import {
  taskbarApi,
  type NativePreference,
  type NativePreferences,
  type TaskbarStyle,
} from "../../../services/taskbar";
import type { Patch, Settings } from "../types";
import { GlassButton, GlassToggle, SegmentedPill } from "./Glass";
import { Icon } from "./Icon";

const FINISH_OPTIONS: { id: TaskbarStyle; label: string }[] = [
  { id: "clear", label: "Clear" },
  { id: "translucent", label: "Translucent" },
  { id: "blur", label: "Blur" },
  { id: "acrylic", label: "Acrylic" },
  { id: "opaque", label: "Opaque" },
  { id: "normal", label: "Windows Default" },
];
const MAX_OPTIONS = [
  { id: "acrylic", label: "Acrylic" },
  { id: "opaque", label: "Opaque" },
  { id: "blur", label: "Blur" },
] as const;
const ON_OFF = [[0, "Off"], [1, "On"]] as const;

type Control = {
  key: NativePreference;
  label: string;
  options: readonly (readonly [number, string])[];
  reset: number;
};
const TASKBAR_CONTROLS: Control[] = [
  { key: "alignment", label: "Taskbar alignment", options: [[0, "Left"], [1, "Center"]], reset: 1 },
  { key: "auto_hide", label: "Auto-hide taskbar", options: ON_OFF, reset: 0 },
  { key: "search", label: "Search button", options: [[0, "Hidden"], [1, "Icon"], [2, "Icon + Label"], [3, "Box"]], reset: 3 },
  { key: "task_view", label: "Task View button", options: ON_OFF, reset: 1 },
  { key: "widgets", label: "Widgets button", options: ON_OFF, reset: 1 },
];
const START_CONTROLS: Control[] = [
  { key: "start_layout", label: "Start layout", options: [[0, "Default"], [1, "More Pins"], [2, "More Recommendations"]], reset: 0 },
  { key: "recent", label: "Show recently opened items", options: ON_OFF, reset: 1 },
  { key: "recommendations", label: "Show recommendations / tips", options: ON_OFF, reset: 1 },
];
const CONTROLS = [...TASKBAR_CONTROLS, ...START_CONTROLS];
const previewPrefs: NativePreferences = {
  alignment: 1, auto_hide: 0, search: 3, task_view: 1, widgets: 1,
  start_layout: 0, recent: 1, recommendations: 1, warnings: [],
};
const emptyPrefs: NativePreferences = {
  alignment: null, auto_hide: null, search: null, task_view: null, widgets: null,
  start_layout: null, recent: null, recommendations: null, warnings: [],
};

export function TaskbarStudio({
  s, change, sync,
}: {
  s: Settings; change: Patch; sync?: (snapshot: Partial<Settings>) => void;
}) {
  const [native, setNative] = useState<NativePreferences>(browserPreview ? previewPrefs : emptyPrefs);
  const [selected, setSelected] = useState<NativePreference[]>([]);
  const [busy, setBusy] = useState(false);
  const busyRef = useRef(false);
  const generation = useRef(0);
  const [status, setStatus] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [backdropError, setBackdropError] = useState<string | null>(null);

  async function refresh() {
    if (browserPreview) return;
    const request = ++generation.current;
    try {
      const st = await taskbarApi.state();
      if (st && request === generation.current) {
        setNative(st.native);
        setBackdropError(st.error);
      }
    } catch (e) {
      if (request === generation.current) setError(String(e));
    }
  }
  useEffect(() => {
    void refresh();
    // Native styling is debounced. Re-read once after a settings change, not
    // via an always-running polling timer.
    const id = window.setTimeout(() => void refresh(), 800);
    return () => { generation.current++; window.clearTimeout(id); };
  }, [s.taskbar_enabled, s.taskbar_style, s.taskbar_opacity, s.taskbar_dynamic_maximized, s.taskbar_maximized_style, s.taskbar_use_skin_tint, s.taskbar_tint_hex, s.skin_slots?.taskbar]);

  const skinId = s.skin_slots?.taskbar ?? "default";
  const activeSkin = BUILTIN_SKINS.find((p) => p.id === skinId) ?? BUILTIN_SKINS[0];
  const activeStyle = s.taskbar_enabled ? s.taskbar_style : "normal";
  const opacityPct = Math.round((s.taskbar_opacity ?? 0.55) * 100);
  const effectiveTint = s.taskbar_use_skin_tint
    ? activeSkin.taskbar?.tint_hex ?? activeSkin.tokens.surface_bg
    : s.taskbar_tint_hex || "#0d1016";
  const alignment = native.alignment === 0 ? "left" : "center";
  const previewStyle = {
    "--tb-tint": effectiveTint,
    "--tb-alpha": String(s.taskbar_opacity),
    "--tb-accent": activeSkin.tokens.accent,
  } as CSSProperties;

  async function setPreference(control: Control, value: number) {
    if (busyRef.current) return;
    busyRef.current = true;
    setBusy(true); setStatus(null); setError(null);
    try {
      await taskbarApi.setNative(control.key, value);
      if (browserPreview) setNative((old) => ({ ...old, [control.key]: value }));
      setStatus(browserPreview ? `${control.label} preview updated.` : `${control.label} saved to Windows.`);
    } catch (e) {
      setError(String(e));
    } finally {
      await refresh();
      busyRef.current = false; setBusy(false);
    }
  }

  async function restoreDefaults() {
    if (busyRef.current) return;
    busyRef.current = true; setBusy(true); setStatus(null); setError(null);
    const failures: string[] = [];
    try {
      const updated = await taskbarApi.revertNow<Partial<Settings>>();
      if (updated && sync) sync({taskbar_enabled: updated.taskbar_enabled, taskbar_style: updated.taskbar_style});
      else change({ taskbar_enabled: false, taskbar_style: "normal" });
    } catch (e) {
      failures.push(`Backdrop: ${String(e)}`);
    }
    // Preferences persist in Windows; reset only explicitly checked controls.
    for (const control of CONTROLS.filter(c => selected.includes(c.key))) {
      try {
        await taskbarApi.setNative(control.key, control.reset);
        if (browserPreview) setNative(old => ({ ...old, [control.key]: control.reset }));
      } catch (e) {
        failures.push(`${control.label}: ${String(e)}`);
      }
    }
    await refresh();
    if (failures.length) setError(failures.join(" "));
    else setStatus("Windows backdrop restored; selected native preferences reset.");
    busyRef.current = false; setBusy(false);
  }

  async function changeSkin(next: string) {
    setError(null);
    if (browserPreview) {
      change({ skin_slots: { ...(s.skin_slots ?? defaultSkinSlots), taskbar: next } });
      return;
    }
    try {
      const updated = await skinsApi.applySlot("taskbar", next);
      if (sync) sync({ skin_slots: updated }); else change({ skin_slots: updated });
    } catch (e) { setError(String(e)); }
  }

  function renderControl(control: Control) {
    return (
      <label className="skins-slot-select" key={control.key}>
        <span>{control.label}</span>
        <select aria-label={control.label} data-testid={`native-${control.key}`} value={native[control.key] ?? ""} disabled={busy}
          onChange={(e) => void setPreference(control, Number(e.target.value))}>
          {native[control.key] == null && <option value="" disabled>Windows default / not reported</option>}
          {control.options.map(([value, label]) => <option key={value} value={value}>{label}</option>)}
        </select>
      </label>
    );
  }

  return (
    <div className="taskbar-studio" data-testid="taskbar-studio">
      <section className="cv-section">
        <div className="cv-kicker">NATIVE WINDOWS 11</div>
        <div className="wg-studio-head">
          <div><h2>Taskbar &amp; Start Customization</h2>
            <p className="skins-sub">Style the real Windows taskbar on every monitor. Windows keeps its native Start menu, shortcuts, tray and work area.</p>
          </div>
          <span className={"wg-status-pill " + (s.taskbar_enabled ? "on" : "off")} data-testid="taskbar-status-pill">
            {s.taskbar_enabled ? `Native · ${activeStyle}` : "Off · Windows Default"}
          </span>
        </div>
        <GlassToggle label="Enable Native Taskbar Styling" hint="Applies a backdrop to Explorer; turning it off restores the original Windows finish."
          on={s.taskbar_enabled} change={v => change({ taskbar_enabled: v, ...(v && s.taskbar_style === "normal" ? { taskbar_style: "acrylic" } : {}) })}/>
        <div className="tb-preview-stage" data-testid="taskbar-live-preview" data-style={activeStyle} data-alignment={alignment} style={previewStyle}>
          <div className="tb-preview-wallpaper" aria-hidden="true"/>
          <div className={`tb-preview-bar style-${activeStyle} shape-docked`}>
            <div className={`tb-preview-icons align-${alignment}`}>
              <span className="tb-preview-start"/><span className="tb-preview-app color-blue"/><span className="tb-preview-app color-green active"/><span className="tb-preview-app color-amber"/>
            </div>
            <div className="tb-preview-tray"><span>NATIVE</span><span>{opacityPct}%</span></div>
          </div>
        </div>
        <p className="skins-sub">Illustrative preview. Windows build, accessibility settings and graphics drivers may change or reject a backdrop.</p>
        <SegmentedPill label="Desktop Taskbar Finish" options={FINISH_OPTIONS} value={s.taskbar_style} change={v => change({ taskbar_style: v, taskbar_enabled: v !== "normal" })}/>
        <GlassToggle label="Dynamic Maximized Finish" hint="Use a different finish on monitors with maximized windows."
          on={s.taskbar_dynamic_maximized} change={v => change({ taskbar_dynamic_maximized: v })}/>
        {s.taskbar_dynamic_maximized && <SegmentedPill label="Maximized Window Finish" options={MAX_OPTIONS} value={s.taskbar_maximized_style} change={v => change({ taskbar_maximized_style: v })}/>}
        <p className="skins-sub">While native Start is open, apply an opaque taskbar for legibility and restore the desktop finish when Start closes.</p>
        <div className="wp-slider-row">
          <div className="wp-slider-head"><label htmlFor="tb-opacity-slider">Tint Opacity</label><strong data-testid="taskbar-opacity-value">{opacityPct}%</strong></div>
          <input id="tb-opacity-slider" type="range" min={0} max={100} value={opacityPct} onChange={e => change({ taskbar_opacity: Number(e.target.value)/100 }, true)}/>
          <small>Clear and Opaque use fixed transparency; Translucent, Blur and Acrylic depend on Windows support.</small>
        </div>
        <GlassToggle label="Match Active Skin Tint" hint="Inherit tint from the selected Taskbar skin slot." on={s.taskbar_use_skin_tint} change={v => change({ taskbar_use_skin_tint: v })}/>
        <label className="skins-slot-select"><span>Taskbar skin pack</span>
          <select aria-label="Taskbar skin pack" data-testid="taskbar-skin-select" value={skinId} onChange={e => void changeSkin(e.target.value)}>
            {BUILTIN_SKINS.map(pack => <option key={pack.id} value={pack.id}>{pack.name}</option>)}
          </select>
        </label>
        {!s.taskbar_use_skin_tint && <label className="skins-slot-select"><span>Custom Tint</span><input aria-label="Custom Tint" type="color" value={s.taskbar_tint_hex} onChange={e => change({taskbar_tint_hex: e.target.value}, true)}/></label>}
      </section>
      <section className="cv-section">
        <div className="cv-kicker">PERSISTENT NATIVE TASKBAR</div>
        <p className="skins-sub">These settings are written to your Windows user profile, independently of styling. They remain after Start Up exits. Windows may require reopening its Start menu or restarting Explorer to reflect a saved change.</p>
        {TASKBAR_CONTROLS.map(renderControl)}
      </section>
      <section className="cv-section">
        <div className="cv-kicker">PERSISTENT NATIVE START MENU</div>
        {START_CONTROLS.map(renderControl)}
        <p className="skins-sub">Available options depend on your Windows version, edition and policies. This does not replace or modify the native Start visual tree.</p>
      </section>
      <section className="cv-section">
        <div className="cv-kicker">RESTORE WINDOWS DEFAULTS</div>
        <p className="skins-sub">Backdrop is always restored. Choose only the native preferences you want to reset to the defaults shown here; everything else stays unchanged.</p>
        {CONTROLS.map(control => <label key={control.key} style={{display:"flex", gap:8, alignItems:"center"}}>
          <input type="checkbox" data-testid={`reset-${control.key}`} checked={selected.includes(control.key)} disabled={busy}
            onChange={e => setSelected(old => e.target.checked ? [...old,control.key] : old.filter(key => key !== control.key))}/>
          {control.label} → {control.options.find(([v]) => v === control.reset)?.[1]}
        </label>)}
        <div className="tb-safety-row">
          <GlassButton disabled={busy} onClick={() => void restoreDefaults()} data-testid="taskbar-restore-default"><Icon name="reset" size={14}/>Restore Windows Taskbar &amp; Start Defaults</GlassButton>
          <GlassButton disabled={busy} onClick={() => void refresh()}>Refresh Windows values</GlassButton>
        </div>
      </section>
      {backdropError && <div className="skins-banner error" role="alert">{backdropError}</div>}
      {native.warnings.map(warning => <small key={warning}>{warning}</small>)}
      {error && <div className="skins-banner error" role="alert" data-testid="taskbar-error">{error}</div>}
      {status && <div className="skins-banner ok" role="status" data-testid="taskbar-status">{status}</div>}
    </div>
  );
}
