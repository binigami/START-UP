# Start Up Phone Bridge — Wire Protocol (v2 — Authenticated AES-256-GCM)

Zero-cloud local protocol connecting **Start Up Notch (Windows PC)** and the **Start Up Android Companion** over **Wi-Fi / Phone Hotspot**, **Bluetooth RFCOMM**, or **USB Cable (ADB)**.

---

## 1. Offline QR Pairing Payload & Zero-IP 6-Digit OTP

### A. Offline QR Code (ISO/IEC 18004 SVG)
Generated 100% locally (no external CDNs). Encodes UTF-8 JSON:

```json
{
  "v": 2,
  "pc_name": "DESKTOP-NAME",
  "ips": ["192.168.1.42", "192.168.43.10"],
  "port": 47821,
  "bt_mac": "AA:BB:CC:DD:EE:FF",
  "bt_uuid": "8f4e2a10-6c3b-4d91-9b5a-3e7c1a2b4d6f",
  "token": "<base64url 256-bit shared secret>",
  "adb_port": 47822
}
```

- `token` is a persistent 256-bit secret sealed at rest in `<app_config_dir>/phone_bridge.json` using **Windows DPAPI** (`CryptProtectData` with `CRYPTPROTECT_LOCAL_MACHINE` OFF — current-user scoped, stored under `token_dpapi`) and **never logged**. Legacy plaintext `token` configs are transparently migrated to DPAPI on first load.
- Rotating the QR or unpairing immediately rotates `token`.
- `bt_mac` is the PC's real local Windows Bluetooth radio MAC (omitted when no Bluetooth radio is present).
- A base64url encoding of the same JSON is offered as a copyable fallback payload.

### B. Zero-IP 6-Digit OTP Pairing (Wi-Fi Auto-Discover + Bluetooth RFCOMM OTP)
When the user clicks **Show Code** on the PC, the PC generates a fresh 6-digit numeric OTP (e.g. `482 916`, valid **120 seconds**) via Windows OS CSPRNG (`BCryptGenRandom` with rejection sampling) and listens on:
- TCP `:47821` (Wi-Fi / Hotspot)
- UDP `:47821` (Zero-IP auto-discovery beacon)
- Windows Bluetooth RFCOMM (`AF_BTH` / `BTHPROTO_RFCOMM`, SPP UUID `8f4e2a10-6c3b-4d91-9b5a-3e7c1a2b4d6f`) — allows pairing over Bluetooth alone when Wi-Fi is off.

1. Phone discovers PC automatically over UDP (`STARTUP_DISCOVER_V1`) or connects directly to PC's Bluetooth RFCOMM SDP service, generates a fresh 32-byte `phone_nonce`, and sends cleartext `pair_otp_request`:
   ```json
   {
     "type": "pair_otp_request",
     "otp": "482916",
     "phone_name": "Pixel 6a",
     "device_id": "android-pixel-6a",
     "bt_mac": "11:22:33:44:55:66",
     "phone_nonce_b64": "<base64url-nopad 32 random bytes>"
   }
   ```
   *(Spaces/hyphens in `otp` are stripped; `device_id` and `bt_mac` are optional.)*
2. PC validates `otp` in **constant time**, checks expiry (`<= 120s`), and enforces a strict maximum of **5 failed attempts** per OTP challenge. On the 5th failure, the challenge is invalidated immediately and a **15-second cooldown** is applied before a new OTP can be generated.
3. On success, PC generates a fresh 32-byte `pc_nonce` and encrypts the newly issued pairing `token` using a one-time AES-256-GCM key derived from the 6-digit OTP:
   - `otp_key = HKDF-SHA256(salt = phone_nonce || pc_nonce, ikm = clean_6_digit_otp_utf8, info = "startup-otp-v2", out_len = 32)`
   - `nonce = [0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]` (`DIR_OTP_GRANT = 0x03`, counter `0`)
   - `aad = b"startup-otp-grant-v2"`
   - `encrypted_token_b64 = base64url_nopad(AES-256-GCM-Encrypt(otp_key, nonce, aad, token_utf8) || tag_16)`
