import { Icon } from "./Icon";
import { ToolButton } from "./Glass";
import { shellStatus, type Settings, type Action } from "../types";
import mark from "../mark.svg";
import pkg from "../../../../package.json";
export function Details({
  tab,
  s,
  path,
  action,
}: {
  tab: "about" | "shortcuts";
  s: Settings;
  path: string;
  action: (a: Action) => void;
}) {
  if (tab === "shortcuts")
    return (
      <article className="coming surface keys">
        <div className="future-art" aria-hidden="true">
          <kbd>Ctrl</kbd>
          <span>+</span>
          <kbd>⇧</kbd>
        </div>
        <div className="eyebrow">COMING SOON</div>
        <h2>One press away.</h2>
        <p>
          Desktop-wide shortcuts will live here. For now, Ctrl+S in Settings
          flushes pending changes.
        </p>
        <span className="future-tag">
          <Icon name="lock" size={12} /> Preview only
        </span>
      </article>
    );
  return (
    <section className="about-page">
      <article className="about-hero">
        <div className="hero-lines" aria-hidden="true" />
        <img src={mark} width="50" height="50" alt="" />
        <small>START UP / DESKTOP EDITION</small>
        <h2>Start Up Notch</h2>
        <p>Two independent surfaces. One quiet workspace.</p>
      </article>
      <div className="surface info-list">
        <div>
          <span>Release</span>
          <b>Version {pkg.version}</b>
        </div>
        <div>
          <span>Shell status</span>
          <b>{shellStatus(s)}</b>
        </div>
        <div>
          <span>Built with</span>
          <b>Tauri 2 · Rust · React</b>
        </div>
        <div className="storage-row">
          <span>Settings file</span>
          <code>{path}</code>
        </div>
      </div>
      <div className="v-reset-panel">
        <div>
          <strong>Restore the starting state</strong>
          <small>Defaults enable the Notch and turn the Dock off.</small>
        </div>
        <ToolButton icon="reset" onClick={() => action("settings_reset")}>
          Reset to defaults
        </ToolButton>
      </div>
      <div className="v-tools">
        <ToolButton icon="reset" onClick={() => action("reset_bar_position")}>
          Reset Bar Position
        </ToolButton>
        <ToolButton icon="reset" onClick={() => action("reset_dock_position")}>
          Reset Dock Position
        </ToolButton>
      </div>
    </section>
  );
}
