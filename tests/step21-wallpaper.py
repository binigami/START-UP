"""Step 21: Native Desktop Live Wallpaper Engine — wallpaper.html presets & pause,
Skins Studio Wallpaper slot mix-and-match, and Settings Wallpaper Studio controls."""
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

MOCK_WALLPAPER = """
window.wpOps = [];
window.mockSkinSlots = {
  notch: 'default',
  dock: 'default',
  settings: 'default',
  wallpaper: 'default',
  widgets: 'default',
  taskbar: 'default'
};
window.mockWpState = {
  enabled: false,
  mode: 'skin',
  fit: 'cover',
  dim: 0,
  muted: true,
  monitor: 'primary',
  pause_fullscreen: true,
  pause_maximized: true,
  pause_battery: true,
  power_state: { paused: false, reason: 'active' },
  source_kind: 'css',
  skin_id: 'default',
  skin_name: 'Obsidian Studio',
  preset: 'default',
  custom_path: null,
  custom_filename: null,
  media_path: null,
  image_data_url: null,
  tokens: {
    accent: '#96afff',
    accent_soft: 'rgba(150, 175, 255, 0.20)',
    surface_bg: '#0b0d14',
    surface_border: 'rgba(255, 255, 255, 0.14)',
    glow: 'rgba(150, 175, 255, 0.36)',
    radius_scale: 1.0
  }
};
const MOCK_PACKS_WP = [
  {
    id: 'default', name: 'Obsidian Studio', author: 'Start Up Studio', version: '1.0.0',
    category: 'Studio', description: 'Signature dark living glass.',
    surfaces: ['notch', 'dock', 'settings', 'wallpaper'], builtin: true,
    tokens: window.mockWpState.tokens,
    wallpaper: { media_kind: 'css', builtin_preset: 'default', fit: 'cover', label: 'Obsidian Horizon' }
  },
  {
    id: 'apex-gt', name: 'Apex GT', author: 'Start Up Studio', version: '1.0.0',
    category: 'Motorsport', description: 'Carbon-crimson horizon grid.',
    surfaces: ['notch', 'dock', 'settings', 'wallpaper'], builtin: true,
    tokens: { accent: '#ff3b4e', accent_soft: 'rgba(255, 59, 78, 0.22)', surface_bg: '#121015', surface_border: 'rgba(255, 72, 92, 0.36)', glow: 'rgba(255, 59, 78, 0.48)', radius_scale: 0.92 },
    wallpaper: { media_kind: 'css', builtin_preset: 'apex-gt', fit: 'cover', label: 'Carbon Horizon Grid' }
  },
  {
    id: 'solar-ki', name: 'Solar Ki', author: 'Start Up Studio', version: '1.0.0',
    category: 'Anime Energy', description: 'Twilight Ki aura.',
    surfaces: ['notch', 'dock', 'settings', 'wallpaper'], builtin: true,
    tokens: { accent: '#ffb326', accent_soft: 'rgba(255, 179, 38, 0.24)', surface_bg: '#131022', surface_border: 'rgba(255, 190, 64, 0.38)', glow: 'rgba(255, 146, 24, 0.52)', radius_scale: 1.05 },
    wallpaper: { media_kind: 'css', builtin_preset: 'solar-ki', fit: 'cover', label: 'Twilight Ki Aura' }
  },
  {
    id: 'chrono-core', name: 'Chrono Core', author: 'Start Up Studio', version: '1.0.0',
    category: 'Sci-Fi Dial', description: 'Emerald reactor grid.',
    surfaces: ['notch', 'dock', 'settings', 'wallpaper'], builtin: true,
    tokens: { accent: '#3df58a', accent_soft: 'rgba(61, 245, 138, 0.22)', surface_bg: '#08140e', surface_border: 'rgba(74, 248, 148, 0.36)', glow: 'rgba(61, 245, 138, 0.48)', radius_scale: 1.0 },
    wallpaper: { media_kind: 'css', builtin_preset: 'chrono-core', fit: 'cover', label: 'Emerald Reactor Grid' }
  }
];
const handleWpMock = async (cmd, args = {}, fallback) => {
  if (cmd === 'settings_patch') {
    const patch = args?.patch || {};
    if (
      Object.prototype.hasOwnProperty.call(patch, 'wallpaper_custom_path') &&
      patch.wallpaper_custom_path !== window.mockWpState.custom_path
    ) {
      throw 'Use the local media picker to replace or clear a file.';
    }
    if (patch.wallpaper_mode) window.mockWpState.mode = patch.wallpaper_mode;
    if (patch.wallpaper_fit) window.mockWpState.fit = patch.wallpaper_fit;
    if (typeof patch.wallpaper_dim === 'number') window.mockWpState.dim = patch.wallpaper_dim;
    if (typeof patch.wallpaper_enabled === 'boolean') window.mockWpState.enabled = patch.wallpaper_enabled;
    return fallback(cmd, args);
  }
  if (cmd === 'wallpaper_report_error') {
    window.wpOps.push({ cmd, ...args });
    return null;
  }
  if (cmd === 'skins_list') return structuredClone(MOCK_PACKS_WP);
  if (cmd === 'skins_apply_slot') {
    window.wpOps.push({ cmd, ...args });
    window.mockSkinSlots[args.surface] = args.skinId;
    if (args.surface === 'wallpaper') {
      const p = MOCK_PACKS_WP.find(x => x.id === args.skinId) || MOCK_PACKS_WP[0];
      window.mockWpState.skin_id = p.id;
      window.mockWpState.skin_name = p.name;
      window.mockWpState.preset = p.wallpaper.builtin_preset;
      qa.emit('wallpaper:updated', structuredClone(window.mockWpState));
    }
    qa.emit('skins:updated', structuredClone(window.mockSkinSlots));
    return structuredClone(window.mockSkinSlots);
  }
  if (cmd === 'wallpaper_state') {
    return structuredClone(window.mockWpState);
  }
  if (cmd === 'wallpaper_pick_media') {
    window.wpOps.push({ cmd });
    window.mockWpState.mode = 'custom';
    window.mockWpState.custom_path = 'D:\\\\Wallpapers\\\\neon_loop.mp4';
    window.mockWpState.custom_filename = 'neon_loop.mp4';
    window.mockWpState.media_path = 'D:\\\\Wallpapers\\\\neon_loop.mp4';
    window.mockWpState.source_kind = 'video';
    const nextSettings = await fallback('settings_get', {});
    nextSettings.wallpaper_custom_path = window.mockWpState.custom_path;
    nextSettings.wallpaper_mode = 'custom';
    qa.emit('settings:updated', structuredClone(nextSettings));
    qa.emit('wallpaper:updated', structuredClone(window.mockWpState));
    return nextSettings;
  }
  if (cmd === 'wallpaper_clear_media') {
    window.wpOps.push({ cmd });
    window.mockWpState.mode = 'skin';
    window.mockWpState.custom_path = null;
    window.mockWpState.custom_filename = null;
    window.mockWpState.media_path = null;
    window.mockWpState.source_kind = 'css';
    const nextSettings = await fallback('settings_get', {});
    nextSettings.wallpaper_custom_path = null;
    nextSettings.wallpaper_mode = 'skin';
    qa.emit('settings:updated', structuredClone(nextSettings));
    qa.emit('wallpaper:updated', structuredClone(window.mockWpState));
    return nextSettings;
  }
  if (cmd === 'wallpaper_set_paused') {
    window.wpOps.push({ cmd, ...args });
    window.mockWpState.power_state = { paused: !!args.paused, reason: args.paused ? 'manual' : 'active' };
    qa.emit('wallpaper:power_state', structuredClone(window.mockWpState.power_state));
    return structuredClone(window.mockWpState.power_state);
  }
  return fallback(cmd, args);
};
if (window.__TAURI__?.core?.invoke) {
  const prevInvoke = window.__TAURI__.core.invoke;
  window.__TAURI__.core.invoke = (cmd, args = {}) => handleWpMock(cmd, args, prevInvoke);
  window.__TAURI__.core.convertFileSrc = (p, proto = 'asset') =>
    'http://' + proto + '.localhost/' + encodeURIComponent(p);
}
if (window.__TAURI_INTERNALS__?.invoke) {
  const prevInternals = window.__TAURI_INTERNALS__.invoke;
  window.__TAURI_INTERNALS__.invoke = (cmd, args = {}) => handleWpMock(cmd, args, prevInternals);
}
"""


