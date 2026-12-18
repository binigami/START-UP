/* A standalone WebView with a circular native hit area. Transparent corners and
   the rest of its canvas never become an invisible overlay over other apps. */
(() => {
  'use strict';
  const orb=document.getElementById('orb'),skin=orb.querySelector('.orb-skin'),fx=document.querySelector('.orb-effects');
  const film=window.LiveVideoSurface.mount(document.getElementById('dock-video'));
  const renderer=window.DockSkins.mount(document.getElementById('dock-skin-content'));
  let api=null,hot=false,tiltFrame=0,px=0,py=0,animator=null;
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
      accent:'var(--s8-accent)',paused:document.documentElement.dataset.s8Quiet==='true',active:ctx.shown&&!document.hidden});
  }
  function motion(s,ctx){
    api=ctx;
    const root=document.documentElement;
    root.style.setProperty('--orb-size',s.dock_orb_size_px+'px');
    root.style.setProperty('--orb-alpha',String(s.dock_idle_opacity_pct/100));root.style.setProperty('--orb-pop',String(s.dock_hover_scale_pct/100));
    renderSkin(s,ctx);skin.dataset.pulse=s.dock_idle_pulse?'on':'off';if(ctx.quiet)neutral();
  }
  function neutral(){skin.style.removeProperty('--orb-hot-x');skin.style.removeProperty('--orb-hot-y');orb.style.removeProperty('--tilt-x');orb.style.removeProperty('--tilt-y');}
  function hover(v,ctx){api=ctx;hot=v;orb.dataset.over=String(v);if(!v)neutral();ctx.geometry(530)}
  function visibility(v,ctx){
    api=ctx;renderSkin(ctx.settings,ctx);if(!v){neutral();hover(false,ctx)}
    animator?.cancel();animator=null;
    if(v&&!ctx.quiet){
      animator=orb.animate([{opacity:0,scale:.69},{opacity:1,scale:1.055,offset:.72},{opacity:hot?1:ctx.settings.dock_idle_opacity_pct/100,scale:hot?ctx.settings.dock_hover_scale_pct/100:1}],
        {duration:290,easing:'cubic-bezier(.22,.91,.29,1)'});ctx.geometry(450);
    }
  }
  api=window.ShellRuntime.create('dock',{
    apply:motion,visibility,hover,pulse:()=>effects(true),menuItems,
    geometry:()=>{const b=orb.getBoundingClientRect(),r=Math.min(b.width,b.height)/2;return{x:b.x,y:b.y,w:b.width,h:b.height,r,topRadius:r,ears:0}},
    menu:v=>orb.setAttribute('aria-expanded',String(v)),
    expanded:()=>false
  });
  api.bindDrag(orb,()=>true,on=>{orb.classList.toggle('dragging',on);api.geometry(400)},e=>effects(false,e));
  orb.addEventListener('click',e=>{if(e.detail===0)effects(false,e)});
  if(!api.native){orb.addEventListener('pointerenter',()=>hover(true,api));orb.addEventListener('pointerleave',()=>hover(false,api));}
  orb.addEventListener('pointermove',e=>{
    if(api.quiet||api.dragging)return;
    px=e.clientX;py=e.clientY;if(tiltFrame)return;
    tiltFrame=requestAnimationFrame(()=>{tiltFrame=0;if(!hot)return;const r=orb.getBoundingClientRect(),x=(px-r.left)/r.width-.5,y=(py-r.top)/r.height-.5;
      skin.style.setProperty('--orb-hot-x',(39+24*x)+'%');skin.style.setProperty('--orb-hot-y',(22+18*y)+'%');
      orb.style.setProperty('--tilt-x',(x*2.9)+'px');orb.style.setProperty('--tilt-y',(y*2.9)+'px');
    });
  });
  function menuItems(ctx){
    const s=ctx.settings;
    return [
    ['switch_notch','Switch to Notch','notch',s.bar_enabled&&s.bar_shape==='notch'],
    ['switch_island','Switch to Island','island',s.bar_enabled&&s.bar_shape==='island'],
    ['toggle_bar',(s.bar_enabled?'Hide ':'Show ')+(s.bar_shape==='island'?'Island':'Notch'),s.bar_enabled?'hide':'show'],
    ['open_settings','Open Settings','settings'],['hide_dock','Hide Dock','hide']
  ]}
  function menu(e){api.openMenu(e,menuItems(api))}
  document.addEventListener('visibilitychange',()=>renderSkin(api.settings,api));
  addEventListener('pagehide',()=>{film.destroy();renderer.destroy()},{once:true});
  orb.addEventListener('contextmenu',menu);
  orb.addEventListener('keydown',e=>{if(e.key==='ContextMenu'||(e.shiftKey&&e.key==='F10')){e.preventDefault();const b=orb.getBoundingClientRect();menu({clientX:b.x+b.width/2,clientY:b.bottom})}});
  new ResizeObserver(()=>api.geometry()).observe(orb);
})();
