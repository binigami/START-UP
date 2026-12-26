import {useEffect,useState} from "react";
import {useIsPresent} from "motion/react";
import {type Patch,type Settings} from "../types";
import {GlassButton,GlassToggle,SegmentedPill} from "./Glass";
import {browserPreview} from "../../../services/tauri";
import {call,engineStatus,errorText,percentage,readableBytes,type ManagerState,type Sample} from "../../../services/studio101";

type Props={s:Settings;change:Patch};
export const presetList=[
  {id:"clr",label:"CLR",hint:"Clear glass / thin rim"},{id:"pil",label:"PIL",hint:"Obsidian / balanced glow"},
  {id:"spl",label:"SPL",hint:"Split chroma / crisp contrast"},{id:"shf",label:"SHF",hint:"Frosted slate / soft depth"},{id:"prm",label:"PRM",hint:"Pure OLED / quiet rim"},
] as const;
export function ShellStyle({s,change,dock=false}:Props&{dock?:boolean}){
  const chosen=dock?s.dock_shell_preset:s.bar_shell_preset;
  const style=presetList.find(v=>v.id===chosen);
  return <section className="s101-preset" aria-label="Liquid glass shell styles">
    <div className="cv-kicker"><span>LIQUID GLASS / SHELL STYLES</span><span>{dock?"DOCK":"BAR"}</span></div>
    {dock&&s.dock_match_bar_theme?<p>The Dock follows the bar. Turn off <b>Match bar theme</b> to style it separately.</p>:<>
      <SegmentedPill label="Quick shell style" options={presetList} value={chosen??""} change={v=>change(dock?{dock_shell_preset:v as Settings["dock_shell_preset"]}:{bar_shell_preset:v as Settings["bar_shell_preset"]})}/>
      <div className="s101-caption"><span>{style?.hint||"Your current custom finish"}</span>{chosen&&<GlassButton onClick={()=>change(dock?{dock_shell_preset:null}:{bar_shell_preset:null})}>Clear preset</GlassButton>}</div></>}
    {!dock&&<SegmentedPill label="Surface crossfade" value={String(s.surface_crossfade_ms)} options={[{id:"0",label:"Off"},{id:"300",label:"300 ms"},{id:"500",label:"500 ms"},{id:"1000",label:"1 s"}]} change={v=>change({surface_crossfade_ms:Number(v)})}/>}
  </section>
}
export function LiveHUDControls({s,change}:Props){
 return <section className="cv-section"><div className="cv-kicker">LIVE STATS / EXPANDED BAR</div>
  <GlassToggle label="Live Stats HUD" hint="Read local system metrics only while your expanded bar shows this strip." on={s.telemetry_enabled} change={v=>change({telemetry_enabled:v})}/>
  <div className="s101-metrics" role="group" aria-label="HUD metrics">{(["cpu","ram","gpu","net"] as const).map(k=><GlassButton key={k} aria-pressed={s["telemetry_"+k as keyof Settings]===true} onClick={()=>change({["telemetry_"+k]:!s["telemetry_"+k as keyof Settings]})}>{k.toUpperCase()}</GlassButton>)}</div>
  <SegmentedPill label="HUD format" value={s.telemetry_detail} options={[{id:"compact",label:"Compact"},{id:"detailed",label:"Detailed"}]} change={v=>change({telemetry_detail:v})}/>
  <small>GPU shows a dash if the driver does not expose a reading.</small></section>
}
export function PerformanceControls({s,change}:Props){
 return <section className="cv-section"><div className="cv-kicker">PERFORMANCE / RENDERING</div>
  <h3>Adaptive performance</h3>
  <SegmentedPill label="Adaptive performance tier" value={s.performance_tier} options={[{id:"auto",label:"AUTO"},{id:"modern",label:"MODERN"},{id:"standard",label:"STD"},{id:"legacy",label:"LEGACY"}]} change={v=>change({performance_tier:v})}/>
  <small>{{auto:"Keeps normal battery use smooth. Battery Saver, heavy CPU use or critically low available memory reduce ambient effects.",modern:"Full glass, ambient motion and expanded live video.",standard:"Balanced effects and gentler sampling.",legacy:"Lower-cost fills, paused ambient media and shorter transitions."}[s.performance_tier]}</small>
  <GlassToggle label="Destroy Settings WebView on close" hint="Release the Studio view when closed. Off keeps it warm for faster reopening. Shared WebView2 processes can remain." on={s.destroy_settings_on_close} change={v=>change({destroy_settings_on_close:v})}/>
 </section>
}
export function Footprint({s,visible,change}:Props & {visible:boolean}){
 const present=useIsPresent();
 const [data,set]=useState<Sample|null>(null),[eng,setEng]=useState<ManagerState|null>(null),[err,msg]=useState(""),[copy,copied]=useState("");
 useEffect(()=>{
   if(!present||!visible||browserPreview)return;
   let live=true,seq=0,timer:number|undefined;
   function pause(){++seq;window.clearTimeout(timer);if(!browserPreview)void call("performance_pause").catch(()=>{});}
   function start(){
     pause();if(!live||document.hidden)return;
     const thisRun=seq;
     const tick=async()=>{if(!live||document.hidden||thisRun!==seq)return;let delay=4000;
       try{const d=await call<Sample>("performance_snapshot",{detail:true,reduced:matchMedia("(prefers-reduced-motion: reduce)").matches});if(!d)throw Error("Snapshot unavailable");
         if(!live||document.hidden||thisRun!==seq)return;set(d);msg("");delay=Math.max(1000,Math.min(4000,d.interval_ms||4000));}
       catch(e){if(!live||thisRun!==seq)return;set(null);msg("Live reading unavailable: "+errorText(e))}
       if(live&&!document.hidden&&thisRun===seq)timer=window.setTimeout(()=>void tick(),delay);
     };void tick();
     engineStatus().then(e=>{if(live&&thisRun===seq)setEng(e)}).catch(()=>{if(live&&thisRun===seq)setEng(null)});
   }start();document.addEventListener("visibilitychange",start);
   return()=>{live=false;document.removeEventListener("visibilitychange",start);pause()};
 },[visible,present,s.performance_tier]);
 const mem=eng?.media?.bytes,doc=eng?.document?.bytes;
 const active=[s.wallpaper_enabled&&"Wallpaper",s.widgets_enabled&&"Widgets",s.dock_enabled&&"Dock",s.living?.enabled&&"Taskbar"].filter(Boolean);
 const lines:[string,string][]=[["Process tree",readableBytes(data?.process_tree_bytes)],["App",readableBytes(data?.host_bytes)],["WebView2 children",readableBytes(data?.webview_bytes)],["Other children",readableBytes(data?.other_child_bytes)],["CPU (system)",percentage(data?.cpu_pct)],["RAM (system)",percentage(data?.ram_pct)+" · "+readableBytes(data?.ram_used)+" / "+readableBytes(data?.ram_total)],["GPU",percentage(data?.gpu_pct)],["Network",data?"↓ "+readableBytes(data.net_down_bps)+"/s · ↑ "+readableBytes(data.net_up_bps)+"/s":"—"],["Active tier",data?.tier||"—"],["Engine disk use","Media "+readableBytes(mem)+" · Documents "+readableBytes(doc)],["Studio",data?.studio_active?"Active · "+(s.destroy_settings_on_close?"destroy on close":"kept warm"):"—"]];
 const card=async()=>{try{await navigator.clipboard.writeText(["START-UP · local benchmark",new Date().toISOString(),...lines.map(([k,v])=>k+": "+v),data?.scope||"", "Offline desktop · No account required · Local engines optional"].join("\n"));copied("Copied benchmark card.")}catch{copied("Clipboard unavailable.")}};
 return <section className="cv-section s101-footprint"><div className="cv-kicker">ABOUT / LIVE FOOTPRINT</div><h3>What’s running now</h3><p>Local measurements. Destroying Studio leaves no Settings WebView instance; shared browser processes may still use RAM. Unavailable counters show a dash.</p>
 {data?.ram_total && data.ram_total<=8*2**30 && s.performance_tier==="modern" ?
 <div><small>{data.ram_total<=4*2**30?"4 GB or less detected — switch to Auto (Legacy)":"8 GB system detected — switch to Auto (Standard)"} to lower RAM and smooth animations.</small>
 <GlassButton onClick={()=>change({performance_tier:"auto"})}>Switch to Auto</GlassButton></div>:null}
 <small>Enabled surfaces: {active.join(", ")||"none"}. Each can add a desktop view. Essentials switches to Auto and turns off Wallpaper, Widgets, Dock and Taskbar. Your layouts are saved.</small>
 <GlassButton onClick={()=>change({performance_tier:"auto",wallpaper_enabled:false,widgets_enabled:false,dock_enabled:false,taskbar_enabled:false,living:{...s.living,enabled:false,replace:false}})}>Low-RAM Essentials</GlassButton>
 <dl>{lines.map(([k,v])=><div key={k}><dt>{k}</dt><dd>{v}</dd></div>)}</dl>{data&&<small>{data.scope}</small>}{err&&<small role="status">{err}</small>}
 <p>Offline desktop · No account required · Local engines optional</p><small>Gyan’s FFmpeg essentials build is GPLv3. LibreOffice is MPL 2.0, with individual licenses for bundled components. Lottie (lottie-web) is MIT. Optional engines are downloaded only on request and do not ship with this app.</small>
 <GlassButton disabled={!data} onClick={()=>void card()}>Copy Benchmark Card</GlassButton><small aria-live="polite">{copy}</small></section>
}
