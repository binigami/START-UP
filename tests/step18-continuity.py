"""Step 18A: Wave 3 Magic Continuity — Send-to-Phone Portal & Beam Progress,
Caller ID Auto-Pause Capsule, Link/Video Handoff Pill, and Ring My Phone Sonar."""
from pathlib import Path
from threading import Thread
import importlib.util
from playwright.sync_api import expect, sync_playwright

here = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("desktop", here / "step11-compression-ui.py")
desktop = importlib.util.module_from_spec(spec)
spec.loader.exec_module(desktop)
s9 = desktop.s9
s9.baseline.DIST = here.parent / "dist"
server = s9.baseline.make_server()
Thread(target=server.serve_forever, daemon=True).start()
url = "http://127.0.0.1:" + str(server.server_port)

MOCK_CONTINUITY = """
window.phoneOps = [];
window.phoneState = {
  enabled: true,
  connection: {
    status: 'connected',
    transport: 'wifi',
    phone_name: 'Pixel 6a',
    battery_pct: 84,
    charging: false
  },
  transports: { wifi_ready: true, bt_ready: true, usb_ready: false, active: 'wifi' },
  bt_verified: true,
  paired: { phone_name: 'Pixel 6a', paired_at: 1700000000 },
  notifications: [],
  gallery: [],
  gallery_has_more: false,
  last_clipboard: null,
  phone_clipboard_history: [],
  qr_svg: '',
  manual_code: '',
  otp: null,
  pc_name: 'Studio-PC',
  port: 47821,
  adb_port: 47822,
  ringing: false
};
const handleContinuityMock = async (cmd, args = {}, fallback) => {
  if (cmd === 'phone_bridge_state') {
    return structuredClone(window.phoneState);
  }
  if (cmd === 'phone_bridge_action') {
    window.phoneOps.push(args);
    if (args.action === 'ring_start') {
      window.phoneState.ringing = true;
    } else if (args.action === 'ring_stop') {
      window.phoneState.ringing = false;
    }
    const snap = structuredClone(window.phoneState);
    qa.emit('phone:updated', snap);
    return snap;
  }
  return fallback(cmd, args);
};
if (window.__TAURI__?.core?.invoke) {
  const prevInvoke = window.__TAURI__.core.invoke;
  window.__TAURI__.core.invoke = (cmd, args = {}) => handleContinuityMock(cmd, args, prevInvoke);
}
if (window.__TAURI_INTERNALS__?.invoke) {
  const prevInternals = window.__TAURI_INTERNALS__.invoke;
  window.__TAURI_INTERNALS__.invoke = (cmd, args = {}) => handleContinuityMock(cmd, args, prevInternals);
}
"""


def boot_bar(page):
    s9.ready(page, url, "index.html?shell&click")
    page.evaluate(
        """qa.publish({
          bar_enabled: true,
          focus_enabled: true,
          phone_bridge_enabled: true,
          phone_auto_clipboard: false,
          phone_notifications_enabled: true,
          pc_notifications_enabled: true,
          phone_call_autopause: true,
          phone_auto_open_links: false,
          media_enabled: true,
          shelf_enabled: true,
          clipboard_enabled: true,
          conversion_enabled: true,
          conversion_allow_on_bar: true,
          bar_pin_open: false,
          reduce_motion_mode: 'off',
          motion_profile: 'fluid',
          bar_anim_speed: 'standard',
          bar_expanded_width: 440,
          bar_expanded_height: 170
        })"""
    )


