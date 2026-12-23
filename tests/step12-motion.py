"""Compare the actual Settings specimen and both production shell pages under production CSP.
The native dispatcher is modeled as a stable, transparent stage; native work-area/DPI
and the Windows presentation path are separate Rust and Windows smoke checks.
"""
import argparse
import importlib.util
from pathlib import Path
from threading import Thread
from playwright.sync_api import expect, sync_playwright

spec=importlib.util.spec_from_file_location('s9',Path(__file__).with_name('step9-browser.py'))
s9=importlib.util.module_from_spec(spec);spec.loader.exec_module(s9)
BRIDGE=s9.BRIDGE+"""
{
 const invoke=window.__TAURI__.core.invoke;
 const dock=location.pathname.endsWith('dock.html'),bar=location.pathname.endsWith('index.html');
 const box=(x,y)=>({x,y,width:innerWidth,height:innerHeight,pixel_lock:dock});
 const rest=()=>box(dock?innerWidth-45:innerWidth/2,dock?innerHeight-45:8);
 const menu=()=>box(dock?innerWidth-144:innerWidth/2,dock?innerHeight-144:8);
 const invokes=[];
 const forward=async(cmd,args={})=>{
   if(cmd==='performance_tier')return {tier:'modern'};
   if(['performance_pause','telemetry_read','tier_snapshot'].includes(cmd))return {};
   if((dock||bar)&&cmd==='wheel_prepare')return {compact:rest(),host:menu(),start:[rest().x,rest().y],push:[menu().x-rest().x,menu().y-rest().y]};
   if((dock||bar)&&(cmd==='shell_layout'||cmd==='shell_ready')){await invoke(cmd,args);return rest();}
   if((dock||bar)&&cmd==='shell_menu_state'){const n=document.querySelector('#dock-wheel'),p=n?.dataset.phase;invokes.push([args.open,p]);await invoke(cmd,args);return args.open?menu():rest();}
   return invoke(cmd,args);
 };
 window.__TAURI__.core.invoke=forward;window.__TAURI_INTERNALS__.invoke=forward;window.nativeFlags=invokes;
 window.resizes=0;addEventListener('resize',()=>window.resizes++);
}
"""
STYLE="""e=>{const s=getComputedStyle(e);return [s.transitionProperty,s.transitionDuration,s.transitionTimingFunction]}"""

