"""Step 16A / 16C-1: Inline Custom Focus Timer + Studio-Glass Phone Bridge & Notification Peek checks."""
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
  transports: { wifi_ready: true, bt_ready: true, usb_ready: false, active: 'none' },
  bt_verified: false,
  paired: null,
  notifications: [],
  gallery: [],
  gallery_has_more: false,
  last_clipboard: null,
  phone_clipboard_history: [],
  qr_svg: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 21 21" shape-rendering="crispEdges"><rect width="21" height="21" fill="#ffffff"/><path fill="#0b0e16" d="M2,2h5v5h-5zM14,2h5v5h-5zM2,14h5v5h-5zM9,9h3v3h-3z"/></svg>',
  manual_code: 'TEST-MANUAL-CODE-1234',
  otp: null,
  pc_name: 'Studio-PC',
  port: 47821,
  adb_port: 47822
};
const handlePhoneMock = async (cmd, args = {}, fallback) => {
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
  if (cmd === 'guest_drop') {
    if (args.action === 'start') window.guestQr = await handlePhoneMock('phone_bridge_qr_svg');
    if (args.action === 'stop') window.guestQr = '';
    return window.guestQr || '';
  }
  if (cmd === 'phone_bridge_state') {
    return structuredClone(window.phoneState);
  }
  if (cmd === 'phone_bridge_qr_svg') {
    return '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 21 21" shape-rendering="crispEdges"><rect width="21" height="21" fill="#ffffff"/><path fill="#0b0e16" d="M2,2h5v5h-5zM14,2h5v5h-5zM2,14h5v5h-5zM8,8h5v5h-5z"/></svg>';
  }
  if (cmd === 'phone_pick_save_folder') {
    window.phoneOps.push({ action: 'phone_pick_save_folder', reset: !!args.reset });
    const picked = args.reset ? '' : 'D:\\\\FromPhone';
    qa.publish({ phone_save_folder_path: picked });
    return picked;
  }
  if (cmd === 'phone_open_save_folder') {
    window.phoneOps.push({ action: 'phone_open_save_folder' });
    return null;
  }
  if (cmd === 'phone_bridge_action') {
    window.phoneOps.push(args);
    if (args.action === 'dismiss_notification' && args.id) {
      window.phoneState.notifications = window.phoneState.notifications.filter(n => n.id !== args.id);
    } else if (args.action === 'generate_otp') {
      window.phoneState.otp = {
        code: '482916',
        formatted: '482 916',
        expires_at: Math.floor(Date.now() / 1000) + 120
      };
    } else if (args.action === 'send_clipboard') {
      window.phoneState.last_clipboard = {
        text: 'Design spec link',
        timestamp: Math.floor(Date.now() / 1000),
        direction: 'from_pc'
      };
    } else if (args.action === 'unpair') {
      window.phoneState = {
        ...window.phoneState,
        paired: null,
        connection: { status: 'unpaired' },
        notifications: [],
        gallery: [],
        phone_clipboard_history: [],
        last_clipboard: null,
        otp: null
      };
    } else if (args.action === 'clear_phone_clipboard') {
      window.phoneState.phone_clipboard_history = [];
      window.phoneState.last_clipboard = null;
    }
    const snap = structuredClone(window.phoneState);
    qa.emit('phone:updated', snap);
    return snap;
  }
  return fallback(cmd, args);
};
if (window.__TAURI__?.core?.invoke) {
  const prevInvoke = window.__TAURI__.core.invoke;
  window.__TAURI__.core.invoke = (cmd, args = {}) => handlePhoneMock(cmd, args, prevInvoke);
}
if (window.__TAURI_INTERNALS__?.invoke) {
  const prevInternals = window.__TAURI_INTERNALS__.invoke;
  window.__TAURI_INTERNALS__.invoke = (cmd, args = {}) => handlePhoneMock(cmd, args, prevInternals);
}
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
          pc_notifications_enabled: true,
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

    # Explicit Custom pill opens inline MM input and marks active
    custom_pill = panel.locator("[data-preset='custom']")
    expect(custom_pill).to_be_visible()
    expect(custom_pill).to_have_text("Custom")
    custom_pill.click()
    min_inp = panel.locator("[data-focus-input='min']")
    expect(min_inp).to_be_visible()
    expect(custom_pill).to_have_attribute("aria-pressed", "true")
    min_inp.fill("02")
    min_inp.press("Tab")

    sec_inp = panel.locator("[data-focus-input='sec']")
    expect(sec_inp).to_be_visible()
    sec_inp.fill("15")
    sec_inp.press("Enter")

    expect(panel.locator(".fc-time")).to_have_text("02:15")
    expect(panel.locator("[data-preset='custom']")).to_have_attribute("aria-pressed", "true")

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


