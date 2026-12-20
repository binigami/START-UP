/* Offline surface, shared by the bar, dock and the Settings preview.
   Never accepts a media URL from settings or constructs file:// URLs: only Rust
   can expose the already-selected import through Tauri's scoped asset protocol. */
(() => {
  'use strict';
  const motion = matchMedia('(prefers-reduced-motion: reduce)');
  const fallback = {rgb:'115 147 206', edge:'64 84 127'};
  const colors = new Map();
  let sourceMemo = null, unlisten = null, channel = null;
  const views = new Set();
  const put = (key, p) => {
    colors.delete(key); colors.set(key, p);
    if (colors.size > 4) colors.delete(colors.keys().next().value);
  };
  function receive(key, p) {
    put(key, p);
    for (const view of views) view.tint(key, p);
  }
  function validRgb(s) {
    return typeof s === 'string' && /^(\d{1,3} ){2}\d{1,3}$/.test(s) && s.split(' ').every(n => +n <= 255);
  }
  // Same-origin WebViews can share the playing bar's colors. No interval, network
  // socket or continuous decoder is required to keep the collapsed Dock tinted.
  function wire() {
    if (unlisten) return;
    if ('BroadcastChannel' in window) {
      try {
        channel = new BroadcastChannel('startup:local-video-palette:v1');
        channel.onmessage = ({data}) => {
          if (typeof data?.key === 'string' && data.key.length <= 8192 && validRgb(data.p?.rgb) && validRgb(data.p?.edge))
            receive(data.key, {rgb:data.p.rgb, edge:data.p.edge});
        };
      } catch { /* Sharing is optional; each shell can sample its own still. */ }
    }
    const detach = window.__TAURI__?.event?.listen?.('live-video:changed', () => {
      sourceMemo = null;
      for (const v of views) v.refresh();
    });
    unlisten = Promise.resolve(detach).catch(() => null);
  }
  function unwire() {
    if (views.size || !unlisten) return;
    const old = unlisten; unlisten = null;
    old.then(fn => fn?.()).catch(() => {});
    channel?.close(); channel = null; sourceMemo = null;
  }
  function resolve(path) {
    if (!sourceMemo || sourceMemo.path !== path) {
      const core = window.__TAURI__?.core;
      const result = core?.invoke && core?.convertFileSrc ? Promise.resolve().then(() => core.invoke('live_video_source')).then(info => {
        if (!info || typeof info.path !== 'string' || !info.path || typeof info.revision !== 'string') return null;
        const url = core.convertFileSrc(info.path, 'asset');
        return {url, key:info.path+'|'+info.revision};
      }).catch(() => null) : Promise.resolve(null);
      sourceMemo = {path, result};
    }
    return sourceMemo.result;
  }
  // Quantized popularity, not a whole-frame average (which muddies saturated
  // artwork). Weight saturation gently, but preserve genuinely monochrome films.
  function palette(video) {
    if (!video.videoWidth || video.readyState < 2) return null;
    try {
      const canvas = document.createElement('canvas'); canvas.width = 24; canvas.height = 16;
      const ctx = canvas.getContext('2d', {willReadFrequently:true,alpha:false});
      if (!ctx) return null;
      ctx.drawImage(video, 0, 0, 24, 16);
      const px = ctx.getImageData(0, 0, 24, 16).data, bins = new Map();
      for (let i=0; i<px.length; i+=4) {
        const r=px[i], g=px[i+1], b=px[i+2], hi=Math.max(r,g,b), lo=Math.min(r,g,b);
        if (hi < 16) continue; // ignore letterbox and black fade-in
        const key=((r>>5)<<6)|((g>>5)<<3)|(b>>5);
        let t=bins.get(key); if (!t) bins.set(key,t=[0,0,0,0,0]);
        t[0]+=1+.9*(hi-lo)/255; t[1]++; t[2]+=r; t[3]+=g; t[4]+=b;
      }
      const ranked = [...bins.values()].sort((a,b)=>b[0]-a[0]);
      if (!ranked.length) return null;
      const avg=t=>t.slice(2).map(v=>Math.round(v/t[1]));
      const a=avg(ranked[0]);
      const secondary=ranked.find(t=>avg(t).reduce((s,c,i)=>s+Math.abs(c-a[i]),0)>80);
      const b=secondary?avg(secondary):a.map(v=>Math.round(v*.68));
      return {rgb:a.join(' '),edge:b.join(' ')};
    } catch { return null; } // WebView decoder/canvas not available: keep fallback.
  }
  function publish(id,p) {
    if (!p) return;
    const last=colors.get(id);
    if (last?.rgb===p.rgb && last?.edge===p.edge) return;
    receive(id,p);
    try {channel?.postMessage({key:id,p});} catch { /* Closing document. */ }
  }
  function mount(host) {
    if (!host) throw new TypeError('LiveVideoSurface needs an empty host');
    host.classList.add('lv-host');
    const paint=host.closest('[data-lv-paint]') || host;
    let opts={enabled:false,expanded:false,quiet:false,active:true,path:null};
    let v=null, source=null, pending=false, token=0, signature='', timer=0, movie=null, dead=false, registered=false;
    let sampleAt=-Infinity, stillAttempted=false, heldStill=false, failed=false, lastPublished=null;
    function state(value){ paint.dataset.lvState=value; host.dataset.lvState=value; }
    const ms=()=>opts.active&&!opts.quiet&&!motion.matches&&!document.hidden
      ? (parseInt(getComputedStyle(paint).getPropertyValue('--surface-fade'),10)||0) : 0;
    let residue=null;
    function clearResidue(){residue?.remove();residue=null;}
    function tint(p){
      const last=paint.style.getPropertyValue('--lv-rgb'),edge=paint.style.getPropertyValue('--lv-edge-rgb');
      paint.style.setProperty('--lv-rgb',p.rgb);paint.style.setProperty('--lv-edge-rgb',p.edge);
      if(last===p.rgb&&edge===p.edge)return;
      if(validRgb(last)&&validRgb(edge)&&ms()&&window.DesktopEffects&& !opts.expanded)
        window.DesktopEffects.wash(host.parentElement,'radial-gradient(100% 90% at 21% 18%,rgb('+last+' / .40),transparent),radial-gradient(100% 80% at 90% 90%,rgb('+edge+' / .45),transparent)',ms());
    }
    function foldFrame(){
      const len=ms(),m=v;
      if(!len||!m||!m.isConnected||m.readyState<2||!m.videoWidth)return;
      clearResidue();
      const c=document.createElement('canvas');c.width=160;c.height=Math.max(1,Math.round(160*m.videoHeight/m.videoWidth));
      // At most one tiny still for a transition; no playing decoder remains after folding.
      c.height=Math.min(160,c.height);
      try{c.getContext('2d')?.drawImage(m,0,0,c.width,c.height);}catch{return}
      c.className='lv-exit-frame';c.setAttribute('aria-hidden','true');host.parentElement.append(c);residue=c;
      c.animate([{opacity:1},{opacity:0}],{duration:len,easing:'ease-in-out'}).finished.then(()=>c.remove(),()=>c.remove());
    }
    function cancelMovie() {
      clearTimeout(timer); timer=0; heldStill=false; movie=null;
      if (!v) return;
      v.onloadedmetadata=v.onloadeddata=v.onseeked=v.ontimeupdate=v.onerror=null;
      v.pause();v.removeAttribute('src');v.load();v.remove();v=null;
    }
    function reset(){
      ++token; pending=false;clearResidue();cancelMovie();source=null;failed=false;sampleAt=-Infinity;stillAttempted=false;lastPublished=null;signature='';
    }
    function pressPlay(m) {
      const p=m.play();
      p?.catch(e=>{
        if (v===m && movie==='play' && e?.name!=='AbortError') { // codec or policy: allow a paused frame, never retry in a loop
          m.pause(); movie='still'; state(m.readyState>=2?'frame':'fallback');
        }
      });
    }
    function listenForMotion(on){
      if (on===registered) return;
      registered=on;
      if (on) {
        views.add(model);wire();motion.addEventListener('change',sync);document.addEventListener('visibilitychange',sync);
      } else {
        views.delete(model);unwire();motion.removeEventListener('change',sync);document.removeEventListener('visibilitychange',sync);
      }
    }
    function sync() {
      if (dead) return;
      const valid=opts.enabled && typeof opts.path==='string' && !!opts.path;
      listenForMotion(valid);
      if (!valid) {
        if (signature || source || pending || v) reset();
        delete paint.dataset.lvActive; delete host.dataset.lvVideo;
        if (opts.enabled){paint.dataset.lvActive='true';tint(fallback);state('unselected');}
        else {delete paint.dataset.lvState;delete host.dataset.lvState;paint.style.removeProperty('--lv-rgb');paint.style.removeProperty('--lv-edge-rgb');}
        return;
      }
      if (signature!==opts.path) {reset();signature=opts.path;tint(fallback);}
      paint.dataset.lvActive='true';
      if (!opts.active || document.hidden) {clearResidue();cancelMovie();delete host.dataset.lvVideo;state('parked');return;}
      if (!source) {
        if (pending||failed) return;
        pending=true;state('loading');const own=token;
        resolve(opts.path).then(x=>{
          if (dead||own!==token) return;pending=false;
          if(!x){failed=true;state('fallback');return;}
          source=x;if(colors.has(x.key))tint(colors.get(x.key));sync();
        });
        return;
      }
      if (failed) {state('fallback');return;}
      const expanded=!!opts.expanded,quiet=opts.quiet || motion.matches;
      const mode=expanded?(quiet?'still':'play'):'sample';
      if(!expanded&&movie&&movie!=='sample')foldFrame();
      else if(expanded)clearResidue();
      host.dataset.lvVideo=String(expanded);
      if (!expanded && (colors.has(source.key)||stillAttempted)) {
        if (colors.has(source.key))tint(colors.get(source.key));
        cancelMovie();state(colors.has(source.key)?'palette':'fallback');return;
      }
      if (movie===mode && v) return;
      if (v && expanded && movie!=='sample') {
        movie=mode;
        if (quiet) {v.pause();state('frame');} else {pressPlay(v);state('playing');}
        return;
      }
      cancelMovie();movie=mode;sampleAt=-Infinity;
      const m=document.createElement('video');v=m;
      m.className='lv-film';m.muted=true;m.defaultMuted=true;m.volume=0;m.loop=true;m.playsInline=true;
      m.controls=false;m.disablePictureInPicture=true;m.preload='auto';m.crossOrigin='anonymous';
      m.setAttribute('aria-hidden','true');m.tabIndex=-1;
      function sample(force) {
        // A black still is not a palette. Keep sampling during playback, throttled below.
        if (v!==m || !source) return;
        const now=performance.now();
        if (!force && now-sampleAt<(document.documentElement.dataset.tier==='standard'?7000:3500))return;
        sampleAt=now;
        const p=palette(m);
        if (p) {lastPublished=p;publish(source.key,p);tint(p);}
        return p;
      }
      const finishSample=()=>{
        if (v!==m) return;
        sample(true); stillAttempted=true; // do not restart a decoder while folded
        cancelMovie();state(lastPublished?'palette':'fallback');
      };
      function stillSeek() {
        if (v!==m || heldStill) return;
        heldStill=true;
        const t=Number.isFinite(m.duration)?Math.min(1.5,m.duration*.18):0;
        if (t>.02 && Math.abs(m.currentTime-t)>.02) {
          try { m.currentTime=t;return; } catch {}
        }
        if (m.readyState>=2) finishSample();
      }
      if (mode==='sample') {
        m.onloadedmetadata=stillSeek;
        m.onseeked=finishSample;
        m.onloadeddata=()=>{if (heldStill&&!m.seeking)finishSample();else stillSeek();};
        timer=setTimeout(()=>{if(v===m)finishSample();},8000);
      } else {
        m.onloadeddata=()=>{
          if (v!==m)return;
          state(movie==='play'?'playing':'frame');sample(true);
        };
        m.ontimeupdate=()=>{if(movie==='play'&&!m.paused)sample(false);};
      }
      m.onerror=()=>{if(v!==m)return;failed=true;cancelMovie();delete host.dataset.lvVideo;state('fallback');};
      if (expanded) host.append(m); // sample from a never-playing, detached decoder
      m.src=source.url;
      if(mode==='play')pressPlay(m);
    }
    const model={
      tint(key,p){if (source?.key===key && opts.enabled) tint(p);},
      refresh(){reset();sync();},
      update(next){if(dead)return;opts={...opts,...next};sync();},
      destroy(){if(dead)return;dead=true;listenForMotion(false);reset();host.classList.remove('lv-host');
        delete paint.dataset.lvActive;delete paint.dataset.lvState;delete host.dataset.lvState;delete host.dataset.lvVideo;
        paint.style.removeProperty('--lv-rgb');paint.style.removeProperty('--lv-edge-rgb');}
    };
    return model;
  }
  window.LiveVideoSurface=Object.freeze({mount});
})();
