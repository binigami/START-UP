"""Production-shell and Settings checks with a path-free simulated desktop bridge."""
import argparse
import importlib.util
from pathlib import Path
from threading import Thread
from playwright.sync_api import expect,sync_playwright
HERE=Path(__file__).resolve().parent
def load(name,path):
    spec=importlib.util.spec_from_file_location(name,HERE/path)
    mod=importlib.util.module_from_spec(spec);spec.loader.exec_module(mod);return mod
shell=load('shell11','step101-conversion.py')
studio=load('studio11','step101-settings.py')
s9=shell.s9;emit=shell.s10.emit
SHELL=shell.MOCK.replace("case 'shell_drag': return;","case 'compression_start':return; case 'shell_drag':return;")
STUDIO=studio.MOCK.replace("case 'conversion_history': return qa.history;","case 'conversion_history':return [...qa.history,{operation:'compress',source_name:'poster.png',format:'png',output_path:'D:/Photos/poster-compressed.png',source_bytes:4820000,output_bytes:1910000,created_at:1700000000}];").replace("case 'conversion_pick': return args.kind==='output'?'C:/QA/Output':null;", """case 'conversion_pick':
if(args.kind==='compression_output'){qa.publish({compression_output_dir:'D:/Exports'});return 'D:/Exports'}
if(args.kind==='reset_compression_output'){qa.publish({compression_output_dir:''});return ''}return null;""")
EST=dict(original_bytes=4_000_000,lossless_floor_bytes=3_000_000,safe_min_bytes=400_000,recommended_bytes=2_000_000,mode='safe_recommended',allow_aggressive=False,custom_target_bytes=1_000_000,name='poster.png')

def drop(p,host,kind,token,missing=False):
    row=dict(id='compress',label='Compress',enabled=not missing,placeholder=False,status='needs_media_engine' if missing else 'ready',hint='Set the size of a copy.')
    event=dict(token=token,x=1,y=1,count=1,targets=[row,dict(id='other',label='Other',enabled=True,placeholder=False)])
    emit(p,'conversion:drag',dict(event,phase='enter'));expect(host).to_be_visible()
    if kind=='wheel':
        expect(host.locator('.s9-wheel')).to_have_attribute('data-phase','open');b=host.locator('.s9-wheel-art').bounding_box()
        x,y=b['x']+b['width']/2,b['y']+b['height']*.18
    else:
        b=host.locator('[data-target=compress]').bounding_box();x,y=b['x']+b['width']/2,b['y']+b['height']/2
    emit(p,'conversion:drag',dict(event,phase='over',x=x,y=y))
    emit(p,'conversion:drag',dict(event,phase='drop',x=x,y=y))
    s9.baseline.wait_js(p, f"qa.requests.some(([c,a])=>c==='conversion_drop'&&a.token==={token!r}&&a.target==='compress')")
    assert not p.evaluate("qa.calls.includes('compression_start')"),"Dropping must not authorize publication"

