"""Use built assets, production headers, and the Step 12 native transport fixture."""
from pathlib import Path
from threading import Thread
import argparse
import importlib.util
from playwright.sync_api import expect, sync_playwright

here = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("desktop", here / "step11-compression-ui.py")
desktop = importlib.util.module_from_spec(spec)
spec.loader.exec_module(desktop)
s9, emit = desktop.s9, desktop.emit
s9.baseline.DIST = here.parent / "dist"
server = s9.baseline.make_server()
Thread(target=server.serve_forever, daemon=True).start()
url = "http://127.0.0.1:" + str(server.server_port)
mock = """
window.files=Array.from({length:8},(_,i)=>({id:String(i),name:'Photo '+i+'.png',image:true,origin:'dropped'}));
window.clips=['image','link','file','text','text','text','text','text'].map((kind,i)=>({kind,name:['Screenshot','https://example.org','slides.pptx','Sample note'][i]||'Note '+i,id:String(i)}));
window.ops=[];
const base=window.__TAURI__.core.invoke;
window.__TAURI__.core.invoke=async(cmd,args={})=>{
 ops.push([cmd,args]);
 if(cmd==='downloads_action')return args.action==='list'?{connected:true,files:[{name:'report.pdf',token:'recent-1',modified_ms:123,size_bytes:512}]}:null;
 if(cmd==='media_finish'){qa.publish({media_surface_finish:args.finish});return}
 if(cmd==='media_action'){
 if(args.command.action==='shuffle')throw Error("Player doesn't support shuffle");
 if(args.command.action==='loop'){qa.emit('media:state',{sessions:[{...track,repeat:'one'}],selected:1});qa.emit('media:error','Smart loop active')}
 return;
 }
 if(cmd==='shelf_action'||cmd==='clipboard_action'){
 const shelf=cmd==='shelf_action',list=shelf?files:clips,id=shelf?args.ids[0]:args.id;
 const item=list.find(i=>i.id===id);
 switch(args.action){
 case 'list':return structuredClone(list);
 case 'thumb':return 'data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///ywAAAAAAQABAAACAUwAOw==';
 case 'pin':item.pinned=!item.pinned;list.sort((a,b)=>Number(!!b.pinned)-Number(!!a.pinned));break;
 case 'bookmark':item.bookmark=!item.bookmark;break;
 case 'remove':list.splice(list.indexOf(item),1);break;
 case 'confirmed_remove':list.splice(list.indexOf(item),1);break;
 case 'clean_missing':for(let i=list.length-1;i>=0;i--)if(list[i].missing)list.splice(i,1);break;
 case 'confirmed_clear_all':list.length=0;break;
 case 'keep_managed':
 case 'confirmed_clear':
 for(let i=list.length-1;i>=0;i--){const r=list[i];if(r.missing||(!r.pinned&&!r.bookmark&&(!r.managed||args.action==='confirmed_clear')))list.splice(i,1)}
 break;
 case 'clear_all':list.length=0;break;
 case 'merge':list.unshift({id:'pdf',name:'Merged images.pdf'});break;
 }
 return;
 }
 if(cmd==='conversion_drop'&&args.target==='shelf'){qa.emit('shelf:changed',{id:'0',origin:'dropped'});return}
 return base(cmd,args);
};
window.track={source:'Spotify',id:1,title:'Velvet Horizon',artist:'Starlight Ensemble',duration_ms:127000,position_ms:101000,repeat:'off',shuffle:'off',playing:true};
"""
slots = [dict(id=k,label=k.title(),icon='circle',enabled=True,kind=k) for k in ['media','shelf','clipboard','more','settings','placeholder']]
args = argparse.ArgumentParser()
args.add_argument('--shots',type=Path)
args.add_argument('--only')
opts = args.parse_args()
def shot(p,name):
    if opts.shots:
        opts.shots.mkdir(parents=True,exist_ok=True)
        p.screenshot(path=opts.shots / (name+'.png'))

def ready(p,kind):
    s9.ready(p,url,('dock' if kind=='dock' else 'index')+'.html?shell')
    p.evaluate("""slots=>qa.publish({bar_enabled:true,dock_enabled:true,shelf_show_thumbnails:true,bar_slots:slots,wheel_slots:slots,media_enabled:true,
      shelf_enabled:true,shelf_auto_open_on_output:true,shelf_auto_close_ms:2500,clipboard_enabled:true,
      telemetry_enabled:true,telemetry_cpu:true,bar_expanded_height:172,bar_expanded_width:430,
      wheel_anim_speed:'instant',reduce_motion_mode:'on',bar_pin_open:false,auto_collapse_delay_ms:6000})""",slots)
    p.evaluate("qa.emit('media:state',{selected:1,sessions:[track]})")

