"""Exercise the production shells, their core/ambient split, and real Chromium animation clocks.
The native IPC, work-area origin and OS measurements are modeled; no native DWM claim.
Run npm run build first, then python tests/step11-motion.py [--chromium PATH].
"""
import argparse
import importlib.util
from pathlib import Path
from threading import Thread
from playwright.sync_api import expect, sync_playwright


def mod(name, file):
    spec = importlib.util.spec_from_file_location(name, Path(__file__).with_name(file))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


wheel = mod('previous_pins', 'step101-wheel.py')
s9 = wheel.s9
BRIDGE = s9.BRIDGE.replace("case 'shell_drag': return;", """
  case 'performance_tier':return {tier:args.reduced?'legacy':'modern'};
  case 'performance_pause':case 'shell_drag': return;
  case 'settings_reset': {
    const restored={bar_enabled:true,dock_enabled:false,performance_tier:'auto',motion_profile:'fluid',reduce_motion_mode:'system',
      wheel_anim_speed:'normal',bar_anim_speed:'standard'};
    qa.publish(restored); new BroadcastChannel('motion-test').postMessage(restored);return qa.snapshot();}
""") + """
  if(window.qa) new BroadcastChannel('motion-test').onmessage=e=>{
    qa.publish(e.data);
    if(location.pathname.endsWith('dock.html'))qa.emit('shell:visibility',e.data.dock_enabled);
  };
"""
# Observe the compositor's real CSS transition clocks. Edge translation now
# starts with the wheel reveal rather than a second JS-delayed bloom clock.
TRACE = """
  window.animTrace=[];
  document.addEventListener('transitionrun',e=>{
    if((e.target.id==='anchor'&&e.propertyName==='translate')||
       (e.target.classList.contains('s10-wheel-layer')&&e.propertyName==='transform')){
      const anim=e.target.getAnimations().find(x=>x.transitionProperty===e.propertyName);
      window.animTrace.push({who:e.target.id||'petals',ms:anim?.effect.getTiming().duration,
        start:anim?.startTime??e.timeStamp,phase:document.querySelector('#dock-wheel').dataset.phase});
    }
  });
"""


def assert_clean(page, errors):
    assert not errors, errors
    assert not page.evaluate("qa.csp.length"), page.evaluate("qa.csp")


def watch(ctx):
    p = ctx.new_page()
    errors = []
    p.on('pageerror', lambda e: errors.append(str(e)))
    p.on('console', lambda e: errors.append(e.text) if e.type == 'error' else None)
    return p, errors


def crossfade_time(p, selector):
    return p.locator(selector).evaluate(
        "n=>Math.max(...getComputedStyle(n).transitionDuration.split(',').map(x=>parseFloat(x)*1000))")


def policy(browser, w, h, url):
    ctx = browser.new_context(viewport={'width': w, 'height': h}, reduced_motion='no-preference')
    ctx.add_init_script(BRIDGE)
    bar, eb = watch(ctx)
    dock, ed = watch(ctx)
    settings, es = watch(ctx)
    s9.ready(bar, url, 'index.html?shell&click')
    s9.ready(dock, url, 'dock.html?shell&click')
    s9.ready(settings, url, 'settings.html?shell')
    for page in (bar, dock):
        page.evaluate("qa.publish({performance_tier:'legacy',reduce_motion_mode:'off'})")
        expect(page.locator('html')).to_have_attribute('data-quiet', 'true')
        expect(page.locator('html')).to_have_attribute('data-core-reduced', 'false')
    assert 0 < crossfade_time(bar, '#bar-menu') <= 160
    assert 0 < crossfade_time(dock, '#orb') <= 160
    for page in (bar, dock):
        page.evaluate("qa.publish({performance_tier:'legacy',reduce_motion_mode:'on'})")
        expect(page.locator('html')).to_have_attribute('data-core-reduced', 'true')
    assert crossfade_time(dock, '#orb') == 0
    assert crossfade_time(bar, '#bar-menu') == 0
    settings.get_by_role('button', name='Reset to defaults').click()
    settings.get_by_role('button', name='Confirm reset').click()
    expect(settings.get_by_text('Defaults restored',exact=True).first).to_be_visible()
    for page in (bar, dock):
        expect(page.locator('html')).to_have_attribute('data-tier', 'modern')
        expect(page.locator('html')).to_have_attribute('data-quiet', 'false')
    print(f'PASS {w}x{h} Legacy micro-motion, explicit reduced motion, real Settings reset button restores Auto', flush=True)
    # The shipped defaults enable the Bar and disable the Dock. Re-show the Dock
    # like a tray action, without touching the freshly reset motion preferences.
    expect(dock.locator('html')).to_have_attribute('data-shown', 'false')
    dock.evaluate("qa.publish({dock_enabled:true});qa.emit('shell:visibility',true)")
    expect(dock.locator('html')).to_have_attribute('data-shown','true')
    dock.evaluate("qa.emit('shell:hover',{inside:true})")
    expect(dock.locator('#orb')).to_have_attribute('data-over','true')
    assert crossfade_time(dock, '#orb') > 100
    expect(dock.locator('#orb')).to_have_css('scale','1.06')
    bar.bring_to_front()
    bar.locator('#bar-opener').evaluate('b=>b.click()')
    expect(bar.locator('#island')).to_have_attribute('data-s','expanded')
    assert crossfade_time(bar, '#island') > 150
    dock.bring_to_front()
    dock.locator('#orb').evaluate('b=>b.click()')
    expect(dock.locator('#dock-wheel')).to_have_attribute('data-phase','opening')
    expect(dock.locator('#dock-wheel')).to_have_attribute('data-phase','open')
    for page, errs in ((bar, eb), (dock, ed), (settings, es)):
        assert_clean(page, errs)
    print(f'PASS {w}x{h} default Auto: visible bar entrance, interpolated Dock hover and wheel bloom',flush=True)
    ctx.close()


