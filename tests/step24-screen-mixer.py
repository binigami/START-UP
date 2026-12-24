"""Step 24: Desktop Power Tools — Per-App Volume Mixer in Notch Media HUD,
Screen Tools Overlay (Eyedropper 9x9 Loupe, Pixel Ruler, 2-Click Markup Snip),
Notch Quick Tools + Confirmation Toast, and Settings Recent Swatches & Hotkeys."""
from pathlib import Path
from threading import Thread
import base64
import importlib.util
import struct
import zlib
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


def make_quadrant_png_data_url(width: int = 200, height: int = 200) -> str:
    """Build a deterministic 4-quadrant RGBA PNG without external dependencies:
    TL=#FF0000, TR=#00FF00, BL=#0000FF, BR=#224488."""
    raw = bytearray()
    for y in range(height):
        raw.append(0)  # filter type 0
        for x in range(width):
            if y < height // 2 and x < width // 2:
                raw.extend((255, 0, 0, 255))
            elif y < height // 2:
                raw.extend((0, 255, 0, 255))
            elif x < width // 2:
                raw.extend((0, 0, 255, 255))
            else:
                raw.extend((34, 68, 136, 255))

    def chunk(tag: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(tag + data) & 0xFFFFFFFF
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", crc)

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    png = (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(bytes(raw), 6))
        + chunk(b"IEND", b"")
    )
    return "data:image/png;base64," + base64.b64encode(png).decode("ascii")


QUADRANT_DATA_URL = make_quadrant_png_data_url(200, 200)


def attach_strict_error_guards(page):
    errors = []
    page.on("pageerror", lambda err: errors.append(f"pageerror: {err}"))
    page.on(
        "console",
        lambda msg: errors.append(f"console.{msg.type}: {msg.text}")
        if msg.type == "error"
        else None,
    )
    return errors


MOCK_MIXER_NOTCH = """
window.mixerOps = [];
window.screenToolsOps = [];
window.failMixerList = false;
window.mockMixerSessions = [
  { session_id: 'sess:chrome', pid: 4100, name: 'Chrome', volume: 0.75, muted: false, active: true },
  { session_id: 'sess:spotify', pid: 4200, name: 'Spotify', volume: 0.50, muted: false, active: true }
];
const handleMixerMock = async (cmd, args = {}, fallback) => {
  if (cmd === 'settings_get') {
    const base = await fallback(cmd, args);
    base.bar_open_on_launch = true;
    return base;
  }
  if(cmd==='safe_mode')return !!args.enabled;
  if (cmd === 'audio_mixer_list') {
    window.mixerOps.push({ cmd });
    if (window.failMixerList) throw 'Audio session manager unavailable: simulated failure';
    return structuredClone(window.mockMixerSessions);
  }
  if (cmd === 'audio_mixer_set_volume') {
    window.mixerOps.push({ cmd, sessionId: args.sessionId, volume: args.volume });
    const row = window.mockMixerSessions.find(s => s.session_id === args.sessionId);
    if (!row) throw 'Audio session is no longer active';
    row.volume = args.volume;
    return null;
  }
  if (cmd === 'audio_mixer_set_mute') {
    window.mixerOps.push({ cmd, sessionId: args.sessionId, muted: args.muted });
    const row = window.mockMixerSessions.find(s => s.session_id === args.sessionId);
    if (!row) throw 'Audio session is no longer active';
    row.muted = args.muted;
    return null;
  }
  if (cmd === 'screen_tools_open') {
    window.screenToolsOps.push({ cmd, mode: args.mode });
    return null;
  }
  return fallback(cmd, args);
};
if (window.__TAURI__?.core?.invoke) {
  const prev = window.__TAURI__.core.invoke;
  window.__TAURI__.core.invoke = (cmd, args = {}) => handleMixerMock(cmd, args, prev);
}
if (window.__TAURI_INTERNALS__?.invoke) {
  const prev = window.__TAURI_INTERNALS__.invoke;
  window.__TAURI_INTERNALS__.invoke = (cmd, args = {}) => handleMixerMock(cmd, args, prev);
}
"""

