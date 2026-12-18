/* Shared plumbing for the two independent, static Win32 shells.
   Everything visible is CSS/DOM. Only the privileged backend decides where an HWND may move. */
(() => {
  'use strict';
  const root = document.documentElement;
  const native = !!window.__TAURI__?.core?.invoke;
  const media = matchMedia('(prefers-reduced-motion: reduce)');
  const base = {
    bar_enabled:true,bar_shape:'notch',bar_position:'center',bar_edge_margin_px:16,island_top_offset_px:10,
    resting_content:'pet',pet_type:'cat',pet_behavior:'auto',resting_scale_pct:100,open_scale_pct:100,corner_roundness:'balanced',glass_theme:'obsidian',
    accent_color:'ice_blue',rim_intensity_pct:100,collapsed_click_through:'interactive',hover_expand_delay_ms:0,
    auto_collapse_delay_ms:350,hidden_until_hover:false,slim_on_maximized:false,animation_speed:'normal',
    motion_profile:'fluid',reduce_motion_mode:'system',dock_enabled:false,dock_orb_size_px:54,
    dock_idle_opacity_pct:88,dock_hover_scale_pct:106,dock_snap_edges:true,dock_match_bar_theme:true,
    dock_glass_theme:'obsidian',dock_accent_color:'cyan',dock_idle_pulse:true,
    dock_skin:'icon_orb',dock_pet_follows_bar:true,dock_pet_type:'cat'
  };
  const material = {obsidian:['#222837','#090b12'],oled:['#141419','#000000'],slate:['#465163','#1c2430']};
  const css = (n,v) => root.style.setProperty(n,String(v));
  const cap = (n,lo,hi) => Math.max(lo, Math.min(hi,n));
  const invoke = (cmd,args={}) => window.__TAURI__.core.invoke(cmd,args);
  const warn = (cmd,e) => console.warn('[shell] Rust '+cmd+' failed:',e);
  const icon = id => {
    const svg=document.createElementNS('http://www.w3.org/2000/svg','svg'),use=document.createElementNS(svg.namespaceURI,'use');
    svg.setAttribute('aria-hidden','true');use.setAttribute('href','./shell-icons.svg#'+id);svg.append(use);return svg;
  };
  function create(kind,hooks) {
    let settings={...base},layout=null,shown=!native,menu=null,menuPoint=null;
    let geometryCache='',sending=false,changed=false,geomTimer=null,until=0,dragging=false;
    let settingsRev=0,layoutRev=0,visibilityRev=0;
    const unlisten=[];
    const api={ get settings(){return settings},get layout(){return layout},get shown(){return shown},
      get native(){return native},get menuOpen(){return !!menu},get dragging(){return dragging},
      get quiet(){return root.dataset.quiet==='true'},geometry,closeMenu,openMenu,apply,position,action,bindDrag };
    function apply(value) {
      if(!value || typeof value!=='object')return;
      settings={...base,...value};
      const s=settings, own=kind==='dock'&&!s.dock_match_bar_theme;
      if(s.resting_content==='cat')s.resting_content='pet'; // Browser preview of a Step 7 snapshot.
      root.dataset.accent=own?s.dock_accent_color:s.accent_color;
      const theme=own?s.dock_glass_theme:s.glass_theme, [top,bottom]=material[theme]||material.obsidian;
      root.dataset.quiet=String(s.motion_profile==='battery'||s.reduce_motion_mode==='on'||(s.reduce_motion_mode==='system'&&media.matches));
      root.dataset.s8Quiet=String(root.dataset.quiet==='true'||media.matches);root.dataset.profile=s.motion_profile;root.dataset.motionMode=s.reduce_motion_mode;
      root.dataset.glass=theme;css('--shell-rgb','var(--s8-accent-rgb,150 175 255)');css('--shell-top',top);css('--shell-base',bottom);
      css('--motion-speed',s.animation_speed==='relaxed'?1.32:s.animation_speed==='quick'?.66:1);
      hooks.apply?.(s,api);if(!native)position(null);if(menu&&hooks.menuItems){const point=menuPoint;openMenu({clientX:point.x,clientY:point.y},hooks.menuItems(api))}geometry(1000);
    }
    function position(payload){
      const w=innerWidth,h=innerHeight,s=settings;
      layout=payload && Number.isFinite(payload.x)&&Number.isFinite(payload.y)? payload :
        kind==='dock'?{x:w/2,y:h/2,width:w,height:h}:
        {x:s.bar_position==='left'?s.bar_edge_margin_px+75*s.resting_scale_pct/100:s.bar_position==='right'?w-s.bar_edge_margin_px-75*s.resting_scale_pct/100:w/2,
          y:s.bar_shape==='island'?s.island_top_offset_px:0,width:w,height:h};
      css('--anchor-x',layout.x+'px');css('--anchor-y',layout.y+'px');
      hooks.layout?.(layout,api);if(menu)placeMenu();geometry(800);
    }
    function visibility(v) {
      shown=!!v;root.dataset.shown=String(shown);if(!shown)closeMenu();
      hooks.visibility?.(shown,api); if(shown)geometry(360);
    }
    function geometry(duration=0){
      if(!native)return;
      until=Math.max(until,performance.now()+duration);
      if(geomTimer!==null)return;
      const sample=()=>{
        geomTimer=null;
        const first=hooks.geometry?.();if(!first)return;
        const regions=[first];
        if(menu) {
          const m=menu.getBoundingClientRect();
          if(m.width&&m.height)regions.push({x:m.x,y:m.y,w:m.width,h:m.height,r:13,topRadius:13,ears:0});
        }
        const data={regions,expanded:!!hooks.expanded?.(),menuOpen:!!menu,trigger:hooks.trigger?.(first)??null};
        const key=JSON.stringify(data);
        if(sending){changed=true;} else if(key!==geometryCache){
          sending=true;geometryCache=key;
          invoke('shell_geometry',data).catch(e=>{geometryCache='';warn('shell_geometry',e)}).finally(()=>{
            sending=false;if(changed){changed=false;geometry()}
          });
        }
        if(performance.now()<until)geomTimer=setTimeout(sample,40);
      };
      geomTimer=setTimeout(sample,0);
    }
    function closeMenu() {
      if(!menu)return;
      menu.remove();menu=null;menuPoint=null;hooks.menu?.(false);geometry(220);
    }
    function placeMenu(){
      if(!menu||!menuPoint)return;
      const m={w:menu.offsetWidth,h:menu.offsetHeight},pad=3;
      const x=cap(menuPoint.x+4,pad,Math.max(pad,innerWidth-m.w-pad));
      const above=menuPoint.y+5+m.h>innerHeight && menuPoint.y-m.h-5>=0;
      const y=cap(above?menuPoint.y-m.h-5:menuPoint.y+5,pad,Math.max(pad,innerHeight-m.h-pad));
      menu.style.setProperty('left',x+'px');menu.style.setProperty('top',y+'px');
      menu.style.setProperty('--menu-pivot',cap(menuPoint.x-x,0,m.w)+'px '+(above?'100%':'0%'));geometry(220);
    }
    async function action(a) {
      closeMenu();
      if(native) {try{await invoke('shell_action',{action:a})}catch(e){warn('shell_action',e)}return;}
      // Standalone browser demo: never fake a native settings write.
      if(a==='open_settings'){location.assign('./settings.html');return;}
      if(a==='switch_island'||a==='switch_notch')apply({...settings,bar_shape:a==='switch_island'?'island':'notch',bar_enabled:true});
      else if(a==='toggle_bar')apply({...settings,bar_enabled:!settings.bar_enabled});
      else if(a==='toggle_dock'||a==='hide_dock') {apply({...settings,dock_enabled:a==='toggle_dock'?!settings.dock_enabled:false});if(a==='hide_dock'&&kind==='dock')visibility(false)}
    }
    function openMenu(e,items) {
      e.preventDefault?.();if(dragging)return;
      closeMenu();menuPoint={x:e.clientX,y:e.clientY};
      const panel=document.createElement('section');menu=panel;panel.className='shell-pop live-shell-menu';
      panel.addEventListener('contextmenu',ev=>ev.preventDefault());
      panel.setAttribute('role','menu');panel.setAttribute('aria-label',kind==='dock'?'Floating Dock menu':'Bar menu');
      const head=document.createElement('header'),title=document.createTextNode('SURFACE'),tag=document.createElement('small');
      tag.textContent=kind==='dock'?'FLOATING DOCK':settings.bar_shape.toUpperCase();head.append(document.createElement('i'),title,tag);panel.append(head);
      items.forEach(([id,label,symbol,active])=>{
        const b=document.createElement('button'),t=document.createElement('span');
        b.type='button';b.setAttribute('role','menuitem');t.textContent=label;b.append(icon(symbol),t);
        if(active){const dot=document.createElement('i');dot.className='shell-current';b.append(dot);b.setAttribute('aria-current','true')}
        b.addEventListener('pointermove',ev=>{const r=b.getBoundingClientRect();b.style.setProperty('--hot-x',(ev.clientX-r.left)+'px');b.style.setProperty('--hot-y',(ev.clientY-r.top)+'px')});
        b.addEventListener('pointerdown',ev=>{if(api.quiet)return;
          const ink=document.createElement('i'),box=b.getBoundingClientRect();ink.className='shell-click-ink';
          ink.style.setProperty('width','24px');ink.style.setProperty('height','24px');ink.style.setProperty('left',ev.clientX-box.left+'px');ink.style.setProperty('top',ev.clientY-box.top+'px');b.append(ink);
          ink.animate([{scale:0,opacity:1},{scale:8,opacity:0}],{duration:320}).finished.then(()=>ink.remove()).catch(()=>ink.remove())});
        b.addEventListener('click',()=>void action(id));panel.append(b);
      });
      document.body.append(panel);placeMenu();panel.querySelector('button')?.focus({preventScroll:true});hooks.menu?.(true);geometry(260);
    }
    function bindDrag(el,allowed,onDrag,onTap) {
      let press=null,queue=Promise.resolve(),moving=false,raf=0;
      const dispatch=phase=>{if(native)queue=queue.then(()=>invoke('shell_drag',{phase})).catch(e=>warn('shell_drag',e));return queue;};
      function finish(e,cancel) {
        if(!press||press.id!==e.pointerId)return;
        const p=press;press=null;if(raf)cancelAnimationFrame(raf);raf=0;
        if(el.hasPointerCapture?.(p.id))el.releasePointerCapture(p.id);
        if(dragging){dragging=false;onDrag?.(false);dispatch(cancel?'cancel':'end');if(cancel&&!native)position({x:p.lx,y:p.ly,width:innerWidth,height:innerHeight});geometry(650);}
        else if(!cancel)onTap?.(e);
        el.classList.remove('pressing');
      }
      el.addEventListener('pointerdown',e=>{
        if(e.button!==0||press||menu)return;
        press={id:e.pointerId,x:e.screenX,y:e.screenY,lx:layout?.x??innerWidth/2,ly:layout?.y??innerHeight/2,can:!!allowed()};
        el.classList.add('pressing');el.setPointerCapture?.(e.pointerId);
      });
      el.addEventListener('pointermove',e=>{
        if(!press||press.id!==e.pointerId||!press.can)return;
        const dx=e.screenX-press.x,dy=e.screenY-press.y;
        if(!dragging&&Math.hypot(dx,dy)<3)return;
        if(!dragging){dragging=true;onDrag?.(true);dispatch('start')}
        if(native){
          if(!raf&&!moving)raf=requestAnimationFrame(()=>{raf=0;if(!dragging)return;moving=true;dispatch('move').finally(()=>{moving=false})});
        } else {
          const r=el.getBoundingClientRect(),x=cap(press.lx+dx,r.width/2,innerWidth-r.width/2),
            y=cap(press.ly+dy,kind==='dock'?r.height/2:0,innerHeight-(kind==='dock'?r.height/2:r.height));
          position({x,y,width:innerWidth,height:innerHeight});
        }
      });
      el.addEventListener('pointerup',e=>finish(e,false));el.addEventListener('lostpointercapture',e=>finish(e,true));
      el.addEventListener('pointercancel',e=>finish(e,true));
      // Native capture is not available after an OS-level blur/menu transfer.
      addEventListener('blur',()=>{if(press)finish({pointerId:press.id},true)});
    }
    document.addEventListener('pointerdown',e=>{if(menu&&!menu.contains(e.target))closeMenu()},true);
    document.addEventListener('keydown',e=>{
      if(!menu)return;
      if(e.key==='Escape'){e.preventDefault();closeMenu();return;}
      const buttons=[...menu.querySelectorAll('button')],idx=buttons.indexOf(document.activeElement);
      if(['ArrowDown','ArrowUp','Home','End'].includes(e.key)){
        e.preventDefault();buttons[e.key==='Home'?0:e.key==='End'?buttons.length-1:(idx+(e.key==='ArrowDown'?1:-1)+buttons.length)%buttons.length].focus();
      }
    });
    addEventListener('blur',closeMenu);
    addEventListener('resize',()=>{if(!native)position(null);else{if(menu)placeMenu();geometry(180)}});
    media.addEventListener('change',()=>apply(settings));
    apply(settings);position(null);visibility(!native);hooks.ready?.(api);
    if(native){
      (async()=>{
        async function listen(name,cb){
          // A scoped listener never consumes the other shell's pointer or visibility.
          const opts=name==='settings:updated'?undefined:{target:kind==='dock'?'dock':'notch'};
          unlisten.push(await window.__TAURI__.event.listen(name,e=>cb(e.payload),opts));
        }
        try{
          await Promise.all([
            listen('settings:updated',s=>{settingsRev++;apply(s)}),
            listen('shell:layout',p=>{layoutRev++;position(p)}),
            listen('shell:visibility',v=>{visibilityRev++;visibility(v)}),
            listen('shell:hover',p=>hooks.hover?.(!!p?.inside,api)),
            listen('shell:outside',closeMenu),
            listen('shell:maximized',v=>hooks.maximized?.(!!v,api)),
            ...(kind==='dock'?[listen('dock:pulse',()=>hooks.pulse?.(api))]:[listen('notch:trigger-hover',v=>hooks.triggerHover?.(!!v,api))])
          ]);
          const r=settingsRev;const initial=await invoke('settings_get');if(r===settingsRev)apply(initial);
          const lr=layoutRev,vr=visibilityRev,frame=await invoke('shell_ready');
          if(lr===layoutRev && frame)position(frame);
          if(vr===visibilityRev)visibility(kind==='dock'?settings.dock_enabled:settings.bar_enabled);
          geometry(400);
        }catch(error){warn('shell initialization',error)}
      })();
    } else {
      console.warn('['+kind+'] Browser preview: no native window or settings store.');
      // Embedders can drive the preview without an IPC bridge; native ignores these events.
      addEventListener('shell-preview:settings',e=>apply({...settings,...e.detail}));
      addEventListener('shell-preview:layout',e=>position(e.detail));
      addEventListener('shell-preview:pulse',()=>hooks.pulse?.(api));
    }
    return api;
  }
  window.ShellRuntime={create,cap};
})();
