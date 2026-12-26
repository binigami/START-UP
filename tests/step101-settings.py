"""Production Settings smoke tests with a simulated native transport; never downloads or installs software."""
import argparse
import importlib.util
from pathlib import Path
from threading import Thread
from playwright.sync_api import expect, sync_playwright
HERE=Path(__file__).resolve().parent
spec=importlib.util.spec_from_file_location("step10",HERE/"step10-browser.py")
s10=importlib.util.module_from_spec(spec);spec.loader.exec_module(s10)
s9=s10.step9
MOCK=s10.BRIDGE.replace("(() => {","(() => { if (!/^https?:$/.test(location.protocol)) return;",1).replace("const qa = window.qa = {state,",r"""
Object.assign(state,{wheel_safe_padding_px:8,dock_match_bar_theme:false,performance_tier:'auto',...JSON.parse(sessionStorage.getItem('test-prefs')||'{}')});
const emptyEngine=()=>({path:null,version:null,bytes:0,managed:false});
const ms={directory:'C:/Temp/Engines',winget:true,media:emptyEngine(),document:emptyEngine(),progress:null};
const file=q.has('missing')?{id:'one',engine:'ffmpeg',target:'mp3',source_name:'Movie 1.mp4',count:1,auto_popup:true}:null;
const qa = window.qa = {state, route:q.has('missing')?'ffmpeg':q.get('route'), ms,file,runs:0,snapshots:0,
  stream(stage,more={}){ms.progress={engine:'ffmpeg',stage,downloaded:4194304,total:8388608,speed:1048576,eta:4,message:'Fixture stage '+stage,...more};this.emit('engine:progress',ms.progress)},
""").replace("case 'shell_drag': return;",r"""
case 'shell_drag': return;
case 'studio_take_route': {const r=qa.route;qa.route=null;
 if(qa.holdRoute){qa.holdRoute=false;await new Promise(res=>qa.releaseRoute=res)}return r;}
case 'engine_status':return structuredClone(ms);
case 'performance_tier':return {tier:state.performance_tier==='auto'?'standard':state.performance_tier,interval_ms:1000};
case 'performance_snapshot':qa.snapshots++;return {tier:'standard',interval_ms:1000,cpu_pct:22.5,ram_pct:50,ram_used:4294967296,ram_total:8589934592,gpu_pct:null,net_down_bps:1024,net_up_bps:500,process_tree_bytes:41943040,host_bytes:10485760,webview_bytes:31457280,other_child_bytes:0,studio_active:true,scope:'Private working set. Fixture.'};
case 'performance_pause':return;
case 'engine_pick_directory':ms.directory='D:/Desktop Engines';return structuredClone(ms);
case 'conversion_pending':return qa.file;
case 'conversion_pending_action':qa.file=null;qa.emit('conversion:pending',null);return;
case 'conversion_sample':return 'C:/Temp/sample.'+args.format;
case 'engine_action':{
 const {engine:k,action:a}=args;
 if(a==='official')return;
 if(a==='uninstall'){ms.media=emptyEngine();qa.stream('ready',{message:'Removed'});return;}
 if(a==='cancel'){qa.stream('cancelled');qa.finish?.();return;}
 if(qa.failNext){qa.failNext=false;qa.stream('error',{message:'Checksum mismatch'});throw Error('Checksum mismatch');}
 if(a==='install'||a==='update'){qa.stream('downloading');await new Promise(res=>qa.finish=res);
   if(ms.progress.stage==='cancelled')return;
   ms.media={path:'D:/Desktop Engines/ffmpeg/ffmpeg.exe',version:'8.x',bytes:8388608,managed:true};qa.stream('ready');
   if(qa.file&&state.conversion_auto_resume!==false){qa.file=null;qa.runs++;qa.emit('conversion:pending',null);}
 }return;
}
case 'wheel_pick_custom':return 'C:/selected/app.exe';
""").replace("qa.writes.push(structuredClone(args.patch));","sessionStorage.setItem('test-prefs',JSON.stringify({...JSON.parse(sessionStorage.getItem('test-prefs')||'{}'),...args.patch}));qa.writes.push(structuredClone(args.patch));")

def open_conversion(page,url):
 s9.ready(page,url,"settings.html?shell")
 s9.tab(page,"Features");page.get_by_role("button",name="Conversion",exact=False).first.click()
 expect(page.get_by_role("region",name="Engine Manager")).to_be_visible()

def capture(page,d,n):
 s10.check_document_fit(page)
 if d:page.screenshot(path=str(d/(n+'.png')),animations="disabled")

