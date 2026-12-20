"""Check desktop styling, measured HUD and stopped telemetry clocks in Chromium.
Headless tests use a fake native bridge; real Windows counters require smoke tests."""
import argparse
import importlib.util
from pathlib import Path
from threading import Thread
from playwright.sync_api import expect, sync_playwright

here = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("existing_shells", here / "step9-browser.py")
step9 = importlib.util.module_from_spec(spec)
spec.loader.exec_module(step9)
BRIDGE = step9.BRIDGE.replace(
    "case 'shell_drag': return;",
    """case 'performance_tier': return {tier: window._tier || 'modern'};
       case 'performance_snapshot': return {tier:'modern',cpu_pct:12,ram_pct:53,ram_used:8589934592,ram_total:17179869184,net_down_bps:1230000,net_up_bps:43000,gpu_pct:null};
       case 'performance_pause': case 'shell_drag': return;"""
)

def run(page, url, kind, screenshots):
    is_bar = kind == "bar"
    step9.ready(page, url, ("index.html" if is_bar else "dock.html")+"?shell&click")
    q = page.locator("#bar-opener" if is_bar else "#orb")
    hud = page.locator(".desktop-stats")
    page.evaluate("""() => qa.publish({wheel_trigger:'click',bar_open_trigger:'click',
      performance_tier:'modern',telemetry_enabled:true,telemetry_cpu:true,telemetry_ram:true,
      telemetry_net:true,telemetry_gpu:true,bar_shell_preset:'clr',dock_shell_preset:'prm',
      dock_match_bar_theme:false,surface_crossfade_ms:500})""")
    expect(page.locator("html")).to_have_attribute("data-quick-style","clr" if is_bar else "prm")
    expect(hud).to_be_hidden()
    assert page.evaluate("qa.calls.filter(x=>x==='performance_snapshot').length") == 0
    page.evaluate("qa.publish({bar_shell_preset:'spl',dock_shell_preset:'shf',glass_theme:'sakura',dock_glass_theme:'candy'})")
    expect(page.locator("html")).to_have_attribute("data-quick-style","spl" if is_bar else "shf")
    expect(page.locator(".bar-material" if is_bar else ".orb-skin")).to_have_attribute("data-surface","sakura" if is_bar else "candy")
    fade = page.evaluate("""() => {
      const p=document.querySelector('.shell-old-paint');
      return p?.getAnimations()[0]?.effect?.getTiming()?.duration;
    }""")
    assert fade == 500, fade
    q.evaluate("b=>b.click()")
    if is_bar:
        expect(hud).to_be_visible()
        expect(hud).to_contain_text("CPU 12%")
        expect(hud).to_contain_text("GPU —")
        expect(hud).to_contain_text("↓1.2M ↑43K")
        if screenshots:
            page.wait_for_timeout(300)
            page.screenshot(path=str(screenshots / (kind + "-hud.png")))
        page.keyboard.press("Escape")
        expect(hud).to_be_hidden()
        page.wait_for_timeout(80)
        count = page.evaluate("qa.calls.filter(x=>x==='performance_snapshot').length")
        page.wait_for_timeout(1150)
        assert page.evaluate("qa.calls.filter(x=>x==='performance_snapshot').length") == count
        assert page.evaluate("qa.calls.includes('performance_pause')")
    else:
        expect(page.locator("#dock-wheel")).to_have_attribute("data-phase","open")
        expect(hud).to_have_count(0)
        assert page.evaluate("qa.calls.filter(x=>x==='performance_snapshot').length") == 0
        if screenshots:
            page.screenshot(path=str(screenshots / (kind + "-hud.png")))
        page.keyboard.press("Escape")
        expect(page.locator("#dock-wheel")).to_have_attribute("data-phase","closed")
    page.evaluate("qa.publish({performance_tier:'legacy',bar_shell_preset:'prm',dock_shell_preset:'clr'})")
    expect(page.locator("html")).to_have_attribute("data-tier","legacy")
    expect(page.locator("html")).to_have_attribute("data-quiet","true")
    assert page.evaluate("getComputedStyle(document.documentElement).getPropertyValue('--surface-fade').trim()") == "0ms"
    assert page.evaluate("qa.csp.length===0 && document.documentElement.scrollWidth<=innerWidth+1")

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--chromium")
    p.add_argument("--screenshots", type=Path)
    args = p.parse_args()
    server = step9.baseline.make_server()
    thread = Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        with sync_playwright() as w:
            browser = w.chromium.launch(executable_path=args.chromium)
            for width,height in ((960,650),(820,540)):
                shots = args.screenshots / f"{width}x{height}" if args.screenshots else None
                if shots:
                    shots.mkdir(parents=True,exist_ok=True)
                ctx = browser.new_context(viewport={"width":width,"height":height},reduced_motion="no-preference")
                ctx.add_init_script(BRIDGE)
                for kind in ("bar","dock"):
                    page=ctx.new_page()
                    errors=[]
                    page.on("console", lambda m: errors.append(m.text) if m.type=="error" else None)
                    page.on("pageerror", lambda e: errors.append(str(e)))
                    run(page, f"http://127.0.0.1:{server.server_port}", kind, shots)
                    assert not errors, errors
                    page.close()
                    print(f"PASS {width}x{height}: {kind} presets, 500ms crossfade, mode switch, live stats and no HUD polling when collapsed",flush=True)
                ctx.close()
            browser.close()
    finally:
        server.shutdown()
        server.server_close()
        thread.join()

if __name__ == "__main__":
    main()