def gesture(browser, w, h, url):
    ctx = browser.new_context(viewport={'width':68,'height':68}, reduced_motion='no-preference')
    ext=wheel.EXT.replace('TEST_WIDTH',str(w)).replace('TEST_HEIGHT',str(h))
    ctx.add_init_script(BRIDGE+'\n'+ext+'\n'+TRACE)
    p, errs=watch(ctx)
    p.goto(url+'/dock.html?shell&click')
    wheel.until(p,"window.qa?.calls.includes('shell_ready')&&document.documentElement.dataset.shown==='true'")
    for mode, times in [('fast',[190,160]),('normal',[370,300]),('slow',[540,440]),('instant',[0,0])]:
        p.evaluate("mode=>qa.publish({performance_tier:'auto',wheel_trigger:'click',wheel_edge_behavior:'glide',wheel_anim_speed:mode})",mode)
        p.evaluate("animTrace.length=0; wqa.samples=[]; document.querySelector('#orb').click()")
        wheel.until(p,"document.querySelector('#dock-wheel').dataset.phase==='open'")
        p.keyboard.press('Escape')
        wheel.until(p,"!wqa.native&&!document.documentElement.dataset.pixelLock")
        events=p.evaluate("animTrace"),p.evaluate("wqa.samples")
        trace,points=events
        for edge in points:
            assert abs(edge['x']-(w-46))<=1 and abs(edge['y']-(h-46))<=1,edge
            assert edge['opacity'] >= .995 and edge['visibility']=='visible',edge
        anchor=[a for a in trace if a['who']=='anchor'];petals=[a for a in trace if a['who']=='petals']
        if times[0]:
            assert len(anchor)==len(petals)==2,trace
            for i,phase in enumerate(('opening','closing')):
                assert anchor[i]['phase']==petals[i]['phase']==phase,trace
                assert abs(anchor[i]['ms']-times[i])<.01 and abs(petals[i]['ms']-times[i])<.01,trace
                assert abs(anchor[i]['start']-petals[i]['start'])<18,trace
        else:
            assert not trace,trace
    assert_clean(p,errs)
    print(f'PASS {w}x{h} all four wheel presets: one shared opening/closing clock and frame-0 lock both ways',flush=True)
    ctx.close()


if __name__=='__main__':
    parser=argparse.ArgumentParser()
    parser.add_argument('--chromium')
    parser.add_argument('--dist',type=Path)
    args=parser.parse_args()
    if args.dist: s9.baseline.DIST=args.dist.resolve()
    server=s9.baseline.make_server()
    t=Thread(target=server.serve_forever,daemon=True);t.start()
    try:
        with sync_playwright() as p:
            browser=p.chromium.launch(executable_path=args.chromium)
            for w,h in ((960,650),(820,540)):
                url=f'http://127.0.0.1:{server.server_port}'
                policy(browser,w,h,url);gesture(browser,w,h,url)
            browser.close()
    finally:
        server.shutdown();server.server_close();t.join()
