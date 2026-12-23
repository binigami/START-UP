"""Test production Settings and static menus under the app's strict CSP.

    npm run build
    python -m pip install playwright
    python -m playwright install chromium
    python tests/step9-browser.py [--chromium PATH] [--screenshots DIRECTORY]

Tauri transport is simulated; HWND focus, pointer pass-through, mixed-DPI
placement, and DWM are covered by Rust tests or the Windows smoke checklist.
"""
import argparse
import importlib.util
from pathlib import Path
import re
from threading import Thread

from playwright.sync_api import expect, sync_playwright

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("step82_browser", HERE / "step82-browser.py")
baseline = importlib.util.module_from_spec(spec)
spec.loader.exec_module(baseline)

BRIDGE = baseline.BRIDGE.replace(
    'qa.calls.push(cmd);',
    'qa.calls.push(cmd); (qa.requests??=[]).push([cmd,structuredClone(args)]);',
).replace(
    'const qa = window.qa = {state,',
    '''const qa = window.qa = {state,
      emit(event,payload) {for(const [name,cb] of subscriptions.values()) {
        if(name===event) cb({event,payload}); }},
      answer(open) {
        const dock=location.pathname.endsWith('dock.html');
        return {x:innerWidth/2,y:dock?innerHeight/2:12,width:innerWidth,height:innerHeight,open};
      },''',
).replace(
    "case 'shell_ready':case 'shell_layout': return {x:140,y:48,width:320,height:300};",
    """case 'shell_ready':case 'shell_layout': return qa.answer();
              case 'shell_action':
         if(args.action==='set_dock_enabled') qa.publish({dock_enabled:!!args.enabled});
         if(args.action==='set_bar_enabled') qa.publish({bar_enabled:!!args.enabled});
         return;
       case 'shell_drag': return;""",
).replace(
    "case 'shell_menu_state': return {x:140,y:48,width:320,height:300};",
    "case 'shell_menu_state': return qa.answer(args.open);",
).replace(
    "if(q.has('shell')) Object.assign(state,{bar_enabled:true,dock_enabled:true});",
    """if(q.has('shell')) Object.assign(state,{bar_enabled:true,dock_enabled:true});
       if(q.has('click')) Object.assign(state,{bar_open_trigger:'click',wheel_trigger:'click'});
       if(q.has('launch')) Object.assign(state,{bar_open_on_launch:true});
       if(q.has('omnitrix')) Object.assign(state,{dock_skin:'omnitrix'});
       if(q.has('release')) Object.assign(state,{wheel_release_to_select:true,wheel_trigger:'click'});""",
)


def assert_layout(page):
    size = page.evaluate("""() => ({
      window: innerWidth,
      root: document.documentElement.scrollWidth,
      body: document.body.scrollWidth
    })""")
    assert max(size["root"], size["body"]) <= size["window"] + 1, f"horizontal overflow: {size}"


def ready(page, app_url, page_name):
    page.goto(f"{app_url}/{page_name}")
    if "settings" in page_name:
        baseline.wait_js(page, "qa.reads > 0 && qa.writes.length===0")
        expect(page.get_by_role("button", name="Save & apply")).to_be_enabled()
        quiet = page.evaluate("matchMedia('(prefers-reduced-motion: reduce)').matches")
        expect(page.locator(".studio")).to_have_attribute("data-quiet", str(quiet).lower())
    else:
        baseline.wait_js(page, "qa.calls.includes('shell_ready') && document.documentElement.dataset.shown==='true'")


def tab(page, name):
    page.get_by_role("navigation", name="Settings sections").get_by_role("button", name=name, exact=True).click()
    assert_layout(page)


def snap(page, shots, name):
    assert_layout(page)
    # A CSS animation setting does not finish Motion-driven tab transitions.
    if name.endswith("gallery"):
        expect(page.locator(".panel-shell")).to_have_css("opacity", "1")
    if shots:
        page.screenshot(path=str(shots / f"{name}.png"), animations="disabled")


def choose(page, name, role="radio"):
    locator = page.get_by_role(role, name=name, exact=True)
    locator.click()
    return locator


def preview(page, kind):
    box = page.locator(f'[data-menu-preview="{kind}"]')
    expect(box).to_be_visible()
    if box.get_attribute("data-open") != "true":
        name = "Open bar menu preview" if kind == "bar" else "Open radial wheel preview"
        box.get_by_role("button", name=name).click()
    expect(box).to_have_attribute("data-open", "true")
    return box


def watch_write(page, predicate):
    baseline.wait_js(page, f"qa.writes.some({predicate})")


