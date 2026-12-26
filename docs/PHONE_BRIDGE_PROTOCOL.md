# Start Up Phone Bridge — Wire Protocol (v2 sessions and v3 OTP enrollment)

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

- `token` is a persistent 256-bit secret sealed at rest in `<app_config_dir>/phone_bridge.json` using **Windows DPAPI** (`CryptProtectData` with `CRYPTPROTECT_LOCAL_MACHINE` OFF — current-user scoped, stored under `token_dpapi`) and **never logged**. Optional entropy is the literal ASCII string `startup-phone-bridge-dpapi-v2`. Legacy plaintext and entropy-free DPAPI records are resealed on load. Unreadable identities are backed up with a `.corrupt` suffix.
- Rotating the QR or unpairing immediately rotates `token`.
- `bt_mac` is the PC's real local Windows Bluetooth radio MAC (omitted when no Bluetooth radio is present).
- A base64url encoding of the same JSON is offered as a copyable fallback payload.

### B. Six-digit OTP enrollment v3

**Show Code** creates six random decimal digits, valid for 120 seconds. Keep leading zeroes. Only the local UI and phone input see the digits. TCP and Bluetooth RFCOMM accept the same length-prefixed JSON exchange. The inbound pre-authentication deadline is five seconds for the exchange. Legacy plaintext OTP requests are rejected. QR enrollment and authenticated reconnects still use v2. The Android client needs the matching Step 23E implementation.

1. The phone sends `pair_otp_init` with `v: 3`, `device_id`, `device_name`, `phone_pub_b64` and `phone_nonce_b64`.
2. The PC sends `pair_otp_challenge` with `v: 3`, `pc_device_id`, `pc_name`, `pc_pub_b64` and `pc_nonce_b64`.
3. The phone sends `pair_otp_verify` with `proof_b64` containing the 32-byte phone proof. The PC checks it in constant time. Five failed proofs consume the challenge and trigger a 15-second cooldown. A rejected proof yields `pair_otp_response` with `ok: false`.
4. On success the PC consumes the code, rotates the shared token and sends `pair_otp_response` with `ok: true`, `sealed_token_b64`, `nonce_b64` and `pc_proof_b64`. The phone must validate the PC proof in constant time and authenticate the grant before saving the token in Keystore. Encode the decrypted 32 bytes as unpadded base64url. Use the resulting **text** for the v2 session HKDF with the same phone and PC nonces on this socket.

