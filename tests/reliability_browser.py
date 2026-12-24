"""Step 8.2 shell integration regressions. Run after npm run build:
    python -m pip install playwright
    python -m playwright install chromium
    python tests/reliability_browser.py [--chromium PATH]
Only localhost + the built dist tree are served. The mock replaces native IPC, not
the real menus, shell scripts, Chromium decoder/canvas, timers, or event handlers.
The synthetic VP8 fixture is 32x24 at 5 fps: two seconds black, then six lime.
"""
import argparse
from contextlib import contextmanager
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
from threading import Thread
from time import monotonic, sleep
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[1]
CSP = json.loads((ROOT / "src-tauri/tauri.conf.json").read_text(encoding="utf8"))["app"]["security"]["csp"]


class LocalFiles(SimpleHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/qa-dark-green.webm":
            clip = (ROOT / "tests/fixtures/black-then-green.webm").read_bytes()
            self.send_response(200)
            self.send_header("Content-Type", "video/webm")
            self.send_header("Content-Length", str(len(clip)))
            self.end_headers()
            self.wfile.write(clip)
        else:
            super().do_GET()

    def end_headers(self):
        self.send_header("Content-Security-Policy", CSP)
        super().end_headers()

    def log_message(self, *_):
        pass


@contextmanager
def serving():
    if not (ROOT / "dist/index.html").is_file():
        raise SystemExit("Run npm run build first.")
    with ThreadingHTTPServer(("127.0.0.1", 0), partial(LocalFiles, directory=str(ROOT / "dist"))) as srv:
        thread = Thread(target=srv.serve_forever, daemon=True)
        thread.start()
        try:
            yield f"http://127.0.0.1:{srv.server_port}/"
        finally:
            srv.shutdown()
            thread.join()


MOCK = """
const cfg=CONFIG, state={bar_enabled:true,dock_enabled:cfg.dock!==false,bar_shape:'notch',
  resting_content:'dot',...cfg.settings};
const q=window.shellQA={state,calls:[],listeners:{},attempts:{},errors:[],
  emit:(n,p)=>q.listeners[n]?.({payload:p}), settings:p=>{
    Object.assign(state,p);q.emit('settings:updated',{...state});
  }};
document.addEventListener('securitypolicyviolation',e=>q.errors.push(e.violatedDirective));
window.__TAURI__={core:{
  convertFileSrc:()=>location.origin+'/qa-dark-green.webm',
  async invoke(n,args){
    q.calls.push([n,args]);
    switch(n){
      case 'shell_ready':
        if(cfg.badReady && q.calls.filter(x=>x[0]===n).length===1)throw Error('injected ready failure');
        return {x:innerWidth/2,y:location.pathname.endsWith('dock.html')?innerHeight/2:0,width:innerWidth,height:innerHeight};
      case 'shell_menu_state': return {x:innerWidth/2,y:location.pathname.endsWith('dock.html')?innerHeight/2:0,width:innerWidth,height:innerHeight};
      case 'settings_get':
        if(cfg.hungRead && q.calls.filter(x=>x[0]===n).length===1)return new Promise(()=>{});
        return {...state};
      case 'shell_action':
        if(args.action==='set_bar_enabled')state.bar_enabled=args.enabled;
        if(args.action==='set_dock_enabled')state.dock_enabled=args.enabled;
        return;
      case 'live_video_source':return {revision:'fixture-v1',path:'/qa-dark-green.webm'};
      default:return;
    }
  }}, event:{
    async listen(name,fn){
      q.attempts[name]=(q.attempts[name]||0)+1;
      if(name===cfg.hang)return new Promise(()=>{});
      if(name===cfg.delayed)await new Promise(ok=>q.releaseListener=ok);
      if(name===cfg.badListener && q.attempts[name]===1)throw Error('injected listener failure');
      if(q.listeners[name])throw Error('duplicate listener '+name);
      q.listeners[name]=fn;
      return ()=>delete q.listeners[name];
    }
  }};
"""


def wait_for(page, expression, timeout=8000):
    # Poll via DevTools, not the page's eval() (forbidden by the real CSP).
    until = monotonic() + timeout / 1000
    while monotonic() < until:
        if page.evaluate(expression):
            return
        sleep(.04)
    raise AssertionError(f"Timed out: {expression}")


def exercise(browser, url, width, height):
    errors = []
    def page_for(path, config):
        page = browser.new_page(viewport={"width": width, "height": height})
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.on("console", lambda m: errors.append(m.text) if m.type == "error" else None)
        page.on("response", lambda r: errors.append(f"HTTP {r.status}: {r.url}") if r.status >= 400 else None)
        page.add_init_script(MOCK.replace("CONFIG", json.dumps(config), 1))
        page.goto(url + path, wait_until="load")
        return page

    def close(page):
        assert not page.evaluate("shellQA.errors"), "CSP violations"
        page.context.close()

    def labels(page):
        return page.get_by_role("menuitem").all_text_contents()

    for path, selector in [("index.html", "#island"), ("dock.html", "#orb")]:
        # One slow optional listener and one outright rejection must not gate ready.
        p = page_for(path, {"badListener":"shell:outside", "hang":"shell:maximized", "badReady":True})
        wait_for(p, "document.documentElement.dataset.shown==='true'")
        wait_for(p, "shellQA.attempts['shell:outside']===2 && !!shellQA.listeners['shell:outside']")
        assert p.evaluate("shellQA.attempts['settings:updated']") == 1
        assert p.evaluate("shellQA.calls.filter(x=>x[0]==='shell_ready').length") >= 2
        p.locator(selector).dispatch_event("contextmenu", {"clientX":230,"clientY":75})
        if path == "index.html":
            assert labels(p) == ["Hide Floating Dock", "Open Settings"]
            p.evaluate("shellQA.settings({dock_enabled:false,bar_shape:'island'})")
            assert labels(p) == ["Show Floating Dock", "Open Settings"]
            # Backend has already enabled dock, but the broadcast is late. The visible
            # Show choice must explicitly request true, not toggle the dock off.
            p.evaluate("shellQA.state.dock_enabled=true")
            p.get_by_role("menuitem",name="Show Floating Dock").click()
            args=p.evaluate("shellQA.calls.filter(x=>x[0]==='shell_action').at(-1)[1]")
            assert args == {"action":"set_dock_enabled","enabled":True} and p.evaluate("shellQA.state.dock_enabled")
        else:
            assert labels(p) == ["Hide Notch","Open Settings","Hide Dock"]
            p.evaluate("shellQA.settings({bar_enabled:false,bar_shape:'island'})")
            assert labels(p) == ["Show Island","Open Settings","Hide Dock"]
            p.evaluate("shellQA.state.bar_enabled=true")
            p.get_by_role("menuitem",name="Show Island").click()
            args=p.evaluate("shellQA.calls.filter(x=>x[0]==='shell_action').at(-1)[1]")
            assert args == {"action":"set_bar_enabled","enabled":True}
            assert p.evaluate("shellQA.state.bar_shape==='island' && shellQA.state.bar_enabled")
            p.locator(selector).dispatch_event("contextmenu", {"clientX":230,"clientY":75})
            p.get_by_role("menuitem",name="Hide Dock").click()
            assert p.evaluate("shellQA.calls.filter(x=>x[0]==='shell_action').at(-1)[1]") == {"action":"set_dock_enabled","enabled":False}
        close(p)
    p=page_for("index.html", {"hungRead":True,"delayed":"settings:updated"})
    wait_for(p, "shellQA.calls.some(x=>x[0]==='shell_ready')")
    p.evaluate("shellQA.settings({bar_shape:'island'}); shellQA.releaseListener()")
    wait_for(p, "document.documentElement.dataset.shown==='true' && document.querySelector('#island').dataset.shape==='island'")
    close(p)
    p=page_for("index.html", {"delayed":"settings:updated"})
    wait_for(p, "document.documentElement.dataset.shown==='true'")
    p.evaluate("shellQA.settings({bar_shape:'island'}); shellQA.releaseListener()")
    wait_for(p, "document.querySelector('#island').dataset.shape==='island'")
    assert p.evaluate("shellQA.attempts['settings:updated']") == 1
    close(p)
    print(f"PASS {width}x{height}: optional listener/ready recovery, both live menus and explicit user intent")
    p=page_for("index.html", {"settings":{"glass_theme":"live_video","live_video_path":"test.webm"}})
    # The idle seek lands inside the black section. No video element/loop should
    # be kept alive just to hunt for a palette in the folded shell.
    wait_for(p, "document.querySelector('#bar-video').dataset.lvState==='fallback'")
    assert p.locator("video").count() == 0
    p.evaluate("shellQA.emit('shell:hover',{inside:true})")
    wait_for(p, """()=>{
      const paint=document.querySelector('#bar-video').closest('[data-lv-paint]');
      const [r,g,b]=paint.style.getPropertyValue('--lv-rgb').trim().split(/ +/).map(Number);
      return g>210 && r<40 && b<40;
    }""",timeout=14000)
    p.evaluate("shellQA.emit('shell:hover',{inside:false})")
    wait_for(p, "document.querySelector('#bar-video').dataset.lvState==='palette' && !document.querySelector('video')")
    close(p)
    assert not errors, errors
    print(f"PASS {width}x{height}: black still -> green playing frame -> cached collapsed tint; zero console errors/CSP violations")


if __name__ == "__main__":
    args=argparse.ArgumentParser(description=__doc__)
    args.add_argument("--chromium",help="Optional existing Chromium executable")
    options=args.parse_args()
    with serving() as url, sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path=options.chromium,headless=True)
        try:
            for size in [(960,650),(820,540)]:
                exercise(browser,url,*size)
        finally:
            browser.close()
