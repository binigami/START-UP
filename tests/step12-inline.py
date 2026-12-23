"""Desktop shell integration: actual bundled DOM, user input and production CSP; simulated Tauri transport."""
import argparse
import importlib.util
from pathlib import Path
from threading import Thread
from playwright.sync_api import expect, sync_playwright

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location('s11_panel', HERE/'step11-compression-ui.py')
s11 = importlib.util.module_from_spec(spec)
spec.loader.exec_module(s11)
emit = s11.emit
scenarios = [
    ('success', 'saved', 2_500_000, 'Compressed', 3500),
    ('floor', 'saved', 3_210_000, 'smallest safe size', 5000),
    ('optimized', 'skipped', None, 'Already optimized (5.02 MB)', 3500),
    ('error', 'error', None, 'Cannot read the file.', 5000),
    ('cancelled', 'error', None, 'Cancelled', 3500),
]


def scenario(p, url, kind, i, shots):
    outcome, status, size, label, timeout = scenarios[i]
    p.clock.install()
    host = s11.shell.stage(p, url, kind)
    shape = 'island' if p.viewport_size['width'] == 960 else 'notch'
    p.evaluate("shape=>qa.publish({bar_shape:shape})", shape)
    token = str(3540+i)
    s11.drop(p, host, kind, token)
    emit(p,'conversion:progress',dict(token=token,compression=True,status='working',message='Scanning file…',source_bytes=5_020_000,target_bytes=None,elapsed_ms=100))
    expect(host.locator('.sc-inline')).to_contain_text('Scanning file…')
    assert not p.get_by_role('dialog').count()
    emit(p, 'compression:estimate', dict(s11.EST, token=token, original_bytes=5_020_000, recommended_bytes=2_530_000))
    d = p.get_by_role('dialog', name='Safe-window compression')
    d.get_by_role('button', name='Compress', exact=True).click()
    expect(p.get_by_role('dialog')).to_have_count(0)
    pill = host.locator('.sc-inline')
    expect(pill).to_be_visible()
    expect(host.locator('.cv-targets,.cv-radial').first).to_be_hidden()
    assert p.evaluate("qa.requests.filter(([c])=>c==='compression_start').at(-1)[1]")=={'token':token,'targetBytes':2_530_000,'losslessOnly':False}
    p.mouse.move(1,p.viewport_size['height']-1)
    def report(s, **kw):
        emit(p,'conversion:progress',dict(token=token, status=s, compression=True, source_bytes=5_020_000, target_bytes=2_530_000, **kw))
    report('working',message='Encoding pass 1/2…', percent=31, elapsed_ms=1200)
    expect(pill.get_by_role('progressbar')).to_have_attribute('value','31')
    assert float(pill.locator('.sc-elapsed').inner_text().removesuffix('s'))>=1.2
    report('working',message='Checking integrity…', elapsed_ms=2400)
    expect(pill).to_contain_text('Checking integrity')
    assert pill.get_by_role('progressbar').get_attribute('value') is None
    if outcome=='cancelled':
        pill.get_by_role('button',name='Cancel',exact=True).click()
        expect(pill).to_contain_text('Cancelling')
        assert p.evaluate("qa.requests.some(([c,p])=>c==='conversion_cancel' && p.token===String(3544))")
        p.mouse.move(1,p.viewport_size['height']-1)
    report(status, message=label, outcome=outcome, output_bytes=size, elapsed_ms=3400)
    expect(pill).to_have_attribute('data-outcome',outcome)
    expect(pill).to_contain_text(label)
    expect(pill.get_by_role('progressbar')).to_have_count(0)
    assert p.get_by_role('dialog').count()==0 and p.get_by_role('button',name='Close',exact=True).count()==0
    if size:
        expect(pill).to_contain_text('Saved in 3.4s')
        expect(pill).to_contain_text('Target 2.53 MB' if outcome=='floor' else '(−50%)')
    if shots: p.screenshot(path=str(shots/f'{kind}-{outcome}.png'))
    # The backend sends a terminal result and a final "done"; late delivery must not
    # replace the result with a generic success or restart the dismissal countdown.
    p.clock.fast_forward(1200)
    report('done', message='Operation complete.', outcome=outcome, output_bytes=size)
    if outcome=='success':
        pill.hover()
        pill.get_by_role('button',name='Open compressed file').click()
        pill.get_by_role('button',name='Open containing folder').click()
        assert p.evaluate("qa.requests.filter(([c])=>c==='conversion_open_result').map(([,v])=>v)")==[{'token':token,'action':'open'},{'token':token,'action':'reveal'}]
        p.clock.fast_forward(7500)
        expect(pill).to_be_visible()
        if p.viewport_size['width']==960:
            # Win32 may stop sending WebView pointer messages immediately after
            # toggling click-through. The physical leave edge alone resumes the timer.
            assert pill.evaluate("n=>n.matches(':hover')")
            emit(p,'shell:hover',dict(inside=False))
        else:p.mouse.move(1,p.viewport_size['height']-1)
    if outcome=='floor' and kind=='wheel':
        # No synthetic DOM enter or leave: native hit-testing still pauses and resumes.
        emit(p,'shell:hover',dict(inside=True));p.clock.fast_forward(7500);expect(pill).to_be_visible()
        emit(p,'shell:hover',dict(inside=False))
    p.clock.fast_forward(timeout-1200-750)
    expect(pill).to_be_visible()
    p.clock.fast_forward(1000)
    expect(host).to_be_hidden(timeout=2500)
    expect(p.locator('.sc-inline,.sc-panel')).to_have_count(0)
    if kind=='bar':expect(p.locator('#island')).to_have_attribute('data-s','idle')
    else:expect(p.locator('#orb')).to_be_visible()
    print('PASS',p.viewport_size,shape if kind=='bar' else 'dock',outcome,flush=True)