def presets(page,url,shots):
 s9.ready(page,url,"settings.html?shell")
 for tab,attr in [('Notch / Island','bar'),('Floating Dock','dock')]:
  s9.tab(page,tab);g=page.get_by_role('radiogroup',name='Quick shell style')
  for v in ['CLR','PIL','SPL','SHF','PRM']:
   g.get_by_role('radio',name=v).click();expect(page.locator('.gallery')).to_have_attribute('data-'+attr+'preset',v.lower())
  if attr=='bar':
   for v in ['Off','300 ms','500 ms','1 s']:page.get_by_role('radiogroup',name='Surface crossfade').get_by_role('radio',name=v,exact=True).click()
   hud=page.get_by_role('switch',name='Live Stats HUD');hud.click();expect(hud).to_have_attribute('aria-checked','true')
   page.get_by_role('radiogroup',name='HUD format').get_by_role('radio',name='Detailed').click()
  g.scroll_into_view_if_needed();capture(page,shots,'styles-'+attr)
 s9.tab(page,'Radial Wheel');page.get_by_role('button',name='Trigger & movement',exact=False).click()
 page.get_by_role('radiogroup',name='Wheel motion preset').get_by_role('radio',name='Relaxed').click()
 slider=page.get_by_role('slider',name='Safe-edge padding');slider.focus();slider.press('End')
 s9.baseline.wait_js(page,'qa.writes.some(s=>s.wheel_safe_padding_px===32)')
 s9.tab(page,'Motion & System')
 autostart=page.get_by_role('switch',name='Start with Windows')
 expect(autostart).to_have_attribute('aria-checked','false')
 autostart.click();expect(autostart).to_have_attribute('aria-checked','true')
 s9.baseline.wait_js(page,'qa.writes.some(s=>s.start_with_windows===true)')
 autostart.click();expect(autostart).to_have_attribute('aria-checked','false')
 g=page.get_by_role('radiogroup',name='Adaptive performance tier')
 for v in ['MODERN','STD','LEGACY','AUTO']:g.get_by_role('radio',name=v,exact=True).click()
 page.get_by_role('switch',name='Destroy Settings WebView on close').click()
 page.reload();s9.baseline.wait_js(page,'qa.reads>0')
 s9.tab(page,'Floating Dock');expect(page.locator('.gallery')).to_have_attribute('data-dockpreset','prm')

def engines(page,url,shots):
 open_conversion(page,url);manager=page.get_by_role("region",name="Engine Manager");card=manager.locator('#engine-ffmpeg')
 expect(card).to_contain_text('Needs Media Engine')
 assert not page.evaluate("qa.calls.includes('engine_action')")
 for label in ['ffmpeg','soffice']:
  manager.locator('#engine-'+label).get_by_role('button',name='Manual Install on Website').click()
  expect(manager).to_contain_text('Opened the engine setup guide')
 assert page.evaluate("qa.ms.media.path===null && qa.ms.document.path===null")
 manager.get_by_role('button',name='Change Folder…').click();expect(manager).to_contain_text('D:/Desktop Engines')
 card.get_by_role('button',name='Install Engine').click();expect(card.get_by_role('progressbar')).to_have_attribute('value','50')
 capture(page,shots,'engine-progress')
 card.get_by_role('button',name='Cancel installation').click();expect(card).to_contain_text('Cancelled')
 page.evaluate('qa.failNext=true');card.get_by_role('button',name='Install Engine').click();expect(card.get_by_role('alert')).to_contain_text('Checksum mismatch')
 card.get_by_role('button',name='Retry').click();page.evaluate('qa.finish()');expect(card).to_contain_text('ffmpeg.exe')
 card.get_by_role('button',name='Uninstall / Free Space').click();card.get_by_role('button',name='Confirm uninstall').click();expect(card).to_contain_text('Needs Media Engine')
 manager.get_by_role('radiogroup',name='Format visibility').get_by_role('radio',name='Ready only').click()
 for k in ['PNG','PDF']:
  page.get_by_role('button',name='Make sample '+k).click();expect(page.locator('.s101-samples')).to_contain_text('sample.'+k.lower())
 capture(page,shots,'samples')

def cold_queue(page,url,shots):
 page.goto(url+'/settings.html?shell&missing');card=page.locator('#engine-ffmpeg');expect(card).to_be_focused();expect(page.locator('.s101-queue')).to_contain_text('Movie 1.mp4')
 capture(page,shots,'drop-needs-media')
 card.get_by_role('button',name='Install Engine').click();s9.baseline.wait_js(page,"qa.ms.progress?.stage==='downloading'");page.evaluate('qa.finish()')
 expect(page.locator('.s101-queue')).to_have_count(0);assert page.evaluate('qa.runs')==1
 page.evaluate("""()=>{qa.file={id:'two',source_name:'New.mp4',target:'mp3',engine:'ffmpeg',count:1};qa.emit('conversion:pending',qa.file)}""")
 page.get_by_role('button',name='Not Now').click();expect(page.locator('.s101-queue')).to_have_count(0);assert page.evaluate('qa.runs')==1

