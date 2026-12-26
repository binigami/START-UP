"""Taskbar and Start controls with simulated Windows IPC."""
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
s9.baseline.DIST = Path(os.environ.get("GLASS_DIST", here.parent / "dist"))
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
  if (cmd === 'settings_patch') {{
    const result=await fallback(cmd,args);
    window.tbOps.push({{cmd,...args}});
    window.saved={{...window.saved,...args.patch}};
    return result;
  }}
  if (cmd === 'living_action') {{
    window.tbOps.push({{cmd,...args}});
    return args.action==='palette'?'#589ade':null;
  }}
  if (cmd === 'taskbar_reset') {{
    window.tbOps.push({{cmd}});
    return {{living:{{enabled:false,replace:false}},taskbar_style:'acrylic',taskbar_opacity:0.55}};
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
    return {{living:{{enabled:false,replace:false}}, taskbar_enabled: false, taskbar_style: 'normal' }};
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
    dist = s9.baseline.DIST
    assert not (dist / "taskbar-island.html").exists()
    assert not (dist / "start-drawer.html").exists()
    s9.ready(page, url, "settings.html")
    s9.tab(page, "Taskbar & Start")
    studio=page.get_by_test_id("living-studio")
    expect(studio.locator("section")).to_have_count(5)
    expect(studio.get_by_test_id("island")).to_be_disabled()
    expect(studio.get_by_text("Enable Native Taskbar Styling")).to_have_count(0)
    expect(studio.locator("[data-testid^=native-]")).to_have_count(2)


def test_native_preferences_and_recovery(page):
    s9.ready(page,url,"settings.html")
    s9.tab(page,"Taskbar & Start")
    studio=page.get_by_test_id("living-studio")
    for key,value in [("alignment","0"),("auto_hide","1")]:
        control=studio.get_by_test_id("native-"+key)
        control.select_option(value)
        expect(control).to_have_value(value)
    page.evaluate("window.rejectNative='alignment'")
    studio.get_by_test_id("native-alignment").select_option("1")
    expect(studio.get_by_role("alert")).to_contain_text("refused")
    for name in ["Taskbar","Start"]:
        studio.get_by_text("Open Windows "+name+" Settings").click()
    for name in ["Restore Native Windows Taskbar Now","Reset Adaptive Taskbar Defaults"]:
        studio.get_by_text(name).click()
    page.wait_for_function("tbOps.some(o=>o.cmd==='taskbar_reset')")
    assert page.evaluate("tbOps.some(o=>o.cmd==='taskbar_revert_now')")
    assert page.evaluate("tbOps.filter(o=>o.action==='system').map(o=>o.value)")==["taskbar","personalization-start"]
    expect(studio.get_by_test_id("native-auto_hide")).to_have_value("1")


def test_skins_studio_all_six_surfaces_unlocked(page):
    s9.ready(page, url, "settings.html")
    s9.tab(page, "Skins")

    for slot_id in ("notch", "dock", "settings", "wallpaper", "widgets", "taskbar"):
        expect(page.locator(f"[data-surface-slot='{slot_id}']")).to_be_visible()
    expect(page.get_by_text("Coming Soon")).to_have_count(0)

    page.locator("[data-apply-surface='apex-gt:taskbar']").click()
    summary = page.locator("[data-testid='skins-mix-summary']")
    expect(summary).to_contain_text("Taskbar: Apex GT")


def test_adaptive_controls_and_unchanged_utilities(page):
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

    studio=page.get_by_test_id("living-studio")
    studio.get_by_role("switch",name="Adaptive taskbar").click()
    def saved(key,value):
        page.wait_for_function("([k,v])=>window.saved && (k in saved ? saved[k] : saved.living?.[k])===v",arg=[key,value],timeout=4000)
    def choose(group,label):
        studio.get_by_role("radiogroup",name=group,exact=True).get_by_role("radio",name=label,exact=True).click()
    saved("enabled",True)
    for label in ["Clear","Translucent","Blur","Acrylic","Opaque"]:
        choose("Glass finish",label)
        saved("taskbar_style",label.lower())
        expect(studio.locator(".tb-scene span")).to_have_attribute("data-finish",label.lower())
    for label in ["Comfortable","Compact","Standard"]:
        choose("Bar size / density",label)
        saved("density",label.lower())
    for name,key,n in [("Glass opacity","taskbar_opacity",.15),("Floating margin","margin",4)]:
        studio.get_by_role("slider",name=name).press("Home")
        saved(key,n)
    for label,value in [("Auto-hide bar","auto_hide"),("Acrylic","acrylic"),("Opaque","opaque")]:
        choose("Maximized finish",label)
        saved("taskbar_maximized_style",value)
    choose("App icon style","Monochrome")
    saved("taskbar_icon_style","monochrome")
    studio.get_by_text("Resample Wallpaper").click()
    choose("Color source","Skin Pack")
    studio.locator("select[aria-label='Skin Pack']").select_option("apex-gt")
    page.wait_for_function("mockSkinSlots.taskbar==='apex-gt'")
    saved("taskbar_use_skin_tint",True)
    choose("Color source","Custom Tint")
    studio.get_by_label("#437dec").click()
    saved("taskbar_tint_hex","#437dec")
    studio.locator("input[type=color]").fill("#abcdef")
    saved("taskbar_tint_hex","#abcdef")
    choose("Color source","Match Wallpaper")
    saved("manual",False)
    for label,key in [("Also open","solo"),("Glass Start","start"),("CPU","cpu"),("RAM","ram"),("System Telemetry","telemetry"),("Now Playing","media"),("24-hour","hour24"),("Show clock","seconds"),("Show date","date"),("Icon hover","bounce"),("System tray","tray"),("Specular","rim"),("Focus 25","timer"),("Frosted Clipboard","clipboard"),("Glass Alt","switcher"),("Live DWM","thumbnails"),("Maximized window","taskbar_dynamic_maximized")]:
        toggle=studio.get_by_role("switch",name=label)
        value=toggle.get_attribute("aria-checked")!="true"
        toggle.click()
        saved(key,value)
    for name in ["Start","Hub","Quick Settings","Clipboard","Switcher"]:
        studio.get_by_text("Test Open "+name,exact=True).click()
    page.wait_for_function("tbOps.filter(o=>o.action==='open').length===5")
    assert page.evaluate("tbOps.filter(o=>o.action==='open').map(o=>o.value)")==["start","hub","quick","clipboard","switch"]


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
        ("native_preferences_and_recovery", test_native_preferences_and_recovery),
        ("skins_studio_all_six_surfaces_unlocked", test_skins_studio_all_six_surfaces_unlocked),
        ("adaptive_controls_and_unchanged_utilities", test_adaptive_controls_and_unchanged_utilities),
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
    print(f"Adaptive Taskbar & Start checks passed ({len(tests)}/{len(tests)}).")


if __name__ == "__main__":
    main()