def test_alerts_tab(page):
    boot_bar(page)
    page.locator("#island").click()
    page.get_by_role("button", name="Alerts", exact=True).click()
    for source in ("all", "pc", "phone"):
        expect(page.locator(f"[data-notif-filter='{source}']")).to_be_visible()
    page.get_by_text("Notification privacy").click()
    assert page.evaluate("phoneOps.some(o => o.action === 'notification_privacy')")
    assert not page.evaluate("phoneOps.some(o => o.action === 'begin_pairing')")
    page.get_by_role("button", name="Quick menu", exact=True).click()
    page.evaluate("qa.publish({phone_bridge_enabled:false, bar_slots:[]})")
    page.get_by_role("button", name="Alerts", exact=True).click()
    expect(page.locator("[data-notif-filter='pc']")).to_be_visible()
    page.get_by_role("button", name="Quick menu", exact=True).click()
    page.evaluate("qa.emit('notch:open-notifications', {})")
    expect(page.locator("[data-notif-filter='all']")).to_have_attribute("aria-selected", "true")


def test_phone_tab_states_and_peek(page):
    boot_bar(page)
    island = page.locator("#island")
    island.click()
    expect(island).to_have_attribute("data-s", "expanded")

    island.locator(".sb9-slot", has_text="Phone").click()
    panel = page.locator(".ph-panel")
    expect(panel).to_be_visible()

    # 1. Unpaired offline QR view (>= 148x148px container, zero external URLs) + 6-digit OTP
    qr_box = panel.locator("[data-phone-qr='true']")
    expect(qr_box.locator("svg")).to_be_visible()
    qr_rect = qr_box.bounding_box()
    assert qr_rect is not None and qr_rect["width"] >= 148 and qr_rect["height"] >= 148, (
        f"Expected QR container >= 148x148px, got {qr_rect}"
    )
    qr_html = qr_box.inner_html()
    assert "http://" not in qr_html and "https://" not in qr_html, "QR must be 100% offline"

    # Trigger 6-digit OTP code
    panel.locator("[data-phone-action='generate_otp']").click()
    expect(panel.locator("[data-phone-otp='true']")).to_have_text("482 916")

    # Toggle Enlarge QR mode and back
    panel.locator("[data-phone-action='toggle_enlarge_qr']").click()
    expect(island).to_have_attribute("data-phone-mode", "qr-large")
    panel.locator("[data-phone-action='toggle_enlarge_qr']").click()
    expect(island).to_have_attribute("data-phone-mode", "pairing")

    # 2. Connected view: zero duplicate strip pills, 3-tier readiness dots, battery ring,
    #    live clipboard bar, notifications + calm empty state, gallery "Load more"
    page.evaluate(
        """(thumb) => {
          window.phoneState = {
            ...window.phoneState,
            connection: { status: 'connected', transport: 'wifi', phone_name: 'Pixel 9 Pro', battery_pct: 86, charging: true },
            transports: { wifi_ready: true, bt_ready: true, usb_ready: false, active: 'wifi' },
            bt_verified: true,
            paired: { phone_name: 'Pixel 9 Pro', paired_at: 100 },
            last_clipboard: { text: 'Hello from phone', timestamp: 101, direction: 'from_phone' },
            phone_clipboard_history: [
              { kind: 'image', id: 'pc1', mime: 'image/png', width: 1080, height: 2400, thumb_data_url: thumb, timestamp: 104, source: 'screenshot', direction: 'from_phone' },
              { kind: 'text', id: 'pc2', text: 'Hello from phone', timestamp: 101, sensitive: false, direction: 'from_phone' }
            ],
            notifications: [
              { id: 'n1', can_reply:true, action_revision:'rev-n1', app: 'Messages', title: 'Sam', text: 'On my way!', timestamp: 102, icon_b64: thumb, accent_hex: '#25D366' }
            ],
            pc_notifications: [
              { id: 'pc-1', source: 'pc', app: 'Slack', title: 'Deploy Ready', text: 'v1.0.0 build passed', timestamp: 105 }
            ],
            gallery: [
              { id: 'g1', name: 'IMG_01.png', mime: 'image/png', width: 100, height: 100, timestamp: 103, thumb_data_url: thumb }
            ],
            gallery_has_more: true
          };
          qa.emit('phone:updated', structuredClone(window.phoneState));
        }""",
        TINY_PNG,
    )
    expect(panel.locator(".ph-strip-badge")).to_have_count(0)
    expect(panel.locator(".ph-device-name")).to_have_text("Pixel 9 Pro")
    expect(panel.locator("[data-tier='wifi']")).to_have_attribute("data-state", "active")
    expect(panel.locator("[data-tier='bluetooth']")).to_have_attribute("data-state", "ready")
    expect(panel.locator("[data-tier='usb']")).to_have_attribute("data-state", "off")
    expect(panel.locator(".ph-batt-ring .ph-battery")).to_contain_text("86%")

    # Live clipboard bar + Send PC confirmation
    clip_bar = panel.locator("[data-phone-clipboard-bar='true']")
    expect(clip_bar).to_be_visible()
    expect(clip_bar).to_contain_text("Hello from phone")
    page.evaluate("""qa.emit('phone:updated', {...window.phoneState, last_clipboard:
      {id:'private-1',text:'secret-test-clip',sensitive:true,direction:'from_phone'}})""")
    expect(clip_bar).to_contain_text("Sensitive phone clip")
    assert 'secret-test-clip' not in clip_bar.inner_html()
    clip_bar.locator("[data-phone-action='copy_phone_clipboard']").click()
    assert page.evaluate("window.phoneOps.some(o => o.action==='copy_phone_clipboard' && o.id==='private-1')")
    clip_bar.locator("[data-phone-action='send_clipboard']").click()
    expect(clip_bar).to_contain_text("Sent to Pixel 9 Pro")

    # Unified PC + Phone notification list with All | PC | Phone filters, icon, dismiss & clear
    expect(panel.locator("[data-phone-subtab='notifications'] .ph-count")).to_have_text("2")
    expect(panel.locator(".ph-notif-item")).to_have_count(2)
    panel.locator("[data-notif-filter='pc']").click()
    expect(panel.locator(".ph-notif-item")).to_have_count(1)
    expect(panel.locator(".ph-notif-item")).to_contain_text("Deploy Ready")
    panel.locator("[data-notif-filter='phone']").click()
    expect(panel.locator(".ph-notif-item")).to_have_count(1)
    expect(panel.locator(".ph-notif-item img.ph-app-img")).to_be_visible()
    panel.get_by_role("button", name="Reply", exact=True).click()
    field=panel.locator(".ph-reply input")
    field.press("Escape")
    expect(field).to_have_count(0)
    panel.get_by_role("button", name="Reply", exact=True).click()
    field.fill("See you soon")
    field.press("Enter")
    expect(panel.locator(".ph-reply span")).to_have_text("Sent")
    assert page.evaluate("phoneOps.some(o=>o.action==='notification_reply'&&o.id==='n1'&&o.text==='See you soon'&&o.actionRevision==='rev-n1')")
    expect(field).to_have_count(0)
    panel.locator("[data-phone-dismiss='n1']").click()
    expect(panel.locator(".ph-notif-item")).to_have_count(0)
    expect(panel.locator(".ph-calm-empty")).to_contain_text("All caught up")
    panel.locator("[data-notif-filter='all']").click()
    expect(panel.locator(".ph-notif-item")).to_have_count(1)
    panel.locator("[data-phone-action='clear_notifications']").click()
    assert page.evaluate("window.phoneOps.some(o => o.action === 'clear_notifications')")

    # Switch to Phone Clipboard Vault sub-tab: renders screenshot thumbnail + text snippet
    panel.locator("[data-phone-subtab='clipboard']").click()
    vault = panel.locator("[data-phone-clipboard-vault='true']")
    expect(vault).to_be_visible()
    expect(vault.locator("[data-clip-kind='image'] img")).to_be_visible()
    expect(vault.locator("[data-clip-kind='image']")).to_contain_text("Screenshot")
    expect(vault.locator("[data-clip-kind='text']")).to_contain_text("Hello from phone")

    page.evaluate("""window.phoneState.phone_clipboard_history.push({id:'url',kind:'text',text:'https://example.org/'});
      qa.emit('phone:updated',structuredClone(window.phoneState))""")
    vault.get_by_role("button",name="Open on Phone").click()
    assert page.evaluate("phoneOps.some(o=>o.action==='open_on_phone'&&o.text==='https://example.org/')")
    # Switch to Photos sub-tab: Save to Shelf shows pending "Saving…" until durable receipt arrives
    panel.locator("[data-phone-subtab='gallery']").click()
    expect(panel.locator("[data-phone-gallery='true'] .ph-thumb")).to_have_count(1)
    panel.locator(".ph-thumb-clip").click()
    assert page.evaluate("window.phoneOps.some(o => o.action === 'gallery_clipboard' && o.id === 'g1')")
    save_btn = panel.locator("[data-phone-save='g1']")
    save_btn.click()
    expect(save_btn).to_have_attribute("data-saving", "true")
    expect(save_btn).to_have_attribute("data-saved", "false")
    expect(save_btn).to_have_text("Saving…")
    assert page.evaluate("window.phoneOps.some(o => o.action === 'save_to_shelf' && o.id === 'g1')")

    # Emit durable gallery_save_result -> flips to "✓ Saved"
    page.evaluate("qa.emit('phone:gallery_save_result', { id: 'g1', ok: true })")
    expect(save_btn).to_have_attribute("data-saved", "true")
    expect(save_btn).to_have_text("✓ Saved")

    load_more = panel.locator("[data-phone-action='load_more_gallery']")
    expect(load_more).to_be_visible()
    load_more.click()
    assert page.evaluate("window.phoneOps.some(o => o.action === 'load_more_gallery')")

    # 3. Disconnected view ("Phone disconnected" + 3 diagnostic pills + Reconnect)
    page.evaluate(
        """() => {
          window.phoneState = {
            ...window.phoneState,
            connection: {
              status: 'disconnected',
              reason: 'Phone disconnected — no way to reach phone',
              tried: { wifi: 'Wi-Fi off', bluetooth: 'BT off', usb: 'No USB cable' }
            },
            transports: { wifi_ready: false, bt_ready: false, usb_ready: false, active: 'none' }
          };
          qa.emit('phone:updated', structuredClone(window.phoneState));
        }"""
    )
    expect(panel.locator(".ph-disc-title")).to_contain_text("Phone disconnected")
    expect(panel.locator(".ph-tried-pill")).to_have_text(["Wi-Fi", "BT", "USB"])
    panel.locator("[data-phone-action='reconnect']").click()
    assert page.evaluate("window.phoneOps.some(o => o.action === 'reconnect')")

    # 3b. Forget Phone / Pair New inline confirmation in Notch Phone tab -> live QR + 6-digit OTP
    panel.locator("[data-phone-action='forget_prompt']").click()
    panel.locator("[data-phone-action='confirm_forget']").click()
    expect(panel.locator("[data-phone-qr='true'] svg")).to_be_visible()
    expect(panel.locator("[data-phone-otp='true']")).to_have_text("482 916")

    # 4. Wide living-glass Notification Peek + Blank Peek Guard + FIFO Queue (Phone + PC)
    page.keyboard.press("Escape")  # back to Quick Menu
    page.keyboard.press("Escape")  # collapse to resting pill
    expect(island).to_have_attribute("data-s", "idle")

    # 4a. Blank peek guard: empty payload NEVER expands phonePeek
    opener = page.locator("#bar-opener")
    page.evaluate("qa.emit('notch:notification', { id: 'empty-1', source: 'pc', app: '', title: '   ', text: '' })")
    expect(island).not_to_have_attribute("data-phone-peek", "true")
    expect(opener).not_to_have_attribute("data-phone-peek", "true")

    # 4b. Clipboard peek stays explicitly visible even when media [data-track] is active
    page.evaluate("document.getElementById('bar-opener').setAttribute('data-track', '1')")
    page.evaluate(
        """() => qa.emit('phone:clipboard', {
          kind: 'text',
          text: 'Copied API endpoint',
          timestamp: Math.floor(Date.now() / 1000),
          auto_copied: false,
          phone_name: 'Pixel 9 Pro'
        })"""
    )
    expect(island).to_have_attribute("data-phone-peek", "true")
    expect(opener.locator(".ph-peek")).to_be_visible()
    expect(opener.locator(".ph-peek")).to_have_css("visibility", "visible")
    expect(opener.locator(".ph-peek-title")).to_contain_text("Saved to Phone Vault")
    opener.locator(".ph-peek-close").click()
    page.evaluate("document.getElementById('bar-opener').removeAttribute('data-track')")
    expect(island).not_to_have_attribute("data-phone-peek", "true")

    # 4c. FIFO Notification Queue: 2 simultaneous notifications (phone + pc) -> 1/2 badge -> advances to #2
    page.evaluate(
        """(icon) => {
          qa.emit('notch:notification', {
            id: 'n2', can_reply:true, action_revision:'rev-n2',
            source: 'phone',
            app: 'WhatsApp',
            title: 'Maya',
            text: 'Dinner at 8? Let me know if you need anything on the way.',
            timestamp: Math.floor(Date.now() / 1000),
            icon_b64: icon,
            accent_hex: '#25D366'
          });
          qa.emit('notch:notification', {
            id: 'pc-1',
            source: 'pc',
            app: 'Microsoft Teams',
            title: 'Design Review',
            text: 'Starts in 5 minutes',
            timestamp: Math.floor(Date.now() / 1000)
          });
        }""",
        TINY_PNG,
    )
    expect(island).to_have_attribute("data-phone-peek", "true")
    expect(opener).to_have_attribute("data-phone-peek", "true")
    expect(opener.locator(".ph-peek-icon img.ph-app-img")).to_be_visible()
    expect(opener.locator(".ph-peek-source")).to_have_text("Phone")
    expect(opener.locator(".ph-peek-title")).to_have_text("Maya")
    expect(opener.locator("[data-peek-queue='true']")).to_have_text("1 / 2")
    # Wait for spring width transition to settle and verify wide banner >= 340px
    page.wait_for_timeout(600)
    peek_rect = island.bounding_box()
    assert peek_rect is not None and peek_rect["width"] >= 340, (
        f"Expected wide notification peek >= 340px, got {peek_rect}"
    )
    expect(opener.get_by_role("button",name="Reply",exact=True)).to_be_visible()
    # Dismissing #1 advances cleanly to #2 (PC notification)
    opener.locator(".ph-peek-close").click()
    expect(island).to_have_attribute("data-phone-peek", "true")
    expect(opener.locator(".ph-peek-source")).to_have_text("PC")
    expect(opener.locator(".ph-peek-title")).to_have_text("Design Review")
    expect(opener.locator("[data-peek-queue='true']")).to_have_count(0)
    opener.locator(".ph-peek-close").click()
    expect(opener).not_to_have_attribute("data-phone-peek", "true")
    expect(island).not_to_have_attribute("data-phone-peek", "true")

    # 5. Regression: Phone Peek clears cleanly on conversion:drag so hover-expand never locks
    page.evaluate(
        """(icon) => qa.emit('phone:notification', {
          id: 'n3',
          app: 'Slack',
          title: 'Build',
          text: 'Green build',
          timestamp: Math.floor(Date.now() / 1000),
          icon_b64: icon,
          accent_hex: '#4A154B'
        })""",
        TINY_PNG,
    )
    expect(island).to_have_attribute("data-phone-peek", "true")
    page.evaluate("qa.emit('conversion:drag', { phase: 'leave' })")
    expect(island).not_to_have_attribute("data-phone-peek", "true")
    expect(opener).not_to_have_attribute("data-phone-peek", "true")

    # 6. Regression: Non-recursive tool-tab switching from Shelf -> Phone -> Focus
    island.click()
    expect(island).to_have_attribute("data-s", "expanded")
    island.locator(".sb9-slot", has_text="Shelf").click()
    expect(page.locator(".dt-panel")).to_be_visible()
    page.locator(".dt-header button[title='Phone']").click()
    expect(page.locator(".ph-panel")).to_be_visible()
    expect(page.locator(".dt-panel")).to_be_hidden()
    page.locator(".ph-strip button[title='Focus']").click()
    expect(page.locator(".fc-panel")).to_be_visible()
    expect(page.locator(".ph-panel")).to_be_hidden()

    # 7. Regression: Focus inline MM:SS edit stays open on mouse-out until committed
    page.locator(".fc-panel [data-focus-edit='min']").click()
    expect(page.locator(".fc-panel [data-focus-input='min']")).to_be_visible()
    page.evaluate("qa.emit('shell:hover', { inside: false })")
    page.wait_for_timeout(500)
    expect(island).to_have_attribute("data-s", "expanded")
    expect(page.locator(".fc-panel [data-focus-input='min']")).to_be_visible()
    page.locator(".fc-panel [data-focus-input='min']").press("Escape")

    assert page.evaluate("qa.csp") == [], "CSP violation detected"


