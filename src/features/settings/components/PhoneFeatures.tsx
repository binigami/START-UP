import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Patch, Settings } from "../types";
import { browserPreview } from "../../../services/tauri";
import {
  COMPANION_DOWNLOAD_URL,
  PREVIEW_COMPANION_QR_SVG,
  phoneBridgeApi,
  previewPhoneSnapshot,
  type PhoneBridgeSnapshot,
} from "../../../services/phone";
import { GlassButton, GlassToggle } from "./Glass";
import "./media.css";

function GuestDrop() {
  const [qr, setQr] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [safe, setSafe] = useState(!browserPreview);
  const state = useRef({ safe: !browserPreview, seq: 0, live: true });
  const refresh = useCallback(async (action: string) => {
    const z = state.current;
    if (!z.live || z.safe) return;
    const ticket = ++z.seq;
    setBusy(true);
    try {
      const value = await invoke<string>("guest_drop", { action });
      if (z.live && !z.safe && ticket === z.seq) {
        setQr(value);
        setError("");
      }
    } catch (e) {
      if (z.live && ticket === z.seq) setError(String(e));
    } finally {
      if (z.live && ticket === z.seq) setBusy(false);
    }
  }, []);
  useEffect(() => {
    if (browserPreview) return;
    const z = state.current;
    z.live = true;
    let live = true;
    let revision = 0;
    let off: (() => void) | undefined;
    const apply = (active: boolean) => {
      if (!live) return;
      z.safe = active;
      ++z.seq; // a pending start/status must not resurrect a revoked QR
      setSafe(active);
      setQr("");
      setBusy(false);
      setError("");
      if (!active) void refresh("status"); // status only, never auto-start
    };
    void listen<boolean>("privacy:changed", ({ payload }) => {
      ++revision;
      apply(payload === true);
    }).then(async (unlisten) => {
      if (!live) { unlisten(); return; }
      off = unlisten;
      const rev = revision;
      const active = await invoke<boolean>("safe_mode", {});
      if (rev === revision) apply(active);
    }).catch(() => {}); // remain hidden until privacy status is known
    return () => {
      live = false;
      z.live = false;
      ++z.seq;
      off?.();
    };
  }, [refresh]);
  useEffect(() => {
    if (!qr || busy || safe) return;
    const timer = setTimeout(() => void refresh("status"), 5000);
    return () => clearTimeout(timer);
  }, [qr, busy, safe, refresh]);
  return (
    <section>
      <div className="cv-kicker">GUEST WEB-DROP</div>
      <p>Use trusted Wi-Fi only. Anyone with the QR can upload over unencrypted HTTP to your File Shelf for 10 minutes. Up to 10 files, 100 MiB each.</p>
      {!safe && qr && <SafeQrBox svg={qr} ariaLabel="Scan to upload files" />}
      {safe && <p role="status">Guest Web-Drop is unavailable in Screen-Share Safe Mode.</p>}
      <GlassButton disabled={browserPreview || safe || busy} onClick={() => void refresh(qr ? "stop" : "start")}>
        {qr && !safe ? "Stop Session" : "Guest Web-Drop (iPhone / No App)"}
      </GlassButton>
      {error && <p role="alert">{error}</p>}
    </section>
  );
}

function SafeQrBox({
  svg,
  size = 168,
  ariaLabel = "Offline pairing QR code",
}: {
  svg: string;
  size?: number;
  ariaLabel?: string;
}) {
  const host = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = host.current;
    if (!el) return;
    el.replaceChildren();
    if (!svg.trim().startsWith("<svg")) return;
    try {
      const parsed = new DOMParser().parseFromString(svg, "image/svg+xml");
      const root = parsed.documentElement;
      if (!root || root.tagName.toLowerCase() !== "svg" || parsed.querySelector("parsererror")) {
        return;
      }
      const clean = document.createElementNS("http://www.w3.org/2000/svg", "svg");
      for (const attr of ["viewBox", "shape-rendering", "role", "aria-label"]) {
        if (root.hasAttribute(attr)) clean.setAttribute(attr, root.getAttribute(attr)!);
      }
      clean.style.width = "100%";
      clean.style.height = "100%";
      clean.style.display = "block";
      for (const child of Array.from(root.children)) {
        const tag = child.tagName.toLowerCase();
        if (tag !== "rect" && tag !== "path") continue;
        const copy = document.createElementNS("http://www.w3.org/2000/svg", tag);
        for (const a of ["width", "height", "x", "y", "rx", "ry", "fill", "d"]) {
          if (child.hasAttribute(a)) copy.setAttribute(a, child.getAttribute(a)!);
        }
        clean.append(copy);
      }
      el.append(clean);
    } catch {
      /* Ignore malformed SVG */
    }
  }, [svg]);

  return (
    <div
      ref={host}
      aria-label={ariaLabel}
      style={{
        width: size,
        height: size,
        padding: size <= 120 ? 8 : 10,
        borderRadius: size <= 120 ? 12 : 16,
        background: "#ffffff",
        flex: "none",
        boxShadow: "0 8px 24px rgba(0, 0, 0, 0.3)",
      }}
    />
  );
}

