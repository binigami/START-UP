# Start Up Phone Bridge — Wire Protocol (v1)

Zero-cloud local protocol connecting **Start Up Notch (Windows PC)** and the **Start Up Android Companion** over **Wi-Fi / Phone Hotspot**, **Bluetooth RFCOMM**, or **USB Cable (ADB)**.

---

## 1. Offline QR Pairing Payload & Manual 6-Digit OTP

### A. Offline QR Code (ISO/IEC 18004 SVG)
Generated 100% locally (no external CDNs). Encodes UTF-8 JSON:

```json
{
  "v": 1,
  "pc_name": "DESKTOP-NAME",
  "ips": ["192.168.1.42", "192.168.43.10"],
  "port": 47821,
  "bt_mac": "AA:BB:CC:DD:EE:FF",
  "bt_uuid": "8f4e2a10-6c3b-4d91-9b5a-3e7c1a2b4d6f",
  "token": "<base64url 256-bit shared secret>",
  "adb_port": 47822
}
```

- `token` is a persistent 256-bit secret stored in `<app_config_dir>/phone_bridge.json` and **never logged**.
- Rotating the QR or unpairing immediately rotates `token`.
- `bt_mac` is the PC's real local Windows Bluetooth radio MAC (omitted when no Bluetooth radio is present).
- A base64url encoding of the same JSON is offered as a copyable fallback payload.

### B. Manual 6-Digit OTP Pairing (Zero Camera Required)
When the user clicks **Show Code** on the PC, the PC generates a fresh 6-digit numeric OTP (e.g. `482 916`, valid **120 seconds**) and listens on TCP `:47821`, UDP `:47821`, and Windows Bluetooth RFCOMM (SPP UUID `8f4e2a10-6c3b-4d91-9b5a-3e7c1a2b4d6f`).

1. Phone connects over LAN/Hotspot TCP, Bluetooth RFCOMM, or USB ADB and sends an unauthenticated first frame:
   ```json
   {
     "type": "pair_otp_request",
     "otp": "482916",
     "phone_name": "Pixel 6a",
     "bt_mac": "11:22:33:44:55:66"
   }
   ```
   *(Spaces/hyphens in `otp` are stripped; `bt_mac` is optional.)*
2. PC validates `otp` in **constant time**, checks expiry (`<= 120s`), and enforces a strict maximum of **5 failed attempts** per OTP challenge. On the 5th failure, the challenge is invalidated immediately and a **15-second cooldown** is applied before a new OTP can be generated. Both 256-bit tokens and 6-digit OTPs are generated via Windows OS CSPRNG (`BCryptGenRandom` with rejection sampling for unbiased 6-digit codes).
3. PC replies:
   - Success (consumes OTP, saves paired device, and **immediately promotes the same socket to an authenticated session**):
     ```json
     {
       "type": "pair_otp_response",
       "ok": true,
       "token": "<base64url 256-bit shared secret>",
       "pc_name": "DESKTOP-NAME",
       "bt_mac": "AA:BB:CC:DD:EE:FF",
       "bt_uuid": "8f4e2a10-6c3b-4d91-9b5a-3e7c1a2b4d6f",
       "port": 47821,
       "adb_port": 47822
     }
     ```
   - Failure (closes socket immediately):
     ```json
     { "type": "pair_otp_response", "ok": false, "reason": "Invalid or expired 6-digit code" }
     ```

---

## 2. 3-Tier Automatic Transport Failover & Liveness Contract

All three transports carry the exact same length-prefixed binary/JSON stream:

