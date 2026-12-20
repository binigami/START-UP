"""Physical-frame model: production Dock in a genuine top-level Chrome page whose CSS viewport
resizes via the test browser. The OS desktop origin is modeled separately. This can catch a displaced first DOM
paint, not guarantee the timing of DWM/WebView2 on real Windows.
Run after npm run build: python tests/step101-wheel.py [--chromium PATH].
"""
import argparse
import importlib.util
from pathlib import Path
from time import monotonic
from threading import Thread
from playwright.sync_api import sync_playwright, expect

spec=importlib.util.spec_from_file_location('s9',Path(__file__).with_name('step9-browser.py'))
s9=importlib.util.module_from_spec(spec);spec.loader.exec_module(s9)
EXT = r"""
if(window.__TAURI__&&location.pathname.endsWith("dock.html")){
 const req=window.__TAURI__.core.invoke;
 const width=TEST_WIDTH,height=TEST_HEIGHT;
 const geom=(x,y,w,h)=>({x,y,width:w,height:h,pixel_lock:true});
 const compact=geom(34,34,68,68),host=geom(144,144,288,288);
 const start=[width-46,height-46], origin=[start[0]-34,start[1]-34];
 const expandedOrigin=[width-288,height-288];
 const local=start.map((v,i)=>v-expandedOrigin[i]),push=local.map(v=>144-v);
 const plan={compact,host,start:local,push,screen_center:start,compact_origin:origin,host_origin:expandedOrigin};
 window.wqa={plan,samples:[],native:false,launched:[],origin};
 const apply=async open=>{const b=open?host:compact;await new Promise(ok=>{wqa.resize={width:b.width,height:b.height};wqa.ack=()=>{wqa.resize=null;ok();};});};
 const sample=stage=>{
  const n=document.querySelector('#orb');const b=n.getBoundingClientRect(),f=innerWidth===compact.width?origin:expandedOrigin;
  return {stage,x:f[0]+b.x+b.width/2,y:f[1]+b.y+b.height/2,opacity:+getComputedStyle(n).opacity,visibility:getComputedStyle(n).visibility,phase:document.querySelector('#dock-wheel').dataset.phase};
 };
 window.wqa.sample=sample;
 window.__TAURI__.core.invoke=async function(c,a={}){
  if (c==='wheel_prepare')return plan;
  if(c==='shell_ready'||c==='shell_layout'){await req(c,a);return wqa.native?host:compact;}
  if(c==='shell_menu_state'){
    await req(c,a);
    if(wqa.native===a.open)return a.open?host:compact;
    wqa.samples.push(sample(a.open?'before-expand':'before-shrink'));await apply(a.open);wqa.native=a.open;
    wqa.samples.push(sample(a.open?'after-expand':'after-shrink'));return a.open?{...host,origin_dx:-push[0],origin_dy:-push[1]}:compact;
  }
  if(c==='wheel_launch'){wqa.launched.push(a.slotId);return;}
  if(c==='conversion_drop'){(wqa.drops??=[]).push(a);return;}
  if(c==='conversion_cancel'){(wqa.cancelled??=[]).push(a.token);return;}
  if(c==='telemetry_read'||c==='tier_snapshot')return {};
  return req(c,a);
 };
}
"""
def until(f,condition,timeout=6):
 end=monotonic()+timeout
 while monotonic()<end:
  resize=f.evaluate("window.wqa?.resize")
  if resize:
   f.set_viewport_size(resize)
   f.evaluate("wqa.ack()")
  if f.evaluate(condition): return
  f.wait_for_timeout(10)
 raise AssertionError((condition,f.evaluate("({calls:qa.calls.slice(-15),phase:document.querySelector('#dock-wheel').dataset.phase,requests:wqa.samples.slice(-2)})")))
