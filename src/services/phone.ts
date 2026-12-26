import { browserPreview } from "./tauri";
import { call, sub } from "./studio101";

export interface PhoneSettings {
  phone_bridge_enabled: boolean;
  phone_clipboard_hotkeys_enabled: boolean;
  phone_auto_clipboard: boolean;
  phone_notifications_enabled: boolean;
  pc_notifications_enabled: boolean;
  phone_call_autopause: boolean;
  phone_auto_open_links: boolean;
  phone_save_to_folder_enabled: boolean;
  phone_save_folder_path: string;
}

export const phoneDefaults: PhoneSettings = {
  phone_bridge_enabled: true,
  phone_clipboard_hotkeys_enabled: true,
  phone_auto_clipboard: false,
  phone_notifications_enabled: true,
  pc_notifications_enabled: true,
  phone_call_autopause: true,
  phone_auto_open_links: false,
  phone_save_to_folder_enabled: false,
  phone_save_folder_path: "",
};

export type PhoneTransport = "wifi" | "bluetooth" | "usb";

export type PhoneConnectionState =
  | { status: "unpaired" }
  | { status: "connecting"; attempt: number }
  | {
      status: "connected";
      transport: PhoneTransport;
      phone_name: string;
      battery_pct: number | null;
      charging: boolean;
    }
  | {
      status: "disconnected";
      reason: string;
      tried: { wifi: string; bluetooth: string; usb: string };
    };

export interface TransportReadiness {
  wifi_ready: boolean;
  bt_ready: boolean;
  usb_ready: boolean;
  active: "wifi" | "bluetooth" | "usb" | "none" | string;
}

export interface OtpChallenge {
  code: string;
  formatted: string;
  expires_at: number;
}

export interface PairedPhoneDevice {
  phone_name: string;
  phone_bt_mac?: string | null;
  last_ip?: string | null;
  paired_at: number;
}

export type PhoneClipboardEntry =
  | {
      kind: "text";
      id: string;
      text: string;
      timestamp: number;
      sensitive?: boolean;
      direction?: "from_phone" | "from_pc" | string;
    }
  | {
      kind: "image";
      id: string;
      mime: string;
      width: number;
      height: number;
      thumb_data_url: string;
      timestamp: number;
      source?: "screenshot" | "clipboard" | string;
      direction?: "from_phone" | "from_pc" | string;
    };

