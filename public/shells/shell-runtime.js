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
    dock_skin:'icon_orb',dock_pet_follows_bar:true,dock_pet_type:'cat',performance_tier:'auto',surface_crossfade_ms:300
  };
  const material = {obsidian:['#222837','#090b12'],oled:['#141419','#000000'],slate:['#465163','#1c2430']};
  const css = (n,v) => root.style.setProperty(n,String(v));
  const cap = (n,lo,hi) => Math.max(lo, Math.min(hi,n));
  const invoke = (cmd,args={}) => window.__TAURI__.core.invoke(cmd,args);
  const warn = (cmd,e) => console.warn('[shell] Rust '+cmd+' failed:',e);
  const icon = id => {
    const svg=document.createElementNS('http://www.w3.org/2000/svg','svg'),use=document.createElementNS(svg.namespaceURI,'use');
    svg.setAttribute('aria-hidden','true');use.setAttribute('href','./icons/shell-icons.svg#'+id);svg.append(use);return svg;
  };
  function create(kind,hooks) {
    let settings={...base},layout=null,shown=!native,menu=null,menuPoint=null,menuSignature='';
    let geometryCache='',sending=false,changed=false,geomTimer=null,settleTimer=null,until=0,dragging=false;
    let settingsRev=0,layoutRev=0,visibilityRev=0,knownSettings=false;
    let nativeMenuQueue=Promise.resolve(),nativeMenuRev=0;
    const effects=window.DesktopEffects?.make(kind,()=>apply(settings,false));
    const userReduced=()=>settings.reduce_motion_mode==='on'||(settings.reduce_motion_mode!=='off'&&media.matches);
    const hud=()=>effects?.hudActive(shown&&!!hooks.expanded?.(),settings,userReduced());
    document.addEventListener('visibilitychange',()=>{hud();if(!document.hidden&&shown)void effects?.refreshTier(settings,userReduced(),true)});
    addEventListener('pagehide',()=>effects?.hudActive(false,settings,userReduced()),{once:true});
    const api={ get settings(){return settings},get layout(){return layout},get shown(){return shown},
      get native(){return native},get menuOpen(){return !!menu},get dragging(){return dragging},
      get quiet(){return root.dataset.quiet==='true'},get coreReduced(){return root.dataset.coreReduced==='true'},get settingsKnown(){return knownSettings},
      geometry,closeMenu,openMenu,apply,position,action,bindDrag,menuState };
    // Serialize actual HWND transitions across rapid open / close / open input.
    // A later geometry notification takes precedence over a stale invoke reply.
    function menuState(open,focus=false,context=false){
      if(!native)return Promise.resolve(null);
      const seq=++nativeMenuRev,args={open:!!open,focus:!!focus};
      if(context)args.context=true;
      const run=async()=>{
        const rev=layoutRev;
        try{
          const frame=await invoke('shell_menu_state',args);
          if(seq===nativeMenuRev && rev===layoutRev && Number.isFinite(frame?.x) && Number.isFinite(frame?.y))position(frame);
          return frame||null;
        }catch(error){warn('shell_menu_state',error);return null;}
      };
      nativeMenuQueue=nativeMenuQueue.then(run,run);return nativeMenuQueue;
    }
    function apply(value,authoritative=true) {
      if(!value || typeof value!=='object')return;
      knownSettings ||= authoritative;settings={...base,...value};
      const s=settings, own=kind==='dock'&&!s.dock_match_bar_theme;
      if(s.resting_content==='cat')s.resting_content='pet'; // Browser preview of a Step 7 snapshot.
      root.dataset.accent=own?s.dock_accent_color:s.accent_color;
      const theme=own?s.dock_glass_theme:s.glass_theme, [top,bottom]=material[theme]||material.obsidian;
      root.dataset.tier=effects?.select(s,userReduced())||'modern';
      root.dataset.coreReduced=String(userReduced());
      // Ambient work can stop without removing the user's open or hover feedback.
      root.dataset.quiet=String(userReduced()||root.dataset.tier==='legacy'||s.motion_profile==='battery');
      root.dataset.s8Quiet=root.dataset.quiet;root.dataset.profile=root.dataset.tier==='standard'?'balanced':s.motion_profile;root.dataset.motionMode=s.reduce_motion_mode;
      if(authoritative&&native)void effects?.refreshTier(s,userReduced());
      root.dataset.chrome=s.chrome_intensity||'minimal';css('--s10-edge',({off:0,crisp:.22,minimal:.075})[root.dataset.chrome]??.075);
      const render=()=>{root.dataset.glass=theme;css('--shell-rgb','var(--s8-accent-rgb,150 175 255)');css('--shell-top',top);css('--shell-base',bottom);
        css('--motion-speed',s.animation_speed==='relaxed'?1.32:s.animation_speed==='quick'?.66:1);
        hooks.apply?.(s,api);};
      if(effects)effects.apply(s,api.quiet,render);else render();
      hud();if(!native)position(null);
      if(menu&&hooks.menuItems){
        const items=hooks.menuItems(api);
        if(JSON.stringify(items)!==menuSignature){
          const point=menuPoint,focus=[...menu.querySelectorAll('button')].indexOf(document.activeElement);
          openMenu({clientX:point.x,clientY:point.y},items,Math.max(0,focus));
        }
      }
      geometry(1000);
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
      if(root.dataset.shown===String(!!v))return;
      shown=!!v;root.dataset.shown=String(shown);if(!shown)closeMenu();
      hooks.visibility?.(shown,api);hud();if(shown){geometry(360);void effects?.refreshTier(settings,userReduced(),true)};
    }
    function geometry(duration=0){
      hud();if(!native)return;
      const emit=()=>{
        const editor=document.querySelector('.sc-panel,.sc-inline');
        const rect=editor?.getBoundingClientRect(),box=rect&&rect.width&&rect.height?rect:null;
        const corners=box?getComputedStyle(editor):null;
        const radius=value=>Math.min(parseFloat(value)||0,box.width/2,box.height/2);
        const first=box?{x:box.x,y:box.y,w:box.width,h:box.height,r:radius(corners.borderBottomLeftRadius),topRadius:radius(corners.borderTopLeftRadius),ears:0}:hooks.geometry?.();if(!first)return;
        const {extra=[],...body}=first,regions=[body,...extra];
        if(menu) {
          const m=menu.getBoundingClientRect();
          if(m.width&&m.height)regions.push({x:m.x,y:m.y,w:m.width,h:m.height,r:13,topRadius:13,ears:0});
        }
        const data={regions,expanded:!!hooks.expanded?.(),menuOpen:!!menu,compressionEditor:!!editor,trigger:editor?null:hooks.trigger?.(first)??null};
        const key=JSON.stringify(data);
        if(sending){changed=true;} else if(key!==geometryCache){
          sending=true;geometryCache=key;
          invoke('shell_geometry',data).catch(e=>{geometryCache='';warn('shell_geometry',e)}).finally(()=>{
            sending=false;if(changed){changed=false;geometry(0)}
          });
        }
      };
      if(geomTimer===null){
        geomTimer=setTimeout(()=>{geomTimer=null;emit()},0);
      }
      if(duration>0){
        const target=performance.now()+duration;
        if(target>until){
          until=target;
          clearTimeout(settleTimer);
          settleTimer=setTimeout(()=>{settleTimer=null;until=0;emit()},Math.min(duration,420));
        }
      }
    }
    // The attached editor owns a rectangular context host, not radial wedges.
    // Phase changes run through the same ordered HWND queue as all other menus.
    window.addEventListener('startup:compression-host',e=>{
      const {kind:owner,open,focus,done}=e.detail;if(owner!==kind)return;
      if(open){
        const actions=[menuState(true,!!focus,true)];
        if(kind==='dock')actions.push(menuState(false));
        void Promise.all(actions).then(()=>{geometry(320);done?.();});
      }else{void menuState(false,false,true).then(()=>{geometry(240);done?.();});}
    });
    window.addEventListener('startup:compression-geometry',()=>geometry());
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
    async function action(a,enabled) {
      closeMenu();
      if(native) {try{await invoke('shell_action',typeof enabled==='boolean'?{action:a,enabled}:{action:a})}catch(e){warn('shell_action',e)}return;}
      // Standalone browser demo: never fake a native settings write.
      if(a==='open_settings'){location.assign('./settings.html');return;}
      if(a==='switch_island'||a==='switch_notch')apply({...settings,bar_shape:a==='switch_island'?'island':'notch'});
      else if(a==='set_bar_enabled')apply({...settings,bar_enabled:enabled});
      else if(a==='set_dock_enabled'){apply({...settings,dock_enabled:enabled});if(kind==='dock')visibility(enabled);}
    }
    function openMenu(e,items,focusIndex=0) {
      e.preventDefault?.();if(dragging)return;
      const wasOpen=!!menu;if(wasOpen)menu.remove();
      menuPoint={x:e.clientX,y:e.clientY};menuSignature=JSON.stringify(items);
      const panel=document.createElement('section');menu=panel;panel.className='shell-pop live-shell-menu';
      panel.addEventListener('contextmenu',ev=>ev.preventDefault());
      panel.setAttribute('role','menu');panel.setAttribute('aria-label',kind==='dock'?'Floating Dock menu':'Bar menu');
      const head=document.createElement('header'),title=document.createTextNode('SURFACE'),tag=document.createElement('small');
      tag.textContent=kind==='dock'?'FLOATING DOCK':settings.bar_shape.toUpperCase();head.append(document.createElement('i'),title,tag);panel.append(head);
      items.forEach(([id,label,symbol,enabled])=>{
        const b=document.createElement('button'),t=document.createElement('span');
        b.type='button';b.setAttribute('role','menuitem');t.textContent=label;b.append(icon(symbol),t);
        b.addEventListener('pointermove',ev=>{const r=b.getBoundingClientRect();b.style.setProperty('--hot-x',(ev.clientX-r.left)+'px');b.style.setProperty('--hot-y',(ev.clientY-r.top)+'px')});
        b.addEventListener('pointerdown',ev=>{if(api.quiet)return;
          const ink=document.createElement('i'),box=b.getBoundingClientRect();ink.className='shell-click-ink';
          ink.style.setProperty('width','24px');ink.style.setProperty('height','24px');ink.style.setProperty('left',ev.clientX-box.left+'px');ink.style.setProperty('top',ev.clientY-box.top+'px');b.append(ink);
          ink.animate([{scale:0,opacity:1},{scale:8,opacity:0}],{duration:320}).finished.then(()=>ink.remove()).catch(()=>ink.remove())});
        b.addEventListener('click',()=>void action(id,enabled));panel.append(b);
      });
      document.body.append(panel);placeMenu();panel.querySelectorAll('button')[focusIndex]?.focus({preventScroll:true});if(!wasOpen)hooks.menu?.(true);geometry(260);
    }
    function bindDrag(el,allowed,onDrag,onTap,beforeMove) {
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
        const control=e.target.closest?.('button,input,textarea,select,[data-shell-no-drag]');
        if(control && control!==el && el.contains(control))return;
        press={id:e.pointerId,x:e.screenX,y:e.screenY,lx:layout?.x??innerWidth/2,ly:layout?.y??innerHeight/2,can:!!allowed()};
        el.classList.add('pressing');el.setPointerCapture?.(e.pointerId);
      });
      el.addEventListener('pointermove',e=>{
        if(!press||press.id!==e.pointerId||!press.can)return;
        const dx=e.screenX-press.x,dy=e.screenY-press.y;
        if(!dragging&&Math.hypot(dx,dy)<3)return;
        if(!dragging){dragging=true;onDrag?.(true);if(beforeMove)queue=queue.then(()=>beforeMove());dispatch('start')}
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
    addEventListener('focus',()=>{if(native&&shown)void effects?.refreshTier(settings,userReduced(),true)});
    addEventListener('blur',closeMenu);
    addEventListener('resize',()=>{if(!native)position(null);else{if(menu)placeMenu();geometry(180)}});
    media.addEventListener('change',()=>{apply(settings,false);if(native)void effects?.refreshTier(settings,userReduced(),true)});
    apply(settings,false);position(null);visibility(!native);hooks.ready?.(api);
    if(native){
      let disposed=false, snapshotId=0, syncTimer;
      const timers=new Set(),stops=[];
      const later=(f,delay)=>{
        const id=setTimeout(()=>{timers.delete(id);if(!disposed)f()},delay);
        timers.add(id);return id;
      };
      addEventListener('pagehide',()=>{
        disposed=true;clearTimeout(geomTimer);clearTimeout(settleTimer);for(const t of timers)clearTimeout(t);
        for(const stop of stops)Promise.resolve().then(stop).catch(()=>{});
      },{once:true});
      // Retry only the failed operation. Healthy listeners never get installed twice.
      async function retry(label,work,attempt=0){
        if(disposed)return;
        try{await work(attempt)}catch(error){
          if(disposed)return;
          if(!attempt)warn(label,error);
          later(()=>void retry(label,work,attempt+1),Math.min(8000,250*2**Math.min(attempt,5)));
        }
      }
      // A missed event during reconnect is repaired from authoritative state, not
      // from static defaults. Coalesce simultaneous recoveries into one handshake.
      function reconcile(){
        if(disposed)return;
        if(syncTimer)return;
        syncTimer=later(()=>{syncTimer=null;void syncNative()},0);
      }
      function syncNative(){
        const vr=visibilityRev,lr=layoutRev,r=settingsRev,request=++snapshotId;
        let known=false,announced=false;
        const reconcileShown=()=>{
          if(!disposed && known && announced && vr===visibilityRev && request===snapshotId)
            visibility(kind==='dock'?settings.dock_enabled:settings.bar_enabled);
        };
        // Neither a failed snapshot nor an optional listener rejection can suppress
        // shell_ready. A native visibility edge always beats snapshot inference.
        const read=retry('settings_get',async()=>{
          if(request!==snapshotId)return;
          const initial=await invoke('settings_get');
          if(disposed||request!==snapshotId)return;
          if(r===settingsRev)apply(initial);known=true;reconcileShown();
        });
        let started=false;
        const ready=()=>{
          if(disposed||started||request!==snapshotId)return;
          started=true;
          void retry('shell_ready',async()=>{
            if(request!==snapshotId)return;
            const frame=await invoke('shell_ready');
            if(disposed||request!==snapshotId)return;
            if(lr===layoutRev && frame)position(frame);
            announced=true;reconcileShown();geometry(400);
          });
        };
        // Normally paint the user's saved theme before the native window appears.
        // A stalled settings read, however, must never indefinitely gate readiness.
        const grace=later(ready,120);
        void read.then(()=>{clearTimeout(grace);timers.delete(grace);ready()});
      }
      const entries=[
        ['settings:updated',s=>{settingsRev++;apply(s)}],
        ['performance:changed',()=>{if(shown)void effects?.refreshTier(settings,userReduced(),true)}],
        ['shell:layout',p=>{layoutRev++;position(p)}],
        ['shell:visibility',v=>{visibilityRev++;visibility(v)}],
        ['shell:hover',p=>{
          const inside=!!p?.inside;
          document.querySelector('.sc-inline')?.dispatchEvent(new CustomEvent('sc-native-hover',{detail:inside}));
          hooks.hover?.(inside,api);
        }],
        ['shell:outside',closeMenu],
        ['conversion:drag',p=>void hooks.conversion?.(p)],
        ['conversion:progress',p=>hooks.conversionProgress?.(p)],
        ['compression:estimate',p=>window.dispatchEvent(new CustomEvent('startup:compression-estimate',{detail:p}))],
        ['shell:menu-close',p=>{if(menu)closeMenu();else hooks.menuClose?.(p,api)}],
        ['shell:maximized',v=>hooks.maximized?.(!!v,api)],
        kind==='dock'?['dock:pulse',()=>hooks.pulse?.(api)]:['notch:trigger-hover',v=>hooks.triggerHover?.(!!v,api)]
      ];
      for(const [name,cb] of entries){
        void retry('listen '+name,async attempt=>{
          const opts=name==='settings:updated'?undefined:{target:kind==='dock'?'dock':'notch'};
          const stop=await window.__TAURI__.event.listen(name,e=>{if(!disposed)cb(e.payload)},opts);
          if(disposed){await stop();return}
          stops.push(stop);
          // Registration can succeed on its first try *after* the initial read.
          // Reconcile that gap too: an earlier tray edit/layout edge was unobserved.
          if(attempt || (snapshotId>0 && ['settings:updated','shell:layout','shell:visibility','shell:hover','notch:trigger-hover'].includes(name)))reconcile();
        });
      }
      // Do not wait on an optional listener, even one whose IPC never settles.
      reconcile();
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
