"""Sprint 33 native taskbar/Start Studio browser (mock IPC) regressions.
Retains unrelated Step 23 power/skin tests and replaces retired-shell scenarios
with native-only coverage. Actual registry, AppBar, and DWM behavior need Windows.
"""
from pathlib import Path
import os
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

TINY_PNG = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=="

MOCK_TASKBAR = f"""
window.tbOps = [];
window.mockSkinSlots = {{
  notch: 'default',
  dock: 'default',
  settings: 'default',
  wallpaper: 'default',
  widgets: 'default',
  taskbar: 'default'
}};
const MOCK_PACKS = [
  {{
    id: 'default', name: 'Obsidian Studio', author: 'Start Up Studio', version: '1.0.0',
    category: 'Studio', description: 'Signature dark living glass.',
    surfaces: ['notch', 'dock', 'settings', 'wallpaper', 'widgets', 'taskbar'], builtin: true,
    tokens: {{ accent: '#96afff', accent_soft: 'rgba(150, 175, 255, 0.20)', surface_bg: '#0b0d14', surface_border: 'rgba(255, 255, 255, 0.14)', glow: 'rgba(150, 175, 255, 0.36)', radius_scale: 1.0 }},
    taskbar: {{ tint_hex: '#0d1016', rim_accent: '#96afff', glow: 'rgba(150, 175, 255, 0.34)', drawer_bg: 'rgba(11, 13, 20, 0.88)', drawer_border: 'rgba(255, 255, 255, 0.14)', recommended_style: 'acrylic', opacity: 0.55 }}
  }},
  {{
    id: 'apex-gt', name: 'Apex GT', author: 'Start Up Studio', version: '1.0.0',
    category: 'Motorsport', description: 'Carbon-crimson cockpit glass.',
    surfaces: ['notch', 'dock', 'settings', 'wallpaper', 'widgets', 'taskbar'], builtin: true,
    tokens: {{ accent: '#ff3b4e', accent_soft: 'rgba(255, 59, 78, 0.22)', surface_bg: '#121015', surface_border: 'rgba(255, 72, 92, 0.36)', glow: 'rgba(255, 59, 78, 0.48)', radius_scale: 0.92 }},
    taskbar: {{ tint_hex: '#1c0c12', rim_accent: '#ff3b4e', glow: 'rgba(255, 59, 78, 0.48)', drawer_bg: 'rgba(18, 12, 16, 0.90)', drawer_border: 'rgba(255, 72, 92, 0.38)', recommended_style: 'acrylic', opacity: 0.62 }}
  }},
  {{
    id: 'solar-ki', name: 'Solar Ki', author: 'Start Up Studio', version: '1.0.0',
    category: 'Anime Energy', description: 'Twilight gold aura.',
    surfaces: ['notch', 'dock', 'settings', 'wallpaper', 'widgets', 'taskbar'], builtin: true,
    tokens: {{ accent: '#ffb326', accent_soft: 'rgba(255, 179, 38, 0.24)', surface_bg: '#131022', surface_border: 'rgba(255, 190, 64, 0.38)', glow: 'rgba(255, 146, 24, 0.52)', radius_scale: 1.05 }},
    taskbar: {{ tint_hex: '#1c1528', rim_accent: '#ffb326', glow: 'rgba(255, 146, 24, 0.52)', drawer_bg: 'rgba(19, 16, 34, 0.88)', drawer_border: 'rgba(255, 190, 64, 0.40)', recommended_style: 'acrylic', opacity: 0.58 }}
  }},
  {{
    id: 'chrono-core', name: 'Chrono Core', author: 'Start Up Studio', version: '1.0.0',
    category: 'Sci-Fi Dial', description: 'Emerald reactor glass.',
    surfaces: ['notch', 'dock', 'settings', 'wallpaper', 'widgets', 'taskbar'], builtin: true,
    tokens: {{ accent: '#3df58a', accent_soft: 'rgba(61, 245, 138, 0.22)', surface_bg: '#08140e', surface_border: 'rgba(74, 248, 148, 0.36)', glow: 'rgba(61, 245, 138, 0.48)', radius_scale: 1.0 }},
    taskbar: {{ tint_hex: '#081911', rim_accent: '#3df58a', glow: 'rgba(61, 245, 138, 0.48)', drawer_bg: 'rgba(8, 20, 14, 0.89)', drawer_border: 'rgba(74, 248, 148, 0.38)', recommended_style: 'acrylic', opacity: 0.60 }}
  }}
];
window.mockTaskbarState = {{
  enabled: false, style: 'normal', alignment: 'center', error: null,
  native: {{ alignment: 1, auto_hide: 0, search: 3, task_view: 1, widgets: 1,
    start_layout: 0, recent: 1, recommendations: 1, warnings: [] }}
}};
window.rejectNative = null;
const handleTaskbarMock = async (cmd, args = {{}}, fallback) => {{
  if (cmd === 'settings_get' && location.pathname.endsWith('/index.html')) {{
    return {{...await fallback(cmd,args),bar_open_on_launch:true}};
  }}
  if (cmd === 'skins_list') return structuredClone(MOCK_PACKS);
  if (cmd === 'skins_apply_slot') {{
    window.tbOps.push({{ cmd, ...args }});
    window.mockSkinSlots[args.surface] = args.skinId;
    qa.emit('skins:updated', structuredClone(window.mockSkinSlots));
    return structuredClone(window.mockSkinSlots);
  }}
  if (cmd === 'skins_apply_pack') {{
    window.tbOps.push({{ cmd, ...args }});
    const id = args.skinId;
    for (const k of ['notch', 'dock', 'settings', 'wallpaper', 'widgets', 'taskbar']) {{
      window.mockSkinSlots[k] = id;
    }}
    qa.emit('skins:updated', structuredClone(window.mockSkinSlots));
    return structuredClone(window.mockSkinSlots);
  }}
  if (cmd === 'skins_resolved_surface') {{
    const id = window.mockSkinSlots[args.surface] || 'default';
    const p = MOCK_PACKS.find(x => x.id === id) || MOCK_PACKS[0];
    return {{ surface: args.surface, skin_id: p.id, name: p.name, builtin: true, tokens: p.tokens }};
  }}
  if (cmd === 'taskbar_state') return structuredClone(window.mockTaskbarState);
  if (cmd === 'taskbar_set_native') {{
    window.tbOps.push({{ cmd, ...args }});
    if (window.rejectNative === args.key) throw new Error("Windows refused the selected preference.");
    const native = window.mockTaskbarState.native;
    const max = args.key === 'search' ? 3 : args.key === 'start_layout' ? 2 : 1;
    if (!(args.key in native) || !Number.isInteger(args.value) || args.value < 0 || args.value > max)
      throw new Error("Invalid preference");
    native[args.key] = args.value;
    return null;
  }}
  if (cmd === 'taskbar_revert_now') {{
    window.tbOps.push({{ cmd }});
    window.mockTaskbarState.enabled = false;
    window.mockTaskbarState.style = 'normal';
    return {{ taskbar_enabled: false, taskbar_style: 'normal' }};
  }}
  if (cmd === 'power_action') {{
    window.tbOps.push({{cmd,...args}});
    return null;
  }}
  if (cmd === 'media_action') {{
    const allowed = new Set(['refresh', 'select', 'play', 'next', 'prev', 'seek', 'loop', 'shuffle', 'up', 'down', 'mute', 'volume', 'switch', 'sound']);
    const act = args && args.command && args.command.action;
    if (!act || !allowed.has(act) || ('kind' in (args.command || {{}}))) {{
      throw new Error('Invalid Rust MediaAction schema: ' + JSON.stringify(args));
    }}
    window.tbOps.push({{ cmd, ...args }});
    if (act === 'refresh') {{
      qa.emit('media:state', {{
        selected: 11,
        sessions: [{{ id: 11, source: 'Spotify', title: 'Neon Pulse', artist: 'Synthwave', playing: true, art: '{TINY_PNG}' }}]
      }});
    }}
    return null;
  }}
  return fallback(cmd, args);
}};
if (window.__TAURI__?.core?.invoke) {{
  const prevInvoke = window.__TAURI__.core.invoke;
  window.__TAURI__.core.invoke = (cmd, args = {{}}) => handleTaskbarMock(cmd, args, prevInvoke);
}}
if (window.__TAURI_INTERNALS__?.invoke) {{
  const prevInternals = window.__TAURI_INTERNALS__.invoke;
  window.__TAURI_INTERNALS__.invoke = (cmd, args = {{}}) => handleTaskbarMock(cmd, args, prevInternals);
}}
"""


