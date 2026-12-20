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
import { InlineMenu } from "./MenuSpecimen";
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
// The previous finish is kept only for this transition; never copy pets or start a second video.
function useGlassTransition<S extends HTMLElement>(key:string,ms:number) {
  const host=useRef<S>(null),last=useRef<{key:string;image:string;color:string}|null>(null);
  useLayoutEffect(()=>{
    const el=host.current;
    if(!el){last.current=null;return}
    const skin=getComputedStyle(el),tint=getComputedStyle(el,"::before").backgroundImage,
      base=skin.backgroundImage, image=[tint,base].filter(i=>i&&i!=="none").join(", ")||"none";
    const old=last.current;last.current={key,image,color:skin.backgroundColor};
    if(!old||old.key===key||!ms||(!old.color&&old.image==="none"))return;
    const ghost=document.createElement("i");ghost.className="s101-old-glass";
    ghost.setAttribute("aria-hidden","true");ghost.style.backgroundImage=old.image;
    ghost.style.backgroundColor=old.color;el.prepend(ghost);
    const a=ghost.animate([{opacity:1},{opacity:0}],{duration:ms,easing:"ease-in-out",fill:"both"});
    a.finished.then(()=>ghost.remove(),()=>ghost.remove());
    return()=>{a.cancel();ghost.remove()};
  },[key,ms]);return host;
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
  const preset=s.dock_match_bar_theme?s.bar_shell_preset:s.dock_shell_preset;
  const finish=useGlassTransition<HTMLSpanElement>([theme,accent,preset].join("|"),quiet?0:s.surface_crossfade_ms);
  return (
    <span data-quick-style={preset||undefined}
      data-shell-orb="" className={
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
        ref={finish} className={"orb-skin" + surfaceClass(theme)}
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
  ping, openEditor,
}: {
  s: Settings;
  change: Patch;
  ping: number; openEditor:()=>void;
}) {
  const { sz, el } = useBounds(),
    quiet = useQuiet(),
    [inside, hover] = useState(false),
    [open, setOpen] = useState(s.bar_open_on_launch),
    noHover=useRef(false),keyFocus=useRef(false),barElement=useRef<HTMLDivElement>(null),
    [hit, setHit] = useState<{ id: number; pass: boolean } | null>(null),
    [now, setNow] = useState(() => new Date());
  const finish=useGlassTransition<HTMLDivElement>([s.glass_theme,s.accent_color,s.bar_shell_preset,s.bar_enabled].join("|"),quiet?0:s.surface_crossfade_ms);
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
    if(s.bar_pin_open){setOpen(true);return;}
    if (inside && !open && !noHover.current && s.bar_open_trigger!=="click") {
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
    s.auto_collapse_delay_ms,s.bar_pin_open,s.bar_open_trigger,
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
    panelScale=Math.min(.72*k,(sz.w-20)/s.bar_expanded_width,(sz.h-9)/s.bar_expanded_height),
    w = folded?104*k:s.bar_expanded_width*panelScale,
    h = hidden && folded ? 2 : folded?27*k:s.bar_expanded_height*panelScale,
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
            ref={barElement} data-shell-bar-motion={s.animation_speed} data-bar-speed={s.bar_anim_speed} data-quick-style={s.bar_shell_preset||undefined}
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
                  open ? s.bar_corner_radius*panelScale+"px" : s.corner_roundness === "soft"
                    ? "7px"
                    : s.corner_roundness === "balanced"
                      ? "15px"
                      : "36px",
                "--pv-rim": s.rim_intensity_pct / 100,
              } as CSSProperties
            }
            role={open?"group":"button"}
            tabIndex={open?-1:0}
            aria-label="Interactive preview bar"
            onPointerEnter={() => hover(true)}
            onPointerLeave={() => {noHover.current=false;hover(false)}}
            onFocus={(e) => {
              if (e.currentTarget.matches(":focus-visible")) hover(true);
            }}
            onBlur={e=>{if(!e.currentTarget.contains(e.relatedTarget))hover(false)}}
            {...(!open?drag.handlers:{})}
            onClick={(e) => {
              if(open || (e.target as Element).closest(".s9-shared-menu"))return;
              if (drag.swallow.current) {
                drag.swallow.current = false;
                return;
              }
              setHit({ id: Date.now(), pass });
              if(!pass&&s.bar_open_trigger!=="hover"){keyFocus.current=false;setOpen(true)}
            }}
            onKeyDown={(e) => {
              if (!open&&(e.key === " " || e.key === "Enter")) {
                e.preventDefault();
                setHit({ id: Date.now(), pass });
                if(!locked){keyFocus.current=true;setOpen(true)}
              }
            }}
          >
            {hidden && folded && (
              <span className="s8-preview-band" aria-hidden="true" />
            )}
            <div ref={finish}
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
              {open&&<div className="s9-inline-bar" style={{width:s.bar_expanded_width,height:s.bar_expanded_height,transform:"scale("+panelScale+")"}}><InlineMenu kind="bar" s={s} clock={time} focus={keyFocus.current} settings={openEditor} close={()=>{if(s.bar_pin_open)return;noHover.current=true;setOpen(false);requestAnimationFrame(()=>barElement.current?.focus({preventScroll:true}));}}/></div>}
              {!open && s.resting_content === "clock" && (
                <strong>
                  {time}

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
  ["toggle-bar", ""],
  ["settings", "Open Settings"],
  ["hide", "Hide Dock"],
] as const;
export function DockPlayground({
  s,
  change,
  ping,
  focusSettings, openEditor,
}: {
  s: Settings;
  change: Patch;
  ping: number;
  focusSettings: () => void;openEditor:()=>void;
}) {
  const quiet = useQuiet(),
    { sz, el } = useBounds(),
    [menu, setMenu] = useState(false),[wheel,setWheel]=useState(false),[retainWheel,setRetainWheel]=useState(false),wantsFocus=useRef(false),hoverBlocked=useRef(false),wheelHost=useRef<HTMLDivElement>(null),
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
  useLayoutEffect(()=>{if(wheel)setRetainWheel(true)},[wheel]);
  const closeWheel=()=>{hoverBlocked.current=true;setWheel(false);requestAnimationFrame(()=>button.current?.focus({preventScroll:true}))};
  useEffect(()=>{if(!over||wheel||menu||d.dragging||hoverBlocked.current||s.wheel_trigger==="click")return;
    const t=window.setTimeout(()=>{wantsFocus.current=false;setWheel(true)},Math.max(80,s.hover_expand_delay_ms));return()=>clearTimeout(t);
  },[over,wheel,menu,d.dragging,s.wheel_trigger,s.hover_expand_delay_ms]);
  useEffect(()=>{if(!wheel)return;const outside=(e:globalThis.PointerEvent)=>{if(!wheelHost.current?.contains(e.target as Node)&&!button.current?.contains(e.target as Node)){hoverBlocked.current=true;setWheel(false)}};
    document.addEventListener("pointerdown",outside);return()=>document.removeEventListener("pointerdown",outside)},[wheel]);
  const wheelSize=Math.min(sz.w-12,sz.h-8,(window.StartupWheel?.radius?.(s)??136)*2+16);
  const wheelX=clamp(x+(size-wheelSize)/2,sz.w-wheelSize),wheelY=clamp(y+(size-wheelSize)/2,sz.h-wheelSize);
  const near = d.dragging && Math.min(x, sz.w - x - size, y, sz.h - y - size) < 30;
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
          ref={button} data-wheel-carrier={wheel||retainWheel?"":undefined}
          className={"demo-orb" + (d.dragging ? " dragging" : "")}
          style={{ left: x, top: y, width: size, height: size }}
          aria-label="Drag or click preview Dock orb"
          aria-haspopup="menu"
          aria-expanded={menu||wheel}
          onContextMenu={(e) => {
            e.preventDefault();
            setWheel(false);setMenu(true);
          }}
          onPointerEnter={() => hover(true)}
          onPointerLeave={() => {hoverBlocked.current=false;hover(false)}}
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
          onClick={(e) => {
            if (d.swallow.current) {
              d.swallow.current = false;
              return;
            }
            pulse((i) => i + 1);if(s.wheel_trigger!=="hover"||e.detail===0){wantsFocus.current=e.detail===0;setWheel(true);setMenu(false)}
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
        {(wheel||retainWheel)&&<div className="s9-inline-wheel" ref={wheelHost} style={{width:wheelSize,height:wheelSize,left:wheelX,top:wheelY}}>
          <InlineMenu s={s} kind="wheel" visible={wheel} onClosed={()=>setRetainWheel(false)} carrier={()=>button.current} edge={{x:x+size/2-wheelX-wheelSize/2,y:y+size/2-wheelY-wheelSize/2}} focus={wantsFocus.current} close={closeWheel} settings={openEditor} hide={()=>{change({dock_enabled:false});closeWheel()}}/></div>}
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
                  setMenu(false);
                  // Restore focus before the selected menu button is removed.
                  // Open Settings intentionally transfers it to that destination.
                  button.current?.focus({ preventScroll: true });
                  if (icon === "toggle-bar") change({ bar_enabled: !s.bar_enabled });
                  else if (icon === "hide") change({ dock_enabled: false });
                  else focusSettings();
                }}
              >
                <svg viewBox="0 0 24 24">
                  <use
                    href={
                      "./icons/shell-icons.svg#" +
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
          onClick={() => {setWheel(false);setMenu((v) => !v)}}
        >
          <Icon name="layers" size={12} /> Preview Menu
        </GlassButton>
      </div>
    </section>
  );
}