MOCK_SETTINGS_S24 = """
window.s24Ops = [];
window.s24Swatches = ['#FF0080', '#00CC88'];
window.s24Hotkeys = false;
const handleSettings24 = async (cmd, args = {}, fallback) => {
  if(cmd==="activity_receipt")return Array(6).fill(args.reset?0:3);
  if (cmd === 'settings_get') {
    const base = await fallback(cmd, args);
    base.recent_color_swatches = [...window.s24Swatches];
    base.screen_tools_hotkeys_enabled = !!window.s24Hotkeys;
    return base;
  }
  if (cmd === 'settings_patch') {
    window.s24Ops.push({ cmd, patch: structuredClone(args.patch || {}) });
    if (args.patch && 'screen_tools_hotkeys_enabled' in args.patch) {
      window.s24Hotkeys = !!args.patch.screen_tools_hotkeys_enabled;
    }
    const base = await fallback(cmd, args);
    base.recent_color_swatches = [...window.s24Swatches];
    base.screen_tools_hotkeys_enabled = !!window.s24Hotkeys;
    return base;
  }
  if (cmd === 'screen_tools_open') {
    window.s24Ops.push({ cmd, mode: args.mode });
    return null;
  }
  if (cmd === 'screen_hotkeys') return 'Alt+O unavailable';
  if (cmd === 'screen_tools_commit_color') {
    window.s24Ops.push({ cmd, hex: args.hex, formatted: args.formatted });
    window.s24Swatches = [args.hex, ...window.s24Swatches.filter(x => x !== args.hex)].slice(0, 12);
    return [...window.s24Swatches];
  }
  return fallback(cmd, args);
};
if (window.__TAURI__?.core?.invoke) {
  const prev = window.__TAURI__.core.invoke;
  window.__TAURI__.core.invoke = (cmd, args = {}) => handleSettings24(cmd, args, prev);
}
if (window.__TAURI_INTERNALS__?.invoke) {
  const prev = window.__TAURI_INTERNALS__.invoke;
  window.__TAURI_INTERNALS__.invoke = (cmd, args = {}) => handleSettings24(cmd, args, prev);
}
"""


def make_overlay_mock(mode: str) -> str:
    return f"""
window.stOps = [];
window.stListeners = {{}};
window.__TAURI__ = {{
  core: {{
    invoke: async (cmd, args = {{}}) => {{
      window.stOps.push({{ cmd, args: structuredClone(args) }});
      if (cmd === 'pin_action' && args.action === 'load') return {{png:{QUADRANT_DATA_URL!r}.split(',')[1],opacity:70}};
      if (cmd === 'screen_tools_crop' || cmd === 'pin_action') return null;
      if (cmd === 'screen_tools_session') {{
        return {{
          generation: 1,
          mode: {mode!r},
          monitor_rect: [0, 0, 800, 600],
          scale_factor: 1.0,
          width_px: 200,
          height_px: 200,
          image_data_url: {QUADRANT_DATA_URL!r}
        }};
      }}
      if (cmd === 'screen_tools_commit_color') return [args.hex];
      if (cmd === 'screen_tools_commit_ruler') return null;
      if (cmd === 'screen_tools_copy_snip') return null;
      if (cmd === 'screen_tools_save_snip') return {{ path: 'D:/snips/snip-1.png', staged: true, message: 'Saved & staged to File Shelf' }};
      if (cmd === 'screen_tools_close') return null;
      throw 'Unexpected command: ' + cmd;
    }}
  }},
  event: {{
    listen: async (name, cb) => {{
      window.stListeners[name] = cb;
      return () => {{ delete window.stListeners[name]; }};
    }}
  }}
}};
"""


