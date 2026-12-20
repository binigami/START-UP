"""Step 16A: Inline Custom Focus Timer + Living-Glass Phone Bridge UI checks."""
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

TINY_PNG = (
    "data:image/png;base64,"
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=="
)

MOCK_BRIDGE = """
window.focusState = { phase: 'idle', preset: '25m', total_secs: 1500, remaining_secs: 1500, is_break: false };
window.phoneOps = [];
window.phoneState = {
  enabled: true,
  connection: { status: 'unpaired' },
  paired: null,
  notifications: [],
  gallery: [],
  last_clipboard: null,
  qr_svg: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 21 21" shape-rendering="crispEdges"><rect width="21" height="21" fill="#ffffff"/><path fill="#0b0e16" d="M2,2h5v5h-5zM14,2h5v5h-5zM2,14h5v5h-5zM9,9h3v3h-3z"/></svg>',
  manual_code: 'TEST-MANUAL-CODE-1234',
  pc_name: 'Studio-PC',
  port: 47821,
  adb_port: 47822
};
const prevInvoke = window.__TAURI__.core.invoke;
window.__TAURI__.core.invoke = async (cmd, args = {}) => {
  if (cmd === 'focus_action') {
    const act = args.action;
    if (act === 'set_custom') {
      const m = Math.max(0, Math.min(180, Math.floor(Number(args.minutes) || 0)));
      const s = Math.max(0, Math.min(59, Math.floor(Number(args.seconds) || 0)));
      const total = Math.max(5, Math.min(180 * 60 + 59, m * 60 + s));
      window.focusState = { phase: 'idle', preset: 'custom', total_secs: total, remaining_secs: total, is_break: false };
    } else if (act === 'toggle') {
      window.focusState.phase = window.focusState.phase === 'running' ? 'paused' : 'running';
    } else if (act === 'pause') {
      window.focusState.phase = 'paused';
    }
    const snap = structuredClone(window.focusState);
    qa.emit('focus:updated', snap);
    return snap;
  }
  if (cmd === 'phone_bridge_state') {
    return structuredClone(window.phoneState);
  }
  if (cmd === 'phone_bridge_action') {
    window.phoneOps.push(args);
    if (args.action === 'dismiss_notification' && args.id) {
      window.phoneState.notifications = window.phoneState.notifications.filter(n => n.id !== args.id);
    }
    const snap = structuredClone(window.phoneState);
    qa.emit('phone:updated', snap);
    return snap;
  }
  return prevInvoke(cmd, args);
};
"""


def boot_bar(page):
    s9.ready(page, url, "index.html?shell&click")
    page.evaluate(
        """qa.publish({
          bar_enabled: true,
          focus_enabled: true,
          focus_chime_enabled: true,
          phone_bridge_enabled: true,
          phone_auto_clipboard: false,
          phone_notifications_enabled: true,
          media_enabled: true,
          shelf_enabled: true,
          clipboard_enabled: true,
          bar_pin_open: false,
          reduce_motion_mode: 'off',
          motion_profile: 'fluid',
          bar_anim_speed: 'standard',
          bar_expanded_width: 440,
          bar_expanded_height: 170
        })"""
    )


