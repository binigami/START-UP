/* One data-only bar menu shared by the desktop surface and the Settings specimen.
   No HTML is interpreted from settings; icons reference a finite, local symbol sheet. */
(() => {
  'use strict';
  const NS='http://www.w3.org/2000/svg';
  const icons=['square','diamond','circle','triangle','hexagon','layers','more','settings','hide','grid','star','plus'];
  const defaults=['Shelf','Clipboard','Media','Focus','Phone','Settings'].map((label,i)=>({
    id:i<3?'placeholder_'+(i+2):label.toLowerCase(),label,icon:['diamond','circle','circle','circle','circle','settings'][i],
    kind:label.toLowerCase(),enabled:true
  }));
  function node(tag,cls,txt){const n=document.createElement(tag);n.className=cls;if(txt!==undefined)n.textContent=txt;return n}
  function glyph(name){
    const svg=document.createElementNS(NS,'svg'),use=document.createElementNS(NS,'use');
    svg.setAttribute('aria-hidden','true');svg.setAttribute('viewBox','0 0 24 24');
    use.setAttribute('href','./icons/shell-icons.svg#'+(icons.includes(name)?name:'square'));svg.append(use);return svg;
  }
  function mount(host,options={}) {
    const root=node('div','sb9'),head=node('div','sb9-head'),title=node('div','sb9-heading'),readout=node('span','sb9-edition','01 / 01');
    const heading=node('strong','sb9-title','Quick menu');
    title.append(heading);
    if(typeof options.onScreenTool==='function'){
      const qt=node('div','sb9-quick-tools');qt.setAttribute('role','group');qt.setAttribute('aria-label','Screen tools');
      for(const [mode,label,tip] of [['eyedropper','Dropper','Screen Eyedropper (9x9 loupe)'],['ruler','Ruler','Pixel Ruler'],['snip','Snip','2-Click Markup Snip'],['ocr','OCR','OCR · Copy text'],['pin','Pin Snip','Pin Snip']]){
        const btn=node('button','sb9-qt-btn',label);btn.type='button';btn.dataset.screenTool=mode;btn.title=tip;btn.setAttribute('aria-label',tip);
        btn.addEventListener('click',()=>options.onScreenTool(mode));
        qt.append(btn);
      }
      head.append(title,qt,options.clockElement||readout);
    }else{
      head.append(title,options.clockElement||readout);
    }
    const body=node('div','sb9-body'),toolbar=node('div','sb9-slots'),status=node('span','sb9-status');
    toolbar.setAttribute('role','toolbar');toolbar.setAttribute('aria-label','Bar menu slots');
    const empty=node('p','sb9-empty','No enabled slots. Edit Bar Menu in Settings.');
    const next=node('div','sb9-more'),sub=node('div','sb9-soon'),back=node('button','sb9-back','Back');
    const subTag=node('small','sb9-kicker','SECONDARY VIEW'),subTitle=node('strong','sb9-soon-title','Coming soon');
    sub.append(subTag,subTitle);back.type='button';back.setAttribute('title','Back to bar menu');next.append(sub,back);
    status.setAttribute('role','status');status.setAttribute('aria-live','polite');status.setAttribute('aria-atomic','true');
    body.append(toolbar,empty,next);root.append(head,body,status);host.replaceChildren(root);
    const key=options.remember?'startup.bar-menu.last-used.v1':null;
    let previous='';try{if(key)previous=localStorage.getItem(key)||''}catch{/* Optional preference. */}
    let settings={},enabled=[],selected='',moreId='',lastSig='',open=false,clearTimer=0,activeFx;
    const controller=new AbortController(),signal=controller.signal;
    const prefers=matchMedia('(prefers-reduced-motion: reduce)');
    const quiet=()=>root.dataset.quiet==='true'||(settings.reduce_motion_mode!=='off'&&document.documentElement.dataset.motionMode!=='off'&&prefers.matches);
    function choose(){
      const want=settings.bar_default_slot&&settings.bar_default_slot!=='last_used'?settings.bar_default_slot:previous;
      return enabled.find(s=>s.id===want)?.id||enabled[0]?.id||'';
    }
    function items(){return [...toolbar.querySelectorAll('button')]}
    function select(id,focus=false){
      selected=id;
      items().forEach(b=>{const active=b.dataset.slot===id;b.tabIndex=active?0:-1;b.dataset.selected=String(active);if(active&&focus)b.focus({preventScroll:true})});
    }
    function used(id){previous=id;options.onUsed?.(id);if(key)try{localStorage.setItem(key,id)}catch{/* Keep it for this session. */}}
    function switchView(more,focus) {
      moreId=more;root.dataset.view=more?'more':'slots';toolbar.hidden=!!more||!enabled.length;
      empty.hidden=!!more||!!enabled.length;next.hidden=!more;
      heading.textContent=more?'More':'Quick menu';readout.textContent=more?'02 / 02':'01 / 01';
      if(focus){if(more)back.focus({preventScroll:true});else select(selected,true);}
      activeFx?.cancel();if(!open||quiet()||settings.bar_anim_speed==='instant')return;
      const target=more?next:toolbar,mode=settings.bar_tab_transition||'morph';
      const start=mode==='slide'?'translateX(9px)':mode==='morph'?'translateY(3px) scale(.975)':'none';
      activeFx=target.animate([{opacity:.2,transform:start},{opacity:1,transform:'none'}],{
        duration:({fast:120,slow:350})[settings.bar_anim_speed]||220,easing:'cubic-bezier(.22,1,.36,1)'});
    }
    function activate(s,b){
      select(s.id);used(s.id);clearTimeout(clearTimer);status.textContent='';root.dataset.status='false';
      if(['shelf','clipboard'].includes(s.kind)){options.onTool?.(s.kind);return}
      if(s.kind==='media'){options.onMedia?.();return;}
      if(s.kind==='focus'){options.onFocus?.();return;}
      if(s.kind==='alerts'){options.onAlerts?.();return;}
      if(s.kind==='phone'){options.onPhone?.();return;}
      if(s.kind==='settings'){options.onSettings?.();return;}
      if(s.kind==='more'){switchView(s.id,true);return;}
      status.textContent='Placeholder slot — feature coming soon';root.dataset.status='true';
      if(!quiet()&&settings.bar_anim_speed!=='instant')b.animate([{filter:'brightness(1.8)',transform:'scale(.97)'},{filter:'brightness(1)',transform:'none'}],{duration:260,easing:'cubic-bezier(.2,.8,.3,1)'});
      clearTimer=setTimeout(()=>{root.dataset.status='false';status.textContent=''},1600);
    }
    function draw(){
      const hadFocus=root.contains(document.activeElement),old=selected,oldMore=moreId;
      toolbar.replaceChildren();
      for(const [idx,s] of enabled.entries()){
        const b=node('button','sb9-slot'),label=node('span','sb9-label',s.label);
        b.style.setProperty('--i',String(idx));
        const numbered=s.kind==='placeholder'&&/^Placeholder ([0-9]{1,2})$/.exec(s.label);
        if(numbered){
          label.classList.add('sb9-numbered');label.replaceChildren(node('span','sb9-word','Placeholder'),document.createTextNode(' '),node('span','sb9-index',numbered[1]));
        }
        b.type='button';b.dataset.slot=s.id;b.dataset.kind=s.kind;b.title=s.label;b.setAttribute('aria-label',s.label);
        b.append(['shelf','clipboard','media','focus','phone'].includes(s.kind)&&window.MediaHUD?MediaHUD.icon(s.kind==='media'?'music':s.kind):glyph(s.icon),label);b.addEventListener('click',()=>activate(s,b));
        b.addEventListener('focus',()=>select(s.id));toolbar.append(b);
      }
      root.style.setProperty('--sb9-n',String(Math.max(1,enabled.length)));
      root.style.setProperty('--sb9-grid-n',String(Math.max(1,Math.ceil(enabled.length/2))));
      select(enabled.some(s=>s.id===old)?old:choose());
      switchView(enabled.some(s=>s.id===oldMore&&s.kind==='more')?oldMore:'',hadFocus);
    }
    function update(s) {
      settings=s||{};
      const slots=Array.isArray(s?.bar_slots)?s.bar_slots:defaults;
      const list=slots.slice(0,8).filter(v=>v&&!(v.kind==='media'&&s?.media_enabled===false)&&!(v.kind==='focus'&&s?.focus_enabled===false)&&!(v.kind==='phone'&&s?.phone_bridge_enabled===false)&&v.enabled!==false&&typeof v.id==='string'&&typeof v.label==='string'&&['clipboard','shelf','media','focus','phone','placeholder','more','settings'].includes(v.kind));
      if(options.onAlerts)list.push({id:'notch-alerts',kind:'alerts',label:'Alerts',icon:'star'});
      root.dataset.layout=['grid_cards','split_panel'].includes(s?.bar_menu_layout)?s.bar_menu_layout:'compact_row';
      root.dataset.labels=String(s?.bar_show_labels!==false);
      root.dataset.quiet=String(s?.motion_profile==='battery'||s?.reduce_motion_mode==='on');
      const pad=Number.isFinite(s?.bar_side_padding)?Math.min(32,Math.max(8,s.bar_side_padding)):16;
      root.style.setProperty('--sb9-pad',pad+'px');
      const sig=JSON.stringify(list);if(lastSig!==sig){enabled=list;lastSig=sig;draw();}
    }
    function setOpen(v,focus=false) {
      if(open===!!v){if(open&&focus){if(moreId)back.focus({preventScroll:true});else select(selected,true);}return;}
      open=!!v;root.inert=!open;root.setAttribute('aria-hidden',String(!open));root.dataset.open=String(open);
      clearTimeout(clearTimer);status.textContent='';root.dataset.status='false';select(choose());switchView('',open&&focus);
    }
    back.addEventListener('click',()=>switchView('',true),{signal});
    root.addEventListener('keydown',e=>{
      if(e.key==='Escape'){e.preventDefault();e.stopPropagation();options.onClose?.();return;}
      if(moreId||!enabled.length||!['ArrowLeft','ArrowRight','ArrowUp','ArrowDown','Home','End'].includes(e.key))return;
      e.preventDefault();e.stopPropagation();const i=Math.max(0,enabled.findIndex(s=>s.id===selected)),n=enabled.length;
      const stride=root.dataset.layout==='compact_row'?1:Math.ceil(n/2);
      const d=({ArrowLeft:-1,ArrowRight:1,ArrowUp:-stride,ArrowDown:stride})[e.key];
      select(enabled[e.key==='Home'?0:e.key==='End'?n-1:(i+d+n)%n].id,true);
    },{signal});
    root.inert=true;root.setAttribute('aria-hidden','true');root.dataset.open='false';update({});
    return {update,setOpen,destroy(){controller.abort();activeFx?.cancel();clearTimeout(clearTimer);root.remove();}};
  }
  window.StartupBarMenu=Object.freeze({mount});
})();