def run(browser,w,h,url,shots):
    ctx=browser.new_context(viewport={'width':w,'height':h},reduced_motion='no-preference')
    ctx.add_init_script(BRIDGE)
    settings,bar,dock=[ctx.new_page() for _ in range(3)]
    logs=[]
    for page,name in [(settings,'settings'),(bar,'index'),(dock,'dock')]:
        page.on('pageerror',lambda e:logs.append(str(e)))
        page.on('console',lambda e:logs.append(e.text) if e.type=='error' else None)
        s9.ready(page,url,name+'.html?shell&click')
    s9.tab(settings,'Notch / Island')
    for shape in ('notch','island'):
        for mode,ms in [('quick',270),('normal',560),('relaxed',780)]:
            for page in [settings,bar]:
                page.evaluate('s=>qa.publish(s)',{'bar_shape':shape,'bar_anim_speed':'standard','animation_speed':mode,'bar_open_trigger':'both','hover_expand_delay_ms':0})
            preview=settings.locator('.bar-v2').first
            live=bar.locator('#island')
            expect(preview).to_have_attribute('data-shell-bar-motion', mode)
            expect(live).to_have_attribute('data-shell-bar-motion', mode)
            a,b=preview.evaluate(STYLE),live.evaluate(STYLE);assert a==b,(a,b)
            assert a==['transform, opacity',f'{ms/1000:g}s','cubic-bezier(0.34, 1.32, 0.5, 1)'],a
        bar.evaluate("qa.emit('shell:hover',{inside:true})");expect(live).to_have_attribute('data-s','expanded')
        preview.hover();expect(preview).to_have_class(__import__('re').compile(r'\bopen\b'))
        if shots:
            shots.mkdir(exist_ok=True,parents=True);bar.screenshot(path=str(shots/f'{w}-{h}-{shape}.png'))
        # Sample the real retract halfway, then re-enter before its finish callback.
        settings.mouse.move(1,h-1)
        bar.evaluate("""async () => {
          const el=document.querySelector('#island');
          await Promise.all(el.getAnimations().map(a=>a.finished.catch(()=>{})));
          el.removeAttribute('data-probed');
          const observer=new MutationObserver(()=>{
            if(el.dataset.closing!=='1')return;
            observer.disconnect();
            el.dataset.probed="1";
            const anim=el.getAnimations().find(a=>a.effect.getTiming().duration===200);
            if(!anim){window.foldProbe={missing:true};return}
            anim.pause();anim.currentTime=100;
            const mid=el.getBoundingClientRect().width,full=el.offsetWidth;
            qa.emit('shell:hover',{inside:true});
            window.foldProbe={mid,full,after:el.getBoundingClientRect().width,
              reopened:!el.dataset.closing && el.dataset.s==='expanded'};
          });
          observer.observe(el,{attributes:true,attributeFilter:['data-closing']});
          qa.emit('shell:hover',{inside:false});
        }""")
        expect(live).to_have_attribute("data-probed","1")
        probe=bar.evaluate("window.foldProbe")
        assert probe.get("reopened") and 150 < probe["mid"] < probe["full"],probe
        assert abs(probe["after"]-probe["mid"])<2,probe
        live.evaluate("el=>Promise.all(el.getAnimations().map(a=>a.finished.then(()=>true)))")
        expect(live).to_have_attribute('data-s','expanded')
        bar.evaluate("qa.emit('shell:hover',{inside:false})")
        expect(live).to_have_attribute('data-s','idle')
        expect(preview).not_to_have_class(__import__('re').compile(r'\bopen\b'))
        assert bar.evaluate('resizes')==0
    print(f'PASS {w}x{h}: S/01 Notch and Island width/height/position CSS, three speeds and hover/leave states',flush=True)
    s9.tab(settings,'Floating Dock')
    settings.evaluate("qa.publish({wheel_trigger:'click',wheel_anim_speed:'normal',wheel_edge_behavior:'glide'})")
    dock.evaluate("qa.publish({wheel_trigger:'click',wheel_anim_speed:'normal',wheel_edge_behavior:'glide'})")
    carrier=settings.locator('.demo-orb')
    assert settings.locator('.demo-orb .orb-v2').evaluate(STYLE)==dock.locator('#orb').evaluate(STYLE)
    carrier.evaluate('b=>b.click()');dock.locator('#orb').evaluate('b=>b.click()')
    wheelp=settings.locator('.s9-inline-wheel .s9-wheel');wheeld=dock.locator('#dock-wheel')
    expect(wheelp).to_have_attribute('data-phase','open');expect(wheeld).to_have_attribute('data-phase','open')
    enter=wheelp.locator('.s10-wheel-layer').evaluate(STYLE)
    assert enter==wheeld.locator('.s10-wheel-layer').evaluate(STYLE) and '.37s' in enter[1] and '0.19, 0.62, 0.24, 1' in enter[2],enter
    x,y,rw,rh=dock.locator('#dock-wheel .s10-wheel-layer').evaluate('e=>{const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height]}')
    assert 0<=x<=w-rw-7 and 0<=y<=h-rh-7,(x,y,rw,rh)
    if shots: dock.screenshot(path=str(shots/f'{w}-{h}-wheel.png'))
    # Read closing state in the very event that triggers it; short transitions can
    # already be settled by a later Playwright round trip on a busy build host.
    for p in (settings,dock):
        p.evaluate("""()=>{document.addEventListener('transitionrun',e=>{
          if(e.target.matches('.s10-wheel-layer')&&e.target.closest('.s9-wheel')?.dataset.phase==='closing'){
            const s=getComputedStyle(e.target);window.leave=[s.transitionDuration,s.transitionTimingFunction];}
        },true)}""")
    wheelp.locator('.s9-core').focus();settings.keyboard.press('Escape')
    wheeld.locator('.s9-core').focus();dock.keyboard.press('Escape')
    expect(wheeld).to_have_attribute('data-phase','closed');expect(wheelp).to_have_count(0)
    leave=dock.evaluate('window.leave');assert leave and leave==settings.evaluate('window.leave') and '0.3s' in leave[0] and '0.32, 0.02, 0.59, 0.86' in leave[1],leave
    assert dock.evaluate('resizes')==0 and dock.evaluate("nativeFlags.every(([v,phase])=>phase==='closed'||phase==='open')"),dock.evaluate('nativeFlags')
    print(f'PASS {w}x{h}: S/02 orb, radial wheel enter/reverse curves, fully fitted edge and stable window through close',flush=True)
    # Preview Menu is the contextual action list, distinct from the radial wheel.
    settings.get_by_role('button',name='Preview Menu').click()
    dock.locator('#orb').dispatch_event('contextmenu',{'clientX':w-44,'clientY':h-44})
    for menu in [settings.get_by_role('menu',name='Preview Dock menu'),dock.get_by_role('menu',name='Floating Dock menu')]:expect(menu).to_be_visible()
    def context_style(p,sel):
        return p.locator(sel).evaluate('n=>{const s=getComputedStyle(n);return [s.animationName,s.animationDuration,s.animationTimingFunction]}')
    assert context_style(settings,'.demo-pop')==context_style(dock,'.live-shell-menu')
    for page in [bar,settings,dock]:assert page.evaluate('qa.csp')==[]
    assert logs==[],logs
    print(f'PASS {w}x{h}: S/02 Preview Menu contextual list, CSS animation and production CSP',flush=True)
    ctx.close()