def test_inline_custom_focus_timer(page):
    boot_bar(page)
    island = page.locator("#island")
    island.click()
    expect(island).to_have_attribute("data-s", "expanded")

    island.locator(".sb9-slot", has_text="Focus").click()
    panel = page.locator(".fc-panel")
    expect(panel).to_be_visible()
    expect(panel.locator(".fc-time")).to_have_text("25:00")

    # Click MM inside the Focus ring -> type "02", Tab to SS -> type "15", press Enter
    panel.locator("[data-focus-edit='min']").click()
    min_inp = panel.locator("[data-focus-input='min']")
    expect(min_inp).to_be_visible()
    min_inp.fill("02")
    min_inp.press("Tab")

    sec_inp = panel.locator("[data-focus-input='sec']")
    expect(sec_inp).to_be_visible()
    sec_inp.fill("15")
    sec_inp.press("Enter")

    expect(panel.locator(".fc-time")).to_have_text("02:15")

    # Escape cancels inline edit without closing Focus panel
    panel.locator("[data-focus-edit='min']").click()
    min_inp = panel.locator("[data-focus-input='min']")
    min_inp.fill("99")
    min_inp.press("Escape")
    expect(panel).to_be_visible()
    expect(panel.locator(".fc-time")).to_have_text("02:15")

    # Clicking digit while running smoothly pauses first
    panel.locator("[data-focus-primary]").click()
    expect(panel).to_have_attribute("data-phase", "running")
    panel.locator("[data-focus-edit='sec']").click()
    expect(panel.locator("[data-focus-input='sec']")).to_be_visible()
    expect(panel).to_have_attribute("data-phase", "paused")
    panel.locator("[data-focus-input='sec']").fill("00")
    panel.locator("[data-focus-input='sec']").press("Escape")

    # Lower clamp: 00:00 -> 00:05
    panel.locator("[data-focus-edit='min']").click()
    panel.locator("[data-focus-input='min']").fill("0")
    panel.locator("[data-focus-input='min']").press("Tab")
    panel.locator("[data-focus-input='sec']").fill("0")
    panel.locator("[data-focus-input='sec']").press("Enter")
    expect(panel.locator(".fc-time")).to_have_text("00:05")

    assert page.evaluate("qa.csp") == [], "CSP violation detected"


def test_phone_tab_states_and_peek(page):
    boot_bar(page)
    island = page.locator("#island")
    island.click()
    expect(island).to_have_attribute("data-s", "expanded")

    island.locator(".sb9-slot", has_text="Phone").click()
    panel = page.locator(".ph-panel")
    expect(panel).to_be_visible()

    # 1. Unpaired offline QR view (zero external URLs)
    qr = panel.locator("[data-phone-qr='true'] svg")
    expect(qr).to_be_visible()
    qr_html = panel.locator("[data-phone-qr='true']").inner_html()
    assert "http://" not in qr_html and "https://" not in qr_html, "QR must be 100% offline"

    # 2. Connected view: transport badge, battery, clipboard send, notifications, recent gallery
    page.evaluate(
        """(thumb) => {
          window.phoneState = {
            ...window.phoneState,
            connection: { status: 'connected', transport: 'wifi', phone_name: 'Pixel 9 Pro', battery_pct: 86, charging: true },
            paired: { phone_name: 'Pixel 9 Pro', paired_at: 100 },
            last_clipboard: { text: 'Hello from phone', timestamp: 101 },
            notifications: [
              { id: 'n1', app: 'Messages', title: 'Sam', text: 'On my way!', timestamp: 102 }
            ],
            gallery: [
              { id: 'g1', name: 'IMG_01.png', mime: 'image/png', width: 100, height: 100, timestamp: 103, thumb_data_url: thumb }
            ]
          };
          qa.emit('phone:updated', structuredClone(window.phoneState));
        }""",
        TINY_PNG,
    )
    expect(panel.locator(".ph-device-name")).to_have_text("Pixel 9 Pro")
    expect(panel.locator(".ph-transport")).to_have_text("Wi-Fi")
    expect(panel.locator(".ph-battery")).to_contain_text("86%")

    panel.locator("[data-phone-action='send_clipboard']").click()
    expect(panel.locator(".ph-toast")).to_contain_text("Clipboard sent")

    # Notification list & dismiss
    expect(panel.locator(".ph-notif-item")).to_have_count(1)
    panel.locator("[data-phone-dismiss='n1']").click()
    expect(panel.locator(".ph-notif-item")).to_have_count(0)

    # Switch to Recent Photos sub-tab & click Save to Shelf
    panel.locator("[data-phone-subtab='gallery']").click()
    expect(panel.locator("[data-phone-gallery='true'] .ph-thumb")).to_have_count(1)
    panel.locator("[data-phone-save='g1']").click()
    assert page.evaluate("window.phoneOps.some(o => o.action === 'save_to_shelf' && o.id === 'g1')")

    # 3. Disconnected view ("Phone disconnected" + Retry)
    page.evaluate(
        """() => {
          window.phoneState = {
            ...window.phoneState,
            connection: {
              status: 'disconnected',
              reason: 'Phone disconnected — no way to reach phone',
              tried: { wifi: 'Wi-Fi off', bluetooth: 'BT off', usb: 'No USB cable' }
            }
          };
          qa.emit('phone:updated', structuredClone(window.phoneState));
        }"""
    )
    expect(panel.locator(".ph-disc-title")).to_contain_text("Phone disconnected")
    expect(panel.locator(".ph-tried-pill")).to_have_text(["Wi-Fi", "BT", "USB"])
    panel.locator("[data-phone-action='reconnect']").click()
    assert page.evaluate("window.phoneOps.some(o => o.action === 'reconnect')")

    # 4. Collapsed live notification peek banner
    page.keyboard.press("Escape")  # back to Quick Menu
    page.keyboard.press("Escape")  # collapse to resting pill
    expect(island).to_have_attribute("data-s", "idle")
    page.evaluate(
        "qa.emit('phone:notification', { id: 'n2', app: 'WhatsApp', title: 'Maya', text: 'Dinner at 8?', timestamp: 200 })"
    )
    opener = page.locator("#bar-opener")
    expect(opener).to_have_attribute("data-phone-peek", "true")
    expect(opener.locator(".ph-peek-title")).to_contain_text("WhatsApp")
    opener.locator(".ph-peek-close").click()
    expect(opener).not_to_have_attribute("data-phone-peek", "true")

    assert page.evaluate("qa.csp") == [], "CSP violation detected"