def bar_settings(page, url, shots):
    ready(page, url, "settings.html?shell")
    tab(page, "Notch / Island")
    snap(page, shots, "notch-island-gallery")
    tab(page, "Bar Menu")
    expect(page.get_by_role("radiogroup", name="Bar menu layout")).to_be_visible()
    choose(page, "Compact row")
    box = preview(page, "bar")
    snap(page, shots, "bar-menu-compact-row")
    choose(page, "Grid cards")
    watch_write(page, "p=>p.bar_menu_layout==='grid_cards'")
    snap(page, shots, "bar-menu-grid-cards")
    choose(page, "Split panel")
    watch_write(page, "p=>p.bar_menu_layout==='split_panel'")
    choose(page, "Edit Shelf", "button")
    label = page.get_by_role("textbox", name="Rename Shelf")
    label.fill("Studio Slot")
    label.press("Enter")
    watch_write(page, "p=>p.bar_slots?.[0]?.label==='Studio Slot'")
    choose(page, "Move Studio Slot down", "button")
    watch_write(page, "p=>p.bar_slots?.[1]?.label==='Studio Slot'")
    choose(page, "Reset bar slots to defaults", "button")
    watch_write(page, "p=>p.bar_slots?.[0]?.label==='Shelf'")
    expect(page.get_by_role("button", name="Edit Shelf")).to_be_visible()
    if box.get_attribute("data-open") == "true":
        box.get_by_role("button", name="Shelf").first.focus()
        page.keyboard.press("Escape")
        expect(box).to_have_attribute("data-open", "false")


def wheel_settings(page, url, shots):
    ready(page, url, "settings.html?shell")
    tab(page, "Radial Wheel")
    choose(page, "Segmented ring")
    preview(page, "wheel")
    snap(page, shots, "radial-wheel-segmented")
    choose(page, "Circle")
    watch_write(page, "p=>p.wheel_shape==='circle'")
    choose(page, "Segmented ring")
    choose(page, "Edit Placeholder 1", "button")
    rename = page.get_by_role("textbox", name="Rename Placeholder 1")
    rename.fill("Orb Slot")
    rename.press("Enter")
    watch_write(page, "p=>p.wheel_slots?.[0]?.label==='Orb Slot'")
    choose(page, "Move Orb Slot down", "button")
    watch_write(page, "p=>p.wheel_slots?.[1]?.label==='Orb Slot'")
    choose(page, "Reset wheel slots to defaults", "button")
    watch_write(page, "p=>p.wheel_slots?.[0]?.label==='Placeholder 1'")
    tab(page, "Floating Dock")
    expect(page.get_by_role("region", name="Dock Playground")).to_be_visible()
    snap(page, shots, "floating-dock-gallery")
    page.get_by_role("radio", name=re.compile("^Omnitrix")).click()
    watch_write(page, "p=>p.dock_skin==='omnitrix'")
    tab(page, "Radial Wheel")
    preview(page, "wheel")
    snap(page, shots, "radial-wheel-omnitrix")


def runtime_bar(page, url, shots):
    ready(page, url, "index.html?shell&click")
    root = page.locator("#island")
    page.evaluate("qa.emit('shell:hover',{inside:true})")
    expect(root).to_have_attribute("data-s", "idle")
    root.click()
    expect(root).to_have_attribute("data-s", "expanded")
    slots = root.locator(".sb9-slot")
    expect(slots).to_have_text(["Shelf", "Clipboard", "Media", "Focus", "Phone", "Settings", "Alerts"])
    slots.first.focus()
    page.keyboard.press("ArrowRight")
    expect(slots.nth(1)).to_be_focused()
    snap(page, shots, "desktop-bar-default")
    page.evaluate("""qa.publish({bar_slots:[
        {id:'custom',kind:'placeholder',label:'Placeholder 1',icon:'square',enabled:true},
        {id:'shelf',kind:'shelf',label:'Shelf',icon:'layers',enabled:true},
        {id:'more',kind:'more',label:'More',icon:'more',enabled:true},
        {id:'settings',kind:'settings',label:'Settings',icon:'settings',enabled:true}]})""")
    expect(page.get_by_role("button", name="Placeholder 1", exact=True)).to_be_visible()
    page.get_by_role("button", name="Placeholder 1", exact=True).focus()
    page.keyboard.press("Enter")
    expect(page.get_by_text("Placeholder slot — feature coming soon", exact=False).first).to_be_visible()
    page.keyboard.press("ArrowRight")
    expect(page.get_by_role("button", name="Shelf", exact=True)).to_be_focused()
    choose(page, "More", "button")
    expect(page.get_by_text("Coming soon", exact=False).first).to_be_visible()
    choose(page, "Back", "button")
    expect(page.get_by_role("button", name="More", exact=True)).to_be_focused()
    choose(page, "Settings", "button")
    baseline.wait_js(page, "qa.requests.some(([cmd,a])=>cmd==='shell_action'&&a.action==='open_settings')")
    snap(page, shots, "desktop-bar")
    page.keyboard.press("Escape")
    expect(root).to_have_attribute("data-s", "idle")
    root.click(button="right")
    expect(page.get_by_role("menuitem")).to_have_text(["Hide Floating Dock", "Open Settings"])
    page.keyboard.press("Escape")
    ready(page, url, "index.html?shell&launch")
    expect(root).to_have_attribute("data-s", "expanded")


