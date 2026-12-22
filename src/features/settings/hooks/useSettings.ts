import { useEffect, useRef, useState, useCallback } from "react";
import { settingsApi, browserPreview } from "../../../services/tauri";
import {
  defaults,
  type Settings,
  type Display,
  type Patch,
  type Action,
} from "../types";

type Notice = { id: number; text: string; error: boolean };
export function useSettings() {
  const [value, setValue] = useState<Settings>(defaults),
    [applied, setApplied] = useState<Settings>(defaults),
    [ready, setReady] = useState(false),
    [pending, setPending] = useState(false),
    [acting, setActing] = useState(false),
    [syncWarning, setSyncWarning] = useState(false),
    [recovery, setRecovery] = useState<string | null>(null);
  const [notice, setNotice] = useState<Notice | null>(null),
    [monitors, setMonitors] = useState<Display[]>([]),
    [path, setPath] = useState("Loading…"),
    [ping, setPing] = useState(0);
  const state = useRef({
    acked: defaults,
    queue: {} as Partial<Settings>,
    inFlight: {} as Partial<Settings>,
    draining: null as Promise<boolean> | null,
    timer: 0,
    live: true,
    hydrated: false,
    readAttempt: 0,
    evt: 0,
    seq: 0,
    action: false,
    showSaved: false,
  });
  const render = useCallback(() => {
    const z = state.current;
    if (!z.live) return;
    setApplied(z.acked);
    setValue({ ...z.acked, ...z.inFlight, ...z.queue });
    setPending(
      !!(Object.keys(z.inFlight).length || Object.keys(z.queue).length),
    );
  }, []);
  const say = useCallback((text: string, error = false) => {
    const z = state.current;
    if (z.live) setNotice({ id: ++z.seq, text, error });
  }, []);
  const flush = useCallback(
    (feedback = false): Promise<boolean> => {
      const z = state.current;
      if (!z.hydrated) return Promise.resolve(false);
      window.clearTimeout(z.timer);
      z.timer = 0;
      if (feedback) z.showSaved = true;
      if (z.draining) return z.draining;
      // An explicit Save on an already-clean draft re-applies the current native state;
      // an empty merge won't overwrite a concurrent desktop drag or tray edit.
      const reapply = feedback && !Object.keys(z.queue).length;
      z.draining = Promise.resolve()
        .then(async () => {
          if (reapply) {
            const evt = z.evt;
            try {
              const live = await settingsApi.patch({});
              if (evt === z.evt) { z.acked = live; z.evt++; }
              render();
            } catch (e) {
              z.showSaved = false;
              say("Could not apply settings: " + String(e), true);
              return false;
            }
          }
          while (Object.keys(z.queue).length) {
            const p = z.queue,
              evt = z.evt;
            z.queue = {};
            z.inFlight = p;
            try {
              const result = await settingsApi.patch(p);
              if (z.evt === evt) { z.acked = result; z.evt++; }
              z.inFlight = {};
              render();
            } catch (e) {
              z.queue = { ...p, ...z.queue };
              z.inFlight = {};
              z.showSaved = false;
              render();
              say(
                String(e).includes("saved settings, desktop update failed")
                  ? "Saved, but the desktop could not apply the change. Retry Save & apply."
                  : "Not saved: " + String(e),
                true,
              );
              return false;
            }
          }
          if (z.showSaved) {
            say(
              browserPreview
                ? "Applied to this preview only"
                : "Saved & applied live",
            );
            z.showSaved = false;
          }
          return true;
        })
        .finally(() => {
          z.draining = null;
        });
      return z.draining;
    },
    [render, say],
  );
  const update: Patch = useCallback(
    (p, continuous = false) => {
      const z = state.current;
      if (!z.hydrated || z.action) return;
      z.queue = { ...z.queue, ...p };
      render();
      // Throttle, not debounce: sustained pointer movement still updates the real windows.
      if (continuous) {
        if (!z.timer)
          z.timer = window.setTimeout(() => {
            z.timer = 0;
            void flush();
          }, 48);
      } else void flush();
    },
    [flush, render],
  );
  useEffect(() => {
    const finish = () => {
      if (Object.keys(state.current.queue).length && state.current.timer)
        void flush();
    };
    window.addEventListener("pointerup", finish);
    window.addEventListener("blur", finish);
    return () => {
      window.removeEventListener("pointerup", finish);
      window.removeEventListener("blur", finish);
    };
  }, [flush]);
  const init = useCallback(async (): Promise<boolean> => {
    const z = state.current, stamp = z.evt, read = ++z.readAttempt;
    try {
      const snapshot = await settingsApi.load();
      if (!z.live || read !== z.readAttempt) return false;
      if (z.evt === stamp) z.acked = snapshot;
      z.hydrated = true;
      setReady(true);
      setNotice(n => n?.text.startsWith("Could not load settings:") ? null : n);
      render();
      // Auxiliary display/path/recovery reads cannot disable a usable snapshot.
      const current = () => z.live && read === z.readAttempt;
      void settingsApi.monitors().then(m => { if (current()) setMonitors(m); }).catch(() => {});
      void settingsApi.path().then(p => { if (current()) setPath(p); }).catch(() => {});
      void settingsApi.recovery().then(r => { if (current()) setRecovery(r); }).catch(() => {});
      return true;
    } catch (e) {
      if (z.live && read === z.readAttempt) say("Could not load settings: " + String(e), true);
      return false;
    }
  }, [render, say]);
  useEffect(() => {
    const z = state.current;
    z.live = true;
    let disposed = false, initiated = false, retryTimer = 0, delay = 250;
    let stop: (() => void) | undefined;
    function begin() {
      if (disposed || initiated) return;
      initiated = true;
      void init();
    }
    // A slow registration cannot indefinitely hold the initial read hostage.
    const bootstrap = window.setTimeout(begin, 150);
    function retry(fn: () => void) {
      if (disposed) return;
      retryTimer = window.setTimeout(fn, delay);
      delay = Math.min(delay * 2, 8000);
    }
    async function reconcile() {
      if (disposed) return;
      // Handle tray writes from the interval without a listener. If another read
      // raced us, retry rather than clearing the warning on an old snapshot.
      if (await init()) {
        if (!disposed) setSyncWarning(false);
      } else if (!disposed) {
        setSyncWarning(true);
        retry(() => void reconcile());
      }
    }
    async function subscribe() {
      try {
        const un = await settingsApi.subscribe((snapshot) => {
          if (disposed) return;
          z.evt++;
          z.acked = snapshot;
          delete z.queue.wallpaper_custom_path;
          delete z.queue.live_video_path;
          delete z.queue.live_video_cache_key;
          render();
        });
        if (disposed) { un(); return; }
        stop = un;
        window.clearTimeout(bootstrap);
        if (!initiated) begin();
        else void reconcile();
      } catch {
        if (disposed) return;
        setSyncWarning(true);
        begin();
        retry(() => void subscribe());
      }
    }
    void subscribe();
    return () => {
      disposed = true;
      z.live = false;
      ++z.readAttempt;
      stop?.();
      window.clearTimeout(bootstrap);
      window.clearTimeout(retryTimer);
      if (Object.keys(z.queue).length) void flush();
      z.hydrated = false;
      window.clearTimeout(z.timer);
    };
  }, [flush, init, render]);
  const action = useCallback(
    async (a: Action) => {
      const z = state.current;
      if (!z.hydrated || z.action) return;
      z.action = true;
      setActing(true);
      try {
        if (!(await flush())) return;
        const evt = z.evt;
        const out = await settingsApi.action(a);
        if (a === "pick_live_video" && !out) return; // A canceled native dialog changes nothing.
        if (out && z.evt === evt) {
          z.acked = out;
          z.evt++;
          render();
        }
        if (a === "pulse_dock_preview") setPing((i) => i + 1);
        if (a === "pick_live_video" || a === "clear_live_video") {
          say(
            a === "pick_live_video"
              ? "Local video saved"
              : "Local video cleared",
          );
          return;
        }
        const msg =
          a === "settings_reset"
            ? "Defaults restored"
            : a === "reset_bar_position"
              ? "Bar position reset"
              : a === "reset_dock_position"
                ? "Dock position reset"
                : browserPreview
                  ? "Preview orb located"
                  : "Dock pinged";
        say(msg);
      } catch (e) {
        say("Action failed: " + String(e), true);
      } finally {
        z.action = false;
        if (z.live) setActing(false);
      }
    },
    [flush, render, say],
  );
  useEffect(() => {
    if (!notice || notice.error) return;
    const t = setTimeout(() => setNotice(null), 3400);
    return () => clearTimeout(t);
  }, [notice]);
  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
        e.preventDefault();
        if (ready) void flush(true);
      }
    };
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, [flush, ready]);
  const sync = useCallback(
    (snapshot: Partial<Settings>, ownedKeys?: (keyof Settings)[]) => {
      const z = state.current;
      if (!z.live) return;
      z.evt++;
      z.acked = { ...z.acked, ...snapshot };
      const keysToClear =
        ownedKeys && ownedKeys.length > 0
          ? ownedKeys
          : (Object.keys(snapshot) as (keyof Settings)[]);
      for (const k of keysToClear) {
        delete z.queue[k];
      }
      if (!ownedKeys || ownedKeys.includes("wallpaper_custom_path")) {
        delete z.queue.wallpaper_custom_path;
      }
      if (!ownedKeys || ownedKeys.includes("live_video_path")) {
        delete z.queue.live_video_path;
      }
      if (!ownedKeys || ownedKeys.includes("live_video_cache_key")) {
        delete z.queue.live_video_cache_key;
      }
      render();
    },
    [render],
  );
  return {
    value,
    applied,
    ready,
    pending,
    syncWarning,
    recovery,
    acting,
    notice,
    monitors,
    path,
    ping,
    update,
    sync,
    flush,
    action,
    reload: init,
    dismiss: () => setNotice(null),
  };
}