def click(p,name):
    p.get_by_role('button',name=name,exact=True).first.click()

def media(p):
    ready(p,'bar')
    expect(p.locator('.mh-mini .mh-eq i')).to_have_count(5)
    shot(p,'pill')
    emit(p,'media:toggle','bar')
    expect(p.locator('.mh-line rect')).to_be_visible()
    for finish in ['liquid','frosted','adaptive']:
        p.locator('.mh-palette').click()
        p.locator('.mh-pop button').filter(has_text=finish).click()
        expect(p.locator('.mh-panel')).to_have_attribute('data-finish',finish)
        assert p.locator('.mh-panel').bounding_box()['x']==p.locator('#island').bounding_box()['x']
        shot(p,finish)
    p.locator('.mh-loop').click()
    expect(p.locator('.mh-loop')).to_have_attribute('data-on','true')
    expect(p.locator('.mh-error')).to_contain_text('Smart loop active')
    expect(p.locator('.mh-shuffle')).to_have_count(0)
    p.locator('.mh-output').click()
    expect(p.locator('.mh-list')).to_be_visible()
    click(p,'‹ Back')

def dock(p):
    ready(p,'dock')
    p.locator('#orb').evaluate('n=>n.click()')
    host=p.locator('#dock-wheel')
    expect(host).to_have_attribute('data-phase','open')
    for k in ['media','shelf','clipboard']:
        host.locator('[data-slot-id='+k+']').evaluate("n=>n.dispatchEvent(new MouseEvent('click',{bubbles:true}))")
        hub=host.locator('.mh-hub:visible')
        expect(hub).to_be_visible()
        assert not any(x in host.inner_text() for x in ['CPU','RAM','GPU'])
        box=host.bounding_box()
        def point(x,y):
            p.mouse.click(box['x']+x*box['width'],box['y']+y*box['height'])
        if k=='media':
            expect(host.locator('.mh-shuffle')).to_have_count(0)
            expect(host.locator('.mh-sector')).to_have_count(7)
            point(.77,.77)
            expect(host.locator('.mh-loop')).to_have_attribute('data-on','true')
            expect(host.locator('.mh-error')).to_contain_text('Smart loop active')
            point(.23,.23)
            expect(hub).to_contain_text('No outputs')
            point(.5,.5)
            expect(host.locator('.mh-ring')).to_be_visible()
        else:
            hub.dispatch_event('wheel',dict(deltaY=90))
            expect(hub).to_contain_text('Page 2 / 2')
            if k=='shelf':
                click(p,'Merge PDF')
                expect(host.locator('.dt')).to_have_attribute('data-view','merge')
                point(.5,.5)
                expect(host.locator('.dt')).to_have_attribute('data-view','shelf')
        shot(p,k+'-wheel')
        point(.5,.5)
        expect(host.locator('.s9-wheel-art')).to_be_visible()

def return_from_drop(p):
    ready(p,'dock')
    host=p.locator('#dock-conversion')
    desktop.drop(p,host,'wheel','9876')
    emit(p,'compression:estimate',dict(desktop.EST,token='9876',name='slides.pptx'))
    dialog=p.get_by_role('dialog',name='Safe-window compression')
    click(dialog,'‹ Back')
    expect(p.locator('#dock-wheel')).to_have_attribute('data-phase','open')
    expect(dialog).to_have_count(0)
    data=dict(token='9877',count=1,x=0,y=0,phase='enter',targets=[dict(id='shelf',label='Shelf',enabled=True,placeholder=False)])
    emit(p,'conversion:drag',data)
    expect(host.locator('.s9-wheel')).to_have_attribute('data-phase','open')
    rect=host.locator('.s9-wheel').bounding_box()
    p.mouse.click(rect['x']+rect['width']/2,rect['y']+rect['height']/2)
    expect(host).to_be_hidden()
    expect(p.locator('#dock-wheel')).to_have_attribute('data-phase','open')

