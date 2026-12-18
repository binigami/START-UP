/* The desktop state machine listens to native dwell edges even when click-through
   prevents DOM enter/leave. Browser-only previews use a cancellable timer. */
(() => {
  'use strict';
  const island=document.getElementById('island'),material=island.querySelector('.bar-material');
  const film=window.LiveVideoSurface.mount(document.getElementById('bar-video'));
  const pet=window.NotchPets.mount(document.getElementById('bar-pet'),{active:false});
  let api=null,open=false,over=false,maximized=false,fold=null,dwell=null,clock=null;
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
    film.update({path:s.live_video_path??null,enabled:s.glass_theme==='live_video',expanded:open,active:api.shown&&!document.hidden,quiet:api.quiet});
    pet.update({type:s.pet_type,behavior:s.pet_behavior,quiet:document.documentElement.dataset.s8Quiet==='true',travel:true,
      active:api.shown&&!document.hidden&&!open&&s.resting_content==='pet'&&!strip()});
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
  function expand() {
    stopFold();if(!api.shown||open||api.dragging||api.menuOpen||api.settings.collapsed_click_through==='passthrough_locked')return;
    open=true;triggerHover(false);island.dataset.s='expanded';updateClock();playback();api.geometry(1050);
    if(!api.quiet) island.querySelectorAll('.hh,.mm,.bdate,.hint').forEach((el,i)=>
      el.animate([{opacity:0,translate:'0 9px'},{opacity:1,translate:'0 0'}],
        {duration:400,delay:100+35*i,fill:'backwards',easing:'cubic-bezier(.22,1,.36,1)'}));
  }
  function collapse(){stopFold();stopDwell();if(!open)return;
    open=false;island.dataset.s='idle';playback();updateClock();api.geometry(1050);}
  function scheduleFold(){stopFold();if(open&&!api.menuOpen&&!api.dragging)fold=setTimeout(collapse,api.settings.auto_collapse_delay_ms)}
  function hover(inside,ctx){
    api=ctx;over=inside;stopDwell();
    if(inside){stopFold();if(ctx.native)expand();else if(ctx.settings.hover_expand_delay_ms)dwell=setTimeout(expand,ctx.settings.hover_expand_delay_ms);else expand();}
    else scheduleFold();
  }
  function surface(s,ctx) {
    api=ctx;island.dataset.shape=s.bar_shape;island.dataset.rest=s.resting_content;
    material.dataset.surface=s.glass_theme;material.classList.toggle('s8-surface',!['obsidian','oled','slate'].includes(s.glass_theme));
    island.dataset.surface=s.glass_theme;
    island.dataset.strip=String(s.hidden_until_hover||s.resting_content==='stealth');
    island.dataset.slim=String(maximized&&s.slim_on_maximized);
    if(!strip())triggerHover(false);
    island.dataset.draggable=String(s.bar_shape==='island'&&s.bar_position==='custom');
    island.style.setProperty('--rest-scale',String(s.resting_scale_pct/100));
    island.style.setProperty('--open-scale',String(s.open_scale_pct/100));
    island.style.setProperty('--roundness',String(({soft:.68,balanced:1,pill:2.2})[s.corner_roundness]||1));
    island.style.setProperty('--rim',String(s.rim_intensity_pct/100));
    if(s.collapsed_click_through==='passthrough_locked')collapse();
    if(!ctx.native&&over)hover(true,ctx);else if(fold!==null)scheduleFold();
    playback();updateClock();
  }
  api=window.ShellRuntime.create('bar',{
    apply:surface,expanded:()=>open,hover,trigger,triggerHover,
    visibility:(shown,ctx)=>{api=ctx;if(!shown){over=false;triggerHover(false);collapse();stopDwell();stopFold()}playback();updateClock()},
    maximized:(v,ctx)=>{maximized=v;island.dataset.slim=String(v&&ctx.settings.slim_on_maximized);if(!strip())triggerHover(false);playback();ctx.geometry(950)},
    menu:on=>{stopFold();if(!on&&!over)scheduleFold()},
    geometry:()=>{const b=island.getBoundingClientRect(),s=getComputedStyle(island),r=Math.min(parseFloat(s.borderBottomLeftRadius)||0,b.width/2,b.height/(island.dataset.shape==='island'?2:1));
      return {x:b.x,y:b.y,w:b.width,h:b.height,r,topRadius:island.dataset.shape==='island'?r:0,ears:Math.min(parseFloat(s.getPropertyValue('--e'))||0,b.height)}}
  });
  document.addEventListener('visibilitychange',()=>{playback();updateClock()});
  addEventListener('pagehide',()=>{stopFold();stopDwell();clearTimeout(clock);film.destroy();pet.destroy()},{once:true});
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
    });
    document.addEventListener('pointerleave',()=>{lastOver=false;triggerHover(false);hover(false,api)});
  }
  api.bindDrag(island,()=>island.dataset.draggable==='true',on=>{island.classList.toggle('dragging',on);stopFold();if(!on&&!over)scheduleFold()});
  island.addEventListener('contextmenu',e=>api.openMenu(e,[
    api.settings.bar_shape==='notch'?['switch_island','Switch to Island','island']:['switch_notch','Switch to Notch','notch'],
    ['toggle_dock',api.settings.dock_enabled?'Hide Floating Dock':'Show Floating Dock',api.settings.dock_enabled?'hide':'show'],
    ['open_settings','Open Settings','settings']
  ]));
  new ResizeObserver(()=>api.geometry()).observe(island);
})();
