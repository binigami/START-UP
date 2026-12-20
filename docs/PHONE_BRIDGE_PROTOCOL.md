# Start Up Phone Bridge — Wire Protocol (v1)

Zero-cloud local protocol connecting **Start Up Notch (Windows PC)** and the upcoming **Start Up Android Companion** over **Wi-Fi / Phone Hotspot**, **Bluetooth RFCOMM**, or **USB Cable (ADB)**.

---

## 1. Offline QR Pairing Payload

Generated 100% locally as an offline ISO/IEC 18004 SVG QR code (no external CDNs). Encodes UTF-8 JSON:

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
- `bt_mac` is omitted when the PC has no active Bluetooth radio.
- A base64url encoding of the same JSON is offered as a manual pairing code fallback.

---

## 2. 3-Tier Automatic Transport Failover

All three transports carry the exact same framed binary/JSON stream:

| Priority | Transport | Mechanism |
|---|---|---|
| **1** | **Wi-Fi / Phone Hotspot LAN** | TCP on `0.0.0.0:47821` + UDP discovery responder on port `47821` |
| **2** | **Bluetooth RFCOMM** | Native Windows Winsock `AF_BTH` / `BTHPROTO_RFCOMM` to paired `phone_bt_mac` + SPP UUID `8f4e2a10-6c3b-4d91-9b5a-3e7c1a2b4d6f` |
| **3** | **USB Cable (ADB)** | Silent `adb forward tcp:47822 tcp:47822` (`CREATE_NO_WINDOW`) → TCP `127.0.0.1:47822` |

- **Zero idle spam:** when unpaired or `phone_bridge_enabled == false`, the PC spawns **zero** background threads or sockets.
- **Calm backoff:** when paired and all 3 transports are unreachable, the PC transitions to `Disconnected` (`"Phone disconnected — no way to reach phone"`) with per-transport status reasons and backs off `3s → 8s → 15s` (cap), wakeable immediately by **Retry / Reconnect**.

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

Every connection (inbound or outbound) **must** authenticate before any command or data is accepted:

1. Initiator sends:
   ```json
   { "type": "auth", "token": "<256-bit secret>", "device_name": "Pixel 9", "bt_mac": "11:22:33:44:55:66", "protocol_version": 1 }
   ```
2. Receiver validates `protocol_version == 1` and verifies `token` in **constant time**.
3. Receiver replies:
   - Success: `{ "type": "auth_ok", "pc_name": "DESKTOP-NAME", "protocol_version": 1 }`
   - Failure: `{ "type": "auth_error", "reason": "Invalid pairing token" }` and closes the socket immediately.

---

## 5. First-Wave Message Types (`kind = 0x01`)

| `type` | Direction | Fields |
|---|---|---|
| `heartbeat` | Phone → PC | `phone_name`, `battery_pct` (`0..=100`), `charging` (`bool`), `transport` (`"wifi" \| "bluetooth" \| "usb"`) |
| `clipboard_push` | Phone ↔ PC | `text` (UTF-8, max 256 KiB), `timestamp` (Unix seconds) |
| `notification_post` | Phone → PC | `id`, `app`, `title`, `text`, `timestamp` |
| `notification_dismiss` | PC ↔ Phone | `id` |
| `gallery_list_request` | PC → Phone | `limit` (`1..=16`) |
| `gallery_list_response` | Phone → PC | `items`: `[{ id, name, mime, width, height, timestamp, thumb_data_url }]` |
| `gallery_fetch_request` | PC → Phone | `id` |
| `gallery_fetch_response` | Phone → PC | `id`, `name`, `mime`, `data_b64` *(or binary frame `kind = 0x02` with header `{ "type": "gallery_file", "id", "name", "mime" }` + raw bytes)* |
| `unpair` | PC ↔ Phone | *(no extra fields)* |