def test_settings_phone_bridge(page):
    s9.ready(page, url, "settings.html?shell")
    page.get_by_role("button", name="Features").click()
    page.locator(".cv-feature-row").filter(has_text="Phone Bridge").first.click()
    bridge_toggle = page.get_by_role("switch", name="Phone Bridge")
    guest = page.get_by_role("button", name="Guest Web-Drop (iPhone / No App)")
    guest.click()
    guest_svg = page.locator("[aria-label='Scan to upload files'] svg")
    expect(guest_svg).to_be_visible()
    page.get_by_role("button", name="Stop Session").click()
    expect(guest_svg).to_have_count(0)
    clip_toggle = page.get_by_role("switch", name="Unified Clipboard Sync")
    notif_toggle = page.get_by_role("switch", name="Live phone notifications")
    pc_notif_toggle = page.get_by_role("switch", name="Windows PC notifications in Notch")
    hotkeys = page.get_by_role("switch", name="Phone clipboard hotkeys")
    expect(hotkeys).to_have_attribute("aria-checked", "true")
    hotkeys.click()
    expect(hotkeys).to_have_attribute("aria-checked", "false")
    expect(bridge_toggle).to_have_attribute("aria-checked", "true")
    expect(clip_toggle).to_have_attribute("aria-checked", "false")
    expect(notif_toggle).to_have_attribute("aria-checked", "true")
    expect(pc_notif_toggle).to_have_attribute("aria-checked", "true")
    expect(page.locator("[data-companion-step='1']")).to_be_visible()
    expect(page.locator("[data-companion-step='2']")).to_be_visible()
    expect(page.locator("[aria-label='Android Companion download QR code'] svg")).to_be_visible()
    page.get_by_role("button", name="Open Download Page").click()
    assert page.evaluate(
        "window.phoneOps.some(o => o.action === 'open_handoff_url' && o.text === 'https://startupnotch.app/companion')"
    ), "Expected Open Download Page to invoke safe OS URL launcher"
    page.get_by_role("button", name="Already installed").click()
    expect(page.locator("[aria-label='Android Companion download QR code'] svg")).to_have_count(0)
    page.get_by_role("button", name="Show download QR").click()
    expect(page.locator("[aria-label='Android Companion download QR code'] svg")).to_be_visible()
    expect(page.locator("[aria-label='Offline pairing QR code'] svg")).to_be_visible()
    expect(page.get_by_role("button", name="Show 6-digit code")).to_be_visible()

    # Paired state shows prominent "Forget Phone / Pair New" with inline confirm -> live QR + OTP
    page.evaluate(
        """() => {
          window.phoneState = {
            ...window.phoneState,
            paired: { phone_name: 'Pixel 6a', paired_at: 100 },
            connection: { status: 'disconnected', reason: 'Offline', tried: { wifi: 'off', bluetooth: 'off', usb: 'off' } }
          };
          qa.emit('phone:updated', structuredClone(window.phoneState));
        }"""
    )
    forget_btn = page.get_by_role("button", name="Forget Phone / Pair New")
    expect(forget_btn).to_be_visible()
    forget_btn.click()
    page.get_by_role("button", name="Confirm Forget").click()
    expect(page.locator("[aria-label='Offline pairing QR code'] svg")).to_be_visible()
    expect(page.get_by_text("482 916")).to_be_visible()

    clip_toggle.click()
    expect(clip_toggle).to_have_attribute("aria-checked", "true")

    # Step 27B-1: Received Files Destination card (always-on Shelf + optional dedicated PC folder)
    dest_card = page.locator("[data-phone-received-dest='true']")
    expect(dest_card).to_be_visible()
    expect(dest_card).to_contain_text("Received files always appear on your PC File Shelf.")
    folder_toggle = dest_card.get_by_role("switch", name="Also copy to a dedicated PC folder")
    expect(folder_toggle).to_have_attribute("aria-checked", "false")
    expect(dest_card.locator("[data-phone-folder-controls='true']")).to_have_count(0)
    folder_toggle.click()
    expect(folder_toggle).to_have_attribute("aria-checked", "true")
    expect(dest_card.locator("[data-phone-folder-controls='true']")).to_be_visible()
    open_folder_btn = dest_card.get_by_role("button", name="Open Folder")
    expect(open_folder_btn).to_be_disabled()
    dest_card.get_by_role("button", name="Choose Folder…").click()
    expect(dest_card.locator("[data-phone-folder-path='true']")).to_have_text("D:\\FromPhone")
    expect(open_folder_btn).to_be_enabled()
    open_folder_btn.click()
    assert page.evaluate(
        "window.phoneOps.some(o => o.action === 'phone_open_save_folder')"
    ), "Expected Open Folder to invoke phone_open_save_folder"

    assert page.evaluate("qa.csp") == [], "CSP violation detected"


def main():
    tests = [
        ("inline_custom_focus_timer", False, test_inline_custom_focus_timer),
        ("alerts_tab", False, test_alerts_tab),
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
                errors = []
                page.on("pageerror",lambda e:errors.append(str(e)))
                page.on("console",lambda m:errors.append(m.text) if m.type=="error" else None)
                try:
                    fn(page)
                    assert not errors, (name,errors)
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
