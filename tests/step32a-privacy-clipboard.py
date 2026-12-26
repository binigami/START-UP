"""Sprint 32A isolated renderer regression. Native HWND/clipboard/drag remains a Windows smoke test.

Run npm run build first, then python tests/step32a-privacy-clipboard.py [--chromium PATH].
The --root public option runs only these vanilla surfaces from the unbuilt source.
A missing cat asset in a source-only audit bundle receives an empty, test-only animation.
"""
from pathlib import Path
from threading import Thread
import argparse
import importlib.util
from playwright.sync_api import expect, sync_playwright

here = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("desktop", here / "step11-compression-ui.py")
desktop = importlib.util.module_from_spec(spec)
spec.loader.exec_module(desktop)
s9 = desktop.s9

MOCK = """
window.privateClip = 'SPRINT32-PRIVATE-CLIP-SENTINEL';
window.privateFile = 'SPRINT32-PRIVATE-FILE-SENTINEL.pdf';
window.ops32 = [];
window.safe32 = false;
const original32 = window.__TAURI__.core.invoke;
window.clips32 = Array.from({length:20}, (_,i)=>({id:String(i),kind:i===0?'image':'text',name:i===1?privateClip:'Preview clip '+i,thumb:i===0?'data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///ywAAAAAAQABAAACAUwAOw==':null}));
window.__TAURI__.core.invoke = async (cmd,args={})=>{
  ops32.push([cmd,args]);
  if(cmd==='safe_mode'){
    if(typeof args.enabled==='boolean'){safe32=args.enabled;qa.emit('privacy:changed',safe32)}
    return safe32;
  }
  // Deliberately deliver unredacted mock rows even while Safe Mode is on:
  // UI must independently remove stale content instead of relying on CSS.
  if(cmd==='clipboard_action'&&args.action==='list')return structuredClone(clips32);
  if(cmd==='shelf_action'&&args.action==='list')return [{id:'private-file',name:privateFile,missing:false}];
  if(cmd==='clipboard_action'||cmd==='clipboard_start_drag')return null;
  if(cmd==='phone_bridge_state'||cmd==='phone_bridge_action')return {connection:{status:'connected',phone_name:'Phone'},phone_clipboard_history:[],notifications:[],pc_notifications:[],gallery:[]};
  return original32(cmd,args);
};
window.privacy32=(on)=>{safe32=on;qa.emit('privacy:changed',on)};
"""
SLOTS = [dict(id=k,label=k.title(),icon="circle",enabled=True,kind=k) for k in ["clipboard","shelf","media","settings"]]

def ready(page,url,which):
    s9.ready(page,url,which+".html?shell&click")
    page.evaluate("""slots=>qa.publish({bar_enabled:true,dock_enabled:true,bar_slots:slots,wheel_slots:slots,
        clipboard_enabled:true,shelf_enabled:true,bar_expanded_height:200,bar_expanded_width:520,
        wheel_anim_speed:'instant',reduce_motion_mode:'on',bar_pin_open:false,auto_collapse_delay_ms:250,
        bar_open_trigger:'click',wheel_trigger:'click'})""",SLOTS)
    page.wait_for_function("ops32.some(([c])=>c==='safe_mode')")

def no_sentinel(page):
    assert "SPRINT32-PRIVATE-" not in page.locator("body").evaluate("el=>el.outerHTML"), "private text, title, or aria-label remains in DOM"