def test_settings_phone_bridge(page):
    s9.ready(page, url, "settings.html?shell")
    page.get_by_role("button", name="Features").click()
    page.locator(".cv-feature-row").filter(has_text="Phone Bridge").first.click()
    bridge_toggle = page.get_by_role("switch", name="Phone Bridge")
    clip_toggle = page.get_by_role("switch", name="Auto-copy phone clipboard")
    notif_toggle = page.get_by_role("switch", name="Live phone notifications")
    expect(bridge_toggle).to_have_attribute("aria-checked", "true")
    expect(clip_toggle).to_have_attribute("aria-checked", "false")
    expect(notif_toggle).to_have_attribute("aria-checked", "true")
    expect(page.locator("[aria-label='Offline pairing QR code'] svg")).to_be_visible()
    clip_toggle.click()
    expect(clip_toggle).to_have_attribute("aria-checked", "true")
    assert page.evaluate("qa.csp") == [], "CSP violation detected"


def main():
    tests = [
        ("inline_custom_focus_timer", False, test_inline_custom_focus_timer),
        ("phone_tab_states_and_peek", False, test_phone_tab_states_and_peek),
        ("settings_phone_bridge", True, test_settings_phone_bridge),
    ]
    passed = 0
    with sync_playwright() as p:
        browser = p.chromium.launch()
        try:
            for name, is_studio, fn in tests:
                ctx = browser.new_context(viewport={"width": 1100, "height": 760})
                ctx.add_init_script((desktop.STUDIO if is_studio else desktop.SHELL) + MOCK_BRIDGE)
                page = ctx.new_page()
                try:
                    fn(page)
                    passed += 1
                    print(f"PASS {name}", flush=True)
                finally:
                    ctx.close()
        finally:
            browser.close()
            server.shutdown()
    print(f"step16-phone-focus: {passed}/{len(tests)} passed")


if __name__ == "__main__":
    main()