All `*_b64` values use URL-safe Base64 without padding. Each side generates a fresh ephemeral NIST P-256 key and a fresh 32-byte random nonce. Validate the peer point and use uncompressed SEC1 public keys (65 bytes, `04 || X[32] || Y[32]`). The shared secret is the 32-byte big-endian X coordinate, including any leading zeroes. Reverse the little-endian [CNG raw secret](https://learn.microsoft.com/en-us/windows/win32/api/bcrypt/nf-bcrypt-bcryptderivekey) once to match Java ECDH. Concatenation below uses raw bytes, with ASCII labels and no separators or terminators.

```text
salt = phone_nonce || pc_nonce
okm = HKDF-SHA256(ikm = ecdh_secret || UTF8(otp_digits), salt = salt, info = "startup-otp-v3", length = 64)
auth = okm[0..32]
enc = okm[32..64]
transcript = phone_pub || pc_pub || salt
phone_proof = HMAC-SHA256(auth, "phone-otp-proof-v3" || transcript)
pc_proof = HMAC-SHA256(auth, "pc-otp-proof-v3" || transcript)
aad = "startup-otp-grant-v3" || phone_pub || pc_pub
sealed = AES-256-GCM(enc, grant_nonce[12], aad, token[32]) ciphertext || tag[16]
```

The grant nonce is independently random. Keep device names and IDs as metadata, outside the proof. This exchange has no PAKE security claim.

#### Locked v3 enrollment vector

OTP digits are `482916`. Every value below is hexadecimal, including the 48-byte sealed grant. The fixture uses deterministic inputs only for testing.

```text
phone_pub = 04515c3d6eb9e396b904d3feca7f54fdcd0cc1e997bf375dca515ad0a6c3b4035f4536be3a50f318fbf9a5475902a221502bef0d57e08c53b2cc0a56f17d9f9354
pc_pub = 041f140146bfb1b251f84f4ddbe0d4cdcfd77afd984a9520e35794021f8312bb9eec995a08b1fa7704df3dcc0b50a9665263fb7711f95f9f8a449c5096e47c892b
ecdh_secret = 4fe243908f378aa1c2a69538822e6ed908c3225d8692575507c649901245150a
phone_nonce = 4142434445464748494a4b4c4d4e4f505152535455565758595a5b5c5d5e5f60
pc_nonce = 6162636465666768696a6b6c6d6e6f707172737475767778797a7b7c7d7e7f80
grant_nonce = 8182838485868788898a8b8c
token = 8d8e8f909192939495969798999a9b9c9d9e9fa0a1a2a3a4a5a6a7a8a9aaabac
auth = fecd057b2cab472d31f9397696bd34254d8a8f3430d2de1645c1c02045c6e96c
enc = e5aa4ed62c46e33ea97c8292ac934adc0de843b806ae9cab337b47def228b048
phone_proof = 168d51ee8d88b268c517421e2fb28837b70df16daa07adb5bcdc05fe14e08c21
pc_proof = 066a51e9127a630a8ff80825111f935f4dc0f06ddde4dd23a2cb0e06bf06ef47
sealed = c53d88131b7916d86fd8f85605bf636f04b521d6fffcf52b8fb8249044751241b5bdce19071e860c8c3c22d60b71e443
```

## 2. 3-Tier Automatic Transport Failover & Liveness Contract

All three transports carry the exact same v2 handshake and AES-256-GCM encrypted framing:

| Priority | Transport | Connect Budget | Mechanism |
|---|---|---|---|
| **1** | **Wi-Fi / Phone Hotspot LAN** | **2.5 s** | TCP on `0.0.0.0:47821` + UDP v2 discovery responder on port `47821` |
| **2** | **Bluetooth RFCOMM** | **3.0 s** | **Both directions supported:** PC runs a local Windows `AF_BTH` / `BTHPROTO_RFCOMM` server registered in SDP under SPP UUID `8f4e2a10-6c3b-4d91-9b5a-3e7c1a2b4d6f` (accepting both paired reconnects and 6-digit OTP pairing), **and** PC attempts outbound RFCOMM using paired `phone_bt_mac` or Windows bonded-device name match |
| **3** | **USB Cable (ADB)** | **2.5 s** | Silent `forward:norebind:tcp:localhost:47822;tcp:47822` (`CREATE_NO_WINDOW`, validated local non-reparse `adb.exe`) → TCP `127.0.0.1:47822` |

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
## 6. Message Types (`kind = 0x01` & `kind = 0x02`)

| `type` | Direction | Fields |
|---|---|---|
| `hello` | PC ↔ Phone | `v` (`2`), `device_id`, `device_name`, `bt_mac?`, `nonce_b64` *(32B random)* |
| `auth_proof` | PC ↔ Phone | `mac_b64` *(32B HMAC-SHA256)* |
| `auth_error` | PC ↔ Phone | `reason` |
| `pair_otp_init` | Phone → PC | `v`, `device_id`, `device_name`, `phone_pub_b64`, `phone_nonce_b64` |
| `pair_otp_challenge` | PC → Phone | `v`, `pc_device_id`, `pc_name`, `pc_pub_b64`, `pc_nonce_b64` |
| `pair_otp_verify` | Phone → PC | `proof_b64` |
| `pair_otp_response` | PC → Phone | `ok`, `sealed_token_b64?`, `nonce_b64?`, `pc_proof_b64?` |
| `ping` | PC ↔ Phone | `ts` (Unix seconds). Sent every **3 s** on active encrypted links. |
| `pong` | PC ↔ Phone | `ts` (echoed Unix seconds). Missing frames for **7 s** triggers immediate failover. |
| `verify_bt_request` | PC ↔ Phone | *(no extra fields)* — probes whether Bluetooth RFCOMM backup is armed. |
| `verify_bt_response` | PC ↔ Phone | `bt_ready` (`bool`), `pc_bt_mac` *(optional string)* |
| `heartbeat` | Phone → PC | `phone_name`, `battery_pct` (`0..=100`), `charging` (`bool`), `transport` (`"wifi" \| "bluetooth" \| "usb"`) |
| `clipboard_push` | Phone ↔ PC | `text` (UTF-8, max 256 KiB), `sensitive` (boolean, defaults to false, suppresses previews), `timestamp`, `op_id?`. Stored in `ClipboardVault` (max 20 items / 32 MiB RAM); overwrites Windows `Ctrl+V` only when `phone_auto_clipboard == true` (default `false`). |
| `clipboard_image` *(binary `kind = 0x02`)* | Phone ↔ PC | JSON header `{ "type": "clipboard_image", "op_id", "mime", "width", "height", "timestamp", "source": "screenshot" \| "clipboard", "sensitive"? }` + raw PNG/JPEG bytes (`<= 12 MiB`). |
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

### Delivery and retention

USB forwarding sends an explicit `tcp:localhost:<port>` rule to the local ADB server. The [CLI source-port parser](https://raw.githubusercontent.com/LineageOS/android_packages_modules_adb/lineage-22.2/adb_utils.cpp) accepts only numbers. The [server socket implementation](https://raw.githubusercontent.com/LineageOS/android_packages_modules_adb/lineage-22.2/socket_spec.cpp) supports explicit loopback. Fail closed if the server rejects it.

File Beam items belong to one authenticated peer and session generation. The sender checks size, modification time and EOF and waits up to 30 seconds after the final chunk for a receipt. A timeout leaves the destination outcome unknown. Disconnect revokes pending sends. The PC accepts a valid link into a ten-entry, newest-first, in-memory inbox before acknowledging it. Transient reconnect preserves the inbox. Disable and Forget clear it. A gallery save requires successful Shelf staging. Pinned and bookmarked items count toward the 256 MiB budget and survive eviction.

### PC UI Events (Tauri Internal)

The PC registers `Ctrl+Shift+V` (temporary paste) and `Ctrl+Alt+V` (vault) only when paired and both `phone_bridge_enabled` and `phone_clipboard_hotkeys_enabled` are true. The hotkey preference defaults to true. A temporary paste refuses unsupported formats and snapshots over 128 MiB. Restoration retries for at most 750 ms while the temporary window owns the clipboard; failure is reported. Unified mode watches Windows independently of local history, ignores self-writes and deduplicates a bounded recent operation-ID/content-hash history (legacy peers use hash and timestamp). A fresh operation may repeat an older value. Gallery clipboard requests use the existing session-bound fetch with a local destination flag. The newest image has a bounded in-memory DIB cache counted against the clipboard memory budget. The updated Android peer validates inbound PNG/JPEG dimensions and size, publishes a private FileProvider URI to its clipboard, and replies with a correlated clipboard_ack. A sensitive clip retains its explicit item ID but uses a generic peek, tooltip and toast. Ring responses are associated with the pending `op_id`. A lost connection during a call keeps media paused until manual intervention or an authenticated end event.

Only `notch` and `settings` receive full `phone:state` and `phone:updated` snapshots. The taskbar receives a count. Only Settings and Widgets receive private scratchpad text and pinned snippets in settings updates.

- `phone:updated`: routine status snapshot with pairing secrets (`qr_svg`, `manual_code`, `otp`) **always redacted**; includes `ringing: bool`; skipped on unchanged steady 3s heartbeats.
- `notch:notification`: unified notification payload `{ id, source: "pc" | "phone", app, title, text, timestamp, icon_b64?, accent_hex? }`.
- `phone:toast`: compact Notch confirmation toast.
- `phone:open_clipboard_vault`: triggered by `Ctrl+Alt+V` global hotkey.
- `phone:gallery_save_result`: `{ "id": "<photo_id>", "ok": true | false, "reason"?: "<string>" }`.
- `phone:beam_progress`: `{ "transfer_id", "name", "sent_bytes", "total_bytes", "pct", "state": "sending" | "sent" | "failed" | "cancelled", "phone_name"?, "saved_path"?, "reason"? }`.
- `phone:handoff`: `{ "op_id", "url", "title"?, "source_app"?, "domain"?, "timestamp_sec"?, "phone_name", "auto_opened": bool, "timestamp" }`.
- `phone:call_state`: `{ "state": "ringing" | "active" | "disconnected_during_call" | "ended", "caller_name"?, "number_hint"?, "timestamp", "media_paused": bool }`.

## Sprint 31A · Desktop to phone actions (v2)

Use the existing authenticated encrypted JSON channel. No version change or offline retry is required. A missing `can_reply` on `notification_post` means false. Set it to true only while the notification has a usable reply action. Sprint 32 adds an opaque optional `action_revision` string to each replyable notification; the PC must echo the same revision in `notification_reply`. A missing or stale revision fails closed (legacy phones may still mirror notifications, but replies are unavailable until they are updated). The desktop hides replies in Safe Mode.

| Direction | Example payload |
| --- | --- |
| Phone → PC | `{"type":"notification_post","id":"n1","app":"Chat","title":"Sam","text":"Ready?","timestamp":1770000000,"can_reply":true,"action_revision":"rev-123"}` |
| PC → Phone | `{"type":"notification_reply","op_id":"reply-1","id":"n1","text":"Yes","action_revision":"rev-123"}` |
| Phone → PC | `{"type":"notification_reply_ack","op_id":"reply-1","id":"n1","ok":true}` |
| PC → Phone | `{"type":"phone_action","op_id":"phone-2","action":"dial","target":"+923001234567"}` |
| PC → Phone | `{"type":"phone_action","op_id":"phone-3","action":"whatsapp","target":"+923001234567"}` |
| Phone → PC | `{"type":"phone_action_ack","op_id":"phone-3","ok":false,"reason":"app_unavailable"}` |
| PC → Phone | `{"type":"handoff_open","op_id":"link-4","url":"https://example.org/"}` |
| Phone → PC | `{"type":"handoff_ack","op_id":"link-4","ok":true}` |

Echo the exact opaque `op_id` and, for replies, the notification `id`. All three acknowledgments accept an optional string `reason`. Acknowledge success only after Android accepts the action. Reject stale notification IDs. Strip control characters and trim reply text, then require 1–1024 Unicode scalar values. Only `dial` and `whatsapp` are valid. The wire target is an optional leading plus followed by 7–15 ASCII digits. Open the dialer or WhatsApp conversation for user completion. Never treat the target as a URI.

Links use HTTP(S) only, up to 2048 characters, with tracking parameters removed when enabled. Selection push uses the existing `clipboard_push` and clipboard acknowledgment. Unknown operations on older peers can time out. The desktop waits eight seconds for reply, phone action or handoff acknowledgment and drops pending operations on session loss or revocation.
