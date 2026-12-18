import { useLayoutEffect, useRef } from "react";
import { useQuiet } from "./Glass";
import type { Settings } from "../types";

type VideoState = {
  path: string | null;
  active: boolean;
  expanded: boolean;
  enabled: boolean;
  quiet: boolean;
};
type Player = { update: (s: VideoState) => void; destroy: () => void };
declare global {
  interface Window {
    LiveVideoSurface: { mount: (node: HTMLElement) => Player };
  }
}

// Only mounted for Live Video. The shared desktop renderer owns the decoder
// and color sampler. This layer is visual only and cannot capture input.
export function VideoPreviewLayer({
  s,
  expanded,
}: {
  s: Settings;
  expanded: boolean;
}) {
  const node = useRef<HTMLSpanElement>(null);
  const player = useRef<Player | null>(null);
  const quiet = useQuiet();
  useLayoutEffect(() => {
    if (!node.current) return;
    const renderer = window.LiveVideoSurface.mount(node.current);
    player.current = renderer;
    return () => {
      player.current = null;
      renderer.destroy();
    };
  }, []);
  useLayoutEffect(() => {
    player.current?.update({
      path: s.live_video_path,
      enabled: true,
      active: true,
      expanded,
      quiet,
    });
  }, [s.live_video_path, quiet, expanded]);
  return <span ref={node} className="lv-host" aria-hidden="true" />;
}
