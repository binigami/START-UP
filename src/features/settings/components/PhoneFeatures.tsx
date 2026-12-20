import { useEffect, useRef, useState } from "react";
import type { Patch, Settings } from "../types";
import {
  phoneBridgeApi,
  previewPhoneSnapshot,
  type PhoneBridgeSnapshot,
} from "../../../services/phone";
import { GlassButton, GlassToggle } from "./Glass";
import "./media.css";

function SafeQrBox({ svg }: { svg: string }) {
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
      aria-label="Offline pairing QR code"
      style={{
        width: 132,
        height: 132,
        padding: 8,
        borderRadius: 14,
        background: "#ffffff",
        flex: "none",
        boxShadow: "0 4px 16px rgba(0, 0, 0, 0.25)",
      }}
    />
  );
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
  const [snap, setSnap] = useState<PhoneBridgeSnapshot>(previewPhoneSnapshot);
  const [notice, setNotice] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let live = true;
    let off: (() => void) | undefined;
    void phoneBridgeApi
      .state()
      .then((v) => {
        if (live) setSnap(v);
      })
      .catch(() => {});
    void phoneBridgeApi
      .subscribe((v) => {
        if (live) setSnap(v);
      })
      .then((u) => {
        if (!live) u();
        else off = u;
      })
      .catch(() => {});
    return () => {
      live = false;
      off?.();
    };
  }, []);

  useEffect(() => {
    if (!notice) return;
    const t = setTimeout(() => setNotice(""), 3000);
    return () => clearTimeout(t);
  }, [notice]);

  async function runAction(action: string, okText?: string) {
    setBusy(true);
    try {
      const next = await phoneBridgeApi.action(action);
      setSnap(next);
      if (okText) setNotice(okText);
    } catch (e) {
      setNotice(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  async function copyManualCode() {
    try {
      await navigator.clipboard.writeText(snap.manual_code || "");
      setNotice("Manual pairing code copied.");
    } catch {
      setNotice("Could not access clipboard.");
    }
  }

  const conn = snap.connection;

  return (
    <div className="cv-index mf">
      <div className="cv-actions">
        <GlassButton onClick={back}>‹ Features</GlassButton>
      </div>

      <section className="cv-section">
        <div className="cv-kicker">PHONE BRIDGE / ZERO-CLOUD</div>
        <GlassToggle
          label="Phone Bridge"
          hint="Connect your Android phone over Wi-Fi, Hotspot, Bluetooth, or USB with automatic 3-tier failover."
          on={s.phone_bridge_enabled}
          change={(v) => change({ phone_bridge_enabled: v })}
        />
        <GlassToggle
          label="Auto-copy phone clipboard"
          hint="Automatically copy incoming text snippets from your paired phone to the Windows clipboard."
          on={s.phone_auto_clipboard}
          change={(v) => change({ phone_auto_clipboard: v })}
        />
        <GlassToggle
          label="Live phone notifications"
          hint="Show a sleek translucent peek banner on the Notch when a phone notification arrives."
          on={s.phone_notifications_enabled}
          change={(v) => change({ phone_notifications_enabled: v })}
        />
      </section>

      <section className="cv-section">
        <div className="cv-kicker">
          <span>PAIRING &amp; DEVICE</span>
          <span>
            {conn.status === "connected"
              ? `${conn.transport.toUpperCase()} · ${conn.battery_pct}%`
              : conn.status === "disconnected"
                ? "OFFLINE"
                : conn.status === "connecting"
                  ? "CONNECTING"
                  : "UNPAIRED"}
          </span>
        </div>

        {snap.paired ? (
          <div style={{ display: "grid", gap: 10 }}>
            <div>
              <strong>{snap.paired.phone_name}</strong>
              <p style={{ margin: "4px 0 0", opacity: 0.72, fontSize: 12.5 }}>
                {conn.status === "connected"
                  ? `Connected via ${conn.transport === "wifi" ? "Wi-Fi / Hotspot" : conn.transport === "bluetooth" ? "Bluetooth RFCOMM" : "USB ADB"} · Battery ${conn.battery_pct}%${conn.charging ? " (Charging)" : ""}`
                  : conn.status === "disconnected"
                    ? conn.reason
                    : "Attempting Wi-Fi → Bluetooth → USB failover…"}
              </p>
            </div>
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
              <GlassButton
                disabled={busy || !s.phone_bridge_enabled}
                onClick={() => void runAction("reconnect", "Reconnect triggered.")}
              >
                Reconnect
              </GlassButton>
              <GlassButton
                disabled={busy}
                onClick={() => void runAction("unpair", "Phone unpaired and pairing token rotated.")}
              >
                Unpair phone
              </GlassButton>
            </div>
          </div>
        ) : (
          <div style={{ display: "flex", gap: 16, alignItems: "center", flexWrap: "wrap" }}>
            <SafeQrBox svg={snap.qr_svg} />
            <div style={{ display: "grid", gap: 8, flex: "1 1 200px" }}>
              <div>
                <strong>Scan with Start Up Companion</strong>
                <p style={{ margin: "4px 0 0", opacity: 0.72, fontSize: 12.5 }}>
                  100% offline local QR for <b>{snap.pc_name}</b> (TCP :{snap.port}, ADB :{snap.adb_port}).
                  Supports same Wi-Fi, phone Hotspot, Bluetooth RFCOMM, and USB cable.
                </p>
              </div>
              <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                <GlassButton disabled={busy} onClick={() => void copyManualCode()}>
                  Copy manual code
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
