/* A standalone WebView with a circular native hit area. Transparent corners and
   the rest of its canvas never become an invisible overlay over other apps. */
(() => {
  'use strict';
  const orb=document.getElementById('orb'),skin=orb.querySelector('.orb-skin'),fx=document.querySelector('.orb-effects');
  const film=window.LiveVideoSurface.mount(document.getElementById('dock-video'));
  const renderer=window.DockSkins.mount(document.getElementById('dock-skin-content'));
  const host=document.getElementById('dock-wheel');
  const skinRuntime=window.SkinRuntime?.mount('dock',{
    root:document.documentElement,
    tokenTargets:[document.documentElement,orb],
    emblemHost:document.getElementById('dock-skin-pack-emblem'),
    wheelHost:host,
    orbEl:orb
  });
  let wanted=false,opened=false,seq=0,contextGeneration=0,contextHost=false,hoverTimer=0,hoverBlock=false,down=false,altMove=false,flick=null;
  let conversion=null;
  let api=null,hot=false,tiltFrame=0,px=0,py=0,animator=null;
  const wheel=window.StartupWheel.mount(host,{
    carrier:()=>document.getElementById('anchor'),
    onClose:()=>void setWheel(false,host.contains(document.activeElement)),
    onSelect:slot=>{
      if(['shelf','clipboard'].includes(slot.kind)){tools.open(slot.kind);return}
      if(slot.kind==='media'){tools.close();hud.open();return}
      if(['this_pc','browser','task_manager','downloads','conversions','custom'].includes(slot.kind)){
      if(conversion?.active)return;
      if(!api.native){wheel.notice('Available in the desktop app');return;}
      // Close and restore the old focus first; otherwise our close steals focus from the launched app.
      void setWheel(false).then(()=>window.__TAURI__.core.invoke('wheel_launch',{slotId:slot.id})).catch(e=>{
        if(!conversion?.active && api.shown)void setWheel(true,true).then(()=>wheel.notice(String(e)));});
    }else if(slot.kind==='settings'||slot.kind==='hide_dock'){
        void setWheel(false).then(()=>api.action(slot.kind==='settings'?'open_settings':'set_dock_enabled',slot.kind==='hide_dock'?false:undefined));
      }
    }
  });
  // Both renderers use the one original film/cache. The expanded wheel inherits its sampled rim
  // without opening a second decoder, observer or timer while the Dock is compact.
  const hud=MediaHUD.mount(host.querySelector('.s10-wheel-layer'),'dock',()=>api?.settings);
  const tools=DesktopTools.mount(host.querySelector('.s10-wheel-layer'),'dock',()=>api?.settings,hud,()=>setWheel(true),()=>setWheel(false),()=>conversion,()=>api.action('open_settings'));
  const ac=new AbortController(),signal=ac.signal;
  document.addEventListener('media-toggle',async e=>{
    if(e.detail!=='dock'||conversion?.active)return;
    if(hud.active){await setWheel(false);return}
    tools.close();await setWheel(true,true);
    if(opened)hud.open();
  },{signal});
  function copyTint(){
    for(const key of ['--lv-rgb','--lv-edge-rgb']){const v=orb.style.getPropertyValue(key);if(v)host.style.setProperty(key,v);else host.style.removeProperty(key);}
  }
  const tintWatch=new MutationObserver(copyTint);
  const canClick=()=>api.settings.wheel_trigger!=='hover';
  const canHover=()=>['hover','both'].includes(api.settings.wheel_trigger);
  const root=document.documentElement,anchor=document.getElementById('anchor'),frameTick=()=>new Promise(resolve=>{const guard=setTimeout(resolve,100);requestAnimationFrame(()=>requestAnimationFrame(()=>{clearTimeout(guard);resolve()}))});
  let lockPlan=null,staged=null,closing=Promise.resolve();
  function unlock(){
    lockPlan=null;delete root.dataset.pixelLock;
    for(const k of ['translate','--wheel-ms','--wheel-curve','--pin-x','--pin-y'])anchor.style.removeProperty(k);
    for(const k of ['--wheel-center-x','--wheel-center-y'])host.style.removeProperty(k);
  }
  // Pin the resting face before switching the logical anchor within the stable
  // canvas. It is also continuous if monitor reconfiguration changes its size.
  function pin(p){
    for(const [axis,size,i] of [['x','width',0],['y','height',1]]){
      const c=p.compact[size],h=p.host[size],start=p.compact[axis],finish=p.start[i];
      const k=h===c?0:(finish-start)/(h-c);
      anchor.style.setProperty('--pin-'+axis,'calc('+(100*k)+(i?'vh':'vw')+' + '+(start-k*c)+'px)');
    }
    lockPlan=p;root.dataset.pixelLock='true';
    host.style.setProperty('--wheel-center-x',p.host.x+'px');host.style.setProperty('--wheel-center-y',p.host.y+'px');
    void anchor.getBoundingClientRect();
  }
  async function expandHost(focus,valid){
    if(!lockPlan && api.native && api.layout?.pixel_lock){
      try{
        const p=await window.__TAURI__.core.invoke('wheel_prepare');
        if(!valid())return false;
        if(!p?.compact||!p.host||!p.start?.every(Number.isFinite)||!p.push?.every(Number.isFinite))throw Error('Invalid wheel geometry');
        pin(p);
      }catch(error){console.warn('[dock] Cannot anchor wheel:',error);return false;}
    }
    if(!valid())return false;
    const frame=await api.menuState(true,focus);
    if(!valid())return false;
    if(api.native&&!frame)return false;
    // A real reply acknowledges the stable surface and anchor. On the first
    // paint after placement it is still the resting face; only then toggle CSS.
    if(api.native)await frameTick();
    return valid();
  }
  async function shrinkHost(valid,retraction=Promise.resolve()){
    await retraction;
    if(!valid())return;
    await api.menuState(false);
    if(valid())unlock();
  }
  function paintWheel(v,focus){
    opened=v;root.dataset.wheelOpen=String(v);orb.setAttribute('aria-expanded',String(v||api.menuOpen));orb.tabIndex=v?-1:0;
    const complete=wheel.setOpen(v,{x:-(lockPlan?.push[0]||0),y:-(lockPlan?.push[1]||0)});renderSkin(api.settings,api);
    if(!v)Promise.resolve(complete).then(()=>{if(!wanted){hud.close();tools.close()}});
    if(focus){if(v)wheel.focus();else orb.focus({preventScroll:true});}
    api.geometry(window.StartupWheel.duration(api.settings,v)+85);
    return complete;
  }
  async function setWheel(v,focus=false){
    if(v&&conversion?.active)return;
    if(wanted===v){if(v&&focus&&opened){await api.menuState(true,true);wheel.focus();}return v?staged:closing;}
    wanted=v;const ticket=++seq;clearTimeout(hoverTimer);
    const valid=()=>ticket===seq&&!conversion?.active;
    if(!v){
      closing=(async()=>{hoverBlock=true;flick=null;root.dataset.wheelExit='true';
        const retraction=paintWheel(false,focus);
        if(valid()&&!wanted)await shrinkHost(valid,retraction);
        if(valid())delete root.dataset.wheelExit;})();
      return closing;
    }
    delete root.dataset.wheelExit;
    if(!api.shown||api.menuOpen||contextHost){wanted=false;return;}
    staged=(async()=>{
      // A newly shown face must stay visible while the logical anchor changes.
      animator?.cancel();animator=null;
      if(!await expandHost(focus,valid)){
        if(valid()){wanted=false;await shrinkHost(valid);}
        return;
      }
      if(valid())void paintWheel(true,focus);
    })();return staged;
  }
  function effects(locate,e){
    if(!api.shown)return;
    const span=document.createElement('i');span.className='orb-ring';fx.append(span);
    const duration=api.quiet?150:locate?560:350;
    if(!api.quiet){
      const clip=document.createElement('i'),drop=document.createElement('i');clip.className='orb-effect-origin';drop.className='orb-splash';
      const r=orb.getBoundingClientRect(),x=e&&e.detail!==0?e.clientX-r.left:r.width/2,y=e&&e.detail!==0?e.clientY-r.top:r.height/2;
      drop.style.setProperty('left',100*x/r.width+'%');drop.style.setProperty('top',100*y/r.height+'%');clip.append(drop);fx.append(clip);
      drop.animate([{scale:0,opacity:.9},{scale:2.4,opacity:0}],{duration,easing:'cubic-bezier(.18,.73,.23,1)'}).finished.then(()=>clip.remove()).catch(()=>clip.remove());
    }
    span.animate([{scale:1,opacity:1},{scale:api.quiet?1:locate?1.46:1.26,opacity:0}],
      {duration,easing:'cubic-bezier(.16,.72,.3,1)'}).finished.then(()=>span.remove()).catch(()=>span.remove());
  }
  function renderSkin(s,ctx){
    const theme=s.dock_match_bar_theme?s.glass_theme:s.dock_glass_theme;
    film.update({path:s.live_video_path??null,enabled:theme==='live_video',expanded:false,active:ctx.shown&&!document.hidden,quiet:ctx.quiet});
    skin.dataset.surface=theme;skin.classList.toggle('s8-surface',!['obsidian','oled','slate'].includes(theme));
    renderer.update({skin:s.dock_skin,petType:s.dock_pet_follows_bar?s.pet_type:s.dock_pet_type,behavior:s.pet_behavior,
      wheelOpen:opened,accent:'var(--s8-accent)',paused:document.documentElement.dataset.s8Quiet==='true',active:ctx.shown&&!document.hidden});
    tintWatch.disconnect();
    if(opened&&theme==='live_video'){copyTint();tintWatch.observe(orb,{attributes:true,attributeFilter:['style']});}
    else {host.style.removeProperty('--lv-rgb');host.style.removeProperty('--lv-edge-rgb');}
  }
  function rootPad(s){document.documentElement.style.setProperty('--safe-wheel-gutter',(2*Math.min(32,Math.max(0,s.wheel_safe_padding_px??8)))+'px');}
  function motion(s,ctx){
    api=ctx;conversion?.update();
    rootPad(s);wheel.update(s);hud.render();if(tools.active)void tools.refresh();host.style.setProperty('--wheel-diameter',2*window.StartupWheel.radius(s)+'px');
    orb.title=s.wheel_release_to_select?'Press and flick to select; Alt-drag to move.':'Drag to move; right-click for options.';
    const root=document.documentElement;
    root.style.setProperty('--orb-size',s.dock_orb_size_px+'px');
    root.style.setProperty('--orb-alpha',String(s.dock_idle_opacity_pct/100));root.style.setProperty('--orb-pop',String(s.dock_hover_scale_pct/100));
    renderSkin(s,ctx);skinRuntime?.syncFromSettings(s,ctx.quiet);skin.dataset.pulse=s.dock_idle_pulse?'on':'off';if(ctx.quiet)neutral();
  }
  function neutral(){skin.style.removeProperty('--orb-hot-x');skin.style.removeProperty('--orb-hot-y');orb.style.removeProperty('--tilt-x');orb.style.removeProperty('--tilt-y');}
  function hover(v,ctx){
    api=ctx;hot=v;tools.hover(v);orb.dataset.over=String(v);clearTimeout(hoverTimer);
    if(!v){hoverBlock=false;neutral();}
    else if(!hoverBlock&&!wanted&&canHover()&&ctx.shown){
      // A brief intent grace lets a drag begin without moving the window underneath the pointer.
      hoverTimer=setTimeout(()=>{if(hot&&!down&&!ctx.dragging&&!ctx.menuOpen&&!contextHost&&ctx.shown)void setWheel(true);},120);
    }
    ctx.geometry(530);
  }
  function visibility(v,ctx){
    api=ctx;renderSkin(ctx.settings,ctx);if(!v){if(conversion?.active)void conversion.close(true);contextGeneration++;clearTimeout(hoverTimer);if(wanted)void setWheel(false);neutral();hover(false,ctx)}
    animator?.cancel();animator=null;
    if(v&&!ctx.quiet){
      animator=orb.animate([{opacity:0,scale:.69},{opacity:1,scale:1.055,offset:.72},{opacity:hot?1:ctx.settings.dock_idle_opacity_pct/100,scale:hot?ctx.settings.dock_hover_scale_pct/100:1}],
        {duration:290,easing:'cubic-bezier(.22,.91,.29,1)'});ctx.geometry(450);
    }
  }
  api=window.ShellRuntime.create('dock',{
    apply:motion,visibility,hover,
    layout:l=>{if(lockPlan&&wanted&&opened&&(Math.abs(l.width-lockPlan.host.width)>1||Math.abs(l.height-lockPlan.host.height)>1||Math.abs(l.x-lockPlan.host.x)>1||Math.abs(l.y-lockPlan.host.y)>1))void setWheel(false);},conversion:p=>conversion?.drag(p),conversionProgress:p=>conversion?.progress(p),pulse:()=>effects(true),menuItems,
    geometry:()=>{
      const circle=(n,shape='circle')=>{const b=n.getBoundingClientRect(),r=Math.min(b.width,b.height)/2;
        return {x:b.x,y:b.y,w:b.width,h:b.height,r,topRadius:r,ears:0,shape};};
      const face=circle(orb),extra=[];
      const menu=conversion?.active?document.querySelector('#dock-conversion .s9-wheel'):host;
      const layer=menu?.querySelector('.s10-wheel-layer');
      if(layer&&menu.dataset.phase!=='closed'&&Number(getComputedStyle(layer).opacity)>.001){
        // Rotation of a circle must not inflate its hit box into the SVG's
        // bounding square. The CTM supplies the real scale and center.
        const art=layer.querySelector('svg'),m=art?.getScreenCTM();
        if(m){const c=new DOMPoint(150,150).matrixTransform(m),r=150*Math.hypot(m.a,m.b);
          extra.push({x:c.x-r,y:c.y-r,w:2*r,h:2*r,r,topRadius:r,ears:0,angle:Math.atan2(m.b,m.a),shape:menu.dataset.shape==='squircle'?'squircle':'circle'});}
      }
      const feedback=document.querySelector('#dock-conversion .cv-feedback');
      if(feedback&&feedback.getClientRects().length&&feedback.textContent.trim()&&getComputedStyle(feedback).visibility==='visible'){
        const b=feedback.getBoundingClientRect();
        if(b.width>0&&b.height>0)extra.push({x:b.x,y:b.y,w:b.width,h:b.height,r:6,topRadius:6,ears:0});
      }
      return {...face,extra};
    },
    menu:v=>{
      orb.setAttribute('aria-expanded',String(v||opened));
      if(!v&&contextHost){contextHost=false;void api.menuState(false,false,true);}
    },
    menuClose:payload=>{if(tools.active&&payload?.reason==='escape'){tools.back();return}if(hud.active&&payload?.reason==="escape"){hud.back();return}if(conversion?.active){if(payload?.reason==='escape')void (conversion.working&&!conversion.splitting?conversion.suspend():conversion.close());return;}if(wanted)void setWheel(false,payload?.reason==='escape' && host.contains(document.activeElement));},
    expanded:()=>opened||!!conversion?.active
  });
  conversion=window.StartupConversion.connect('wheel',document.getElementById('dock-conversion'),()=>api.settings,async()=>{
    ++contextGeneration;clearTimeout(hoverTimer);hoverBlock=true;flick=null;api.closeMenu();
    wanted=false;const ticket=++seq;if(opened)void paintWheel(false,false);
    document.documentElement.dataset.converting='true';delete document.documentElement.dataset.wheelExit;
    await expandHost(false,()=>ticket===seq&&conversion.active);api.geometry(550);return {x:0,y:0};
  },async()=>{const ticket=++seq;await shrinkHost(()=>ticket===seq&&!conversion.active&&!wanted);if(!conversion.active)delete root.dataset.converting;api.geometry(280);});
  // Capture ownership is retained by the compact orb for a press–flick gesture even
  // after the native HWND grows. Compare screen positions so edge clamps cannot turn a tap into a flick.
  orb.addEventListener('pointerdown',e=>{
    if(e.button!==0||conversion?.active)return;
    down=true;altMove=e.altKey;clearTimeout(hoverTimer);
    if(!altMove&&canClick()&&api.settings.wheel_release_to_select&&!api.menuOpen){
      flick={id:e.pointerId,x:e.screenX,y:e.screenY,ready:setWheel(true,true)};
    }
  },{capture:true,signal});
  api.bindDrag(orb,()=>altMove||!flick,on=>{orb.classList.toggle('dragging',on);api.geometry(400)},e=>{
    effects(false,e);
    if(flick&&flick.id===e.pointerId){
      const f=flick;flick=null;
      if(Math.hypot(e.screenX-f.x,e.screenY-f.y)>=6)void f.ready.then(()=>{if(opened)wheel.release(e)});
    }else if(canClick()&&!altMove)void setWheel(true,true);
  },()=>closing);
  orb.addEventListener('pointermove',e=>{if(flick?.id===e.pointerId&&opened)wheel.track(e)},{signal});
  window.addEventListener('startup:conversion-back',()=>{if(api.shown)void setWheel(true,true)},{signal});
  window.addEventListener('startup:conversion-launcher',async()=>{if(!conversion?.working)return;await conversion.suspend();if(api.shown)void setWheel(true,true);},{signal});
  window.addEventListener('startup:conversion-status',e=>{if(e.detail?.running)orb.title=e.detail.message||'Converting…';else motion(api.settings,api);},{signal});
  const lift=()=>{down=false;altMove=false;};
  orb.addEventListener('pointerup',lift,{signal});orb.addEventListener('pointercancel',()=>{lift();flick=null;},{signal});
  orb.addEventListener('click',e=>{if(e.detail===0){effects(false,e);void setWheel(true,true);}},{signal});
  host.addEventListener('pointerdown',e=>{
    if(e.isPrimary&&e.button===0&&opened&&api.native&&!document.hasFocus())void api.menuState(true,true);
  },{signal});
  document.addEventListener('pointerdown',e=>{
    if(wanted&&e.button===0&&!host.contains(e.target)&&!orb.contains(e.target)&&!api.menuOpen)void setWheel(false);
  },{capture:true,signal});
  document.addEventListener('keydown',e=>{if(e.key==='Escape'&&conversion?.active){e.preventDefault();void (conversion.working&&!conversion.splitting?conversion.suspend():conversion.close());return;}if(e.key==='Escape'&&wanted&&!api.menuOpen){e.preventDefault();void setWheel(false,true);}},{signal});
  window.addEventListener('blur',()=>{flick=null;down=false;},{signal});
  if(!api.native){orb.addEventListener('pointerenter',()=>hover(true,api),{signal});orb.addEventListener('pointerleave',()=>hover(false,api),{signal});}
  orb.addEventListener('pointermove',e=>{
    if(api.quiet||api.dragging)return;
    px=e.clientX;py=e.clientY;if(tiltFrame)return;
    tiltFrame=requestAnimationFrame(()=>{tiltFrame=0;if(!hot)return;const r=orb.getBoundingClientRect(),x=(px-r.left)/r.width-.5,y=(py-r.top)/r.height-.5;
      skin.style.setProperty('--orb-hot-x',(39+24*x)+'%');skin.style.setProperty('--orb-hot-y',(22+18*y)+'%');
      orb.style.setProperty('--tilt-x',(x*2.9)+'px');orb.style.setProperty('--tilt-y',(y*2.9)+'px');
    });
  },{signal});
  function menuItems(ctx){
    const s=ctx.settings;
    return [
    ['set_bar_enabled',(s.bar_enabled?'Hide ':'Show ')+(s.bar_shape==='island'?'Island':'Notch'),s.bar_enabled?'hide':'show',!s.bar_enabled],
    ['open_settings','Open Settings','settings'],['set_dock_enabled','Hide Dock','hide',false]
  ]}
  async function menu(e){
    e.preventDefault?.();if(api.dragging||conversion?.active)return;
    const ticket=++contextGeneration;clearTimeout(hoverTimer);hoverBlock=true;
    if(wanted)await setWheel(false);
    if(!api.shown||ticket!==contextGeneration)return;
    contextHost=true;
    await api.menuState(true,true,true);
    if(ticket!==contextGeneration||!api.shown||conversion?.active){if(!api.shown&&contextHost){contextHost=false;void api.menuState(false,false,true);}return;}
    const frame=api.layout;
    api.openMenu({clientX:api.native?(frame?.x??innerWidth/2):e.clientX,clientY:api.native?(frame?.y??innerHeight/2):e.clientY},menuItems(api));
  }
  const resizeObserver=new ResizeObserver(()=>api.geometry());
  resizeObserver.observe(orb);
  document.addEventListener('visibilitychange',()=>renderSkin(api.settings,api),{signal});
  addEventListener('pagehide',()=>{ac.abort();resizeObserver.disconnect();clearTimeout(hoverTimer);conversion?.destroy();tintWatch.disconnect();tools.destroy();film.destroy();renderer.destroy();hud.destroy();wheel.destroy();skinRuntime?.destroy()},{once:true});
  orb.addEventListener('contextmenu',menu,{signal});host.addEventListener('contextmenu',menu,{signal});
  orb.addEventListener('keydown',e=>{if(e.key==='ContextMenu'||(e.shiftKey&&e.key==='F10')){e.preventDefault();const b=orb.getBoundingClientRect();menu({clientX:b.x+b.width/2,clientY:b.bottom})}},{signal});
})();