def test_wallpaper_page_presets_fit_dim_and_pause(page):
    page.goto(f"{url}/wallpaper.html", wait_until="domcontentloaded")
    stage = page.locator("#wallpaper-stage")
    expect(stage).to_be_visible()

    for preset in ("apex-gt", "solar-ki", "chrono-core"):
        page.evaluate(
            """(preset) => qa.emit('wallpaper:updated', {
              enabled: true,
              mode: 'skin',
              fit: 'contain',
              dim: 0.35,
              muted: true,
              source_kind: 'css',
              preset,
              power_state: { paused: false, reason: 'active' }
            })""",
            preset,
        )
        expect(stage).to_have_attribute("data-preset", preset)
        expect(stage).to_have_attribute("data-fit", "contain")
        expect(stage).to_have_attribute("data-paused", "false")
        dim_val = page.evaluate("getComputedStyle(document.getElementById('wallpaper-stage')).getPropertyValue('--wallpaper-dim').trim()")
        assert dim_val.startswith("0.35"), f"expected dim 0.35, got {dim_val!r}"

    # Pause cleanly on wallpaper:power_state { paused: true }
    page.evaluate("qa.emit('wallpaper:power_state', { paused: true, reason: 'fullscreen' })")
    expect(stage).to_have_attribute("data-paused", "true")
    expect(stage).to_have_attribute("data-pause-reason", "fullscreen")
    play_state = page.evaluate("getComputedStyle(document.querySelector('.wp-layer-aura')).animationPlayState")
    assert play_state == "paused", f"expected paused animationPlayState, got {play_state!r}"

    # Resume cleanly
    page.evaluate("qa.emit('wallpaper:power_state', { paused: false, reason: 'active' })")
    expect(stage).to_have_attribute("data-paused", "false")
    expect(stage).to_have_attribute("data-pause-reason", "active")


