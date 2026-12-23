"""Step 15: Living Focus & Pomodoro HUD + Signature Living-Glass Motion checks."""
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

FOCUS_MOCK = """
window.focusState = { phase: 'idle', preset: '25m', total_secs: 1500, remaining_secs: 1500, is_break: false };
window.focusOps = [];
const prevInvoke = window.__TAURI__.core.invoke;
window.__TAURI__.core.invoke = async (cmd, args = {}) => {
  if (cmd === 'focus_action') {
    window.focusOps.push(args);
    const act = args.action;
    const presets = { '15m': [900, false], '25m': [1500, false], '50m': [3000, false], 'break': [300, true] };
    if (act === 'preset' && presets[args.preset]) {
      const [secs, isBreak] = presets[args.preset];
      window.focusState = { phase: 'idle', preset: args.preset, total_secs: secs, remaining_secs: secs, is_break: isBreak };
    } else if (act === 'toggle') {
      if (window.focusState.phase === 'running') window.focusState.phase = 'paused';
      else if (window.focusState.phase === 'paused') window.focusState.phase = 'running';
      else {
        if (window.focusState.phase === 'complete') window.focusState.remaining_secs = window.focusState.total_secs;
        window.focusState.phase = 'running';
        window.focusState.remaining_secs = Math.max(1, window.focusState.remaining_secs - 42);
      }
    } else if (act === 'start') {
      window.focusState.phase = 'running';
    } else if (act === 'pause') {
      window.focusState.phase = 'paused';
    } else if (act === 'resume') {
      window.focusState.phase = 'running';
    } else if (act === 'reset' || act === 'dismiss') {
      window.focusState.phase = 'idle';
      window.focusState.remaining_secs = window.focusState.total_secs;
    }
    const snap = structuredClone(window.focusState);
    qa.emit('focus:updated', snap);
    return snap;
  }
  return prevInvoke(cmd, args);
};
"""


def boot_bar(page, reduced=False):
    if reduced:
        page.emulate_media(reduced_motion="reduce")
    s9.ready(page, url, "index.html?shell&click")
    mode = "system" if reduced else "off"
    page.evaluate(
        f"""qa.publish({{
          bar_enabled: true,
          focus_enabled: true,
          focus_chime_enabled: true,
          media_enabled: true,
          shelf_enabled: true,
          clipboard_enabled: true,
          bar_pin_open: false,
          reduce_motion_mode: '{mode}',
          motion_profile: 'fluid',
          bar_anim_speed: 'standard',
          bar_expanded_width: 430,
          bar_expanded_height: 164
        }})"""
    )