4. PC replies (never transmitting `token` in cleartext):
   - Success (consumes OTP, saves paired device, and **immediately promotes the same socket to AES-256-GCM v2 session mode** using `derive_session_keys(token, phone_nonce, pc_nonce)`):
     ```json
     {
       "type": "pair_otp_response",
       "ok": true,
       "pc_nonce_b64": "<base64url-nopad 32 random bytes>",
       "encrypted_token_b64": "<base64url-nopad ciphertext || tag_16>",
       "pc_name": "DESKTOP-NAME",
       "device_id": "a1b2c3d4e5f67890",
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

All three transports carry the exact same v2 handshake and AES-256-GCM encrypted framing:

| Priority | Transport | Connect Budget | Mechanism |
|---|---|---|---|
| **1** | **Wi-Fi / Phone Hotspot LAN** | **2.5 s** | TCP on `0.0.0.0:47821` + UDP v2 discovery responder on port `47821` |
| **2** | **Bluetooth RFCOMM** | **3.0 s** | **Both directions supported:** PC runs a local Windows `AF_BTH` / `BTHPROTO_RFCOMM` server registered in SDP under SPP UUID `8f4e2a10-6c3b-4d91-9b5a-3e7c1a2b4d6f` (accepting both paired reconnects and 6-digit OTP pairing), **and** PC attempts outbound RFCOMM using paired `phone_bt_mac` or Windows bonded-device name match |
| **3** | **USB Cable (ADB)** | **2.5 s** | Silent `adb forward tcp:47822 tcp:47822` (`CREATE_NO_WINDOW`, validated local non-reparse `adb.exe`) → TCP `127.0.0.1:47822` |

- **Total failover budget:** `2.5s + 3.0s + 2.5s = 8.0s` (strictly `< 10s`).
- **Active liveness (kills half-open sockets):**
  - Both TCP and RFCOMM sockets use explicit **2 s** read/write timeouts with a **stateful incremental `EncryptedFrameReader`** that preserves partial encrypted frame bytes across mid-frame timeouts.
  - PC sends encrypted `{ "type": "ping", "ts": <unix_secs> }` every **3 seconds**; missing incoming bytes/frame/`pong` for **7 seconds** immediately closes the socket and triggers failover (`3s → 8s → 15s` cap).
- **Zero idle spam:** when unpaired (and no pairing lease is active) or `phone_bridge_enabled == false`, the PC spawns **zero** background threads or sockets.

### UDP LAN / Hotspot Discovery Beacon (v2)
- Phone broadcasts UDP packet `STARTUP_DISCOVER_V1` (exact ASCII bytes) to port `47821`.
- Whenever a pairing lease (`notch` or `settings`) is active OR a phone is paired, PC replies with UTF-8 JSON (never including `token`):
  ```json
  {
    "v": 2,
    "pc_name": "DESKTOP-NAME",
    "device_id": "a1b2c3d4e5f67890",
    "port": 47821,
    "bt_mac": "AA:BB:CC:DD:EE:FF",
    "pairing_active": true
  }
  ```

---

## 3. Protocol v2 Mutual Challenge-Response Handshake

The reusable 256-bit `shared_token` is **never transmitted over the wire**. There is **zero silent fallback to plaintext v1**; any `v != 2` or legacy `auth` frame is rejected immediately.

Pre-encryption handshake frames use cleartext length-prefixed framing:
`[total_len (u32BE)][kind = 0x01][utf8_json]`.

1. **Hello Exchange:**
   - Initiator sends:
     ```json
     {
       "type": "hello",
       "v": 2,
       "device_id": "<device_id>",
       "device_name": "<device_name>",
       "bt_mac": "<optional AA:BB:CC:DD:EE:FF>",
       "nonce_b64": "<base64url-nopad 32 random bytes>"
     }
     ```
   - Responder validates `v == 2` and 32-byte `nonce_b64`, then replies with its own `hello` containing a fresh 32-byte random `nonce_b64`.
   - Roles are fixed regardless of who opened the socket: **Phone = client (`c2s`)**, **PC = server (`s2c`)**.
2. **HKDF-SHA256 Key Derivation (RFC 5869):**
   - `salt = phone_nonce (32B) || pc_nonce (32B)` (64 bytes)
   - `ikm = shared_token_utf8_bytes`
   - `info = b"startup-bridge-v2"`
   - `okm = HKDF-SHA256(salt, ikm, info, 96)`:
     - `auth_key = okm[0..32]`
     - `c2s_key  = okm[32..64]` (Phone → PC)
     - `s2c_key  = okm[64..96]` (PC → Phone)
3. **Mutual Auth Proof (HMAC-SHA256):**
   - `phone_mac = HMAC-SHA256(auth_key, b"phone" || phone_nonce || pc_nonce || phone_device_id_utf8)`
   - `pc_mac    = HMAC-SHA256(auth_key, b"pc"    || phone_nonce || pc_nonce || pc_device_id_utf8)`
   - Initiator sends `{ "type": "auth_proof", "mac_b64": "<base64url-nopad 32B>" }`.
   - Responder verifies initiator's MAC in constant time (sending `auth_error` and closing on mismatch), then sends its own `auth_proof`.
   - Initiator verifies responder's MAC in constant time (closing on mismatch).

---

## 4. Encrypted Wire Framing (AES-256-GCM)

Every frame after mutual `auth_proof` (or after `pair_otp_response { ok: true }`) is encrypted with **AES-256-GCM**:

```
+-------------------+-----------------------------------+-------------------+
| enc_len (u32BE)   | ciphertext (len = enc_len - 16)   | gcm_tag (16 B)    |
+-------------------+-----------------------------------+-------------------+
```

- **Inner plaintext:**
  - JSON (`kind = 0x01`, max `512 KiB`): `[0x01][utf8_json_bytes]`
  - Binary (`kind = 0x02`, max `16 MiB`): `[0x02][header_len (u32BE)][header_json (UTF-8)][raw_bytes]`
- **Direction byte:**
  - `0x01` (`DIR_C2S`) for Phone → PC (uses `c2s_key`)
  - `0x02` (`DIR_S2C`) for PC → Phone (uses `s2c_key`)
- **12-byte Nonce:** `[direction_byte, 0x00, 0x00, 0x00, u64_be_counter]`
  - Counter starts at `0` per direction and increments strictly by `1` per frame.
- **5-byte AAD:** `[enc_len_be[0..4], direction_byte]`
- Any authentication tag mismatch, counter desync, replay, or out-of-bounds length immediately terminates the session.

---

## 5. Golden Byte-Level Test Vectors (Rust ↔ Kotlin Parity)

Both Rust (`phone_bridge::session_crypto::tests::golden_v2_session_crypto_vectors`) and Android Kotlin JUnit tests verify these exact bytes:

- **Inputs:**
  - `shared_token` (UTF-8): `"StartUpBridgeV2GoldenToken_0123456789abcdef"`
  - `phone_nonce` (32 B hex): `000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f`
  - `pc_nonce` (32 B hex): `a0a1a2a3a4a5a6a7a8a9aaabacadaeafb0b1b2b3b4b5b6b7b8b9babbbcbdbebf`
  - `phone_device_id` (UTF-8): `"android-pixel-9"`
  - `pc_device_id` (UTF-8): `"pc-studio-01"`
  - `clean_otp` (UTF-8): `"482916"`
- **Derived Session Keys (`HKDF-SHA256`, `info = "startup-bridge-v2"`):**
  - `auth_key`: `e144b1597a7ac12787e4d767f34f65204a5e7a7c6b873dcae29599694032a88b`
  - `c2s_key`:  `c2d5af98e846c0c665bacbe4c76b1837ed5eed1588075f5979a8aa410c16ae49`
  - `s2c_key`:  `54027271e672595e516a052d3dd8b014569aef052604e8a491145cc9d90c9b62`
- **Mutual HMAC-SHA256 Auth Proofs:**
  - `phone_proof`: `0fdae8e7e710bcbcb0e985837af6a0909b78c13672e9e99efea87d5e5c398625`
  - `pc_proof`:    `79383038dd2f971606eada5935bfed3b94d1220488cb1e1af9ee7f4059198989`
- **Encrypted C2S Frame #0 (`counter = 0`, `dir = 0x01`, inner plaintext = `[0x01] || b"{\"type\":\"ping\",\"ts\":1700000000}"`):**
  - `enc_len`: `0x00000030` (48 bytes = 32B ciphertext + 16B tag)
  - `aad` (5 B hex): `0000003001`
  - Full wire bytes (52 B hex): `000000302947f00304767fbc2686f86db2369aaf485aad5a4732dd6a9d87942ec5d303022b386f020765f4b220084fefe988ff34`
- **Encrypted OTP Token Handoff (`HKDF-SHA256`, `info = "startup-otp-v2"`, `aad = "startup-otp-grant-v2"`):**
  - `otp_key`: `2c0462a06d20446be5e5eef6c9adf87de361ca15a3636b18ff56d37d7d657df1`
  - `encrypted_token_b64`: `_tIytJsduR0oyJEysYkmM5dAgHTPXi-_6tg1vYc9mzxd3FKQZ_hHvROjNMYv3TA6_Rh08zCtwOIGcGI`

---

## 6. Message Types (`kind = 0x01` & `kind = 0x02`)

| `type` | Direction | Fields |
|---|---|---|
| `hello` | PC ↔ Phone | `v` (`2`), `device_id`, `device_name`, `bt_mac?`, `nonce_b64` *(32B random)* |
| `auth_proof` | PC ↔ Phone | `mac_b64` *(32B HMAC-SHA256)* |
| `auth_error` | PC ↔ Phone | `reason` |
| `pair_otp_request` | Phone → PC | `otp`, `phone_name`, `device_id?`, `bt_mac?`, `phone_nonce_b64` *(32B random)* |
| `pair_otp_response` | PC → Phone | `ok`, `pc_nonce_b64?`, `encrypted_token_b64?`, `pc_name?`, `device_id?`, `bt_mac?`, `bt_uuid?`, `port?`, `adb_port?`, `reason?` |
| `ping` | PC ↔ Phone | `ts` (Unix seconds). Sent every **3 s** on active encrypted links. |
| `pong` | PC ↔ Phone | `ts` (echoed Unix seconds). Missing frames for **7 s** triggers immediate failover. |
| `verify_bt_request` | PC ↔ Phone | *(no extra fields)* — probes whether Bluetooth RFCOMM backup is armed. |
| `verify_bt_response` | PC ↔ Phone | `bt_ready` (`bool`), `pc_bt_mac` *(optional string)* |
| `heartbeat` | Phone → PC | `phone_name`, `battery_pct` (`0..=100`), `charging` (`bool`), `transport` (`"wifi" \| "bluetooth" \| "usb"`) |
| `clipboard_push` | Phone ↔ PC | `text` (UTF-8, max 256 KiB), `timestamp`, `op_id?`. Stored in `ClipboardVault` (max 20 items / 32 MiB RAM); overwrites Windows `Ctrl+V` only when `phone_auto_clipboard == true` (default `false`). |
| `clipboard_image` *(binary `kind = 0x02`)* | Phone → PC | JSON header `{ "type": "clipboard_image", "op_id", "mime", "width", "height", "timestamp", "source": "screenshot" \| "clipboard" }` + raw PNG/JPEG bytes (`<= 12 MiB`). |
| `clipboard_ack` | Phone ↔ PC | `ok`, `timestamp`, `op_id?`, `status?`, `preview?` |
| `notification_post` | Phone → PC | `id` *(preserved verbatim)*, `app`, `title`, `text`, `timestamp`, `icon_b64?` *(PNG/WebP `<= 24 KiB`)*, `accent_hex?` |
| `notification_dismiss` | PC ↔ Phone | `id` |
| `notification_sync` | Phone → PC | `active_ids: string[]` — sent on reconnect so PC automatically prunes cached phone notifications dismissed while offline. |
| `gallery_list_request` | PC → Phone | `offset` (`u32`, default `0`), `limit` (`u32`, default `24`) |
| `gallery_list_response` | Phone → PC | `items`, `has_more`, `offset` |
| `gallery_fetch_request` | PC → Phone | `id` *(bound to active session generation)* |
| `gallery_fetch_response` | Phone → PC | `id`, `name`, `mime`, `data_b64` *(or binary `kind = 0x02` `gallery_file`; magic-validated, 16 MiB file cap, no-clobber write, 256 MiB managed `phone_gallery/` cap, auto-cleaned on Shelf eviction/removal)* |
| `file_beam_start` | PC → Phone | `transfer_id`, `name`, `mime`, `total_bytes` *(u64, `1..=104857600` — 100 MiB hard cap)*, `total_chunks` *(u32)* |
| `file_beam_chunk` *(binary `kind = 0x02`)* | PC → Phone | JSON header `{ "type": "file_beam_chunk", "transfer_id": "<id>", "index": <u32>, "total_chunks": <u32> }` + raw chunk bytes (`<= 256 KiB` / `262144` bytes). Interleaved with `ping`/`pong` liveness so large transfers never trip the 7 s timeout. |
| `file_beam_ack` | Phone → PC | `transfer_id`, `ok` (`bool`), `saved_path?` *(string, e.g. `Downloads/StartUp/<name>`)*, `reason?` |
| `file_beam_cancel` | PC ↔ Phone | `transfer_id`, `reason?` |
| `handoff_open` | Phone ↔ PC | `op_id`, `url` *(strictly `http://` or `https://`, `<= 2048` chars, zero control/whitespace chars)*, `title?`, `source_app?`, `timestamp_sec?` *(u64)* |
| `handoff_ack` | Phone ↔ PC | `op_id`, `ok` (`bool`), `reason?` *(e.g. `"unsupported_scheme"`, `"url_too_long"`, `"invalid_url"`)* |
| `call_state` | Phone → PC | `state` (`"ringing" \| "active" \| "ended"`), `caller_name?`, `number_hint?`, `timestamp` *(Unix seconds)* |
| `ring_phone` | PC → Phone | `op_id`, `action` (`"start" \| "stop"`) |
| `ring_phone_ack` | Phone → PC | `op_id`, `ringing` (`bool`), `reason?` |
| `unpair` | PC ↔ Phone | *(clears paired device, clipboard, notifications, gallery, and rotates DPAPI-sealed token)* |

### PC UI Events (Tauri Internal)
- `phone:updated`: routine status snapshot with pairing secrets (`qr_svg`, `manual_code`, `otp`) **always redacted**; includes `ringing: bool`; skipped on unchanged steady 3s heartbeats.
- `notch:notification`: unified notification payload `{ id, source: "pc" | "phone", app, title, text, timestamp, icon_b64?, accent_hex? }`.
- `phone:toast`: compact Notch confirmation toast.
- `phone:open_clipboard_vault`: triggered by `Ctrl+Alt+V` global hotkey.
- `phone:gallery_save_result`: `{ "id": "<photo_id>", "ok": true | false, "reason"?: "<string>" }`.
- `phone:beam_progress`: `{ "transfer_id", "name", "sent_bytes", "total_bytes", "pct", "state": "sending" | "sent" | "failed" | "cancelled", "phone_name"?, "saved_path"?, "reason"? }`.
- `phone:handoff`: `{ "op_id", "url", "title"?, "source_app"?, "domain"?, "timestamp_sec"?, "phone_name", "auto_opened": bool, "timestamp" }`.
- `phone:call_state`: `{ "state": "ringing" | "active" | "ended", "caller_name"?, "number_hint"?, "timestamp", "media_paused": bool }`.