def test_skins_studio_unlocks_wallpaper_slot_mix_and_match(page):
    s9.ready(page, url, "settings.html")
    s9.tab(page, "Skins")

    # Wallpaper is now a live slot selector, not a Coming Soon pill
    expect(page.locator("[data-surface-slot='wallpaper']")).to_be_visible()
    expect(page.get_by_text("Wallpaper Coming Soon")).to_have_count(0)

    # Assign apex-gt independently to Wallpaper slot
    page.locator("[data-apply-surface='apex-gt:wallpaper']").click()
    summary = page.locator("[data-testid='skins-mix-summary']")
    expect(summary).to_contain_text("Wallpaper: Apex GT")
    expect(summary).to_contain_text("Notch: Obsidian Studio")

    # Switch via Mix & Match dropdown to chrono-core
    page.locator("[data-surface-slot='wallpaper']").select_option("chrono-core")
    expect(summary).to_contain_text("Wallpaper: Chrono Core")


def test_wallpaper_studio_controls_and_live_status(page):
    s9.ready(page, url, "settings.html")
    s9.tab(page, "Wallpaper")

    studio = page.locator("[data-testid='wallpaper-studio']")
    expect(studio).to_be_visible()

    badge = page.locator("[data-testid='wallpaper-status-badge']")
    expect(badge).to_have_text("Off")

    # Enable Live Wallpaper -> status becomes Active
    page.get_by_role("switch", name="Enable Live Wallpaper").click()
    expect(badge).to_have_text("Active")

    # Switch skin preset -> mini preview updates
    page.locator("[data-testid='wallpaper-skin-select']").select_option("solar-ki")
    preview = page.locator("[data-testid='wallpaper-mini-preview']")
    expect(preview).to_have_attribute("data-preset", "solar-ki")

    # Adjust fit to Contain and dim slider to 40%
    page.get_by_role("radio", name="Contain").click()
    expect(preview).to_have_attribute("data-fit", "contain")
    page.locator("#wp-dim-slider").fill("40")
    expect(page.locator("[data-testid='wallpaper-dim-value']")).to_have_text("40%")

    # Switch to Custom Video / Image, pick media, verify filename, then Clear
    page.get_by_role("radio", name="Custom Video / Image").click()
    page.get_by_role("button", name="Pick Video / Image").click()
    expect(page.locator("[data-testid='wallpaper-custom-filename']")).to_contain_text("neon_loop.mp4")
    page.get_by_role("button", name="Clear").click()
    expect(preview).to_have_attribute("data-mode", "skin")

    # Power/fullscreen/battery auto-pause events update live badge
    page.evaluate("qa.emit('wallpaper:power_state', { paused: true, reason: 'fullscreen' })")
    expect(badge).to_have_text("Paused by fullscreen policy")
    page.evaluate("qa.emit('wallpaper:power_state', { paused: true, reason: 'battery' })")
    expect(badge).to_have_text("Paused by battery policy")

    # Manual pause is independent of the policy flag.
    pause = page.locator("[data-testid='wallpaper-pause-btn']")
    expect(pause).to_have_attribute("aria-pressed", "false")
    pause.click()
    expect(badge).to_have_text("Paused (Manual)")
    page.locator("[data-testid='wallpaper-pause-btn']").click()
    expect(badge).to_have_text("Active")

    # Toggle auto-pause switches cleanly
    page.get_by_role("switch", name="Auto-Pause on Battery").click()
    expect(page.get_by_role("switch", name="Auto-Pause on Battery")).to_have_attribute("aria-checked", "false")