def shelf(p):
    dialogs=[]
    p.on('dialog',lambda d:(dialogs.append(d.type),d.dismiss()))
    ready(p,'bar')
    event=dict(token='981',count=2,x=0,y=0,targets=[dict(id='shelf',label='Shelf',enabled=True,placeholder=False)])
    emit(p,'conversion:drag',dict(event,phase='enter'))
    b=p.locator('[data-target=shelf]')
    expect(b).to_be_visible()
    p.wait_for_timeout(300)
    box=b.bounding_box()
    emit(p,'conversion:drag',dict(event,phase='drop',x=box['x']+box['width']/2,y=box['y']+box['height']/2))
    items=p.locator('.dt-item')
    expect(items).to_have_count(8)
    tabs=p.locator('.dt-tabs')
    assert not p.evaluate("ops.some(([cmd])=>cmd==='downloads_action')")
    click(tabs,'Downloads')
    expect(items).to_have_count(1)
    expect(items.first).to_contain_text('report.pdf')
    for action in ['Stage to Shelf','Send to Phone','Reveal in Explorer']:
        click(items.first,action)
    click(p.locator('.dt-foot'),'Refresh')
    assert p.evaluate("ops.filter(([cmd])=>cmd==='downloads_action').map(([,a])=>a.action)") == ['list','stage','phone','reveal','list']
    click(tabs,'Shelf')
    expect(items).to_have_count(8)
    click(items.nth(2),'Pin')
    expect(items.first).to_have_attribute('data-id','2')
    click(items.first,'Bookmark')
    click(p,'Bookmarks')
    expect(items).to_have_count(1)
    click(p,'All')
    expect(items.first.locator('img')).to_be_visible()
    reads = "ops.filter(([k,a])=>k==='shelf_action'&&a.action==='thumb'&&a.ids[0]==='2').length"
    before = p.evaluate(reads)
    p.evaluate("files[0].bytes=4096;qa.emit('shelf:changed',null)")
    s9.baseline.wait_js(p, f"{reads}==={before+1}")
    shot(p,'shelf')
    expect(items.first.locator('small')).to_have_count(0)
    p.evaluate("files[0].managed=true;qa.emit('shelf:changed',null)")
    expect(items.first.locator('.dt-phone-badge')).to_have_attribute('title','Phone copy (managed)')
    expect(items.first).not_to_contain_text('Phone copy (managed)')
    click(items.first,'Remove from Shelf')
    expect(p.get_by_text('Save Copy…', exact=True)).to_be_visible()
    click(p.locator('.dt-confirm'),'Cancel')
    expect(items).to_have_count(8)
    click(p.locator('.dt-foot'),'Merge into PDF')
    expect(p.locator('.dt-tile img').first).to_be_visible()
    p.evaluate("window.originalTile=document.querySelector('.dt-tile img')")
    click(p,'Select All')
    expect(p.locator('.dt-number')).to_have_count(8)
    click(p,'Deselect All')
    tiles=p.locator('.dt-tile')
    for i in [2,0,1,0]:
        tiles.nth(i).click()
    expect(tiles.nth(2)).to_contain_text('1')
    expect(tiles.nth(1)).to_contain_text('2')
    expect(p.locator('.dt-tile[aria-pressed=true][data-selected=true]')).to_have_count(2)
    assert p.evaluate("originalTile===document.querySelector('.dt-tile img')")
    assert p.evaluate(reads) == before+1
    shot(p,'merge')
    click(p,'Merge into PDF (2)')
    expect(items).to_have_count(9)
    assert p.evaluate("ops.find(([k,a])=>a.action==='merge')[1].ids")==['1','0']
    expect(p.locator('.dt-media-grid .dt-item')).to_have_count(8)
    p.locator('.dt-items').evaluate('e=>e.scrollTop=e.scrollHeight')
    assert p.evaluate("document.querySelector('.dt-items > .dt-item').getBoundingClientRect().bottom<=document.querySelector('.dt-foot').getBoundingClientRect().top")
    click(p.locator('.dt-items > .dt-item'),'Remove from Shelf')
    expect(items).to_have_count(8)
    click(p,'Clear All')
    expect(p.locator('.dt-confirm')).to_be_visible()
    click(p,'Cancel')
    p.evaluate("files[0].pinned=files[0].bookmark=false;files.push({id:'gone',name:'missing.txt',missing:true});qa.emit('shelf:changed',null)")
    expect(items).to_have_count(9)
    click(p,'Clear All')
    click(p,'Keep Phone Copies')
    expect(items).to_have_count(1)
    expect(items.locator('.dt-phone-badge')).to_be_visible()
    click(p,'Clear All')
    click(p.locator('.dt-confirm'),'Clear All')
    expect(items).to_have_count(0)
    p.evaluate("files.push({id:'p',name:'pinned.txt',pinned:true},{id:'m',name:'missing.txt',missing:true});qa.emit('shelf:changed',null)")
    click(p,'Clean Missing')
    expect(items).to_have_count(1)
    click(p,'Clear All')
    expect(p.locator('.dt-confirm')).to_contain_text('pinned items kept')
    click(p,'Clear Including Pinned')
    expect(items).to_have_count(0)
    assert not dialogs

