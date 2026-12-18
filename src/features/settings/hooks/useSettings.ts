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
    [acting, setActing] = useState(false);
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
              if (evt === z.evt) z.acked = live;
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
              if (z.evt === evt) z.acked = result;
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
      if (z.action) return;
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
  const init = useCallback(async () => {
    const z = state.current,
      stamp = z.evt;
    try {
      const [s, m, p] = await Promise.all([
        settingsApi.load(),
        settingsApi.monitors(),
        settingsApi.path(),
      ]);
      if (!z.live) return;
      if (z.evt === stamp) z.acked = s;
      setMonitors(m);
      setPath(p);
      setReady(true);
      setNotice(null);
      render();
    } catch (e) {
      say("Could not load settings: " + String(e), true);
    }
  }, [render, say]);
  useEffect(() => {
    const z = state.current;
    z.live = true;
    let disposed = false;
    let stop: (() => void) | undefined;
    settingsApi
      .subscribe((s) => {
        if (!disposed) {
          z.evt++;
          z.acked = s;
          render();
        }
      })
      .then((un) => {
        if (disposed) un();
        else stop = un;
      })
      .catch((e) => say("Live events unavailable: " + String(e), true))
      .finally(() => {
        if (!disposed) void init();
      });
    return () => {
      disposed = true;
      z.live = false;
      stop?.();
      if (Object.keys(z.queue).length) void flush();
      window.clearTimeout(z.timer);
    };
  }, [flush, init, render, say]);
  const action = useCallback(
    async (a: Action) => {
      const z = state.current;
      if (z.action) return;
      z.action = true;
      setActing(true);
      try {
        if (!(await flush())) return;
        const evt = z.evt;
        const out = await settingsApi.action(a);
        if (a === "pick_live_video" && !out) return; // A canceled native dialog changes nothing.
        if (out && z.evt === evt) {
          z.acked = out;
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
  return {
    value,
    applied,
    ready,
    pending,
    acting,
    notice,
    monitors,
    path,
    ping,
    update,
    flush,
    action,
    reload: init,
    dismiss: () => setNotice(null),
  };
}
