import { browserPreview } from "./tauri";
import { call, sub } from "./studio101";

export interface PhoneSettings {
  phone_bridge_enabled: boolean;
  phone_auto_clipboard: boolean;
  phone_notifications_enabled: boolean;
}

export const phoneDefaults: PhoneSettings = {
  phone_bridge_enabled: true,
  phone_auto_clipboard: false,
  phone_notifications_enabled: true,
};

export type PhoneTransport = "wifi" | "bluetooth" | "usb";

export type PhoneConnectionState =
  | { status: "unpaired" }
  | { status: "connecting"; attempt: number }
  | {
      status: "connected";
      transport: PhoneTransport;
      phone_name: string;
      battery_pct: number;
      charging: boolean;
    }
  | {
      status: "disconnected";
      reason: string;
      tried: { wifi: string; bluetooth: string; usb: string };
    };

export interface PairedPhoneDevice {
  phone_name: string;
  phone_bt_mac?: string | null;
  last_ip?: string | null;
  paired_at: number;
}

export interface PhoneBridgeSnapshot {
  enabled: boolean;
  connection: PhoneConnectionState;
  paired: PairedPhoneDevice | null;
  notifications: Array<{
    id: string;
    app: string;
    title: string;
    text: string;
    timestamp: number;
  }>;
  gallery: Array<{
    id: string;
    name: string;
    mime: string;
    width: number;
    height: number;
    timestamp: number;
    thumb_data_url: string;
  }>;
  last_clipboard: { text: string; timestamp: number } | null;
  qr_svg: string;
  manual_code: string;
  pc_name: string;
  port: number;
  adb_port: number;
}

const PREVIEW_QR_SVG =
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 29 29" shape-rendering="crispEdges" role="img" aria-label="Phone pairing QR code">' +
  '<rect width="29" height="29" rx="2" fill="#ffffff"/>' +
  '<path fill="#0b0e16" d="M2,2h7v7h-7zM3,3v5h5v-5zM4,4h3v3h-3zM20,2h7v7h-7zM21,3v5h5v-5zM22,4h3v3h-3zM2,20h7v7h-7zM3,21v5h5v-5zM4,22h3v3h-3z' +
  'M11,2h2v2h-2zM15,2h3v1h-3zM12,5h2v2h-2zM16,5h2v3h-2zM10,8h4v2h-4zM2,11h3v2h-3zM7,11h2v3h-2zM11,11h3v3h-3zM16,11h2v2h-2zM20,11h4v2h-4z' +
  'M25,11h2v3h-2zM3,15h3v2h-3zM8,15h4v2h-4zM14,15h3v3h-3zM19,15h2v2h-2zM23,15h4v2h-4zM11,19h2v3h-2zM15,19h4v2h-4zM21,19h3v2h-3zM12,23h3v4h-3zM17,22h2v5h-2zM21,23h6v2h-6zM23,26h4v1h-4z"/>' +
  "</svg>";

export const previewPhoneSnapshot: PhoneBridgeSnapshot = {
  enabled: true,
  connection: { status: "unpaired" },
  paired: null,
  notifications: [],
  gallery: [],
  last_clipboard: null,
  qr_svg: PREVIEW_QR_SVG,
  manual_code: "STARTUP-PAIR-PREVIEW",
  pc_name: "This PC",
  port: 47821,
  adb_port: 47822,
};

export const phoneBridgeApi = {
  async state(): Promise<PhoneBridgeSnapshot> {
    if (browserPreview) return previewPhoneSnapshot;
    return call<PhoneBridgeSnapshot>("phone_bridge_state");
  },
  async action(
    action: string,
    extra?: { id?: string; text?: string },
  ): Promise<PhoneBridgeSnapshot> {
    if (browserPreview) return previewPhoneSnapshot;
    return call<PhoneBridgeSnapshot>("phone_bridge_action", {
      action,
      id: extra?.id ?? null,
      text: extra?.text ?? null,
    });
  },
  subscribe(cb: (snap: PhoneBridgeSnapshot) => void): Promise<() => void> {
    if (browserPreview) return Promise.resolve(() => {});
    return sub<PhoneBridgeSnapshot>("phone:updated", cb);
  },
};