def test_retired_shells_absent(page):
    dist = here.parent / "dist"
    assert not (dist / "taskbar-island.html").exists()
    assert not (dist / "start-drawer.html").exists()
    s9.ready(page, url, "settings.html")
    s9.tab(page, "Taskbar & Start")
    studio = page.locator("[data-testid='taskbar-studio']")
    expect(studio).to_be_visible()
    for label in ["Floating Island", "Docked Glass", "Living-Glass Start Menu",
                  "Open Start Menu Preview", "Open with Windows Key (Win)"]:
        expect(studio.get_by_text(label, exact=True)).to_have_count(0)
    expect(studio.get_by_role("switch", name="Enable Native Taskbar Styling")).to_be_visible()
    for key in ["alignment", "auto_hide", "search", "task_view", "widgets", "start_layout", "recent", "recommendations"]:
        expect(studio.get_by_test_id(f"native-{key}")).to_be_visible()


def test_native_preferences_and_selective_reset(page):
    s9.ready(page, url, "settings.html")
    s9.tab(page, "Taskbar & Start")
    studio = page.get_by_test_id("taskbar-studio")
    for key, value in [("alignment", 0), ("auto_hide", 1), ("search", 0), ("task_view", 0),
                       ("widgets", 0), ("start_layout", 1), ("recent", 0), ("recommendations", 0)]:
        control = studio.get_by_test_id(f"native-{key}")
        expect(control).to_be_enabled()
        control.select_option(str(value))
        expect(control).to_have_value(str(value))
        expect(studio.get_by_test_id("taskbar-status")).to_contain_text("saved")
    # Reset only alignment and Start layout, leaving Search and auto-hide alone.
    page.evaluate("window.tbOps = []")
    studio.get_by_test_id("reset-alignment").check()
    studio.get_by_test_id("reset-start_layout").check()
    studio.get_by_test_id("taskbar-restore-default").click()
    expect(studio.get_by_test_id("taskbar-status")).to_contain_text("restored")
    assert page.evaluate("tbOps.filter(o=>o.cmd==='taskbar_set_native').map(o=>[o.key,o.value])") == [["alignment",1],["start_layout",0]]
    expect(studio.get_by_test_id("native-search")).to_have_value("0")
    expect(studio.get_by_test_id("native-auto_hide")).to_have_value("1")
    # Failed write refreshes authoritative Windows state rather than pretending success.
    page.evaluate("window.rejectNative = 'search'")
    studio.get_by_test_id("native-search").select_option("3")
    expect(studio.get_by_test_id("taskbar-error")).to_contain_text("refused")
    expect(studio.get_by_test_id("native-search")).to_have_value("0")