def notch(page,url):
    ready(page,url,"index")
    opener=page.locator("#bar-opener")
    opener.evaluate("el=>el.click()")
    page.locator('.sb9-slot[data-kind=clipboard]').evaluate("el=>el.click()")
    panel=page.locator('.dt')
    expect(panel.locator(".dt-item")).to_have_count(20)
    search=panel.get_by_role("searchbox")
    search.fill("Preview clip")
    search.evaluate("e=>e.setSelectionRange(3,5)")
    page.evaluate("qa.emit('clipboard:changed')")
    expect(panel.locator(".dt-item")).to_have_count(19)
    assert search.evaluate("e=>document.activeElement===e&&e.selectionStart===3&&e.selectionEnd===5")
    search.fill("")
    page.evaluate("document.activeElement.blur()")
    panel.get_by_role("button",name="Large Icons").evaluate("el=>el.click()")
    rail=panel.locator(".dt-items")
    expect(rail).to_have_class("dt-items dt-large-icons")
    assert rail.evaluate("e=>e.scrollWidth>e.clientWidth")
    rail.dispatch_event("wheel",{"deltaY":140})
    assert rail.evaluate("e=>e.scrollLeft")>0
    before=rail.evaluate("e=>e.scrollLeft")
    panel.locator(".dt-item").first.get_by_role("button",name="Copy",exact=True).evaluate("e=>e.click()")
    expect(panel.get_by_role("status")).to_contain_text("Copied")
    assert rail.evaluate("e=>e.scrollLeft")==before
    expect(page.locator("#island")).to_have_attribute("data-s","expanded")
    panel.locator(".dt-item").first.get_by_role("button",name="Drag",exact=True).evaluate("e=>e.click()")
    assert page.evaluate("ops32.some(([c,p])=>c==='clipboard_start_drag'&&p.id==='0')")
    # Outside dismissal after copy hold expires; reopen at <=5 sec.
    page.wait_for_timeout(1200)
    page.evaluate("qa.emit('shell:menu-close',{reason:'outside'})")
    expect(page.locator("#island")).to_have_attribute("data-s","idle")
    opener.evaluate("el=>el.click()")
    expect(panel.locator(".dt-item")).to_have_count(20)
    assert rail.evaluate("e=>e.scrollLeft")==before
    page.evaluate("qa.emit('shell:menu-close',{reason:'outside'})")
    expect(page.locator("#island")).to_have_attribute("data-s","idle")
    page.wait_for_timeout(10030)
    opener.evaluate("el=>el.click()")
    expect(panel).to_be_hidden()
    # Restore clipboard and prove both text and title vanish on live privacy edge.
    page.locator('.sb9-slot[data-kind=clipboard]').evaluate("el=>el.click()")
    expect(panel.locator(".dt-item")).to_have_count(20)
    assert page.locator("body").evaluate("e=>e.outerHTML.includes(privateClip)")
    page.evaluate("privacy32(true);qa.emit('clipboard:changed')")
    expect(panel).to_contain_text("Hidden in Screen-Share Safe Mode")
    no_sentinel(page)
    page.evaluate("privacy32(false)")
    expect(panel.locator(".dt-item")).to_have_count(20)

def dock(page,url):
    ready(page,url,"dock")
    page.locator("#orb").evaluate("n=>n.click()")
    expect(page.locator("#dock-wheel")).to_have_attribute("data-phase","open")
    page.locator('#dock-wheel [data-slot-id=clipboard]').evaluate("n=>n.dispatchEvent(new MouseEvent('click',{bubbles:true}))")
    expect(page.locator(".dt .mh-sector")).not_to_have_count(0)
    assert page.locator("body").evaluate("e=>e.outerHTML.includes(privateClip)")
    page.evaluate("privacy32(true);qa.emit('clipboard:changed')")
    expect(page.locator(".dt")).to_contain_text("Hidden in Screen-Share Safe Mode")
    no_sentinel(page)

def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("--chromium")
    parser.add_argument("--root",choices=["dist","public"],default="dist")
    args=parser.parse_args()
    s9.baseline.DIST=here.parent/args.root
    server=s9.baseline.make_server()
    Thread(target=server.serve_forever,daemon=True).start()
    url="http://127.0.0.1:"+str(server.server_port)
    with sync_playwright() as pw:
        browser=pw.chromium.launch(executable_path=args.chromium,headless=True,args=["--no-sandbox","--disable-dev-shm-usage"])
        for test in [notch,dock]:
            page=browser.new_page(viewport={"width":960,"height":650})
            page.add_init_script(desktop.SHELL+"\n"+MOCK)
            if not (s9.baseline.DIST/"cat_sleeping.json").exists():
                page.route("**/cat_sleeping.json",lambda route:route.fulfill(json={"v":"5.7.4","fr":30,"ip":0,"op":1,"w":1,"h":1,"layers":[]}))
            test(page,url)
            print("PASS",test.__name__,flush=True)
            page.close()
        browser.close()
    server.shutdown()
if __name__=="__main__":
    main()