def interrupts(p,url,kind):
    # The scanner cannot publish a file. Cancel it, deliver its late estimate, and
    # immediately try a second drop. Simulate an encoder refusing to start.
    p.clock.install();host=s11.shell.stage(p,url,kind);token='7100'
    s11.drop(p,host,kind,token)
    emit(p,'conversion:progress',dict(token=token,compression=True,status='working',message='Scanning file…',target_bytes=None))
    pill=host.locator('.sc-inline');pill.get_by_role('button',name='Cancel').click()
    expect(pill).to_have_attribute('data-outcome','cancelled')
    emit(p,'compression:estimate',dict(s11.EST,token=token,resumed=True))
    assert p.get_by_role('dialog').count()==0
    assert not p.evaluate("qa.calls.includes('compression_start')")
    p.mouse.move(1,p.viewport_size['height']-1);p.clock.fast_forward(3600);expect(host).to_be_hidden()
    token='7101';s11.drop(p,host,kind,token);emit(p,'compression:estimate',dict(s11.EST,token=token))
    d=p.get_by_role('dialog');p.evaluate('qa.rejectCompress=true');d.get_by_role('button',name='Compress',exact=True).click()
    expect(pill).to_have_attribute('data-outcome','error');expect(pill).to_contain_text('Another conversion')
    assert not p.get_by_role('dialog').count()
    assert p.evaluate("qa.requests.some(([c,p])=>c==='conversion_cancel' && p.token==='7101')")
    p.mouse.move(1,p.viewport_size['height']-1);p.clock.fast_forward(5100);expect(host).to_be_hidden()
    print('PASS',p.viewport_size,kind,'scan cancel, stale estimate rejected, busy start releases unused ticket',flush=True)


