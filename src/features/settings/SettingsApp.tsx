import { useState, useEffect, useRef, type CSSProperties } from "react";
import { AnimatePresence, MotionConfig, motion } from "motion/react";
import { useSettings } from "./hooks/useSettings";
import { Sidebar } from "./components/Sidebar";
import { PreviewStage, DockPlayground } from "./components/PreviewStage";
import { DockControls, PointerControls } from "./components/PointerControls";
import { Details } from "./components/Details";
import { GlassButton, QuietContext, ToolButton } from "./components/Glass";
import { Icon } from "./components/Icon";
import { colors, type Tab } from "./types";
import { browserPreview } from "../../services/tauri";
const info: Record<Tab, [string, string, string]> = {
  bar: [
    "SURFACE 01",
    "Notch / Island",
    "A top-edge bar or a detached island. Tune its form, finish and feel.",
  ],
  dock: [
    "SURFACE 02",
    "Floating Dock",
    "A glass orb with a home of its own. Drag it, style it and test its menu.",
  ],
  about: [
    "SYSTEM",
    "About",
    "Live shell status, installed release and local preferences.",
  ],
  shortcuts: [
    "LAB",
    "Shortcuts",
    "A look at the next set of keyboard controls.",
  ],
};
export default function SettingsApp() {
  const p = useSettings(),
    s = p.value,
    [tab, setTab] = useState<Tab>("bar"),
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
  const quiet =
    s.reduce_motion_mode === "on" ||
    s.motion_profile === "battery" ||
    (s.reduce_motion_mode === "system" && sys);
  useEffect(() => {
    document.documentElement.dataset.motionMode = s.reduce_motion_mode;
    return () => {
      delete document.documentElement.dataset.motionMode;
    };
  }, [s.reduce_motion_mode]);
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
      <MotionConfig reducedMotion={quiet ? "always" : "never"}>
        <div
          className="shell studio"
          data-quiet={quiet}
          data-s8-quiet={quiet}
          data-accent={s.accent_color}
          data-motion={s.motion_profile}
          data-profile={s.motion_profile}
          style={{ "--studio-accent": colors[s.accent_color] } as CSSProperties}
        >
          <Sidebar tab={tab} select={setTab} s={p.applied} />
          <main className="main">
            <header className="studio-head">
              <div>
                <span className="eyebrow">
                  <i className="short-line" /> PREFERENCES <b>/</b> {code}
                </span>
                <h1>{title}</h1>
                <p>{sub}</p>
              </div>
              <span className="v-counter" aria-hidden="true">
                {tab === "bar"
                  ? "01"
                  : tab === "dock"
                    ? "02"
                    : tab === "about"
                      ? "03"
                      : "04"}{" "}
                <i>/ 04</i>
              </span>
            </header>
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
              <motion.div
                key={tab}
                className="panel-shell"
                initial="hide"
                animate="show"
                exit="out"
                variants={{
                  hide: { opacity: 0, y: quiet ? 0 : 5 },
                  show: {
                    opacity: 1,
                    y: 0,
                    transition: {
                      duration: 0.16,
                      staggerChildren: quiet ? 0 : 0.035,
                    },
                  },
                  out: {
                    opacity: 0,
                    y: quiet ? 0 : -3,
                    transition: { duration: 0.08 },
                  },
                }}
              >
                {tab === "bar" && (
                  <PreviewStage s={s} change={p.update} ping={p.ping} />
                )}
                {tab === "dock" && (
                  <DockPlayground
                    s={s}
                    change={p.update}
                    ping={p.ping}
                    focusSettings={focusDock}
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
                      <PointerControls {...controlProps} />
                    ) : tab === "dock" ? (
                      <DockControls {...controlProps} />
                    ) : (
                      <Details
                        tab={tab}
                        s={p.applied}
                        path={p.path}
                        action={p.action}
                      />
                    )}
                  </fieldset>
                </div>
              </motion.div>
            </AnimatePresence>
            <footer
              className={
                "action-bar studio-actions" + (p.pending ? " dirty" : "")
              }
            >
              <span className="save-state">
                <i />
                {!p.ready
                  ? p.notice?.error
                    ? "Settings unavailable"
                    : "Loading settings"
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
                  tab !== "about" && (
                    <ToolButton
                      icon="reset"
                      disabled={p.acting}
                      onClick={() => void p.action("settings_reset")}
                    >
                      Reset to defaults
                    </ToolButton>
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