def test_pick_media_then_switch_to_skin_never_trips_picker_guard(page):
    """Step 21B Bug 1 regression: picking media then switching back to Skin & saving
    must never trigger 'Use the local media picker to replace or clear a file.'"""
    s9.ready(page, url, "settings.html")
    s9.tab(page, "Wallpaper")

    page.get_by_role("radio", name="Custom Video / Image").click()
    page.get_by_role("button", name="Pick Video / Image").click()
    expect(page.locator("[data-testid='wallpaper-custom-filename']")).to_contain_text("neon_loop.mp4")

    # Immediately switch back to Active Skin Wallpaper, pick skins, and click Save & apply
    page.get_by_role("radio", name="Active Skin Wallpaper").click()
    preview = page.locator("[data-testid='wallpaper-mini-preview']")
    expect(preview).to_have_attribute("data-mode", "skin")
    page.locator("[data-testid='wallpaper-skin-select']").select_option("apex-gt")
    expect(preview).to_have_attribute("data-preset", "apex-gt")
    page.get_by_role("button", name="Save & apply").click()

    # Must NEVER show the stale-state picker lockout error toast or banner
    expect(page.get_by_text("Use the local media picker")).to_have_count(0)
    expect(page.locator(".toast.error")).to_have_count(0)


def test_rapid_skin_hot_swap_and_custom_video_roundtrip(page):
    """Step 21B Bug 2 & 3 regression: rapid skin hot-swaps update wallpaper.html
    immediately without toggling off/on, and skin -> custom video -> skin -> custom video
    cleanly swaps DOM <video> and preset layers."""
    page.goto(f"{url}/wallpaper.html", wait_until="domcontentloaded")
    stage = page.locator("#wallpaper-stage")
    css_scene = page.locator("#wp-css-scene")
    video = page.locator("#wp-video")
    expect(stage).to_be_visible()

    # Rapid 5-step hot-swap across presets without toggling off/on
    for preset in ("default", "apex-gt", "solar-ki", "chrono-core", "default"):
        page.evaluate(
            """(preset) => {
              window.mockWpState.enabled = true;
              window.mockWpState.mode = 'skin';
              window.mockWpState.source_kind = 'css';
              window.mockWpState.preset = preset;
              window.mockWpState.media_path = null;
              qa.emit('wallpaper:updated', structuredClone(window.mockWpState));
            }""",
            preset,
        )
        expect(stage).to_have_attribute("data-preset", preset)
        expect(stage).to_have_attribute("data-source", "css")
        expect(css_scene).to_be_visible()
        expect(video).to_be_hidden()

    # Also verify skins:updated triggers live re-query of wallpaper_state
    page.evaluate(
        """() => {
          window.mockWpState.preset = 'solar-ki';
          window.mockWpState.source_kind = 'css';
          qa.emit('skins:updated', { wallpaper: 'solar-ki' });
        }"""
    )
    expect(stage).to_have_attribute("data-preset", "solar-ki")

    # Swap Skin -> Custom Video -> Skin -> Custom Video cleanly
    for cycle in range(2):
        page.evaluate(
            """() => qa.emit('wallpaper:updated', {
              enabled: true,
              mode: 'custom',
              fit: 'cover',
              dim: 0.15,
              muted: true,
              source_kind: 'video',
              preset: 'default',
              media_path: 'D:\\\\Wallpapers\\\\neon_loop.mp4',
              power_state: { paused: false, reason: 'active' }
            })"""
        )
        expect(stage).to_have_attribute("data-source", "video")
        expect(video).to_be_visible()
        expect(css_scene).to_be_hidden()
        v_props = page.evaluate(
            """() => {
              const v = document.getElementById('wp-video');
              return { muted: v.muted, loop: v.loop, playsInline: v.playsInline, src: v.getAttribute('src') || '' };
            }"""
        )
        assert video.evaluate("v => v.preload === 'metadata' && v.disablePictureInPicture && v.disableRemotePlayback && !v.autoplay")
        assert v_props["muted"] is True, f"cycle {cycle}: video must be muted"
        assert v_props["loop"] is True, f"cycle {cycle}: video must loop"
        assert v_props["playsInline"] is True, f"cycle {cycle}: video must be playsInline"
        assert "asset.localhost" in v_props["src"], f"cycle {cycle}: expected asset URL, got {v_props['src']!r}"

        # Switch back to Skin Wallpaper -> video must be hidden and src cleared
        page.evaluate(
            """() => qa.emit('wallpaper:updated', {
              enabled: true,
              mode: 'skin',
              fit: 'cover',
              dim: 0.0,
              muted: true,
              source_kind: 'css',
              preset: 'chrono-core',
              media_path: null,
              power_state: { paused: false, reason: 'active' }
            })"""
        )
        expect(stage).to_have_attribute("data-source", "css")
        expect(stage).to_have_attribute("data-preset", "chrono-core")
        expect(css_scene).to_be_visible()
        expect(video).to_be_hidden()
        has_src = page.evaluate("document.getElementById('wp-video').hasAttribute('src')")
        assert not has_src, f"cycle {cycle}: video src must be removed when switching back to skin"


