"""Production-CSP checks: Step 10 preferences, conversion drag, wheel transitions.

First run npm run build, then use Python Playwright with Chromium. The test
supplies a mock of the Tauri transport; no real directories or files are opened.
"""
import argparse
import importlib.util
from pathlib import Path
from threading import Thread

from playwright.sync_api import expect, sync_playwright

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("step9", HERE / "step9-browser.py")
step9 = importlib.util.module_from_spec(spec)
spec.loader.exec_module(step9)
BRIDGE = step9.BRIDGE.replace(
    "case 'shell_drag': return;",
    """case 'shell_drag': return;
       case 'conversion_engines': return qa.engines;
       case 'conversion_preview': return qa.targets[String(args.sample||'').toUpperCase()]||[];
       case 'conversion_history': return qa.history;
       case 'conversion_history_action':
         if(args.action==='clear') {qa.history=[]; qa.emit('conversion:history',[]);}
         return qa.history;
       case 'conversion_pick': return args.kind==='output'?'C:/QA/Output':null;
       case 'conversion_open_folder': return;
       case 'conversion_drop':
         if(!qa.dropped || qa.dropped!==args.token) throw Error('no matching native drop');
         qa.dropped=null;return;
       case 'conversion_cancel': return;
       case 'conversion_open_result': return;""",
).replace(
    "const qa = window.qa = {state,",
    """const qa = window.qa = {state,
      engines:{images:['PNG','JPG','BMP','TIFF','GIF','ICO','WEBP'],ffmpeg:null,ffprobe:null,soffice:null,output_dir:'C:/QA/Conversions'},
      history:[{source_name:'sample.png',output_path:'C:/QA/sample.jpg',format:'JPG',source_bytes:2097152,output_bytes:655360,created_at:1730000000}],
      dropped:null,""",
).replace(
    "if(q.has('shell')) Object.assign(state,{bar_enabled:true,dock_enabled:true});",
    """if(q.has('shell')) Object.assign(state,{bar_enabled:true,dock_enabled:true});
       if(q.has('edge')) Object.assign(state,{wheel_edge_behavior:'glide',wheel_anim_speed:'normal'});
       if(q.has('battery')) Object.assign(state,{motion_profile:'battery'});""",
)

TARGETS = {
    "PNG": [("jpg", "JPG"), ("bmp", "BMP"), ("tiff", "TIFF"), ("compress", "Compress"), ("merge_pdf", "Merge into PDF")],
    "PDF": [("docx", "DOCX"), ("pptx", "PPTX"), ("txt", "TXT"), ("compress", "Compress"), ("split_images", "Split into Images")],
    "MP4": [("mkv", "MKV"), ("webm", "WEBM"), ("mp3", "MP3"), ("compress", "Compress")],
}
def targets(kind):
    return [{"id": key, "label": label, "hint": "Fixture",
             "enabled":True, "placeholder":key in ("compress","merge_pdf","split_images")}
            for key,label in TARGETS[kind]]

import json
BRIDGE=BRIDGE.replace("dropped:null,", "dropped:null, targets:"+json.dumps({k:targets(k) for k in TARGETS})+",")

def emit_drag(page, phase, *, token="qa-session", x=120, y=25, kind="PNG"):
    payload = dict(phase=phase, token=token, x=x, y=y, count=1, targets=targets(kind) if phase=="enter" else None)
    page.evaluate("""p=>{if(p.phase==='drop')qa.dropped=p.token;qa.emit('conversion:drag',p)}""", payload)

def wait_for_selector_css(page, selector, prop, expr, timeout=5000):
    step9.baseline.wait_js(page, f"""(() => {{
      const el=document.querySelector({selector!r}); return el && ({expr})(getComputedStyle(el)[{prop!r}]);
    }})()""", timeout=timeout)

def check_document_fit(page):
    step9.assert_layout(page)
    assert page.evaluate("document.documentElement.scrollHeight<=innerHeight+1"), "vertical document overflow"

def save_shot(page, shots, name):
    check_document_fit(page)
    if shots:
        page.screenshot(path=str(shots/f"{name}.png"), animations="disabled")

def slot_center(locator):
    box=locator.bounding_box()
    assert box
    return box["x"]+box["width"]/2, box["y"]+box["height"]/2

