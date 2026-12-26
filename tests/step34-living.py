"""Staged, headless suite. Uses real renderer assets and an isolated IPC fixture."""
import importlib.util
import json
from fnmatch import fnmatchcase
import os
from pathlib import Path
from playwright.sync_api import expect, sync_playwright

here = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("taskbar", here / "step23-taskbar.py")
tb = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tb)
mock = """
window.events = {}; window.calls = [];
window.__TAURI__ = {
 webviewWindow:{getCurrentWebviewWindow:()=>({label:window.testLabel})},
 event:{listen:(k,f)=>{events[k]=f}},
 core:{invoke:async (key,args={})=>{
 calls.push([key,args]);
 if(key==='living_action')return ({
 options:{user:'Ada',living:{seconds:false},pins:[{name:'Notes',target:'notes'}],color:'#857aff',...window.overrides},
 status:{cpu:41,ram:84,gb:27648,battery:78,remaining:18720},
 windows:[{id:'2',name:'One',target:'one'},{id:'3',name:'Two',target:'two'}],
 apps:[{name:'Notes',target:'notes'},{name:'Paint',target:'paint'}],
 networks:[{name:'Lighthouse',known:true,signal:92,secure:true,active:true,id:'w'}],
 radios:{bluetooth:true,wifi:true,devices:[{name:'Headphones',active:true}]},
 plans:[{name:'Balanced',active:true,id:'b'}], brightness:65
 })[args.action];
 if(key==='media_action'){
 events['media:volume']?.({payload:{level:62}});
 events['media:outputs']?.({payload:[{name:'Speakers',active:true,id:'main'}]});
 events['media:state']?.({payload:{sessions:[{title:'Northern Lights',artist:'The Quiet Hours',duration_ms:214000,position_ms:83000,playing:true,can_seek:true}]}});
 }
 if(key==='clipboard_action')return [{kind:'link',name:'https://rust-lang.org',pinned:true,id:'1'},{kind:'text',name:'#7799ff',id:'2'}];
 if(key==='inline_calc')return args.query==='2+3'?'5':null;
 if(key==='focus_action')return {phase:'running',remaining_secs:1490};
 if(key==='phone_bridge_action')return {notifications:[{title:'Hello',text:'Meet me at 11',id:'1'}],pc_notifications:[]};
 if(key==='shelf_action')return [{name:'Design.png',id:'1'}];
 if(key==='audio_mixer_list')return [];
 }}
};
"""
def verify_bundle():
    root = here.parent
    scope = json.loads((root / "src-tauri/capabilities/default.json").read_text())
    assert set(scope["permissions"]) == {"core:event:allow-listen", "core:event:allow-unlisten"}
    labels = ["living-menu"] + [
        f"living-{part}-{monitor}"
        for part in ("metrics", "music", "apps", "status", "island", "docked")
        for monitor in (0, 12)
    ]
    for label in labels:
        assert any(fnmatchcase(label, pattern) for pattern in scope["windows"]), label
    for name in ["living.html", "shells/living.js", "shells/living.css"]:
        assert (tb.s9.baseline.DIST / name).stat().st_size > 0, name
    print("PASS Living Glass capabilities and production assets")