| Priority | Transport | Connect Budget | Mechanism |
|---|---|---|---|
| **1** | **Wi-Fi / Phone Hotspot LAN** | **2.5 s** | TCP on `0.0.0.0:47821` + UDP discovery responder on port `47821` |
| **2** | **Bluetooth RFCOMM** | **3.0 s** | **Both directions supported:** PC runs a local Windows `AF_BTH` / `BTHPROTO_RFCOMM` server registered in SDP under SPP UUID `8f4e2a10-6c3b-4d91-9b5a-3e7c1a2b4d6f` (so Android can connect directly to PC's `bt_mac` even when Android hides its own MAC), **and** PC attempts outbound RFCOMM using paired `phone_bt_mac` or Windows bonded-device name match |
| **3** | **USB Cable (ADB)** | **2.5 s** | Silent `adb forward tcp:47822 tcp:47822` (`CREATE_NO_WINDOW`) → TCP `127.0.0.1:47822` |

- **Total failover budget:** `2.5s + 3.0s + 2.5s = 8.0s` (strictly `< 10s`).
- **Active liveness (kills half-open sockets):**
  - Both TCP and RFCOMM sockets use explicit **2 s** read/write timeouts with a **stateful incremental `FrameReader`** that preserves partial frame bytes across mid-frame timeouts (never restarting from byte 0).
  - Healthy slow transfers (e.g. Bluetooth RFCOMM gallery downloads taking `> 7s`) refresh liveness on every received byte chunk while still allowing control `ping`/`pong` frames to flow.
  - PC sends `{ "type": "ping", "ts": <unix_secs> }` every **3 seconds**.
  - Peer must respond with `{ "type": "pong", "ts": <same_ts> }` (and vice versa: PC replies `pong` to any incoming `ping`).
  - If **7 seconds** elapse without any incoming bytes/frame/`pong`, OR any read/write returns an error/EOF, the PC **immediately** closes the socket, clears active transport & live battery, and enters bounded backoff failover (`3s → 8s → 15s`, wakeable immediately by **Reconnect**).
  - USB ADB transport enumerates physical USB device serials (ignoring emulators and wireless ADB), targets `-s <serial>`, and removes owned `adb forward` rules on disconnect/shutdown.
  - QR/UDP advertised IPv4s exclude loopback, link-local (`169.254.x.x`), and virtual adapters (WSL, Hyper-V, vEthernet, Docker, VPN/TAP/TUN), ranking physical Wi-Fi/Hotspot IPv4s first.
- **Disconnect honesty:** if all 3 tiers fail, the PC immediately transitions to `Disconnected { reason: "Phone disconnected — no way to reach phone", tried: { wifi, bluetooth, usb } }` with zero stale battery/connected badges, and backs off `3s → 8s → 15s` (cap), wakeable immediately by **Reconnect**.
- **Transport readiness flags:** state snapshots expose `transports: { wifi_ready, bt_ready, usb_ready, active }` so both sides can confirm Wi-Fi + Bluetooth backup readiness up front.
- **Zero idle spam:** when unpaired (and not actively pairing) or `phone_bridge_enabled == false`, the PC spawns **zero** background threads or sockets.

### UDP LAN / Hotspot Discovery Beacon
- Phone broadcasts UDP packet `STARTUP_DISCOVER_V1` (exact ASCII bytes) to port `47821`.
- PC replies with UTF-8 JSON (never including `token`):
  ```json
  { "v": 1, "pc_name": "DESKTOP-NAME", "device_id": "a1b2c3d4e5f67890", "port": 47821 }
  ```

---

## 3. Binary / JSON Wire Framing

Every message on the stream is length-prefixed in **big-endian**:

```
+-------------------+-------------+------------------------------------+
| total_len (u32BE) | kind (u8)   | payload (total_len - 1 bytes)      |
+-------------------+-------------+------------------------------------+
```

- `kind = 0x01` (**JSON frame**, max `512 KiB`): `payload` is UTF-8 JSON with `"type"` discriminator (`snake_case`).
- `kind = 0x02` (**Binary frame**, max `16 MiB`): `payload` is `[header_len (u32BE)][header_json (UTF-8)][raw_bytes]`.

---

## 4. Authentication Handshake (Mandatory First Frame)

Every reconnect (inbound or outbound) **must** authenticate before any command or data is accepted (unless starting a fresh `pair_otp_request` while PC OTP pairing is open):

1. Initiator sends:
   ```json
   { "type": "auth", "token": "<256-bit secret>", "device_name": "Pixel 6a", "bt_mac": "11:22:33:44:55:66", "protocol_version": 1 }
   ```
2. Receiver validates `protocol_version == 1` and verifies `token` in **constant time**.
3. Receiver replies:
   - Success: `{ "type": "auth_ok", "pc_name": "DESKTOP-NAME", "protocol_version": 1 }`
   - Failure: `{ "type": "auth_error", "reason": "Invalid pairing token" }` and closes the socket immediately.

---

## 5. Message Types (`kind = 0x01`)

| `type` | Direction | Fields |
|---|---|---|
| `ping` | PC ↔ Phone | `ts` (Unix seconds). Sent every **3 s** on active links. |
| `pong` | PC ↔ Phone | `ts` (echoed Unix seconds). Missing frames for **7 s** triggers immediate failover. |
| `verify_bt_request` | PC ↔ Phone | *(no extra fields)* — probes whether Bluetooth RFCOMM backup is armed. |
| `verify_bt_response` | PC ↔ Phone | `bt_ready` (`bool`), `pc_bt_mac` *(optional string)* |
| `heartbeat` | Phone → PC | `phone_name`, `battery_pct` (`0..=100`), `charging` (`bool`), `transport` (`"wifi" \| "bluetooth" \| "usb"`) |
| `clipboard_push` | Phone ↔ PC | `text` (UTF-8, max 256 KiB enforced before queueing), `timestamp` (Unix seconds), `op_id` *(optional unique request ID echoed in `clipboard_ack`)*. Stored in the PC's separate **Phone Clipboard Vault** (`phone_clipboard_history`, max 20 items / 32 MiB total RAM); overwrites Windows `Ctrl+V` only when `phone_auto_clipboard == true` (default `false`). |
| `clipboard_image` *(binary `kind = 0x02`)* | Phone → PC | JSON header `{ "type": "clipboard_image", "op_id", "mime", "width", "height", "timestamp", "source": "screenshot" \| "clipboard" }` + raw PNG/JPEG bytes (validated PNG/JPEG magic bytes + strict `<= 12 MiB` size cap). Stored in `phone_clipboard_history` with a generated JPEG thumbnail; PC replies with `clipboard_ack { ok, op_id, status: "stored_only" \| "copied" \| "write_failed" \| "rejected", timestamp }`. |
| `clipboard_ack` | Phone ↔ PC | `ok` (`bool`), `timestamp` (Unix seconds), `op_id` *(optional echoed ID)*, `status` *(optional `"copied" \| "stored_only" \| "write_failed" \| "rejected"`)*, `preview` *(optional short string)* |
| `notification_post` | Phone → PC | `id` *(preserved verbatim — never truncated)*, `app`, `title`, `text`, `timestamp`, `icon_b64` *(optional PNG/WebP data URL `<= 24 KiB`, CSP safe)*, `accent_hex` *(optional `#RRGGBB` app brand tint)* |
| `notification_dismiss` | PC ↔ Phone | `id` |
| `gallery_list_request` | PC → Phone | `offset` (`u32`, default `0`), `limit` (`u32`, default `24`) |
| `gallery_list_response` | Phone → PC | `items`: `[{ id, name, mime, width, height, timestamp, thumb_data_url }]`, `has_more` (`bool`), `offset` (`u32`) |
| `gallery_fetch_request` | PC → Phone | `id` *(tracked per active session generation; unsolicited/stale replies are rejected)* |
| `gallery_fetch_response` | Phone → PC | `id`, `name`, `mime`, `data_b64` *(or binary frame `kind = 0x02` with header `{ "type": "gallery_file", "id", "name", "mime" }` + raw bytes; validated by image magic bytes + 16 MiB cap, written no-clobber, rolled back if Shelf registration fails)* |
| `unpair` | PC ↔ Phone | *(no extra fields — flushed best-effort before closing, clears paired device, clipboard, notifications, gallery, and rotates token)* |

### PC UI Events (Tauri Internal)
- `phone:updated`: routine status snapshot with pairing secrets (`qr_svg`, `manual_code`, `otp`) **always redacted**; skipped on unchanged steady 3s heartbeats. Includes `phone_clipboard_history` metadata (raw image bytes omitted via `#[serde(skip)]`, thumbnails sent as CSP-safe `data:image/jpeg;base64,...`).
- `notch:notification`: unified notification payload `{ id, source: "pc" | "phone", app, title, text, timestamp, icon_b64?, accent_hex? }` consumed by the Notch FIFO peek queue.
- `phone:toast`: compact Notch confirmation toast (e.g. `"Pasted from <phone>"` after restore-safe `Ctrl+Shift+V` paste).
- `phone:open_clipboard_vault`: triggered by `Ctrl+Alt+V` global hotkey to expand the Notch directly into the Phone Clipboard Vault sub-tab.
- `phone:gallery_save_result`: `{ "id": "<photo_id>", "ok": true | false, "reason"?: "<string>" }` emitted **only** after durable no-clobber write + File Shelf registration completes (or fails/rolls back).
