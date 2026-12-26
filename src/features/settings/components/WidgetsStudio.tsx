import { useEffect, useState, type CSSProperties } from "react";
import { BUILTIN_SKINS, defaultSkinSlots, skinsApi } from "../../../services/skins";
import { browserPreview } from "../../../services/tauri";
import {
  defaultWidgetItems,
  widgetsApi,
  type PinnedSnippet,
  type WidgetPlacement,
  type WidgetsState,
} from "../../../services/widgets";
import type { Display, Patch, Settings } from "../types";
import { GlassButton, GlassToggle } from "./Glass";
import { Icon } from "./Icon";

const WIDGET_META: Record<string, { label: string; hint: string }> = {
  clock: {
    label: "Studio Clock & Date",
    hint: "Crisp live time, date, and seconds arc with skin-tinted glow.",
  },
  system: {
    label: "System Glance",
    hint: "Honest live CPU, RAM, and battery metrics via lightweight Windows APIs.",
  },
  media: {
    label: "Now Playing Mini-Card",
    hint: "Album art, track info, and playback controls synced with Media HUD.",
  },
  scratchpad: {
    label: "Quick Scratchpad & Snippets",
    hint: "Auto-saved notepad plus 1-click pinned snippets copied straight to clipboard.",
  },
  focus: {
    label: "Focus Mini-Ring",
    hint: "Mirrors your Focus Pomodoro timer with Start, Pause, and Reset.",
  },
};