def test_panel(p,url,kind,shots):
    host=shell.stage(p,url,kind)
    token='1234';drop(p,host,kind,token)
    emit(p,'compression:estimate',dict(EST,token='obsolete'));assert p.locator('.sc-panel').count()==0
    emit(p,'compression:estimate',dict(EST,token=token))
    d=p.get_by_role('dialog',name='Safe-window compression');expect(d).to_be_visible()
    assert p.evaluate("qa.requests.some(([c,p])=>c==='shell_menu_state'&&p.context&&p.open&&p.focus)")
    s9.baseline.wait_js(p,"qa.requests.some(([c,p])=>c==='shell_geometry'&&p.compressionEditor===true&&p.trigger===null)")
    slider=d.get_by_role('slider'), 
    pct=d.get_by_role('spinbutton',name='Reduce by');target=d.get_by_role('spinbutton',name='Exact target');unit=d.get_by_role('combobox')
    expect(pct).to_have_value('50');expect(target).to_have_value('2')
    d.get_by_role('button',name='500 KB',exact=True).click();expect(pct).to_have_value('87.5')
    pct.fill('75');expect(target).to_have_value('1')
    unit.select_option('1000');expect(target).to_have_value('1000');target.fill('600');expect(pct).to_have_value('85')
    target.fill('50');expect(d.get_by_role('button',name='Compress',exact=True)).to_be_disabled()
    d.get_by_role('button',name='Lossless',exact=True).click();expect(target).to_have_value('3000')
    d.get_by_role('slider').focus();p.keyboard.press('Home');expect(target).to_have_value('400')
    d.get_by_role('button',name='Safe recommended',exact=True).click();expect(target).to_have_value('2000')
    if shots:p.screenshot(path=str(shots/(kind+'-panel.png')))
    d.get_by_role('button',name='Compress',exact=True).click()
    assert p.evaluate("qa.requests.filter(([c])=>c==='compression_start').at(-1)[1]")=={'token':token,'targetBytes':2_000_000,'losslessOnly':False}
    expect(d).to_have_count(0);inline=host.locator('.sc-inline');expect(inline).to_be_visible()
    emit(p,'conversion:progress',dict(token=token,status='working',message='Compressing',percent=37))
    expect(inline.get_by_role('progressbar')).to_have_attribute('value','37');expect(inline).to_contain_text('37%')
    emit(p,'conversion:progress',dict(token=token,status='working',message='Verifying'))
    assert inline.get_by_role('progressbar').get_attribute('value') is None
    emit(p,'conversion:progress',dict(token=token,status='saved',message='Smallest safe size reached: 2.18 MB',source_bytes=4_000_000,output_bytes=2_180_000))
    emit(p,'conversion:progress',dict(token=token,status='done',message='Finished'))
    expect(inline.get_by_role('status',name='Compression status')).to_contain_text('smallest safe size')
    expect(inline).to_contain_text('Target 2 MB');expect(p.get_by_role('button',name='Close',exact=True)).to_have_count(0)
    p.mouse.move(1,p.viewport_size['height']-1);expect(host).to_be_hidden(timeout=7000)
    s9.baseline.wait_js(p,"qa.requests.some(([c,p])=>c==='shell_menu_state'&&p.context&&!p.open)")
    print('PASS',kind,'sync, geometry, focus intent, measured progress, honest result and release',flush=True)

def test_queue(p,url,kind):
    host=shell.stage(p,url,kind);token='9123';drop(p,host,kind,token,True)
    emit(p,'conversion:progress',dict(token=token,status='queued',message='Waiting for Media Engine'));expect(host).to_be_hidden(timeout=5000)
    assert not p.evaluate("qa.calls.includes('engine_action')");assert not p.evaluate("qa.requests.some(([c,p])=>c==='conversion_cancel'&&p.token==='9123')")
    emit(p,'compression:estimate',dict(EST,token=token,name='holiday.mp4',allow_aggressive=True,mode='custom_target',custom_target_bytes=50000))
    d=p.get_by_role('dialog');expect(d).to_be_visible();expect(d.get_by_role('spinbutton',name='Exact target')).to_have_value('50')
    # The resumed ticket opens the editor; it never starts offscreen compression.
    assert not p.evaluate("qa.calls.includes('compression_start')")
    d.get_by_role('button',name='Compress',exact=True).click()
    emit(p,'conversion:progress',dict(token=token,status='working',message='Compressing',percent=13));expect(d).to_have_count(0);expect(host.locator('.sc-inline')).to_contain_text('13%')
    p.keyboard.press('Escape');expect(d).to_have_count(0);s9.baseline.wait_js(p,"qa.requests.some(([c,p])=>c==='conversion_cancel'&&p.token==='9123')")
    emit(p,'compression:estimate',dict(EST,token=token));assert not d.count()
    print('PASS',kind,'missing engine resumes to aggressive target editor only; Esc cancels running ticket',flush=True)

def test_cold_and_native_bounds(p,url,kind):
    host=shell.stage(p,url,kind)
    emit(p,'compression:estimate',dict(EST,token='6189',resumed=True))
    d=p.get_by_role('dialog');expect(d).to_be_visible()
    assert not p.evaluate("qa.requests.some(([c,a])=>c==='shell_menu_state'&&a.focus)")
    # Corresponding native Dock context is roughly 320x300; the Bar has a
    # wider host. Real work areas can be even smaller at mixed DPI.
    p.set_viewport_size({'width':320 if kind=='wheel' else 600,'height':300})
    # Let the panel's ResizeObserver settle before measuring bounds.
    p.evaluate("()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))")
    expect(d).to_be_visible()
    assert d.evaluate("n=>{const r=n.getBoundingClientRect();return r.left>=-1&&r.top>=-1&&r.right<=innerWidth+1&&r.bottom<=innerHeight+1&&n.scrollWidth<=n.clientWidth+1}")
    d.get_by_role('spinbutton',name='Exact target').focus()
    d.get_by_role('button',name='Cancel').click();expect(d).to_have_count(0)
    emit(p,'compression:estimate',dict(EST,token='6189',resumed=True))
    assert not d.count(),'A cancelled ticket must not reopen even if a stale resumed event arrives'
    print('PASS',kind,'cold engine resume, native-size editor bounds and stale-cancel rejection',flush=True)

