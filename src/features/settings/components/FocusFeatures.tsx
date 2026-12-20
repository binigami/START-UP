import type { Settings, Patch } from "../types";
import { GlassButton, GlassToggle } from "./Glass";
import "./media.css";

export function FocusFeatures({
  s,
  change,
  back,
}: {
  s: Settings;
  change: Patch;
  back: () => void;
}) {
  return (
    <div className="cv-index mf">
      <div className="cv-actions">
        <GlassButton onClick={back}>‹ Features</GlassButton>
      </div>
      <section className="cv-section">
        <GlassToggle
          label="Focus Timer"
          hint="Show the Pomodoro countdown inside the Notch Quick Menu and resting pill while active."
          on={s.focus_enabled}
          change={(v) => change({ focus_enabled: v })}
        />
        <GlassToggle
          label="Completion chime"
          hint="Play a soft local harmonic chime when a Focus or Break session finishes."
          on={s.focus_chime_enabled}
          change={(v) => change({ focus_chime_enabled: v })}
        />
      </section>
    </div>
  );
}