export interface PhoneBridgeSnapshot {
  snapshot_revision?: number;
  enabled: boolean;
  connection: PhoneConnectionState;
  transports: TransportReadiness;
  bt_verified: boolean;
  paired: PairedPhoneDevice | null;
  notifications: Array<{
    can_reply?: boolean;
    action_revision?: string | null;
    id: string;
    app: string;
    title: string;
    text: string;
    timestamp: number;
    icon_b64?: string | null;
    accent_hex?: string | null;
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
  gallery_has_more: boolean;
  pending_handoffs?: {op_id: string; url: string; title: string}[];
  ring_error?: string | null;
  last_clipboard: {
    id?: string;
    sensitive?: boolean;
    text: string;
    timestamp: number;
    direction?: "from_phone" | "from_pc" | string;
  } | null;
  phone_clipboard_history?: PhoneClipboardEntry[];
  qr_svg: string;
  manual_code: string;
  otp: OtpChallenge | null;
  pc_name: string;
  port: number;
  adb_port: number;
  ringing?: boolean;
}

export const COMPANION_DOWNLOAD_URL = "https://startupnotch.app/companion";

const PREVIEW_QR_SVG =
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 29 29" shape-rendering="crispEdges" role="img" aria-label="Phone pairing QR code">' +
  '<rect width="29" height="29" rx="2" fill="#ffffff"/>' +
  '<path fill="#0b0e16" d="M2,2h7v7h-7zM3,3v5h5v-5zM4,4h3v3h-3zM20,2h7v7h-7zM21,3v5h5v-5zM22,4h3v3h-3zM2,20h7v7h-7zM3,21v5h5v-5zM4,22h3v3h-3z' +
  'M11,2h2v2h-2zM15,2h3v1h-3zM12,5h2v2h-2zM16,5h2v3h-2zM10,8h4v2h-4zM2,11h3v2h-3zM7,11h2v3h-2zM11,11h3v3h-3zM16,11h2v2h-2zM20,11h4v2h-4z' +
  'M25,11h2v3h-2zM3,15h3v2h-3zM8,15h4v2h-4zM14,15h3v3h-3zM19,15h2v2h-2zM23,15h4v2h-4zM11,19h2v3h-2zM15,19h4v2h-4zM21,19h3v2h-3zM12,23h3v4h-3zM17,22h2v5h-2zM21,23h6v2h-6zM23,26h4v1h-4z"/>' +
  "</svg>";

export const PREVIEW_COMPANION_QR_SVG =
  '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 29 29" shape-rendering="crispEdges" role="img" aria-label="Android Companion download QR code">' +
  '<rect width="29" height="29" rx="2" fill="#ffffff"/>' +
  '<path fill="#0b0e16" d="M2,2h7v7h-7zM3,3v5h5v-5zM4,4h3v3h-3zM20,2h7v7h-7zM21,3v5h5v-5zM22,4h3v3h-3zM2,20h7v7h-7zM3,21v5h5v-5zM4,22h3v3h-3z' +
  'M11,2h3v2h-3zM16,2h2v3h-2zM11,6h2v2h-2zM14,6h4v2h-4zM10,9h3v2h-3zM15,9h3v2h-3zM2,11h4v2h-4zM8,11h2v3h-2zM12,12h4v3h-4zM18,11h3v2h-3z' +
  'M23,11h4v2h-4zM2,15h3v3h-3zM7,15h4v2h-4zM13,16h3v2h-3zM18,15h4v2h-4zM24,15h3v3h-3zM11,19h3v2h-3zM16,19h3v3h-3zM21,19h4v2h-4zM11,23h4v4h-4zM17,24h3v3h-3zM22,23h5v2h-5zM22,26h3v1h-3z"/>' +
  "</svg>";

export const previewPhoneSnapshot: PhoneBridgeSnapshot = {
  enabled: true,
  connection: { status: "unpaired" },
  transports: { wifi_ready: true, bt_ready: true, usb_ready: false, active: "none" },
  bt_verified: false,
  paired: null,
  notifications: [],
  gallery: [],
  gallery_has_more: false,
  last_clipboard: null,
  phone_clipboard_history: [],
  qr_svg: PREVIEW_QR_SVG,
  manual_code: "STARTUP-PAIR-PREVIEW",
  otp: null,
  pc_name: "This PC",
  port: 47821,
  adb_port: 47822,
  ringing: false,
};

export const phoneBridgeApi = {
  taskbarCount: () => call<number>("taskbar_phone_count"),
  async state(): Promise<PhoneBridgeSnapshot> {
    if (browserPreview) return previewPhoneSnapshot;
    return call<PhoneBridgeSnapshot>("phone_bridge_state");
  },
  async action(
    action: string,
    extra?: { id?: string; text?: string; offset?: number },
  ): Promise<PhoneBridgeSnapshot> {
    if (browserPreview) return previewPhoneSnapshot;
    return call<PhoneBridgeSnapshot>("phone_bridge_action", {
      action,
      id: extra?.id ?? null,
      text: extra?.text ?? null,
      offset: extra?.offset ?? null,
    });
  },
  async renderQr(payload: string): Promise<string> {
    if (browserPreview) return PREVIEW_COMPANION_QR_SVG;
    try {
      const svg = await call<string>("phone_bridge_qr_svg", { payload });
      return svg && svg.trim().startsWith("<svg") ? svg : PREVIEW_COMPANION_QR_SVG;
    } catch {
      return PREVIEW_COMPANION_QR_SVG;
    }
  },
  async openExternalUrl(url: string): Promise<void> {
    if (browserPreview) return;
    await call("phone_bridge_action", {
      action: "open_handoff_url",
      id: null,
      text: url,
      offset: null,
    });
  },
  async pickSaveFolder(reset = false): Promise<string | null> {
    if (browserPreview) return reset ? "" : "D:\\FromPhone";
    return call<string | null>("phone_pick_save_folder", { reset });
  },
  async openSaveFolder(): Promise<void> {
    if (browserPreview) return;
    await call("phone_open_save_folder");
  },
  subscribe(cb: (snap: PhoneBridgeSnapshot) => void): Promise<() => void> {
    if (browserPreview) return Promise.resolve(() => {});
    return sub<PhoneBridgeSnapshot>("phone:updated", cb);
  },
};
