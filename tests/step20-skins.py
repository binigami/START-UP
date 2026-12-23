"""Step 20: Modular Mix-and-Match .startskin Skin Engine, Settings Skins Studio,
and independent per-surface Notch / Dock / Settings skin runtime checks."""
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

MOCK_SKINS = """
window.skinOps = [];
window.mockSkinSlots = {
  notch: 'default',
  dock: 'default',
  settings: 'default',
  wallpaper: 'default',
  widgets: 'default',
  taskbar: 'default'
};
const MOCK_PACKS = [
  {
    id: 'default', name: 'Obsidian Studio', author: 'Start Up Studio', version: '1.0.0',
    category: 'Studio', description: 'Signature dark living glass with the original sleeping cat mascot.',
    surfaces: ['notch', 'dock', 'settings', 'wallpaper', 'widgets', 'taskbar'], builtin: true,
    tokens: { accent: '#96afff', accent_soft: 'rgba(150, 175, 255, 0.20)', surface_bg: '#0b0d14', surface_border: 'rgba(255, 255, 255, 0.14)', glow: 'rgba(150, 175, 255, 0.36)', radius_scale: 1.0 }
  },
  {
    id: 'apex-gt', name: 'Apex GT', author: 'Start Up Studio', version: '1.0.0',
    category: 'Motorsport', description: 'Carbon-crimson tachometer notch, alloy-spoke caliper wheel, and dark cockpit glass.',
    surfaces: ['notch', 'dock', 'settings', 'wallpaper', 'widgets', 'taskbar'], builtin: true,
    tokens: { accent: '#ff3b4e', accent_soft: 'rgba(255, 59, 78, 0.22)', surface_bg: '#121015', surface_border: 'rgba(255, 72, 92, 0.36)', glow: 'rgba(255, 59, 78, 0.48)', radius_scale: 0.92 },
    notch: { label: 'RPM Tachometer', builtin_mascot: 'apex-gt' },
    dock: { wheel_style: 'alloy-caliper', rim_accent: '#ff3b4e', builtin_emblem: 'apex-gt' },
    settings: { card_tint: 'rgba(255, 59, 78, 0.08)', backdrop_style: 'carbon-cockpit' }
  },
  {
    id: 'solar-ki', name: 'Solar Ki', author: 'Start Up Studio', version: '1.0.0',
    category: 'Anime Energy', description: 'Radiant amber-gold Ki energy orb, luminous star-core radial wheel, and twilight aura.',
    surfaces: ['notch', 'dock', 'settings', 'wallpaper', 'widgets', 'taskbar'], builtin: true,
    tokens: { accent: '#ffb326', accent_soft: 'rgba(255, 179, 38, 0.24)', surface_bg: '#131022', surface_border: 'rgba(255, 190, 64, 0.38)', glow: 'rgba(255, 146, 24, 0.52)', radius_scale: 1.05 },
    notch: { label: 'Ki Energy Orb', builtin_mascot: 'solar-ki' },
    dock: { wheel_style: 'star-core', rim_accent: '#ffb326', builtin_emblem: 'solar-ki' },
    settings: { card_tint: 'rgba(255, 179, 38, 0.09)', backdrop_style: 'twilight-aura' }
  },
  {
    id: 'chrono-core', name: 'Chrono Core', author: 'Start Up Studio', version: '1.0.0',
    category: 'Sci-Fi Dial', description: 'Emerald-core reactor emblem, sci-fi chronometer radial dial, and laboratory glass.',
    surfaces: ['notch', 'dock', 'settings', 'wallpaper', 'widgets', 'taskbar'], builtin: true,
    tokens: { accent: '#3df58a', accent_soft: 'rgba(61, 245, 138, 0.22)', surface_bg: '#08140e', surface_border: 'rgba(74, 248, 148, 0.36)', glow: 'rgba(61, 245, 138, 0.48)', radius_scale: 1.0 },
    notch: { label: 'Reactor Core', builtin_mascot: 'chrono-core' },
    dock: { wheel_style: 'chrono-dial', rim_accent: '#3df58a', builtin_emblem: 'chrono-core' },
    settings: { card_tint: 'rgba(61, 245, 138, 0.08)', backdrop_style: 'emerald-lab' }
  },
  {
    id: 'neon-cyber', name: 'Neon Cyber', author: 'Start Up Studio', version: '1.0.0',
    category: 'Synthwave', description: 'Electric cyan and hot magenta synthwave glass, neon horizon grid, and geometric cyber-visor notch.',
    surfaces: ['notch', 'dock', 'settings', 'wallpaper', 'widgets', 'taskbar'], builtin: true,
    tokens: { accent: '#00f0ff', accent_soft: 'rgba(0, 240, 255, 0.24)', surface_bg: '#0b0818', surface_border: 'rgba(255, 43, 214, 0.42)', glow: 'rgba(0, 240, 255, 0.52)', radius_scale: 0.96 },
    notch: { label: 'Cyber Visor', builtin_mascot: 'neon-cyber' },
    dock: { wheel_style: 'synth-grid', rim_accent: '#ff2bd6', builtin_emblem: 'neon-cyber' },
    settings: { card_tint: 'rgba(255, 43, 214, 0.08)', backdrop_style: 'neon-synthwave' }
  },
  {
    id: 'nord-frost', name: 'Nord Frost', author: 'Start Up Studio', version: '1.0.0',
    category: 'Arctic Minimal', description: 'Minimalist arctic studio glass in frost-ice blue and slate-obsidian with aurora mist and crystalline diamond notch.',
    surfaces: ['notch', 'dock', 'settings', 'wallpaper', 'widgets', 'taskbar'], builtin: true,
    tokens: { accent: '#88c0d0', accent_soft: 'rgba(136, 192, 208, 0.22)', surface_bg: '#141923', surface_border: 'rgba(136, 192, 208, 0.34)', glow: 'rgba(129, 161, 193, 0.42)', radius_scale: 1.04 },
    notch: { label: 'Frost Crystal', builtin_mascot: 'nord-frost' },
    dock: { wheel_style: 'arctic-ring', rim_accent: '#88c0d0', builtin_emblem: 'nord-frost' },
    settings: { card_tint: 'rgba(136, 192, 208, 0.07)', backdrop_style: 'arctic-studio' }
  }
];
const handleSkinsMock = async (cmd, args = {}, fallback) => {
  if (cmd === 'skins_list') return structuredClone(MOCK_PACKS);
  if (cmd === 'skins_import_pick') {
    throw new Error('Blocked executable or active content assets/payload.js inside .startskin archive.');
  }
  if (cmd === 'skins_export_pack') {
    window.skinOps.push({ cmd, ...args });
    const id = args.skinId || 'default';
    return {
      path: `C:\\\\Users\\\\Demo\\\\${id}.startskin`,
      filename: `${id}.startskin`,
      id: `${id}-pack`,
      name: id,
      bytes: 1420
    };
  }
  if (cmd === 'skins_export_mix') {
    window.skinOps.push({ cmd, ...args });
    const slug = String(args.name || 'my-mix').toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '') || 'my-mix';
    return {
      path: `C:\\\\Users\\\\Demo\\\\${slug}.startskin`,
      filename: `${slug}.startskin`,
      id: slug,
      name: args.name || 'My Mix',
      bytes: 1680
    };
  }
  if (cmd === 'skins_apply_slot') {
    window.skinOps.push({ cmd, ...args });
    window.mockSkinSlots[args.surface] = args.skinId;
    qa.emit('skins:updated', structuredClone(window.mockSkinSlots));
    return structuredClone(window.mockSkinSlots);
  }
  if (cmd === 'skins_apply_pack') {
    window.skinOps.push({ cmd, ...args });
    const id = args.skinId;
    if (id === 'default') {
      window.mockSkinSlots = { notch: 'default', dock: 'default', settings: 'default', wallpaper: 'default', widgets: 'default', taskbar: 'default' };
    } else {
      window.mockSkinSlots.notch = id;
      window.mockSkinSlots.dock = id;
      window.mockSkinSlots.settings = id;
      window.mockSkinSlots.wallpaper = id;
      window.mockSkinSlots.widgets = id;
      window.mockSkinSlots.taskbar = id;
    }
    qa.emit('skins:updated', structuredClone(window.mockSkinSlots));
    return structuredClone(window.mockSkinSlots);
  }
  if (cmd === 'skins_resolved_surface') {
    const id = window.mockSkinSlots[args.surface] || 'default';
    const p = MOCK_PACKS.find(x => x.id === id) || MOCK_PACKS[0];
    return {
      surface: args.surface,
      skin_id: p.id,
      name: p.name,
      builtin: p.builtin,
      tokens: p.tokens,
      builtin_mascot: p.notch?.builtin_mascot ?? null,
      label: p.notch?.label ?? null,
      wheel_style: p.dock?.wheel_style ?? null,
      rim_accent: p.dock?.rim_accent ?? null,
      builtin_emblem: p.dock?.builtin_emblem ?? null,
      card_tint: p.settings?.card_tint ?? null,
      backdrop_style: p.settings?.backdrop_style ?? null
    };
  }
  return fallback(cmd, args);
};
if (window.__TAURI__?.core?.invoke) {
  const prevInvoke = window.__TAURI__.core.invoke;
  window.__TAURI__.core.invoke = (cmd, args = {}) => handleSkinsMock(cmd, args, prevInvoke);
}
if (window.__TAURI_INTERNALS__?.invoke) {
  const prevInternals = window.__TAURI_INTERNALS__.invoke;
  window.__TAURI_INTERNALS__.invoke = (cmd, args = {}) => handleSkinsMock(cmd, args, prevInternals);
}
"""