def test_send_to_phone_portal_and_beam_progress(page):
    boot_bar(page)
    # 1. Disconnected / 2-zone Drop layout: no Send to Phone portal card
    page.evaluate(
        """qa.emit('conversion:drag', {
          phase: 'enter',
          token: 'drop-1',
          x: 200,
          y: 40,
          count: 1,
          targets: [
            { id: 'shelf', label: 'Shelf', hint: 'Hold files here', enabled: true, placeholder: false, status: 'ready' },
            { id: 'compress', label: 'Compress', hint: 'Shrink size', enabled: true, placeholder: false, status: 'ready' },
            { id: 'webp', label: 'WEBP', hint: 'Ready', enabled: true, placeholder: false, status: 'ready' }
          ]
        })"""
    )
    expect(page.locator("#bar-conversion")).to_be_visible()
    expect(page.locator("[data-phone-portal='true']")).to_have_count(0)
    page.evaluate("qa.emit('conversion:drag', { phase: 'leave', token: 'drop-1' })")

    # 2. Connected / 3-zone Drop layout: glowing Send to Phone portal appears
    page.evaluate(
        """qa.emit('conversion:drag', {
          phase: 'enter',
          token: 'drop-2',
          x: 200,
          y: 40,
          count: 1,
          targets: [
            { id: 'shelf', label: 'Shelf', hint: 'Hold files here', enabled: true, placeholder: false, status: 'ready' },
            { id: 'send_to_phone', label: 'Send to Phone', hint: 'Pixel 6a · Wi-Fi', enabled: true, placeholder: false, status: 'ready' },
            { id: 'compress', label: 'Compress', hint: 'Shrink size', enabled: true, placeholder: false, status: 'ready' },
            { id: 'webp', label: 'WEBP', hint: 'Ready', enabled: true, placeholder: false, status: 'ready' }
          ]
        })"""
    )
    portal = page.locator("[data-phone-portal='true']")
    expect(portal).to_be_visible()
    expect(portal).to_contain_text("Send to Phone")
    expect(portal).to_contain_text("Pixel 6a")
    expect(portal).to_contain_text("Wi-Fi")
    page.evaluate("qa.emit('conversion:drag', { phase: 'leave', token: 'drop-2' })")

    # 3. Live File Beam Progress capsule -> Sent
    island = page.locator("#island")
    page.evaluate(
        """qa.emit('phone:beam_progress', {
          transfer_id: 'beam-1',
          name: 'photo.jpg',
          sent_bytes: 640000,
          total_bytes: 1000000,
          pct: 64,
          state: 'sending',
          phone_name: 'Pixel 6a'
        })"""
    )
    expect(island).to_have_attribute("data-phone-beam", "true")
    expect(page.locator("[data-beam-label='true']")).to_have_text("Beaming photo.jpg · 64%")
    expect(page.locator("[data-beam-action='cancel']")).to_be_visible()

    page.evaluate(
        """qa.emit('phone:beam_progress', {
          transfer_id: 'beam-1',
          name: 'photo.jpg',
          sent_bytes: 1000000,
          total_bytes: 1000000,
          pct: 100,
          state: 'sent',
          phone_name: 'Pixel 6a',
          saved_path: 'Downloads/StartUp/photo.jpg'
        })"""
    )
    expect(page.locator("[data-beam-label='true']")).to_have_text("Sent to Pixel 6a ✓")


def test_caller_id_capsule_and_autopause_badge(page):
    boot_bar(page)
    island = page.locator("#island")
    page.evaluate(
        """qa.emit('phone:call_state', {
          state: 'ringing',
          caller_name: 'Alex Rivera',
          number_hint: '+1 555-0199',
          timestamp: Math.floor(Date.now() / 1000),
          media_paused: true
        })"""
    )
    expect(island).to_have_attribute("data-phone-call", "true")
    cap = page.locator(".ph-call-capsule")
    expect(cap).to_be_visible()
    expect(cap).to_contain_text("Alex Rivera")
    expect(cap).to_contain_text("+1 555-0199")
    expect(cap.locator("[data-call-badge='true']")).to_have_text("Incoming Call · Media Paused")
    expect(cap.locator(".ph-call-ring")).to_have_count(2)

    page.evaluate(
        """qa.emit('phone:call_state', {
          state: 'ended',
          timestamp: Math.floor(Date.now() / 1000),
          media_paused: false
        })"""
    )
    expect(page.locator(".ph-call-capsule")).to_have_count(0)
    expect(island).not_to_have_attribute("data-phone-call", "true")


