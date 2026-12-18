import {
  useState,
  useRef,
  useEffect,
  useLayoutEffect,
  type CSSProperties,
  type PointerEvent,
} from "react";
import {
  colors,
  type Settings,
  type Patch,
  type Accent,
  type Theme,
} from "../types";
import { GlassButton, useQuiet } from "./Glass";
import { Icon } from "./Icon";
import { PetArt, SkinArt } from "./SurfaceArt";
import { VideoPreviewLayer } from "./VideoPreviewLayer";
type Point = { x: number; y: number };
const clamp = (v: number, hi = 1) => Math.max(0, Math.min(v, hi));
const finishes: Partial<Record<Theme, [string, string]>> = {
  obsidian: ["#222837", "#090b12"],
  oled: ["#141419", "#000000"],
  slate: ["#465163", "#1c2430"],
};
// Preserve the original three Step 7 materials; extended finishes share the live CSS skin.
const surfaceClass = (theme: Theme) => (finishes[theme] ? "" : " s8-surface");
function paint(theme: Theme, tint: Accent) {
  const h = colors[tint],
    rgb = [1, 3, 5].map((at) => parseInt(h.slice(at, at + 2), 16)).join(" ");
  return {
    "--shell-rgb": rgb,
    "--shell-top": finishes[theme]?.[0] ?? "var(--s8-edge, #242735)",
    "--shell-base": finishes[theme]?.[1] ?? "#0a0c12",
    "--p-accent": h,
  } as CSSProperties;
}
function useBounds() {
  const el = useRef<HTMLDivElement>(null),
    [sz, set] = useState({ w: 480, h: 130 });
  useLayoutEffect(() => {
    const n = el.current;
    if (!n) return;
    const f = () => set({ w: n.clientWidth, h: n.clientHeight });
    f();
    const ro = new ResizeObserver(f);
    ro.observe(n);
    return () => ro.disconnect();
  }, []);
  return { el, sz };
}
function useDrag(
  w: number,
  h: number,
  enabled: boolean,
  pos: Point,
  commit: (p: Point) => void,
  snap = false,
) {
  const [temp, set] = useState<Point | null>(null),
    session = useRef<null | {
      x: number;
      y: number;
      from: Point;
      last: Point;
      active: boolean;
    }>(null),
    swallow = useRef(false);
  const onPointerDown = (e: PointerEvent<HTMLElement>) => {
    if (!enabled || e.button !== 0) return;
    session.current = {
      x: e.clientX,
      y: e.clientY,
      from: pos,
      last: pos,
      active: false,
    };
    swallow.current = false;
    e.currentTarget.setPointerCapture(e.pointerId);
  };
  const onPointerMove = (e: PointerEvent<HTMLElement>) => {
    const d = session.current;
    if (!d) return;
    const dx = e.clientX - d.x,
      dy = e.clientY - d.y;
    if (!d.active && Math.hypot(dx, dy) < 3) return;
    d.active = true;
    d.last = {
      x: clamp(d.from.x + dx / Math.max(1, w)),
      y: clamp(d.from.y + dy / Math.max(1, h)),
    };
    set(d.last);
  };
  const end = (cancel = false) => {
    const d = session.current;
    session.current = null;
    if (d?.active && !cancel) {
      let { x, y } = d.last;
      if (snap) {
        const dist = [x * w, (1 - x) * w, y * h, (1 - y) * h],
          idx = dist.indexOf(Math.min(...dist));
        if (idx === 0) x = 0;
        if (idx === 1) x = 1;
        if (idx === 2) y = 0;
        if (idx === 3) y = 1;
      }
      commit({ x, y });
      swallow.current = true;
    }
    set(null);
  };
  return {
    pos: temp ?? pos,
    dragging: !!temp,
    swallow,
    handlers: {
      onPointerDown,
      onPointerMove,
      onPointerUp: () => end(),
      onPointerCancel: () => end(true),
      onLostPointerCapture: () => {
        if (session.current) end(true);
      },
    },
  };
}
function Orb({
  s,
  pos,
  ping,
  small = false,
  force = false,
  dragging = false,
}: {
  s: Settings;
  pos: CSSProperties;
  ping: number;
  small?: boolean;
  force?: boolean;
  dragging?: boolean;
}) {
  const quiet = useQuiet(),
    theme = s.dock_match_bar_theme ? s.glass_theme : s.dock_glass_theme,
    accent = s.dock_match_bar_theme ? s.accent_color : s.dock_accent_color;
  return (
    <span
      className={
        "orb-v2" +
        (small ? " small" : "") +
        (dragging ? " dragging" : "") +
        (force ? " hovering" : "")
      }
      data-pulse={!s.dock_idle_pulse || quiet ? "off" : "on"}
      style={
        {
          ...pos,
          ...paint(theme, accent),
          "--orb-hover": s.dock_hover_scale_pct / 100,
          "--orb-opacity": s.dock_idle_opacity_pct / 100,
        } as CSSProperties
      }
    >
      <span
        className={"orb-skin" + surfaceClass(theme)}
        data-lv-paint={theme === "live_video" ? "" : undefined}
        data-surface={theme}
        data-accent={accent}
        data-pulse={!s.dock_idle_pulse || quiet ? "off" : "on"}
      >
        {theme === "live_video" && <VideoPreviewLayer s={s} expanded={false} />}
        <i className="orb-aura" />
        <i className="orb-glint" />
        <SkinArt
          skin={s.dock_skin}
          petType={s.dock_pet_follows_bar ? s.pet_type : s.dock_pet_type}
          behavior={s.pet_behavior}
          accent={accent}
          quiet={quiet}
        />
      </span>
      {ping > 0 && <i key={ping} className="orb-ring" />}
    </span>
  );
}
function SceneChrome({ code }: { code: string }) {
  return (
    <>
      <div className="scene-wall" aria-hidden="true">
        <i />
        <i />
        <i />
      </div>
      <span className="scene-code">S / {code}</span>
      <span className="scene-desktop">DESKTOP SIMULATOR</span>
    </>
  );
}
export function PreviewStage({
  s,
  change,
  ping,
}: {
  s: Settings;
  change: Patch;
  ping: number;
}) {
  const { sz, el } = useBounds(),
    quiet = useQuiet(),
    [inside, hover] = useState(false),
    [open, setOpen] = useState(false),
    [hit, setHit] = useState<{ id: number; pass: boolean } | null>(null),
    [now, setNow] = useState(() => new Date());
  const island = s.bar_shape === "island",
    custom = island && s.bar_position === "custom",
    locked = s.collapsed_click_through === "passthrough_locked",
    hidden = s.hidden_until_hover || s.resting_content === "stealth",
    folded = !open;
  useEffect(() => {
    if (!s.bar_enabled || locked) {
      setOpen(false);
      return;
    }
    if (inside && !open) {
      const t = setTimeout(() => setOpen(true), s.hover_expand_delay_ms);
      return () => clearTimeout(t);
    }
    if (!inside && open) {
      const t = setTimeout(() => setOpen(false), s.auto_collapse_delay_ms);
      return () => clearTimeout(t);
    }
  }, [
    inside,
    open,
    s.bar_enabled,
    locked,
    s.hover_expand_delay_ms,
    s.auto_collapse_delay_ms,
  ]);
  useEffect(() => {
    if (hit) {
      const t = setTimeout(() => setHit(null), 1400);
      return () => clearTimeout(t);
    }
  }, [hit]);
  useEffect(() => {
    if (
      !s.bar_enabled ||
      (!open && s.resting_content !== "clock" && s.resting_content !== "date")
    )
      return;
    setNow(new Date());
    const t = setInterval(() => setNow(new Date()), 12000);
    return () => clearInterval(t);
  }, [open, s.resting_content, s.bar_enabled]);
  const k = (folded ? s.resting_scale_pct : s.open_scale_pct) / 100,
    w = (folded ? 104 : 174) * k,
    h = hidden && folded ? 2 : (folded ? 27 : 55) * k,
    travel = { x: Math.max(1, sz.w - w), y: Math.max(1, sz.h - h) };
  const edge =
    s.bar_position === "left"
      ? s.bar_edge_margin_px / travel.x
      : s.bar_position === "right"
        ? 1 - s.bar_edge_margin_px / travel.x
        : 0.5;
  const xy = {
    x: custom ? (s.island_custom_x ?? 0.5) : clamp(edge),
    y: island
      ? custom
        ? (s.island_custom_y ?? s.island_top_offset_px / travel.y)
        : s.island_top_offset_px / travel.y
      : 0,
  };
  const drag = useDrag(travel.x, travel.y, custom, xy, (p) =>
    change({ island_custom_x: p.x, island_custom_y: p.y }),
  );
  const time = now.toLocaleTimeString([], {
      hour: "2-digit",
      minute: "2-digit",
    }),
    pass = !open && s.collapsed_click_through !== "interactive";
  const hint = hit
    ? hit.pass
      ? "Click passed to app behind"
      : "Click captured by bar"
    : !s.bar_enabled
      ? "Bar is off · preview follows the desktop"
      : custom
        ? "Drag the Island to place it"
        : "Hover or click the bar to test";
  return (
    <section className="v-preview" aria-label="Interactive bar preview">
      <div className="desk-scene" ref={el} data-shape={s.bar_shape}>
        <SceneChrome code="01" />
        <div className="window-sim" aria-hidden="true">
          <div>
            <i />
            <i />
            <i />
            <span>◎ &nbsp; New tab</span>
          </div>
          <b>⌕ &nbsp; Search or enter address</b>
          {hit?.pass && <i key={hit.id} className="behind-ripple" />}
        </div>
        {s.bar_enabled && (
          <div
            className={
              "bar-v2 " +
              s.bar_shape +
              (open ? " open" : "") +
              (hidden && folded ? " stealth" : "") +
              (custom ? " draggable" : "")
            }
            data-drag={drag.dragging}
            data-surface={s.glass_theme}
            data-accent={s.accent_color}
            data-band-hover={inside && !locked && folded && hidden}
            style={
              {
                ...paint(s.glass_theme, s.accent_color),
                width: w,
                height: h,
                left: drag.pos.x * travel.x,
                top: hidden && folded ? 0 : drag.pos.y * travel.y,
                "--pv-r":
                  s.corner_roundness === "soft"
                    ? "7px"
                    : s.corner_roundness === "balanced"
                      ? "15px"
                      : "36px",
                "--pv-rim": s.rim_intensity_pct / 100,
                "--pv-time":
                  s.animation_speed === "quick"
                    ? ".27s"
                    : s.animation_speed === "relaxed"
                      ? ".78s"
                      : ".56s",
              } as CSSProperties
            }
            role="button"
            tabIndex={0}
            aria-label="Interactive preview bar"
            onPointerEnter={() => hover(true)}
            onPointerLeave={() => hover(false)}
            onFocus={(e) => {
              if (e.currentTarget.matches(":focus-visible")) hover(true);
            }}
            onBlur={() => hover(false)}
            {...drag.handlers}
            onClick={() => {
              if (drag.swallow.current) {
                drag.swallow.current = false;
                return;
              }
              setHit({ id: Date.now(), pass });
            }}
            onKeyDown={(e) => {
              if (e.key === " " || e.key === "Enter") {
                e.preventDefault();
                setHit({ id: Date.now(), pass });
              }
            }}
          >
            {hidden && folded && (
              <span className="s8-preview-band" aria-hidden="true" />
            )}
            <div
              className={
                "bar-v2-inner" +
                (hidden && folded ? "" : surfaceClass(s.glass_theme))
              }
              data-surface={s.glass_theme}
              data-lv-paint={s.glass_theme === "live_video" ? "" : undefined}
            >
              {s.glass_theme === "live_video" && <VideoPreviewLayer s={s} expanded={open} />}
              {!open && !hidden && s.resting_content === "pet" && (
                <PetArt
                  type={s.pet_type}
                  behavior={s.pet_behavior}
                  quiet={quiet}
                  travel
                  className="preview-pet"
                />
              )}
              {!open && s.resting_content === "date" && (
                <strong className="s8-date">
                  {now.toLocaleDateString(undefined, {
                    month: "short",
                    day: "numeric",
                  })}
                </strong>
              )}
              {(open || s.resting_content === "clock") && (
                <strong>
                  {time}
                  {open && <small>START UP / LIVE</small>}
                </strong>
              )}
              {!open && s.resting_content === "dot" && (
                <i className="content-dot" />
              )}
              {inside && !open && !locked && s.hover_expand_delay_ms > 0 && (
                <i
                  className="pv-dwell"
                  key={s.hover_expand_delay_ms}
                  style={{ animationDuration: s.hover_expand_delay_ms + "ms" }}
                />
              )}
              {hit && !hit.pass && <i className="capture-ring" key={hit.id} />}
            </div>
          </div>
        )}
        {s.dock_enabled && (
          <Orb
            s={s}
            pos={{
              left: clamp(s.dock_x ?? 0.92) * (sz.w - 30),
              top: clamp(s.dock_y ?? 0.66) * (sz.h - 30),
              width: 28,
              height: 28,
            }}
            ping={ping}
            small
          />
        )}
        <div className="preview-badge">
          <i />
          {s.bar_enabled ? (island ? "ISLAND" : "NOTCH") : "BAR OFF"}
        </div>
      </div>
      <div className="scene-foot">
        <span>
          <Icon name="monitor" size={12} /> Live preview
        </span>
        <small role="status">{hint}</small>
      </div>
    </section>
  );
}
const choices = [
  ["notch", "Switch to Notch"],
  ["island", "Switch to Island"],
  ["toggle-bar", ""],
  ["settings", "Open Settings"],
  ["hide", "Hide Dock"],
] as const;
export function DockPlayground({
  s,
  change,
  ping,
  focusSettings,
}: {
  s: Settings;
  change: Patch;
  ping: number;
  focusSettings: () => void;
}) {
  const quiet = useQuiet(),
    { sz, el } = useBounds(),
    [menu, setMenu] = useState(false),
    [pressed, pulse] = useState(0),
    [over, hover] = useState(false),
    button = useRef<HTMLButtonElement>(null),
    menuRef = useRef<HTMLElement>(null);
  const size = s.dock_orb_size_px,
    travelX = Math.max(1, sz.w - size - 12),
    travelY = Math.max(1, sz.h - size - 12),
    pos = { x: s.dock_x ?? 0.72, y: s.dock_y ?? 0.49 };
  const d = useDrag(
    travelX,
    travelY,
    true,
    pos,
    (p) => change({ dock_x: p.x, dock_y: p.y }),
    s.dock_snap_edges,
  );
  const x = 6 + d.pos.x * travelX,
    y = 6 + d.pos.y * travelY;
  useEffect(() => {
    if (!menu) return;
    menuRef.current?.querySelector("button")?.focus({ preventScroll: true });
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setMenu(false);
        button.current?.focus();
      }
    };
    const outside = (e: globalThis.PointerEvent) => {
      if (
        !menuRef.current?.contains(e.target as Node) &&
        !(e.target as Element)?.closest(".menu-switch,.demo-orb")
      )
        setMenu(false);
    };
    document.addEventListener("keydown", key);
    document.addEventListener("pointerdown", outside);
    return () => {
      document.removeEventListener("keydown", key);
      document.removeEventListener("pointerdown", outside);
    };
  }, [menu]);
  const current = s.bar_enabled ? s.bar_shape : null,
    near = d.dragging && Math.min(x, sz.w - x - size, y, sz.h - y - size) < 30;
  return (
    <section
      className={"v-preview dock-play" + (menu ? " menu-open" : "")}
      aria-label="Dock Playground"
    >
      <div
        ref={el}
        className={
          "desk-scene playground" +
          (near && s.dock_snap_edges ? " magnetic" : "")
        }
      >
        <SceneChrome code="02" />
        <div className="guide-grid" aria-hidden="true">
          <i />
          <i />
          <i />
          <i />
        </div>
        <div className="play-tag">
          <span>FIELD / 02</span>
          <b>Dock Playground</b>
        </div>
        <button
          type="button"
          ref={button}
          className={"demo-orb" + (d.dragging ? " dragging" : "")}
          style={{ left: x, top: y, width: size, height: size }}
          aria-label="Drag or click preview Dock orb"
          aria-haspopup="menu"
          aria-expanded={menu}
          onContextMenu={(e) => {
            e.preventDefault();
            setMenu(true);
          }}
          onPointerEnter={() => hover(true)}
          onPointerLeave={() => hover(false)}
          {...d.handlers}
          onPointerMove={(e) => {
            d.handlers.onPointerMove(e);
            if (!quiet) {
              const b = e.currentTarget.getBoundingClientRect();
              e.currentTarget.style.setProperty(
                "--orb-hot-x",
                ((e.clientX - b.x) / b.width) * 100 + "%",
              );
              e.currentTarget.style.setProperty(
                "--orb-hot-y",
                ((e.clientY - b.y) / b.height) * 100 + "%",
              );
            }
          }}
          onClick={() => {
            if (d.swallow.current) {
              d.swallow.current = false;
              return;
            }
            pulse((i) => i + 1);
          }}
          onKeyDown={(e) => {
            if (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10")) {
              e.preventDefault();
              setMenu(true);
            }
          }}
        >
          <Orb
            s={s}
            pos={{ inset: 0 }}
            ping={ping + pressed}
            force={over}
            dragging={d.dragging}
          />
        </button>
        {menu && (
          <section
            onBlur={(e) => {
              if (
                e.relatedTarget &&
                !e.currentTarget.contains(e.relatedTarget as Node)
              )
                setMenu(false);
            }}
            tabIndex={-1}
            ref={menuRef}
            role="menu"
            aria-label="Preview Dock menu"
            className="shell-pop demo-pop"
            onKeyDown={(e) => {
              const nodes = Array.from(
                  e.currentTarget.querySelectorAll<HTMLButtonElement>("button"),
                ),
                i = nodes.indexOf(document.activeElement as HTMLButtonElement);
              const to =
                e.key === "Home"
                  ? 0
                  : e.key === "End"
                    ? nodes.length - 1
                    : e.key === "ArrowDown"
                      ? (i + 1) % nodes.length
                      : e.key === "ArrowUp"
                        ? (i + nodes.length - 1) % nodes.length
                        : -1;
              if (to >= 0) {
                e.preventDefault();
                nodes[to]?.focus();
              }
            }}
            style={{
              ...paint(
                s.dock_match_bar_theme ? s.glass_theme : s.dock_glass_theme,
                s.dock_match_bar_theme ? s.accent_color : s.dock_accent_color,
              ),
              left: clamp(x > sz.w / 2 ? x - 199 : x + size + 4, sz.w - 205),
              top: 4,
            }}
          >
            <header>
              <i /> SURFACE <small>DOCK</small>
            </header>
            {choices.map(([icon, label]) => (
              <GlassButton
                role="menuitem"
                key={icon}
                onClick={() => {
                  if (icon === "notch" || icon === "island")
                    change({
                      bar_enabled: true,
                      bar_shape: icon,
                      ...(icon === "notch" && s.bar_position === "custom"
                        ? { bar_position: "center" as const }
                        : {}),
                    });
                  else if (icon === "toggle-bar")
                    change({ bar_enabled: !s.bar_enabled });
                  else if (icon === "hide") change({ dock_enabled: false });
                  else focusSettings();
                  setMenu(false);
                }}
              >
                <svg viewBox="0 0 24 24">
                  <use
                    href={
                      "./shell-icons.svg#" +
                      (icon === "toggle-bar"
                        ? s.bar_enabled
                          ? "hide"
                          : "show"
                        : icon)
                    }
                  />
                </svg>
                <span>
                  {icon === "toggle-bar"
                    ? (s.bar_enabled ? "Hide " : "Show ") +
                      (s.bar_shape === "notch" ? "Notch" : "Island")
                    : label}
                </span>
                {current === icon && <i className="shell-current" />}
              </GlassButton>
            ))}
          </section>
        )}
      </div>
      <div className="scene-foot">
        <span>
          <i className="record-dot" />
          {s.dock_enabled ? "Live Dock" : "Design preview · Dock off"}
        </span>
        <GlassButton
          className="menu-switch"
          aria-pressed={menu}
          onClick={() => setMenu((v) => !v)}
        >
          <Icon name="layers" size={12} /> Preview Menu
        </GlassButton>
      </div>
    </section>
  );
}
