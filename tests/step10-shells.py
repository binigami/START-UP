"""Native drag-event and animation regressions against the production shell entry points.

Build first, then run: python tests/step10-shells.py [--chromium PATH]
Optional: --screenshots DIRECTORY. Explorer/OLE, WebView2 and HWND timing need Windows smoke tests.
"""
import argparse
import importlib.util
import math
from pathlib import Path
from threading import Thread
from playwright.sync_api import expect, sync_playwright

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("step9_shells", HERE / "step9-browser.py")
s9 = importlib.util.module_from_spec(spec)
spec.loader.exec_module(s9)
MOCK = s9.BRIDGE.replace("case 'shell_drag': return;", """
case 'conversion_drop':case 'conversion_cancel':case 'conversion_open_result':return;
case 'shell_drag': return;""")
TARGETS = {
    "PNG": ["JPG","BMP","TIFF","GIF","ICO","WEBP","Compress","Merge into PDF"],
    "PDF": ["DOCX","PPTX","TXT","Compress","Split into Images"],
    "MP4": ["MKV","MOV","WEBM","AVI","M4V","MP3","WAV","M4A","Compress"],
}

def entries(source):
    future={"Compress":"compress","Merge into PDF":"merge_pdf","Split into Images":"split_images"}
    return [{"label":s,"id":future.get(s,s.lower()),"enabled":s not in future,
             "placeholder":s in future,"hint":"Coming soon" if s in future else "Local format"} for s in TARGETS[source]]

def emit(page,name,payload):
    page.evaluate("([name,p])=>qa.emit(name,p)",[name,payload])

def sample_motion(page, opening, interrupt=False):
    # Start from the first frame of actual motion, not an arbitrary wall-clock delay.
    expected = "opening" if opening else "closing"
    return page.evaluate("""async ({expected,interrupt})=>{
      const host=document.querySelector('#dock-wheel'), layer=host.querySelector('.s10-wheel-layer');
      const until=performance.now()+1800;
      const frame=()=>new Promise(ok=>requestAnimationFrame(ok));
      while(host.dataset.phase!==expected && performance.now()<until)await frame();
      let a;while(!(a=layer.getAnimations()[0])&&performance.now()<until)await frame();
      if(!a)throw Error('No '+expected+' interpolation');
      while(a.effect.getComputedTiming().progress<.37 && performance.now()<until)await frame();
      const style=getComputedStyle(layer),sample={opacity:Number(style.opacity),scale:new DOMMatrix(style.transform).a,
         phase:host.dataset.phase,shrinks:qa.requests.filter(([cmd,p])=>cmd==='shell_menu_state'&&!p.open).length};
      // Reverse on the measured animation frame. A separate CDP round trip can
      // arrive *after* a correct close on a busy build host.
      if(interrupt)document.querySelector('#orb').click();
      return sample;
    }""", {"expected":expected,"interrupt":interrupt})

def wheel_motion(page,url):
    s9.ready(page,url,"dock.html?shell&omnitrix")
    page.evaluate("qa.publish({wheel_anim_speed:'normal',wheel_open_style:'iris_expand',motion_profile:'balanced'})")
    orb=page.locator("#orb")
    # Direct semantic activation doesn't add Playwright's action-stability delay.
    orb.evaluate("n=>n.click()")
    a=sample_motion(page,True)
    assert .02<a["opacity"]<.98 and .18<a["scale"]<.99,a
    expect(page.locator("#dock-wheel")).to_have_attribute("data-phase","open")
    page.keyboard.press("Escape")
    b=sample_motion(page,False,interrupt=True)
    assert .02<b["opacity"]<.98 and .18<b["scale"]<.99 and b["shrinks"]==0,b
    # The sampled frame already interrupted exit; obsolete completion must never close it.
    expect(page.locator("#dock-wheel")).to_have_attribute("data-phase","open")
    assert page.evaluate("!qa.requests.some(([c,p])=>c==='shell_menu_state'&&!p.open)")
    page.keyboard.press("Escape")
    s9.baseline.wait_js(page,"qa.requests.some(([c,p])=>c==='shell_menu_state'&&!p.open)")
    expect(page.locator("#dock-wheel")).to_have_attribute("data-phase","closed")
    for setting in ({"reduce_motion_mode":"on"},{"reduce_motion_mode":"off","motion_profile":"battery"},
                    {"motion_profile":"balanced","wheel_anim_speed":"instant"}):
        page.evaluate("p=>qa.publish(p)",setting);orb.evaluate("n=>n.click()")
        expect(page.locator("#dock-wheel")).to_have_attribute("data-phase","open")
        assert page.locator(".s10-wheel-layer").evaluate("n=>n.getAnimations().length===0")
        page.keyboard.press("Escape")
        expect(page.locator("#dock-wheel")).to_have_attribute("data-phase","closed")
    return a,b

