import {call,sub as subscribeNative,type Engine,type Tier} from "../../services/studio101";
import {ShellStyle,LiveHUDControls,PerformanceControls,Footprint} from "./components/StudioPerformance";
import { useState, useEffect, useRef, type CSSProperties } from "react";
import { AnimatePresence, MotionConfig, motion, useIsPresent, type HTMLMotionProps } from "motion/react";
import { useSettings } from "./hooks/useSettings";
import { Sidebar, type StudioTab } from "./components/Sidebar";
import { PreviewStage, DockPlayground } from "./components/PreviewStage";
import { DockControls, PointerControls, MotionControls } from "./components/PointerControls";
import { Accordion } from "./components/Accordion";
import { MenuSpecimen } from "./components/MenuSpecimen";
import { BarMenuControls, WheelControls } from "./components/MenuControls";
import { ShelfFeatures } from "./components/ShelfFeatures";
import { ClipboardFeatures } from "./components/ClipboardFeatures";
import { FocusFeatures } from "./components/FocusFeatures";
import { PhoneFeatures } from "./components/PhoneFeatures";
import { PowerToolsFeatures } from "./components/PowerToolsFeatures";
import { ScreenToolsFeatures } from "./components/ScreenToolsFeatures";
import { MediaFeatures } from "./components/MediaFeatures";
import { CompressionFeatures } from "./components/CompressionFeatures";
import { FeaturesIndex, ConversionFeatures } from "./components/ConversionFeatures";
import { Details, ResetDefaults } from "./components/Details";
import { SkinsStudio } from "./components/SkinsStudio";
import { WallpaperStudio } from "./components/WallpaperStudio";
import { WidgetsStudio } from "./components/WidgetsStudio";
import { TaskbarStudio } from "./components/TaskbarStudio";
import { GlassButton, GlassToggle, QuietContext, ToolButton, SegmentedPill } from "./components/Glass";
import { Icon } from "./components/Icon";
import { colors } from "./types";
import { browserPreview } from "../../services/tauri";
import { resolveBuiltinSurface, skinsApi, type ResolvedSurfaceSkin } from "../../services/skins";
const info:Record<StudioTab,[string,string,string]>={
  bar:["01","Notch / Island","Choose a silhouette and finish for the top of your desktop."],
  bar_menu:["02","Bar Menu","Compose the controls inside your expanded bar."],
  dock:["03","Floating Dock","An independent orb with its own position and material."],
  wheel:["04","Radial Wheel","Shape the ring that opens around your Dock."],
  skins:["05","Skins","Mix and match declarative .startskin packs across your desktop surfaces."],
  wallpaper:["06","Live Wallpaper","Hardware-calm desktop backdrop attached behind your icons with automatic fullscreen & battery pause."],
  widgets:["07","Desktop Widgets","Single-canvas living-glass widgets pinned behind normal apps with selective click-through."],
  taskbar:["08","Taskbar & Start","Choose a layout, personalize Living Glass and manage Windows recovery."],
  features:["09","Features","Offline tools for the desktop."],
  system:["10","Motion & System","Motion, power and the details of this installation."],
  about:["11","About","Measurements from this desktop, without benchmarks or estimates."],
};
// During wait-mode navigation the outgoing pane can remain painted briefly. It
// must stop accepting clicks before the newly selected section becomes active.
function PagePane({inert,...props}:HTMLMotionProps<"div">) {
  const present=useIsPresent();
  return <motion.div {...props} inert={!present||inert}/>;
}
export default function SettingsApp() {
  const p = useSettings(),
    s = p.value,
    [tab, setTab] = useState<StudioTab>("bar"),
    [conversion, showConversion] = useState<false|"conversion"|"compression"|"media"|"shelf"|"clipboard"|"focus"|"phone"|"screen_tools">(false),
    [route, routeTo] = useState<{engine:Engine|"engines";seq:number}|null>(null),
    [about,setAbout]=useState(false), [studioShown,setShown]=useState(true),
    [unfocused,setUnfocused]=useState(false),
    [adaptive,setAdaptive]=useState<Tier["tier"]>("modern"),
    [settingsSkin, setSettingsSkin] = useState<ResolvedSurfaceSkin>(() =>
      resolveBuiltinSurface("settings", "default"),
    ),
    [sys, setSys] = useState(
      () => matchMedia("(prefers-reduced-motion: reduce)").matches,
    ),
    pane = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const mq = matchMedia("(prefers-reduced-motion: reduce)"),
      f = () => setSys(mq.matches);
    mq.addEventListener("change", f);
    return () => mq.removeEventListener("change", f);
  }, []);
  useEffect(()=>{if(browserPreview||!p.ready)return;let live=true,off:(()=>void)|undefined,draining=false,requested=false;
    const show=(v:string|null)=>{if(!live||(v!=="engines"&&v!=="ffmpeg"&&v!=="soffice"))return;
      showConversion("conversion");setTab("features");routeTo(prev=>({engine:v,seq:(prev?.seq??0)+1}));};
    // Navigate events are a wakeup, not an independently consumed route. A
    // second link arriving during a take must not be lost by a stale event ACK.
    const drain=async()=>{requested=true;if(draining||!live)return;draining=true;
      try{while(live&&requested){requested=false;for(let i=0;live&&i<3;i++){
        try{const latest=await call<string|null>("studio_take_route");if(live)show(latest);break}
        catch{if(i<2)await new Promise(resolve=>setTimeout(resolve,150*(i+1)))}
      }}}
      catch{/* An older native host has no deep links. */}finally{draining=false}};
    void drain();
    (async()=>{try{const un=await subscribeNative<string>("studio:navigate",()=>{void drain()});if(!live){un();return}off=un;
      await drain();
    }catch{/* An older native host has no deep links. */}})();
    return()=>{live=false;off?.()};
  },[p.ready]);
  useEffect(()=>{let live=true;const u=subscribeNative<boolean>("studio:visibility",v=>{if(live)setShown(v)}).catch(()=>()=>{});
    return()=>{live=false;void u.then(f=>f())}},[]);
  useEffect(()=>{let live=true;
    if(s.performance_tier!=="auto"){setAdaptive(s.performance_tier);return}
    const reduced=s.reduce_motion_mode==="on"||(s.reduce_motion_mode==="system"&&sys);
    // Reset should not leave the old manual tier on screen during a native sample.
    setAdaptive(reduced?"legacy":"modern");
    if(browserPreview)return
    const check=()=>{if(document.hidden||!studioShown)return;void call<Tier>("performance_tier",{reduced}).then(v=>{if(live&&v?.tier)setAdaptive(v.tier)}).catch(()=>{})};
    const un=subscribeNative("performance:changed",check).catch(()=>()=>{});
    check();document.addEventListener("visibilitychange",check);return()=>{live=false;void un.then(f=>f());document.removeEventListener("visibilitychange",check)};
  },[s.performance_tier,s.reduce_motion_mode,sys,studioShown]);
  useEffect(()=>{document.documentElement.dataset.tier=adaptive;},[adaptive]);
  const quiet = adaptive==="legacy" ||
    s.reduce_motion_mode === "on" ||
    s.motion_profile === "battery" ||
    (s.reduce_motion_mode === "system" && sys);
  useEffect(() => {
    const onBlur = () => setUnfocused(true);
    const onFocus = () => setUnfocused(false);
    const onVis = () => setUnfocused(document.hidden);
    window.addEventListener("blur", onBlur);
    window.addEventListener("focus", onFocus);
    document.addEventListener("visibilitychange", onVis);
    return () => {
      window.removeEventListener("blur", onBlur);
      window.removeEventListener("focus", onFocus);
      document.removeEventListener("visibilitychange", onVis);
    };
  }, []);
  useEffect(() => {
    if (quiet) return;
    const onMove = (e: PointerEvent) => {
      if (document.hidden) return;
      const target = (e.target as HTMLElement | null)?.closest?.<HTMLElement>(".choice, .v-preview");
      if (!target) return;
      const rect = target.getBoundingClientRect();
      if (!rect.width || !rect.height) return;
      target.style.setProperty("--mx", Math.max(0, Math.min(rect.width, e.clientX - rect.left)).toFixed(1) + "px");
      target.style.setProperty("--my", Math.max(0, Math.min(rect.height, e.clientY - rect.top)).toFixed(1) + "px");
    };
    document.addEventListener("pointermove", onMove, { passive: true });
    return () => document.removeEventListener("pointermove", onMove);
  }, [quiet]);
  useEffect(() => {
    document.documentElement.dataset.motionMode = s.reduce_motion_mode;
    return () => {
      delete document.documentElement.dataset.motionMode;
    };
  }, [s.reduce_motion_mode]);
  const activeSettingsSkinId = s.skin_slots?.settings ?? "default";
  useEffect(() => {
    let live = true;
    setSettingsSkin(resolveBuiltinSurface("settings", activeSettingsSkinId));
    if (!browserPreview) {
      void skinsApi.resolvedSurface("settings", activeSettingsSkinId).then((r) => {
        if (live && r?.skin_id) setSettingsSkin(r);
      });
    }
    return () => {
      live = false;
    };
  }, [activeSettingsSkinId]);
  const skinActive = settingsSkin.skin_id !== "default";
  const shellStyle: CSSProperties = {
    "--studio-accent": skinActive ? settingsSkin.tokens.accent : colors[s.accent_color],
    "--surface-fade": (quiet ? 0 : s.surface_crossfade_ms) + "ms",
    ...(skinActive
      ? {
          "--skin-accent": settingsSkin.tokens.accent,
          "--skin-accent-soft": settingsSkin.tokens.accent_soft,
          "--skin-surface-bg": settingsSkin.tokens.surface_bg,
          "--skin-surface-border": settingsSkin.tokens.surface_border,
          "--skin-glow": settingsSkin.tokens.glow,
          "--skin-card-tint": settingsSkin.card_tint ?? settingsSkin.tokens.accent_soft,
        }
      : {}),
  } as CSSProperties;
  useEffect(() => {
    const open = () => setTab("skins");
    window.addEventListener("studio-open-skins", open);
    return () => window.removeEventListener("studio-open-skins", open);
  }, []);
  const controlProps = {
      s,
      change: p.update,
      action: p.action,
      monitors: p.monitors,
    },
    [code, title, sub] = info[tab];
  function focusDock() {
    requestAnimationFrame(() => {
      const b = pane.current?.querySelector<HTMLElement>('[role="switch"]');
      if (b) {
        b.scrollIntoView({ block: "center" });
        b.focus({ preventScroll: true });
      }
    });
  }
  return (
    <QuietContext.Provider value={quiet}>
      <MotionConfig reducedMotion={quiet ? "always" : "never"} transition={quiet?{duration:0}:undefined}>
        <div
          className="shell studio gallery"
          data-quiet={quiet} data-unfocused={unfocused || !studioShown} data-core-reduced={s.reduce_motion_mode==="on"||(s.reduce_motion_mode==="system"&&sys)}
          data-chrome={s.chrome_intensity} data-tier={adaptive} data-barpreset={s.bar_shell_preset||undefined} data-dockpreset={(s.dock_match_bar_theme?s.bar_shell_preset:s.dock_shell_preset)||undefined}
          data-s8-quiet={quiet}
          data-accent={s.accent_color}
          data-skin-pack={skinActive ? settingsSkin.skin_id : undefined}
          data-motion={s.motion_profile}
          data-profile={s.motion_profile}
          style={shellStyle}
        >
          <Sidebar tab={tab} select={t=>{showConversion(false);routeTo(null);setTab(t);if(t!=="system")setAbout(false)}} s={p.applied} />
          <main className="main">
            <header className="studio-head">
              <div>
                <span className="eyebrow">
                  <i className="short-line" /> STUDIO <b>/</b> PREFERENCES
                </span>
                <h1>{tab==="features"&&conversion?(conversion==="screen_tools"?"Screen Tools":conversion==="shelf"?"Shelf":conversion==="clipboard"?"Clipboard":conversion==="focus"?"Focus":conversion==="phone"?"Phone Bridge":conversion==="media"?"Media":conversion==="compression"?"Compression":"Conversion"):title}</h1>
                <p>{tab==="features"&&conversion?(conversion==="screen_tools"?"Screen Eyedropper, Pixel Ruler, 2-Click Markup Snip and recent color swatches.":conversion==="shelf"?"Stage files, collect downloads and merge images.":conversion==="clipboard"?"Choose what to remember when you copy.":conversion==="focus"?"Living Pomodoro countdown and gentle break timer for the Notch.":conversion==="phone"?"Zero-cloud Android companion bridge with Wi-Fi, Bluetooth and USB failover.":conversion==="media"?"Playback and sound output for both desktop shells.":conversion==="compression"?"Choose how to make a smaller, verified copy.":"Convert files locally by dropping them on your desktop shells."):sub}</p>
              </div>
              <span className="v-counter" aria-hidden="true">
                {code} <i>/ 11</i>
              </span>
            </header>
            {!s.onboarding_dismissed && tab === "bar" && (
              <aside className="tray-note">
                <strong>Quick Start &amp; Safety Guide</strong>
                <span>Drop a sample file on the Notch · Find Settings via System Tray or right-click ^ · Restore Native Taskbar / Quit anytime.</span>
                <button type="button" onClick={() => p.update({ onboarding_dismissed: true })}>Dismiss</button>
              </aside>
            )}
            {p.recovery && <aside className="tray-note" role="status">{p.recovery}</aside>}
            {p.syncWarning && <aside className="tray-note" role="status">Live updates unavailable. Retrying…</aside>}
            {!p.applied.bar_enabled && !p.applied.dock_enabled && (
              <aside className="tray-note" role="note">
                <Icon name="shield" size={15} />
                <span>
                  <b>Tray only.</b> Restore either shell here or from the tray
                  menu.
                </span>
              </aside>
            )}
            <AnimatePresence mode="wait" initial={false}>
              <PagePane
                key={tab==="features"&&conversion?conversion:tab}
                className={"panel-shell"+(tab==="bar_menu"||tab==="wheel"?" s9-menu-workspace":"")}
                inert={!p.ready || p.acting}
                initial="hide"
                animate="show"
                exit="out"
                variants={{
                  hide: { opacity: 0, y: quiet ? 0 : 5 },
                  show: {
                    opacity: 1,
                    y: 0,
                    transition: {
                      duration: quiet?0:0.16,
                      staggerChildren: quiet ? 0 : 0.035,
                    },
                  },
                  out: {
                    opacity: 0,
                    y: quiet ? 0 : -3,
                    transition: { duration: quiet?0:0.08 },
                  },
                }}
              >
                {tab === "bar" && (
                  <PreviewStage s={s} change={p.update} ping={p.ping} openEditor={()=>setTab("bar_menu")}/>
                )}
                {(tab==="bar_menu"||tab==="wheel") && <MenuSpecimen kind={tab==="wheel"?"wheel":"bar"} s={s} change={p.update} onSettings={()=>{pane.current?.querySelector<HTMLElement>('button:not(:disabled)')?.focus({preventScroll:true})}}/>}
                {tab === "dock" && (
                  <DockPlayground
                    s={s}
                    change={p.update}
                    ping={p.ping}
                    focusSettings={focusDock} openEditor={()=>setTab("wheel")}
                  />
                )}
                <div
                  ref={pane}
                  className={
                    "panel-scroll " +
                    (tab === "bar" || tab === "dock"
                      ? "with-stage"
                      : "without-stage")
                  }
                  aria-label={title + " controls"}
                  tabIndex={0}
                >
                  <fieldset
                    disabled={!p.ready || p.acting}
                    aria-label={title + " preferences"}
                  >
                    {tab === "bar" ? (
                      <><ShellStyle s={s} change={p.update}/><PointerControls {...controlProps}/><LiveHUDControls s={s} change={p.update}/></>
                    ) : tab === "dock" ? (
                      <><ShellStyle s={s} change={p.update} dock/><DockControls {...controlProps} openWheel={()=>setTab("wheel")}/></>
                    ) : tab==="bar_menu" ? (
                      <BarMenuControls s={s} change={p.update}/>
                    ) : tab==="wheel" ? (
                      <WheelControls s={s} change={p.update}/>
                    ) : tab==="skins" ? (
                      <SkinsStudio s={s} change={p.update} sync={p.sync}/>
                    ) : tab==="wallpaper" ? (
                      <WallpaperStudio s={s} change={p.update} sync={p.sync} monitors={p.monitors}/>
                    ) : tab==="widgets" ? (
                      <WidgetsStudio s={s} change={p.update} sync={p.sync} monitors={p.monitors}/>
                    ) : tab==="taskbar" ? (
                      <TaskbarStudio flush={p.flush} s={s} change={p.update} sync={p.sync}/>
                    ) : tab==="features" ? (conversion==="screen_tools"?<ScreenToolsFeatures s={s} change={p.update} sync={p.sync} back={()=>showConversion(false)}/>:conversion==="shelf"?<ShelfFeatures s={s} change={p.update} back={()=>showConversion(false)}/>:conversion==="clipboard"?<ClipboardFeatures s={s} change={p.update} back={()=>showConversion(false)}/>:conversion==="focus"?<FocusFeatures s={s} change={p.update} back={()=>showConversion(false)}/>:conversion==="phone"?<PhoneFeatures s={s} change={p.update} back={()=>showConversion(false)}/>:conversion==="media"?<MediaFeatures s={s} change={p.update} back={()=>showConversion(false)}/>:conversion==="compression"?<CompressionFeatures s={s} change={p.update} back={()=>showConversion(false)}/>:conversion?<ConversionFeatures route={route} s={s} applied={p.applied} change={p.update} back={()=>showConversion(false)}/>:<><FeaturesIndex screenTools={()=>showConversion("screen_tools")} shelf={()=>showConversion("shelf")} clipboard={()=>showConversion("clipboard")} focus={()=>showConversion("focus")} phone={()=>showConversion("phone")} media={()=>showConversion("media")} open={()=>showConversion("conversion")} compression={()=>showConversion("compression")}/><PowerToolsFeatures s={s} change={p.update}/></>)
                    : tab==="about" ? <><Footprint change={p.update} s={s} visible={studioShown}/><Details tab="about" s={p.applied} path={p.path} action={p.action}/></>
                    : (
                      <>
                        <section className="cv-section">
                          <div className="cv-kicker">GENERAL / SYSTEM</div>
                          <GlassToggle
                            label="Start with Windows"
                            hint="Launch quietly in the top edge when you sign in"
                            on={s.start_with_windows}
                            change={(v) => p.update({ start_with_windows: v })}
                          />
                        </section>
                        <PerformanceControls s={s} change={p.update}/><MotionControls s={s} change={p.update}/>
                        <section className="cv-section"><div className="cv-kicker">FINISH / ALL SHELLS</div>
                          <SegmentedPill label="Chrome intensity" options={[{id:"minimal",label:"Minimal hairline"},{id:"crisp",label:"Crisp"},{id:"off",label:"Off"}]} value={s.chrome_intensity} change={v=>p.update({chrome_intensity:v})}/>
                          <small>Adjust surface edges across Settings, the bar and the Dock. Keyboard focus stays visible.</small>
                        </section>
                        <Accordion title="About" detail="Live footprint, release and local storage" onToggle={setAbout}><Footprint change={p.update} s={s} visible={studioShown&&about&&tab==="system"}/><Details tab="about" s={p.applied} path={p.path} action={p.action}/></Accordion>
                        <Accordion title="Shortcuts" detail="Keyboard controls and what is planned"><Details tab="shortcuts" s={p.applied} path={p.path} action={p.action}/></Accordion>
                      </>
                    )}
                  </fieldset>
                </div>
              </PagePane>
            </AnimatePresence>
            <footer
              className={
                "action-bar studio-actions" + (p.pending ? " dirty" : "")
              }
            >
              <span className="save-state">
                <motion.span className="s9-save-mark" key={p.pending?"pending":"saved"} initial={quiet?false:{scale:.78}} animate={{scale:1}} transition={{type:"spring",stiffness:460,damping:24}} aria-hidden="true">{p.ready&&!p.pending&&!p.syncWarning?<Icon name="check" size={12}/>:<i/>}</motion.span>
                {!p.ready
                  ? p.notice?.error
                    ? "Settings unavailable"
                    : "Loading settings"
                  : p.syncWarning
                    ? "Live updates unavailable"
                  : p.pending
                    ? "Unsaved changes"
                    : browserPreview
                      ? "Preview only"
                      : "All changes saved"}
              </span>
              <div>
                {!p.ready ? (
                  <ToolButton icon="reset" onClick={p.reload}>
                    Retry load
                  </ToolButton>
                ) : (
                  tab !== "system" && tab !== "about" && (
                    <ResetDefaults disabled={p.acting} run={()=>void p.action("settings_reset")}/>
                  )
                )}
                <GlassButton
                  className="v-save"
                  disabled={!p.ready || p.acting}
                  onClick={() => void p.flush(true)}
                >
                  <Icon name="check" size={14} />
                  Save &amp; apply
                </GlassButton>
              </div>
            </footer>
            <div className="studio-toast" aria-live="polite" aria-atomic="true">
              <AnimatePresence>
                {p.notice && (
                  <motion.div
                    key={p.notice.id}
                    initial={{ opacity: 0, y: quiet ? 0 : 5 }}
                    animate={{ opacity: 1, y: 0 }}
                    exit={{ opacity: 0 }}
                    className={"toast" + (p.notice.error ? " error" : "")}
                    role={p.notice.error ? "alert" : "status"}
                  >
                    <Icon name={p.notice.error ? "alert" : "check"} size={15} />
                    <span>{p.notice.text}</span>
                    <GlassButton
                      aria-label="Dismiss notification"
                      onClick={p.dismiss}
                    >
                      <Icon name="close" size={12} />
                    </GlassButton>
                  </motion.div>
                )}
              </AnimatePresence>
            </div>
          </main>
        </div>
      </MotionConfig>
    </QuietContext.Provider>
  );
}