def runtime_wheel(page, url, shots):
    ready(page, url, "dock.html?shell&omnitrix")
    orb = page.locator("#orb")
    orb.click()
    baseline.wait_js(page, "qa.requests.some(([cmd,a])=>cmd==='shell_menu_state'&&a.open&&a.focus)")
    expect(page.get_by_role("button", name="Placeholder 1", exact=True)).to_be_visible()
    choose(page, "Placeholder 1", "button")
    expect(page.get_by_role("status")).to_contain_text("Placeholder slot — feature coming soon")
    choose(page, "More", "button")
    expect(page.get_by_role("status")).to_contain_text("Coming soon")
    choose(page, "Back to radial wheel", "button")
    snap(page, shots, "desktop-omnitrix-wheel")
    page.keyboard.press("Escape")
    baseline.wait_js(page, "qa.requests.some(([cmd,a])=>cmd==='shell_menu_state'&&!a.open)")
    expect(page.get_by_role("button", name="Placeholder 1", exact=True)).to_be_hidden()
    orb.click(button="right")
    expect(page.get_by_role("menuitem")).to_have_text(["Hide Island", "Open Settings", "Hide Dock"])
    page.keyboard.press("Escape")
    orb.click()
    expect(page.get_by_role("button", name="Placeholder 1", exact=True)).to_be_visible()
    page.evaluate("qa.emit('shell:menu-close',{reason:'outside'})")
    expect(page.get_by_role("button", name="Placeholder 1", exact=True)).to_be_hidden()
    # A mouse press on the compact orb, then movement into a far sector,
    # should select on release without requiring another click.
    ready(page, url, "dock.html?shell&release&omnitrix")
    orb_box = orb.bounding_box()
    page.mouse.move(orb_box["x"] + orb_box["width"]/2, orb_box["y"] + orb_box["height"]/2)
    page.mouse.down()
    expect(page.locator("#dock-wheel")).to_have_attribute("data-open", "true")
    ring = page.locator("#dock-wheel").bounding_box()
    page.mouse.move(ring["x"] + ring["width"]/2, ring["y"] + ring["height"]*.15, steps=4)
    page.mouse.up()
    expect(page.get_by_role("status")).to_contain_text("Placeholder 1: Placeholder slot")
    page.keyboard.press("Escape")
    expect(orb).to_be_focused()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--chromium")
    parser.add_argument("--screenshots", type=Path)
    opts = parser.parse_args()
    server = baseline.make_server()
    thread = Thread(target=server.serve_forever, daemon=True)
    thread.start()
    url = f"http://127.0.0.1:{server.server_port}"
    checks = 0
    try:
        with sync_playwright() as pw:
            browser = pw.chromium.launch(executable_path=opts.chromium, headless=True)
            for width, height in baseline.SIZES:
                for reduced in ("no-preference", "reduce"):
                    ctx = browser.new_context(viewport={"width": width, "height":height}, reduced_motion=reduced)
                    ctx.add_init_script(BRIDGE)
                    shots = opts.screenshots / f"{width}x{height}-{reduced}" if opts.screenshots else None
                    if shots:
                        shots.mkdir(exist_ok=True, parents=True)
                    for scenario in (bar_settings, wheel_settings, runtime_bar, runtime_wheel):
                        page = ctx.new_page()
                        errors = []
                        page.on("pageerror", lambda error: errors.append(str(error)))
                        page.on("console", lambda message: errors.append(message.text) if message.type == "error" else None)
                        page.on("response", lambda response: errors.append(f"HTTP {response.status} {response.url}") if response.status >= 400 else None)
                        page.on("requestfailed", lambda req: errors.append(f"{req.failure} {req.url}") if req.failure != "net::ERR_ABORTED" else None)
                        page.on("request", lambda req: errors.append("unexpected remote request: " + req.url) if not req.url.startswith(url + "/") else None)
                        try:
                            scenario(page, url, shots)
                            assert not page.evaluate("qa.csp"), page.evaluate("qa.csp")
                            assert not errors, errors
                            assert_layout(page)
                            print(f"PASS {width}x{height} {reduced} {scenario.__name__}", flush=True)
                            checks += 1
                        finally:
                            page.close()
                    ctx.close()
            browser.close()
    finally:
        server.shutdown()
        server.server_close()
        thread.join()
    print(f"{checks} scenarios passed under production CSP; no console errors or horizontal overflow.")


if __name__ == "__main__":
    main()
