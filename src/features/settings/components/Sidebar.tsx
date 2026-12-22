import { motion } from "motion/react";
import { formName, shellStatus, type Settings } from "../types";
import { Icon, type IconName } from "./Icon";
import { GlassButton, useQuiet } from "./Glass";
import mark from "../mark.svg";
import pkg from "../../../../package.json";
import { browserPreview } from "../../../services/tauri";
export type StudioTab = "bar" | "bar_menu" | "dock" | "wheel" | "skins" | "wallpaper" | "widgets" | "taskbar" | "system" | "features" | "about";
const pages: { id: StudioTab; label: string; icon: IconName; num: string }[] = [
  { id: "bar", label: "Notch / Island", icon: "bar", num: "01" },
  { id: "bar_menu", label: "Bar Menu", icon: "layers", num: "02" },
  { id: "dock", label: "Floating Dock", icon: "orbit", num: "03" },
  { id: "wheel", label: "Radial Wheel", icon: "wheel", num: "04" },
  { id: "skins", label: "Skins", icon: "appearance", num: "05" },
  { id: "wallpaper", label: "Wallpaper", icon: "monitor", num: "06" },
  { id: "widgets", label: "Widgets", icon: "widgets", num: "07" },
  { id: "taskbar", label: "Taskbar & Start", icon: "taskbar", num: "08" },
  { id: "features", label: "Features", icon: "convert", num: "09" },
  { id: "system", label: "Motion & System", icon: "power", num: "10" },
  { id:"about", label:"About",icon:"about",num:"11" },
];
export function Sidebar({
  tab,
  select,
  s,
}: {
  tab: StudioTab;
  select: (t: StudioTab) => void;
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
      <div className="nav-label">SHELL SETTINGS</div>
      <nav aria-label="Settings sections">
        {pages.map((n) => (
          <GlassButton
            key={n.id}
            aria-label={n.label}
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