def run(width,height,browser,url,shots):
 ctx=browser.new_context(viewport={'width':width,'height':height},reduced_motion='no-preference')
 ctx.add_init_script(s9.BRIDGE+'\n'+EXT.replace('TEST_WIDTH',str(width)).replace('TEST_HEIGHT',str(height)))

 page=ctx.new_page();errors=[]
 page.on('pageerror',lambda e:errors.append(str(e)))
 page.on('console',lambda m:errors.append(m.text) if m.type=='error' else None)
 page.set_viewport_size({'width':68,'height':68})
 page.goto(url+'/dock.html?shell&click');f=page
 until(f,"window.qa?.calls.includes('shell_ready')&&document.documentElement.dataset.shown==='true'")
 f.evaluate("""qa.publish({wheel_trigger:'click',wheel_anim_speed:'normal',wheel_open_style:'iris_expand',wheel_edge_behavior:'glide',wheel_slots:[
  {id:'pc',kind:'this_pc',label:'This PC',enabled:true},{id:'browser',kind:'browser',label:'Browser',enabled:true},
  {id:'downloads',kind:'downloads',label:'Downloads',enabled:true},{id:'task_manager',kind:'task_manager',label:'Task Manager',enabled:true},
  {id:'more',kind:'more',label:'More',enabled:true},{id:'settings',kind:'settings',label:'Settings',enabled:true}]})""")
 f.wait_for_timeout(330)
 for skin in ('icon_orb','pet','chroma_sphere','pulse_ring','minimal_core','omnitrix','pokeball'):
  f.evaluate("k=>qa.publish({dock_skin:k})",skin)
  f.evaluate("""()=>{wqa.samples=[]; const trace=()=>{if(!wqa.tracing)return;wqa.samples.push(wqa.sample('paint'));requestAnimationFrame(trace)};wqa.tracing=true;trace();document.querySelector('#orb').click()}""")
  until(f,"document.getElementById('dock-wheel').dataset.phase==='open'")
  b=f.evaluate("wqa.sample('open')")
  assert abs(b['x']-(width-144))<=1 and abs(b['y']-(height-144))<=1,(skin,b)
  if shots and skin in ('omnitrix','pokeball'):
   shots.mkdir(parents=True,exist_ok=True);page.screenshot(path=str(shots/f'{width}x{height}-{skin}-native-size.png'))
  f.locator('.s9-core').focus();page.keyboard.press('Escape')
  until(f,"!wqa.native&&!document.documentElement.dataset.pixelLock")
  pts=f.evaluate("()=>{wqa.tracing=false;return wqa.samples}")
  edges={p['stage']:p for p in pts if p['stage']!='paint'}
  for k in ('before-expand','after-expand','before-shrink','after-shrink'):
   assert k in edges and abs(edges[k]['x']-(width-46))<=1 and abs(edges[k]['y']-(height-46))<=1,(skin,k,edges)
  assert all(p['opacity']>=.85 and p['visibility']=='visible' for p in pts),(skin,min(p['opacity'] for p in pts))
  for phase in ('opening','closing'):
   assert any(p['stage']=='paint' and width-143<p['x']<width-47 and p['phase']==phase for p in pts),(skin,phase,'no concurrent edge interpolation')
 print(f'PASS {width}x{height}: seven skins retain the orb pixel and visibly push, bloom, retract and return',flush=True)
 f.evaluate("document.querySelector('#orb').click()");until(f,"document.getElementById('dock-wheel').dataset.phase==='open'")
 f.locator('[data-slot-id="pc"]').focus();page.keyboard.press('Enter')
 until(f,"wqa.launched.join(',')==='pc'&&!wqa.native")
 f.evaluate("""()=>{void(async()=>{for(let i=0;i<10;i++){document.querySelector('#orb').click();await new Promise(r=>setTimeout(r,42));document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}));await new Promise(r=>setTimeout(r,36));}wqa.spammed=true;})();}""")
 until(f,"wqa.spammed&&!wqa.native && !document.documentElement.dataset.pixelLock")
 assert f.evaluate("document.querySelector('#dock-wheel').dataset.phase")== 'closed'
 assert not f.evaluate('qa.csp'),f.evaluate('qa.csp');assert not errors,errors
 print(f'PASS {width}x{height}: launcher invokes configured slot once, ten interrupted pushes converge to compact',flush=True)
 targets=[dict(id="jpg",label="JPG",enabled=True,placeholder=False,hint="Ready"),dict(id="webp",label="WEBP",enabled=True,placeholder=False,hint="Ready")]
 token='test-local-file'
 payload=dict(phase='enter',token=token,targets=targets,x=32,y=32,count=1)
 f.evaluate("p=>qa.emit('conversion:drag',p)",payload)
 until(f,"document.querySelector('#dock-conversion [data-phase=open]')!==null")
 point=f.evaluate("""()=>{const b=document.querySelector('#dock-conversion .s9-wheel-art').getBoundingClientRect();return {x:b.x+b.width*.5,y:b.y+b.height*.16}}""")
 f.evaluate("p=>qa.emit('conversion:drag',p)",dict(payload,phase='drop',**point))
 until(f,"wqa.drops?.length===1")
 f.evaluate("p=>qa.emit('conversion:progress',p)",dict(token=token,status='working',index=1,total=1,message='Converting',percent=24))
 f.locator('[data-launcher-button]').click()
 until(f,"document.getElementById('dock-wheel').dataset.phase==='open'")
 assert token not in (f.evaluate('wqa.cancelled') or [])
 f.evaluate("p=>qa.emit('conversion:progress',p)",dict(token=token,status='working',index=1,total=1,message='Encoding locally',percent=60))
 assert f.locator('#orb').get_attribute('title')=='Encoding locally'
 bar=ctx.new_page();s9.ready(bar,url,"index.html?shell");bar.evaluate("p=>qa.emit('conversion:drag',p)",dict(payload,token='other-file'))
 expect(bar.locator('#bar-conversion [data-target=jpg]')).to_be_visible()
 assert f.locator('#dock-wheel').get_attribute('data-phase')=='open'
 bar.evaluate("qa.emit('conversion:drag',{phase:'leave',token:'other-file'})");expect(bar.locator('#bar-conversion')).to_be_hidden();bar.close()
 f.evaluate("p=>qa.emit('conversion:progress',p)",dict(token=token,status='done',index=1,total=1,message='Saved'))
 f.evaluate("qa.emit('shell:menu-close',{reason:'outside'})")
 until(f,"!wqa.native&&!document.documentElement.dataset.pixelLock")
 assert not f.evaluate('qa.csp') and not errors,(errors,f.evaluate('qa.csp'))
 print(f'PASS {width}x{height}: conversion stays live during launcher/second-shell drop; outside dismissal restores compact',flush=True)
 ctx.close()
if __name__=='__main__':
 parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--chromium');parser.add_argument('--dist',type=Path);parser.add_argument('--screenshots',type=Path)
 opt=parser.parse_args()
 if opt.dist:s9.baseline.DIST=opt.dist.resolve()
 server=s9.baseline.make_server();thread=Thread(target=server.serve_forever,daemon=True);thread.start()
 try:
  with sync_playwright() as p:
   b=p.chromium.launch(executable_path=opt.chromium)
   for w,h in [(960,650),(820,540)]:run(w,h,b,f'http://127.0.0.1:{server.server_port}',opt.screenshots)
   b.close()
 finally:server.shutdown();server.server_close();thread.join()
