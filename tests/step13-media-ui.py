"""Exercise production assets and CSP with simulated Windows events."""
import importlib.util
from pathlib import Path
from threading import Thread
from playwright.sync_api import sync_playwright, expect

spec = importlib.util.spec_from_file_location('bridge', Path(__file__).with_name('step11-compression-ui.py'))
bridge = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bridge)
s9 = bridge.s9
s9.baseline.DIST = Path(__file__).resolve().parents[1] / 'dist'
server = s9.baseline.make_server()
Thread(target=server.serve_forever, daemon=True).start()
url = f'http://127.0.0.1:{server.server_port}'
devices = [dict(id=str(i), icon='speaker', name='Speaker '+str(i), active=i==0) for i in range(8)]
track = dict(id=1, source='Google Chrome', title='موسیقی 🎧' * 60, artist='Studio', playing=True,
             duration_ms=225000, position_ms=84000, repeat='off', shuffle='off')
slot = dict(id='media', label='Media', kind='media', icon='circle', enabled=True)

def check(page, kind):
    settings = kind == 'settings'
    filename = 'settings' if settings else 'dock' if kind=='dock' else 'index'
    response = page.request.get(url+'/'+filename+'.html')
    csp = response.headers['content-security-policy'].split(';')
    assert "script-src 'self'" in map(str.strip,csp) and "img-src 'self' data:" in map(str.strip,csp)
    s9.ready(page, url, filename+'.html?shell')
    if settings:
        s9.tab(page,'Features')
        page.locator('.cv-feature-row').filter(has_text='Media').first.click()
        expect(page.locator('.mf .mh-ring')).to_be_visible()
        for style in ['solid','glow','bars','segmented','wave']:
            page.locator('.mf-styles button').filter(has_text=style).click()
            expect(page.locator('.mf .mh[data-style='+style+']')).to_have_count(2)
        page.locator('.mf .mh-panel .mh-play').click()
        expect(page.locator('.mf .mh-panel .mh-play')).to_have_attribute('title','Play')
        s9.assert_layout(page)
        return
    page.evaluate("""slot=>qa.publish({bar_slots:[slot],wheel_slots:[slot],bar_pin_open:true,
        wheel_anim_speed:'normal',dock_skin:'omnitrix',wheel_omnitrix_green_ring:true})""",slot)
    bridge.emit(page,'media:state',dict(selected=1,sessions=[track,dict(track,id=2,source='Spotify')]))
    bridge.emit(page,'media:outputs',devices)
    if kind=='bar':
        bridge.emit(page,'media:toggle','bar')
        expect(page.locator('.mh-panel')).to_be_visible()
        expect(page.locator('.mh-panel option')).to_have_count(2)
    else:
        page.locator('#orb').evaluate('n=>n.click()')
        expect(page.locator('#dock-wheel')).to_have_attribute('data-phase','open')
        page.locator('#dock-wheel [data-index="0"]').evaluate("n=>n.dispatchEvent(new MouseEvent('click',{bubbles:true}))")
        expect(page.locator('.mh-wheel[data-omni=true]')).to_be_visible()
    for style in ['wave','solid','segmented','glow','bars']:
        page.evaluate('v=>qa.publish({media_progress_style:v})',style)
        expect(page.locator('.mh')).to_have_attribute('data-style',style)
        path=page.locator('.mh-fill')
        expect(path).to_have_attribute('class','mh-fill')
        assert page.locator('.mh-base').get_attribute('d')
        if style=='wave':
            assert path.get_attribute('d')
        if kind=='bar':
            line=page.locator('.mh-line').bounding_box()
            page.locator('.mh-line').click(position={'x':2,'y':line['height']/2})
            expect(page.locator('.mh-time')).to_have_text('0:00 / 3:45')
            page.locator('.mh-output').click()
            expect(page.locator('.mh-switch')).to_have_count(8)
            expect(page.locator('.mh-switch[data-on=true]')).to_have_count(1)
        else:
            box=page.locator('.mh-face').bounding_box()
            page.mouse.click(box['x']+.77*box['width'],box['y']+.5*box['height'])
            assert page.locator('.mh-time').inner_text().startswith(('0:55','0:56','0:57')), page.locator('.mh-time').inner_text()
            page.mouse.click(box['x']+.23*box['width'],box['y']+.23*box['height'])
            expect(page.locator('.mh-switch')).to_have_count(6)
            page.locator('.mh-face').dispatch_event('wheel',dict(deltaY=70))
            expect(page.locator('.mh-hub')).to_contain_text('Page 2 / 2')
        page.keyboard.press('Escape')
        expect(page.locator('.mh-play')).to_be_visible()
    bridge.emit(page,'media:toggle',kind)
    if kind=='dock':
        expect(page.locator('#dock-wheel')).to_have_attribute('data-phase','closed')

try:
    with sync_playwright() as pw:
        browser = pw.chromium.launch()
        for width,height in [(960,650),(820,540)]:
            for kind in ['bar','dock','settings']:
                ctx=browser.new_context(viewport=dict(width=width,height=height), reduced_motion='reduce' if kind=='settings' else 'no-preference')
                ctx.add_init_script((bridge.STUDIO if kind=='settings' else bridge.SHELL).replace("case 'shell_drag':","case 'media_action':return; case 'shell_drag':"))
                page=ctx.new_page()
                errors=[]
                page.on('pageerror',lambda e:errors.append(e.stack))
                page.on('response',lambda r:errors.append(r.url) if r.status>=400 else None)
                page.set_default_timeout(3500)
                try:
                    check(page,kind)
                    assert not errors and not page.evaluate('qa.csp'), (errors,page.evaluate('qa.csp'))
                    print('PASS',width,height,kind,flush=True)
                except Exception:
                    print(kind,errors,page.evaluate('qa.csp'),flush=True)
                    raise
                finally:
                    ctx.close()
        browser.close()
finally:
    server.shutdown()
