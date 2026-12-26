/* The desktop state machine listens to native dwell edges even when click-through
   prevents DOM enter/leave. Browser-only previews use a cancellable timer. */
(() => {
  'use strict';
  const island=document.getElementById('island'),material=island.querySelector('.bar-material');
  const film=window.LiveVideoSurface.mount(document.getElementById('bar-video'));
  const pet=window.NotchPets.mount(document.getElementById('bar-pet'),{active:false,enabled:false});
  const skinRuntime=window.SkinRuntime?.mount('notch',{
    root:island,
    tokenTargets:[document.documentElement,island],
    mascotHost:document.getElementById('bar-skin-mascot'),
    backdropHost:material,
    onApplied:()=>playback()
  });
  let conversion=null,contextWide=false,contextSeq=0;
  let api=null,open=false,over=false,maximized=false,fold=null,dwell=null,clock=null;
  let visitedLaunch=false,suppressUntilLeave=false,wasPinned=false,focusedByInput=false,focusRequest=Promise.resolve();
  const opener=document.getElementById('bar-opener'),menuHost=document.getElementById('bar-menu');
  const ac=new AbortController(),signal=ac.signal;
  // Session-only navigation memory: <=5 s restores scroll + tab; 5–10 s
  // returns to the tab's start; >=10 s is explicitly a fresh Quick menu.
  let closedAtMs=0,lastTab='home',scrollPositionsByTab=Object.create(null);
  function visibleTab(){
    if(tools.active)return tools.tab;
    if(phoneHud.active)return phoneHud.tab;
    if(focusHud.active)return 'focus';
    if(hud.active)return 'media';
    return 'home';
  }
  function rememberTab(){
    if(document.documentElement.classList.contains('share-safe'))return;
    const k=visibleTab();
    if(k==='home')return;
    const generic=[...menuHost.querySelectorAll('.mh-list,.mh-pop,.fh-body,.ph-notif-list')].map(e=>({top:e.scrollTop,left:e.scrollLeft}));
    scrollPositionsByTab[k]={tool:tools.active?tools.remember():null,phone:phoneHud.active?phoneHud.remember():null,generic};
  }
  function openTab(k,restore=false,keepScroll=true){
    if(!restore)rememberTab();
    if(k==='settings'){void focusRequest.then(()=>api.action('open_settings'));return}
    focusHud.close();phoneHud.close();tools.close();hud.close();
    if(k==='media'){hud.open();window.LivingGlass?.sweep?.(island)}
    else if(k==='focus'){focusHud.open()}
    else if(k==='alerts'){phoneHud.open(true,restore?phoneMemory(k,keepScroll):null)}
    else if(k==='phone'){phoneHud.open(false,restore?phoneMemory(k,keepScroll):null)}
    else if(k==='shelf'||k==='clipboard'){const m=restore?scrollPositionsByTab[k]?.tool:null;tools.open(k,false,m?{...m,scroll:keepScroll?m.scroll:null}:null);window.LivingGlass?.sweep?.(island)}
    if(restore&&keepScroll&&scrollPositionsByTab[k]?.generic){
      const positions=scrollPositionsByTab[k].generic;
      requestAnimationFrame(()=>{if(open&&visibleTab()===k)menuHost.querySelectorAll('.mh-list,.mh-pop,.fh-body,.ph-notif-list').forEach((e,i)=>{if(positions[i]){e.scrollTop=positions[i].top;e.scrollLeft=positions[i].left}})});
    }
  }
  function phoneMemory(k,keepScroll){
    const m=scrollPositionsByTab[k]?.phone;
    return m?{...m,scroll:keepScroll?m.scroll:null}:null;
  }
  function reopenRemembered(){
    if(!closedAtMs||document.documentElement.classList.contains('share-safe'))return;
    const age=performance.now()-closedAtMs;
    if(age>=10000){lastTab='home';scrollPositionsByTab=Object.create(null);return}
    if(lastTab!=='home'&&['shelf','clipboard','media','focus','alerts','phone'].includes(lastTab))openTab(lastTab,true,age<=5000);
  }
  document.addEventListener('privacy-clear',()=>{closedAtMs=0;lastTab='home';scrollPositionsByTab=Object.create(null)},{signal});
  const menu=window.StartupBarMenu.mount(menuHost,{
    onTool:k=>openTab(k),
    onMedia:()=>openTab('media'),
    onFocus:()=>openTab('focus'),
    onAlerts:()=>openTab('alerts'),
    onPhone:()=>openTab('phone'),
    onScreenTool:mode=>{
      dismiss('escape');
      void window.__TAURI__?.core?.invoke('screen_tools_open',{mode}).catch(()=>showScreenToolToast({text:'Could not open Screen Tools'}));
    },
    clockElement:island.querySelector('.bar-time-block'),remember:true,
    onSettings:()=>openTab('settings'),onClose:()=>dismiss('escape')
  });
  const nativePower=window.__TAURI__;
  const quick=menuHost.querySelector('.sb9-quick-tools');
  if(quick && nativePower?.event?.listen && nativePower.core?.invoke){
    const call=(action,minutes)=>nativePower.core.invoke('power_action',{action,minutes}).catch(()=>showScreenToolToast({text:'Power Utilities unavailable'}));
    const mic=document.createElement('button'),awake=document.createElement('select');
    mic.type='button';mic.textContent='Mic';mic.title='Toggle microphone';mic.onclick=()=>void call('mic');
    mic.className=awake.className='sb9-qt-btn';
    awake.setAttribute('aria-label','Keep Awake');
    for(const [label,value] of [['Off',0],['30m',30],['1h',60],['2h',120],['Indefinite',1]])awake.add(new Option(label,String(value)));
    const chip=new Option('Awake','current');chip.disabled=true;chip.selected=true;awake.add(chip,0);
    awake.value='current';
    awake.onchange=()=>{const duration=Number(awake.value);awake.value='current';void call('awake',duration)};
    const shield=document.createElement('button');
    shield.className='sb9-qt-btn';shield.textContent='Safe Mode';shield.title='Screen-Share Safe Mode';
    quick.prepend(shield);quick.append(mic,awake);
    function privacy(on){
      const active=on===true;
      document.documentElement.classList.toggle('share-safe',active);
      shield.setAttribute('aria-pressed',String(active));
      if(active)document.dispatchEvent(new Event('privacy-clear'));
    }
    shield.onclick=()=>nativePower.core.invoke('safe_mode',{enabled:shield.getAttribute('aria-pressed')!=='true'}).then(privacy).catch(()=>{});
    let privacyRevision=0;
    void nativePower.event.listen('privacy:changed',e=>{privacyRevision++;privacy(e.payload)}).then(off=>{
      if(signal.aborted){off();return}
      signal.addEventListener('abort',off,{once:true});
      const rev=privacyRevision;
      return nativePower.core.invoke('safe_mode',{}).then(v=>{if(!signal.aborted&&rev===privacyRevision)privacy(v)});
    }).catch(()=>{});
    const lights=document.createElement('span');lights.className='power-lights';island.append(lights);
    let until=0;
    const hint=()=>{awake.title=until===1?'Awake indefinitely':until?'Keep Awake · '+Math.max(0,Math.ceil((until-Date.now()/1000)/60))+'m left':'Keep Awake · Off';lights.title=awake.title};
    awake.onmouseenter=lights.onmouseenter=hint;
    const subscribe=(key,fn)=>nativePower.event.listen('power-tools:'+key,e=>fn(e.payload)).then(off=>signal.addEventListener('abort',off,{once:true}));
    void Promise.all([
      subscribe('battery',text=>showScreenToolToast({text,duration:5200})),
      subscribe('unplug',id=>showScreenToolToast({text:'Headphones disconnected · Media paused',id,duration:6000})),
      subscribe('hud',text=>showScreenToolToast({text,duration:1200})),
      subscribe('mic-state',muted=>{
        lights.classList.toggle('muted',muted===true);
        mic.textContent=muted?'Unmute':'Mic';
        mic.title=muted==null?'Microphone unavailable · retry':muted?'Unmute microphone':'Mute microphone';
      }),
      subscribe('state',state=>{
        until=state.awake;lights.classList.toggle('awake',!!until);hint();
        chip.text=until===1?'Always':until?'Awake ✓':'Awake';
        awake.value='current';
      })
    ]).then(()=>call('status')).catch(()=>{});
  }
  let stToastTimer=null,stToastUnlisten=null;
  function showScreenToolToast(payload){
    if(!payload||!payload.text)return;
    clearTimeout(stToastTimer);
    island.querySelector('.st-notch-toast')?.remove();
    const toast=document.createElement('div');toast.className='st-notch-toast';toast.setAttribute('role','status');
    if(payload.kind==='color'&&typeof payload.hex==='string'&&/^#[0-9A-Fa-f]{6}$/.test(payload.hex)){
      const dot=document.createElement('span');dot.className='st-notch-swatch';dot.style.backgroundColor=payload.hex;toast.append(dot);
    }
    const label=document.createElement('span');label.textContent=String(payload.text);toast.append(label);
    if(payload.id){
      const resume=document.createElement('button');resume.textContent='Resume';
      resume.onclick=()=>{toast.remove();void nativePower.core.invoke('resume_unplug',{id:payload.id}).catch(()=>{})};
      toast.append(resume);
    }
    island.append(toast);
    stToastTimer=setTimeout(()=>{toast.remove();stToastTimer=null},payload.duration||2800);
  }
  if(window.__TAURI__?.event?.listen){
    void window.__TAURI__.event.listen('screen-tools:toast',e=>showScreenToolToast(e?.payload)).then(u=>{stToastUnlisten=u}).catch(()=>{});
  }
  const hud=MediaHUD.mount(menuHost,'bar',()=>api?.settings);
  const tools=DesktopTools.mount(menuHost,'bar',()=>api?.settings,hud,()=>expand('keyboard',false),()=>{if(!api.settings.bar_pin_open)collapse()},()=>conversion,()=>api.action('open_settings'));
  const focusHud=window.FocusHUD.mount(menuHost,()=>api?.settings,{
    onTab:k=>openTab(k),
    onEditChange:editing=>{if(editing)stopFold();else if(!over)scheduleFold()},
    onSettings:()=>openTab('settings')
  });
  const phoneHud=window.PhoneHUD.mount(menuHost,()=>api?.settings,{
    onTab:k=>openTab(k),
    onSettings:()=>openTab('settings'),
    onPeekChange:on=>{
      const hasVisiblePeek=on&&!!opener.querySelector('.ph-peek');
      if(hasVisiblePeek)island.dataset.phonePeek='true';
      else delete island.dataset.phonePeek;
      playback();api?.geometry(effectDuration()+60);
    },
    onCallChange:on=>{
      const hasVisibleCall=on&&!!opener.querySelector('.ph-call-capsule');
      if(hasVisibleCall)island.dataset.phoneCall='true';
      else delete island.dataset.phoneCall;
      playback();api?.geometry(effectDuration()+60);
    },
    onBeamChange:on=>{
      const hasVisibleBeam=on&&!!opener.querySelector('.ph-beam-capsule');
      if(hasVisibleBeam)island.dataset.phoneBeam='true';
      else delete island.dataset.phoneBeam;
      playback();api?.geometry(effectDuration()+60);
    },
    onModeChange:mode=>{if(mode)island.dataset.phoneMode=mode;else delete island.dataset.phoneMode;api?.geometry(effectDuration()+60)},
    onEditChange:editing=>{if(editing)stopFold();else if(!over&&!island.matches(':hover'))scheduleFold()},
    onOpenFromPeek:async targetSubtab=>{if(!open)await expand('click',true);if(open){openTab('phone');if(targetSubtab)phoneHud.setSubtab?.(targetSubtab)}},
    onOpenClipboardVault:async()=>{if(!open)await expand('keyboard',true);if(open){openTab('phone');phoneHud.setSubtab?.('clipboard')}},
    onOpenNotifications:async()=>{if(!open)await expand('keyboard',true);if(open){openTab('alerts')}}
  });
  menuHost.addEventListener('tool-tab',e=>openTab(e.detail),{signal});
  menuHost.addEventListener('tools:copy-settled',()=>{if(!over)scheduleFold()},{signal});
  menuHost.addEventListener('tools:opened',()=>{focusHud.close();phoneHud.close()},{signal});
  document.addEventListener('media-toggle',async e=>{
    if(e.detail!=='bar'||conversion?.active)return;
    if(hud.active){hud.close();dismiss('escape');return}
    focusHud.close();phoneHud.close();tools.close();if(!open)await expand('keyboard',true);
    if(open){hud.open();window.LivingGlass?.sweep?.(island)}
  },{signal});
  const clickAllowed=s=>s.bar_open_trigger!=='hover'&&(s.collapsed_click_through==='interactive'||(s.bar_open_trigger==='click'&&s.collapsed_click_through!=='passthrough_locked'));
  const hoverAllowed=s=>s.bar_open_trigger!=='click'&&s.collapsed_click_through!=='passthrough_locked';
  const speed=()=>({instant:0,fast:.70,slow:1.45})[api.settings.bar_anim_speed]??1;
  let motionGeneration=0,pendingWhy=null,islandAnim=null;
  const effectDuration=()=>{
    if(!api||api.coreReduced)return 0;
    const s=api.settings;
    const base=({quick:270,relaxed:780})[s.animation_speed]??560;
    const ms=Math.round(base*speed());
    return api.quiet?Math.min(150,ms):ms;
  };
  let restingBox=null,layerAnims=[];
  function cancelIslandAnim(){
    islandAnim?.cancel();islandAnim=null;
    for(const anim of layerAnims)anim.cancel();
    layerAnims=[];
    delete island.dataset.closing;
  }
  function canAnimate(){
    return effectDuration()>0 && !api.coreReduced && typeof island.animate==='function';
  }
  function animateIslandGpu(from,alpha=1){
    cancelIslandAnim();
    if(!canAnimate())return;
    const start=from||restTransform();
    const anim=island.animate([{transform:start},{transform:'none'}],
      {duration:Math.min(effectDuration(),380),easing:'cubic-bezier(0.22,1,0.36,1)'});
    islandAnim=anim;
    if(from)layerAnims.push(menuHost.animate([{opacity:alpha},{opacity:1}],{duration:120}));
    anim.onfinish=()=>{if(islandAnim===anim)cancelIslandAnim()};
  }
  function restTransform(){
    const w=island.offsetWidth||1,h=island.offsetHeight||1;
    const box=restingBox||{x:island.offsetLeft+(w-150)/2,y:island.offsetTop,w:150,h:32};
    const dx=box.x+box.w/2-island.offsetLeft-w/2,dy=box.y-island.offsetTop;
    return `translate(${dx}px,${dy}px) scaleX(${box.w/w}) scaleY(${box.h/h})`;
  }
  function interruptClose(){
    if(!island.dataset.closing)return;
    const from=getComputedStyle(island).transform,alpha=getComputedStyle(menuHost).opacity;
    ++motionGeneration;
    animateIslandGpu(from,alpha);
    reopenRemembered();
  }
  function requestExplicitFocus(){
    if(!focusedByInput&&open){focusedByInput=true;focusRequest=api.menuState(true,true);}
    return focusRequest;
  }
  function stopFold(){clearTimeout(fold);fold=null}
  function stopDwell(){clearTimeout(dwell);dwell=null}
  function updateClock(){
    clearTimeout(clock);clock=null;if(!api?.shown||document.hidden||(!open&&!['clock','date'].includes(api.settings.resting_content)))return;
    const t=new Date(),m=String(t.getMinutes()).padStart(2,'0'),h=String(t.getHours()%12||12);
    island.querySelector('.hh').textContent=h;island.querySelector('.mm').textContent=m;
    island.querySelector('.mer').textContent=t.getHours()>=12?'PM':'AM';
    island.querySelector('.rest-clock').textContent=h+':'+m;
    island.querySelector('.bdate').textContent=t.toLocaleDateString(undefined,{weekday:'short',month:'short',day:'numeric'});
    const date=island.querySelector('.rest-date');
    date.textContent=t.toLocaleDateString(undefined,{month:'short',day:'numeric'});date.dateTime=t.getFullYear()+'-'+String(t.getMonth()+1).padStart(2,'0')+'-'+String(t.getDate()).padStart(2,'0');
    const nextMidnight=new Date(t.getFullYear(),t.getMonth(),t.getDate()+1)-t;
    clock=setTimeout(updateClock,(!open&&api.settings.resting_content==='date'?nextMidnight:60000-t.getSeconds()*1000-t.getMilliseconds())+12);
  }
  function playback(){
    if(!api)return;
    const s=api.settings;
    film.update({path:s.live_video_path??null,enabled:s.glass_theme==='live_video',expanded:open||!!conversion?.active,active:api.shown&&!document.hidden,quiet:api.quiet});
    const skinReady=!skinRuntime || skinRuntime.current()?.skin_id===(s.skin_slots?.notch||'default');
    const enabled=api.settingsKnown && skinReady && s.resting_content==='pet' && island.dataset.skinMascot!=='true';
    pet.update({enabled,type:s.pet_type,behavior:s.pet_behavior,quiet:document.documentElement.dataset.s8Quiet==='true',travel:true,
      active:api.shown&&!document.hidden&&!open&&!conversion?.active&&s.resting_content==='pet'&&island.dataset.skinMascot!=='true'&&!strip()&&!opener.hasAttribute('data-track')&&opener.dataset.focus!=='running'&&opener.dataset.phonePeek!=='true'&&opener.dataset.phoneCall!=='true'&&opener.dataset.phoneBeam!=='true'});
  }
  function strip(){return island.dataset.strip==='true'||island.dataset.slim==='true'}
  function triggerHover(inside){island.dataset.triggerHover=String(inside&&!open&&strip())}
  function trigger(first){
    if(open||!strip())return null;
    // Measured in local CSS px. Rust projects this X span onto the signed
    // physical monitor top, then adds hover-only padding (never clickable).
    const target=Math.min(innerWidth,(island.dataset.strip==='true'?85:108)*api.settings.resting_scale_pct/100);
    const center=api.layout?.x??(first.x+first.w/2);
    return {x:Math.max(0,Math.min(innerWidth-target,center-target/2)),y:first.y,
      w:target,h:2,r:1,topRadius:1,ears:0};
  }
  async function expand(why='hover',focus=false) {
    if(conversion?.active)return;stopFold();const s=api.settings;
    if(!api.shown||api.dragging||api.menuOpen||s.collapsed_click_through==='passthrough_locked')return;
    if(why==='hover'&&(suppressUntilLeave||!hoverAllowed(s)))return;
    if(why==='click'&&!clickAllowed(s))return;
    phoneHud.clearPeek();

    if(open){interruptClose();if(focus){void requestExplicitFocus();menu.setOpen(true,true);}return;}
    if(pendingWhy===why)return;
    const generation=++motionGeneration;pendingWhy=null;
    // Optimistically expand on frame 0 without blocking on native IPC round-trip.
    restingBox={x:island.offsetLeft,y:island.offsetTop,w:island.offsetWidth,h:island.offsetHeight};
    open=true;suppressUntilLeave=false;focusedByInput=focus;
    triggerHover(false);island.dataset.s='expanded';opener.inert=true;opener.setAttribute('aria-expanded','true');
    animateIslandGpu();
    menu.setOpen(true,focus);
    reopenRemembered();
    window.LivingGlass?.sweep?.(island);updateClock();playback();api.geometry(0);
    focusRequest=api.menuState(true,focus);
    void focusRequest.then(frame=>{
      if(generation!==motionGeneration)return;
      if(api.native&&!frame&&open){collapse('rejected');}
    });
  }
  function collapse(reason='auto'){
    if(open&&!island.dataset.closing){
      if(reason==='hidden'||reason==='locked'||reason==='rejected'||document.documentElement.classList.contains('share-safe')){
        closedAtMs=0;lastTab='home';scrollPositionsByTab=Object.create(null);
      }else{
        lastTab=visibleTab();rememberTab();closedAtMs=performance.now();
      }
    }
    focusHud.close();phoneHud.close();tools.close();hud.close();
    stopFold();stopDwell();
    if(pendingWhy){++motionGeneration;pendingWhy=null;if(!open)void api.menuState(false);}
    if(!open)return;
    const instant=reason==='hidden'||reason==='rejected'||reason==='locked'||!canAnimate();
    if(island.dataset.closing&&!instant)return;
    const ticket=++motionGeneration,returnFocus=reason==='escape'&&focusedByInput;
    const finish=()=>{
      if(ticket!==motionGeneration)return;
      cancelIslandAnim();
      open=false;focusedByInput=false;
      island.dataset.s='idle';menu.setOpen(false);opener.inert=false;opener.setAttribute('aria-expanded','false');
      if(returnFocus&&api.shown)opener.focus({preventScroll:true});
      void api.menuState(false);
      playback();updateClock();api.geometry(0);
    };
    if(instant){finish();return;}
    const from=getComputedStyle(island).transform,alpha=getComputedStyle(menuHost).opacity;
    cancelIslandAnim();
    island.dataset.closing='1';
    layerAnims.push(menuHost.animate([{opacity:alpha},{opacity:0}],{duration:110,fill:'forwards'}));
    layerAnims.push(opener.animate([{opacity:0},{opacity:1}],{delay:90,duration:110,fill:'both'}));
    islandAnim=island.animate([{transform:from},{transform:restTransform()}],
      {duration:200,easing:'cubic-bezier(.32,0,.2,1)',fill:'forwards'});
    islandAnim.onfinish=finish;
  }
  function dismiss(reason){
    if(!open||api.settings.bar_pin_open)return;
    suppressUntilLeave=over;collapse(reason);
  }
  function scheduleFold(){
    stopFold();if(open&&!tools.hold&&!phoneHud.editing&&!focusHud.editing&&!api.settings.bar_pin_open&&!api.menuOpen&&!api.dragging)
      fold=setTimeout(()=>{if(!over&&!tools.hold&&!phoneHud.editing&&!focusHud.editing&&!api.settings.bar_pin_open)collapse()},api.settings.auto_collapse_delay_ms);
  }
  function hover(inside,ctx){
    api=ctx;over=inside;tools.hover(inside);stopDwell();if(conversion?.active)return;
    if(!open&&(island.dataset.phonePeek==='true'||island.dataset.phoneCall==='true'||island.dataset.phoneBeam==='true')){phoneHud.peekHover?.(inside);return;}
    if(inside){stopFold();if(island.dataset.closing&&!suppressUntilLeave){interruptClose();return;}if(!hoverAllowed(ctx.settings)||suppressUntilLeave)return;
      if(ctx.native||!ctx.settings.hover_expand_delay_ms)expand('hover');
      else dwell=setTimeout(()=>expand('hover'),ctx.settings.hover_expand_delay_ms);
    }else{suppressUntilLeave=false;if(pendingWhy==='hover')collapse('left');scheduleFold();}
  }
  function restoreRequested(){
    if(!api.shown||!api.settingsKnown)return;
    const s=api.settings,launch=!visitedLaunch&&s.bar_open_on_launch;
    visitedLaunch=true;
    if(s.collapsed_click_through==='passthrough_locked'){collapse('locked');return;}
    if(s.bar_pin_open||launch)expand(s.bar_pin_open?'pin':'launch');
  }
  function surface(s,ctx) {
    hud.render();focusHud.sync();phoneHud.sync();if(tools.active)void tools.refresh();
    api=ctx;conversion?.update();menu.update(ctx.quiet?{...s,reduce_motion_mode:'on'}:s);island.dataset.shellBarMotion=s.animation_speed||'normal';island.dataset.barSpeed=s.bar_anim_speed||'standard';
    island.style.setProperty('--bar-speed',String(speed()));
    island.style.setProperty('--bar-panel-width',(s.bar_expanded_width??420)+'px');
    island.style.setProperty('--bar-panel-height',(s.bar_expanded_height??156)+'px');
    island.style.setProperty('--bar-panel-radius',(s.bar_corner_radius??22)+'px');
    island.dataset.shape=s.bar_shape;island.dataset.rest=s.resting_content;
    material.dataset.surface=s.glass_theme;material.classList.toggle('s8-surface',!['obsidian','oled','slate'].includes(s.glass_theme));
    island.dataset.surface=s.glass_theme;
    island.dataset.strip=String(s.hidden_until_hover||s.resting_content==='stealth');
    island.dataset.slim=String(maximized&&s.slim_on_maximized);
    if(!strip())triggerHover(false);
    island.dataset.draggable=String(s.bar_shape==='island'&&s.bar_position==='custom');
    island.style.setProperty('--rest-scale',String(s.resting_scale_pct/100));
    island.style.setProperty('--open-scale',String(s.open_scale_pct/100));
    island.style.setProperty('--rest-radius',(({soft:7,balanced:15,pill:36})[s.corner_roundness]||15)+'px');
    island.style.setProperty('--rim',String(s.rim_intensity_pct/100));
    if(!hoverAllowed(s))stopDwell();
    skinRuntime?.syncFromSettings(s,ctx.quiet);
    restoreRequested();
    if(!ctx.native&&over)hover(true,ctx);else if(fold!==null||(wasPinned&&!s.bar_pin_open&&!over))scheduleFold();
    wasPinned=!!s.bar_pin_open;
    playback();updateClock();
  }
  api=window.ShellRuntime.create('bar',{
    apply:surface,menuItems,conversion:p=>{phoneHud.clearPeek();return conversion?.drag(p)},conversionProgress:p=>conversion?.progress(p),expanded:()=>open||!!conversion?.active,hover,trigger,triggerHover,
    menuClose:p=>{if(phoneHud.active&&p?.reason==='escape'){phoneHud.back();return}if(focusHud.active&&p?.reason==='escape'){focusHud.back();return}if(tools.active&&p?.reason==='escape'){tools.back();return}if((hud.output||hud.mixer)&&p?.reason==="escape"){hud.back();return}if(conversion?.active){if(p?.reason==='escape')void conversion.close();return;}if(p?.reason==='outside'&&(tools.copyHold||phoneHud.copyHold))return;if(p?.reason==='escape'||p?.reason==='outside')dismiss(p.reason)},
    visibility:(shown,ctx)=>{api=ctx;if(!shown){phoneHud.clearPeek();if(conversion?.active)void conversion.close(true);++contextSeq;over=false;suppressUntilLeave=false;triggerHover(false);collapse('hidden');stopDwell();stopFold()}else restoreRequested();playback();updateClock()},
    maximized:(v,ctx)=>{maximized=v;island.dataset.slim=String(v&&ctx.settings.slim_on_maximized);if(!strip())triggerHover(false);playback();ctx.geometry(950)},
    menu:on=>{stopFold();if(!on&&contextWide){contextWide=false;void api.menuState(false,false,true);}if(!on&&!over)scheduleFold()},
    geometry:()=>{
      const w=island.offsetWidth,h=island.offsetHeight,x=island.offsetLeft,y=island.offsetTop;
      const shape=island.dataset.shape;
      const s=api.settings,restScale=(s.resting_scale_pct??100)/100,openScale=(s.open_scale_pct??100)/100;
      const isExp=island.dataset.s==='expanded';
      const rawR=isExp?(s.bar_corner_radius??22)*openScale:(({soft:7,balanced:15,pill:36})[s.corner_roundness]||15)*restScale;
      const r=Math.min(rawR,w/2,h/(shape==='island'?2:1));
      const rawE=shape==='island'||strip()?0:(isExp?22*openScale:10*restScale);
      return {x,y,w,h,r,topRadius:shape==='island'?r:0,ears:Math.min(rawE,h)};
    }
  });
  conversion=window.StartupConversion.connect('bar',document.getElementById('bar-conversion'),()=>api.settings,async()=>{
    phoneHud.clearPeek();cancelIslandAnim();++motionGeneration;pendingWhy=null;stopFold();stopDwell();++contextSeq;api.closeMenu();opener.inert=true;
    await api.menuState(true,false);if(!conversion.active)return;
    island.dataset.converting='true';island.dataset.s='expanded';menuHost.inert=true;api.geometry(effectDuration());playback();updateClock();
  },async(reason)=>{
    ++motionGeneration;
    if(reason?.compression&&!api.settings.bar_pin_open){open=false;focusedByInput=false;suppressUntilLeave=over;menu.setOpen(false);opener.setAttribute('aria-expanded','false');}
    delete island.dataset.converting;menuHost.inert=false;opener.inert=open;island.dataset.s=open?'expanded':'idle';
    if(!open)void api.menuState(false);
    api.geometry(0);playback();updateClock();if(!open)restoreRequested();else if(!over)scheduleFold();
  });
  const trackObserver=new MutationObserver(()=>playback());
  trackObserver.observe(opener,{attributes:true,attributeFilter:['data-track','data-focus','data-phone-peek','data-phone-call','data-phone-beam']});
  const resizeObserver=new ResizeObserver(()=>{if(!islandAnim)api.geometry(0)});
  resizeObserver.observe(island);
  document.addEventListener('visibilitychange',()=>{playback();updateClock()},{signal});
  addEventListener('pagehide',()=>{cancelIslandAnim();clearTimeout(stToastTimer);stToastUnlisten?.();ac.abort();trackObserver.disconnect();resizeObserver.disconnect();stopFold();stopDwell();conversion?.destroy();clearTimeout(clock);phoneHud.destroy();focusHud.destroy();tools.destroy();hud.destroy();menu.destroy();film.destroy();pet.destroy();skinRuntime?.destroy()},{once:true});
  if(!api.native){
    // Demo only. Never add a transparent DOM catcher to the desktop overlay.
    let lastOver=false;
    document.addEventListener('pointermove',e=>{
      const b=island.getBoundingClientRect();
      const visible=e.clientX>=b.left&&e.clientX<=b.right&&e.clientY>=b.top&&e.clientY<=b.bottom;
      const edge=!open&&strip()&&e.clientX>=b.left-24&&e.clientX<=b.right+24&&e.clientY>=0&&e.clientY<=18;
      triggerHover(edge);
      const hit=visible||edge;
      if(hit!==lastOver){lastOver=hit;hover(hit,api)}
    },{signal});
    document.addEventListener('pointerleave',()=>{lastOver=false;triggerHover(false);hover(false,api)},{signal});
  }
  // Capture belongs to the compact opener / draggable bar, never a menu button.
  // Keyboard operations may request foreground input; a hover or launch never does.
  api.bindDrag(island,()=>island.dataset.draggable==='true',on=>{island.classList.toggle('dragging',on);
    if(on)stopDwell();stopFold();if(!on&&!over)scheduleFold()},()=>{if(!open)expand('click',true)});
  opener.addEventListener('keydown',e=>{
    if(!open&&['Enter',' '].includes(e.key)){e.preventDefault();expand('keyboard',true);}
  },{signal});
  opener.addEventListener('click',e=>{if(!open&&e.detail===0)expand('click',true)},{signal});
  menuHost.addEventListener('pointerdown',e=>{if(open&&e.button===0)void requestExplicitFocus()},{signal});
  document.addEventListener('keydown',e=>{
    if(!e.defaultPrevented&&conversion?.active&&e.key==='Escape'){e.preventDefault();void conversion.close();return;}
    if(!e.defaultPrevented&&open&&!api.menuOpen&&e.key==='Escape'){e.preventDefault();dismiss('escape');}
  },{signal});
  if(!api.native)document.addEventListener('pointerdown',e=>{
    if(open&&!island.contains(e.target)&&!api.menuOpen)dismiss('outside');
  },{signal});
  function menuItems(ctx){
    const s=ctx.settings;
    return [
      ['set_dock_enabled',s.dock_enabled?'Hide Floating Dock':'Show Floating Dock',s.dock_enabled?'hide':'show',!s.dock_enabled],
      ['open_settings','Open Settings','settings']
    ];
  }
  island.addEventListener('contextmenu',async e=>{
    e.preventDefault();if(conversion?.active||api.dragging)return;
    const ticket=++contextSeq;const local=island.getBoundingClientRect(),delta=e.clientX-(local.left+local.width/2),dy=e.clientY-local.top;
    contextWide=true;await api.menuState(true,true,true);
    if(ticket!==contextSeq||!api.shown||conversion?.active){if(contextWide){contextWide=false;void api.menuState(false,false,true);}return;}
    const b=island.getBoundingClientRect();api.openMenu({clientX:b.left+b.width/2+delta,clientY:b.top+dy},menuItems(api));
  },{signal});
})();
