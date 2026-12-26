/* Shared local renderer. Only real, native Drop tokens can authorize file work.
   The Settings specimen uses mount() alone: it never invokes a desktop command. */
(() => {
  'use strict';
  const el=(name,cls,text='')=>{const n=document.createElement(name);n.className=cls;n.textContent=text;return n;};
  const PRIMARY_IDS=new Set(['shelf','send_to_phone','compress','merge_pdf','split_images']);
  const actions={
    shelf:['Shelf','Hold files','mh-shelf'],
    send_to_phone:['Send to Phone','Beam to phone','mh-phone'],
    compress:['Compress','Shrink size','layers'],
    merge_pdf:['Merge PDF','Combine','mh-merge'],split_images:['Split','Save page PDFs','grid']
  };
  function actionIcon(name){
    const ns='http://www.w3.org/2000/svg',svg=document.createElementNS(ns,'svg'),use=document.createElementNS(ns,'use');
    svg.setAttribute('viewBox','0 0 24 24');svg.setAttribute('aria-hidden','true');
    use.setAttribute('href','./icons/shell-icons.svg#'+name);svg.append(use);return svg;
  }
  const more=Object.freeze({id:'__more',label:'More',hint:'Hold here to see more formats',enabled:true,placeholder:false});
  const missing=t=>t?.status==='needs_media_engine'||t?.status==='needs_document_engine';
  const availability=t=>({needs_media_engine:'Needs Media Engine',needs_document_engine:'Needs Document Engine',best_effort:'Best-Effort Layout',coming_soon:'Coming Soon',unavailable:'Not available'})[t.status]||(t.placeholder?'Coming Soon':t.enabled===false?'Needs engine':t.hint?.startsWith('Larger')?t.hint:'Ready');
  function pages(targets){
    if(targets.length<=8)return [targets];
    const contextual=t=>t.placeholder||t.id==='compress';
    const extra=targets.filter(contextual),formats=targets.filter(t=>!contextual(t));
    // Compression and contextual future actions stay reachable on each page.
    const common=extra.slice(0,3),n=Math.max(1,7-common.length),groups=[];
    for(let i=0;i<formats.length;i+=n)groups.push([...formats.slice(i,i+n),...common,more]);
    return groups.length?groups:[targets.slice(0,8)];
  }
  function mount(host,{kind='bar',onSelect,onReveal,onBack}={}){
    const radial=kind==='wheel';
    const key=Symbol('conversionView');host.cvOwner=key;host.classList.add('cv-surface');host.dataset.cv=kind;
    const body=el('div',radial?'cv-radial':'cv-sheet'),head=el('header','cv-heading');
    const title=el('b','cv-title','Drop to convert'),countNode=el('span','cv-count');
    const grid=el('div','cv-targets'),status=el('div','cv-feedback'),info=el('span','cv-info'),reveal=el('button','cv-reveal','Open folder ↗');
    const launcher=el('button','cv-reveal cv-launcher','Open launcher');launcher.type='button';launcher.hidden=true;launcher.dataset.launcherButton='true';
    reveal.type='button';reveal.hidden=true;status.setAttribute('role','status');status.setAttribute('aria-live','polite');
    head.append(title,countNode);status.append(info,reveal);if(radial&&onSelect)status.append(launcher);if(!radial)body.append(head,grid);
    host.append(body,status);
    const wheel=radial?window.StartupWheel.mount(body,{onSelect:t=>select(t.id),onClose:()=>onBack?.()}):null;
    let targets=[],chunk=[],buttons=[],rects=[],dirty=true,pageIdx=0,hot='',data={},hold=0,noteTimer=0,hoverLock=false,awaitRAF=0,disposed=false;
    const ac=new AbortController(),signal=ac.signal;
    const ro=new ResizeObserver(()=>{dirty=true});ro.observe(host);
    const invalidate=()=>{dirty=true;};window.addEventListener('scroll',invalidate,{capture:true,signal});window.addEventListener('resize',invalidate,{signal});
    function message(text='',state='neutral'){
      clearTimeout(noteTimer);host.dataset.feedback=state;info.textContent=text;reveal.hidden=!(['skipped','saved'].includes(state)&&onReveal);
      launcher.hidden=state!=='working';
      wheel?.setNote(state==='working'?text.split(' · ')[0]:state==='saved'?'Saved':state==='skipped'?'Skipped':state==='error'?'Check file':'');
      if(text&&['preview','placeholder','muted','neutral'].includes(state))noteTimer=setTimeout(()=>message(''),1600);
    }
    launcher.addEventListener('click',()=>window.dispatchEvent(new Event('startup:conversion-launcher')),{signal});
    reveal.addEventListener('click',()=>onReveal?.(),{signal});
    function choose(i){
      if(hoverLock)return;hoverLock=true;pageIdx=(i+Math.max(1,pages(targets).length))%Math.max(1,pages(targets).length);
      hot='';render();message('More formats · '+(pageIdx+1)+' / '+pages(targets).length,'neutral');
    }
    function select(id){
      const t=chunk.find(row=>row.id===id);if(!t)return null;
      if(t===more){hoverLock=false;choose(pageIdx+1);return more;}
      if(t.placeholder)message('Coming soon — placeholder','placeholder');
      else if(t.enabled===false)message(t.hint||'Engine unavailable','muted');
      else if(!onSelect)message('Preview only · '+t.label,'preview');
      onSelect?.(t);return t;
    }
    function render(){
      dirty=true;
      const groups=radial?pages(targets):[targets];pageIdx=Math.min(pageIdx,Math.max(0,groups.length-1));chunk=groups[pageIdx]||[];buttons=[];
      if(wheel){
        wheel.update(data.settings||{});
        wheel.setTargets(chunk.map(t=>({...t,enabled:t.enabled||missing(t),hint:availability(t)+(t.hint?' · '+t.hint:''),kind:'conversion',icon:t.id==='__more'?'more':t.placeholder?'layers':'diamond'})));
        return;
      }
      grid.replaceChildren();
      const count=data.count||1;
      countNode.textContent=count+(count===1?' file':' files');
      const primaryTargets=targets.filter(t=>PRIMARY_IDS.has(t.id));
      const formatTargets=targets.filter(t=>!PRIMARY_IDS.has(t.id));
      const primary=el('div','cv-primary-zone'),formats=el('div','cv-format-zone');
      if(primaryTargets.length)grid.append(primary);
      if(formatTargets.length){
        formats.append(el('span','cv-format-caption','Convert to'));grid.append(formats);
      }
      chunk=[...primaryTargets,...formatTargets];
      for(const t of chunk){
        const b=el('button','cv-target'),action=PRIMARY_IDS.has(t.id)?actions[t.id]:null;
        b.type='button';b.dataset.target=t.id;b.dataset.muted=String(t.placeholder||!t.enabled);
        b.title=[availability(t),t.hint].filter(Boolean).join(' · ');b.dataset.availability=t.status||'';
        b.setAttribute('aria-label',t.label);b.setAttribute('aria-description',b.title);
        if(action){
          b.classList.add('cv-primary-card');
          if(t.id==='send_to_phone'){
            b.classList.add('cv-phone-portal');
            b.dataset.phonePortal='true';
            const metaText=t.hint||action[1];
            const [deviceName,linkKind]=metaText.split(' · ');
            const metaWrap=el('small','cv-meta cv-portal-meta');
            metaWrap.append(el('span','cv-portal-device',deviceName||action[1]));
            if(linkKind)metaWrap.append(el('span','cv-portal-link',linkKind));
            b.append(actionIcon(action[2]),el('span','cv-name',action[0]),metaWrap);
            b.addEventListener('pointermove',e=>{
              const r=b.getBoundingClientRect();
              b.style.setProperty('--mx',`${(e.clientX-r.left).toFixed(1)}px`);
              b.style.setProperty('--my',`${(e.clientY-r.top).toFixed(1)}px`);
            },{passive:true});
          }else{
            b.append(actionIcon(action[2]),el('span','cv-name',action[0]),el('small','cv-meta',t.placeholder?'Coming soon':action[1]));
          }
          primary.append(b);
        }else{
          b.append(el('span','cv-name',t.label));formats.append(b);
        }
        b.addEventListener('click',()=>select(t.id));buttons.push(b);ro.observe(b);
      }
    }
    function update(next={}){
      const changed=JSON.stringify(next.targets||[])!==JSON.stringify(targets);
      data=next;targets=Array.isArray(next.targets)?next.targets:[];if(changed)pageIdx=0;
      const s=next.settings||{};const mode=s.reduce_motion_mode??document.documentElement.dataset.motionMode;host.dataset.quiet=String(s.motion_profile==='battery'||document.documentElement.dataset.tier==='legacy'||mode==='on'||(mode!=='off'&&matchMedia('(prefers-reduced-motion: reduce)').matches));
      host.dataset.chrome=s.chrome_intensity||'minimal';if(!radial)for(const b of buttons)ro.unobserve(b);
      render();
      // Settings specimens open immediately. Desktop can stage an invisible wheel
      // until the native host has expanded (prepare or setOpen called by connect).
      if(wheel&&!data.prepare)void wheel.setOpen(true);
    }
    function hit(x,y){
      if(!Number.isFinite(x)||!Number.isFinite(y))return null;
      if(wheel)return chunk[wheel.at(x,y)]||null;
      if(dirty){rects=buttons.map(b=>b.getBoundingClientRect());dirty=false;}
      const i=rects.findIndex(r=>x>=r.left&&x<r.right&&y>=r.top&&y<r.bottom);
      return chunk[i]||null;
    }
    function track(x,y){
      const t=hit(x,y),id=t?.id||'';
      if(wheel)wheel.point(x,y);
      if(id===hot)return t;
      hot=id;clearTimeout(hold);
      if(id!=='__more')hoverLock=false;
      for(let i=0;i<buttons.length;i++)buttons[i].dataset.hot=String(chunk[i].id===id);
      if(id==='__more'&&!hoverLock)hold=setTimeout(()=>{if(!disposed&&hot==='__more')choose(pageIdx+1)},480);
      return t;
    }
    body.addEventListener('pointermove',e=>track(e.clientX,e.clientY),{signal});
    body.addEventListener('pointerleave',()=>{hot='';hoverLock=false;clearTimeout(hold);for(const b of buttons)b.dataset.hot='false';},{signal});
    return {update,track,hit,select,page(delta=1){hoverLock=false;choose(pageIdx+delta)},message,
      setOpen(v,edge){return wheel?.setOpen(v,edge)||Promise.resolve();},
      // Used only around the short native bar size/shape morph. No resting polling.
      followLayout(ms=800){cancelAnimationFrame(awaitRAF);const end=performance.now()+ms;const next=()=>{dirty=true;if(!disposed&&performance.now()<end)awaitRAF=requestAnimationFrame(next)};next();},
      destroy(){if(disposed)return;disposed=true;clearTimeout(noteTimer);clearTimeout(hold);cancelAnimationFrame(awaitRAF);ac.abort();ro.disconnect();wheel?.destroy();body.remove();status.remove();if(host.cvOwner===key){delete host.cvOwner;host.classList.remove('cv-surface');delete host.dataset.cv;delete host.dataset.feedback;}}
    };
  }
  const unit=n=>n<1024?n+' B':n<1048576?+(n/1024).toFixed(1)+' KB':+(n/1048576).toFixed(1)+' MB';
  function connect(kind,host,settings,openFrame,closeFrame){
    const ac=new AbortController(),signal=ac.signal;
    let session=null,gen=0,view=null,timer=0,frame=Promise.resolve(),retiring=null,lastSaved='',finalState='',dropped=false,lastTargets=[],jobToken=null,working=false;
    let panel=null,banner=null,retiringBanner=null,plan=null,scanning=false,compressionToken=null,compressionContext=false,editingEpoch=0,deferredEstimate=null,splitToken=null,splitCancelling=false;
    const dismissed=new Set();function retire(token){if(!token)return;dismissed.add(token);if(dismissed.size>32)dismissed.delete(dismissed.values().next().value);}
    const hostState=(open,focus=false)=>new Promise(done=>window.dispatchEvent(new CustomEvent('startup:compression-host',{detail:{kind:kind==='wheel'?'dock':'bar',open,focus,done}})));
    const geometry=()=>window.dispatchEvent(new Event('startup:compression-geometry'));
    function removePanel(){editingEpoch++;panel?.destroy();panel=null;if(compressionContext){compressionContext=false;void hostState(false);}}
    const native=()=>window.__TAURI__?.core?.invoke;
    const invoke=(cmd,args={})=>native()?native()(cmd,args):Promise.resolve();
    const warn=(cmd,e)=>console.warn('[conversion] '+cmd+':',e);
    const allowed=()=>{const s=settings();return s.shelf_enabled===true||s.conversion_enabled!==false&&s[kind==='bar'?'conversion_allow_on_bar':'conversion_allow_on_dock']!==false;};
    function startBanner(token,info={}){
      removePanel();clearTimeout(timer);
      if(!banner)banner=window.SafeCompression.inline(host,info,{
        cancel:()=>void cancelInline(token),
        openResult:action=>invoke('conversion_open_result',{token,action}),
        dismiss:()=>{if(session===token)void close(false,true);},geometry,closeMs:()=>window.StartupWheel?.duration(settings(),false,host)??300});
      return banner;
    }
    function finishInline(p){
      if(session!==p.token||!banner||banner.terminal)return;
      working=false;jobToken=null;scanning=false;finalState=p.outcome||p.status;retire(p.token);banner.finish(p);
    }
    async function cancelInline(token){
      if(session!==token||!banner?.cancelPending())return;
      const beforePicker=scanning;if(beforePicker)retire(token);
      try{await invoke('conversion_cancel',{token});if(beforePicker)finishInline({token,status:'cancelled',outcome:'cancelled'});}catch(e){finishInline({token,status:'error',message:'Could not cancel: '+String(e)});}
      // The service decides if a save beat Cancel. Never claim cancellation before that answer.
    }
    const dismiss=(delay=0)=>{clearTimeout(timer);timer=setTimeout(()=>void close(),delay);};
    async function close(immediate=false,preserveJob=false){
      clearTimeout(timer);
      const old=session,a=view,notice=banner;if(!old&&!a)return;
      if(panel&&!immediate&&!preserveJob){panel.cancel();return;}
      if(notice&&!immediate&&!preserveJob&&!notice.terminal){await cancelInline(old);return;}
      // Escape during a split requests cancellation rather than hiding its receipt.
      // The final native result says how many page PDFs were already committed.
      if(old===splitToken&&working&&!immediate&&!preserveJob){
        if(!splitCancelling){
          splitCancelling=true;view?.message('Cancelling after current page…','working');
          try{await invoke('conversion_cancel',{token:old});}catch(e){if(session===old&&splitToken===old){splitCancelling=false;view?.message('Could not request cancellation: '+String(e),'error');}}
        }
        return;
      }
      if(old===splitToken){splitToken=null;splitCancelling=false;}
      const ticket=++gen;session=null;dropped=false;view=null;banner=null;plan=null;scanning=false;removePanel();
      if(old&&(!preserveJob||notice)&&compressionToken===old){retire(old);compressionToken=null;}
      if(old&&!preserveJob&&jobToken===old){working=false;jobToken=null;}
      if(old&&!preserveJob&&!notice?.terminal)void invoke('conversion_cancel',{token:old}).catch(e=>warn('cancel',e));
      retiring=a;retiringBanner=notice;if(!immediate){if(notice)await notice.closeMotion();else if(a)await a.setOpen(false);}
      notice?.destroy();if(retiringBanner===notice)retiringBanner=null;a?.destroy();if(retiring===a)retiring=null;
      if(ticket!==gen)return;
      host.hidden=true;await closeFrame({compression:!!notice});
      if(!session&&deferredEstimate&&allowed()&&document.documentElement.dataset.shown!=='false'){
        const p=deferredEstimate;deferredEstimate=null;void estimate(p);
      }
    }
    function report(p){
      if(!p?.token||dismissed.has(p.token))return;
      const state=p.status==='running'?'working':p.status||'error';
      if(state==='working'&&(session===p.token||jobToken===p.token)){working=true;jobToken=p.token;clearTimeout(timer);}
      if(state==='queued'){working=false;jobToken=p.token;}
      if(state==='done'&&jobToken===p.token){working=false;jobToken=null;}
      if(p.token===splitToken&&(state==='done'||state==='error')){working=false;jobToken=null;splitToken=null;splitCancelling=false;}
      window.dispatchEvent(new CustomEvent('startup:conversion-status',{detail:{running:working,status:state,message:p.message||'',token:p.token,percent:p.percent??null}}));
      if(!session||p.token!==session||!view)return;
      if(compressionToken===p.token){
        if(p.silent===true){retire(p.token);compressionToken=null;void close(true,true);return;}
        if(state==='working'&&!banner&&!panel&&p.compression===true&&!Number.isFinite(p.target_bytes)){
          scanning=true;startBanner(p.token,p).working(p);return;
        }
        if(banner){
          if(state==='working'||state==='queued')banner.working(p);
          else if(state!=='done'||!banner.terminal)finishInline(p);
          return;
        }
        // A failed native scan never opens the editor. Its error still belongs to this shell.
        if(state==='error'||state==='cancelled'||state==='skipped'){startBanner(p.token,plan||p);finishInline(p);return;}
      }
      if(state==='queued'){view.message(p.message||'File waiting in Settings','queued');clearTimeout(timer);timer=setTimeout(()=>void close(false,true),2300);return;}
      if(state==='done'){
        window.LivingGlass?.sweep?.(document.getElementById('island'));
        const text=(p.total>1&&p.message?[p.message,lastSaved].filter(Boolean).join(' · '):lastSaved||p.message)||'Finished';view.message(text,finalState||'saved');dismiss(finalState==='skipped'||p.message?.includes('page PDFs')?5400:1550);return;
      }
      let text=p.message||(state==='working'?'Converting…':state);
      if(p.token===splitToken&&splitCancelling&&state==='working')text='Cancelling after current page…';
      if(state==='saved'&&p.name&&!text.includes(p.name))text+=': '+p.name;
      if(state==='working'&&Number.isFinite(p.percent))text+=' '+p.percent+'%';
      if(state==='working'&&p.total)text+=' · '+p.index+'/'+p.total;
      if(state==='saved'&&settings().conversion_show_size_delta!==false&&Number.isFinite(p.source_bytes)&&Number.isFinite(p.output_bytes))text+=' · '+unit(p.source_bytes)+' → '+unit(p.output_bytes);
      if(state!=='working'){lastSaved=text;finalState=state;}
      view.message(text,state);
    }
    async function backToWheel(){
      await close(true,working&&!panel);
      window.dispatchEvent(new Event('startup:conversion-back'))
    }
    function choose(t){
      if(!dropped||!session||!view)return;
      if(t.placeholder||(!t.enabled&&!missing(t))){dismiss(1500);return;}
      if(t.id==='__more')return;
      if(t.id==='shelf'||t.id==='merge_pdf'||t.id==='send_to_phone'){
        const token=session;dropped=false;
        void invoke('conversion_drop',{token,target:t.id}).then(()=>{if(token===session)void close(true,true)}).catch(e=>{view?.message(String(e),'error');dismiss(2500)});return;
      }
      const token=session;if(t.id==='compress')compressionToken=token;if(t.id==='split_images'){splitToken=token;splitCancelling=false;}jobToken=token;working=!missing(t);dropped=false;view.message(missing(t)?'Waiting for the engine…':'Preparing '+t.label+'…',missing(t)?'queued':'working');
      void invoke('conversion_drop',{token,target:t.id}).catch(e=>{if(jobToken===token){working=false;jobToken=null;}if(session===token&&!dismissed.has(token)){if(compressionToken===token){startBanner(token,plan||{});finishInline({token,status:'error',message:String(e)});}else{if(splitToken===token){splitToken=null;splitCancelling=false;}view?.message(String(e),'error');dismiss(t.id==='split_images'?5400:2600);}}});
    }
    async function enter(p){
      const old=session;
      if(old&&old!==p.token&&old===splitToken){splitToken=null;splitCancelling=false;}
      if(old&&old!==p.token&&!banner?.terminal){void invoke('conversion_cancel',{token:old}).catch(e=>warn('cancel',e));}
      if(old&&old!==p.token&&compressionToken===old){retire(old);compressionToken=null;}
      const ticket=++gen;clearTimeout(timer);retiringBanner?.destroy();retiringBanner=null;banner?.destroy();banner=null;plan=null;scanning=false;session=p.token;dropped=false;lastSaved='';finalState='';lastTargets=p.targets||[];
      retiring?.destroy();retiring=null;view?.destroy();host.hidden=false;view=mount(host,{kind,onBack:()=>void backToWheel(),onSelect:choose,onReveal:()=>void invoke('conversion_open_result',{token:session}).catch(e=>view?.message(String(e),'error'))});
      view.update({settings:settings(),targets:lastTargets,count:p.count||1,prepare:true});
      frame=(async()=>{const edge=await openFrame();if(ticket!==gen||!view)return;view.followLayout();
        // Gate hit tests on the established native coordinate space, not the end of the animation.
        void view.setOpen(true,edge);
      })();
      await frame;
    }
    async function estimate(p){
      // On a resumed queued drop the old toast may already have closed. Do
      // not resurrect a cancelled or replaced ticket, or interrupt a different file.
      if(!allowed()||!p?.token||dismissed.has(p.token)||(compressionToken!==p.token&&p.resumed!==true)||document.documentElement.dataset.shown==='false')return;
      if(session&&session!==p.token){deferredEstimate=p;return;}
      compressionToken=p.token;
      const resumed=!session||p.resumed===true;
      if(!session)await enter({token:p.token,targets:[],count:1});
      await frame;
      if(session!==p.token||!view||panel||banner&&!scanning||dismissed.has(p.token))return;
      if(scanning){scanning=false;banner?.destroy();banner=null;}
      const epoch=++editingEpoch;clearTimeout(timer);
      working=false;jobToken=p.token;compressionContext=true;await hostState(true,!resumed);
      if(epoch!==editingEpoch||session!==p.token)return;
      let focused=!resumed;plan=p;
      try{panel=window.SafeCompression.mount(host,p,{
        back:kind==='wheel'?backToWheel:null,
        geometry,focus:()=>{if(!document.hasFocus()||!focused){focused=true;void hostState(true,true);}},
        cancel:()=>{
          const token=p.token;retire(token);startBanner(token,p);
          void invoke('conversion_cancel',{token}).then(()=>finishInline({token,outcome:'cancelled',status:'cancelled'}),e=>finishInline({token,status:'error',message:String(e)}));
        },
        start:(targetBytes,losslessOnly)=>{
          const token=p.token;if(session!==token||!panel)return;
          const keyboard=panel.node.contains(document.activeElement)&&document.activeElement?.matches(':focus-visible');
          plan={...p,target_bytes:targetBytes};startBanner(token,plan);if(keyboard)banner.focusCancel();working=true;jobToken=token;
          // Real progress/terminal events may arrive before this long-running invoke resolves.
          void invoke('compression_start',{token,targetBytes,losslessOnly}).catch(e=>{
            if(session!==token||banner?.terminal)return;
            // A pre-flight rejection can leave an unused native plan; release only this shell's ticket.
            void invoke('conversion_cancel',{token}).catch(err=>warn('cancel',err));
            finishInline({token,status:'error',message:String(e)});
          });
        }
      });if(!resumed)panel.node.focus({preventScroll:true});}catch(e){removePanel();view?.message(String(e),'error');dismiss(2900);}
    }
    window.addEventListener('startup:compression-estimate',e=>void estimate(e.detail),{signal});
    async function drag(p){
      if(panel||compressionContext||banner&&!banner.terminal)return;
      if(working&&session&&p?.token!==jobToken)return;
      if(!p||(!allowed()&&p.phase!=='leave'))return;
      if(p.phase==='leave'){if(!dropped&&(!p.token||session===p.token)&&!finalState&&host.dataset.feedback!=='working')await close();return;}
      if(p.phase==='error'){
        if(!session||p.token!==session)await enter({...p,targets:[],token:p.token||'error'});
        view?.message(p.message||p.error||'Unsupported file','error');dismiss(1900);return;
      }
      if(!p.token)return;
      if(p.phase==='enter'||p.phase==='targets'||p.phase==='inspect'){if(session===p.token&&Array.isArray(p.targets)&&view){lastTargets=p.targets;view.update({settings:settings(),targets:lastTargets,count:p.count||1,prepare:true});}else await enter(p);if(p.error){view?.message(p.error,'error');dismiss(1900);}return;}
      if(p.phase==='drop'&&p.token!==session){
        // A lost Enter may still be followed by a valid OS Drop. Never choose an
        // unseen format on behalf of the user; this ticket must be tried again.
        await enter({...p,targets:[]});view?.message('Drop again once the formats are visible.','error');dismiss(1600);return;
      }
      if(p.token!==session)return;
      await frame;if(p.token!==session||!view)return;
      if(p.phase==='over'){view.track(p.x,p.y);return;}
      if(p.phase!=='drop')return;
      dropped=true;
      if(p.error){view.message(p.error,'error');dismiss(1800);return;}
      if(kind==='wheel'&&host.querySelector('[data-phase=preparing]')){
        view.message('Drop again once the formats are visible.','error');dismiss(1500);return;
      }
      const t=view.track(p.x,p.y);
      if(!t){
        if(lastTargets.some(t=>['shelf','compress'].includes(t.id)&&!t.placeholder)){view.message('Choose a format or Compress · Esc to cancel','choose');dismiss(14000);}
        else{view.message('No format selected','neutral');dismiss(480);}
        return;
      }
      view.select(t.id);if(t===more)dismiss(12000);
    }
    return {drag,progress:report,close,destroy(){ac.abort();void close(true);},suspend:()=>close(false,true),get working(){return working&&!panel&&session!==compressionToken;},get splitting(){return working&&session===splitToken;},update(){if(!allowed()){if(session)void close(true);}else if(view&&!banner&&!panel)view.update({settings:settings(),targets:lastTargets,prepare:true});},get active(){return !!session||!host.hidden;}};
  }
  window.StartupConversion=Object.freeze({mount,connect,pages});
})();