def test_settings_skins_studio_mix_and_match_and_import_error(page):
    s9.ready(page, url, "settings.html")
    s9.tab(page, "Skins")

    studio = page.locator("[data-testid='skins-studio']")
    expect(studio).to_be_visible()

    # All 6 built-in packs are rendered
    for pack_id in ("default", "apex-gt", "solar-ki", "chrono-core", "neon-cyber", "nord-frost"):
        expect(page.locator(f"[data-skin-card='{pack_id}']")).to_be_visible()

    # All 6 surface slots are unlocked (zero Coming Soon placeholders remain)
    for slot_id in ("notch", "dock", "settings", "wallpaper", "widgets", "taskbar"):
        expect(page.locator(f"[data-surface-slot='{slot_id}']")).to_be_visible()
    expect(page.get_by_text("Coming Soon")).to_have_count(0)

    # Mix & Match: Notch = solar-ki, Dock = chrono-core, Settings = apex-gt, Wallpaper = neon-cyber, Widgets = nord-frost
    page.locator("[data-apply-surface='solar-ki:notch']").click()
    page.locator("[data-apply-surface='chrono-core:dock']").click()
    page.locator("[data-apply-surface='apex-gt:settings']").click()
    page.locator("[data-apply-surface='neon-cyber:wallpaper']").click()
    page.locator("[data-apply-surface='nord-frost:widgets']").click()

    summary = page.locator("[data-testid='skins-mix-summary']")
    expect(summary).to_contain_text("Notch: Solar Ki")
    expect(summary).to_contain_text("Dock: Chrono Core")
    expect(summary).to_contain_text("Settings: Apex GT")
    expect(summary).to_contain_text("Wallpaper: Neon Cyber")
    expect(summary).to_contain_text("Widgets: Nord Frost")

    # Settings shell independently wears apex-gt
    expect(page.locator(".shell.studio")).to_have_attribute("data-skin-pack", "apex-gt")

    # Export My Mix inline flow (zero window.prompt)
    page.locator("[data-testid='skins-export-mix-toggle']").click()
    expect(page.locator("[data-testid='skins-mix-export-form']")).to_be_visible()
    page.locator("[data-testid='skins-mix-name']").fill("Synth Frost Loadout")
    page.locator("[data-testid='skins-mix-author']").fill("QA Designer")
    page.locator("[data-testid='skins-mix-submit']").click()

    status = page.locator("[data-testid='skins-status']")
    expect(status).to_be_visible()
    expect(status).to_contain_text("Exported synth-frost-loadout.startskin")
    expect(page.locator("[data-testid='skins-mix-export-form']")).to_have_count(0)

    # Per-pack 1-click Export invokes skins_export_pack cleanly
    page.locator("[data-export-pack='neon-cyber']").click()
    expect(status).to_contain_text("Exported neon-cyber.startskin")

    ops = page.evaluate("window.skinOps")
    assert any(
        op.get("cmd") == "skins_export_mix"
        and op.get("name") == "Synth Frost Loadout"
        and op.get("author") == "QA Designer"
        for op in ops
    ), f"missing skins_export_mix op: {ops}"
    assert any(
        op.get("cmd") == "skins_export_pack" and op.get("skinId") == "neon-cyber"
        for op in ops
    ), f"missing skins_export_pack op: {ops}"

    # Import error feedback shown cleanly inline
    page.get_by_role("button", name="Import .startskin").click()
    err = page.locator("[data-testid='skins-error']")
    expect(err).to_be_visible()
    expect(err).to_contain_text("payload.js")

    # Reset All to Default clears Settings skin pack
    page.get_by_role("button", name="Reset All to Default").click()
    expect(summary).to_contain_text("Notch: Obsidian Studio")
    expect(summary).to_contain_text("Dock: Obsidian Studio")
    expect(summary).to_contain_text("Settings: Obsidian Studio")
    expect(page.locator(".shell.studio")).not_to_have_attribute("data-skin-pack", "apex-gt")