def edge_dpi(browser,url):
    # The CSS viewport here is the stable native Dock canvas, not the physical
    # monitor. Verify all real animation paints, including clamped first seeds.
    for scale in (1,1.25,1.5,2):
        ctx=browser.new_context(viewport={'width':320,'height':300},device_scale_factor=scale)
        ctx.add_init_script(BRIDGE);dock=ctx.new_page();s9.ready(dock,url,'dock.html?shell&click')
        errors=[];dock.on('pageerror',lambda e:errors.append(str(e)))
        dock.evaluate("""qa.publish({wheel_trigger:'click',wheel_anim_speed:'normal',wheel_open_style:'pop',wheel_shape:'circle',
          wheel_edge_behavior:'glide'});window.paintSamples=[];function sample(){
            const layer=document.querySelector('#dock-wheel .s10-wheel-layer'),orb=document.querySelector('#orb'),b=layer.getBoundingClientRect();
            if(+getComputedStyle(layer).opacity>.005&&document.querySelector('#dock-wheel').dataset.phase!=='closed')
              paintSamples.push([b.left,b.top,b.right,b.bottom,+getComputedStyle(orb).opacity,document.querySelector('#dock-wheel').dataset.phase]);
            if(!window.donePaint)requestAnimationFrame(sample);
          }requestAnimationFrame(sample);""")
        dock.locator('#orb').evaluate('b=>b.click()');expect(dock.locator('#dock-wheel')).to_have_attribute('data-phase','open')
        dock.locator('.s9-core').focus();dock.keyboard.press('Escape')
        expect(dock.locator('#dock-wheel')).to_have_attribute('data-phase','closed')
        samples=dock.evaluate('()=>{window.donePaint=true;return paintSamples}')
        assert samples and {p[-1] for p in samples}>={'opening','closing'},samples
        assert all(x>=-.75 and y>=-.75 and r<=320.75 and b<=300.75 and alpha>=.85 for x,y,r,b,alpha,_ in samples),samples
        assert dock.evaluate('devicePixelRatio')==scale and dock.evaluate('resizes')==0 and dock.evaluate('qa.csp')==[] and not errors
        # The application's explicit Off overrides the OS, while System honors it.
        dock.emulate_media(reduced_motion='reduce')
        dock.evaluate("qa.publish({reduce_motion_mode:'off'});document.querySelector('#orb').click()")
        expect(dock.locator('#dock-wheel')).to_have_attribute('data-phase','open')
        assert '.37s' in dock.locator('#dock-wheel .s10-wheel-layer').evaluate(STYLE)[1]
        dock.keyboard.press('Escape');expect(dock.locator('#dock-wheel')).to_have_attribute('data-phase','closed')
        dock.evaluate("qa.publish({reduce_motion_mode:'system'});document.querySelector('#orb').click()")
        expect(dock.locator('#dock-wheel')).to_have_attribute('data-phase','open')
        assert set(dock.locator('#dock-wheel .s10-wheel-layer').evaluate(STYLE)[1].split(', '))=={'0s'}
        print(f'PASS {scale*100:g}%: stable 320x300 corner stage; {len(samples)} visible paints kept ring inside and face visible',flush=True)
        ctx.close()

if __name__=='__main__':
    ap=argparse.ArgumentParser(description=__doc__);ap.add_argument('--chromium');ap.add_argument('--dist',type=Path);ap.add_argument('--screenshots',type=Path);args=ap.parse_args()
    if args.dist:s9.baseline.DIST=args.dist.resolve()
    server=s9.baseline.make_server();thread=Thread(target=server.serve_forever,daemon=True);thread.start()
    try:
        with sync_playwright() as p:
            b=p.chromium.launch(executable_path=args.chromium)
            for w,h in [(960,650),(820,540)]:run(b,w,h,f'http://127.0.0.1:{server.server_port}',args.screenshots)
            edge_dpi(b,f'http://127.0.0.1:{server.server_port}');b.close()
    finally:server.shutdown();server.server_close();thread.join()