def test_quick_menu_and_focus_hud(page):
    boot_bar(page)
    island = page.locator("#island")
    island.click()
    expect(island).to_have_attribute("data-s", "expanded")

    # 1. Focus & Phone wired into default Quick Menu with Alerts
    slots = island.locator(".sb9-slot")
    expect(slots).to_have_text(["Shelf", "Clipboard", "Media", "Focus", "Phone", "Settings", "Alerts"])

    # 2. Pointer-tracking spotlight sets --mx / --my on Quick Menu tile
    focus_slot = slots.nth(3)
    # The expanded attribute is set before layout transitions finish.
    focus_slot.hover(trial=True)
    box = focus_slot.bounding_box()
    page.mouse.move(box["x"] + box["width"] * 0.4, box["y"] + box["height"] * 0.5)
    page.wait_for_function("""() => {
        const el = document.querySelectorAll('#island .sb9-slot')[3];
        return ['--mx', '--my'].every(k => el.style.getPropertyValue(k).endsWith('px'));
    }""")
    mx = focus_slot.evaluate("el => el.style.getPropertyValue('--mx')")
    my = focus_slot.evaluate("el => el.style.getPropertyValue('--my')")
    assert mx.endswith("px") and my.endswith("px"), f"expected --mx/--my px, got {mx}/{my}"

    # 3. Open Focus HUD, check ring + luminous orb + volumetric bloom + presets
    focus_slot.click()
    panel = page.locator(".fc-panel")
    expect(panel).to_be_visible()
    expect(panel.locator(".fc-arc")).to_be_visible()
    expect(panel.locator(".fc-orb")).to_be_visible()
    expect(panel.locator(".fc-bloom")).to_be_visible()
    expect(panel.locator(".fc-time")).to_have_text("25:00")

    # Switch presets
    panel.locator("[data-preset='15m']").click()
    expect(panel.locator(".fc-time")).to_have_text("15:00")
    panel.locator("[data-preset='break']").click()
    expect(panel.locator(".fc-time")).to_have_text("05:00")
    panel.locator("[data-preset='25m']").click()
    expect(panel.locator(".fc-time")).to_have_text("25:00")

    # Start -> Pause -> Resume -> Reset
    panel.locator("[data-focus-primary]").click()
    expect(panel).to_have_attribute("data-phase", "running")
    expect(panel.locator("[data-focus-primary]")).to_have_text("Pause")
    expect(panel.locator(".fc-time")).to_have_text("24:18")

    # Collapse to resting pill -> verify compact countdown badge
    page.keyboard.press("Escape")  # back to Quick Menu
    page.keyboard.press("Escape")  # collapse Notch
    expect(island).to_have_attribute("data-s", "idle")
    opener = page.locator("#bar-opener")
    expect(opener).to_have_attribute("data-focus", "running")
    expect(opener.locator(".fc-mini-time")).to_have_text("24:18")

    # When Media starts playing, resting pill yields to Media
    page.evaluate(
        "qa.emit('media:state', { selected: 1, sessions: [{ id: 1, source: 'Spotify', title: 'Dawn', artist: 'Duo', playing: true, duration_ms: 120000, position_ms: 10000 }] })"
    )
    expect(opener).to_have_attribute("data-track", "")
    expect(opener.locator(".fc-mini")).to_be_hidden()

    # Stop media -> Focus resting pill returns
    page.evaluate("qa.emit('media:state', { selected: null, sessions: [] })")
    expect(opener.locator(".fc-mini")).to_be_visible()

    # Re-open Focus HUD, pause, reset, then test completion ripple
    island.click()
    island.locator(".sb9-slot", has_text="Focus").click()
    panel.locator("[data-focus-primary]").click()
    expect(panel).to_have_attribute("data-phase", "paused")
    expect(panel.locator("[data-focus-primary]")).to_have_text("Resume")
    expect(opener).not_to_have_attribute("data-focus", "running")

    panel.locator("[data-focus-reset]").click()
    expect(panel).to_have_attribute("data-phase", "idle")
    expect(panel.locator(".fc-time")).to_have_text("25:00")

    # Completion moment
    page.evaluate(
        "qa.emit('focus:updated', { phase: 'complete', preset: '25m', total_secs: 1500, remaining_secs: 0, is_break: false })"
    )
    expect(panel).to_have_attribute("data-phase", "complete")
    expect(panel.locator(".fc-ripple")).to_be_visible()
    expect(panel.locator("[data-focus-primary]")).to_have_text("Dismiss")
    panel.locator("[data-focus-primary]").click()
    expect(panel).to_have_attribute("data-phase", "idle")


def test_reduced_motion(page):
    boot_bar(page, reduced=True)
    island = page.locator("#island")
    island.click()
    slot = island.locator(".sb9-slot").first
    box = slot.bounding_box()
    page.mouse.move(box["x"] + 10, box["y"] + 10)
    assert slot.evaluate("el => el.style.getPropertyValue('--mx')") == ""


def test_settings_focus_toggles(page):
    s9.ready(page, url, "settings.html?shell")
    s9.tab(page, "Features")
    expect(page.get_by_text("08 AVAILABLE")).to_be_visible()
    page.locator(".cv-feature-row").filter(has_text="Focus").first.click()
    focus_toggle = page.get_by_role("switch", name="Focus Timer")
    chime_toggle = page.get_by_role("switch", name="Completion chime")
    expect(focus_toggle).to_have_attribute("aria-checked", "true")
    expect(chime_toggle).to_have_attribute("aria-checked", "true")
    focus_toggle.click()
    expect(focus_toggle).to_have_attribute("aria-checked", "false")
    chime_toggle.click()
    expect(chime_toggle).to_have_attribute("aria-checked", "false")


def main():
    passed = 0
    tests = [
        ("focus_hud_and_living_glass", False, test_quick_menu_and_focus_hud),
        ("reduced_motion", False, test_reduced_motion),
        ("settings_focus_toggles", True, test_settings_focus_toggles),
    ]
    try:
        with sync_playwright() as pw:
            browser = pw.chromium.launch()
            for name, is_studio, fn in tests:
                ctx = browser.new_context(viewport={"width": 980, "height": 680})
                ctx.add_init_script((desktop.STUDIO if is_studio else desktop.SHELL) + FOCUS_MOCK)
                page = ctx.new_page()
                errors = []
                page.on("pageerror", lambda e: errors.append(str(e)))
                page.on("console", lambda m: errors.append(m.text) if m.type == "error" else None)
                fn(page)
                assert not errors and not page.evaluate("qa.csp"), (name, errors, page.evaluate("qa.csp"))
                ctx.close()
                passed += 1
                print(f"PASS {name}", flush=True)
            browser.close()
    finally:
        server.shutdown()
    print(f"step15-focus-motion: {passed}/{len(tests)} passed")


if __name__ == "__main__":
    main()