export function WidgetsStudio({
  s,
  change,
  sync,
  monitors,
}: {
  s: Settings;
  change: Patch;
  sync?: (snapshot: Partial<Settings>, ownedKeys?: (keyof Settings)[]) => void;
  monitors: Display[];
}) {
  const [packs, setPacks] = useState([...BUILTIN_SKINS]);
  const [liveState, setLiveState] = useState<WidgetsState | null>(null);
  const [editMode, setEditMode] = useState(false);
  const [snipLabel, setSnipLabel] = useState("");
  const [snipValue, setSnipValue] = useState("");
  const [editingId, setEditingId] = useState<string | null>(null);
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let mounted = true;
    const loadPacks = () => {
      void skinsApi.list().then((rows) => {
        if (mounted) setPacks(rows.filter((p) => p.id === "default" || p.surfaces.includes("widgets")));
      });
    };
    loadPacks();
    const unSkins = skinsApi.subscribe(loadPacks).catch(() => () => {});
    void widgetsApi.state().then((st) => {
      if (!mounted || !st) return;
      setLiveState(st);
      setEditMode(Boolean(st.edit_mode));
    });
    const unUpd = widgetsApi
      .subscribeUpdated((st) => {
        if (!mounted) return;
        setLiveState(st);
        setEditMode(Boolean(st.edit_mode));
      })
      .catch(() => () => {});
    return () => {
      mounted = false;
      void unSkins.then((f) => f());
      void unUpd.then((f) => f());
    };
  }, []);

  const items: WidgetPlacement[] =
    Array.isArray(s.widgets_items) && s.widgets_items.length > 0
      ? s.widgets_items
      : defaultWidgetItems;
  const snippets: PinnedSnippet[] = Array.isArray(s.pinned_snippets) ? s.pinned_snippets : [];
  const skinId = s.skin_slots?.widgets ?? "default";
  const activeSkin = packs.find((p) => p.id === skinId) ?? BUILTIN_SKINS[0];
  const opacityPct = Math.round((s.widgets_opacity ?? 0.92) * 100);
  const enabledCount = items.filter((w) => w.enabled).length;

  function toggleWidget(id: string, nextOn: boolean) {
    const updated = items.map((w) => (w.id === id ? { ...w, enabled: nextOn } : w));
    change({ widgets_items: updated });
  }

  async function onResetLayout() {
    setError(null);
    const fresh = defaultWidgetItems.map((it) => ({ ...it }));
    if (browserPreview) {
      change({ widgets_items: fresh });
      return;
    }
    try {
      const updated = await widgetsApi.updateLayout<Partial<Settings>>(fresh);
      if (updated && typeof updated === "object" && sync) {
        sync(updated, ["widgets_items"]);
      } else {
        change({ widgets_items: fresh });
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }

  async function onToggleEditMode() {
    const next = !editMode;
    setEditMode(next);
    if (!browserPreview) {
      try {
        await widgetsApi.setEditMode(next);
      } catch {
        /* ignore */
      }
    }
  }

  async function onChangeWidgetsSkin(nextSkinId: string) {
    const nextSlots = { ...(s.skin_slots ?? defaultSkinSlots), widgets: nextSkinId };
    if (browserPreview) {
      change({ skin_slots: nextSlots });
      return;
    }
    try {
      const updated = await skinsApi.applySlot("widgets", nextSkinId);
      if (sync) {
        sync({ skin_slots: updated }, ["skin_slots"]);
      } else {
        change({ skin_slots: updated });
      }
    } catch {
      change({ skin_slots: nextSlots });
    }
  }

  async function persistSnippets(nextList: PinnedSnippet[]): Promise<boolean> {
    setError(null);
    if (browserPreview) {
      change({ pinned_snippets: nextList });
      return true;
    }
    try {
      const updated = await widgetsApi.saveScratchpad<Partial<Settings>>(undefined, nextList);
      if (updated && typeof updated === "object" && sync) {
        sync(updated, ["pinned_snippets"]);
      } else {
        change({ pinned_snippets: nextList });
      }
      return true;
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      return false;
    }
  }

  const atSnippetLimit = !editingId && snippets.length >= 24;

  async function onSubmitSnippet(e: React.FormEvent) {
    e.preventDefault();
    const label = snipLabel.trim();
    const value = snipValue.trim();
    if (!label || !value) return;
    if (!editingId && snippets.length >= 24) {
      setError("Limit reached (24/24) — remove a snippet first");
      return;
    }

    let nextList: PinnedSnippet[];
    if (editingId) {
      nextList = snippets.map((x) => (x.id === editingId ? { ...x, label, value } : x));
    } else {
      const id = "snip-" + Date.now().toString(36);
      nextList = [...snippets, { id, label, value }];
    }
    const ok = await persistSnippets(nextList);
    if (ok) {
      setEditingId(null);
      setSnipLabel("");
      setSnipValue("");
    }
  }

  function onEditSnippet(snip: PinnedSnippet) {
    setEditingId(snip.id);
    setSnipLabel(snip.label);
    setSnipValue(snip.value);
  }

  function onDeleteSnippet(id: string) {
    if (editingId === id) {
      setEditingId(null);
      setSnipLabel("");
      setSnipValue("");
    }
    void persistSnippets(snippets.filter((x) => x.id !== id));
  }

  async function onCopySnippet(snip: PinnedSnippet) {
    try {
      await widgetsApi.copySnippet(snip.value);
      setCopiedId(snip.id);
      window.setTimeout(() => {
        setCopiedId((cur) => (cur === snip.id ? null : cur));
      }, 1400);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  }

  const previewStyle = {
    "--wg-prev-bg": activeSkin.widgets?.card_bg ?? activeSkin.tokens.surface_bg,
    "--wg-prev-border": activeSkin.widgets?.card_border ?? activeSkin.tokens.surface_border,
    "--wg-prev-accent": activeSkin.widgets?.accent ?? activeSkin.tokens.accent,
    "--wg-prev-glow": activeSkin.widgets?.glow ?? activeSkin.tokens.glow,
    "--wg-prev-opacity": String(s.widgets_opacity ?? 0.92),
  } as CSSProperties;

  return (
    <div className="widgets-studio" data-testid="widgets-studio">
      <section className="cv-section">
        <div className="cv-kicker">DESKTOP WIDGETS ENGINE / SINGLE CANVAS</div>
        <div className="wg-studio-head">
          <div>
            <h2>Living-Glass Desktop Widgets</h2>
            <p className="skins-sub">
              Single lightweight canvas · 0 MB RAM when off. Pinned behind normal apps with selective desktop click-through.
            </p>
          </div>
          <span
            className={"wg-status-pill " + (s.widgets_enabled ? "on" : "off")}
            data-testid="widgets-status-pill"
          >
            {s.widgets_enabled
              ? liveState?.occluded
                ? "Paused (Occluded)"
                : `Active (${enabledCount}/5)`
              : "Off · 0 MB"}
          </span>
        </div>

        <GlassToggle
          label="Enable Desktop Widgets"
          hint="Single lightweight canvas · 0 MB RAM when off"
          on={s.widgets_enabled}
          change={(v) => change({ widgets_enabled: v })}
        />

        {error && (
          <div className="skins-banner error" role="alert">
            <Icon name="alert" size={14} />
            <span>{error}</span>
          </div>
        )}
      </section>

      <section className="cv-section">
        <div className="cv-kicker">LAYOUT PREVIEW · {activeSkin.name.toUpperCase()}</div>
        <div
          className="wg-preview-canvas"
          style={previewStyle}
          data-testid="widgets-layout-preview"
          data-skin={activeSkin.id}
        >
          {items
            .filter((w) => w.enabled)
            .map((w) => {
              const leftPct = Math.max(0, Math.min(82, (w.x / 1280) * 100));
              const topPct = Math.max(0, Math.min(76, (w.y / 720) * 100));
              const widthPct = Math.max(14, Math.min(34, (w.w / 1280) * 100));
              const heightPct = Math.max(16, Math.min(38, (w.h / 720) * 100));
              return (
                <div
                  key={w.id}
                  className="wg-preview-card"
                  data-preview-widget={w.id}
                  style={{
                    left: `${leftPct}%`,
                    top: `${topPct}%`,
                    width: `${widthPct}%`,
                    height: `${heightPct}%`,
                  }}
                >
                  <span>{WIDGET_META[w.kind]?.label.split(" ")[0] ?? w.kind}</span>
                </div>
              );
            })}
          {enabledCount === 0 && (
            <div className="wg-preview-empty">Enable at least one widget below to show it on your desktop.</div>
          )}
        </div>
      </section>

      <section className="cv-section">
        <div className="cv-kicker">ACTIVE WIDGETS</div>
        <div className="wg-toggle-list">
          {items.map((w) => {
            const meta = WIDGET_META[w.kind] ?? { label: w.kind, hint: "" };
            return (
              <div key={w.id} data-widget-toggle={w.id}>
                <GlassToggle
                  label={meta.label}
                  hint={meta.hint}
                  on={w.enabled}
                  change={(v) => toggleWidget(w.id, v)}
                />
              </div>
            );
          })}
        </div>
      </section>

      <section className="cv-section">
        <div className="cv-kicker">POSITIONING &amp; APPEARANCE</div>
        <GlassToggle
          label="Lock Positions"
          hint="Prevent accidental dragging while keeping widget buttons and scratchpad interactive"
          on={s.widgets_locked}
          change={(v) => change({ widgets_locked: v })}
        />

        <div className="wp-slider-row">
          <div className="wp-slider-head">
            <label htmlFor="wg-opacity-slider">Card Opacity</label>
            <strong data-testid="widgets-opacity-value">{opacityPct}%</strong>
          </div>
          <input
            id="wg-opacity-slider"
            type="range"
            min={50}
            max={100}
            step={1}
            value={opacityPct}
            onChange={(e) =>
              change({ widgets_opacity: Number(e.target.value) / 100 }, true)
            }
          />
          <small>Adjust glass card translucency across all desktop widgets (50%–100%).</small>
        </div>

        <div className="wp-slider-row">
          <div className="wp-slider-head">
            <label htmlFor="wg-snap-grid-slider">Snap Grid</label>
            <strong data-testid="widgets-snap-grid-value">{s.widgets_snap_grid ?? 12} px</strong>
          </div>
          <input
            id="wg-snap-grid-slider"
            type="range"
            min={4}
            max={48}
            step={2}
            value={s.widgets_snap_grid ?? 12}
            onChange={(e) =>
              change({ widgets_snap_grid: Number(e.target.value) }, true)
            }
          />
          <small>Alignment step when dragging widgets on your desktop (4–48 px).</small>
        </div>

        <div className="wg-controls-row">
          <label className="skins-slot-select">
            <span>Widgets Skin</span>
            <select
              aria-label="Widgets skin pack"
              data-testid="widgets-skin-select"
              value={skinId}
              onChange={(e) => void onChangeWidgetsSkin(e.target.value)}
            >
              {packs.map((pack) => (
                <option key={pack.id} value={pack.id}>
                  {pack.name}
                </option>
              ))}
            </select>
          </label>

          {monitors.length > 1 && (
            <label className="skins-slot-select">
              <span>Target Monitor</span>
              <select
                aria-label="Widgets target monitor"
                value={s.widgets_monitor}
                onChange={(e) => change({ widgets_monitor: e.target.value })}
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
        </div>

        <div className="wg-action-row">
          <GlassButton
            disabled={!s.widgets_enabled}
            onClick={() => void onToggleEditMode()}
            data-testid="widgets-arrange-btn"
          >
            <Icon name="move" size={14} />
            {editMode ? "Done Arranging" : "Arrange Widgets"}
          </GlassButton>
          <GlassButton onClick={() => void onResetLayout()} data-testid="widgets-reset-layout">
            <Icon name="reset" size={14} />
            Reset Layout
          </GlassButton>
        </div>
      </section>

      <section className="cv-section">
        <div className="cv-kicker">PINNED SNIPPETS MANAGER ({snippets.length}/24)</div>
        <p className="skins-sub">
          Save frequent emails, student IDs, or addresses for 1-click copying from the Quick Scratchpad widget.
        </p>

        <form className="wg-snip-form" onSubmit={(e) => void onSubmitSnippet(e)} data-testid="widgets-snippet-form">
          <input
            type="text"
            placeholder="Label (e.g. Email, Student ID)"
            aria-label="New snippet label"
            maxLength={64}
            value={snipLabel}
            onChange={(e) => setSnipLabel(e.target.value)}
          />
          <input
            type="text"
            placeholder="Text to copy on click"
            aria-label="New snippet value"
            maxLength={1024}
            value={snipValue}
            onChange={(e) => setSnipValue(e.target.value)}
          />
          <GlassButton
            type="submit"
            disabled={atSnippetLimit}
            data-testid="widgets-snippet-submit"
          >
            {editingId ? "Update" : atSnippetLimit ? "Limit (24/24)" : "Add Snippet"}
          </GlassButton>
        </form>

        <div className="wg-snip-list" data-testid="widgets-snippet-list">
          {snippets.length === 0 ? (
            <small className="wg-snip-empty">No pinned snippets yet. Add one above to show it on your desktop Scratchpad.</small>
          ) : (
            snippets.map((snip) => (
              <div key={snip.id} className="wg-snip-item" data-snippet-row={snip.id}>
                <div className="wg-snip-meta">
                  <strong>{snip.label}</strong>
                  <span>{snip.value}</span>
                </div>
                <div className="wg-snip-actions">
                  <button
                    type="button"
                    className="skin-slot-btn"
                    onClick={() => void onCopySnippet(snip)}
                  >
                    {copiedId === snip.id ? "Copied ✓" : "Copy"}
                  </button>
                  <button
                    type="button"
                    className="skin-slot-btn"
                    onClick={() => onEditSnippet(snip)}
                  >
                    Edit
                  </button>
                  <button
                    type="button"
                    className="skin-delete-btn"
                    aria-label={`Delete snippet ${snip.label}`}
                    onClick={() => onDeleteSnippet(snip.id)}
                  >
                    Delete
                  </button>
                </div>
              </div>
            ))
          )}
        </div>
      </section>
    </div>
  );
}
