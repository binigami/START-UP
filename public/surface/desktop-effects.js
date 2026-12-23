/* The glass overlay only repaints on a settings change. Sampling requests belong to
   visible, expanded views and are released as soon as that view closes. */
(() => {
  'use strict';
  const el=document.documentElement;
  const supported=new Set(['clr','pil','spl','shf','prm']);
  const fps=Object.freeze({modern:1000,standard:2000,legacy:4000});
  const duration = ms=>[0,300,500,1000].includes(Number(ms))?Number(ms):300;
  const invoke=(cmd,args={})=>window.__TAURI__?.core?.invoke?.(cmd,args);
  function wash(node,bg,ms,color='') {
    if(!node||!ms||(!bg&&!color))return;
    const old=document.createElement('span');old.className='shell-old-paint';
    old.setAttribute('aria-hidden','true');old.style.backgroundImage=bg||'none';
    if(color)old.style.backgroundColor=color;
    node.prepend(old);
    const animation=old.animate([{opacity:1},{opacity:0}],{duration:ms,easing:'ease-in-out',fill:'both'});
    animation.finished.then(()=>old.remove(),()=>old.remove());
  }
  function formatRate(num) {
    if(!Number.isFinite(num)||num<0)return '—';
    return num>=1e6?(num/1e6).toFixed(num<1e7?1:0)+'M':num>=1000?(num/1000).toFixed(num<10000?1:0)+'K':Math.round(num)+' B';
  }
  const pct=x=>Number.isFinite(x)?Math.round(x)+'%':'—';
  const gb=x=>Number.isFinite(x)?(x/1073741824).toFixed(1)+' GB':'—';
  function make(kind,onTier) {
    const paint=document.querySelector(kind==='bar'?'.bar-material':'.orb-skin');
    const hud=document.createElement('div');
    hud.className='desktop-stats '+(kind==='bar'?'bar-stats':'dock-stats');
    hud.setAttribute('aria-label','Live system statistics');hud.hidden=true;
    if(kind==='bar')document.querySelector('.clip')?.append(hud);
    let signature=null,enabled=false,hudSeq=0,timer=null,scope='',power=null,tierSeq=0,last=null,metricKey='';
    const key=s=>kind==='bar'||s.dock_match_bar_theme?s.bar_shell_preset:s.dock_shell_preset;
    const select=(s,reduced)=>{
      if(s.performance_tier&&s.performance_tier!=='auto')return s.performance_tier;
      if(reduced)return 'legacy';
      // A late manual-Legacy sample must not survive a Reset to Auto.
      return power==='standard'?'standard':'modern';
    };
    function apply(s,quiet,fn) {
      const theme=kind==='bar'||s.dock_match_bar_theme?s.glass_theme:s.dock_glass_theme, preset=key(s);
      const next=JSON.stringify([theme,preset,kind==='bar'||s.dock_match_bar_theme?s.accent_color:s.dock_accent_color]);
      const changing=signature!==null&&next!==signature, computed=changing&&paint?getComputedStyle(paint):null;
      const behind=computed?.backgroundImage==='none'&&kind==='bar'?getComputedStyle(paint.parentElement):computed;
      const oldPreset=changing&&paint?getComputedStyle(paint,'::before').backgroundImage:null;
      const prior=behind?.backgroundImage||'none',old=oldPreset&&oldPreset!=='none'
        ? oldPreset+(prior!=='none'?', '+prior:'') : prior, color=behind?.backgroundColor;
      if(supported.has(preset))el.dataset.quickStyle=preset;else delete el.dataset.quickStyle;
      el.style.setProperty('--surface-fade',(quiet?0:duration(s.surface_crossfade_ms))+'ms');
      signature=next;fn();
      if(changing)wash(paint,old,quiet?0:duration(s.surface_crossfade_ms),color);
    }
    async function refreshTier(s,reduced,force=false){
      if(s.performance_tier!=='auto' && s.performance_tier!=='modern'){scope='';power=null;++tierSeq;return;}
      const next=s.performance_tier+String(reduced);
      if(!force&&scope===next)return;
      scope=next;const id=++tierSeq;
      try {
        const result=await invoke('performance_tier',{reduced});
        if(id===tierSeq){
          const paused=String(!!result?.pause_ambient);
          if(el.dataset.ambientPaused!==paused){
            el.dataset.ambientPaused=paused;
            document.dispatchEvent(new Event("ambientchange"));
          }
          reportTier(result?.tier??result);
        }
      } catch { /* Unsupported OS: explicit settings and reduced motion still work. */ }
    }
    function reportTier(tier){
      if(Object.hasOwn(fps,tier)&&tier!==power){power=tier;onTier();}
    }
    function render(s,value) {
      hud.replaceChildren();hud.dataset.detail=s.telemetry_detail||'compact';
      const add=(name,value,detail)=>{
        const c=document.createElement('span'); c.textContent=name+' '+value;
        if(detail){c.title=detail;c.setAttribute('aria-label',name+' '+value+', '+detail);}hud.append(c);
      };
      if(s.telemetry_cpu!==false)add('CPU',pct(value.cpu_pct));
      if(s.telemetry_ram!==false)add('RAM',pct(value.ram_pct),gb(value.ram_used)+' used of '+gb(value.ram_total));
      if(s.telemetry_gpu!==false)add('GPU',pct(value.gpu_pct),value.gpu_pct==null?'GPU data unavailable':'');
      if(s.telemetry_net!==false)add('Net','↓'+formatRate(value.net_down_bps)+' ↑'+formatRate(value.net_up_bps),'Network bytes per second');
    }
    function hudActive(active,s,reduced){
      last=[s,reduced];
      active=Boolean(kind!=='dock'&&active&&s.telemetry_enabled&&(!document.hidden)&&
        [s.telemetry_cpu,s.telemetry_ram,s.telemetry_gpu,s.telemetry_net].some(x=>x!==false));
      const key=[s.telemetry_cpu,s.telemetry_ram,s.telemetry_gpu,s.telemetry_net,s.telemetry_detail].join('|');
      const metricsChanged=metricKey!==key;metricKey=key;
      if(active===enabled){if(active&&metricsChanged)render(s,hud._stats||{});return;}
      enabled=active;hud.hidden=!enabled;const token=++hudSeq;clearTimeout(timer);hud._stats=null;
      if(!enabled){Promise.resolve(invoke('performance_pause')).catch(()=>{});return;}
      render(s,{});
      async function sample(){
        let data;
        try {data=await invoke('performance_snapshot',{reduced:last[1],detail:false});}catch{}
        if(token!==hudSeq||!enabled)return;
        if(data&&typeof data==='object'){
          if(last[0].performance_tier==='auto')reportTier(data.tier);hud._stats=data;render(last[0],data);
        }
        timer=setTimeout(sample,fps[el.dataset.tier]??2000);
      }
      if(window.__TAURI__?.core?.invoke)void sample();
    }
    return {apply,select,refreshTier,reportTier,hudActive};
  }
  window.DesktopEffects=Object.freeze({make,wash,duration,formatRate});
})();
