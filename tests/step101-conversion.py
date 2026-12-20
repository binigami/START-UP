"""Production conversion shell tests. Chromium substitutes only the Tauri IPC bridge."""
import argparse
import importlib.util
from pathlib import Path
from threading import Thread
from playwright.sync_api import expect, sync_playwright

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("step10shell", HERE / "step10-shells.py")
s10 = importlib.util.module_from_spec(spec)
spec.loader.exec_module(s10)
s9 = s10.s9
MOCK=s10.MOCK.replace("case 'shell_drag': return;", """case 'wheel_prepare':return null;
case 'performance_tier':return {tier:'standard'}; case 'telemetry_end':return;
case 'shell_drag': return;""")

def stage(page,url,kind):
    s9.ready(page,url,("dock.html" if kind=="wheel" else "index.html")+"?shell")
    page.evaluate("qa.publish({reduce_motion_mode:'on',wheel_anim_speed:'instant'})")
    return page.locator("#dock-conversion" if kind=="wheel" else "#bar-conversion")

def use(page,host,kind,token,missing):
    row=dict(id="webm",label="WEBM",hint="Set up the local Media Engine" if missing else "Local media conversion",
             enabled=not missing,placeholder=False,status="needs_media_engine" if missing else "ready")
    ev=dict(token=token,x=10,y=10,count=1,targets=[row,dict(id="compress",label="Compress",
        enabled=False,placeholder=True,status="coming_soon",hint="Coming soon")])
    s10.emit(page,"conversion:drag",dict(ev,phase="enter"));expect(host).to_be_visible()
    if kind=="wheel":
        expect(host.locator(".s9-wheel")).to_have_attribute("data-phase","open")
        art=host.locator(".s9-wheel-art").bounding_box();x=art["x"]+art["width"]/2;y=art["y"]+art["height"]*.16
    else:
        box=host.locator('.cv-target[data-target="webm"]').bounding_box();x=box["x"]+box["width"]/2;y=box["y"]+box["height"]/2
        pill=host.locator('.cv-format-zone [data-target="webm"]')
        expect(pill).to_have_text("WEBM")
        assert pill.get_attribute("title").startswith("Needs Media Engine" if missing else "Ready")
        expect(host.locator('.cv-primary-zone [data-target="compress"]')).to_have_count(1)
    s10.emit(page,"conversion:drag",dict(ev,phase="over",x=x,y=y))
    s10.emit(page,"conversion:drag",dict(ev,phase="drop",x=x,y=y))
    page.wait_for_function("([t])=>qa.requests.some(([c,p])=>c==='conversion_drop'&&p.target==='webm'&&p.token===t)",arg=[token])
    req=page.evaluate("qa.requests.filter(([c])=>c==='conversion_drop').at(-1)[1]")
    assert set(req)=={"token","target"},req

def main():
    a=argparse.ArgumentParser(description=__doc__)
    a.add_argument("--chromium");a.add_argument("--dist",type=Path)
    args=a.parse_args()
    if args.dist:s9.baseline.DIST=args.dist.resolve()
    srv=s9.baseline.make_server();th=Thread(target=srv.serve_forever,daemon=True);th.start()
    try:
        with sync_playwright() as pw:
            br=pw.chromium.launch(executable_path=args.chromium);url=f"http://127.0.0.1:{srv.server_port}"
            for w,h in s9.baseline.SIZES:
                ctx=br.new_context(viewport={"width":w,"height":h});ctx.add_init_script(MOCK);errors=[]
                def page():
                    p=ctx.new_page();p.on("pageerror",lambda e:errors.append(str(e)));p.on("console",lambda m:errors.append(m.text) if m.type=="error" else None)
                    return p
                for kind in ("bar","wheel"):
                    p=page();host=stage(p,url,kind);t="missing-"+kind;use(p,host,kind,t,True)
                    s10.emit(p,"conversion:progress",dict(token=t,status="queued",message="File waiting in Settings"))
                    expect(host.get_by_role("status").last).to_contain_text("File waiting")
                    assert not p.evaluate("qa.calls.some(c=>c==='engine_action')"),"Drops must never start an install"
                    assert not p.evaluate("qa.csp");p.close()
                    print(f"PASS {w}x{h} {kind}: missing engine drop queues exact native ticket, never starts download",flush=True)
                # An independent bar receives a drop while the Dock launcher is still open.
                dock=page();stage(dock,url,"wheel");dock.locator("#orb").evaluate("n=>n.click()")
                expect(dock.locator("#dock-wheel")).to_have_attribute("data-phase","open")
                bar=page();hb=stage(bar,url,"bar");use(bar,hb,"bar","paired",False)
                for label,percent in [("Preparing",None),("Converting",37),("Verifying",None)]:
                    s10.emit(bar,"conversion:progress",dict(token="paired",status="working",name="video.webm",index=1,total=1,message=label,percent=percent))
                    expect(hb.locator(".cv-feedback")).to_contain_text(label+(f" {percent}%" if percent is not None else ""))
                expect(dock.locator("#dock-wheel")).to_have_attribute("data-phase","open")
                s10.emit(bar,"conversion:progress",dict(token="paired",status="saved",message="Converted: result.webm",name="result.webm"))
                s10.emit(bar,"conversion:progress",dict(token="paired",status="done",message="1 converted"))
                expect(hb.locator(".cv-feedback")).to_contain_text("result.webm")
                assert hb.locator(".cv-feedback").inner_text().count("result.webm")==1
                assert not bar.evaluate("qa.csp") and not dock.evaluate("qa.csp")
                assert not errors,errors;ctx.close()
                print(f"PASS {w}x{h} dual shell: independent Dock launcher, bar conversion and measured progress, single filename",flush=True)
            br.close()
    finally:
        srv.shutdown();srv.server_close();th.join()

if __name__=="__main__":main()