def serve_video(route):
    # Seekable, like the native asset protocol.
    data = (here / "fixtures" / "black-then-green.webm").read_bytes()
    request = route.request.headers.get("range", "")
    headers = {"Accept-Ranges": "bytes"}
    if request.startswith("bytes="):
        start, end = request[6:].split("-", 1)
        first, last = int(start or 0), min(int(end or len(data)-1), len(data)-1)
        headers["Content-Range"] = f"bytes {first}-{last}/{len(data)}"
        route.fulfill(status=206, headers=headers, body=data[first:last+1], content_type="video/webm")
    else:
        route.fulfill(headers=headers, body=data, content_type="video/webm")


def test_decoder_release_and_restore(page):
    page.goto(f"{url}/wallpaper.html", wait_until="load")
    page.evaluate("""() => {
      const v = document.querySelector('#wp-video');
      v.addEventListener('playing',()=>v.dataset.plays=String(Number(v.dataset.plays||0)+1));
      qa.emit('wallpaper:updated',{enabled:true,source_kind:'video',media_path:'local.webm',
        muted:true, power_state:{paused:false,reason:'active'}});
    }""")
    video = page.locator('#wp-video')
    expect(video).to_have_attribute("data-plays","1")
    page.wait_for_timeout(500)
    saved = page.evaluate("""() => {
      qa.emit('wallpaper:power_state',{paused:true,reason:'maximized'});
      return document.querySelector('#wp-video').currentTime;
    }""")
    expect(page.locator('canvas.wp-media')).to_be_visible(timeout=9000)
    assert video.evaluate("v => v.paused && !v.hasAttribute('src')")
    page.evaluate("qa.emit('wallpaper:power_state',{paused:false,reason:'active'})")
    expect(video).to_have_attribute("data-plays","2")
    expect(page.locator('canvas.wp-media')).to_have_count(0)
    restored = video.evaluate("v => v.currentTime")
    assert restored >= saved - .1, (saved, restored)


def main():
    tests = [
        ("decoder_release_and_restore", test_decoder_release_and_restore),
        ("wallpaper_page_presets_fit_dim_and_pause", test_wallpaper_page_presets_fit_dim_and_pause),
        ("skins_studio_unlocks_wallpaper_slot_mix_and_match", test_skins_studio_unlocks_wallpaper_slot_mix_and_match),
        ("wallpaper_studio_controls_and_live_status", test_wallpaper_studio_controls_and_live_status),
        ("pick_media_then_switch_to_skin_never_trips_picker_guard", test_pick_media_then_switch_to_skin_never_trips_picker_guard),
        ("rapid_skin_hot_swap_and_custom_video_roundtrip", test_rapid_skin_hot_swap_and_custom_video_roundtrip),
    ]
    with sync_playwright() as p:
        browser = p.chromium.launch()
        try:
            for name, fn in tests:
                ctx = browser.new_context(viewport={"width": 1120, "height": 760})
                ctx.add_init_script(desktop.SHELL + MOCK_WALLPAPER)
                page = ctx.new_page()
                page.route("http://asset.localhost/**", serve_video)
                errors = []
                page.on("console", lambda msg: errors.append(msg.text) if msg.type == "error" else None)
                page.on("pageerror", lambda e: errors.append(str(e)))
                fn(page)
                assert not errors, f"{name} page errors: {errors}"
                ctx.close()
                print(f"PASS {name}")
        finally:
            browser.close()
            server.shutdown()
    print(f"Step 21 Wallpaper checks passed ({len(tests)}/{len(tests)}).")


if __name__ == "__main__":
    main()
