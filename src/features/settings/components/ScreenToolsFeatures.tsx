import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import type { Patch, Settings } from "../types";
import { screenToolsApi, type ScreenToolMode } from "../../../services/screenTools";
import { browserPreview } from "../../../services/tauri";
import { GlassButton, GlassToggle } from "./Glass";
import { Icon } from "./Icon";

export function ScreenToolsFeatures({
  s,
  change,
  sync,
  back,
}: {
  s: Settings;
  change: Patch;
  sync: (snapshot: Partial<Settings>, ownedKeys?: (keyof Settings)[]) => void;
  back: () => void;
}) {
  const [notice, setNotice] = useState("");
  const [status, setStatus] = useState("");
  useEffect(() => {
    let active = true;
    const update = () => void screenToolsApi.hotkeys().then(value => {
      if (active) setStatus(value);
    }).catch(() => { if (active) setStatus("Shortcut status unavailable"); });
    update();
    const off = browserPreview ? null : listen("screen-hotkeys:changed", update);
    return () => { active = false; void off?.then(remove => remove()); };
  }, []);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!notice) return;
    const t = setTimeout(() => setNotice(""), 3200);
    return () => clearTimeout(t);
  }, [notice]);

  const launch = async (mode: ScreenToolMode, label: string) => {
    if (busy) return;
    setBusy(true);
    setNotice("");
    try {
      await screenToolsApi.open(mode);
      setNotice(browserPreview ? `${label} preview triggered` : `${label} opened`);
    } catch (e) {
      setNotice(`Could not launch ${label}: ${String(e)}`);
    } finally {
      setBusy(false);
    }
  };

  const copySwatch = async (hex: string) => {
    setNotice("");
    try {
      if (browserPreview) {
        await navigator.clipboard?.writeText(hex).catch(() => {});
        setNotice(`Copied ${hex}`);
        return;
      }
      const updated = await screenToolsApi.commitColor(hex, hex);
      if (Array.isArray(updated)) {
        sync({ recent_color_swatches: updated }, ["recent_color_swatches"]);
      }
      setNotice(`Copied ${hex}`);
    } catch (e) {
      setNotice(`Could not copy swatch: ${String(e)}`);
    }
  };

  const swatches = Array.isArray(s.recent_color_swatches)
    ? s.recent_color_swatches
    : [];

  return (
    <div className="cv-detail" data-screen-tools-panel="true">
      <nav aria-label="Feature breadcrumb">
        <GlassButton onClick={back}>Features</GlassButton>
        <Icon name="chevron" size={12} />
        <span aria-current="page">Screen Tools</span>
      </nav>

      <section className="cv-section">
        <div className="cv-kicker">
          <span>01 / QUICK LAUNCH</span>
          <span>ZERO IDLE OVERHEAD</span>
        </div>
        <div className="cv-section-heading">
          <h3>Desktop Power Tools</h3>
          <p>
            Frozen 1:1 monitor capture created lazily on demand and destroyed
            immediately on copy, save, or Escape.
          </p>
        </div>
        <div className="cv-actions">
          <GlassButton
            data-launch-tool="eyedropper"
            disabled={busy}
            onClick={() => void launch("eyedropper", "Eyedropper")}
          >
            Eyedropper (9×9 Loupe)
          </GlassButton>
          <GlassButton
            data-launch-tool="ruler"
            disabled={busy}
            onClick={() => void launch("ruler", "Pixel Ruler")}
          >
            Pixel Ruler
          </GlassButton>
          <GlassButton
            data-launch-tool="snip"
            disabled={busy}
            onClick={() => void launch("snip", "Markup Snip")}
          >
            Markup Snip
          </GlassButton>
          <GlassButton data-launch-tool="ocr" disabled={busy} onClick={() => void launch("ocr","OCR")}>OCR</GlassButton>
          <GlassButton data-launch-tool="pin" disabled={busy} onClick={() => void launch("pin","Pin Snip")}>Pin Snip</GlassButton>
        </div>
      </section>

      <section className="cv-section">
        <div className="cv-kicker">
          <span>02 / RECENT SWATCHES</span>
          <span>{swatches.length} OF 12</span>
        </div>
        <div className="cv-section-heading">
          <h3>Picked color history</h3>
          <p>Click any recent swatch to copy its #HEX value back to your clipboard.</p>
        </div>
        {swatches.length === 0 ? (
          <p className="cv-empty">
            No picked colors yet. Use the Screen Eyedropper to sample any pixel on screen.
          </p>
        ) : (
          <div className="st-swatch-grid" role="list" aria-label="Recent color swatches">
            {swatches.map((hex) => (
              <button
                key={hex}
                type="button"
                role="listitem"
                className="st-swatch-chip"
                data-swatch={hex}
                title={`Copy ${hex}`}
                onClick={() => void copySwatch(hex)}
              >
                <span
                  className="st-swatch-dot"
                  style={{ backgroundColor: hex }}
                  aria-hidden="true"
                />
                <code>{hex}</code>
              </button>
            ))}
          </div>
        )}
      </section>

      <section className="cv-section">
        <div className="cv-kicker">
          <span>03 / GLOBAL HOTKEYS</span>
          <span>OPT-IN</span>
        </div>
        <GlassToggle
          label="Enable global Screen Tools hotkeys"
          hint="Register Ctrl+Shift+C (Eyedropper), Ctrl+Shift+S (Markup Snip), and Ctrl+Shift+R (Pixel Ruler). Unregistered completely when off."
          on={s.screen_tools_hotkeys_enabled}
          change={(v) => change({ screen_tools_hotkeys_enabled: v })}
        />
      </section>

      <section className="cv-section">
        <GlassToggle label="Alt+O · Copy screen text" hint="Uses installed Windows OCR languages offline." on={s.screen_ocr_hotkey_enabled} change={v=>change({screen_ocr_hotkey_enabled:v})}/>
        <GlassToggle label="Alt+P · Pin Snip" hint="Keep up to four references above other windows." on={s.screen_pin_hotkey_enabled} change={v=>change({screen_pin_hotkey_enabled:v})}/>
        <small role="status">{status}</small>
        <GlassToggle label="Join wrapped OCR lines" hint="Keep blank lines between paragraphs." on={s.screen_ocr_fix_line_breaks} change={v=>change({screen_ocr_fix_line_breaks:v})}/>
        <label>New pin opacity {s.screen_pin_opacity_pct}% <input type="range" min="35" max="100" value={s.screen_pin_opacity_pct} onChange={e=>change({screen_pin_opacity_pct:+e.target.value})}/></label>
      </section>
      {notice && (
        <div role="status" className="cv-notice">
          <Icon name="check" size={14} />
          <span>{notice}</span>
        </div>
      )}
    </div>
  );
}