def wheel_transition(page, url, shots=None):
    step9.ready(page,url,"dock.html?shell&click&edge&omnitrix")
    orb=page.locator("#orb")
    layer=".s10-wheel-layer"
    page.evaluate("""selector=>{
      qa.frames=[];const start=performance.now();
      function next(t){
        const layer=document.querySelector(selector), wheel=document.querySelector('#dock-wheel');
        if(layer&&wheel){const s=getComputedStyle(layer);qa.frames.push({
          opacity:Number(s.opacity),transform:s.transform, phase:wheel.dataset.phase,t:t-start,
          shrink:qa.requests.filter(([name,a])=>name==='shell_menu_state'&&!a.open).length
        });}
        if(t-start<6000)requestAnimationFrame(next);
      }requestAnimationFrame(next);
    }""",layer)
    orb.click()
    expect(page.locator("#dock-wheel")).to_have_attribute("data-phase","open")
    step9.baseline.wait_js(page,"qa.frames.filter(f=>f.phase==='opening'&&f.opacity>.15&&f.opacity<.85&&f.transform!=='none').length>=2")
    intro=page.evaluate("qa.frames.filter(f=>f.phase==='opening'&&f.opacity>.15&&f.opacity<.85)")
    assert len({f["transform"] for f in intro})>=2, intro
    page.keyboard.press("Escape")
    expect(page.locator("#dock-wheel")).to_have_attribute("data-phase","closed")
    step9.baseline.wait_js(page,"qa.requests.some(([n,a])=>n==='shell_menu_state'&&!a.open)")
    outro=page.evaluate("qa.frames.filter(f=>f.phase==='closing'&&f.opacity>.15&&f.opacity<.85)")
    assert len(outro)>=2 and len({f["transform"] for f in outro})>=2, outro
    assert all(f["shrink"]==0 for f in outro), "native HWND shrank before exit animation"
    # One uninterrupted final open after a close/open burst must settle.
    page.evaluate("""() => {
      const orb=document.querySelector('#orb');
      orb.click(); setTimeout(()=>document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true})),90);
      setTimeout(()=>orb.click(),155);
    }""")
    expect(page.locator("#dock-wheel")).to_have_attribute("data-phase","open")
    assert page.evaluate("qa.requests.filter(([n,a])=>n==='shell_menu_state').at(-1)?.[1].open"), "interrupted close won after reopen"
    if shots:
        save_shot(page,shots,"wheel-open-relaxed")

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--chromium")
    parser.add_argument("--screenshots",type=Path)
    opts=parser.parse_args()
    server=step9.baseline.make_server()
    thread=Thread(target=server.serve_forever,daemon=True)
    thread.start()
    url=f"http://127.0.0.1:{server.server_port}"
    try:
        with sync_playwright() as pw:
            browser=pw.chromium.launch(executable_path=opts.chromium,headless=True)
            count=0
            for width,height in step9.baseline.SIZES:
                shots=opts.screenshots/f"{width}x{height}" if opts.screenshots else None
                if shots: shots.mkdir(parents=True,exist_ok=True)
                for scenario in SCENARIOS:
                    ctx=browser.new_context(viewport={"width":width,"height":height},permissions=["clipboard-read","clipboard-write"])
                    ctx.add_init_script(BRIDGE)
                    page=ctx.new_page()
                    errors=[]
                    page.on("console",lambda m: errors.append(m.text) if m.type=="error" else None)
                    page.on("pageerror",lambda e: errors.append(str(e)))
                    page.on("response",lambda r: errors.append(f"HTTP {r.status} {r.url}") if r.status>=400 else None)
                    page.on("request",lambda r: errors.append(f"Unexpected remote request {r.url}") if not r.url.startswith(url+"/") else None)
                    try:
                        scenario(page,url,shots)
                        assert not page.evaluate("qa.csp"),page.evaluate("qa.csp")
                        assert not errors,errors
                        check_document_fit(page)
                        count+=1
                        print(f"PASS {width}x{height} {scenario.__name__}",flush=True)
                    finally: ctx.close()
            browser.close()
            print(f"{count} Step 10 scenarios passed under production CSP.")
    finally:
        server.shutdown()
        server.server_close()
        thread.join()