def test_link_handoff_pill_and_fifo_queue(page):
    boot_bar(page)
    page.evaluate(
        """qa.emit('notch:notification', {
          id: 'notif-18',
          source: 'phone',
          app: 'Messages',
          title: 'Sam',
          text: 'Sending you the video link now',
          timestamp: Math.floor(Date.now() / 1000)
        })"""
    )
    page.evaluate(
        """qa.emit('phone:handoff', {
          op_id: 'ho-1',
          url: 'https://youtu.be/dQw4w9WgXcQ?t=252',
          title: 'Studio Glass Motion',
          source_app: 'YouTube',
          domain: 'youtu.be',
          timestamp_sec: 252,
          phone_name: 'Pixel 6a',
          auto_opened: false,
          timestamp: Math.floor(Date.now() / 1000)
        })"""
    )
    expect(page.locator("[data-peek-queue='true']")).to_have_text("1 / 2")
    page.locator(".ph-peek-next").click()

    peek = page.locator(".ph-peek")
    expect(peek).to_have_attribute("data-peek-kind", "handoff")
    expect(peek).to_contain_text("YouTube · 04:12")
    expect(peek).to_contain_text("Studio Glass Motion")
    open_btn = peek.locator("[data-handoff-action='open']")
    copy_btn = peek.locator("[data-handoff-action='copy']")
    expect(open_btn).to_be_visible()
    expect(copy_btn).to_be_visible()

    open_btn.click()
    ops = page.evaluate("window.phoneOps")
    assert any(
        op.get("action") == "open_handoff_url"
        and op.get("text") == "https://youtu.be/dQw4w9WgXcQ?t=252"
        for op in ops
    ), f"Expected open_handoff_url op, got: {ops}"


def test_ring_my_phone_sonar_toggle(page):
    boot_bar(page)
    island = page.locator("#island")
    island.click()
    expect(island).to_have_attribute("data-s", "expanded")
    island.locator(".sb9-slot", has_text="Phone").click()

    page.evaluate("""qa.emit('phone:updated', {pending_handoffs:[
      {op_id:'incoming',url:'https://example.org/link',title:'Shared while expanded'}]})""")
    inbox = page.locator("[data-handoff-inbox='incoming']")
    expect(inbox).to_be_visible()
    expect(inbox.get_by_text("Open on Phone",exact=True)).to_be_visible()
    inbox.get_by_text("Open",exact=True).click()
    assert page.evaluate("phoneOps.some(o=>o.action==='open_handoff_url' && o.text==='https://example.org/link')")
    ring_btn = page.locator("[data-phone-action='ring_toggle']")
    expect(ring_btn).to_be_visible()
    expect(ring_btn).to_have_attribute("data-ringing", "false")
    expect(ring_btn.locator(".ph-ring-sonar")).to_have_count(2)

    ring_btn.click()
    expect(ring_btn).to_have_attribute("data-ringing", "true")
    expect(ring_btn).to_have_attribute("aria-pressed", "true")

    ring_btn.click()
    expect(ring_btn).to_have_attribute("data-ringing", "false")
    ops = [op.get("action") for op in page.evaluate("window.phoneOps")]
    assert "ring_start" in ops and "ring_stop" in ops, f"Expected ring_start & ring_stop, got: {ops}"


TESTS = [
    ("send_to_phone_portal_and_beam_progress", test_send_to_phone_portal_and_beam_progress),
    ("caller_id_capsule_and_autopause_badge", test_caller_id_capsule_and_autopause_badge),
    ("link_handoff_pill_and_fifo_queue", test_link_handoff_pill_and_fifo_queue),
    ("ring_my_phone_sonar_toggle", test_ring_my_phone_sonar_toggle),
]


def main():
    passed = 0
    with sync_playwright() as p:
        browser = p.chromium.launch()
        try:
            for name, fn in TESTS:
                ctx = browser.new_context(viewport={"width": 960, "height": 420})
                ctx.add_init_script(desktop.SHELL + MOCK_CONTINUITY)
                page = ctx.new_page()
                errors = []
                page.on("pageerror", lambda e: errors.append(str(e)))
                page.on("console",lambda m:errors.append(m.text) if m.type=="error" else None)
                fn(page)
                assert not errors, f"Page errors in {name}: {errors}"
                ctx.close()
                passed += 1
                print(f"PASS  {name}")
        finally:
            browser.close()
            server.shutdown()
    print(f"\nstep18-continuity: {passed}/{len(TESTS)} passed")


if __name__ == "__main__":
    main()
