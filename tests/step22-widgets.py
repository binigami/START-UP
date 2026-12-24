"""Step 22: Living-Glass Desktop Widgets Engine — widgets.html surface (5 widgets,
skin hot-swap, scratchpad + snippet copy, 12px drag-and-snap, occlusion pause),
Skins Studio Widgets slot mix-and-match, and Settings Widgets Studio controls."""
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

MOCK_WIDGETS = """
window.wgOps = [];
window.mockSkinSlots = {
  notch: 'default',
  dock: 'default',
  settings: 'default',
  wallpaper: 'default',
  widgets: 'default',
  taskbar: 'default'
};
const MOCK_PACKS_WG = [
  {
    id: 'default', name: 'Obsidian Studio', author: 'Start Up Studio', version: '1.0.0',
    category: 'Studio', description: 'Signature dark living glass.',
    surfaces: ['notch', 'dock', 'settings', 'wallpaper', 'widgets'], builtin: true,
    tokens: { accent: '#96afff', accent_soft: 'rgba(150, 175, 255, 0.20)', surface_bg: '#0b0d14', surface_border: 'rgba(255, 255, 255, 0.14)', glow: 'rgba(150, 175, 255, 0.36)', radius_scale: 1.0 },
    widgets: { card_bg: 'rgba(11, 13, 20, 0.82)', card_border: 'rgba(255, 255, 255, 0.14)', accent: '#96afff', glow: 'rgba(150, 175, 255, 0.36)', clock_style: 'studio-clean', radius_scale: 1.0 }
  },
  {
    id: 'apex-gt', name: 'Apex GT', author: 'Start Up Studio', version: '1.0.0',
    category: 'Motorsport', description: 'Carbon-crimson cockpit.',
    surfaces: ['notch', 'dock', 'settings', 'wallpaper', 'widgets'], builtin: true,
    tokens: { accent: '#ff3b4e', accent_soft: 'rgba(255, 59, 78, 0.22)', surface_bg: '#121015', surface_border: 'rgba(255, 72, 92, 0.36)', glow: 'rgba(255, 59, 78, 0.48)', radius_scale: 0.92 },
    widgets: { card_bg: 'rgba(18, 16, 21, 0.86)', card_border: 'rgba(255, 72, 92, 0.36)', accent: '#ff3b4e', glow: 'rgba(255, 59, 78, 0.48)', clock_style: 'cockpit-mono', radius_scale: 0.92 }
  },
  {
    id: 'solar-ki', name: 'Solar Ki', author: 'Start Up Studio', version: '1.0.0',
    category: 'Anime Energy', description: 'Twilight Ki aura.',
    surfaces: ['notch', 'dock', 'settings', 'wallpaper', 'widgets'], builtin: true,
    tokens: { accent: '#ffb326', accent_soft: 'rgba(255, 179, 38, 0.24)', surface_bg: '#131022', surface_border: 'rgba(255, 190, 64, 0.38)', glow: 'rgba(255, 146, 24, 0.52)', radius_scale: 1.05 },
    widgets: { card_bg: 'rgba(19, 16, 34, 0.84)', card_border: 'rgba(255, 190, 64, 0.38)', accent: '#ffb326', glow: 'rgba(255, 146, 24, 0.52)', clock_style: 'aura-radiant', radius_scale: 1.08 }
  },
  {
    id: 'chrono-core', name: 'Chrono Core', author: 'Start Up Studio', version: '1.0.0',
    category: 'Sci-Fi Dial', description: 'Emerald reactor.',
    surfaces: ['notch', 'dock', 'settings', 'wallpaper', 'widgets'], builtin: true,
    tokens: { accent: '#3df58a', accent_soft: 'rgba(61, 245, 138, 0.22)', surface_bg: '#08140e', surface_border: 'rgba(74, 248, 148, 0.36)', glow: 'rgba(61, 245, 138, 0.48)', radius_scale: 1.0 },
    widgets: { card_bg: 'rgba(8, 20, 14, 0.85)', card_border: 'rgba(74, 248, 148, 0.36)', accent: '#3df58a', glow: 'rgba(61, 245, 138, 0.48)', clock_style: 'chrono-dial', radius_scale: 1.0 }
  }
];
window.mockWgState = {
  enabled: true,
  locked: false,
  snap_grid: 12,
  opacity: 0.92,
  monitor: 'primary',
  edit_mode: false,
  occluded: false,
  reduce_motion: false,
  items: [
    { id: 'clock', kind: 'clock', enabled: true, x: 36, y: 48, w: 288, h: 156 },
    { id: 'system', kind: 'system', enabled: true, x: 36, y: 216, w: 288, h: 156 },
    { id: 'media', kind: 'media', enabled: true, x: 36, y: 384, w: 288, h: 144 },
    { id: 'scratchpad', kind: 'scratchpad', enabled: true, x: 336, y: 48, w: 312, h: 240 },
    { id: 'focus', kind: 'focus', enabled: true, x: 336, y: 300, w: 312, h: 168 }
  ],
  scratchpad_text: 'Initial note',
  pinned_snippets: [
    { id: 's-email', label: 'Email', value: 'studio@example.test' },
    { id: 's-id', label: 'Student ID', value: 'STU-2026-042' }
  ],
  skin_id: 'default',
  skin_name: 'Obsidian Studio',
  tokens: MOCK_PACKS_WG[0].tokens,
  card_bg: MOCK_PACKS_WG[0].widgets.card_bg,
  card_border: MOCK_PACKS_WG[0].widgets.card_border,
  accent: MOCK_PACKS_WG[0].widgets.accent,
  glow: MOCK_PACKS_WG[0].widgets.glow,
  clock_style: MOCK_PACKS_WG[0].widgets.clock_style,
  radius_scale: 1.0,
  power_state: { occluded: false, reason: 'active' }
};
const handleWgMock = async (cmd, args = {}, fallback) => {
  if (cmd === 'skins_list') return structuredClone(MOCK_PACKS_WG);
  if (cmd === 'skins_apply_slot') {
    window.wgOps.push({ cmd, ...args });
    window.mockSkinSlots[args.surface] = args.skinId;
    if (args.surface === 'widgets') {
      const p = MOCK_PACKS_WG.find(x => x.id === args.skinId) || MOCK_PACKS_WG[0];
      window.mockWgState.skin_id = p.id;
      window.mockWgState.skin_name = p.name;
      window.mockWgState.tokens = p.tokens;
      window.mockWgState.card_bg = p.widgets.card_bg;
      window.mockWgState.card_border = p.widgets.card_border;
      window.mockWgState.accent = p.widgets.accent;
      window.mockWgState.glow = p.widgets.glow;
      window.mockWgState.clock_style = p.widgets.clock_style;
      window.mockWgState.radius_scale = p.widgets.radius_scale;
      qa.emit('widgets:updated', structuredClone(window.mockWgState));
    }
    qa.emit('skins:updated', structuredClone(window.mockSkinSlots));
    return structuredClone(window.mockSkinSlots);
  }
  if (cmd === 'skins_apply_pack') {
    window.wgOps.push({ cmd, ...args });
    const id = args.skinId;
    if (id === 'default') {
      window.mockSkinSlots = { notch: 'default', dock: 'default', settings: 'default', wallpaper: 'default', widgets: 'default', taskbar: 'default' };
    } else {
      for (const k of ['notch', 'dock', 'settings', 'wallpaper', 'widgets']) window.mockSkinSlots[k] = id;
    }
    qa.emit('skins:updated', structuredClone(window.mockSkinSlots));
    return structuredClone(window.mockSkinSlots);
  }
  if (cmd === 'widgets_state') return structuredClone(window.mockWgState);
  if (cmd === 'widgets_system_glance') {
    return { cpu_pct: 24, ram_pct: 58, ram_used_mb: 9400, ram_total_mb: 16384, battery_pct: 86, battery_charging: true, on_battery: false };
  }
  if (cmd === 'widgets_update_layout') {
    window.wgOps.push({ cmd, items: structuredClone(args.items) });
    window.mockWgState.items = structuredClone(args.items);
    const merged = await fallback('settings_patch', { patch: { widgets_items: args.items } });
    return merged;
  }
  if (cmd === 'widgets_scratchpad_save') {
    window.wgOps.push({ cmd, text: args.text, snippets: structuredClone(args.snippets) });
    const patch = {};
    if (typeof args.text === 'string') {
      window.mockWgState.scratchpad_text = args.text;
      patch.scratchpad_text = args.text;
    }
    if (Array.isArray(args.snippets)) {
      window.mockWgState.pinned_snippets = structuredClone(args.snippets);
      patch.pinned_snippets = args.snippets;
    }
    return fallback('settings_patch', { patch });
  }
  if (cmd === 'widgets_copy_snippet') {
    window.wgOps.push({ cmd, value: args.value });
    if (window.__failNextCopy) {
      window.__failNextCopy = false;
      return Promise.reject(new Error('Clipboard locked'));
    }
    return null;
  }
  if (cmd === 'widgets_set_edit_mode') {
    window.wgOps.push({ cmd, editMode: args.editMode });
    window.mockWgState.edit_mode = !!args.editMode;
    return window.mockWgState.edit_mode;
  }
  if (cmd === 'focus_action') {
    window.wgOps.push({ cmd, ...args });
    return { phase: args.action === 'toggle' ? 'running' : 'idle', preset: '25m', total_secs: 1500, remaining_secs: 1500, is_break: false };
  }
  if (cmd === 'media_action') {
    const allowed = new Set(['refresh', 'select', 'play', 'next', 'prev', 'seek', 'loop', 'shuffle', 'up', 'down', 'mute', 'volume', 'switch', 'sound']);
    const act = args && args.command && args.command.action;
    if (!act || !allowed.has(act) || ('kind' in (args.command || {}))) {
      throw new Error('Invalid Rust MediaAction schema: ' + JSON.stringify(args));
    }
    window.wgOps.push({ cmd, ...args });
    if (act === 'refresh') {
      qa.emit('media:state', {
        selected: 7,
        sessions: [{ id: 7, source: 'Spotify', title: 'Midnight Drive', artist: 'Studio Synth', playing: true, art: null }]
      });
    }
    return null;
  }
  return fallback(cmd, args);
};
if (window.__TAURI__?.core?.invoke) {
  const prevInvoke = window.__TAURI__.core.invoke;
  window.__TAURI__.core.invoke = (cmd, args = {}) => handleWgMock(cmd, args, prevInvoke);
}
if (window.__TAURI_INTERNALS__?.invoke) {
  const prevInternals = window.__TAURI_INTERNALS__.invoke;
  window.__TAURI_INTERNALS__.invoke = (cmd, args = {}) => handleWgMock(cmd, args, prevInternals);
}
"""