def conversion_settings(page, url, shots):
    step9.ready(page,url,"settings.html?shell")
    for label in ("Notch / Island","Bar Menu","Floating Dock","Radial Wheel"):
        step9.tab(page,label)
        expect(page.locator(".panel-shell")).to_have_css("opacity","1")
        save_shot(page,shots,{"Notch / Island":"notch-island","Bar Menu":"bar-menu","Floating Dock":"floating-dock","Radial Wheel":"radial-wheel"}[label])
    step9.tab(page,"Features")
    index=page.get_by_role("button",name="Conversion",exact=False).first
    expect(index).to_be_visible()
    save_shot(page,shots,"features-index")
    index.click()
    expect(page.get_by_role("heading",name="Conversion",exact=True)).to_be_visible()
    expect(page.get_by_role("navigation",name="Feature breadcrumb")).to_be_visible()
    step9.baseline.wait_js(page,"qa.calls.includes('conversion_engines') && qa.calls.includes('conversion_preview')")
    save_shot(page,shots,"conversion-detail")
    switch=page.get_by_role("switch",name="Save duplicates")
    old=switch.get_attribute("aria-checked")
    switch.click()
    expect(switch).to_have_attribute("aria-checked","false" if old=="true" else "true")
    step9.baseline.wait_js(page,f"qa.writes.some(p=>p.conversion_save_duplicates==={'false' if old=='true' else 'true'})")
    status=page.get_by_role("button",name="Engine status",exact=False).first
    if status.count() and status.get_attribute("aria-expanded")=="false": status.click()
    ffmpeg=page.get_by_role("button",name="Video / audio engine · FFmpeg",exact=False).first
    if ffmpeg.get_attribute("aria-expanded")=="false": ffmpeg.click()
    copy=page.get_by_role("button",name="Copy FFmpeg winget command",exact=True)
    copy.click()
    step9.baseline.wait_js(page,"navigator.clipboard !== undefined")
    assert page.evaluate("navigator.clipboard.readText()")=="winget install Gyan.FFmpeg"
    expect(page.get_by_text("Copied",exact=True)).to_be_visible()
    save_shot(page,shots,"conversion-engines-copied")
    simulator=page.get_by_role("region",name="Conversion drop simulator")
    simulator.scroll_into_view_if_needed()
    for kind in ("PNG","PDF","MP4"):
        sample=simulator.get_by_role("radiogroup",name="Sample file")
        sample.get_by_role("radio",name=kind,exact=True).click()
        kinds=simulator.get_by_role("radiogroup",name="Drop surface")
        for name in ("Notch / Island","Dock wheel"):
            kinds.get_by_role("radio",name=name,exact=True).click()
            field=simulator.locator(".cv-preview-stage")
            expect(field).to_have_attribute("data-sample",kind)
            expect(field.locator("[data-target],[data-slot-id]").first).to_be_visible()
            if kind=="MP4":
                expect(field.get_by_role("button",name="PDF",exact=True)).to_have_count(0)
            if kind=="PNG":
                expect(field.get_by_role("button",name="Merge into PDF",exact=True)).to_be_visible()
            if kind=="PDF":
                expect(field.get_by_role("button",name="Split into Images",exact=True)).to_be_visible()
            if name=="Dock wheel":
                expect(field.locator(".s9-wheel")).to_have_attribute("data-phase","open")
            save_shot(page,shots,f"settings-simulation-{kind.lower()}-{'bar' if name.startswith('Notch') else 'wheel'}")
    history=page.get_by_role("button",name="Recent conversions",exact=False).first
    if history.get_attribute("aria-expanded")=="false": history.click()
    expect(page.get_by_role("button",name="sample.png",exact=False)).to_be_visible()
    page.get_by_role("button",name="Clear history",exact=True).click()
    page.get_by_role("button",name="Confirm clear",exact=True).click()
    expect(page.get_by_text("No conversions yet.",exact=False)).to_be_visible()
    page.emulate_media(reduced_motion="reduce")
    expect(page.locator(".studio")).to_have_attribute("data-quiet","true")

def conversion_drag(page,url,shots):
    for shell,path in (("bar","index.html"),("dock","dock.html")):
        step9.ready(page,url,f"{path}?shell&click&omnitrix")
        host=page.locator("#"+shell+"-conversion")
        for kind in ("PNG","PDF","MP4"):
            emit_drag(page,"enter",kind=kind)
            expect(host).to_be_visible()
            for key,label in TARGETS[kind]:
                expected=host.locator(f'[data-target="{key}"]' if shell=="bar" else f'[data-slot-id="{key}"]')
                expect(expected).to_have_count(1)
            if kind=="MP4":
                assert host.get_by_text("PDF",exact=True).count()==0
            save_shot(page,shots,f"{shell}-drop-{kind.lower()}")
            if kind=="PNG":
                target=host.locator('[data-target=jpg]' if shell=="bar" else '[data-slot-id=jpg]')
                # A radial SVG group's bounding-box center is not necessarily
                # inside its painted path. Derive the point in sector zero.
                if shell=="bar":
                    # Measure the lower strip after the host finishes expanding.
                    page.locator("#island").evaluate("""async n=>{
                      await new Promise(requestAnimationFrame);
                      await Promise.allSettled(n.getAnimations().filter(a=>a.effect.getComputedTiming().iterations!==Infinity).map(a=>a.finished));
                    }""")
                    expect(host.locator('.cv-format-zone [data-target=jpg]')).to_be_visible()
                    x,y=slot_center(target)
                else:
                    ring=host.locator(".s9-wheel-art").bounding_box() or host.bounding_box()
                    x,y=ring["x"]+ring["width"]/2,ring["y"]+ring["height"]*.15
                emit_drag(page,"over",x=x,y=y)
                emit_drag(page,"drop",x=x,y=y)
                step9.baseline.wait_js(page,"qa.requests.some(([n,a])=>n==='conversion_drop'&&a.target==='jpg')")
                page.evaluate("""qa.emit('conversion:progress',{token:'qa-session',status:'saved',
                    index:1,total:1,name:'sample.jpg',message:'Saved sample.jpg',source_bytes:2097152,output_bytes:655360})""")
                page.evaluate("""qa.emit('conversion:progress',{token:'qa-session',status:'done',
                    index:1,total:1,name:'sample.jpg',message:'Saved sample.jpg'})""")
            emit_drag(page,"leave")
            expect(host).to_be_hidden(timeout=6000)

SCENARIOS=(conversion_settings,conversion_drag,wheel_transition)

if __name__=="__main__": main()