def animated_exit(p,url,kind):
    host=s11.shell.stage(p,url,kind)
    p.evaluate("qa.publish({bar_open_trigger:'click',bar_pin_open:false,reduce_motion_mode:'off',bar_anim_speed:'standard',wheel_anim_speed:'normal',motion_profile:'fluid'})")
    token='8842';emit(p,'compression:estimate',dict(s11.EST,token=token,resumed=True))
    d=p.get_by_role('dialog');d.get_by_role('button',name='Compress',exact=True).click()
    pill=host.locator('.sc-inline');expect(pill).to_be_visible()
    p.mouse.move(1,p.viewport_size['height']-1)
    emit(p,'conversion:progress',dict(token=token,compression=True,status='saved',outcome='success',source_bytes=4_000_000,output_bytes=1_900_000,target_bytes=2_000_000))
    # Observe the actual animation on the painted shell in real time. In the
    # Dock the banner must stay attached until its reverse transition finishes;
    # on the Bar, #island snaps layout once and runs a GPU-composited transform exit.
    if kind=='wheel':
        pill.evaluate("""n=>{window.exitTrace=[];for(const event of ['transitionrun','transitionend']){
          n.addEventListener(event,e=>{if(e.target===n&&e.propertyName==='width'&&n.dataset.closing==='true')
            exitTrace.push({event,elapsed:e.elapsedTime,visible:n.isConnected&&!n.closest('[hidden]'),width:n.getBoundingClientRect().width})});
        }}""")
        expect(host).to_be_hidden(timeout=7000)
        s11.s9.baseline.wait_js(p,"exitTrace.some(x=>x.event==='transitionend')",timeout=3000)
        trace=p.evaluate('exitTrace')
        assert trace[0]['event']=='transitionrun' and trace[-1]['elapsed']>0,trace
        assert trace[-1]['visible'] and trace[-1]['width']<trace[0]['width'],trace
        print('PASS',p.viewport_size,kind,'real CSS auto-close transition',trace[-1]['elapsed'],flush=True)
    else:
        open_width=p.locator('#island').evaluate('n=>n.offsetWidth')
        expect(host).to_be_hidden(timeout=7000)
        expect(p.locator('#island')).to_have_attribute('data-s','idle')
        info=p.locator('#island').evaluate("n=>({visible:n.isConnected&&!n.closest('[hidden]'),width:n.offsetWidth,animCount:n.getAnimations().length})")
        assert info['visible'] and info['width']<open_width,(open_width,info)
        print('PASS',p.viewport_size,kind,'real GPU-composited auto-close',info,flush=True)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--chromium');parser.add_argument('--dist',type=Path);parser.add_argument('--screenshots',type=Path)
    args=parser.parse_args();base=s11.s9.baseline
    if args.dist:base.DIST=args.dist.resolve()
    server=base.make_server();thread=Thread(target=server.serve_forever,daemon=True);thread.start()
    try:
        with sync_playwright() as pw:
            br=pw.chromium.launch(executable_path=args.chromium);url=f'http://127.0.0.1:{server.server_port}'
            for w,h in base.SIZES:
                shots=args.screenshots/f'{w}x{h}' if args.screenshots else None
                if shots:shots.mkdir(exist_ok=True,parents=True)
                for k in ('bar','wheel'):
                    for i in range(len(scenarios)+2):
                        ctx=br.new_context(viewport={'width':w,'height':h});ctx.add_init_script(s11.SHELL.replace("case 'compression_start':return;", "case 'compression_start':if(qa.rejectCompress)throw Error('Another conversion is running.');return;"))
                        p=ctx.new_page();errors=[]
                        p.on('pageerror',lambda e: errors.append(str(e)))
                        p.on('console',lambda m:errors.append(m.text) if m.type in ('warning','error') else None)
                        try:
                            if i<len(scenarios):scenario(p,url,k,i,shots)
                            elif i==len(scenarios):interrupts(p,url,k)
                            else:animated_exit(p,url,k)
                            assert not errors and not p.evaluate('qa.csp'),(errors,p.evaluate('qa.csp'))
                        finally:ctx.close()
            br.close()
    finally:server.shutdown();server.server_close();thread.join()
    print('28 Step 12 inline compression scenarios passed under production CSP.')


if __name__=='__main__':main()