def test_skins_studio_all_six_surfaces_unlocked(page):
    s9.ready(page, url, "settings.html")
    s9.tab(page, "Skins")

    for slot_id in ("notch", "dock", "settings", "wallpaper", "widgets", "taskbar"):
        expect(page.locator(f"[data-surface-slot='{slot_id}']")).to_be_visible()
    expect(page.get_by_text("Coming Soon")).to_have_count(0)

    page.locator("[data-apply-surface='apex-gt:taskbar']").click()
    summary = page.locator("[data-testid='skins-mix-summary']")
    expect(summary).to_contain_text("Taskbar: Apex GT")


def test_taskbar_native_finishes_and_unchanged_utilities(page):
    s9.ready(page, url, "settings.html")
    s9.tab(page, "Features")
    utilities = page.locator("[data-testid='power-tools']")
    expect(utilities.get_by_role("switch")).to_have_count(9)
    push = utilities.get_by_role("switch",name="Send selection to phone")
    expect(push).to_have_attribute("aria-checked","false")
    push.click()
    expect(push).to_have_attribute("aria-checked","true")
    # Sprint 30A additions: Safe Mode (privacy) plus the two power tools.
    expect(utilities.get_by_role("switch", name="Screen-Share Safe Mode")).to_have_count(1)
    expect(utilities.get_by_role("switch", name="Pause on headphone disconnect")).to_have_count(1)
    expect(utilities.get_by_role("switch", name="Battery alerts")).to_have_count(1)
    expect(utilities.get_by_role("group", name="Keep Awake").get_by_role("button")).to_have_count(5)
    caps = utilities.get_by_role("switch", name="Caps Lock HUD")
    caps.click()
    expect(caps).to_have_attribute("aria-checked", "false")
    s9.tab(page, "Taskbar & Start")

    studio = page.locator("[data-testid='taskbar-studio']")
    expect(studio).to_be_visible()
    preview = page.locator("[data-testid='taskbar-live-preview']")
    expect(preview).to_be_visible()

    studio.get_by_role("switch", name="Enable Native Taskbar Styling").click()
    for label, style in [("Clear", "clear"), ("Translucent", "translucent"), ("Blur", "blur"), ("Acrylic", "acrylic"), ("Opaque", "opaque")]:
        studio.get_by_role("radiogroup", name="Desktop Taskbar Finish").get_by_role("radio", name=label, exact=True).click()
        expect(preview).to_have_attribute("data-style", style)
    studio.get_by_role("switch", name="Dynamic Maximized Finish").click()
    expect(studio.get_by_role("radiogroup", name="Maximized Window Finish")).to_have_count(0)
    studio.get_by_role("switch", name="Dynamic Maximized Finish").click()
    studio.get_by_role("radiogroup", name="Maximized Window Finish").get_by_role("radio", name="Blur").click()
    studio.get_by_test_id("taskbar-restore-default").click()
    expect(preview).to_have_attribute("data-style", "normal")
    expect(studio.get_by_test_id("taskbar-status")).to_contain_text("restored")
    assert page.evaluate("tbOps.some(o=>o.cmd==='taskbar_revert_now')")