def test_silent(p,url,kind):
    host=shell.stage(p,url,kind);token='5163';drop(p,host,kind,token)
    emit(p,'compression:estimate',dict(EST,token=token,mode='lossless_first'))
    d=p.get_by_role('dialog');expect(d).to_be_visible()
    d.get_by_role('button',name='Compress',exact=True).click()
    assert p.evaluate("qa.requests.filter(([c])=>c==='compression_start').at(-1)[1].losslessOnly") is True
    emit(p,'conversion:progress',dict(token=token,status='done',silent=True,message='Original kept.'))
    expect(d).to_have_count(0);expect(host).to_be_hidden()
    print('PASS',kind,'lossless default and silent already-optimized completion',flush=True)

def settings(p,url,shots):
    s9.ready(p,url,'settings.html?shell');s9.tab(p,'Features');p.get_by_role('button',name='Compression',exact=False).first.click()
    mode=p.get_by_role('radiogroup',name='Default compression mode');mode.get_by_role('radio',name='Custom target').click()
    value=p.get_by_role('spinbutton',name='Custom target (MB)');value.fill('1.25');value.press('Enter')
    for label in ['Allow aggressive targets','Save duplicate compressed copies','Notify when already optimized']:
        p.get_by_role('switch',name=label).click()
    p.get_by_role('button',name='Choose compression folder…').click();expect(p.get_by_role('region',name='Compression output')).to_contain_text('D:/Exports')
    p.get_by_role('button',name='Use conversion folder').click()
    hist=p.get_by_role('region',name='Recent compression history');expect(hist).to_contain_text('4.82 MB → 1.91 MB (60% smaller)')
    hist.get_by_role('button',name='Open folder').click()
    assert p.evaluate("qa.requests.some(([c,p])=>c==='conversion_history_action'&&p.index===1&&p.action==='reveal'&&p.expectedPath==='D:/Photos/poster-compressed.png')")
    p.reload();s9.baseline.wait_js(p,'qa.reads>0');s9.tab(p,'Features');p.get_by_role('button',name='Compression',exact=False).first.click()
    expect(p.get_by_role('switch',name='Allow aggressive targets')).to_have_attribute('aria-checked','true')
    expect(value).to_have_value('1.25');expect(mode.get_by_role('radio',name='Custom target')).to_have_attribute('aria-checked','true')
    if shots:p.screenshot(path=str(shots/'settings-compression.png'))
    print('PASS Settings mode, target, folder, notify, duplicates, history reveal and hydration',flush=True)

def main():
    a=argparse.ArgumentParser(description=__doc__);a.add_argument('--chromium');a.add_argument('--dist',type=Path);a.add_argument('--screenshots',type=Path);args=a.parse_args()
    if args.dist:s9.baseline.DIST=args.dist.resolve()
    server=s9.baseline.make_server();thread=Thread(target=server.serve_forever,daemon=True);thread.start()
    try:
        with sync_playwright() as pw:
            br=pw.chromium.launch(executable_path=args.chromium);url='http://127.0.0.1:'+str(server.server_port)
            for w,h in s9.baseline.SIZES:
                shots=args.screenshots/f'{w}x{h}' if args.screenshots else None
                if shots:shots.mkdir(parents=True,exist_ok=True)
                for test,kind in [(test_panel,'bar'),(test_panel,'wheel'),(test_queue,'bar'),(test_queue,'wheel'),(test_silent,'bar'),(test_cold_and_native_bounds,'wheel'),(settings,None)]:
                    ctx=br.new_context(viewport={'width':w,'height':h});ctx.add_init_script(STUDIO if kind is None else SHELL);p=ctx.new_page();err=[]
                    p.on('pageerror',lambda e:err.append(str(e)));p.on('console',lambda m:err.append(m.text) if m.type=='error' else None)
                    try:
                        if test is test_panel:test(p,url,kind,shots)
                        elif kind:test(p,url,kind)
                        else:test(p,url,shots)
                        assert not err and not p.evaluate('qa.csp'),(err,p.evaluate('qa.csp'))
                    finally:ctx.close()
            br.close()
    finally:server.shutdown();server.server_close();thread.join()
    print('14 Step 11 compression scenarios passed under production CSP.')
if __name__=='__main__':main()