def clipboard(p):
    ready(p,'bar')
    emit(p,'media:toggle','bar')
    click(p,'Clipboard')
    items=p.locator('.dt-item')
    expect(items).to_have_count(8)
    p.evaluate("clips[5].name='+92 300-1234567';qa.emit('clipboard:changed',null)")
    for label in ['Call on Phone','WhatsApp','Open on Phone']:
        click(p,label)
    assert p.evaluate("['dial','whatsapp','open_on_phone'].every(a=>ops.some(([k,v])=>k==='clipboard_action'&&v.action===a))")
    click(p,'Images')
    expect(items).to_contain_text('Screenshot')
    click(p,'Copy')
    click(p,'Links')
    expect(items).to_contain_text('LINK')
    click(p,'Pin')
    click(p,'Pinned')
    expect(items).to_have_count(1)
    click(p,'All')
    p.locator('.dt-search').fill('Sample')
    expect(items).to_have_count(1)
    click(p,'Copy')
    assert p.evaluate("ops.filter(([k,a])=>k==='clipboard_action'&&a.action==='copy').map(([,a])=>a.id)")==['0','3']
    p.locator('.dt-search').fill('')
    shot(p,'clipboard')
    click(p,'Clear All')
    click(p,'Clear all items')
    expect(items).to_have_count(0)
    assert p.evaluate('files.length')==8

def office(p,ext):
    ready(p,'bar')
    host=p.locator('#bar-conversion')
    token='1234'
    desktop.drop(p,host,'bar',token)
    emit(p,'compression:estimate',dict(desktop.EST,token=token,name='sample.'+ext))
    dialog=p.get_by_role('dialog',name='Safe-window compression')
    expect(dialog.get_by_role('slider')).to_be_visible()
    click(dialog,'Compress')
    emit(p,'conversion:progress',dict(token=token,status='working',message='Optimizing Office images',percent=65))
    expect(host.locator('.sc-inline')).to_contain_text('65%')
    emit(p,'conversion:progress',dict(token=token,status='saved',message='Saved',output_bytes=2100000,source_bytes=5100000))
    emit(p,'shelf:changed',dict(origin='compressed',id='0',before=5100000,bytes=2100000))
    expect(p.locator('.dt-notice')).to_contain_text('5.1 MB')
    tile=p.locator('.dt-item[data-highlight=true]')
    expect(tile).to_be_visible()
    tile.hover()
    p.wait_for_timeout(2700)
    expect(tile).to_be_visible()
    p.mouse.move(1,400)
    p.wait_for_timeout(1900)
    expect(tile).to_be_visible()
    expect(tile).to_be_hidden(timeout=1500)

def settings(p):
    s9.ready(p,url,'settings.html?shell')
    s9.tab(p,'Features')
    for name in ['Shelf','Clipboard','Media']:
        p.locator('.cv-feature-row').filter(has_text=name).first.click()
        expect(p.locator('.mf')).to_be_visible()
        s9.assert_layout(p)
        if name=='Media':
            expect(p.locator('.mf label select').first).to_be_visible()
        click(p,'‹ Features')

try:
    with sync_playwright() as pw:
        browser=pw.chromium.launch()
        for width,height in [(960,650),(820,540)]:
            for name,fn in [('media',media),('dock',dock),('return',return_from_drop),('shelf',shelf),('clipboard',clipboard),('docx',lambda p:office(p,'docx')),('pptx',lambda p:office(p,'pptx')),('settings',settings)]:
                if opts.only and name not in opts.only.split(','):continue
                ctx=browser.new_context(viewport=dict(width=width,height=height))
                ctx.add_init_script((desktop.STUDIO if name=='settings' else desktop.SHELL)+mock)
                p=ctx.new_page()
                errors=[]
                p.on('pageerror',lambda e:errors.append(e.stack))
                p.on('console',lambda m:errors.append(m.text) if m.type=='error' else None)
                p.set_default_timeout(4000)
                try:
                    fn(p)
                    assert not errors and not p.evaluate('qa.csp'),(errors,p.evaluate('qa.csp'))
                    print('PASS',width,name,flush=True)
                except Exception:
                    print('FAIL',name,errors,flush=True)
                    shot(p,'failure')
                    raise
                finally:
                    ctx.close()
        browser.close()
finally:
    server.shutdown()
