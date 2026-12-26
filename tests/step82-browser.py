"""Integration regressions for production Settings and the two static shell entries.

After npm run build: python -m pip install playwright; python -m playwright install chromium
Then: python tests/step82-browser.py
Optional: --chromium PATH (existing Chromium), --screenshots DIR (outside the repo).
The Tauri transport is simulated; native Windows behavior is a separate smoke test.
"""
import argparse
import json
import re
import threading
from time import monotonic
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from playwright.sync_api import expect, sync_playwright

ROOT = Path(__file__).resolve().parents[1]
DIST = ROOT / "dist"
SIZES = [(960, 650), (820, 540)]

# A representative saved desktop payload, deliberately starting with BOTH shells hidden.
# The host owns this state. The test can interleave IPC reads, tray events, and user input.
BRIDGE = r"""
(() => {
  const callbacks = new Map(), subscriptions = new Map();
  let next = 0, release, safeMode = false;
  const gate = new Promise(r => release = r);
  const q = new URLSearchParams(location.search);
  const state = {
    bar_enabled:false, bar_shape:'island', bar_monitor:'primary', bar_position:'center',
    bar_edge_margin_px:16, island_top_offset_px:10, island_custom_x:null, island_custom_y:null,
    resting_content:'pet',pet_type:'cat',pet_behavior:'auto',resting_scale_pct:100,open_scale_pct:100,
    corner_roundness:'balanced',glass_theme:'obsidian',live_video_path:null,accent_color:'ice_blue',
    rim_intensity_pct:100,collapsed_click_through:'interactive',hover_expand_delay_ms:0,
    auto_collapse_delay_ms:350,hidden_until_hover:false,slim_on_maximized:false,animation_speed:'normal',
    motion_profile:'fluid',reduce_motion_mode:'system',dock_enabled:false,dock_skin:'icon_orb',
    dock_pet_type:'cat',dock_pet_follows_bar:true,dock_orb_size_px:54,dock_idle_opacity_pct:88,
    dock_hover_scale_pct:106,dock_snap_edges:true,dock_match_bar_theme:true,dock_glass_theme:'obsidian',
    dock_accent_color:'cyan',dock_idle_pulse:true,dock_x:null,dock_y:null};
  if(q.has('media')) Object.assign(state,{glass_theme:'live_video',live_video_path:'C:/QA/selected.webm',
    live_video_cache_key:'clip-00000000000000000000000000000001.webm'});
  if(q.has('shell')) Object.assign(state,{bar_enabled:true,dock_enabled:true});
  const qa = window.qa = {state, release, calls:[], allowListen:!q.has('retry'), liveAvailable:false,
    attempts:0, reads:0, csp:[], writes:[], snapshot() {return structuredClone(state);},
    publish(patch) {Object.assign(state,patch);for (const [event,cb] of subscriptions.values()) {
      if(event==='settings:updated') cb({event, payload:this.snapshot()}); }},
    listeners(){return [...subscriptions.values()].filter(([name]) => name==='settings:updated').length;}
  };
  document.addEventListener('securitypolicyviolation',e=>qa.csp.push([e.violatedDirective,e.blockedURI]));
  async function listen(event,cb) {
    if(event==='settings:updated') {
      qa.attempts++;
      if(!qa.allowListen) throw Error('intentional test subscription outage');
    }
    const id=++next; subscriptions.set(id,[event,cb]); return id;
  }
  async function invoke(cmd,args={}) {
    qa.calls.push(cmd);
    switch(cmd) {
      case 'plugin:event|listen': return listen(args.event,callbacks.get(args.handler));
      case 'plugin:event|unlisten': subscriptions.delete(args.eventId);return;
      case 'settings_get': {
        qa.reads++; const s=qa.snapshot(); if(q.has('hold')) await gate; return s;
      }
      case 'settings_patch': qa.writes.push(structuredClone(args.patch));qa.publish(args.patch);return qa.snapshot();
      case 'settings_recovery': return q.has('recovery') ? 'Recovered defaults: settings.corrupt-fixture.json' : null;
      case 'live_video_available': return qa.liveAvailable;
      case 'live_video_source': return null;
      case 'settings_path': return 'C:/QA/settings.json';
      case 'safe_mode':
        if(typeof args.enabled==='boolean'){safeMode=args.enabled;for(const [name,cb] of subscriptions.values()) if(name==='privacy:changed')cb({event:name,payload:safeMode});}
        return safeMode;
      case 'list_monitors': return [{id:'primary',label:'Primary',primary:true,x:0,y:0,width:1920,height:1080,scale:1}];
      case 'shell_ready':case 'shell_layout': return {x:140,y:48,width:320,height:300};
      case 'shell_geometry': return;
      case 'shell_menu_state': return {x:140,y:48,width:320,height:300};
      default: throw Error('Unexpected command: '+cmd);
    }
  }
  window.isTauri=true;
  window.__TAURI_INTERNALS__={invoke,transformCallback(cb){const id=++next;callbacks.set(id,cb);return id;},
    unregisterCallback(id){callbacks.delete(id);},convertFileSrc:p=>p};
  window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener(event,id){subscriptions.delete(id);}};
  window.__TAURI__={core:{invoke,convertFileSrc:p=>p},event:{async listen(event,cb){const id=await listen(event,cb);
    return ()=>subscriptions.delete(id);}}};
})();
"""