with sync_playwright() as p:
    browser = p.chromium.launch()

    # 1. Notch Media HUD Per-App Mixer + Quick Tools + Confirmation Toast
    ctx = browser.new_context(viewport={"width": 640, "height": 320})
    ctx.add_init_script(desktop.SHELL + MOCK_MIXER_NOTCH)
    page = ctx.new_page()
    errs = attach_strict_error_guards(page)
    page.goto(url + "/index.html", wait_until="networkidle")
    page.evaluate("qa.emit('shell:visibility', true)")
    expect(page.locator("#island")).to_have_attribute("data-s", "expanded")

    shield=page.locator("button[title='Screen-Share Safe Mode']")
    for active in ["true","false"]:
        shield.evaluate("el=>el.click()")
        expect(shield).to_have_attribute("aria-pressed",active)
    # Quick tools buttons in Notch Bar Menu
    for mode in ['ocr','pin']:
        expect(page.locator(f"button[data-screen-tool='{mode}']")).to_be_visible()
    qt_dropper = page.locator("button[data-screen-tool='eyedropper']")
    expect(qt_dropper).to_be_visible()
    qt_dropper.click()
    ops = page.evaluate("window.screenToolsOps")
    assert ops[-1] == {"cmd": "screen_tools_open", "mode": "eyedropper"}, ops

    # Re-open Notch and open Media HUD
    expect(page.locator("#island")).to_have_attribute("data-s", "idle")
    page.evaluate("qa.emit('power-tools:state',{awake:1})")
    assert page.evaluate("""()=>{
      const root=document.querySelector('#island'), old={...root.dataset};
      const visible=['pet','clock','date','dot','stealth'].every(mode=>{
        root.dataset.rest=mode;root.dataset.strip=String(mode==='stealth');
        const light=root.querySelector('.power-lights.awake');
        if(!light)return false;
        const dot=getComputedStyle(light,'::after');
        return light.checkVisibility()&&parseFloat(dot.width)>=8&&dot.color==='rgb(255, 192, 68)';
      });
      Object.assign(root.dataset,old);return visible;
    }""")
    page.locator("#bar-opener").click()
    expect(page.locator("#island")).to_have_attribute("data-s", "expanded")
    page.locator(".sb9-slot[data-kind='media']").click()
    mixer_btn = page.locator("button.mh-mixer")
    expect(mixer_btn).to_be_visible()
    mixer_btn.click()

    # Verify Chrome & Spotify rows render
    expect(page.locator(".mh-mixer-drawer")).to_be_visible()
    expect(page.locator(".mh-mixer-row[data-session-id='sess:chrome']")).to_be_visible()
    expect(page.locator(".mh-mixer-row[data-session-id='sess:spotify']")).to_be_visible()

    # Adjust Chrome slider -> exact IPC payload
    page.evaluate("""() => {
      const list=document.querySelector('.mh-mixer-list');
      list.style.maxHeight='32px';
      window.focusSlider=list.querySelector('input');
      focusSlider.focus();
      list.scrollTop=8;
      window.pollCount=mixerOps.filter(o=>o.cmd==='audio_mixer_list').length;
    }""")
    for _ in range(60):
        page.wait_for_timeout(100)
        if page.evaluate("mixerOps.filter(o=>o.cmd==='audio_mixer_list').length>pollCount"):
            break
    else:
        raise AssertionError("Mixer refresh did not run")
    assert page.evaluate("document.activeElement===focusSlider && document.querySelector('.mh-mixer-list').scrollTop===8")
    page.locator(".mh-mixer-list").evaluate("el=>el.style.maxHeight=''")
    chrome_slider = page.locator("input.mh-mixer-slider[data-session-id='sess:chrome']")
    chrome_slider.evaluate("el => { el.value = '40'; el.dispatchEvent(new Event('input', {bubbles:true})); el.dispatchEvent(new Event('change', {bubbles:true})); }")
    page.wait_for_timeout(80)
    m_ops = page.evaluate("window.mixerOps")
    vol_op = [x for x in m_ops if x["cmd"] == "audio_mixer_set_volume"][-1]
    assert vol_op["sessionId"] == "sess:chrome" and abs(vol_op["volume"] - 0.4) < 1e-6, vol_op

    # Mute Spotify -> exact IPC payload
    page.locator(".mh-mixer-row[data-session-id='sess:spotify'] button.mh-mixer-mute").click()
    page.wait_for_timeout(80)
    mute_op = [x for x in page.evaluate("window.mixerOps") if x["cmd"] == "audio_mixer_set_mute"][-1]
    assert mute_op == {"cmd": "audio_mixer_set_mute", "sessionId": "sess:spotify", "muted": True}, mute_op

    # Simulate IPC failure -> honest error rendered
    page.evaluate("window.failMixerList = true")
    page.locator(".mh-mixer-head-acts button", has_text="Refresh").click()
    expect(page.locator(".mh-mixer-error")).to_contain_text("simulated failure")

    # Emit targeted screen-tools:toast to Notch -> renders swatch + text
    page.evaluate("qa.emit('screen-tools:toast', { kind: 'color', hex: '#FF0080', text: '#FF0080' })")
    expect(page.locator(".st-notch-toast")).to_contain_text("#FF0080")
    assert not errs, f"Notch console/page errors: {errs}"
    ctx.close()

    # 2. screen-tools.html — Mode A: Eyedropper (9x9 Loupe, Tab format cycle, click copy)
    ctx_eye = browser.new_context(viewport={"width": 800, "height": 600})
    ctx_eye.add_init_script(make_overlay_mock("eyedropper"))
    page_eye = ctx_eye.new_page()
    errs_eye = attach_strict_error_guards(page_eye)
    page_eye.goto(url + "/screen-tools.html", wait_until="networkidle")
    page_eye.wait_for_function("window.ScreenToolsDebug.state.ready === true")

    # Move into top-left red quadrant (#FF0000)
    page_eye.mouse.move(100, 100)
    expect(page_eye.locator("#st-loupe")).to_be_visible()
    expect(page_eye.locator("#st-loupe-value")).to_have_text("#FF0000")
    expect(page_eye.locator("#st-loupe-format")).to_have_text("HEX")

    # Tab -> RGB
    page_eye.keyboard.press("Tab")
    expect(page_eye.locator("#st-loupe-value")).to_have_text("rgb(255, 0, 0)")
    expect(page_eye.locator("#st-loupe-format")).to_have_text("RGB")

    # Tab -> HSL
    page_eye.keyboard.press("Tab")
    expect(page_eye.locator("#st-loupe-value")).to_have_text("hsl(0, 100%, 50%)")
    expect(page_eye.locator("#st-loupe-format")).to_have_text("HSL")

    # Click copies formatted HSL + hex
    page_eye.mouse.click(100, 100)
    page_eye.wait_for_timeout(60)
    eye_ops = page_eye.evaluate("window.stOps")
    commit_eye = [x for x in eye_ops if x["cmd"] == "screen_tools_commit_color"][-1]
    assert commit_eye["args"] == {"hex": "#FF0000", "formatted": "hsl(0, 100%, 50%)"}, commit_eye
    assert not errs_eye, f"Eyedropper errors: {errs_eye}"
    ctx_eye.close()

    # 3. screen-tools.html — Mode B: Pixel Ruler (W x H px + diagonal on drag)
    ctx_ruler = browser.new_context(viewport={"width": 800, "height": 600})
    ctx_ruler.add_init_script(make_overlay_mock("ruler"))
    page_ruler = ctx_ruler.new_page()
    errs_ruler = attach_strict_error_guards(page_ruler)
    page_ruler.goto(url + "/screen-tools.html", wait_until="networkidle")
    page_ruler.wait_for_function("window.ScreenToolsDebug.state.ready === true")

    # 800x600 viewport over 200x200 image -> sx=0.25, sy=0.3333...
    # Drag (80, 90) -> (240, 210): dx_view=160 -> 40 px; dy_view=120 -> 40 px; diag=56.6 px
    page_ruler.mouse.move(80, 90)
    page_ruler.mouse.down()
    page_ruler.mouse.move(240, 210)
    expect(page_ruler.locator("#st-ruler-readout")).to_be_visible()
    expect(page_ruler.locator("#st-ruler-dims")).to_have_text("40 × 40 px")
    expect(page_ruler.locator("#st-ruler-diag")).to_contain_text("56.6 px")
    page_ruler.mouse.up()
    page_ruler.wait_for_timeout(60)
    ruler_op = [x for x in page_ruler.evaluate("window.stOps") if x["cmd"] == "screen_tools_commit_ruler"][-1]
    assert ruler_op["args"] == {"text": "40×40 px"}, ruler_op
    assert not errs_ruler, f"Ruler errors: {errs_ruler}"
    ctx_ruler.close()

    # 4. screen-tools.html — Mode C: 2-Click Markup Snip (callouts 1,2 + redact + Undo + Copy/Save + Esc)
    ctx_snip = browser.new_context(viewport={"width": 800, "height": 600})
    ctx_snip.add_init_script(make_overlay_mock("snip"))
    page_snip = ctx_snip.new_page()
    errs_snip = attach_strict_error_guards(page_snip)
    page_snip.goto(url + "/screen-tools.html", wait_until="networkidle")
    page_snip.wait_for_function("window.ScreenToolsDebug.state.ready === true")

    # Drag selection region
    page_snip.mouse.move(100, 100)
    page_snip.mouse.down()
    page_snip.mouse.move(460, 340)
    page_snip.mouse.up()
    expect(page_snip.locator("#st-toolbar")).to_be_visible()

    # Verify toolbar is clamped inside viewport
    tb_box = page_snip.locator("#st-toolbar").bounding_box()
    assert tb_box["x"] >= 0 and tb_box["y"] >= 0
    assert tb_box["x"] + tb_box["width"] <= 800 and tb_box["y"] + tb_box["height"] <= 600

    # Drop 2 numbered callouts (1, 2)
    page_snip.mouse.click(180, 180)
    page_snip.mouse.click(260, 220)
    anns = page_snip.evaluate("window.ScreenToolsDebug.state.annotations")
    assert len(anns) == 2 and anns[0]["n"] == 1 and anns[1]["n"] == 2, anns

    # Redaction is opaque, with a separate cosmetic pixelation tool
    page_snip.locator("button[data-tool='redact']").click()
    page_snip.mouse.move(300, 160)
    page_snip.mouse.down()
    page_snip.mouse.move(380, 220)
    page_snip.mouse.up()
    assert page_snip.evaluate("window.ScreenToolsDebug.state.annotations.length") == 3

    expect(page_snip.locator("button[data-tool='pixelate']")).to_be_visible()
    assert page_snip.evaluate("""() => {
        const c=document.querySelector('#st-canvas');
        return Array.from(c.getContext('2d').getImageData(Math.floor(340*c.width/innerWidth),Math.floor(190*c.height/innerHeight),1,1).data);
    }""") == [0, 0, 0, 255]

    # Undo removes redact, keeps callouts 1 & 2
    page_snip.locator("#st-undo").click()
    assert page_snip.evaluate("window.ScreenToolsDebug.state.annotations.length") == 2

    # Copy PNG -> valid base64 PNG header (iVBORw0KGgo)
    page_snip.locator("#st-copy").click()
    page_snip.wait_for_timeout(60)
    copy_op = [x for x in page_snip.evaluate("window.stOps") if x["cmd"] == "screen_tools_copy_snip"][-1]
    assert copy_op["args"]["pngBase64"].startswith("iVBORw0KGgo"), copy_op["args"]["pngBase64"][:20]

    # Reset busy flag to also verify Save to Shelf + Escape close in same session
    page_snip.evaluate("window.ScreenToolsDebug.state.busy = false")
    page_snip.locator("#st-save").click()
    page_snip.wait_for_timeout(60)
    save_op = [x for x in page_snip.evaluate("window.stOps") if x["cmd"] == "screen_tools_save_snip"][-1]
    assert save_op["args"]["pngBase64"].startswith("iVBORw0KGgo"), save_op["args"]["pngBase64"][:20]

    page_snip.evaluate("window.ScreenToolsDebug.state.busy = false")
    page_snip.locator('#st-pin').click()
    assert page_snip.evaluate("stOps.find(x=>x.cmd==='screen_tools_crop').args.pngBase64") == copy_op['args']['pngBase64']
    page_snip.keyboard.press("Escape")
    page_snip.wait_for_timeout(60)
    assert any(x["cmd"] == "screen_tools_close" for x in page_snip.evaluate("window.stOps"))
    assert not errs_snip, f"Snip errors: {errs_snip}"
    ctx_snip.close()

    for mode in ['ocr','pin']:
        context = browser.new_context(viewport={'width':800,'height':600})
        context.add_init_script(make_overlay_mock(mode))
        crop = context.new_page()
        errors = attach_strict_error_guards(crop)
        crop.goto(url+'/screen-tools.html')
        crop.wait_for_function("ScreenToolsDebug.state.ready")
        expect(crop.locator('#st-banner-mode')).to_have_text('OCR' if mode=='ocr' else 'Pin Snip')
        crop.mouse.move(400,300)
        crop.mouse.down()
        crop.mouse.move(100,60)
        crop.mouse.up()
        crop.wait_for_function("stOps.some(x=>x.cmd==='screen_tools_crop')")
        args = crop.evaluate("stOps.find(x=>x.cmd==='screen_tools_crop').args")
        assert (args['x'],args['y'],args['generation']) == (25,20,1)
        assert crop.evaluate('''async png=>{const i=new Image(); i.src='data:image/png;base64,'+png; await i.decode();return [i.width,i.height]}''', args['pngBase64']) == [75,80]
        expect(crop.locator('#st-toolbar')).to_be_hidden()
        if mode=='pin':
            crop.goto(url+'/pin-overlay.html')
            expect(crop.locator('img')).to_have_css('opacity','0.7')
            crop.mouse.move(120,120)
            crop.mouse.wheel(0,80)
            expect(crop.locator('img')).to_have_css('opacity','0.65')
            crop.mouse.click(120,120)
            for label in ['Copy PNG','OCR Text','Close']:
                crop.get_by_role('button',name=label).click()
            crop.keyboard.press('Escape')
            assert crop.evaluate("stOps.map(x=>x.args.action)") == ['load','drag','copy','ocr','close','close']
        assert not errors, errors
        context.close()

    # 5. Settings -> Features -> Screen Tools (Recent Swatches + Hotkeys toggle)
    ctx_set = browser.new_context(viewport={"width": 1220, "height": 820})
    ctx_set.add_init_script(desktop.SHELL + MOCK_SETTINGS_S24)
    page_set = ctx_set.new_page()
    errs_set = attach_strict_error_guards(page_set)
    page_set.goto(url + "/settings.html", wait_until="networkidle")

    page_set.locator("aside button",has_text="About").click()
    expect(page_set.get_by_text("Your Activity Receipt")).to_be_visible()
    page_set.get_by_role("button",name="Reset Counters").click()
    # Navigate to Features -> Screen Tools
    page_set.locator("aside button", has_text="Features").click()
    page_set.locator(".cv-feature-row", has_text="Screen Tools").click()
    expect(page_set.locator("[data-screen-tools-panel='true']")).to_be_visible()

    expect(page_set.get_by_text("Alt+O unavailable")).to_be_visible()
    # Recent Swatches click-to-copy chips
    chip = page_set.locator("button.st-swatch-chip[data-swatch='#00CC88']")
    expect(chip).to_be_visible()
    chip.click()
    page_set.wait_for_timeout(80)
    s24_ops = page_set.evaluate("window.s24Ops")
    assert any(
        x["cmd"] == "screen_tools_commit_color" and x["hex"] == "#00CC88"
        for x in s24_ops
    ), s24_ops

    # Toggle global hotkeys -> exact settings_patch
    hk_switch = page_set.get_by_role("switch", name="Enable global Screen Tools hotkeys")
    expect(hk_switch).to_have_attribute("aria-checked", "false")
    hk_switch.click()
    expect(hk_switch).to_have_attribute("aria-checked", "true")
    page_set.wait_for_timeout(120)
    s24_ops = page_set.evaluate("window.s24Ops")
    assert any(
        x["cmd"] == "settings_patch" and x["patch"].get("screen_tools_hotkeys_enabled") is True
        for x in s24_ops
    ), s24_ops
    assert not errs_set, f"Settings errors: {errs_set}"
    ctx_set.close()

    browser.close()

server.shutdown()
print("step24-screen-mixer: PASS")
