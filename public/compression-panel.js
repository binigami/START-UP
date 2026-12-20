/* The panel holds only a native ticket and byte estimates. It never receives a source path. */
(() => {
  'use strict';
  const node=(tag,cls,text)=>{const e=document.createElement(tag);if(cls)e.className=cls;if(text!=null)e.textContent=text;return e;};
  const button=(text,handler,cls='')=>{const e=node('button',cls,text);e.type='button';e.addEventListener('click',handler);return e;};
  const valid=n=>Number.isSafeInteger(n)&&n>0;
  const fmt=n=>n<1000?n+' B':n<1e6?Number((n/1000).toFixed(2))+' KB':Number((n/1e6).toFixed(2))+' MB';
  function mount(host,p,{start,cancel,focus,geometry,back}) {
    if(!valid(p.original_bytes))throw Error('No readable bytes were found. Your original is unchanged.');
    const original=p.original_bytes,clamp=n=>Math.max(1,Math.min(original,Math.round(n)||1));
    const floor=clamp(p.safe_min_bytes),balanced=clamp(p.recommended_bytes),exact=clamp(p.lossless_floor_bytes),minimum=p.allow_aggressive?1:floor;
    let lossless=p.mode==='lossless_first',bytes=Math.max(minimum,clamp(lossless?exact:p.mode==='custom_target'?p.custom_target_bytes:balanced));
    let scale=bytes>=1e6?1e6:1000,okay=true,running=false,disposed=false;
    const panel=node('section','sc-panel');panel.setAttribute('role','dialog');panel.setAttribute('aria-label','Safe-window compression');panel.dataset.shellNoDrag='';
    const top=node('div','sc-heading'),eyebrow=node('span','sc-eyebrow','LOCAL  /  SAFE WINDOW'),title=node('h2','','Compress a copy'),name=node('div','sc-filename',p.name||'Dropped file');name.title=p.name||'';
    top.append(eyebrow,title,name);
    const form=node('div','sc-fields');
    const readout=node('output','sc-readout');readout.setAttribute('aria-label','Original and target sizes');
    const range=node('input','sc-range');range.type='range';range.min=String(minimum);range.max=String(original);range.step='1';range.setAttribute('aria-label','Target size slider');
    const meter=node('div','sc-meter');meter.setAttribute('aria-hidden','true');
    const pos=n=>100*Math.max(0,Math.min(1,(n-minimum)/Math.max(1,original-minimum)))+'%';
    meter.style.setProperty('--safe-mark',pos(floor));meter.style.setProperty('--rec-mark',pos(balanced));meter.style.setProperty('--exact-mark',pos(exact));
    const zones=node('div','sc-zones'),choose=(n,only=false)=>{lossless=only;set(Math.max(minimum,n));};
    zones.append(button('Aggressive',()=>choose(floor)),button('Safe recommended',()=>choose(balanced)),button('Lossless',()=>choose(exact,true)));
    const edits=node('div','sc-edits');
    function field(label){const l=node('label','sc-label',label),i=node('input');i.type='number';i.step='any';i.inputMode='decimal';l.append(i);edits.append(l);return i;}
    const reduction=field('Reduce by (%)'),size=field('Exact target');
    const unitLabel=node('label','sc-label','Unit'),units=node('select');for(const [label,value] of [['KB','1000'],['MB','1000000']]){const opt=node('option','',label);opt.value=value;units.append(opt);}
    units.setAttribute('aria-label','Target size unit');unitLabel.append(units);edits.append(unitLabel);units.value=String(scale);
    const chips=node('div','sc-chips');for(const n of [500000,1000000,2000000])if(n>=minimum&&n<original)chips.append(button(fmt(n),()=>choose(n)));
    const hint=node('p','sc-hint'),policy=node('p','sc-policy','Keeps all pages, images, text and tracks. Only quality may change; the original stays untouched.');
    const foot=node('footer','sc-foot'),cancelBtn=button('Cancel',()=>cancel()),go=button('Compress',()=>{
      if(!okay||running||disposed)return;
      running=true;go.disabled=true;start(bytes,lossless);
    },'sc-primary');
    if(back)foot.append(button('‹ Back',back,'sc-back'));
    foot.append(cancelBtn,go);form.append(readout,range,meter,zones,edits,chips,hint,policy);panel.append(top,form,foot);
    function show(origin=null){
      const pct=(1-bytes/original)*100;range.value=String(bytes);range.setAttribute('aria-valuetext',fmt(bytes));
      if(origin!==size)size.value=String(Number((bytes/scale).toFixed(6)));
      if(origin!==reduction)reduction.value=String(Number(pct.toFixed(2)));
      readout.textContent=fmt(original)+' → '+fmt(bytes)+'  (−'+Number(pct.toFixed(1))+'%)';
      hint.textContent=okay?(lossless?'Lossless first · ':'')+'Safe floor ≈ '+fmt(floor)+' · lossless ≈ '+fmt(exact)+'. Estimates, not guarantees.':
        'Enter a target from '+fmt(minimum)+' to '+fmt(original)+'.';
      hint.dataset.invalid=String(!okay);go.disabled=!okay||running;
      size.min=String(minimum/scale);size.max=String(original/scale);reduction.min='0';reduction.max=String((1-minimum/original)*100);
    }
    function set(n,origin=null){if(running)return;okay=valid(n)&&n>=minimum&&n<=original;if(okay)bytes=n;show(origin);}
    range.addEventListener('input',()=>{lossless=false;set(Number(range.value))});
    size.addEventListener('input',()=>{lossless=false;set(size.value===''?NaN:Math.round(size.valueAsNumber*scale),size)});
    reduction.addEventListener('input',()=>{lossless=false;const n=reduction.valueAsNumber;set(n<0||n>100||!Number.isFinite(n)?NaN:Math.round(original*(1-n/100)),reduction)});
    units.addEventListener('change',()=>{scale=Number(units.value);okay=true;show()});
    panel.addEventListener('pointerdown',e=>{if(e.isPrimary!==false&&e.button===0)focus?.()},{capture:true});
    panel.addEventListener('keydown',e=>{
      if(e.key==='Escape'){e.preventDefault();e.stopImmediatePropagation();cancel();return;}
      if(e.key==='Tab'){
        const list=[...panel.querySelectorAll('button,input,select')].filter(n=>!n.disabled&&!n.closest('[inert],[hidden]')&&n.getClientRects().length);
        if(list.length&&(e.shiftKey&&document.activeElement===list[0]||!e.shiftKey&&document.activeElement===list.at(-1))){
          e.preventDefault();(e.shiftKey?list.at(-1):list[0]).focus({preventScroll:true});
        }
      }
    });
    function layout(){
      if(disposed)return;const a=host.getBoundingClientRect(),w=panel.offsetWidth,h=panel.offsetHeight;
      const x=Math.max(2,Math.min(innerWidth-w-2,a.x+(a.width-w)/2));
      const y=Math.max(2,Math.min(innerHeight-h-2,host.id==='dock-conversion'?a.y+(a.height-h)/2:a.top));
      panel.style.left=x+'px';panel.style.top=y+'px';geometry?.();
    }
    // Keep the controls out of the orb's clipped circle and the bar's scaled glass.
    document.body.append(panel);document.documentElement.dataset.compressionPanel='true';
    const ro=new ResizeObserver(layout);ro.observe(panel);ro.observe(host);window.addEventListener('resize',layout);
    show();layout();panel.tabIndex=-1;
    return {cancel,layout,get node(){return panel},destroy(){if(disposed)return;disposed=true;ro.disconnect();window.removeEventListener('resize',layout);panel.remove();delete document.documentElement.dataset.compressionPanel;geometry?.();}};
  }
  // This is a child of the live shell, never a body-level window or dialog.
  // Elapsed time is measured; only backend observations can set the progress value.
  function inline(host,plan,{cancel,openResult,dismiss,geometry,closeMs}) {
    const pill=node('section','sc-inline');pill.dataset.shellNoDrag='';pill.setAttribute('aria-label','Compression');
    const line=node('div','sc-line'),status=node('div','sc-summary'),sub=node('div','sc-detail');
    status.setAttribute('role','status');status.setAttribute('aria-label','Compression status');
    const time=node('span','sc-elapsed');time.setAttribute('aria-live','off');
    const actions=node('div','sc-actions'),stop=button('Cancel',cancel),open=button('Open',()=>action('open')),folder=button('Folder',()=>action('reveal'));
    open.setAttribute('aria-label','Open compressed file');folder.setAttribute('aria-label','Open containing folder');
    actions.append(stop,open,folder);line.append(status,time);pill.append(line,sub,actions);
    const progress=node('progress','sc-progress');progress.max=100;progress.setAttribute('aria-label','Compression progress');pill.append(progress);
    host.scInline=pill;host.dataset.compressionInline='true';host.append(pill);document.documentElement.dataset.compressionInline='true';
    let disposed=false,terminal=false,started=performance.now(),elapsedMs=0,stamp=0,timer=0,clock=0,remaining=0,hover=false,nativeHover=null,cancelling=false,lastSecond=-1;
    const ro=new ResizeObserver(()=>geometry?.());ro.observe(pill);geometry?.();
    const seconds=ms=>(ms/1000).toFixed(1)+'s';
    function tick(){const ms=Math.max(elapsedMs,performance.now()-started);const tenth=Math.floor(ms/100);if(tenth!==lastSecond){lastSecond=tenth;time.textContent=seconds(ms);}}
    function schedule(){clearTimeout(timer);timer=0;if(!disposed&&terminal&&remaining>0&&!hover){stamp=performance.now();timer=setTimeout(()=>{timer=0;remaining=0;dismiss();},remaining);}}
    function hoverEdge(inside){
      if(inside===hover)return;
      hover=inside;
      if(inside&&timer){remaining=Math.max(1,remaining-(performance.now()-stamp));clearTimeout(timer);timer=0;}
      else if(!inside)schedule();
    }
    pill.addEventListener('pointerenter',()=>{nativeHover=null;hoverEdge(true);});
    pill.addEventListener('pointerleave',()=>{nativeHover=null;hoverEdge(false);});
    // A native click-through change may swallow the WebView's final mouseleave.
    pill.addEventListener('sc-native-hover',e=>{nativeHover=!!e.detail;hoverEdge(nativeHover);});
    async function action(which){
      try{await openResult(which);}catch(e){if(!disposed)sub.textContent='Could not open '+(which==='open'?'the file':'the folder')+': '+String(e);}
    }
    function working(p={}){
      if(disposed||terminal)return;
      if(Number.isFinite(p.elapsed_ms)&&p.elapsed_ms>elapsedMs){elapsedMs=p.elapsed_ms;started=Math.min(started,performance.now()-elapsedMs);}
      const pct=Number.isFinite(p.percent)?Math.max(0,Math.min(100,p.percent)):null;
      pill.dataset.outcome='working';
      status.textContent=cancelling?'Cancelling…':(p.message||'Preparing compression…');
      if(cancelling||pct===null)progress.removeAttribute('value');else progress.value=pct;
      sub.textContent=cancelling?'Stopping safely.':pct===null?'':pct+'%';
      stop.hidden=false;stop.disabled=cancelling;open.hidden=folder.hidden=true;progress.hidden=false;
      tick();if(!clock)clock=setInterval(tick,250);
    }
    function finish(p){
      if(disposed||terminal)return;terminal=true;clearInterval(clock);clock=0;
      const elapsed=Number.isFinite(p.elapsed_ms)?p.elapsed_ms:Math.max(elapsedMs,performance.now()-started);
      const old=p.source_bytes??plan.original_bytes,n=p.output_bytes,t=p.target_bytes??plan.target_bytes;
      const saved=p.status==='saved'||p.outcome==='success'||p.outcome==='floor';
      const outcome=p.outcome||(saved?(valid(t)&&valid(n)&&n>t?'floor':'success'):p.status==='skipped'?(/already exists/i.test(p.message||'')?'duplicate':'optimized'):p.status==='cancelled'?'cancelled':'error');
      pill.dataset.outcome=outcome;time.textContent='';progress.hidden=true;stop.hidden=true;
      const sizes=valid(old)&&valid(n)?fmt(old)+' → '+fmt(n):'';
      const target=valid(t)?fmt(t):'the request';
      let detail='';
      switch(outcome){
        case 'success':status.textContent='✓ Compressed'+(sizes?' · '+sizes+' (−'+Math.round(100*(1-n/old))+'%)':'');detail='Saved in '+seconds(elapsed);break;
        case 'floor':status.textContent='✓ Saved smallest safe size'+(sizes?' · '+sizes:'');detail='Target '+target+' was below the safe limit. Saved in '+seconds(elapsed)+'.';break;
        case 'optimized':status.textContent='Already optimized'+(valid(old)?' ('+fmt(old)+')':'');detail='Original kept untouched.';break;
        case 'duplicate':status.textContent='A compressed copy already exists.';detail='No file was replaced.';break;
        case 'cancelled':status.textContent='Cancelled · Original kept.';break;
        default:status.textContent=p.message||'Compression failed. Original kept.';break;
      }
      sub.textContent=detail;status.title=[status.textContent,detail].filter(Boolean).join(' ');
      open.hidden=folder.hidden=!['success','floor','duplicate'].includes(outcome);
      remaining=['floor','error'].includes(outcome)?5000:3500;hover=nativeHover??pill.matches(':hover');schedule();geometry?.();
    }
    function cancelPending(){if(terminal||cancelling||disposed)return false;cancelling=true;working();return true;}
    function closeMotion(){
      if(disposed||host.id!=='dock-conversion')return Promise.resolve();
      const dest=document.getElementById('orb')?.getBoundingClientRect(),here=pill.getBoundingClientRect();
      if(dest){pill.style.setProperty('--sc-end-x',(dest.x+dest.width/2-here.x-here.width/2)+'px');pill.style.setProperty('--sc-end-y',(dest.y+dest.height/2-here.y-here.height/2)+'px');}
      pill.style.setProperty('--sc-close-ms',(closeMs?.()??300)+'ms');pill.dataset.closing='true';geometry?.();
      const list=pill.getAnimations().filter(a=>a.transitionProperty==='width'||a.transitionProperty==='height');
      if(!list.length)return Promise.resolve();
      const limit=Math.max(...list.map(a=>Number(a.effect?.getComputedTiming().endTime)||0));
      return new Promise(resolve=>{
        const moved=new Set(list.map(a=>a.transitionProperty));
        let done=false,paint=0;
        const finish=()=>{if(done)return;done=true;cancelAnimationFrame(paint);clearTimeout(fallback);clearTimeout(watchdog);pill.removeEventListener('transitionend',ended);resolve();};
        const afterPaint=()=>{
          if(done||paint)return;
          if(disposed||document.hidden){finish();return;}
          // Under load a timer may run before Chromium dispatches queued CSS
          // events. Present the final artwork before releasing the shell.
          paint=requestAnimationFrame(()=>{paint=requestAnimationFrame(()=>{paint=0;finish();});});
        };
        const ended=e=>{if(e.target===pill&&moved.delete(e.propertyName)&&!moved.size)afterPaint();};
        pill.addEventListener('transitionend',ended);
        const fallback=setTimeout(afterPaint,limit+240),watchdog=setTimeout(finish,limit+1500);
      });
    }
    working();return {working,finish,cancelPending,closeMotion,focusCancel:()=>stop.focus({preventScroll:true}),get terminal(){return terminal;},destroy(){if(disposed)return;disposed=true;clearInterval(clock);clearTimeout(timer);ro.disconnect();pill.remove();if(host.scInline===pill){delete host.scInline;delete host.dataset.compressionInline;delete document.documentElement.dataset.compressionInline;}geometry?.();}};
  }
  window.SafeCompression=Object.freeze({mount,inline,formatBytes:fmt});
})();
