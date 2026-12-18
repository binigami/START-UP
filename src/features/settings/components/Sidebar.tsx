import { motion } from "motion/react";
import { formName, shellStatus, type Settings, type Tab } from "../types";
import { Icon, type IconName } from "./Icon";
import { GlassButton, useQuiet } from "./Glass";
import mark from "../mark.svg";
import pkg from "../../../../package.json";
import { browserPreview } from "../../../services/tauri";
const pages: { id: Tab; label: string; icon: IconName; num: string }[] = [
  { id: "bar", label: "Notch / Island", icon: "bar", num: "01" },
  { id: "dock", label: "Floating Dock", icon: "orbit", num: "02" },
  { id: "about", label: "About", icon: "about", num: "03" },
  { id: "shortcuts", label: "Shortcuts", icon: "shortcuts", num: "04" },
];
export function Sidebar({
  tab,
  select,
  s,
}: {
  tab: Tab;
  select: (t: Tab) => void;
  s: Settings;
}) {
  const quiet = useQuiet();
  return (
    <aside className="sidebar">
      <div className="brand">
        <img src={mark} width="40" height="40" alt="" />
        <div>
          <b>Start Up Notch</b>
          <span className="version">
            v{pkg.version} <i /> DESKTOP
          </span>
        </div>
      </div>
      <div className="nav-label">CONTROL ROOM</div>
      <nav aria-label="Settings sections">
        {pages.map((n) => (
          <GlassButton
            key={n.id}
            aria-current={tab === n.id ? "page" : undefined}
            onClick={() => select(n.id)}
          >
            {tab === n.id && (
              <motion.i
                className="nav-active"
                layoutId={quiet ? undefined : "rail-active"}
                transition={{ type: "spring", stiffness: 440, damping: 31 }}
              />
            )}
            <Icon name={n.icon} />
            <span>{n.label}</span>
            <small aria-hidden="true">{n.num}</small>
          </GlassButton>
        ))}
      </nav>
      <div className="v-live">
        <div className="nav-label">LIVE SHELL STATUS</div>
        <div className="status-pill" role="status">
          <i className={s.bar_enabled ? "lit" : ""} />
          <i className={s.dock_enabled ? "lit dock" : ""} />
          <b>{shellStatus(s)}</b>
        </div>
        <div className="status-pair">
          <span>
            {formName(s)}
            <b>{s.bar_enabled ? "ON" : "OFF"}</b>
          </span>
          <span>
            Dock<b>{s.dock_enabled ? "ON" : "OFF"}</b>
          </span>
        </div>
      </div>
      <div className="side-foot">
        <i className="connection-dot" />
        <div>
          <b>{browserPreview ? "Browser preview" : "Desktop session"}</b>
          <small>
            {browserPreview
              ? "Changes stay in this tab"
              : "Preferences stored locally"}
          </small>
        </div>
      </div>
    </aside>
  );
}
