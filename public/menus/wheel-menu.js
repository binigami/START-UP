/* Pure local SVG controller. Desktop and Settings share this geometry, markup and input model.
   Window sizing, IPC and persisted settings belong to the caller, not to the specimen. */
(() => {
  'use strict';
  const NS='http://www.w3.org/2000/svg', C=150, TAU=2*Math.PI;
  const symbols=['square','diamond','circle','triangle','hexagon','layers','more','settings','hide','grid','star','plus'];
  const clamp=(n,min,max)=>Math.max(min,Math.min(max,n));
  const bounded=(v,a,b,d)=>Number.isFinite(v)?clamp(v,a,b):d;
  function radius(s={}){return s.wheel_size_preset==='custom'?bounded(s.wheel_radius,92,190,136):({small:108,medium:136,large:166})[s.wheel_size_preset]??136}
  const times={instant:[0,0],fast:[190,160],normal:[370,300],slow:[540,440]};
  function duration(s,opening,host){const n=(times[s.wheel_anim_speed]||times.normal)[opening?0:1];
    if((host?.closest('[data-tier]')||document.documentElement).dataset.tier==='legacy'||s.motion_profile==='battery')return Math.min(n,opening?150:115);return opening||s.wheel_close_animation!=='quick_fade'?n:Math.min(n,140);}
  function fallbacks(n) {
    const stub=i=>({id:'placeholder_'+i,label:'Placeholder '+i,kind:'placeholder',icon:symbols[i-1],enabled:true});
    const end=[{id:'more',kind:'more',label:'More',icon:'more',enabled:true},{id:'settings',kind:'settings',label:'Settings',icon:'settings',enabled:true}];
    return [...Array.from({length:n===4?2:n===8?5:4},(_,i)=>n!==4&&i===1?{...stub(i+1),kind:'shelf',label:'Shelf'}:i===2?{...stub(i+1),kind:'clipboard',label:'Clipboard'}:i===(n===4?1:3)?{...stub(i+1),kind:'media',label:'Media'}:stub(i+1)),...end,...(n===8?[{id:'hide_dock',kind:'hide_dock',label:'Hide Dock',icon:'hide',enabled:true}]:[])];
  }
  // Angles are clockwise, sector zero centred at twelve o’clock. One calculation
  // covers the entire visible wedge, including its label, icon and ornamental gap.
  function zone(x,y,r,inner,n,shape){
    if(!(r>0)||!Number.isFinite(x+y))return -2;
    const edge=shape==='squircle'?Math.hypot(x*x,y*y)<=r*r:x*x+y*y<=r*r;
    if(!edge)return -2;
    if(x*x+y*y<=inner*inner)return -1;
    return Math.floor(((Math.atan2(x,-y)+TAU+Math.PI/n)%TAU)*n/TAU);
  }
  function vec(a,r,shape){
    const x=Math.sin(a),y=-Math.cos(a);
    const d=shape==='squircle'?r/Math.pow(x**4+y**4,.25):r;
    return [C+x*d,C+y*d];
  }
  const pp=p=>p.map(v=>v.toFixed(2)).join(' ');
  function arc(a,b,r,shape,steps){return Array.from({length:steps+1},(_,i)=>pp(vec(a+(b-a)*i/steps,r,shape))).join(' L')}
  function wedge(a,b,r,inner,shape){return 'M'+arc(a,b,r,shape,20)+' L'+arc(b,a,inner,'circle',20)+' Z'}
  function tag(t,props={},parent){
    const n=document.createElementNS(NS,t);for(const [k,v] of Object.entries(props))n.setAttribute(k,String(v));
    if(parent)parent.append(n);return n;
  }
  function words(label,capacity){
    const a=Array.from(label);return a.length>capacity?a.slice(0,Math.max(1,capacity-1)).join('')+'…':label;
  }
  function mount(host,options={}){
    host.classList.add('s9-wheel');host.dataset.open='false';host.dataset.phase='closed';host.dataset.settled='true';host.inert=true;
    const layer=document.createElement('div');layer.className='s10-wheel-layer';host.append(layer);
    const plate=document.createElement('div');plate.className='s9-wheel-material';plate.setAttribute('aria-hidden','true');layer.append(plate);
    const svg=tag('svg',{viewBox:'0 0 300 300',class:'s9-wheel-art',role:'group','aria-label':'Floating Dock radial wheel'},layer);
    const announcer=document.createElement('span');announcer.className='s9-wheel-sr';announcer.setAttribute('role','status');announcer.setAttribute('aria-live','polite');host.append(announcer);
    let s={},open=false,sub=false,live=true,hover=-2,slots=[],groups=[],core,read1,read2,pulseTimer=0,message='',activePointer=null,signature='',tab=-1,downZone=-2,clickOK=false;
    const events=new AbortController(), media=matchMedia('(prefers-reduced-motion: reduce)');
    const on=(el,name,fn,opt={})=>el.addEventListener(name,fn,{...opt,signal:events.signal});
    let conversionRows=null, dragOver=-2, conversionNote='', completeMotion=null, serial=0, running=null, origin={x:0,y:0}, lastAngle=null;
    const runner=tag('g',{class:'s10-guide-ring','aria-hidden':'true'},svg);
    const enabled=i=>i>=0&&i<slots.length&&slots[i].enabled&&!sub;
    function quiet(){
      host.dataset.quiet=String(s.reduce_motion_mode==='on'||(s.reduce_motion_mode!=='off'&&media.matches)||document.documentElement.dataset.coreReduced==='true');
      if((host.dataset.quiet==='true'||s.wheel_anim_speed==='instant')&&completeMotion)completeMotion();
    }
    function still(){return document.hidden||host.dataset.quiet==='true'||s.wheel_anim_speed==='instant'}
    function radii(){const inner=bounded(s.wheel_inner_radius,28,72,46);return C*inner/radius(s)}
    function setReadout(){
      if(!read1)return;
      const index=enabled(hover)?hover:tab;
      let a='',b='';
      if(conversionRows&&hover===-1){a='‹ Back';b=''}
      else if(conversionRows){a=conversionNote||slots[dragOver]?.label||'Convert';b=conversionNote?'FILE CONVERSION':(slots[dragOver]?.placeholder?'COMING SOON':'DROP TARGET');}
      else if(message){a=message;b=String(message).length>30?'NOTICE':'COMING SOON';}
      else if(sub){a='Back';b='COMING SOON';}
      else if(s.wheel_show_center_readout!==false){a=enabled(index)?slots[index].label:'Dock';b=enabled(index)?'SLOT '+String(index+1).padStart(2,'0')+' / '+String(slots.length).padStart(2,'0'):'RADIAL MENU';}
      const small=radii()<43;
      read1.textContent=words(a,Math.max(4,Math.floor(radii()/3.5))); read2.textContent=small&&!message&&!sub?'':b;
      host.dataset.readout=String(Boolean(a));core.setAttribute('aria-label',sub?'Back to radial wheel':'Close radial wheel');
    }
    function guide(i){
      const a=i*(360/slots.length);let angle=a;
      if(lastAngle!==null){angle=lastAngle+((a-lastAngle+540)%360+360)%360-180;}
      lastAngle=angle;runner.style.transform='rotate('+angle+'deg)';runner.dataset.lit='true';
    }
    function paint(){
      if(hover>=0)guide(hover);else runner.dataset.lit='false';
      groups.forEach((g,i)=>{g.dataset.hot=String(enabled(i)&&i===hover);g.setAttribute('tabindex',enabled(i)&&i===tab?'0':'-1')});
      if(core)core.setAttribute('tabindex',tab<0||sub?'0':'-1');
      setReadout();
    }
    function activate(i){
      if(!open)return;
      if(i===-2){options.onClose?.();return;}
      if(i===-1){if(sub){sub=false;message='';hover=-2;tab=-1;render(true);focus();}else options.onClose?.();return;}
      if(conversionRows&&i>=0&&slots[i]){options.onSelect?.(slots[i]);return;}
      if(!enabled(i))return;
      const slot=slots[i];
      if(slot.kind==='more'){sub=true;message='';hover=-2;tab=-1;announcer.textContent='Coming soon. Back returns to the main wheel.';render(true);core?.focus({preventScroll:true});options.onMore?.(slot);return;}
      if(slot.kind==='placeholder'){
        message=slot.label;announcer.textContent=slot.label+': Placeholder slot — feature coming soon';
        groups[i].classList.remove('s9-confirm');void groups[i].getBoundingClientRect();groups[i].classList.add('s9-confirm');
        clearTimeout(pulseTimer);pulseTimer=setTimeout(()=>{message='';setReadout();groups.forEach(g=>g.classList.remove('s9-confirm'))},1050);
        setReadout();
      }
      options.onSelect?.(slot);
    }
    function render(force=false){
      const n=[4,6,8].includes(s.wheel_sector_count)?s.wheel_sector_count:6, defaults=fallbacks(n);
      slots=defaults.map((d,i)=>{
        const o=Array.isArray(s.wheel_slots)?s.wheel_slots[i]:null;
        return o&&typeof o==='object'?{id:typeof o.id==='string'?o.id:d.id,label:typeof o.label==='string'?o.label.slice(0,64):d.label,kind:['clipboard','shelf','media','more','settings','hide_dock','placeholder','this_pc','browser','task_manager','downloads','conversions','custom'].includes(o.kind)?o.kind:'placeholder',icon:symbols.includes(o.icon)?o.icon:d.icon,enabled:o.enabled!==false}:d;
      });
      if(s.media_enabled===false)slots.forEach(row=>{if(row.kind==='media')row.enabled=false});
      if(conversionRows)slots=conversionRows;
      const shape=['circle','squircle','segmented_ring'].includes(s.wheel_shape)?s.wheel_shape:'segmented_ring';
      const theme=(s.dock_match_bar_theme===false?s.dock_glass_theme:s.glass_theme)||'obsidian';
      const accent=(s.dock_match_bar_theme===false?s.dock_accent_color:s.accent_color)||'ice_blue';
      host.dataset.chrome=s.chrome_intensity||'minimal';host.dataset.surface=theme;host.dataset.accent=accent;host.dataset.omnitrix=String(s.dock_skin==='omnitrix'&&s.wheel_omnitrix_green_ring!==false);
      host.dataset.shape=shape;host.dataset.atmosphere=s.wheel_atmosphere||'subtle';host.dataset.style=s.wheel_open_style||'iris_expand';host.dataset.speed=s.wheel_anim_speed||'normal';host.dataset.accentHover=String(s.wheel_accent_hover!==false);host.dataset.sub=String(sub);quiet();
      const inner=radii(),mode=s.wheel_label_mode||'below_icon';
      const key=JSON.stringify([slots,sub,inner,shape,mode,!!conversionRows]);
      if(!force&&key===signature){paint();return;}
      signature=key;
      const hadFocus=svg.contains(document.activeElement);svg.replaceChildren(); groups=[];
      tag('path',{d:'M'+arc(0,TAU,148,shape,100)+'Z',class:'s9-rim','aria-hidden':'true'},svg);
      const ticks=tag('g',{class:'s9-ruler','aria-hidden':'true'},svg);
      for(let t=0;t<72;t++){const a=t*TAU/72,major=t%6===0;tag('path',{d:'M'+pp(vec(a,142,shape))+' L'+pp(vec(a,major?136.5:140,shape)),class:major?'major':'minor'},ticks);}
      const nslots=slots.length, artR=134;
      for(let i=0;i<nslots;i++){
        const angle=i*TAU/nslots,half=Math.PI/nslots, gap=shape==='segmented_ring'?.022:.006;
        const slot=slots[i],g=tag('g',{class:'s9-wedge',role:'button','aria-label':slot.label,'aria-disabled':!enabled(i),'data-slot-id':slot.id,'data-disabled':!enabled(i), 'data-index':i},svg);
        groups.push(g);
        tag('path',{class:'s9-sector-face',d:wedge(angle-half+gap,angle+half-gap,artR,Math.min(artR-2,inner+4),shape)},g);
        g.style.setProperty('--wedge-order',String(i));
        if(slot.hint){tag('title',{},g).textContent=slot.hint;}
        if(sub||(!enabled(i)&&!conversionRows))continue;
        tag('path',{class:'s9-lip',d:'M'+arc(angle-half+.085,angle+half-.085,artR-2,shape,18)},g);
        const mid=(inner+artR)/2,space=artR-inner;
        const labelOK=mode!=='center_only'&&space>25, bx=vec(angle,mid,shape),iconSize=labelOK?Math.min(23,Math.max(13,space*.29)):Math.min(26,space*.63);
        const ix=bx[0]-iconSize/2, iy=bx[1]-iconSize/2-(labelOK?6:0);
        tag('use',{href:(options.iconUrl||'./icons/shell-icons.svg')+'#'+({shelf:'mh-shelf',clipboard:'mh-clipboard',media:'mh-music'}[slot.kind]||slot.icon),x:ix,y:iy,width:iconSize,height:iconSize,class:'s9-glyph','aria-hidden':'true'},g);
        if(labelOK){
          const t=tag('text',{x:bx[0],y:bx[1]+(mode==='always'?16:14),class:'s9-wedge-label','aria-hidden':'true'},g);
          const width=Math.max(18,Math.min(74,mid*Math.sin(half)*1.45,(space*.88))); 
          t.textContent=words(slot.label,Math.max(3,Math.floor(width/4.9)));
          // Fit short labels whole at small presets, shrink long custom names only.
          if(slot.label.length<=14&&width>=40){t.textContent=slot.label;if(slot.label.length*5>width){t.setAttribute('textLength',width);t.setAttribute('lengthAdjust','spacingAndGlyphs');}}
          if(mode==='always'){const number=tag('text',{x:bx[0]+iconSize/2+4,y:iy+6,class:'s9-count','aria-hidden':'true'},g);number.textContent=String(i+1).padStart(2,'0');}
        }
      }
      runner.replaceChildren();
      if(nslots>0)tag('path',{d:'M'+arc(-Math.PI/nslots+.045,Math.PI/nslots-.045,138,shape,22),fill:'none'},runner);
      svg.append(runner);
      core=tag('g',{class:'s9-core',role:'button','data-core':'true','aria-label':sub?'Back to radial wheel':'Close radial wheel'},svg);
      tag('circle',{cx:C,cy:C,r:Math.max(1,inner-2),class:'s9-core-face'},core);
      tag('circle',{cx:C,cy:C,r:Math.max(1,inner-6),class:'s9-core-line'},core);
      tag('path',{d:'M145 145h10m-8 3 5-6m0 6-5-6',class:'s9-core-mark','aria-hidden':'true'},core);
      read1=tag('text',{x:C,y:149,class:'s9-center-title','aria-hidden':'true'},core);
      read2=tag('text',{x:C,y:161,class:'s9-center-code','aria-hidden':'true'},core);
      if(!enabled(tab))tab=-1;
      paint();if(open&&hadFocus)focus();
    }
    function hit(ev){
      const matrix=svg.getScreenCTM();if(!matrix||!slots.length)return -2;
      const p=new DOMPoint(ev.clientX,ev.clientY).matrixTransform(matrix.inverse());
      return zone(p.x-C,p.y-C,C,radii(),slots.length,host.dataset.shape);
    }
    function track(ev){if(!open||!live)return;const i=hit(ev);if(hover!==i){hover=i;paint();}}
    function focus(i=tab){if(!open)return;tab=enabled(i)?i:-1;paint();(tab<0?core:groups[tab])?.focus({preventScroll:true});}
    function move(dir,edge){
      const ids=slots.map((_,i)=>i).filter(enabled);
      if(!ids.length){focus(-1);return;}
      const at=ids.indexOf(tab),next=edge==='start'?0:edge==='end'?ids.length-1:at<0?(dir===1?0:ids.length-1):(at+dir+ids.length)%ids.length;
      hover=ids[next];focus(hover);
    }
    on(svg,'pointermove',track);
    on(svg,'pointerleave',()=>{if(!activePointer){hover=-2;paint();}});
    on(svg,'pointerdown',e=>{if(e.button!==0||!open)return;activePointer=e.pointerId;downZone=hit(e);clickOK=false;svg.setPointerCapture?.(e.pointerId);track(e)});
    on(svg,'pointerup',e=>{
      if(e.button!==0||activePointer!==e.pointerId)return;
      activePointer=null;
      if(svg.hasPointerCapture?.(e.pointerId))svg.releasePointerCapture(e.pointerId);
      const up=hit(e);clickOK=downZone===up;
      if(s.wheel_release_to_select)activate(up);
    });
    on(svg,'pointercancel',()=>{activePointer=null;clickOK=false});
    on(svg,'lostpointercapture',()=>{activePointer=null});
    on(svg,'click',e=>{
      if(!open||e.button!==0)return;
      if(e.detail===0){const g=e.target.closest?.('[data-index],[data-core]');if(g)activate(g.hasAttribute('data-core')?-1:Number(g.dataset.index));return;}
      // Release mode handled the pointerup already. Ordinary clicks must start and end in the same sector.
      if(s.wheel_release_to_select||!clickOK)return;clickOK=false;activate(hit(e));
    });
    on(svg,'keydown',e=>{
      if(!open)return;
      if(e.key==='Escape'){e.preventDefault();e.stopPropagation();options.onClose?.();return;}
      if(['ArrowRight','ArrowDown','ArrowLeft','ArrowUp','Home','End'].includes(e.key)){
        e.preventDefault();e.stopPropagation();move(['ArrowRight','ArrowDown'].includes(e.key)?1:-1,e.key==='Home'?'start':e.key==='End'?'end':undefined);return;
      }
      if(e.key==='Enter'||e.key===' '){e.preventDefault();e.stopPropagation();activate(tab);}
    });
    on(svg,'focusin',e=>{const g=e.target.closest?.('[data-index],[data-core]');if(g){tab=g.hasAttribute('data-core')?-1:Number(g.dataset.index);paint();}});
    on(media,'change',quiet);
    // Shared by the Settings playground, both editors and desktop. CSS owns the
    // interpolation, including reversal from an in-flight pose. The optional
    // carrier is the real face underneath the wheel, never the native window.
    function animateTo(v,edge){
      if(!live||open===v)return running||Promise.resolve();
      const ticket=++serial;
      completeMotion?.();
      if(v&&edge&&typeof edge==='object')origin={x:Number(edge.x)||0,y:Number(edge.y)||0};
      const snapEdge=s.wheel_edge_behavior==='instant';
      const carrier=typeof options.carrier==='function'?options.carrier():options.carrier;
      const ms=still()?0:duration(s,v,host),curve=v?'var(--wheel-enter)':'var(--wheel-leave)';
      const prime=v&&host.dataset.open==='false'&&host.dataset.settled!=='false';
      if(prime)layer.style.transition='none';
      for(const node of [host,carrier])if(node){
        node.style.setProperty('--wheel-ms',(node===carrier&&snapEdge?0:ms)+'ms');node.style.setProperty('--wheel-curve',curve);
      }
      host.style.setProperty('--wheel-from-x',(snapEdge?0:origin.x)+'px');host.style.setProperty('--wheel-from-y',(snapEdge?0:origin.y)+'px');
      if(v){
        const b=host.getBoundingClientRect(),scene=host.closest('.desk-scene')?.getBoundingClientRect();
        const cx=b.x+b.width/2+(snapEdge?0:origin.x),cy=b.y+b.height/2+(snapEdge?0:origin.y);
        const room=Math.max(0,Math.min(cx-(scene?.left||0),cy-(scene?.top||0),(scene?.right??innerWidth)-cx,(scene?.bottom??innerHeight)-cy));
        // A folded Pop/Spin can be larger than an orb. Near a work-area corner
        // bound the seed, not the premium finish, so the first painted ring fits.
        const turn=s.wheel_open_style==='spin_sweep'&&s.wheel_shape==='squircle'?Math.pow(2,.25):1;
        host.style.setProperty('--wheel-seed-limit',String(Math.min(1,room/(Math.max(1,b.width/2)*turn))));
      }
      host.dataset.close=s.wheel_close_animation||'reverse';host.dataset.phase=v?'preparing':'closing';
      if(prime){
        // Edge offset comes from this open's monitor. Prime the invisible seed at
        // the pinned face, not at the last monitor's seed.
        void layer.offsetWidth;layer.style.removeProperty('transition');
      }
      host.dataset.settled='false';
      void layer.offsetWidth;
      open=v;sub=false;message='';hover=-2;tab=-1;clearTimeout(pulseTimer);activePointer=null;clickOK=false;
      host.dataset.open=String(v);host.inert=!v;announcer.textContent='';render(true);
      host.dataset.phase=v?'opening':'closing';
      if(carrier)carrier.style.translate=v?(-origin.x)+'px '+(-origin.y)+'px':'0px 0px';
      let settle,timer;
      const promise=new Promise(ok=>{settle=ok;});
      const active=()=>[...layer.getAnimations(),...(carrier?.getAnimations()||[])].filter(a=>
        (a.effect?.target===layer&&['transform','opacity'].includes(a.transitionProperty)||
         a.effect?.target===carrier&&a.transitionProperty==='translate')&&a.playState!=='finished');
      const ended=e=>{if((e.target===layer||e.target===carrier)&&!active().length)finish();};
      function finish(){
        clearTimeout(timer);layer.removeEventListener('transitionend',ended);carrier?.removeEventListener('transitionend',ended);
        if(ticket===serial&&live){host.dataset.phase=v?'open':'closed';host.dataset.settled='true';running=null;completeMotion=null;}
        settle();
      }
      running=promise;completeMotion=finish;
      if(!ms){finish();return promise;}
      layer.addEventListener('transitionend',ended);carrier?.addEventListener('transitionend',ended);
      // A hidden document or a zero-distance/reversed transition need not emit an end event.
      timer=setTimeout(()=>{if(ticket===serial)for(const a of active())a.finish();finish();},ms+100);
      return promise;
    }
    render();
    return {
      update(v={}){if(!live)return;s={...v};render();},
      setOpen(v,edge){return animateTo(!!v,edge);},
      setTargets(rows){conversionRows=rows||null;dragOver=-2;conversionNote='';render(true);},
      setNote(text){conversionNote=text||'';setReadout();},
      at(x,y){return hit({clientX:x,clientY:y})},
      point(x,y){dragOver=hit({clientX:x,clientY:y});hover=dragOver;paint();return dragOver;},
      notice(text){announcer.textContent=text;message=text;setReadout();clearTimeout(pulseTimer);pulseTimer=setTimeout(()=>{message='';setReadout()},2400);},
      focus,track,
      release(ev){if(!open)return;
        // A captured orb flick targets the settled ring, not a shrinking hit
        // region part-way through its entrance. Native DragOver uses painted SVG.
        const b=host.getBoundingClientRect(),r=Math.min(b.width,b.height)/2;
        const i=zone(ev.clientX-b.left-b.width/2,ev.clientY-b.top-b.height/2,r,r*radii()/C,slots.length,host.dataset.shape);
        if(i>=0)activate(i);else if(i===-2)options.onClose?.();},
      destroy(){live=false;serial++;completeMotion?.();events.abort();clearTimeout(pulseTimer);layer.remove();announcer.remove();host.classList.remove('s9-wheel');host.inert=false;}
    };
  }
  window.StartupWheel=Object.freeze({mount,radius,zone,duration});
})();