def check(condition, message):
    if not condition:
        raise AssertionError(message)


def wait_js(page, expression, timeout=5000):
    # CDP returns ordinary evaluated values; Playwright's wait_for_function internally
    # evals strings in the page, which is rightly blocked by production script-src.
    end = monotonic() + timeout / 1000
    while monotonic() < end:
        if page.evaluate(expression):
            return
        page.wait_for_timeout(50)
    raise AssertionError("timed out: " + expression)


def make_server():
    csp = json.loads((ROOT / "src-tauri/tauri.conf.json").read_text())["app"]["security"]["csp"]

    class App(SimpleHTTPRequestHandler):
        def end_headers(self):
            self.send_header("Content-Security-Policy", csp)
            self.send_header("Cache-Control", "no-store")
            super().end_headers()

        def log_message(self, *_args):
            pass

    # Multiple WebViews can request their assets in the same Chromium burst.
    class AssetServer(ThreadingHTTPServer):
        request_queue_size = 64

    return AssetServer(("127.0.0.1", 0), partial(App, directory=str(DIST)))


def dock_tab(page):
    page.get_by_role("navigation", name="Settings sections").get_by_role("button", name="Floating Dock").click()
    expect(page.get_by_role("region", name="Dock Playground")).to_be_visible()
    return page.get_by_role("button", name="Drag or click preview Dock orb")


def write_gate(page, url):
    page.goto(url + "/settings.html?hold")
    wait_js(page, "qa.reads >= 1")
    expect(page.get_by_text("Loading settings", exact=True)).to_be_visible()
    page.get_by_role("navigation").get_by_role("button", name="Floating Dock").click()
    orb = page.locator(".dock-play .demo-orb")
    expect(orb).to_be_attached()
    # Programmatic events also exercise the hook guard, even if the subtree is inert.
    orb.dispatch_event("contextmenu", {"button": 2})
    candidate = page.locator(".dock-play [role=menuitem]").first
    expect(candidate).to_be_attached()
    candidate.dispatch_event("click")
    page.keyboard.press("Control+s")
    page.evaluate("qa.release()")
    expect(page.locator(".sidebar .status-pill")).to_have_text("Tray Only")
    expect(page.get_by_text("All changes saved", exact=True)).to_be_visible()
    check(page.evaluate("qa.writes.length === 0"), "queued or sent an edit before hydration")
    # Ensure this isn't a false pass from writes being disabled permanently.
    if page.locator(".dock-play [role=menu]").count():
        page.keyboard.press("Escape")
    orb.focus()
    page.keyboard.press("Shift+F10")
    page.get_by_role("menuitem", name="Show Island").click()
    wait_js(page, "qa.writes.some(p=>p.bar_enabled===true && Object.keys(p).length===1)")
    expect(page.locator(".sidebar .status-pill")).to_have_text("Island Only")


def sync_recovery(page, url):
    page.goto(url + "/settings.html?retry")
    expect(page.get_by_role("button", name=re.compile("Save.*apply", re.I))).to_be_enabled()
    expect(page.get_by_text("Live updates unavailable", exact=False).first).to_be_visible()
    # A real tray could change state DURING the outage, before any subscriber exists.
    page.evaluate("qa.publish({bar_enabled:true,dock_enabled:true}); qa.allowListen=true")
    wait_js(page, "qa.attempts>=2 && qa.listeners()===1 && qa.reads>=2", timeout=15000)
    expect(page.locator(".sidebar .status-pill")).to_have_text("Island + Dock Active")
    page.evaluate("qa.publish({bar_enabled:false,dock_enabled:false})")
    expect(page.locator(".sidebar .status-pill")).to_have_text("Tray Only")
    expect(page.get_by_text("Live updates unavailable", exact=False)).to_have_count(0,timeout=10000)