def test_notch_power_utilities(page):
    page.goto(url + "/index.html", wait_until="networkidle")
    page.evaluate("qa.emit('shell:visibility', true)")
    expect(page.locator("#island")).to_have_attribute("data-s", "expanded")
    page.evaluate("qa.emit('power-tools:mic-state', true)")
    expect(page.locator(".power-lights.muted")).to_have_count(1)
    page.get_by_role("button", name="Unmute", exact=True).click()
    page.get_by_role("combobox", name="Keep Awake").select_option("30")
    assert page.evaluate("tbOps.some(o=>o.action==='mic') && tbOps.some(o=>o.action==='awake' && o.minutes===30)")
    page.evaluate("qa.emit('power-tools:state', {awake:1})")
    expect(page.locator(".power-lights.awake")).to_have_count(1)
    page.evaluate("qa.emit('power-tools:hud', 'CAPS LOCK ON')")
    expect(page.locator(".st-notch-toast")).to_have_text("CAPS LOCK ON")
    expect(page.locator(".st-notch-toast")).to_have_count(0, timeout=2500)


def main():
    tests = [
        ("notch_power_utilities", test_notch_power_utilities),
        ("retired_shells_absent", test_retired_shells_absent),
        ("native_preferences_and_selective_reset", test_native_preferences_and_selective_reset),
        ("skins_studio_all_six_surfaces_unlocked", test_skins_studio_all_six_surfaces_unlocked),
        ("taskbar_native_finishes_and_unchanged_utilities", test_taskbar_native_finishes_and_unchanged_utilities),
    ]
    with sync_playwright() as p:
        browser = p.chromium.launch(executable_path=os.environ.get("CHROMIUM_PATH"))
        try:
            for name, fn in tests:
                ctx = browser.new_context(viewport={"width": 1120, "height": 760})
                ctx.add_init_script(desktop.SHELL + MOCK_TASKBAR)
                page = ctx.new_page()
                errors = []
                page.on("pageerror", lambda e: errors.append(f"pageerror: {e}"))
                page.on("console", lambda m: errors.append(f"console.error: {m.text}") if m.type == "error" else None)
                fn(page)
                assert not errors, f"{name} console/page errors: {errors}"
                ctx.close()
                print(f"PASS {name}")
        finally:
            browser.close()
            server.shutdown()
    print(f"Sprint 33 Native Taskbar & Start checks passed ({len(tests)}/{len(tests)}).")


if __name__ == "__main__":
    main()