def test_widgets_surface_rendering_skins_scratchpad_drag_and_occlusion(page):
    page.set_viewport_size({"width": 1280, "height": 720})
    page.goto(f"{url}/widgets.html")

    stage = page.locator("#widgets-stage")
    expect(stage).to_be_visible()

    # All 5 built-in widgets render cleanly
    for wid in ("clock", "system", "media", "scratchpad", "focus"):
        expect(page.locator(f"[data-widget-id='{wid}']")).to_be_visible()

    clock = page.locator("[data-widget-id='clock']")
    before = clock.bounding_box()
    page.evaluate("window.__WIDGETS_SURFACE__.applyState({viewport:[16,24,1920,1032]})")
    shifted = clock.bounding_box()
    assert abs(before["x"] - shifted["x"] - 16) < 1
    assert abs(before["y"] - shifted["y"] - 24) < 1
    page.evaluate("window.__WIDGETS_SURFACE__.applyState({viewport:[0,0,1920,1032]})")

    # System glance populates live CPU / RAM / Battery metrics
    expect(page.locator("[data-testid='widget-sys-cpu']")).to_have_text("24%")
    expect(page.locator("[data-testid='widget-sys-ram']")).to_contain_text("58%")
    expect(page.locator("[data-testid='widget-sys-battery']")).to_contain_text("86%")

    # Now Playing syncs from real media:state { sessions, selected } and sends exact Rust Action keys
    expect(page.locator("[data-testid='widget-media-title']")).to_have_text("Midnight Drive")
    expect(page.locator("[data-testid='widget-media-artist']")).to_have_text("Studio Synth")
    expect(page.locator("[data-testid='widget-media-toggle']")).to_have_text("Pause")
    page.locator("[data-testid='widget-media-prev']").click()
    page.locator("[data-testid='widget-media-toggle']").click()
    page.locator("[data-testid='widget-media-next']").click()
    media_actions = page.evaluate("window.wgOps.filter(o => o.cmd === 'media_action').map(o => o.command.action)")
    assert "prev" in media_actions and "play" in media_actions and "next" in media_actions, f"missing exact media actions: {media_actions}"

    # Skin hot-swap across apex-gt, solar-ki, and chrono-core
    for skin_id, accent, clock_style in (
        ("apex-gt", "#ff3b4e", "cockpit-mono"),
        ("solar-ki", "#ffb326", "aura-radiant"),
        ("chrono-core", "#3df58a", "chrono-dial"),
    ):
        page.evaluate(
            """([sid, acc, cs]) => {
              const cur = window.__WIDGETS_SURFACE__.getState();
              window.__WIDGETS_SURFACE__.applyState({
                ...cur,
                skin_id: sid,
                accent: acc,
                clock_style: cs
              });
            }""",
            [skin_id, accent, clock_style],
        )
        expect(stage).to_have_attribute("data-skin", skin_id)
        expect(stage).to_have_attribute("data-clock-style", clock_style)
        got_accent = page.evaluate(
            "getComputedStyle(document.getElementById('widgets-stage')).getPropertyValue('--skin-accent').trim()"
        )
        assert got_accent == accent, f"expected {accent}, got {got_accent!r}"

    # Quick Scratchpad typing persists via widgets_scratchpad_save
    ta = page.locator("[data-testid='widget-scratchpad-textarea']")
    ta.fill("Buy coffee & review PR")
    page.wait_for_timeout(450)
    saved_ops = page.evaluate("window.wgOps.filter(o => o.cmd === 'widgets_scratchpad_save')")
    assert saved_ops and saved_ops[-1]["text"] == "Buy coffee & review PR", f"scratchpad save missing: {saved_ops}"

    draft = "é" * 8193
    ta.fill(draft)
    expect(page.locator(".wg-byte-count")).to_have_text("Over 16 KiB limit — not saved")
    ta.blur()
    expect(ta).to_have_value(draft)
    assert not page.evaluate("window.wgOps.some(o=>o.cmd==='widgets_scratchpad_save' && o.text?.length===8193)")
    ta.fill("Buy coffee & review PR")
    ta.blur()

    # 1-click snippet copy invokes widgets_copy_snippet and flashes "Copied ✓" only on Ok
    snip_btn = page.locator("[data-testid='widget-snippet-copy-s-email']")
    snip_btn.click()
    expect(snip_btn).to_have_text("Copied ✓")
    copy_ops = page.evaluate("window.wgOps.filter(o => o.cmd === 'widgets_copy_snippet')")
    assert copy_ops and copy_ops[-1]["value"] == "studio@example.test", f"snippet copy missing: {copy_ops}"

    # Failed copy must NOT falsely show "Copied ✓"
    page.evaluate("window.__failNextCopy = true")
    snip_btn2 = page.locator("[data-testid='widget-snippet-copy-s-id']")
    snip_btn2.click()
    expect(snip_btn2).to_have_text("Copy failed")

    # Drag-and-snap widget to 12px grid
    handle = page.locator("[data-testid='widget-handle-clock']")
    box = handle.bounding_box()
    assert box is not None
    page.mouse.move(box["x"] + 20, box["y"] + 8)
    page.mouse.down()
    page.mouse.move(box["x"] + 20 + 67, box["y"] + 8 + 41, steps=5)
    page.mouse.up()

    layout_ops = page.evaluate("window.wgOps.filter(o => o.cmd === 'widgets_update_layout')")
    assert layout_ops, "expected widgets_update_layout after drag"
    clock_item = [x for x in layout_ops[-1]["items"] if x["id"] == "clock"][0]
    assert clock_item["x"] % 12 == 0 and clock_item["y"] % 12 == 0, f"expected 12px snap, got {clock_item}"
    assert clock_item["x"] != 36 or clock_item["y"] != 48, "expected widget to move"

    # Occlusion auto-pause sets data-occluded=true and pauses animations
    page.evaluate("qa.emit('widgets:power_state', { occluded: true, reason: 'fullscreen' })")
    expect(stage).to_have_attribute("data-occluded", "true")
    page.evaluate("qa.emit('widgets:power_state', { occluded: false, reason: 'active' })")
    expect(stage).to_have_attribute("data-occluded", "false")