def menu_focus(page, url, shot):
    page.goto(url + "/settings.html")
    orb = dock_tab(page)
    page.evaluate("qa.publish({bar_enabled:true,dock_enabled:true})")
    expect(page.locator(".sidebar .status-pill")).to_have_text("Island + Dock Active")
    orb.focus()
    page.keyboard.press("Shift+F10")
    menu = page.get_by_role("menu", name="Preview Dock menu")
    expect(menu.get_by_role("menuitem")).to_have_text(["Hide Island","Open Settings","Hide Dock"])
    page.evaluate("qa.publish({bar_enabled:false,bar_shape:'notch'})")
    expect(menu.get_by_role("menuitem")).to_have_text(["Show Notch","Open Settings","Hide Dock"])
    if shot:
        page.screenshot(path=str(shot / "dock-menu.png"))
    page.keyboard.press("End")
    expect(menu.get_by_role("menuitem", name="Hide Dock")).to_be_focused()
    page.keyboard.press("Enter")
    expect(menu).to_have_count(0)
    expect(orb).to_be_focused()
    check(page.evaluate("qa.writes.some(p=>p.dock_enabled===false && Object.keys(p).length===1)"),
          "Hide Dock did not send an explicit false")
    page.keyboard.press("Shift+F10")
    page.keyboard.press("Escape")
    expect(orb).to_be_focused()


def unavailable_clip(page, url, shot):
    page.goto(url + "/settings.html?media&recovery")
    expect(page.get_by_text("Clip unavailable — please select again", exact=False)).to_be_visible()
    expect(page.get_by_text("Selected clip", exact=True)).to_have_count(0)
    expect(page.get_by_text("Recovered defaults: settings.corrupt-fixture.json",exact=False)).to_be_visible()
    expect(page.get_by_role("button",name="Choose video")).to_be_enabled()
    # Returning from Explorer after restoring a cached copy must refresh the diagnostic.
    page.evaluate("qa.liveAvailable=true; window.dispatchEvent(new Event('focus'))")
    expect(page.get_by_text("Selected clip", exact=True)).to_be_visible()
    page.evaluate("qa.liveAvailable=false; window.dispatchEvent(new Event('focus'))")
    expect(page.get_by_text("Clip unavailable — please select again", exact=False)).to_be_visible()
    if shot:
        page.screenshot(path=str(shot / "recovery-notice.png"))
        page.get_by_text("Clip unavailable — please select again", exact=False).scroll_into_view_if_needed()
        page.screenshot(path=str(shot / "missing-cache.png"))


def actual_shells(page, url, shot):
    for path, surface in (("index.html","#island"),("dock.html","#orb")):
        page.goto(url + "/" + path + "?shell")
        wait_js(page, "qa.calls.includes('shell_ready') && document.documentElement.dataset.shown==='true'")
        el = page.locator(surface)
        expect(el).to_be_visible()
        el.click(button="right")
        expect(page.get_by_role("menu")).to_be_visible()
        if path == "index.html":
            expect(page.get_by_role("menuitem")).to_have_text(["Hide Floating Dock","Open Settings"])
        else:
            expect(page.get_by_role("menuitem")).to_have_text(["Hide Island","Open Settings","Hide Dock"])
        if shot:
            page.screenshot(path=str(shot / path.replace(".html","-runtime.png")))
        check(not page.evaluate("qa.csp"),"CSP issue in "+path)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--chromium")
    parser.add_argument("--screenshots", type=Path)
    opts=parser.parse_args()
    check((DIST/"settings.html").is_file(), "Run npm run build first")
    if opts.screenshots:
        opts.screenshots.mkdir(parents=True, exist_ok=True)
    server=make_server()
    thread=threading.Thread(target=server.serve_forever,daemon=True)
    thread.start()
    passes=0
    try:
        with sync_playwright() as pw:
            browser=pw.chromium.launch(executable_path=opts.chromium,headless=True)
            try:
                for w,h in SIZES:
                    context=browser.new_context(viewport={"width":w,"height":h},reduced_motion="reduce")
                    context.add_init_script(BRIDGE)
                    shot=opts.screenshots / f"{w}x{h}" if opts.screenshots else None
                    if shot:
                        shot.mkdir(exist_ok=True)
                    for test in (write_gate,sync_recovery,menu_focus,unavailable_clip,actual_shells):
                        page=context.new_page()
                        errors=[]
                        page.on("pageerror",lambda e: errors.append(str(e)))
                        page.on("console",lambda m: errors.append(m.text) if m.type=="error" else None)
                        page.on("requestfailed",lambda r: errors.append(f"{r.url}: {r.failure}") if r.failure != "net::ERR_ABORTED" else None)
                        page.on("response",lambda r: errors.append(f"HTTP {r.status}: {r.url}") if r.status>=400 else None)
                        url=f"http://127.0.0.1:{server.server_port}"
                        try:
                            if test in (write_gate,sync_recovery):
                                test(page,url)
                            else:
                                test(page,url,shot)
                            check(not page.evaluate("qa.csp"), "CSP violations: "+str(page.evaluate("qa.csp")))
                            check(not errors, "Browser errors: "+repr(errors))
                            passes+=1
                            print(f"PASS {w}x{h} {test.__name__}", flush=True)
                        finally:
                            page.close()
                    context.close()
            finally:
                browser.close()
    finally:
        server.shutdown()
        server.server_close()
    print(f"{passes} browser scenarios passed; no console errors, CSP violations or missing assets.")


if __name__=="__main__":
    main()