def test_notch_skin_tokens_mascot_and_sleeping_cat_restore(page):
    s9.ready(page, url, "index.html?shell&click")
    page.evaluate(
        """window.mockSkinSlots.notch = 'solar-ki';
        qa.publish({
          bar_enabled: true,
          resting_content: 'pet',
          pet_type: 'cat',
          pet_behavior: 'sleep',
          reduce_motion_mode: 'off',
          skin_slots: { notch: 'solar-ki', dock: 'chrono-core', settings: 'apex-gt', wallpaper: 'default', widgets: 'default', taskbar: 'default' }
        })"""
    )

    island = page.locator("#island")
    expect(island).to_have_attribute("data-skin-pack", "solar-ki")
    expect(island).to_have_attribute("data-skin-mascot", "true")
    expect(page.locator("#bar-skin-mascot svg.skin-mascot-svg")).to_be_visible()
    accent = page.evaluate("getComputedStyle(document.getElementById('island')).getPropertyValue('--skin-accent').trim()")
    assert accent == "#ffb326", f"expected solar-ki accent #ffb326, got {accent!r}"

    # Switch to apex-gt
    page.evaluate(
        """window.mockSkinSlots.notch = 'apex-gt';
        qa.publish({
          bar_enabled: true,
          resting_content: 'pet',
          pet_type: 'cat',
          pet_behavior: 'sleep',
          reduce_motion_mode: 'off',
          skin_slots: { notch: 'apex-gt', dock: 'chrono-core', settings: 'apex-gt', wallpaper: 'default', widgets: 'default', taskbar: 'default' }
        })"""
    )
    expect(island).to_have_attribute("data-skin-pack", "apex-gt")
    accent2 = page.evaluate("getComputedStyle(document.getElementById('island')).getPropertyValue('--skin-accent').trim()")
    assert accent2 == "#ff3b4e", f"expected apex-gt accent #ff3b4e, got {accent2!r}"

    # Restore default -> Sleeping Cat returns cleanly
    page.evaluate(
        """window.mockSkinSlots.notch = 'default';
        qa.publish({
          bar_enabled: true,
          resting_content: 'pet',
          pet_type: 'cat',
          pet_behavior: 'sleep',
          reduce_motion_mode: 'off',
          skin_slots: { notch: 'default', dock: 'chrono-core', settings: 'apex-gt', wallpaper: 'default', widgets: 'default', taskbar: 'default' }
        })"""
    )
    expect(island).not_to_have_attribute("data-skin-pack", "apex-gt")
    expect(island).not_to_have_attribute("data-skin-mascot", "true")
    expect(page.locator("#bar-pet")).to_be_visible()
    expect(page.locator("#bar-skin-mascot svg")).to_have_count(0)
    expect(page.locator("#bar-pet .sp-lottie svg").first).to_be_attached()
    page.evaluate("qa.publish({resting_content:'clock'})")
    expect(page.locator("#bar-pet .sp-lottie")).to_have_count(0)
    assert page.evaluate("window.lottie.getRegisteredAnimations().length") == 0