def deep_links(page,url,shots):
 page.goto(url+'/settings.html?shell&route=engines')
 expect(page.locator('#engine-engines')).to_be_focused()
 assert not page.evaluate("qa.calls.includes('engine_action')")
 # A native notification wakes the consumer; only the route taken via IPC
 # is authoritative. Hold the first response while a newer route is queued.
 page.evaluate("""()=>{qa.holdRoute=true;qa.route='ffmpeg';qa.emit('studio:navigate','engines')}""")
 s9.baseline.wait_js(page,'typeof qa.releaseRoute==="function"')
 page.evaluate("""()=>{qa.route='soffice';qa.emit('studio:navigate','ffmpeg');qa.releaseRoute()}""")
 expect(page.locator('#engine-soffice')).to_be_focused()
 assert not page.evaluate("qa.calls.includes('engine_action')")
 # Unknown native route is ignored rather than causing a navigation/install.
 page.evaluate("""()=>{qa.route='--install';qa.emit('studio:navigate','--install')}""")
 s9.baseline.wait_js(page,'qa.route===null')
 expect(page.locator('#engine-soffice')).to_be_focused()
 capture(page,shots,'deep-link-libreoffice')

def proof(page,url,shots):
 s9.ready(page,url,'settings.html?shell');assert page.evaluate('qa.snapshots')==0
 s9.tab(page,'About');copy=page.get_by_role('button',name='Copy Benchmark Card');expect(copy).to_be_enabled()
 copy.click();assert '40 MiB' in page.evaluate('navigator.clipboard.readText()')
 expect(page.locator('.s101-footprint')).to_contain_text('22.5%')
 capture(page,shots,'about-footprint')
 page.evaluate("qa.emit('studio:visibility',false)");s9.baseline.wait_js(page,"qa.calls.includes('performance_pause')");n=page.evaluate('qa.snapshots');page.wait_for_timeout(1150);assert page.evaluate('qa.snapshots')==n
 page.evaluate("qa.emit('studio:visibility',true)");s9.baseline.wait_js(page,'qa.snapshots>'+str(n))
 s9.tab(page,'Features');page.wait_for_timeout(250);n=page.evaluate('qa.snapshots');page.wait_for_timeout(1150);assert page.evaluate('qa.snapshots')==n

def reopen(page,url,shots):
 for _ in range(10):
  s9.ready(page,url,'settings.html?shell')
  s9.baseline.wait_js(page,'qa.listeners()===1')
  assert page.evaluate('qa.snapshots')==0
  page.goto('about:blank')
 s9.ready(page,url,'settings.html?shell')

def main():
 ap=argparse.ArgumentParser(description=__doc__);ap.add_argument('--chromium');ap.add_argument('--screenshots',type=Path);op=ap.parse_args()
 srv=s9.baseline.make_server();th=Thread(target=srv.serve_forever,daemon=True);th.start();url=f'http://127.0.0.1:{srv.server_port}'
 count=0
 try:
  with sync_playwright() as pw:
   browser=pw.chromium.launch(executable_path=op.chromium)
   for w,h in s9.baseline.SIZES:
    d=op.screenshots/f'{w}x{h}' if op.screenshots else None
    if d:d.mkdir(parents=True,exist_ok=True)
    for case in (presets,engines,cold_queue,deep_links,proof,reopen):
     ctx=browser.new_context(viewport={'width':w,'height':h},permissions=['clipboard-read','clipboard-write'])
     ctx.add_init_script(MOCK);p=ctx.new_page();errors=[]
     p.on('console',lambda m:errors.append(m.text) if m.type=='error' else None)
     p.on('pageerror',lambda e:errors.append(str(e)))
     p.on('request',lambda r:errors.append('Unexpected network: '+r.url) if not r.url.startswith(url+'/') else None)
     try:
      case(p,url,d)
      assert not errors,errors
      assert not p.evaluate('qa.csp'),p.evaluate('qa.csp')
      s10.check_document_fit(p);count+=1;print('PASS',w,h,case.__name__,flush=True)
     finally:ctx.close()
   browser.close()
 finally:srv.shutdown();srv.server_close();th.join()
 print(count,'Settings scenario groups passed; zero unexpected console or CSP errors.')
if __name__=='__main__':main()