def drag(page,url,kind,source,shots):
    runtime="dock.html?shell&omnitrix" if kind=="wheel" else "index.html?shell"
    s9.ready(page,url,runtime)
    host=page.locator("#dock-conversion" if kind=="wheel" else "#bar-conversion")
    rows=entries(source);token=f"drop-{source}-{kind}"
    event={"phase":"enter","token":token,"x":1,"y":1,"count":2,"targets":rows}
    emit(page,"conversion:drag",event)
    expect(host).to_be_visible()
    if kind=="wheel":
        expect(host.locator(".s9-wheel")).to_have_attribute("data-phase","open")
        expect(host.locator(".s9-wedge")).to_have_count(min(8,len(rows)))
        if source=="MP4":
            assert host.locator('[data-slot-id="__more"]').count()
            # Hover the actual More wedge in native coordinates, not CSS :hover.
            more_index=7
            def coords(index):
                box=host.locator(".s9-wheel-art").bounding_box()
                n=host.locator(".s9-wedge").count()
                a=index*2*math.pi/n;r=box["width"]*.36
                return box["x"]+box["width"]/2+r*math.sin(a), box["y"]+box["height"]/2-r*math.cos(a)
            x,y=coords(more_index)
            emit(page,"conversion:drag",dict(event,phase="over",x=x,y=y))
            expect(host.locator('[data-slot-id="m4a"]')).to_have_count(1)
        box=host.locator(".s9-wheel-art").bounding_box()
        x,y=box["x"]+box["width"]/2,box["y"]+box["height"]*.15
        item=host.locator(".s9-wedge").first
        target=item.get_attribute("data-slot-id")
    else:
        # Let the original width/height spring settle; native Over supplies CSS px.
        page.wait_for_timeout(900)
        item=host.locator(".cv-format-zone .cv-target").first
        expect(item).to_have_attribute("data-target",rows[0]["id"])
        expect(host.locator(".cv-primary-zone [data-target=compress]")).to_have_count(1)
        box=item.bounding_box();x,y=box["x"]+box["width"]/2,box["y"]+box["height"]/2
        target=item.get_attribute("data-target")
    emit(page,"conversion:drag",dict(event,phase="over",x=x,y=y))
    expect(item).to_have_attribute("data-hot","true")
    if shots:page.screenshot(path=str(shots/f"{kind}-{source}.png"))
    emit(page,"conversion:drag",dict(event,phase="drop",x=x,y=y))
    s9.baseline.wait_js(page,"qa.requests.some(([c,a])=>c==='conversion_drop'&&a.token==='"+token+"'&&a.target==='"+target+"')")
    emit(page,"conversion:progress",{"token":token,"status":"skipped","index":1,"total":1,"message":"Already converted: sample."+target})
    emit(page,"conversion:progress",{"token":token,"status":"done","message":"Finished"})
    expect(host.get_by_role("status").last).to_contain_text("Already converted")
    host.get_by_role("button",name="Open folder").click()
    assert page.evaluate("qa.requests.some(([c,a])=>c==='conversion_open_result'&&a.token==='"+token+"')")
    page.keyboard.press("Escape")
    expect(host).to_be_hidden()