def test_dock_independent_skin_preserves_wheel_geometry(page):
    s9.ready(page, url, "dock.html?shell")
    page.evaluate(
        """window.mockSkinSlots.dock = 'chrono-core';
        qa.publish({
          dock_enabled: true,
          reduce_motion_mode: 'off',
          skin_slots: { notch: 'solar-ki', dock: 'chrono-core', settings: 'apex-gt', wallpaper: 'default', widgets: 'default', taskbar: 'default' }
        })"""
    )

    expect(page.locator("html")).to_have_attribute("data-skin-pack", "chrono-core")
    expect(page.locator("#orb")).to_have_attribute("data-skin-emblem", "true")
    expect(page.locator("#dock-skin-pack-emblem svg.skin-dock-emblem-svg")).to_be_visible()
    expect(page.locator("#dock-wheel")).to_have_attribute("data-skin-pack", "chrono-core")
    expect(page.locator("#dock-wheel")).to_have_attribute("data-skin-wheel-style", "chrono-dial")

    # Open the radial wheel and verify geometry stays intact
    page.locator("#orb").click()
    wheel = page.locator("#dock-wheel")
    expect(wheel).to_have_attribute("data-open", "true")
    box = wheel.bounding_box()
    assert box is not None and box["width"] > 180 and abs(box["width"] - box["height"]) < 2, f"wheel geometry broken: {box}"

    # Switch Dock to apex-gt independently
    page.evaluate(
        """window.mockSkinSlots.dock = 'apex-gt';
        qa.publish({
          dock_enabled: true,
          reduce_motion_mode: 'off',
          skin_slots: { notch: 'solar-ki', dock: 'apex-gt', settings: 'apex-gt', wallpaper: 'default', widgets: 'default', taskbar: 'default' }
        })"""
    )
    expect(page.locator("html")).to_have_attribute("data-skin-pack", "apex-gt")
    expect(page.locator("#dock-wheel")).to_have_attribute("data-skin-wheel-style", "alloy-caliper")


def main():
    tests = [
        ("settings_skins_studio_mix_and_match_and_import_error", test_settings_skins_studio_mix_and_match_and_import_error),
        ("notch_skin_tokens_mascot_and_sleeping_cat_restore", test_notch_skin_tokens_mascot_and_sleeping_cat_restore),
        ("dock_independent_skin_preserves_wheel_geometry", test_dock_independent_skin_preserves_wheel_geometry),
    ]
    with sync_playwright() as p:
        browser = p.chromium.launch()
        try:
            for name, fn in tests:
                ctx = browser.new_context(viewport={"width": 1120, "height": 760})
                ctx.add_init_script(desktop.SHELL + MOCK_SKINS)
                page = ctx.new_page()
                errors = []
                console_errors = []
                page.on("pageerror", lambda e: errors.append(str(e)))
                page.on("console", lambda m: console_errors.append(m.text) if m.type == "error" else None)
                fn(page)
                assert not errors, f"{name} page errors: {errors}"
                assert not console_errors, f"{name} console errors: {console_errors}"
                ctx.close()
                print(f"PASS {name}")
        finally:
            browser.close()
            server.shutdown()
    print(f"Step 20 Skins checks passed ({len(tests)}/{len(tests)}).")


if __name__ == "__main__":
    main()