def test_skins_studio_unlocks_widgets_slot_independently(page):
    s9.ready(page, url, "settings.html")
    s9.tab(page, "Skins")

    # Widgets & Taskbar slots are unlocked; zero Coming Soon placeholders remain
    widgets_sel = page.locator("[data-surface-slot='widgets']")
    expect(widgets_sel).to_be_visible()
    expect(page.locator("[data-surface-slot='taskbar']")).to_be_visible()
    expect(page.get_by_text("Coming Soon")).to_have_count(0)

    # Mix & Match: Widgets = chrono-core independently of Notch/Dock/Settings/Wallpaper
    page.locator("[data-apply-surface='chrono-core:widgets']").click()
    summary = page.locator("[data-testid='skins-mix-summary']")
    expect(summary).to_contain_text("Widgets: Chrono Core")
    expect(summary).to_contain_text("Notch: Obsidian Studio")
    expect(summary).to_contain_text("Wallpaper: Obsidian Studio")


def test_settings_widgets_studio_controls_and_snippets(page):
    s9.ready(page, url, "settings.html")
    s9.tab(page, "Widgets")

    studio = page.locator("[data-testid='widgets-studio']")
    expect(studio).to_be_visible()

    # Master enable toggle
    enable_sw = page.get_by_role("switch", name="Enable Desktop Widgets")
    expect(enable_sw).to_have_attribute("aria-checked", "false")
    enable_sw.click()
    expect(enable_sw).to_have_attribute("aria-checked", "true")
    expect(page.locator("[data-testid='widgets-status-pill']")).to_contain_text("Active")

    # Individual widget toggle hides it from layout preview
    expect(page.locator("[data-preview-widget='focus']")).to_be_visible()
    focus_sw = page.locator("[data-widget-toggle='focus']").get_by_role("switch")
    focus_sw.click()
    expect(page.locator("[data-preview-widget='focus']")).to_have_count(0)

    # Lock Positions toggle
    lock_sw = page.get_by_role("switch", name="Lock Positions")
    lock_sw.click()
    expect(lock_sw).to_have_attribute("aria-checked", "true")

    # Opacity slider
    slider = page.locator("#wg-opacity-slider")
    slider.fill("75")
    expect(page.locator("[data-testid='widgets-opacity-value']")).to_have_text("75%")

    # Pinned Snippets manager adds a snippet cleanly
    page.get_by_label("New snippet label").fill("Work Email")
    page.get_by_label("New snippet value").fill("dev@startup.test")
    page.locator("[data-testid='widgets-snippet-submit']").click()
    expect(page.locator("[data-testid='widgets-snippet-list']")).to_contain_text("Work Email")
    expect(page.locator("[data-testid='widgets-snippet-list']")).to_contain_text("dev@startup.test")


def main():
    tests = [
        ("widgets_surface_rendering_skins_scratchpad_drag_and_occlusion", test_widgets_surface_rendering_skins_scratchpad_drag_and_occlusion),
        ("skins_studio_unlocks_widgets_slot_independently", test_skins_studio_unlocks_widgets_slot_independently),
        ("settings_widgets_studio_controls_and_snippets", test_settings_widgets_studio_controls_and_snippets),
    ]
    with sync_playwright() as p:
        browser = p.chromium.launch()
        try:
            for name, fn in tests:
                ctx = browser.new_context(viewport={"width": 1120, "height": 760})
                ctx.add_init_script(desktop.SHELL + MOCK_WIDGETS)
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
    print(f"Step 22 Widgets checks passed ({len(tests)}/{len(tests)}).")


if __name__ == "__main__":
    main()