def run(browser):
    context = browser.new_context(viewport={"width": 1120, "height": 760})
    context.add_init_script(tb.desktop.SHELL + tb.MOCK_TASKBAR)
    page = context.new_page()
    tb.s9.ready(page, tb.url, "settings.html")
    tb.s9.tab(page, "Taskbar & Start")
    studio = page.get_by_test_id("living-studio")
    master = studio.get_by_role("switch", name="Adaptive taskbar")
    modes = studio.get_by_role("radiogroup", name="Taskbar visibility mode")
    preview = modes.get_by_role("radio", name="Safe Preview")
    replace = modes.get_by_role("radio", name="Replace Native Taskbar")
    expect(modes).to_have_count(0)
    master.click()
    for mode in ["island", "docked", "split_widgets"]:
        button = studio.get_by_test_id(mode)
        button.click()
        expect(button).to_have_attribute("aria-pressed", "true")
        page.wait_for_function("mode=>window.saved?.living?.layout===mode",arg=mode)
    expect(preview).to_have_attribute("aria-checked", "true")
    expect(replace).to_have_attribute("aria-checked", "false")
    if os.environ.get("LIVING_SHOTS"):
        studio.screenshot(path=str(Path(os.environ["LIVING_SHOTS"]) / "visibility.png"))
    replace.click()
    expect(master).to_have_attribute("aria-checked", "true")
    expect(replace).to_have_attribute("aria-checked", "true")
    replace.press("ArrowLeft")
    expect(master).to_have_attribute("aria-checked", "true")
    expect(preview).to_have_attribute("aria-checked", "true")
    replace.click()
    master.click()
    expect(modes).to_have_count(0)
    master.click()
    expect(preview).to_have_attribute("aria-checked", "true")
    context.close()
    print("PASS Settings modes and preview")

    def surface(name, w, h):
        p = browser.new_page(viewport={"width": w, "height": h})
        p.set_default_timeout(4000)
        label = "living-menu" if name == "menu" else f"living-{name}-0"
        p.add_init_script(f"window.testLabel='{label}';" + mock)
        p.goto(tb.url + "/living.html")
        return p

    for name, width in [("metrics",226),("music",226),("apps",425),("status",285),("island",1100),("docked",1280)]:
        p = surface(name,width,52)
        p.wait_for_selector(".bar")
        p.wait_for_timeout(200)
        assert p.evaluate("document.querySelector('main').scrollWidth<=innerWidth"), name
        assert p.locator("output").is_hidden()
        if name=="island":
            p.evaluate("""async()=>{window.overrides={finish:'clear',opacity:.23,icons:'monochrome',color:'#314159',
              living:{density:'compact',rim:false,media:false,cpu:false,tray:false,start:false,date:false}};
              await events['living:options']({})}""")
            expect(p.locator("body.mono.plain")).to_have_attribute("data-density","compact")
            expect(p.locator("body")).to_have_attribute("data-finish","clear")
            expect(p.locator("#music,#metrics svg,#count,#dateLabel,[data-do=start],[data-do=tray]")).to_have_count(0)
            expect(p.locator(".ring")).to_have_count(1)
            assert p.evaluate("getComputedStyle(document.body).getPropertyValue('--opacity')")== "0.23"
            p.evaluate("""async()=>{overrides.living={telemetry:false,media:true};await events['living:options']({})}""")
            expect(p.locator("#metrics")).to_have_count(0)
            expect(p.locator("#music")).to_have_count(1)
        if name == "metrics":
            assert p.locator(".ring").evaluate("e=>e.style.getPropertyValue('--p')") == "84%"
        if os.environ.get("LIVING_SHOTS"):
            p.screenshot(path=str(Path(os.environ["LIVING_SHOTS"])/(name+".png")))
        p.close()
        print("PASS",name)
    p = surface("menu",594,596)
    p.wait_for_function("Boolean(events['media:outputs'])")
    def show(route,w,h):
        p.set_viewport_size({"width":w,"height":h})
        p.evaluate("route=>events['living:open']({payload:route})",route)
        p.wait_for_selector(".menu."+route)
        p.wait_for_timeout(120)
        assert p.locator("output").is_hidden()
        assert p.evaluate("document.querySelector('main').scrollWidth<=innerWidth")
        if os.environ.get("LIVING_SHOTS"):
            p.screenshot(path=str(Path(os.environ["LIVING_SHOTS"])/(route+".png")))
    show("start",594,596)
    expect(p.locator("#search")).to_be_focused()
    p.locator("#search").fill("pai")
    expect(p.locator("mark")).to_have_text("Pai")
    p.locator("#search").fill("2+3")
    expect(p.locator("#answer")).to_contain_text("5")
    p.keyboard.press("Enter")
    p.wait_for_function("calls.some(([k,a])=>k==='inline_calc'&&a.copy)")
    p.locator('[data-do="power"]').click()
    p.locator('[data-value="restart"]').click()
    expect(p.locator('[data-do="execute"]')).to_be_visible()
    assert not p.evaluate("calls.some(([k,a])=>a.value==='restart')")
    print("PASS Start, calculator and power confirmation")
    show("date",438,710)
    expect(p.locator(".today")).to_have_count(1)
    p.locator('[data-do="right"]').click()
    expect(p.locator(".today")).to_have_count(0)
    p.locator('[data-do="today"]').click()
    expect(p.locator(".today")).to_have_count(1)
    expect(p.locator("#timer")).to_contain_text("24:50")
    expect(p.locator("#player")).to_contain_text("Northern Lights")
    expect(p.locator("#drawer")).to_contain_text("Meet me")
    p.locator('[data-value="Stash"]').click()
    expect(p.locator("#drawer")).to_contain_text("Design.png")
    print("PASS Calendar and hub")
    show("quick",390,518)
    assert p.evaluate("Array.from(document.querySelectorAll('.slider')).filter(e=>getComputedStyle(e,'::before').backgroundImage.includes('gradient') && e.style.getPropertyValue('--fill').endsWith('%')).length") == 2
    for key,name in [("wifi","Lighthouse"),("bluetooth","Headphones"),("sound","Speakers"),("plan","Balanced")]:
        p.locator(f'[data-do="more"][data-value="{key}"]').click()
        expect(p.locator(".device").first).to_contain_text(name)
        p.locator('[data-do="back"]').click()
    print("PASS Quick settings and four details")
    show("clipboard",806,514)
    expect(p.locator("#preview")).to_contain_text("rust-lang")
    p.keyboard.press("ArrowDown")
    expect(p.locator(".swatch")).to_have_css("background-color","rgb(119, 153, 255)")
    p.keyboard.press("Control+Enter")
    p.wait_for_function("calls.some(([k,a])=>k==='clipboard_action'&&a.action==='copy'&&a.id==='2')")
    print("PASS Clipboard search, selection and copy")
    show("switch",840,206)
    expect(p.locator(".windows section")).to_have_count(2)
    p.keyboard.press("Escape")
    p.wait_for_function("calls.at(-1)[1].action==='hide'")
    p.evaluate("""async()=>{window.overrides={living:{thumbnails:false,timer:false},finish:'opaque'};
        await events['living:options']({});events['living:open']({payload:'quick'})}""")
    expect(p.locator(".menu.quick")).to_have_count(1)
    expect(p.locator(".windows")).to_have_count(0)
    show("hub",438,650)
    expect(p.locator("#timer")).to_be_hidden()
    p.evaluate("""()=>{calls.length=0;events['living:open']({payload:'next'});events['living:open']({payload:'commit'})}""")
    p.wait_for_function("calls.some(([k,a])=>a.action==='activate'&&a.value==='3')")
    assert p.evaluate("calls.every(([k,a])=>a.action!=='thumbnails'||!a.value.length)")
    print("PASS Switcher, rapid commit, menu exclusivity and escape")
    p.close()

    # Right-click on tray chevron opens tray-menu with Open Settings, Restore Native Taskbar, Quit Start Up
    sp = surface("status", 285, 52)
    sp.wait_for_selector('[data-do="tray"]')
    sp.locator('[data-do="tray"]').click(button="right")
    sp.wait_for_function("calls.some(([k,a])=>k==='living_action'&&a.action==='open'&&a.value==='tray-menu')")
    sp.close()

    tm = surface("menu", 236, 156)
    tm.wait_for_function("Boolean(events['living:open'])")
    tm.evaluate("events['living:open']({payload:'tray-menu'})")
    tm.wait_for_selector(".menu.tray-menu")
    expect(tm.get_by_role("button", name="Open Settings")).to_be_visible()
    expect(tm.get_by_role("button", name="Restore Native Taskbar")).to_be_visible()
    expect(tm.get_by_role("button", name="Quit Start Up")).to_be_visible()
    tm.get_by_role("button", name="Restore Native Taskbar").click()
    tm.wait_for_function("calls.some(([k,a])=>a.action==='restore-taskbar')")
    tm.close()
    print("PASS Tray right-click quick menu")

    # Pinned .lnk + running .exe sharing resolvedTarget/stem merge into one icon (no duplicates)
    ap = browser.new_page(viewport={"width": 425, "height": 52})
    ap.set_default_timeout(4000)
    ap.add_init_script(
        """window.testLabel='living-apps-0';
window.overrides={pins:[{name:'Edge',target:'C:\\\\ProgramData\\\\Microsoft\\\\Windows\\\\Start Menu\\\\Programs\\\\Microsoft Edge.lnk',resolvedTarget:'c:\\\\program files (x86)\\\\microsoft\\\\edge\\\\application\\\\msedge.exe',stem:'msedge'}]};"""
        + mock
        + """
const _prevInv = window.__TAURI__.core.invoke;
window.__TAURI__.core.invoke = async (k, a={}) => {
  if (k==='living_action' && a.action==='windows') return [{id:'99-1',name:'Edge Tab',app:'msedge',target:'C:\\\\Program Files (x86)\\\\Microsoft\\\\Edge\\\\Application\\\\msedge.exe',matchKey:'c:\\\\program files (x86)\\\\microsoft\\\\edge\\\\application\\\\msedge.exe',stem:'msedge',active:true}];
  if (k==='living_action' && a.action==='apps') return [{name:'Edge',target:'C:\\\\ProgramData\\\\Microsoft\\\\Windows\\\\Start Menu\\\\Programs\\\\Microsoft Edge.lnk',resolvedTarget:'c:\\\\program files (x86)\\\\microsoft\\\\edge\\\\application\\\\msedge.exe',stem:'msedge'}];
  return _prevInv(k, a);
};"""
    )
    ap.goto(tb.url + "/living.html")
    ap.wait_for_selector("#strip .item")
    expect(ap.locator("#strip .item")).to_have_count(1)
    expect(ap.locator("#strip .app.running.current")).to_have_count(1)
    ap.close()
    print("PASS Pinned .lnk and running .exe deduplication")

verify_bundle()
with sync_playwright() as play:
    browser = play.chromium.launch(executable_path=os.environ.get("CHROMIUM_PATH"))
    try:
        run(browser)
        print("Living Glass 13/13")
    finally:
        browser.close()
        tb.server.shutdown()
