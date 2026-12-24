"""Step 23B: Floating Living-Glass Island Taskbar (liquid-glass cursor wave bulge,
real app icons, mini media, status cluster, shapes, .startskin hot-swap),
Frosted-Blur Start Menu, Settings Taskbar & Start Studio, and 6-surface skin unlock."""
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
  enabled: true,
  mode: 'floating',
  auto_slim: true,
  slim_indicator_visible: true,
  notification_action: 'windows',
  reclaim_work_area: true,
  icon_style: 'original',
  shape: 'island',
  hide_native: true,
  native_hidden: true,
  wave_effect: true,
  show_media: true,
  style: 'acrylic',
  effective_style: 'acrylic',
  opacity: 0.65,
  tint_hex: '#0d1016',
  effective_tint_hex: '#0d1016',
  use_skin_tint: true,
  dynamic_maximized: true,
  maximized_style: 'opaque',
  any_maximized: false,
  alignment: 'center',
  start_drawer_enabled: true,
  start_menu_win_key: true,
  start_menu_alt_space: true,
  start_drawer_open: false,
  start_drawer_pinned: [
    {{ name: 'Visual Studio Code', target: 'C:\\\\ProgramData\\\\Start\\\\VSCode.lnk', icon_data_url: '{TINY_PNG}' }},
    {{ name: 'Windows Terminal', target: 'C:\\\\ProgramData\\\\Start\\\\Terminal.lnk', icon_data_url: '{TINY_PNG}' }},
    {{ name: 'File Explorer', target: 'C:\\\\Windows\\\\explorer.exe', icon_data_url: '{TINY_PNG}' }},
    {{ name: 'Microsoft Edge', target: 'C:\\\\ProgramData\\\\Start\\\\Edge.lnk', icon_data_url: '{TINY_PNG}' }}
  ],
  reduce_motion: false,
  skin_id: 'default',
  skin_name: 'Obsidian Studio',
  tokens: MOCK_PACKS[0].tokens,
  rim_accent: '#96afff',
  glow: 'rgba(150, 175, 255, 0.34)',
  drawer_bg: 'rgba(11, 13, 20, 0.88)',
  drawer_border: 'rgba(255, 255, 255, 0.14)',
  user_name: 'StudioUser',
  pc_name: 'WIN11-STUDIO'
}};
const MOCK_RUNNING = [
  ...[1,2,3,4].map(i => ({{ hwnd: 300+i, title: 'Shell '+i, exe_path: 'C:\\\\Windows\\\\PowerShell.exe', app_name: 'PowerShell' }})),
  {{ hwnd: 101, pid: 5001, title: 'taskbar.rs - Visual Studio Code', exe_path: 'C:\\\\ProgramData\\\\Start\\\\VSCode.lnk', app_name: 'Visual Studio Code', is_active: true, is_minimized: false, icon_data_url: '{TINY_PNG}' }},
  {{ hwnd: 202, pid: 5002, title: 'Spotify Premium', exe_path: 'C:\\\\ProgramData\\\\Start\\\\Spotify.lnk', app_name: 'Spotify', is_active: false, is_minimized: false, icon_data_url: '{TINY_PNG}' }}
];
const MOCK_STATUS = {{
  wifi_connected: true,
  volume_pct: 90,
  muted: false,
  battery_pct: 85,
  charging: true,
  time_label: '3:27 pm',
  date_label: '22/12/2026'
}};
const MOCK_APPS = [
  {{ name: 'WhatsApp', target: 'shell:AppsFolder\\\\WhatsApp_123!App', category: 'Apps' }},
  {{ name: 'Visual Studio Code', target: 'C:\\\\ProgramData\\\\Start\\\\VSCode.lnk', category: 'Development', icon_data_url: '{TINY_PNG}' }},
  {{ name: 'Windows Terminal', target: 'C:\\\\ProgramData\\\\Start\\\\Terminal.lnk', category: 'System', icon_data_url: '{TINY_PNG}' }},
  {{ name: 'Spotify', target: 'C:\\\\ProgramData\\\\Start\\\\Spotify.lnk', category: 'Media', icon_data_url: '{TINY_PNG}' }},
  {{ name: 'File Explorer', target: 'C:\\\\Windows\\\\explorer.exe', category: 'System', icon_data_url: '{TINY_PNG}' }}
];
const MOCK_SHELF = [
  {{ id: 'sh-1', name: 'Quarterly-Deck-Final-v2.pdf', missing: false }},
  {{ id: 'sh-2', name: 'Hero-Banner-4K-Export.png', missing: false }},
  {{ id: 'sh-3', name: 'Product-Roadmap-2027.docx', missing: false }},
  {{ id: 'sh-4', name: 'Launch-Trailer-Master.mp4', missing: false }},
  {{ id: 'sh-5', name: 'Design-System-Tokens.json', missing: false }},
  {{ id: 'sh-6', name: 'Customer-Interview-Notes.md', missing: false }}
];
window.buildStateForSkin = function buildStateForSkin(skinId, shape, extra) {{
  const pack = MOCK_PACKS.find(p => p.id === skinId) || MOCK_PACKS[0];
  window.mockTaskbarState.skin_id = pack.id;
  window.mockTaskbarState.skin_name = pack.name;
  window.mockTaskbarState.tokens = pack.tokens;
  window.mockTaskbarState.rim_accent = pack.taskbar.rim_accent;
  window.mockTaskbarState.glow = pack.taskbar.glow;
  window.mockTaskbarState.drawer_bg = pack.taskbar.drawer_bg;
  window.mockTaskbarState.drawer_border = pack.taskbar.drawer_border;
  window.mockTaskbarState.effective_tint_hex = pack.taskbar.tint_hex;
  if (shape) {{
    window.mockTaskbarState.shape = shape;
    window.mockTaskbarState.mode = shape === 'docked' ? 'docked' : 'floating';
  }}
  if (extra && typeof extra === 'object') {{
    Object.assign(window.mockTaskbarState, extra);
  }}
  return structuredClone(window.mockTaskbarState);
}};
const handleTaskbarMock = async (cmd, args = {{}}, fallback) => {{
  if (cmd === 'settings_get' && location.pathname.endsWith('/index.html')) {{
    return {{...await fallback(cmd,args),bar_open_on_launch:true}};
  }}
  if (cmd === 'skins_list') return structuredClone(MOCK_PACKS);
  if (cmd === 'skins_apply_slot') {{
    window.tbOps.push({{ cmd, ...args }});
    window.mockSkinSlots[args.surface] = args.skinId;
    if (args.surface === 'taskbar') {{
      const st = window.buildStateForSkin(args.skinId);
      qa.emit('taskbar:updated', st);
    }}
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
  if (cmd === 'taskbar_running_apps') return structuredClone(MOCK_RUNNING);
  if (cmd === 'taskbar_system_status') return structuredClone(MOCK_STATUS);
  if (cmd === 'taskbar_tray_action' || cmd === 'taskbar_focus_window' || cmd === 'taskbar_close_window' || cmd === 'taskbar_open_explorer' || cmd === 'taskbar_open_notifications' || cmd === 'taskbar_set_slim') {{
    window.tbOps.push({{ cmd, ...args }});
    return null;
  }}
  if (cmd === 'taskbar_set_alignment') {{
    window.tbOps.push({{ cmd, ...args }});
    window.mockTaskbarState.alignment = args.alignment;
    qa.emit('taskbar:updated', structuredClone(window.mockTaskbarState));
    return args.alignment;
  }}
  if (cmd === 'taskbar_revert_now') {{
    window.tbOps.push({{ cmd }});
    window.mockTaskbarState.enabled = false;
    window.mockTaskbarState.hide_native = false;
    window.mockTaskbarState.style = 'normal';
    qa.emit('taskbar:updated', structuredClone(window.mockTaskbarState));
    return {{ taskbar_enabled: false, taskbar_hide_native: false, taskbar_style: 'normal' }};
  }}
  if (cmd === 'start_drawer_toggle') {{
    window.tbOps.push({{ cmd, ...args }});
    window.mockTaskbarState.start_drawer_open = args.open !== undefined ? Boolean(args.open) : !window.mockTaskbarState.start_drawer_open;
    return window.mockTaskbarState.start_drawer_open;
  }}
  if (cmd === 'start_drawer_pin_toggle') {{
    window.tbOps.push({{ cmd, ...args }});
    return structuredClone(window.mockTaskbarState);
  }}
  if (cmd === 'power_action') {{
    window.tbOps.push({{cmd,...args}});
    return null;
  }}
  if (cmd === 'inline_calc') {{
    window.tbOps.push({{cmd,...args}});
    return args.query === '1850 * 0.85' ? '1572.5' : null;
  }}
  if (cmd === 'start_drawer_apps') {{
    const q = String((args && args.query) || '').trim().toLowerCase();
    if (!q) return structuredClone(MOCK_APPS);
    return structuredClone(MOCK_APPS.filter(a => a.name.toLowerCase().includes(q) || a.category.toLowerCase().includes(q)));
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
  if (cmd === 'taskbar_phone_count') return 1;
  if (cmd === 'phone_bridge_state') {{
    return {{ notifications: [{{ id: 'n1', app: 'Messages', title: 'Alex', text: 'Ping' }}] }};
  }}
  if (cmd === 'start_drawer_launch' || cmd === 'start_drawer_power' || cmd === 'start_drawer_open_settings') {{
    window.tbOps.push({{ cmd, ...args }});
    return null;
  }}
  if (cmd === 'shelf_action' && args.action === 'list') return structuredClone(MOCK_SHELF);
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


def test_taskbar_island_wave_icons_media_status_shapes_and_skins(page):
    page.goto(url + "/taskbar-island.html", wait_until="domcontentloaded")
    island = page.locator("#taskbar-island")
    expect(island).to_be_visible()

    # Start button, pinned + running app icons with real <img> data URLs and active indicator
    expect(page.locator("#ti-start-btn")).to_be_visible()
    vscode_btn = page.locator("[data-app-name='Visual Studio Code']")
    expect(vscode_btn).to_be_visible()
    expect(vscode_btn).to_have_attribute("data-active", "true")
    expect(vscode_btn.locator("img.ti-app-icon-img")).to_have_count(1)
    expect(page.locator("[data-app-name='Spotify']")).to_have_attribute("data-running", "true")

    group = page.locator("[data-app-name='PowerShell']")
    expect(group).to_have_count(1)
    expect(group).to_have_attribute("data-count", "4")
    group.click()
    expect(page.locator(".ti-window-row")).to_have_count(4)
    page.get_by_role("button", name="Shell 3", exact=True).click()
    assert page.evaluate("tbOps.some(o => o.cmd === 'taskbar_focus_window' && o.hwnd === 303)")
    # Left-click `^` opens native Windows Tray Overflow directly (no custom popover)
    page.locator("#ti-tray-btn").click()
    controls = page.locator("#ti-flyout")
    expect(controls).to_be_hidden()
    assert page.evaluate("tbOps.some(o => o.cmd === 'taskbar_tray_action' && o.action === 'overflow')")

    # Right-click `^` opens Start Up utility menu (Settings / Restore / Quit)
    page.locator("#ti-tray-btn").click(button="right")
    for label in ("Start Up Controls", "Open Start Up Settings",
                  "Restore Native Windows Taskbar", "Quit Start Up"):
        expect(controls).to_contain_text(label)
    controls.get_by_text("Quit Start Up").click()
    assert page.evaluate("tbOps.some(o => o.cmd === 'taskbar_tray_action' && o.action === 'quit')")

    closed = page.locator("[data-app-name='File Explorer']")
    expect(closed).to_have_attribute("data-running", "false")
    expect(closed.locator(".ti-app-indicator")).to_have_count(0)
    closed.click()
    assert page.evaluate("tbOps.some(o => o.cmd === 'start_drawer_launch' && o.target.endsWith('explorer.exe'))")

    # Mini media control syncs from media:state; clicking Wi-Fi / Volume / Battery opens Quick Settings;
    # scrolling Volume still adjusts system volume; clicking Date/Time opens native Calendar.
    expect(page.locator("[data-testid='ti-media-pill']")).to_be_visible()
    expect(page.locator("#ti-media-toggle")).to_have_attribute("data-playing", "true")
    page.locator("#ti-media-toggle").click()
    page.locator("#ti-wifi-icon").click()
    page.locator("#ti-volume-btn").click()
    page.locator("#ti-battery-icon").click()
    page.locator("#ti-volume-btn").dispatch_event("wheel", {"deltaY": -100})
    page.locator("#ti-clock").click()
    media_actions = page.evaluate("window.tbOps.filter(o => o.cmd === 'media_action').map(o => o.command.action)")
    assert "refresh" in media_actions and "play" in media_actions and "up" in media_actions, f"missing exact taskbar media actions: {media_actions}"
    qs_count = page.evaluate("window.tbOps.filter(o => o.cmd === 'taskbar_tray_action' && o.action === 'quick_settings').length")
    assert qs_count == 3, f"expected 3 quick_settings clicks (Wi-Fi, Volume, Battery), got {qs_count}"
    assert page.evaluate("window.tbOps.some(o => o.cmd === 'taskbar_tray_action' && o.action === 'calendar')")

    # Notification bell badge reflects live unread count (not hardcoded) and clears on click
    expect(page.locator("#ti-notif-badge")).to_have_text("1")
    page.locator("#ti-notif-btn").click()
    expect(page.locator("#ti-notif-badge")).to_be_hidden()

    expect(page.locator("[data-testid='ti-clock']")).to_contain_text("3:27 pm")

    # Pointer hover triggers liquid-glass cursor wave bulge + floating hover tooltip pill
    box = vscode_btn.bounding_box()
    assert box is not None
    page.mouse.move(box["x"] + box["width"] / 2, box["y"] + box["height"] / 2)
    expect(island).to_have_attribute("data-wave-active", "true")
    expect(page.locator("#ti-tooltip")).to_be_visible()
    expect(page.locator("#ti-tooltip")).to_contain_text("Visual Studio Code")
    wave_d = page.locator("#ti-wave-path").get_attribute("d") or ""
    assert "C " in wave_d, f"expected curved liquid-glass wave path, got: {wave_d!r}"

    # Hovering status cluster shows Wi-Fi / Volume / Battery / Charging summary (95% after +5 wheel up)
    status_box = page.locator("[data-testid='ti-status-cluster']").bounding_box()
    assert status_box is not None
    page.mouse.move(status_box["x"] + status_box["width"] / 2, status_box["y"] + status_box["height"] / 2)
    expect(page.locator("#ti-tooltip")).to_contain_text("Wi-Fi · Volume 95% · Battery 85% · Charging")

    # Mode/shape switching (floating / docked) + glass finishes (clear/blur/acrylic/opaque) + icon style + skins
    for skin_id, shape, finish, opacity, icon_style, expected_accent in [
        ("apex-gt", "island", "clear", 0.2, "original", "#ff3b4e"),
        ("solar-ki", "docked", "blur", 0.6, "monochrome", "#ffb326"),
        ("chrono-core", "island", "opaque", 1.0, "original", "#3df58a"),
    ]:
        page.evaluate(
            f"qa.emit('taskbar:updated', window.buildStateForSkin('{skin_id}', '{shape}', {{ style: '{finish}', effective_style: '{finish}', opacity: {opacity}, icon_style: '{icon_style}' }}))"
        )
        expect(island).to_have_attribute("data-skin", skin_id)
        expect(island).to_have_attribute("data-shape", shape)
        expect(island).to_have_attribute("data-finish", finish)
        expect(island).to_have_attribute("data-icon-style", icon_style)
        accent = page.evaluate(
            "getComputedStyle(document.getElementById('taskbar-island')).getPropertyValue('--skin-accent').trim()"
        )
        assert accent == expected_accent, f"expected {skin_id} accent {expected_accent}, got {accent!r}"
        alpha = page.evaluate(
            "getComputedStyle(document.getElementById('taskbar-island')).getPropertyValue('--tb-alpha').trim()"
        )
        assert float(alpha) == opacity, f"expected --tb-alpha {opacity}, got {alpha!r}"

        if shape == "docked":
            assert island.evaluate("el => {const r=el.getBoundingClientRect(); return r.left===0 && r.right===innerWidth && r.bottom===innerHeight}")
    for finish, endpoints in {"clear": (.04, .26), "blur": (.18, .74),
                              "acrylic": (.08, .94), "opaque": (1, 1)}.items():
        for opacity, expected in enumerate(endpoints):
            alpha = page.evaluate("""async ([style,opacity]) => {
                qa.emit('taskbar:updated', buildStateForSkin('default','island',
                  {style, effective_style:'opaque', opacity, auto_slim:false}));
                const path = document.querySelector('#ti-wave-path');
                await Promise.all(path.getAnimations().map(a => a.finished));
                const ctx = document.createElement('canvas').getContext('2d');
                ctx.fillStyle = getComputedStyle(path).fill;
                ctx.fillRect(0,0,1,1);
                return ctx.getImageData(0,0,1,1).data[3]/255;
            }""", [finish, opacity])
            assert abs(alpha - expected) < .01, (finish, alpha, expected)
    # Verify monochrome filter is applied on icons when icon_style='monochrome'
    page.evaluate(
        "qa.emit('taskbar:updated', window.buildStateForSkin('default', 'island', { style: 'acrylic', effective_style: 'acrylic', opacity: 0.65, icon_style: 'monochrome', auto_slim: true }))"
    )
    mono_filter = page.evaluate("getComputedStyle(document.querySelector('.ti-app-icon-img')).filter")
    assert "grayscale" in mono_filter, f"expected grayscale filter in monochrome mode, got {mono_filter!r}"

    page.evaluate(r"""qa.emit('taskbar:apps', [
        {name:'Store',target:'shell:AppsFolder\\Store!App',pinned:true,running:false,window_count:0,windows:[]},
        {name:'Edge',target:'msedge.exe',pinned:true,running:true,window_count:1,windows:[{hwnd:8}],hwnd:8}
    ])""")
    expect(page.locator(".ti-app-btn")).to_have_count(2)
    expect(page.locator(".ti-app-btn").first).to_have_attribute("data-app-name","Store")
    page.locator(".ti-app-btn").first.click()
    assert page.evaluate("tbOps.some(o => o.target?.endsWith('Store!App'))")

    # Auto-Slim collapse -> hover bottom strip expands cleanly back to full Island
    page.evaluate("qa.emit('taskbar:slim', true)")
    expect(island).to_have_attribute("data-slim", "true")
    expect(page.locator("[data-testid='ti-slim-strip']")).to_be_visible()
    page.locator("[data-testid='ti-slim-strip']").dispatch_event("pointerenter")
    expect(island).to_have_attribute("data-slim", "false")

    # Optional invisible resting bottom strip + configurable notification bell action
    page.evaluate(
        "qa.emit('taskbar:updated', window.buildStateForSkin('default', 'island', { slim_indicator_visible: false, notification_action: 'notch', auto_slim: true }))"
    )
    expect(page.locator("#ti-stage")).to_have_attribute("data-slim-indicator", "false")
    expect(page.locator("#ti-stage")).to_have_attribute("data-notif-action", "notch")
    page.evaluate("qa.emit('taskbar:slim', true)")
    expect(island).to_have_attribute("data-slim", "true")
    strip = page.locator("#ti-slim-strip")
    expect(strip).to_be_hidden()
    page.evaluate("qa.emit('settings:updated', {taskbar_slim_indicator_visible:true})")
    expect(strip).to_have_css("opacity", "0.92")
    page.evaluate("qa.emit('settings:updated', {taskbar_slim_indicator_visible:false})")
    expect(strip).to_have_css("opacity", "0")
    expect(strip).to_have_css("visibility", "hidden")
    expect(strip).to_have_css("pointer-events", "none")


def test_start_drawer_surface_search_skins_and_escape(page):
    page.goto(url + "/start-drawer.html", wait_until="domcontentloaded")
    drawer = page.locator("#start-drawer")
    expect(drawer).to_be_visible()
    launch = page.locator(".sd-pin-launch").first
    launch.focus()
    page.keyboard.press("Tab")
    page.keyboard.press("Enter")
    assert page.evaluate("tbOps.filter(o=>o.cmd==='start_drawer_pin_toggle').length===1 && !tbOps.some(o=>o.cmd==='start_drawer_launch')")
    launch.press("Enter")
    assert page.evaluate("tbOps.filter(o=>o.cmd==='start_drawer_launch').length===1")

    # Rounded search pill, seeded Pinned 6-column grid with real icon <img> slots, and Shelf strip
    search = page.locator("#sd-search-input")
    expect(search).to_have_attribute("placeholder", "Search apps, settings and files")
    expect(page.locator("[data-pinned-app='Visual Studio Code']")).to_be_visible()
    expect(page.locator("[data-pinned-app='File Explorer']")).to_be_visible()
    expect(page.locator("[data-pinned-app='Visual Studio Code'] img.sd-app-icon-img")).to_have_count(1)
    shelf_strip = page.locator("[data-testid='sd-shelf-strip']")
    expect(shelf_strip).to_contain_text("Quarterly-Deck-Final-v2.pdf")

    # Recent Shelf supports smooth horizontal mouse-wheel scrolling
    before_scroll = page.evaluate("document.getElementById('sd-shelf-strip').scrollLeft")
    shelf_strip.dispatch_event("wheel", {"deltaY": 160, "deltaX": 0})
    after_scroll = page.evaluate("document.getElementById('sd-shelf-strip').scrollLeft")
    assert after_scroll > before_scroll, f"expected wheel to scroll shelf horizontally: {before_scroll} -> {after_scroll}"

    search.fill("1850 * 0.85")
    result = page.locator("#sd-instant")
    expect(result).to_contain_text("= 1,572.5")
    search.press("Enter")
    expect(result).to_have_text("Copied")
    result.click()
    assert page.evaluate("tbOps.filter(o=>o.cmd==='inline_calc' && o.copy).length===2")
    search.fill("")
    expect(result).to_be_hidden()

    # Toggle Pinned -> All apps list cleanly
    page.locator("[data-testid='sd-view-toggle']").click()
    expect(drawer).to_have_attribute("data-view", "all")
    expect(page.locator("[data-app-row='File Explorer']")).to_be_visible()

    # Search input filters apps in real time
    search.fill("WhatsApp")
    page.locator("[data-app-row='WhatsApp'] .sd-app-launch").click()
    assert page.evaluate(r"tbOps.some(o => o.cmd === 'start_drawer_launch' && o.target === 'shell:AppsFolder\\WhatsApp_123!App')")
    search.fill("spot")
    expect(page.locator("[data-app-row='Spotify']")).to_be_visible()
    expect(page.locator("[data-app-row='File Explorer']")).to_have_count(0)

    # Footer Explorer / Settings / Power popup
    expect(page.locator("#sd-explorer-btn")).to_be_visible()
    expect(page.locator("#sd-settings-btn")).to_be_visible()
    page.locator("#sd-power-btn").click()
    expect(page.locator("#sd-power-popup")).to_be_visible()
    page.locator("#sd-power-cancel").click()
    expect(page.locator("#sd-power-popup")).to_be_hidden()

    # Apply active taskbar skin tokens: apex-gt, solar-ki, chrono-core
    for skin_id, expected_accent in [
        ("apex-gt", "#ff3b4e"),
        ("solar-ki", "#ffb326"),
        ("chrono-core", "#3df58a"),
    ]:
        page.evaluate(f"qa.emit('taskbar:updated', window.buildStateForSkin('{skin_id}'))")
        expect(drawer).to_have_attribute("data-skin", skin_id)
        accent = page.evaluate(
            "getComputedStyle(document.getElementById('start-drawer')).getPropertyValue('--skin-accent').trim()"
        )
        assert accent == expected_accent, f"expected {skin_id} accent {expected_accent}, got {accent!r}"

    # Escape closes cleanly
    page.keyboard.press("Escape")
    expect(drawer).to_have_attribute("data-open", "false")
    ops = page.evaluate("window.tbOps")
    assert any(op["cmd"] == "start_drawer_toggle" and op.get("open") is False for op in ops), f"missing close op: {ops}"


def test_skins_studio_all_six_surfaces_unlocked(page):
    s9.ready(page, url, "settings.html")
    s9.tab(page, "Skins")

    for slot_id in ("notch", "dock", "settings", "wallpaper", "widgets", "taskbar"):
        expect(page.locator(f"[data-surface-slot='{slot_id}']")).to_be_visible()
    expect(page.get_by_text("Coming Soon")).to_have_count(0)

    page.locator("[data-apply-surface='apex-gt:taskbar']").click()
    summary = page.locator("[data-testid='skins-mix-summary']")
    expect(summary).to_contain_text("Taskbar: Apex GT")


def test_taskbar_studio_island_shapes_wave_hide_native_and_restore(page):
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

    # Toggle Floating Island Taskbar on
    island_switch = page.get_by_role("switch", name="Enable Floating Island Taskbar")
    island_switch.click()
    expect(island_switch).to_have_attribute("aria-checked", "true")

    # Switch Taskbar Style Mode: Docked Glass <-> Floating Island
    page.get_by_role("radiogroup", name="Taskbar Style Mode").get_by_role("radio", name="Docked Glass").click()
    expect(preview).to_have_attribute("data-mode", "docked")
    expect(preview).to_have_attribute("data-shape", "docked")

    page.get_by_role("radiogroup", name="Taskbar Style Mode").get_by_role("radio", name="Floating Island").click()
    expect(preview).to_have_attribute("data-mode", "floating")
    expect(preview).to_have_attribute("data-shape", "island")

    # Floating Island sub-toggles: Auto-Slim Bottom Strip & Maximize Windows to Full Screen
    slim_switch = page.get_by_role("switch", name="Auto-Slim Bottom Strip (Notch-style)")
    expect(slim_switch).to_have_attribute("aria-checked", "true")
    slim_switch.click()
    expect(slim_switch).to_have_attribute("aria-checked", "false")

    reclaim_switch = page.get_by_role("switch", name="Maximize Windows to Full Screen")
    expect(reclaim_switch).to_have_attribute("aria-checked", "true")
    reclaim_switch.click()
    expect(reclaim_switch).to_have_attribute("aria-checked", "false")

    # Switch App Icons: Original Colors -> Monochrome
    page.get_by_role("radiogroup", name="App Icons").get_by_role("radio", name="Monochrome").click()
    expect(preview).to_have_attribute("data-icon-style", "monochrome")

    # Switch Glass Finish: Clear -> Blur -> Acrylic -> Opaque
    for label, finish_id in [("Clear", "clear"), ("Blur", "blur"), ("Opaque", "opaque"), ("Acrylic", "acrylic")]:
        page.get_by_role("radiogroup", name="Taskbar Finish").get_by_role("radio", name=label).click()
        expect(preview).to_have_attribute("data-finish", finish_id)

    # Start Menu Win Key & Alt+Space toggles appear when Start Menu is enabled
    start_switch = page.get_by_role("switch", name="Living-Glass Start Menu")
    start_switch.click()
    expect(page.get_by_role("switch", name="Open with Windows Key (Win)")).to_have_attribute("aria-checked", "true")
    expect(page.get_by_role("switch", name="Also enable Alt+Space")).to_have_attribute("aria-checked", "true")

    # Toggle Cursor Wave Hover and verify replacement notice
    wave_switch = page.get_by_role("switch", name="Cursor Wave Hover")
    expect(wave_switch).to_have_attribute("aria-checked", "true")
    wave_switch.click()
    expect(wave_switch).to_have_attribute("aria-checked", "false")

    expect(page.get_by_role("switch", name="Hide Native Windows Taskbar")).to_have_count(0)
    expect(page.get_by_text("Replaces Windows' taskbar while active")).to_be_visible()

    # Restore Native Taskbar resets cleanly without stale state errors
    page.locator("[data-testid='taskbar-restore-default']").click()
    expect(preview).to_have_attribute("data-style", "normal")
    expect(page.locator("[data-testid='taskbar-status']")).to_contain_text("restored")
    ops = page.evaluate("window.tbOps")
    assert any(op["cmd"] == "taskbar_revert_now" for op in ops), f"expected taskbar_revert_now in {ops}"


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
        ("taskbar_island_wave_icons_media_status_shapes_and_skins", test_taskbar_island_wave_icons_media_status_shapes_and_skins),
        ("start_drawer_surface_search_skins_and_escape", test_start_drawer_surface_search_skins_and_escape),
        ("skins_studio_all_six_surfaces_unlocked", test_skins_studio_all_six_surfaces_unlocked),
        ("taskbar_studio_island_shapes_wave_hide_native_and_restore", test_taskbar_studio_island_shapes_wave_hide_native_and_restore),
    ]
    with sync_playwright() as p:
        browser = p.chromium.launch()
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
    print(f"Step 23C-3 Taskbar & Start checks passed ({len(tests)}/{len(tests)}).")


if __name__ == "__main__":
    main()
