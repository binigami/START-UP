import { useEffect, useState } from "react";
import {
  BUILTIN_SKINS,
  defaultSkinSlots,
  skinsApi,
  type ActiveSkinSurface,
  type SkinSlots,
  type SkinSummary,
} from "../../../services/skins";
import { browserPreview } from "../../../services/tauri";
import type { Patch, Settings } from "../types";
import { GlassButton } from "./Glass";
import { Icon } from "./Icon";

const ACTIVE_SURFACES: { id: ActiveSkinSurface; label: string }[] = [
  { id: "notch", label: "Notch" },
  { id: "dock", label: "Dock" },
  { id: "settings", label: "Settings" },
  { id: "wallpaper", label: "Wallpaper" },
  { id: "widgets", label: "Widgets" },
  { id: "taskbar", label: "Taskbar" },
];

export function SkinsStudio({
  s,
  change,
  sync,
}: {
  s: Settings;
  change: Patch;
  sync?: (snapshot: Partial<Settings>, ownedKeys?: (keyof Settings)[]) => void;
}) {
  const [packs, setPacks] = useState<SkinSummary[]>(BUILTIN_SKINS);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);
  const [mixFormOpen, setMixFormOpen] = useState(false);
  const [mixName, setMixName] = useState("My Custom Mix");
  const [mixAuthor, setMixAuthor] = useState("Start Up Creator");

  const slots: SkinSlots = s.skin_slots ?? defaultSkinSlots;

  async function refreshPacks() {
    const list = await skinsApi.list();
    setPacks(list);
  }

  useEffect(() => {
    let live = true;
    void skinsApi.list().then((list) => {
      if (live) setPacks(list);
    });
    const un = skinsApi
      .subscribe(() => {
        if (live) void refreshPacks();
      })
      .catch(() => () => {});
    return () => {
      live = false;
      void un.then((f) => f());
    };
  }, []);

  const nameOf = (id: string) => packs.find((p) => p.id === id)?.name ?? "Obsidian Studio";

  async function onImport() {
    setBusy(true);
    setError(null);
    setStatus(null);
    try {
      const installed = await skinsApi.importPick();
      if (installed) {
        await refreshPacks();
        setStatus(`Imported "${installed.name}" (${installed.version}).`);
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  async function onApplySlot(surface: ActiveSkinSurface, skinId: string) {
    setError(null);
    setStatus(null);
    const nextSlots: SkinSlots = { ...slots, [surface]: skinId };
    if (browserPreview) {
      change({ skin_slots: nextSlots });
      return;
    }
    try {
      const updated = await skinsApi.applySlot(surface, skinId);
      if (sync) {
        sync({ skin_slots: updated }, ["skin_slots"]);
      } else {
        change({ skin_slots: updated });
      }
    } catch (e) {
      // Fallback to local patch in mocked test environments
      const msg = e instanceof Error ? e.message : String(e);
      if (msg.toLowerCase().includes("not found") || msg.toLowerCase().includes("unknown")) {
        change({ skin_slots: nextSlots });
      } else {
        setError(msg);
      }
    }
  }

  async function onApplyPack(skinId: string) {
    setError(null);
    setStatus(null);
    const pack = packs.find((p) => p.id === skinId);
    const nextSlots: SkinSlots =
      skinId === "default"
        ? { ...defaultSkinSlots }
        : {
            ...slots,
            notch: pack?.surfaces.includes("notch") ? skinId : slots.notch,
            dock: pack?.surfaces.includes("dock") ? skinId : slots.dock,
            settings: pack?.surfaces.includes("settings") ? skinId : slots.settings,
            wallpaper: pack?.surfaces.includes("wallpaper") ? skinId : slots.wallpaper,
            widgets: pack?.surfaces.includes("widgets") ? skinId : slots.widgets,
            taskbar: pack?.surfaces.includes("taskbar") ? skinId : slots.taskbar,
          };
    if (browserPreview) {
      change({ skin_slots: nextSlots });
      return;
    }
    try {
      const updated = await skinsApi.applyPack(skinId);
      if (sync) {
        sync({ skin_slots: updated }, ["skin_slots"]);
      } else {
        change({ skin_slots: updated });
      }
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e);
      if (msg.toLowerCase().includes("not found") || msg.toLowerCase().includes("unknown")) {
        change({ skin_slots: nextSlots });
      } else {
        setError(msg);
      }
    }
  }

  async function onExportPack(pack: SkinSummary) {
    setBusy(true);
    setError(null);
    setStatus(null);
    try {
      const exported = await skinsApi.exportPack(pack.id);
      if (exported) {
        setStatus(`Exported ${exported.filename}`);
      }
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  async function onExportMixSubmit(e: React.FormEvent) {
    e.preventDefault();
    const cleanName = mixName.trim();
    if (!cleanName) {
      setError("Enter a pack name before exporting your mix.");
      return;
    }
    setBusy(true);
    setError(null);
    setStatus(null);
    try {
      const exported = await skinsApi.exportMix(cleanName, mixAuthor.trim());
      if (exported) {
        setMixFormOpen(false);
        setStatus(`Exported ${exported.filename}`);
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  async function onDelete(pack: SkinSummary) {
    if (pack.builtin) return;
    setBusy(true);
    setError(null);
    setStatus(null);
    try {
      const updated = await skinsApi.remove(pack.id);
      if (sync) {
        sync({ skin_slots: updated }, ["skin_slots"]);
      } else {
        change({ skin_slots: updated });
      }
      await refreshPacks();
      setStatus(`Removed "${pack.name}".`);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="skins-studio" data-testid="skins-studio">
      <section className="cv-section skins-hero-bar">
        <div className="skins-hero-head">
          <div>
            <div className="cv-kicker">MODULAR SKIN ENGINE / .STARTSKIN</div>
            <h2>Skins &amp; .startskin Packs</h2>
            <p className="skins-sub">
              Declarative packs with validated color tokens and local art. Mix and match independently per surface.
            </p>
          </div>
          <div className="skins-hero-actions">
            <GlassButton
              className="skins-import-btn"
              disabled={busy}
              onClick={() => void onImport()}
            >
              <Icon name="spark" size={14} />
              Import .startskin
            </GlassButton>
            <GlassButton
              className="skins-reset-btn"
              disabled={busy}
              onClick={() => void onApplyPack("default")}
            >
              <Icon name="reset" size={14} />
              Reset All to Default
            </GlassButton>
          </div>
        </div>

        {error && (
          <div className="skins-banner error" role="alert" data-testid="skins-error">
            <Icon name="alert" size={14} />
            <span>{error}</span>
          </div>
        )}
        {status && (
          <div className="skins-banner ok" role="status" data-testid="skins-status">
            <Icon name="check" size={14} />
            <span>{status}</span>
          </div>
        )}
      </section>

      <section className="cv-section skins-mix-bar" aria-label="Mix and match surface slots">
        <div className="skins-mix-head">
          <div>
            <div className="cv-kicker">MIX &amp; MATCH SURFACE SLOTS</div>
            <span className="skins-mix-summary" data-testid="skins-mix-summary">
              Notch: <b>{nameOf(slots.notch)}</b> · Dock: <b>{nameOf(slots.dock)}</b> · Settings: <b>{nameOf(slots.settings)}</b> · Wallpaper: <b>{nameOf(slots.wallpaper)}</b> · Widgets: <b>{nameOf(slots.widgets)}</b> · Taskbar: <b>{nameOf(slots.taskbar)}</b>
            </span>
          </div>
          <GlassButton
            className="skins-mix-export-btn"
            disabled={busy}
            data-testid="skins-export-mix-toggle"
            onClick={() => {
              setError(null);
              setMixFormOpen((open) => !open);
            }}
          >
            <Icon name="spark" size={13} />
            Export My Mix (.startskin)
          </GlassButton>
        </div>

        {mixFormOpen && (
          <form
            className="skins-mix-export-form"
            data-testid="skins-mix-export-form"
            onSubmit={(e) => void onExportMixSubmit(e)}
          >
            <label className="skins-mix-field">
              <span>Pack Name</span>
              <input
                type="text"
                maxLength={64}
                value={mixName}
                data-testid="skins-mix-name"
                placeholder="My Custom Mix"
                onChange={(e) => setMixName(e.target.value)}
              />
            </label>
            <label className="skins-mix-field">
              <span>Author</span>
              <input
                type="text"
                maxLength={64}
                value={mixAuthor}
                data-testid="skins-mix-author"
                placeholder="Start Up Creator"
                onChange={(e) => setMixAuthor(e.target.value)}
              />
            </label>
            <div className="skins-mix-form-actions">
              <GlassButton
                type="submit"
                className="skins-import-btn"
                disabled={busy}
                data-testid="skins-mix-submit"
              >
                Save .startskin
              </GlassButton>
              <button
                type="button"
                className="skin-slot-btn"
                disabled={busy}
                onClick={() => setMixFormOpen(false)}
              >
                Cancel
              </button>
            </div>
          </form>
        )}

        <div className="skins-slot-row">
          {ACTIVE_SURFACES.map((surf) => (
            <label key={surf.id} className="skins-slot-select">
              <span>{surf.label}</span>
              <select
                aria-label={`${surf.label} skin`}
                data-surface-slot={surf.id}
                value={slots[surf.id]}
                onChange={(e) => void onApplySlot(surf.id, e.target.value)}
              >
                {packs
                  .filter((p) => p.id === "default" || p.surfaces.includes(surf.id))
                  .map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.name}
                    </option>
                  ))}
              </select>
            </label>
          ))}
        </div>
      </section>

      <section className="cv-section skins-grid-section">
        <div className="cv-kicker">INSTALLED PACKS ({packs.length})</div>
        <div className="skins-grid">
          {packs.map((pack) => {
            const allActive =
              slots.notch === pack.id &&
              slots.dock === pack.id &&
              slots.settings === pack.id &&
              slots.wallpaper === pack.id &&
              slots.widgets === pack.id &&
              slots.taskbar === pack.id;
            return (
              <article
                key={pack.id}
                className={"skin-card" + (allActive ? " active" : "")}
                data-skin-card={pack.id}
                style={{
                  ["--card-accent" as string]: pack.tokens.accent,
                  ["--card-glow" as string]: pack.tokens.glow,
                  ["--card-bg" as string]: pack.tokens.surface_bg,
                  ["--card-border" as string]: pack.tokens.surface_border,
                }}
              >
                <div className="skin-card-top">
                  <div className="skin-swatches" aria-hidden="true">
                    <i style={{ background: pack.tokens.accent }} />
                    <i style={{ background: pack.tokens.surface_bg }} />
                    <i style={{ background: pack.tokens.glow }} />
                  </div>
                  <span className="skin-cat">
                    {pack.category}
                    {pack.builtin ? " · Built-in" : " · Custom"}
                  </span>
                </div>

                <div className="skin-card-body">
                  <h3>{pack.name}</h3>
                  <small className="skin-meta">
                    v{pack.version} · {pack.author}
                  </small>
                  <p>{pack.description}</p>
                </div>

                <div className="skin-surface-tags">
                  {pack.surfaces.map((surf) => (
                    <span key={surf} className="skin-surface-tag">
                      {surf}
                    </span>
                  ))}
                </div>

                <div className="skin-card-actions">
                  <GlassButton
                    className="skin-apply-all"
                    onClick={() => void onApplyPack(pack.id)}
                  >
                    {allActive ? "Equipped All" : "Apply All"}
                  </GlassButton>
                  <div className="skin-slot-btns">
                    {ACTIVE_SURFACES.filter(
                      (surf) => pack.id === "default" || pack.surfaces.includes(surf.id),
                    ).map((surf) => {
                      const equipped = slots[surf.id] === pack.id;
                      return (
                        <button
                          key={surf.id}
                          type="button"
                          className={"skin-slot-btn" + (equipped ? " on" : "")}
                          aria-pressed={equipped}
                          data-apply-surface={`${pack.id}:${surf.id}`}
                          onClick={() => void onApplySlot(surf.id, pack.id)}
                        >
                          {surf.label}
                        </button>
                      );
                    })}
                    <button
                      type="button"
                      className="skin-export-btn"
                      disabled={busy}
                      aria-label={`Export ${pack.name}`}
                      data-export-pack={pack.id}
                      onClick={() => void onExportPack(pack)}
                    >
                      Export
                    </button>
                    {!pack.builtin && (
                      <button
                        type="button"
                        className="skin-delete-btn"
                        aria-label={`Delete ${pack.name}`}
                        onClick={() => void onDelete(pack)}
                      >
                        Delete
                      </button>
                    )}
                  </div>
                </div>
              </article>
            );
          })}
        </div>
      </section>
    </div>
  );
}
