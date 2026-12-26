(()=>{
 const W=window.MediaWheel, ns='http://www.w3.org/2000/svg';
 const node=(tag,cls,text)=>{const el=document.createElement(tag);el.className=cls||'';if(text!=null)el.textContent=text;return el};
 const svg=(tag,attrs,parent)=>{const el=document.createElementNS(ns,tag);for(const [k,v] of Object.entries(attrs))el.setAttribute(k,v);parent?.append(el);return el};
 const icon=name=>{const el=svg('svg',{'aria-hidden':true,viewBox:'0 0 24 24'});svg('use',{href:'/icons/shell-icons.svg#mh-'+name},el);return el};
 const sample={id:-1,source:'Sample',title:'Midnight Drive',artist:'Studio preview',duration_ms:225000,position_ms:84000,last_updated_ms:Date.now(),playing:true,repeat:'off',shuffle:'off',can_shuffle:true,can_repeat:true,can_seek:true};
 const listeners=new Set(),ticks=new Set();let ticker,connected=false,unlisteners=[];
 let tracks=[],selected,devices=[],volume={level:50},error='',timeout;
 let lastPlayedId=null,graceTimer=null,graceUntil=0;
 function update(){for(const render of listeners)render()}
 function message(e){error=String(e);update();clearTimeout(timeout);timeout=setTimeout(()=>{error='';update()},3200)}
 const native=window.__TAURI__;
 let privateMode=!!native?.core?.invoke;
 document.addEventListener('privacy-state',e=>{privateMode=!!e.detail;update()});
 async function command(action,value,sessionId){
 const args={command:{action,value}};
 if(typeof sessionId==='number'&&sessionId>=0)args.sessionId=sessionId;
 try{await native?.core?.invoke('media_action',args)}
 catch(e){if(action!=='refresh'||String(e)!=='Media is disabled')message(e)}
 }
 async function connect(){
 if(connected||!native?.event)return;connected=true;
 const events={state:p=>{tracks=p.sessions;selected=p.selected},outputs:p=>devices=p,volume:p=>volume=p,error:message,toggle:p=>document.dispatchEvent(new CustomEvent('media-toggle',{detail:p}))};
 const fns=await Promise.all(Object.entries(events).map(([k,f])=>native.event.listen('media:'+k,e=>{f(e.payload);update()})));
 if(!connected){for(const fn of fns){if(typeof fn==='function')fn()}return}
 unlisteners=fns;
 command('refresh')
 }
 function disconnect(){
 clearTimeout(graceTimer);graceTimer=null;graceUntil=0;lastPlayedId=null;clearTimeout(timeout);
 for(const fn of unlisteners.splice(0)){if(typeof fn==='function')fn()}
 connected=false
 }
 function resting(t,s){
 const opener=document.getElementById('bar-opener');if(!opener)return;
 const eligible=!privateMode&&!!(t?.title&&s.media_enabled!==false&&s.media_notch_mini_indicator!==false);
 let on=false;
 if(!eligible){
 clearTimeout(graceTimer);graceTimer=null;graceUntil=0;lastPlayedId=null;
 }else if(t.playing===true){
 lastPlayedId=t.id;clearTimeout(graceTimer);graceTimer=null;graceUntil=0;on=true;
 }else if(lastPlayedId!=null&&lastPlayedId===t.id){
 const now=Date.now();
 if(graceUntil===0){
 graceUntil=now+3_500;clearTimeout(graceTimer);
 graceTimer=setTimeout(()=>{graceTimer=null;graceUntil=0;lastPlayedId=null;update()},3_500);
 on=true;
 }else if(now<graceUntil){
 on=true;
 }else{
 clearTimeout(graceTimer);graceTimer=null;graceUntil=0;lastPlayedId=null;
 }
 }else{
 clearTimeout(graceTimer);graceTimer=null;graceUntil=0;lastPlayedId=null;
 }
 let pill=opener.querySelector('.mh-mini');
 if(opener.hasAttribute('data-track')!==on)opener.toggleAttribute('data-track',on);
 if(!on){pill?.remove();return}
 if(!pill){
 pill=node('div','mh-mini');const eq=node('div','mh-eq');
 for(let i=0;i<5;i++)eq.append(node('i'));
 const text=node('div','mh-copy');text.append(node('strong'),node('span'));
 pill.append(node('div','mh-art'),text,eq);opener.append(pill)
 }
 pill.dataset.playing=String(t.playing&&!document.hidden);
 const art=pill.firstChild;
 if(t.art&&s.media_show_album_art!==false&&/^data:image\/(png|jpeg);base64,/.test(t.art)){
 if(art.firstChild?.src!==t.art){const img=node('img');img.alt='';img.src=t.art;art.replaceChildren(img)}
 }else art.replaceChildren(icon('music'));
 const [title,artist]=pill.querySelector('.mh-copy').children;
 title.dir=artist.dir='auto';title.textContent=t.title;artist.textContent=t.artist||t.source
 }
 function bloom(root,img){
 const canvas=document.createElement('canvas');canvas.width=canvas.height=6;
 const ctx=canvas.getContext('2d');if(!ctx)return;
 ctx.drawImage(img,0,0,6,6);const pixels=ctx.getImageData(0,0,6,6).data;
 let vivid=[118,75,59],max=-1;
 for(let i=0;i<pixels.length;i+=4){
 const rgb=Array.from(pixels.slice(i,i+3)),score=Math.max(...rgb)-Math.min(...rgb);
 if(score>max){vivid=rgb;max=score}
 }
 root.style.setProperty('--mh-bloom','rgb('+vivid.join(' ')+')');
 root.style.setProperty('--echo','rgb('+vivid.map(v=>Math.round((255-v)*.68)).join(' ')+')')
 }
 function mount(host,kind,get,preview=false){
 const radial=kind==='dock',root=node('div','mh '+(radial?'mh-wheel':'mh-panel'));
 host.append(root);root.hidden=true;
 let lastArt='',lastPlaying=false,frame,waveTimer,output=false,mixerOpen=false,mixerRows=[],mixerLoading=false,mixerError='',mixerPoll=null,mixerReqId=0,index=0,lock,dragging=false,current,active=false,tick=()=>{},s;
 const controller=new AbortController(),signal=controller.signal;
 function stopMixerPoll(){clearInterval(mixerPoll);mixerPoll=null}
 async function loadMixer(showBusy=false){
 const tauri=window.__TAURI__;
 const req=++mixerReqId;
 if(showBusy){mixerLoading=true;mixerError='';render()}
 if(!tauri?.core?.invoke){
  if(req!==mixerReqId)return;
  mixerLoading=false;
  mixerRows=preview?[
   {session_id:'preview:chrome',pid:1001,name:'Chrome',volume:0.8,muted:false,active:true},
   {session_id:'preview:spotify',pid:1002,name:'Spotify',volume:0.65,muted:false,active:true}
  ]:[];
  mixerError=preview?'':'Desktop audio mixer unavailable';
  render();return;
 }
 try{
  const rows=await tauri.core.invoke('audio_mixer_list');
  if(req!==mixerReqId)return;
  mixerRows=Array.isArray(rows)?rows:[];
  mixerError='';
 }catch(e){
  if(req!==mixerReqId)return;
  mixerError=String(e);
 }finally{
  if(req===mixerReqId){mixerLoading=false;render()}
 }
 }
 function startMixerPoll(){
 stopMixerPoll();
 if(!mixerOpen||!active||radial)return;
 mixerPoll=setInterval(()=>{if(mixerOpen&&active&&!document.hidden&&!dragging)void loadMixer(false)},2500);
 }
 function closeMixer(refocus=false){
 if(!mixerOpen)return;
 mixerOpen=false;mixerReqId++;stopMixerPoll();mixerError='';mixerLoading=false;render();
 if(refocus)root.querySelector('.mh-mixer')?.focus({preventScroll:true});
 }
 function toggleMixer(){
 if(mixerOpen){closeMixer(true);return}
 output=false;mixerOpen=true;mixerError='';
 void loadMixer(true);startMixerPoll();
 }
 async function setMixerVolume(row,pct){
 const vol=Math.max(0,Math.min(1,pct/100));
 const prev=row.volume;
 row.volume=vol;
 const tauri=window.__TAURI__;
 if(!tauri?.core?.invoke){render();return}
 try{
  await tauri.core.invoke('audio_mixer_set_volume',{sessionId:row.session_id,volume:vol});
  mixerError='';
 }catch(e){
  row.volume=prev;
  mixerError=String(e);
  render();
 }
 }
 async function setMixerMute(row){
 const nextMuted=!row.muted;
 const prev=row.muted;
 row.muted=nextMuted;
 render();
 const tauri=window.__TAURI__;
 if(!tauri?.core?.invoke)return;
 try{
  await tauri.core.invoke('audio_mixer_set_mute',{sessionId:row.session_id,muted:nextMuted});
  mixerError='';
 }catch(e){
  row.muted=prev;
  mixerError=String(e);
  render();
 }
 }
 function close(){dragging=false;lock=null;cancelAnimationFrame(frame);clearTimeout(waveTimer);waveTimer=null;active=false;output=false;mixerOpen=false;mixerReqId++;stopMixerPoll();mixerError='';mixerLoading=false;root.hidden=true;root.replaceChildren();delete host.dataset.media;ticks.delete(run);if(!ticks.size){clearInterval(ticker);ticker=null}}
 document.addEventListener('visibilitychange',()=>{if(document.hidden)stopMixerPoll();else if(mixerOpen&&active)startMixerPoll();render()},{signal});
 const run=()=>{if(!document.hidden)tick()};
 document.addEventListener('privacy-state',e=>{if(e.detail&&!preview)close()},{signal});
 function open(){if(privateMode&&!preview)return;if(get()?.media_enabled===false&&!preview)return;active=true;host.dataset.media='true';root.hidden=false;render();ticks.add(run);ticker??=setInterval(()=>ticks.forEach(f=>f()),1000);if(preview!==true)root.querySelector('button')?.focus({preventScroll:true})}
 function back(){
 if(mixerOpen){closeMixer(true);return}
 if(output){output=false;render();root.querySelector('.mh-output')?.focus({preventScroll:true})}
 else if(preview!==true){close();host.querySelector('[data-kind=media], [data-core]')?.focus({preventScroll:true})}
 }
 function send(action,value){
 
 if(action==='loop'&&current?.id!==-1){
 const target=root.querySelector('.mh-loop');
 if(target){target.dataset.on=String(current.repeat!=='one');target.classList.add('mh-pending')}
 }
 if(action==='output'){output=true;index=0;render();root.querySelector('.mh-back')?.focus({preventScroll:true});return}
 if(current?.id===-1&&!['sound','switch','up','down','mute'].includes(action)){
 sample.position_ms=W.position(sample,Date.now());sample.last_updated_ms=Date.now();
 if(action==='seek')sample.position_ms=value;
 if(action==='play')sample.playing=!sample.playing;
 if(action==='loop')sample.repeat={off:'all',all:'one',one:'off'}[sample.repeat];
 if(action==='next'||action==='prev')sample.position_ms=0;
 update();return
 }
 const sid=['play','next','prev','seek','loop','shuffle'].includes(action)&&typeof current?.id==='number'&&current.id>=0?current.id:undefined;
 command(action,value,sid)
 }
 function render(){
 s=get()||{};
 const chosen=tracks.find(r=>r.id===selected)||tracks[0];
 if(kind==='bar'&&!preview)resting(chosen,s);
 if(!active||dragging)return;
 if(!preview&&s.media_enabled===false){close();return}
 const t=chosen||(preview?sample:{title:'Nothing playing',position_ms:0,repeat:'off'});
 if(current?.id!==t.id||current?.title!==t.title)lock=null;
 const flatten=lastPlaying&&!t.playing;lastPlaying=t.playing;current=t;
 if(s.media_output_switcher_enabled===false)output=false;
 cancelAnimationFrame(frame);clearTimeout(waveTimer);waveTimer=null;const focused=root.contains(document.activeElement)?document.activeElement.dataset.control:null;
 const scroll=root.querySelector('.mh-list')?.scrollTop||0;
 root.dataset.finish=s.media_surface_finish||'adaptive';
 root.dataset.playing=String(t.playing&&!document.hidden);root.dataset.fluid=String(s.motion_profile==='fluid');
 root.dataset.view=output?'output':'player';
 const previous=mixerOpen&&!output?root.querySelector('.mh-mixer-drawer'):null;
 const listScroll=previous?.querySelector('.mh-mixer-list')?.scrollTop||0;
 for(const child of [...root.children])if(child!==previous)child.remove();
 root.dataset.style=s.media_progress_style||'wave';
 const motionMode=s.reduce_motion_mode??document.documentElement.dataset.motionMode;
 root.dataset.quiet=String(motionMode==='on'||s.motion_profile==='battery'||document.documentElement.dataset.quiet==='true'||document.documentElement.dataset.coreReduced==='true'||(motionMode!=='off'&&matchMedia('(prefers-reduced-motion: reduce)').matches));
 root.dataset.omni=String(s.dock_skin==='omnitrix'&&s.wheel_omnitrix_green_ring!==false);
 const names={prev:'Previous',play:t.playing?'Pause':'Play',next:'Next',loop:'Loop '+(t.repeat||'off'),down:'Vol −',up:'Vol +',mute:volume.muted?'Muted':volume.level+'%',output:'Output'};
 function button(k,fn=()=>send(k),title=names[k]){
 const b=node('button','mh-'+k);b.type='button';b.dataset.control=k;b.onclick=fn;
 b.title=title;b.setAttribute('aria-label',title);
 b.disabled=(k==='output'&&s.media_output_switcher_enabled===false)||(!t.id&&['play','prev','next','loop'].includes(k));
 if(['mute','back','sound','switch'].includes(k)||(!radial&&k==='output'))b.textContent=title;
 else b.append(icon(k==='play'&&t.playing?'pause':k));
 if(k==='loop'&&t.repeat==='one')b.append('¹');
 b.dataset.on=String(k==='loop'&&['all','one'].includes(t.repeat));
 return b
 }
 function art(){
 const a=node('div','mh-art');
 if(s.media_show_album_art!==false&&/^data:image\/(jpeg|png);base64,/.test(t.art)){
 const img=node('img');img.alt='';
 if(!radial&&t.art!==lastArt)img.onload=()=>{if(img.isConnected){lastArt=t.art;bloom(root,img)}};
 img.src=t.art;a.append(img)
 }else{a.append(icon('music'));lastArt='';root.style.removeProperty('--mh-bloom');root.style.removeProperty('--echo')}
 return a
 }
 let draw=()=>{};
 function progress(ring){
 const box=node('div',ring?'mh-ring':'mh-line'),size=ring?200:360,h=ring?200:20;
 box.dataset.shellNoDrag='';
 const shape=svg('svg',{viewBox:'0 0 '+size+' '+h,preserveAspectRatio:'none'},box);
 const style=root.dataset.style,width=ring?(s.media_dock_ring_thickness||4):3;
 const coords=(u,phase,amp=0)=>{
 const offset=style==='wave'?Math.sin(u*Math.PI*24+phase)*(ring?3:4*amplitude):0;
 const r=87+offset+amp,a=u*2*Math.PI;
 return ring?[100+r*Math.sin(a),100-r*Math.cos(a)]:[5+350*u,10+offset+amp]};
 const base=svg('path',{class:'mh-base','stroke-width':width},shape),fill=svg('path',{class:'mh-fill','stroke-width':width},shape);
 const dot=ring?svg('circle',{r:s.media_progress_show_thumb===false?0:5},shape):svg('rect',{width:s.media_progress_show_thumb===false?0:4,height:16,rx:2,fill:'white',y:2},shape);
 let phase=0,f=0,amplitude=t.playing||flatten&&root.dataset.quiet==='false'?1:0;
 function paint(waveOnly=false){
 const targets=waveOnly&&!ring&&style==='wave'?[[fill,f]]:[[base,1],[fill,f]];
 for(const [el,end] of targets){
 if(!ring&&el===base&&style==='wave'){el.setAttribute('d','M'+(5+350*f)+' 10H355');continue}
 let d='';
 if(style==='bars'||style==='segmented'){
 const n=ring?64:46;
 for(let i=0;i/n<end;i++){
 const u=i/n,l=style==='bars'?2+Math.abs(Math.sin(i*7))*4:0;
 d+='M'+coords(u,0,-l)+'L'+coords(l?u:Math.min(end,u+.72/n),0,l)
 }
 }else if(end>0){
 const n=ring||style==='wave'?64:1;
 for(let i=0;i<=n;i++)d+=(i?'L':'M')+coords(i/n*end,phase);
 if(ring&&end===1)d+='Z'
 }
 el.setAttribute('d',d)
 }
 const [x,y]=coords(f,phase);dot.setAttribute(ring?'cx':'x',ring?x:x-2);if(ring)dot.setAttribute('cy',y)
 }
 draw=n=>{f=t.duration_ms?Math.min(1,n/t.duration_ms):0;paint(false)};
 if(!ring&&flatten&&style==='wave'&&root.dataset.quiet==='false'){
 const start=performance.now();
 function settle(now){amplitude=Math.max(0,1-(now-start)/230);paint(true);if(amplitude)frame=requestAnimationFrame(settle)}
 frame=requestAnimationFrame(settle)
 }
 const waveVisible=()=>active && t.playing && !document.hidden && !root.hidden &&
   !root.closest('#island[data-s="idle"],#island[data-closing], [data-quiet=true]') &&
   document.documentElement.dataset.shown!=='false';
 if(style==='wave'&&waveVisible()&&t.duration_ms&&s.media_progress_wave_animate!==false&&root.dataset.quiet==='false'&&!document.hidden){
 function stepWave(){
 waveTimer=null;
 if(!waveVisible()||!root.isConnected)return;
 if(root.getClientRects().length&&document.documentElement.dataset.quiet!=='true'&&document.documentElement.dataset.coreReduced!=='true'){phase=performance.now()/480;paint(true)}
 waveTimer=setTimeout(stepWave,90)
 }
 waveTimer=setTimeout(stepWave,90)
 }
 if(!t.duration_ms||t.can_seek===false||s.media_progress_seekable===false){box.classList.add('mh-disabled');return box}
 if(ring)svg('circle',{cx:100,cy:100,r:87,fill:'none',stroke:'transparent','stroke-width':24,class:'mh-hit'},shape);
 function seek(e){
 const r=box.getBoundingClientRect(),x=(e.clientX-r.left)/r.width,y=(e.clientY-r.top)/r.height;
 const u=ring?W.fraction(x-.5,y-.5):Math.min(1,Math.max(0,(360*x-5)/350));
 lock={pos:Math.round(t.duration_ms*u),until:Date.now()+1200};tick()
 }
 box.onpointerdown=e=>{if(e.button!==0)return;e.preventDefault();box.setPointerCapture(e.pointerId);dragging=true;seek(e)};
 box.onpointermove=e=>{if(dragging)seek(e)};
 box.onpointerup=e=>{if(dragging){seek(e);dragging=false;send('seek',lock.pos);render()}};
 box.onlostpointercapture=box.onpointercancel=()=>{if(dragging){dragging=false;lock=null;render()}};
 return box
 }
 index=Math.min(index,W.pages(devices.length)-1);
 if(radial)W.wheel(root,{t,s,output,devices,index,button,icon,art,back,send,progress,preview});
 else{
 const head=node('div','mh-head');if(output)root.append(head);
 if(output||preview!==true)head.append(button('back',back,'‹ Back'));
 if(output){
 head.append(node('strong','','Sound output'));
 const list=node('div','mh-list');root.append(list);
 if(!devices.length)list.append(node('span','','No active outputs'));
 devices.forEach(row=>{const b=button('switch',()=>send('switch',row.id),row.name);b.dataset.on=String(row.active);b.prepend(icon(row.icon));list.append(b)});
 list.scrollTop=scroll;
 root.append(button('sound',()=>send('sound'),'More volume settings ↗'))
 }else{
 const strip=node('nav','mh-strip');
 function tab(k,label,fn,glyph=k){
 const b=button(k,fn,label);b.replaceChildren(icon(glyph));strip.append(b);return b
 }
 const navigate=to=>root.dispatchEvent(new CustomEvent('tool-tab',{bubbles:true,detail:to}));
 tab('home','Quick menu',back,'grid');
 tab('music','Media',()=>{},'music').setAttribute('aria-current','page');
 if(s.shelf_enabled!==false)tab('shelf','Shelf',()=>navigate('shelf'));
 if(s.clipboard_enabled!==false)tab('clipboard','Clipboard',()=>navigate('clipboard'));
 if(s.focus_enabled!==false)tab('focus','Focus',()=>navigate('focus'));
 if(s.phone_bridge_enabled!==false)tab('phone','Phone',()=>navigate('phone'));
 tab('settings','Settings',()=>navigate('settings'));
 const palette=tab('palette','Surface finish',()=>popover(['adaptive','liquid','frosted'].map(value=>[value,async()=>{
 if(preview)root.dispatchEvent(new CustomEvent('media-finish',{bubbles:true,detail:value}));
 else try{await native.core.invoke('media_finish',{finish:value})}catch(e){message(e)}
 }]),true));
 palette.title='Surface finish · '+root.dataset.finish;
 function popover(items,right=false){
 const old=root.querySelector('.mh-pop');if(old){old.remove();return}
 const pop=node('div','mh-pop');pop.dataset.right=String(right);
 for(const [label,fn] of items)pop.append(button('switch',()=>{pop.remove();fn()},label));
 root.append(pop);pop.querySelector('button')?.focus({preventScroll:true})
 }
 root.onpointerdown=e=>{if(!e.target.closest('.mh-pop,.mh-palette,.mh-source'))root.querySelector('.mh-pop')?.remove()};
 const row=node('div','mh-row'),cover=node('div','mh-cover'),copy=node('div','mh-copy');
 cover.append(art());
 const choices=tracks.length?tracks:[t];
 const select=node('select');select.hidden=true;select.title='Media source';
 for(const row of choices)select.add(new Option(row.source||'Media',row.id,false,row.id===t.id));
 select.onchange=()=>send('select',Number(select.value));cover.append(select);
 if(s.media_show_app_badge!==false||tracks.length>1){
 const source=button('source',()=>{if(tracks.length>1)popover(tracks.map(r=>[(r.source||'Player')+' · '+(r.title||'Untitled'),()=>send('select',r.id)]))},t.source||'Switch player');
 const brand=['spotify','edge','chrome','vlc','firefox'].find(v=>t.source?.toLowerCase().includes(v));
 source.replaceChildren(icon(s.media_show_app_badge===false?'players':brand||'music'));cover.append(source)
 }
 for(const [tag,value] of [['strong',t.title||'Untitled'],['span',t.artist||t.source]]){const el=node(tag,'',value);el.dir='auto';copy.append(el)}
 row.append(cover,copy,button('prev'),button('play'),button('next'));
 const controls=node('div','mh-controls'),volumeBar=node('input','mh-volume');
 volumeBar.type='range';volumeBar.min='0';volumeBar.max='100';volumeBar.value=volume.level;volumeBar.setAttribute('aria-label','Master volume');
 const level=()=>{volumeBar.style.setProperty('--level',volumeBar.value+'%');volumeBar.title=volumeBar.value+'%'};
 volumeBar.oninput=level;level();volumeBar.onchange=()=>send('volume',Number(volumeBar.value));
 volumeBar.onpointerdown=()=>dragging=true;volumeBar.onpointerup=volumeBar.onpointercancel=()=>dragging=false;
 const mute=button('mute');mute.replaceChildren(icon(volume.muted?'muted':'output'));
 const mixerBtn=node('button','mh-mixer','Mixer');mixerBtn.type='button';mixerBtn.dataset.control='mixer';
 mixerBtn.dataset.on=String(mixerOpen);mixerBtn.setAttribute('aria-expanded',String(mixerOpen));
 mixerBtn.setAttribute('aria-label','Per-app volume mixer');mixerBtn.title='Per-app volume mixer';
 mixerBtn.onclick=()=>toggleMixer();
 controls.append(node('span','mh-elapsed'),mute,volumeBar,mixerBtn,button('loop'));
 if(s.media_output_switcher_enabled!==false){const out=button('output');out.replaceChildren(icon('devices'));controls.append(out)}
 controls.append(node('span','mh-total'));
 const accessible=node('span','mh-time mh-sr');controls.append(accessible);
 root.prepend(strip,row,progress(false),controls);
 if(mixerOpen){
  const drawer=previous||node('div','mh-mixer-drawer');drawer.setAttribute('role','region');drawer.setAttribute('aria-label','Per-app volume mixer');
  drawer.dataset.shellNoDrag='';
  if(!previous){
  const mhead=node('div','mh-mixer-head');
  mhead.append(node('strong','','App Mixer'));
  const mActs=node('div','mh-mixer-head-acts');
  const mRef=node('button','mh-mixer-act','Refresh');mRef.type='button';mRef.onclick=()=>void loadMixer(true);
  const mClose=node('button','mh-mixer-act','Done');mClose.type='button';mClose.onclick=()=>closeMixer(true);
  mActs.append(mRef,mClose);mhead.append(mActs);drawer.append(mhead);
  }
  drawer.querySelector('.mh-mixer-error')?.remove();
  if(mixerError)drawer.append(node('div','mh-mixer-error',mixerError));
  const mList=drawer.querySelector('.mh-mixer-list')||node('div','mh-mixer-list');
  const sessions=new Map(mixerRows.map(item=>[String(item.session_id),item]));
  for(const line of [...mList.children]){
   const item=sessions.get(line.dataset.sessionId);
   if(!item){line.remove();continue}
   sessions.delete(line.dataset.sessionId);
   line.dataset.active=String(!!item.active);
   const slider=line.querySelector('input'),mute=line.querySelector('button');
   slider.value=String(Math.round(item.volume*100));
   slider.oninput();
   slider.onchange=()=>{dragging=false;void setMixerVolume(item,Number(slider.value))};
   mute.dataset.muted=String(!!item.muted);
   mute.title=item.muted?'Unmute':'Mute';
   mute.setAttribute('aria-label',mute.title+' '+(item.name||'App'));
   mute.replaceChildren(icon(item.muted?'muted':'output'));
   mute.onclick=()=>void setMixerMute(item);
  }
  if(mixerLoading&&!mixerRows.length){
   mList.append(node('span','mh-mixer-empty','Loading app sessions…'));
  }else if(!mixerRows.length){
   mList.append(node('span','mh-mixer-empty',mixerError?'Could not load app sessions.':'No active app audio sessions.'));
  }else{
   for(const item of sessions.values()){
    const line=node('div','mh-mixer-row');line.dataset.sessionId=item.session_id;line.dataset.active=String(!!item.active);
    const badge=node('span','mh-mixer-badge',(item.name||'A').slice(0,1).toUpperCase());
    const nameEl=node('span','mh-mixer-name',item.name||'App');nameEl.title=item.name||'App';
    const pctVal=Math.round((Number.isFinite(item.volume)?item.volume:0)*100);
    const slider=node('input','mh-mixer-slider');slider.type='range';slider.min='0';slider.max='100';slider.value=String(pctVal);
    slider.dataset.sessionId=item.session_id;slider.setAttribute('aria-label',(item.name||'App')+' volume');
    slider.style.setProperty('--level',pctVal+'%');
    const pct=node('span','mh-mixer-pct',pctVal+'%');
    slider.oninput=()=>{slider.style.setProperty('--level',slider.value+'%');pct.textContent=slider.value+'%'};
    slider.onpointerdown=()=>dragging=true;
    slider.onpointerup=slider.onpointercancel=()=>{dragging=false};
    slider.onchange=()=>{dragging=false;void setMixerVolume(item,Number(slider.value))};
    const mBtn=node('button','mh-mixer-mute');mBtn.type='button';mBtn.dataset.muted=String(!!item.muted);
    mBtn.setAttribute('aria-label',(item.muted?'Unmute ':'Mute ')+(item.name||'App'));
    mBtn.title=item.muted?'Unmute':'Mute';
    mBtn.append(icon(item.muted?'muted':'output'));
    mBtn.onclick=()=>void setMixerMute(item);
    line.append(badge,nameEl,slider,pct,mBtn);mList.append(line);
   }
  }
  if(!mList.parentNode)drawer.append(mList);
  if(!previous)root.append(drawer);
  mList.scrollTop=listScroll;
 }
 }}
 if(error)root.append(node('div','mh-error',error));
 const clock=root.querySelector('.mh-time');
 tick=()=>{const n=W.position(t,Date.now(),lock);if(clock){const stamp=W.stamp(t,n,s.media_timestamp_format==='elapsed_remaining');clock.textContent=stamp;
 if(!radial){const [a,b]=stamp.split(' / ');root.querySelector('.mh-elapsed').textContent=a;root.querySelector('.mh-total').textContent=b||''}}
 draw(n)};
 tick();
 if(focused)root.querySelector('[data-control="'+focused+'"]')?.focus({preventScroll:true});
 }
 root.addEventListener('wheel',e=>{if(radial&&output){e.preventDefault();const n=W.pages(devices.length);index=(index+Math.sign(e.deltaY)+n)%n;render()}},{passive:false,signal});
 (preview?root:window).addEventListener('keydown',e=>{
 if(!active||e.defaultPrevented||e.target.tagName==='SELECT'&&e.key!=='Escape')return;
 if(e.key==='Escape'){const pop=root.querySelector('.mh-pop');if(pop)pop.remove();else back()}else if(e.target.tagName==='INPUT'||e.target.closest?.('.mh-mixer-list'))return;else if(e.key===' '&&(e.target.tagName==='BUTTON'||e.target.closest?.('button')))return;else if(!output&&[' ','ArrowLeft','ArrowRight'].includes(e.key))send(e.key===' '?'play':e.key==='ArrowLeft'?'prev':'next');else return;
 e.preventDefault();e.stopImmediatePropagation()
 },{capture:true,signal});
 listeners.add(render);connect();if(preview===true)open();
 return {open,close,back,render,get active(){return active},get output(){return output},get mixer(){return mixerOpen},destroy(){controller.abort();close();listeners.delete(render);if(!listeners.size)disconnect();root.remove()}}
 }
 window.MediaHUD={icon,mount,command,subscribe(f){const cb=()=>f({tracks,devices,error});listeners.add(cb);cb();connect();return ()=>listeners.delete(cb)}};
})();