function mergePhoneSnapshot(
  prev: PhoneBridgeSnapshot | null,
  next: PhoneBridgeSnapshot,
): PhoneBridgeSnapshot {
  if (prev?.snapshot_revision != null && next.snapshot_revision != null &&
      next.snapshot_revision < prev.snapshot_revision) return prev;
  const redactedBroadcast =
    next.connection?.status === "unpaired" &&
    !next.qr_svg &&
    !next.manual_code &&
    next.otp == null;
  if (!redactedBroadcast || !prev) return next;
  return {
    ...next,
    qr_svg: prev.qr_svg,
    manual_code: prev.manual_code,
    otp: prev.otp,
  };
}

export function PhoneFeatures({
  s,
  change,
  back,
}: {
  s: Settings;
  change: Patch;
  back: () => void;
}) {
  const [snap, setSnap] = useState<PhoneBridgeSnapshot | null>(() =>
    browserPreview ? previewPhoneSnapshot : null,
  );
  const [loadError, setLoadError] = useState<string | null>(null);
  const [notice, setNotice] = useState("");
  const [busy, setBusy] = useState(false);
  const [confirmForget, setConfirmForget] = useState(false);
  const [companionInstalled, setCompanionInstalled] = useState(false);
  const [companionQrSvg, setCompanionQrSvg] = useState<string>(PREVIEW_COMPANION_QR_SVG);

  useEffect(() => {
    let live = true;
    void phoneBridgeApi.renderQr(COMPANION_DOWNLOAD_URL).then((svg) => {
      if (live && svg) setCompanionQrSvg(svg);
    });
    return () => {
      live = false;
    };
  }, []);

  const loadAndLease = useCallback(async () => {
    setLoadError(null);
    try {
      const next = s.phone_bridge_enabled
        ? await phoneBridgeApi.action("begin_pairing")
        : await phoneBridgeApi.state();
      setSnap((prev) => mergePhoneSnapshot(prev, next));
    } catch (e) {
      setLoadError(e instanceof Error ? e.message : String(e));
    }
  }, [s.phone_bridge_enabled]);

  useEffect(() => {
    let live = true;
    let off: (() => void) | undefined;
    void (async () => {
      try {
        const next = s.phone_bridge_enabled
          ? await phoneBridgeApi.action("begin_pairing")
          : await phoneBridgeApi.state();
        if (live) {
          setLoadError(null);
          setSnap((prev) => mergePhoneSnapshot(prev, next));
        }
      } catch (e) {
        if (live) setLoadError(e instanceof Error ? e.message : String(e));
      }
    })();
    void phoneBridgeApi
      .subscribe((v) => {
        if (live) setSnap((prev) => mergePhoneSnapshot(prev, v));
      })
      .then((u) => {
        if (!live) u();
        else off = u;
      })
      .catch(() => {});
    return () => {
      live = false;
      off?.();
      if (!browserPreview) {
        void phoneBridgeApi.action("stop_pairing").catch(() => {});
      }
    };
  }, [s.phone_bridge_enabled]);

  useEffect(() => {
    if (!notice) return;
    const t = setTimeout(() => setNotice(""), 3000);
    return () => clearTimeout(t);
  }, [notice]);

  async function runAction(action: string, okText?: string) {
    setBusy(true);
    try {
      const next = await phoneBridgeApi.action(action);
      setLoadError(null);
      setSnap((prev) => mergePhoneSnapshot(prev, next));
      if (okText) setNotice(okText);
    } catch (e) {
      setNotice(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  async function forgetAndPairNew() {
    setBusy(true);
    try {
      let next = await phoneBridgeApi.action("unpair");
      if (s.phone_bridge_enabled) {
        next = await phoneBridgeApi.action("begin_pairing");
        try {
          next = await phoneBridgeApi.action("generate_otp");
        } catch {
          /* OTP cooldown active; QR is still ready immediately */
        }
      }
      setLoadError(null);
      setConfirmForget(false);
      setSnap(next);
      setNotice("Phone forgotten — ready to pair a new phone.");
    } catch (e) {
      setNotice(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  async function openCompanionDownload() {
    setBusy(true);
    try {
      await phoneBridgeApi.openExternalUrl(COMPANION_DOWNLOAD_URL);
      setNotice("Opened Android Companion download page.");
    } catch (e) {
      setNotice(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  async function copyManualCode() {
    try {
      await navigator.clipboard.writeText(snap?.manual_code || "");
      setNotice("Manual pairing payload copied.");
    } catch {
      setNotice("Could not access clipboard.");
    }
  }

  async function chooseSaveFolder() {
    setBusy(true);
    try {
      const picked = await phoneBridgeApi.pickSaveFolder(false);
      if (picked) {
        if (browserPreview) {
          change({ phone_save_folder_path: picked });
        }
        setNotice(`Dedicated phone folder set to ${picked}`);
      }
    } catch (e) {
      setNotice(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  async function openSaveFolder() {
    setBusy(true);
    try {
      await phoneBridgeApi.openSaveFolder();
    } catch (e) {
      setNotice(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  const conn = snap?.connection ?? { status: "unpaired" as const };
  const transports = snap?.transports ?? {
    wifi_ready: false,
    bt_ready: false,
    usb_ready: false,
    active: "none",
  };

  const pillStyle = (active: boolean, ready: boolean): React.CSSProperties => ({
    fontSize: 11,
    fontWeight: 600,
    padding: "3px 9px",
    borderRadius: 99,
    border: active
      ? "1px solid rgba(66, 214, 156, 0.45)"
      : ready
        ? "1px solid rgba(150, 185, 255, 0.3)"
        : "1px solid rgba(255, 255, 255, 0.12)",
    background: active
      ? "rgba(66, 214, 156, 0.16)"
      : ready
        ? "rgba(150, 185, 255, 0.1)"
        : "rgba(255, 255, 255, 0.04)",
    color: active ? "#9ff7d0" : ready ? "rgba(230, 236, 250, 0.85)" : "rgba(210, 216, 232, 0.55)",
  });

  return (
    <div className="cv-index mf">
      <div className="cv-actions">
        <GlassButton onClick={back}>‹ Features</GlassButton>
      </div>

      <section className="cv-section">
        <GuestDrop />
        <div className="cv-kicker">PHONE BRIDGE / ZERO-CLOUD</div>
        <GlassToggle
          label="Phone Bridge"
          hint="Connect your Android phone over Wi-Fi, Hotspot, Bluetooth, or USB with automatic 3-tier failover."
          on={s.phone_bridge_enabled}
          change={(v) => change({ phone_bridge_enabled: v })}
        />
        <GlassToggle
          label="Phone clipboard hotkeys"
          hint={s.phone_auto_clipboard ? "Unified: Ctrl+V uses your newest Windows clipboard item. Optional Ctrl+Shift+V / Ctrl+Alt+V paste directly from the phone vault while paired." : "Separate: Ctrl+V / Win+V stay native. While paired, opt into Ctrl+Shift+V / Ctrl+Alt+V to paste phone text / screenshots. Push Selection (Ctrl+Shift+C) is separate in Power Utilities."}
          on={s.phone_clipboard_hotkeys_enabled ?? true}
          change={(v) => change({ phone_clipboard_hotkeys_enabled: v })}
        />
        <GlassToggle
          label="Unified Clipboard Sync"
          hint={s.phone_auto_clipboard ? "ON (Unified — Last Copy Wins): copies synchronize while connected. Ordinary Ctrl+V pastes the latest Windows clipboard item; phone clips can still be selected from the vault." : "OFF (Separate, default): Windows Ctrl+V / Win+V stay untouched. Use the phone vault, or its opt-in hotkeys, for phone text and screenshots."}
          on={s.phone_auto_clipboard}
          change={(v) => change({ phone_auto_clipboard: v })}
        />
        <GlassToggle
          label="Live phone notifications"
          hint="Show an expansive living-glass notification peek banner on the Notch when a phone notification arrives."
          on={s.phone_notifications_enabled}
          change={(v) => change({ phone_notifications_enabled: v })}
        />
        <GlassToggle
          label="Windows PC notifications in Notch"
          hint="Mirror Windows 11 desktop notifications into the Notch one-by-one alongside phone notifications."
          on={s.pc_notifications_enabled}
          change={(v) => change({ pc_notifications_enabled: v })}
        />
        <GlassToggle
          label="Auto-pause media on incoming call"
          hint="Automatically pause active PC media when your phone rings and resume when the call ends."
          on={s.phone_call_autopause}
          change={(v) => change({ phone_call_autopause: v })}
        />
        <GlassToggle
          label="Auto-open links sent from phone"
          hint="Open http/https links from your phone immediately in your default browser instead of showing an Open pill in the Notch."
          on={s.phone_auto_open_links}
          change={(v) => change({ phone_auto_open_links: v })}
        />
      </section>

      <section className="cv-section" data-phone-received-dest="true">
        <div className="cv-kicker">RECEIVED FILES DESTINATION</div>
        <p style={{ margin: "0 0 10px", opacity: 0.82, fontSize: 12.5, lineHeight: 1.45 }}>
          Received files always appear on your PC File Shelf.
        </p>
        <GlassToggle
          label="Also copy to a dedicated PC folder"
          hint="Automatically save an extra copy of every file received from your phone into a local folder of your choice."
          on={s.phone_save_to_folder_enabled ?? false}
          change={(v) => change({ phone_save_to_folder_enabled: v })}
        />
        {s.phone_save_to_folder_enabled && (
          <div
            data-phone-folder-controls="true"
            style={{
              marginTop: 10,
              padding: "10px 12px",
              borderRadius: 12,
              background: "rgba(255, 255, 255, 0.04)",
              border: "1px solid rgba(255, 255, 255, 0.12)",
              display: "grid",
              gap: 8,
            }}
          >
            <div style={{ display: "grid", gap: 2 }}>
              <span style={{ fontSize: 11, opacity: 0.65 }}>Dedicated PC folder</span>
              <code
                data-phone-folder-path="true"
                style={{
                  fontFamily: "'Cascadia Mono', Consolas, ui-monospace, monospace",
                  fontSize: 12,
                  opacity: s.phone_save_folder_path ? 0.94 : 0.58,
                  wordBreak: "break-all",
                }}
              >
                {s.phone_save_folder_path || "No folder selected yet"}
              </code>
            </div>
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
              <GlassButton disabled={busy} onClick={() => void chooseSaveFolder()}>
                Choose Folder…
              </GlassButton>
              <GlassButton
                disabled={busy || !s.phone_save_folder_path}
                onClick={() => void openSaveFolder()}
              >
                Open Folder
              </GlassButton>
            </div>
          </div>
        )}
      </section>

      <section className="cv-section">
        <div className="cv-kicker">PHONE CLIPBOARD VAULT &amp; HOTKEYS</div>
        <p style={{ margin: "0 0 10px", opacity: 0.78, fontSize: 12.5, lineHeight: 1.45 }}>
          Phone copies and screenshots are stored in a dedicated in-memory Phone Clipboard Vault so
          your normal Windows <b>Ctrl+V</b> stays untouched.
        </p>
        <div style={{ display: "grid", gap: 6, fontSize: 12 }}>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 10 }}>
            <span style={{ opacity: 0.85 }}>Paste latest phone clip (restore-safe)</span>
            <kbd
              style={{
                fontFamily: "'Cascadia Mono', Consolas, ui-monospace, monospace",
                fontSize: 11,
                padding: "3px 8px",
                borderRadius: 7,
                background: "rgba(255, 255, 255, 0.08)",
                border: "1px solid rgba(255, 255, 255, 0.16)",
              }}
            >
              Ctrl + Shift + V
            </kbd>
          </div>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 10 }}>
            <span style={{ opacity: 0.85 }}>Open Phone Clipboard Vault in Notch</span>
            <kbd
              style={{
                fontFamily: "'Cascadia Mono', Consolas, ui-monospace, monospace",
                fontSize: 11,
                padding: "3px 8px",
                borderRadius: 7,
                background: "rgba(255, 255, 255, 0.08)",
                border: "1px solid rgba(255, 255, 255, 0.16)",
              }}
            >
              Ctrl + Alt + V
            </kbd>
          </div>
        </div>
      </section>

      <section className="cv-section">
        <div className="cv-kicker">
          <span>PAIRING &amp; 3-TIER TRANSPORTS</span>
          <span>
            {loadError
              ? "UNAVAILABLE"
              : !snap
                ? "LOADING"
                : conn.status === "connected"
                  ? `${conn.transport.toUpperCase()} · ${conn.battery_pct == null ? "Waiting for phone…" : conn.battery_pct + "%"}`
                  : conn.status === "disconnected"
                    ? "OFFLINE"
                    : conn.status === "connecting"
                      ? "CONNECTING"
                      : "UNPAIRED"}
          </span>
        </div>

        <div style={{ display: "flex", gap: 6, flexWrap: "wrap", marginBottom: 12 }}>
          <span style={pillStyle(transports.active === "wifi", transports.wifi_ready)}>
            Wi-Fi {transports.active === "wifi" ? "Active" : transports.wifi_ready ? "Ready" : "Off"}
          </span>
          <span
            style={pillStyle(
              transports.active === "bluetooth",
              transports.bt_ready || Boolean(snap?.bt_verified),
            )}
          >
            Bluetooth{" "}
            {transports.active === "bluetooth"
              ? "Active"
              : snap?.bt_verified
                ? "Armed"
                : transports.bt_ready
                  ? "Ready"
                  : "Off"}
          </span>
          <span style={pillStyle(transports.active === "usb", transports.usb_ready)}>
            USB {transports.active === "usb" ? "Active" : transports.usb_ready ? "Ready" : "Off"}
          </span>
        </div>

        {loadError && !snap ? (
          <div style={{ display: "grid", gap: 10 }}>
            <div>
              <strong>Phone Bridge unavailable</strong>
              <p style={{ margin: "4px 0 0", opacity: 0.78, fontSize: 12.5 }}>{loadError}</p>
            </div>
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
              <GlassButton disabled={busy} onClick={() => void loadAndLease()}>
                Retry
              </GlassButton>
            </div>
          </div>
        ) : !snap ? (
          <p style={{ margin: "4px 0 0", opacity: 0.72, fontSize: 12.5 }}>
            Starting local pairing listener…
          </p>
        ) : snap.paired ? (
          <div style={{ display: "grid", gap: 10 }}>
            <div>
              <strong>{snap.paired.phone_name}</strong>
              <p style={{ margin: "4px 0 0", opacity: 0.72, fontSize: 12.5 }}>
                {conn.status === "connected"
                  ? `Connected via ${conn.transport === "wifi" ? "Wi-Fi / Hotspot" : conn.transport === "bluetooth" ? "Bluetooth RFCOMM" : "USB ADB"} · Battery ${conn.battery_pct == null ? "Waiting for phone…" : conn.battery_pct + "%"}${conn.charging ? " (Charging)" : ""}`
                  : conn.status === "disconnected"
                    ? conn.reason
                    : "Attempting Wi-Fi → Bluetooth → USB failover…"}
              </p>
            </div>
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap", alignItems: "center" }}>
              <GlassButton
                disabled={busy || !s.phone_bridge_enabled}
                onClick={() => void runAction("reconnect", "Reconnect triggered.")}
              >
                Reconnect
              </GlassButton>
              <GlassButton
                disabled={busy || !s.phone_bridge_enabled}
                onClick={() => void runAction("verify_bt", "Bluetooth backup checked.")}
              >
                Verify Bluetooth
              </GlassButton>
              {conn.status === "connected" && (
                <GlassButton
                  disabled={busy || !s.phone_bridge_enabled}
                  onClick={() =>
                    void runAction(
                      snap.ringing ? "ring_stop" : "ring_start",
                      snap.ringing ? "Stopped ringing phone." : `Ringing ${snap.paired?.phone_name ?? "phone"}…`,
                    )
                  }
                >
                  {snap.ringing ? "Stop Ringing" : "Ring My Phone"}
                </GlassButton>
              )}
              {!confirmForget ? (
                <GlassButton
                  disabled={busy}
                  onClick={() => setConfirmForget(true)}
                >
                  Forget Phone / Pair New
                </GlassButton>
              ) : (
                <div
                  role="group"
                  aria-label="Confirm forget phone"
                  style={{
                    display: "inline-flex",
                    alignItems: "center",
                    gap: 6,
                    padding: "4px 8px",
                    borderRadius: 10,
                    background: "rgba(251, 113, 133, 0.14)",
                    border: "1px solid rgba(251, 113, 133, 0.34)",
                  }}
                >
                  <span style={{ fontSize: 11.5, color: "#ffd7de" }}>
                    Forget {snap.paired.phone_name}?
                  </span>
                  <GlassButton disabled={busy} onClick={() => void forgetAndPairNew()}>
                    Confirm Forget
                  </GlassButton>
                  <GlassButton disabled={busy} onClick={() => setConfirmForget(false)}>
                    Cancel
                  </GlassButton>
                </div>
              )}
            </div>
          </div>
        ) : (
          <div style={{ display: "grid", gap: 14 }}>
            <div
              data-companion-step="1"
              style={{
                padding: companionInstalled ? "10px 14px" : "14px",
                borderRadius: 14,
                background: "rgba(255, 255, 255, 0.04)",
                border: "1px solid rgba(255, 255, 255, 0.12)",
              }}
            >
              {companionInstalled ? (
                <div
                  style={{
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                    gap: 10,
                    flexWrap: "wrap",
                  }}
                >
                  <span style={{ fontSize: 12.5, opacity: 0.8 }}>
                    <b>Step 1 · Android Companion</b> installed
                  </span>
                  <GlassButton
                    disabled={busy}
                    onClick={() => setCompanionInstalled(false)}
                  >
                    Show download QR
                  </GlassButton>
                </div>
              ) : (
                <div style={{ display: "flex", gap: 14, alignItems: "center", flexWrap: "wrap" }}>
                  <SafeQrBox
                    svg={companionQrSvg}
                    size={112}
                    ariaLabel="Android Companion download QR code"
                  />
                  <div style={{ display: "grid", gap: 8, flex: "1 1 220px" }}>
                    <div>
                      <strong>Step 1 · Get Android Companion</strong>
                      <p style={{ margin: "4px 0 0", opacity: 0.72, fontSize: 12.5 }}>
                        Scan with your phone camera or open{" "}
                        <span style={{ opacity: 0.92 }}>
                          {COMPANION_DOWNLOAD_URL.replace(/^https?:\/\//, "")}
                        </span>{" "}
                        to install the free local companion app.
                      </p>
                    </div>
                    <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                      <GlassButton
                        disabled={busy}
                        onClick={() => void openCompanionDownload()}
                      >
                        Open Download Page
                      </GlassButton>
                      <GlassButton
                        disabled={busy}
                        onClick={() => setCompanionInstalled(true)}
                      >
                        Already installed
                      </GlassButton>
                    </div>
                  </div>
                </div>
              )}
            </div>

            <div
              data-companion-step="2"
              style={{ display: "flex", gap: 18, alignItems: "center", flexWrap: "wrap" }}
            >
              <SafeQrBox svg={snap.qr_svg} size={168} />
              <div style={{ display: "grid", gap: 10, flex: "1 1 220px" }}>
                <div>
                  <strong>Step 2 · Scan QR or Enter 6-Digit Code</strong>
                  <p style={{ margin: "4px 0 0", opacity: 0.72, fontSize: 12.5 }}>
                    100% offline local QR for <b>{snap.pc_name}</b> (TCP :{snap.port}, ADB :{snap.adb_port}).
                    Supports Wi-Fi, phone Hotspot, Bluetooth RFCOMM, and USB cable.
                  </p>
                </div>
                {snap.otp?.formatted && (
                  <div
                    style={{
                      display: "inline-flex",
                      alignItems: "center",
                      gap: 10,
                      padding: "8px 12px",
                      borderRadius: 12,
                      background: "rgba(255, 255, 255, 0.06)",
                      border: "1px solid rgba(255, 255, 255, 0.14)",
                      width: "fit-content",
                    }}
                  >
                    <span style={{ fontSize: 11, opacity: 0.7 }}>6-digit code</span>
                    <strong
                      style={{
                        fontFamily: "'Cascadia Mono', Consolas, ui-monospace, monospace",
                        fontSize: 20,
                        letterSpacing: "0.14em",
                        fontVariantNumeric: "tabular-nums",
                      }}
                    >
                      {snap.otp.formatted}
                    </strong>
                  </div>
                )}
                <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                  <GlassButton
                    disabled={busy || !s.phone_bridge_enabled}
                    onClick={() =>
                      void runAction("generate_otp", "6-digit pairing code active for 120 seconds.")
                    }
                  >
                    {snap.otp ? "New 6-digit code" : "Show 6-digit code"}
                  </GlassButton>
                  <GlassButton disabled={busy} onClick={() => void copyManualCode()}>
                    Copy payload
                  </GlassButton>
                  <GlassButton
                    disabled={busy}
                    onClick={() => void runAction("regenerate_pairing", "Pairing QR rotated.")}
                  >
                    Rotate QR
                  </GlassButton>
                </div>
              </div>
            </div>
          </div>
        )}

        {notice && (
          <small role="status" style={{ display: "block", marginTop: 8, opacity: 0.85 }}>
            {notice}
          </small>
        )}
      </section>
    </div>
  );
}