def negative(page,url,kind):
    runtime="dock.html?shell" if kind=="wheel" else "index.html?shell"
    s9.ready(page,url,runtime)
    host=page.locator("#dock-conversion" if kind=="wheel" else "#bar-conversion")
    page.evaluate("qa.publish({reduce_motion_mode:'on'})")
    token="invalid-"+kind
    ev={"token":token,"x":120,"y":96}
    emit(page,"conversion:drag",dict(ev,phase="error",message="Mixed file types — drop one type at a time"))
    expect(host.locator(".cv-feedback")).to_contain_text("Mixed file types")
    page.keyboard.press("Escape");expect(host).to_be_hidden()
    # A Drop that was not preceded by Enter must never submit a target.
    emit(page,"conversion:drag",dict(ev,phase="drop",targets=entries("PDF")))
    expect(host.locator(".cv-feedback")).to_contain_text("Drop again")
    page.keyboard.press("Escape");expect(host).to_be_hidden()
    rows=entries("PDF");emit(page,"conversion:drag",dict(ev,phase="enter",targets=rows))
    expect(host).to_be_visible()
    if kind=="wheel":
        # The host can be visible one or more frames before the reduced-motion
        # wheel finishes preparation; sample the painted target, not its seed.
        expect(host.locator(".s9-wheel")).to_have_attribute("data-phase","open")
        box=host.locator(".s9-wheel-art").bounding_box()
        i=next(i for i,t in enumerate(rows) if t["id"]=="split_images");a=i*2*math.pi/len(rows)
        x=box["x"]+box["width"]*(.5+.36*math.sin(a));y=box["y"]+box["height"]*(.5-.36*math.cos(a))
    else:
        box=host.locator('[data-target="split_images"]').bounding_box();x=box["x"]+box["width"]/2;y=box["y"]+box["height"]/2
    emit(page,"conversion:drag",dict(ev,phase="drop",x=x,y=y))
    expect(host.locator(".cv-feedback")).to_contain_text("Coming soon — placeholder")
    assert not page.evaluate("qa.calls.includes('conversion_drop')")
    page.keyboard.press("Escape");expect(host).to_be_hidden()
    # Disabling one shell must also make it ignore a stale native Enter.
    page.evaluate("k=>qa.publish({[k]:false})","conversion_allow_on_dock" if kind=="wheel" else "conversion_allow_on_bar")
    emit(page,"conversion:drag",dict(ev,phase="enter",targets=rows));expect(host).to_be_hidden()


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--chromium");parser.add_argument("--screenshots",type=Path)
    parser.add_argument("--dist",type=Path,help="Alternative production bundle")
    opts=parser.parse_args()
    if opts.dist:s9.baseline.DIST=opts.dist.resolve()
    server=s9.baseline.make_server();thread=Thread(target=server.serve_forever,daemon=True);thread.start()
    try:
        url=f"http://127.0.0.1:{server.server_port}"
        with sync_playwright() as pw:
            browser=pw.chromium.launch(executable_path=opts.chromium)
            for w,h in s9.baseline.SIZES:
                ctx=browser.new_context(viewport={"width":w,"height":h},reduced_motion="no-preference")
                ctx.add_init_script(MOCK)
                errors=[]
                def new():
                    p=ctx.new_page()
                    p.on("console",lambda m:errors.append(m.text) if m.type=="error" else None)
                    p.on("pageerror",lambda e:errors.append(str(e)))
                    p.on("response",lambda r:errors.append(str(r.status)+" "+r.url) if r.status>=400 else None)
                    return p
                def end(p):
                    assert not p.evaluate("qa.csp"),p.evaluate("qa.csp")
                    assert p.evaluate("document.documentElement.scrollWidth<=innerWidth+1 && document.documentElement.scrollHeight<=innerHeight+1")
                    p.close()
                p=new();a,b=wheel_motion(p,url);end(p);print(f"PASS {w}x{h}: mid-open alpha {a['opacity']:.2f}, mid-close {b['opacity']:.2f}; interrupted close and instant modes",flush=True)
                shots=opts.screenshots/f"{w}x{h}" if opts.screenshots else None
                if shots:shots.mkdir(parents=True,exist_ok=True)
                for kind in ("bar","wheel"):
                    for source in TARGETS:
                        p=new();drag(p,url,kind,source,shots);end(p)
                        print(f"PASS {w}x{h}: {kind} {source} native event targeting and duplicate feedback",flush=True)
                    p=new();negative(p,url,kind);end(p)
                    print(f"PASS {w}x{h}: {kind} mixed/no-Enter/placeholder/disabled shell never submits",flush=True)
                assert not errors,errors;ctx.close()
            browser.close()
    finally:server.shutdown();server.server_close();thread.join()

if __name__=="__main__":main()
