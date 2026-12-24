import { useEffect, useState } from "react";
import { browserPreview, settingsApi } from "../../../services/tauri";
import type { Action, Settings } from "../types";
import { GlassButton } from "./Glass";
import { Icon } from "./Icon";

type Props = { s: Settings; dock: boolean; action: (a: Action) => void };

export function SurfaceOptions({ s, dock, action }: Props) {
  const surface = dock ? s.dock_glass_theme : s.glass_theme;
  const [availability, setAvailability] = useState<{ revision: string; ok: boolean } | null>(null);
  const revision = JSON.stringify([s.live_video_path, s.live_video_cache_key]);
  useEffect(() => {
    if (surface !== "live_video" || !s.live_video_path || browserPreview) return;
    let active = true, sequence = 0;
    const check = () => {
      const seq = ++sequence;
      void settingsApi.clipAvailable().then(
        ok => { if (active && seq === sequence) setAvailability({ revision, ok }); },
        () => { if (active && seq === sequence) setAvailability({ revision, ok: false }); },
      );
    };
    check();
    window.addEventListener("focus", check);
    return () => { active = false; window.removeEventListener("focus", check); };
  }, [surface, s.live_video_path, revision]);
  if (surface === "custom_skin") {
    return (
      <section
        className="s81-options s81-hub"
        aria-label="Custom Skin marketplace"
      >
        <header>
          <span className="s81-glyph">
            <Icon name="layers" />
          </span>
          <div>
            <span className="s81-kicker">COMMUNITY COLLECTION</span>
            <h3>Skins Hub</h3>
          </div>
          <span className="s81-tag">Planned</span>
        </header>
        <p>
          Community-made skins for this app will live on our website. Until it
          opens, Custom Skin uses a built-in glass finish.
        </p>
        <div className="s81-tools">
          <GlassButton className="s81-tool" disabled>
            <Icon name="globe" size={13} />
            Open Skins Hub (Coming Soon)
          </GlassButton>
        </div>
        <div className="s81-import">
          <GlassButton className="s81-tool" onClick={() => window.dispatchEvent(new Event("studio-open-skins"))}>
            Import Local Skin Pack in Skins
          </GlassButton>
        </div>
      </section>
    );
  }
  if (surface !== "live_video") return null;
  const name = s.live_video_path?.split(/[\\/]/).pop();
  return (
    <section className="s81-options s81-video" aria-label="Live Video controls">
      <header>
        <span className="s81-glyph">
          <svg
            aria-hidden="true"
            width="18"
            height="18"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.5"
          >
            <rect x="2.5" y="4.5" width="19" height="15" rx="3" />
            <path d="m10 8.3 5.5 3.7-5.5 3.7z" />
          </svg>
        </span>
        <div>
          <span className="s81-kicker">LOCAL MEDIA</span>
          <h3>Live Video</h3>
        </div>
        <span className="s81-tag">Offline</span>
      </header>
      <p>
        {dock
          ? "The Dock uses your video’s colors without playing the clip inside the orb."
          : "Expand the bar to play the muted loop. When folded, its glow picks up colors from the clip."}
      </p>
      <div className="s81-file">
        <div className="s81-file-name">
          <span role="status">{!name || browserPreview ? "Selected clip"
            : availability?.revision !== revision ? "Checking clip…"
            : availability.ok ? "Selected clip" : "Clip unavailable — please select again"}</span>
          <strong title={name || undefined}>
            {name || "No video selected"}
          </strong>
        </div>
        <div className="s81-tools">
          <GlassButton
            className="s81-tool s81-primary"
            disabled={browserPreview}
            onClick={() => action("pick_live_video")}
          >
            <Icon name="layers" size={13} />
            Choose video
          </GlassButton>
          <GlassButton
            className="s81-tool"
            disabled={browserPreview || !name}
            onClick={() => action("clear_live_video")}
          >
            Clear video
          </GlassButton>
        </div>
      </div>
      <small>
        {browserPreview
          ? "Open desktop Settings to choose a file. This browser preview cannot import video."
          : "MP4 or WebM · up to 512 MiB · copied locally, never uploaded. Battery and reduced motion pause playback."}
      </small>
    </section>
  );
}
