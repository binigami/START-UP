import {useCallback,useEffect,useRef,useState} from "react";
import {type Settings,type Patch} from "../types";
import {GlassButton,GlassToggle,SegmentedPill} from "./Glass";
import {browserPreview} from "../../../services/tauri";
import {conversionApi} from "../../../services/conversion";
import {call,sub,engineStatus,engineAction,pendingJob,errorText,readableBytes,type ManagerState,type Pending,type Engine,type EngineAction,type EngineProgress} from "../../../services/studio101";

type Route={engine:Engine|"engines";seq:number};
function isActive(p:EngineProgress|null){return !!p&&!["ready","removed","cancelled","error","idle"].includes(p.stage)}
const names={ffmpeg:"Media Engine · FFmpeg",soffice:"Document Engine · LibreOffice"};
function ProgressLine({p}:{p:EngineProgress}){
 const pct=typeof p.total==="number"&&p.total>0?Math.max(0,Math.min(100,100*p.downloaded/p.total)):null;
 return <div className="s101-progress" role="status">
  {isActive(p)&&<progress aria-label="Installation progress" value={pct??undefined} max={100}/>}
  <b>{({downloading:"Downloading…",verifying:"Verifying SHA-256…",extracting:"Setting up…",installing:"Installing…",ready:"Ready"} as Record<string,string>)[p.stage]||p.stage.slice(0,1).toUpperCase()+p.stage.slice(1)}</b><span>{p.message}</span>
  {p.stage==="downloading"&&p.downloaded>0&&<small>{readableBytes(p.downloaded)}{p.total!=null&&" of "+readableBytes(p.total)}{p.speed!=null&&" · "+readableBytes(p.speed)+"/s"}{p.eta!=null&&" · about "+Math.ceil(p.eta)+" s left"}</small>}
 </div>
}
export function EngineManager({s,change,route,refresh,onBusy,revision}:{revision:number;onBusy:(v:boolean)=>void;s:Settings;change:Patch;route:Route|null;refresh:()=>Promise<void>}){
 const [privateMode,mask]=useState(true);
 const [storage,describe]=useState<ManagerState|null>(null),[progress,report]=useState<EngineProgress|null>(null),[job,setJob]=useState<Pending|null>(null),[busy,setBusy]=useState<Engine|string|null>(null),[failure,fail]=useState<Partial<Record<Engine,string>>>({}),[notice,say]=useState(""),[confirm,setConfirm]=useState<Engine|null>(null),[dropping,setDropping]=useState(false),[now,setNow]=useState(0);
 const life=useRef(true),seq=useRef(0),stream=useRef(0),actions=useRef(false),dir=useRef(false),startedAt=useRef<{engine:Engine|null;at:number}>({engine:null,at:0});
 const check=useCallback(async()=>{const n=++seq.current,stamp=stream.current;if(browserPreview)return;
   try{const st=await engineStatus();if(life.current&&seq.current===n&&st){say(v=>v.startsWith("Engine status not available:")?"":v);describe(st);fail(v=>({...v,...(st.media.path?{ffmpeg:undefined}:{}),...(st.document.path?{soffice:undefined}:{})}));if(stamp===stream.current)report(st.progress)}}catch(e){if(life.current&&seq.current===n)say("Engine status not available: "+errorText(e))}
 },[]);
 useEffect(()=>{life.current=true;let disposed=false;const stops:(()=>void)[]=[];
   const watch=<T,>(event:string,cb:(v:T)=>void)=>sub<T>(event,v=>{if(!disposed)cb(v)}).then(f=>{if(disposed)f();else stops.push(f)});
   const init=async()=>{if(browserPreview)return;
     let q=0,privacyRevision=0;
     await Promise.allSettled([watch<boolean>("privacy:changed",v=>{privacyRevision++;mask(v)}),watch<Pending|null>("conversion:pending",v=>{q++;setJob(v)}),
       watch<EngineProgress>("engine:progress",p=>{stream.current++;report(p);if(!isActive(p)&&!actions.current){void check();void refresh()}}),
       watch<{status:string;message:string}>("conversion:queue_result",v=>say(v.message))]);
     const revision=privacyRevision;
     void call<boolean>("safe_mode").then(v=>{if(!disposed&&revision===privacyRevision)mask(!!v)}).catch(()=>{});
     const n=q;void pendingJob().then(v=>{if(!disposed&&n===q)setJob(v)}).catch(()=>{});
     if(!disposed)void check();
   };void init();return()=>{disposed=true;life.current=false;++seq.current;stops.forEach(f=>f())};
 },[check,refresh]);
 useEffect(()=>{if(revision)void check()},[revision,check]);
 useEffect(()=>{if(!route)return;const card=document.getElementById("engine-"+route.engine);if(!card)return;
   const f=window.requestAnimationFrame(()=>{card.scrollIntoView({block:"center"});card.focus({preventScroll:true})});return()=>window.cancelAnimationFrame(f);
 },[route]);
 const workingEngine=progress&&isActive(progress)?progress.engine:busy==="ffmpeg"||busy==="soffice"?busy:null;
 useEffect(()=>{onBusy(!!busy||!!workingEngine)},[busy,workingEngine,onBusy]);
 useEffect(()=>{if(!workingEngine){startedAt.current={engine:null,at:0};return}if(startedAt.current.engine!==workingEngine)startedAt.current={engine:workingEngine,at:Date.now()};setNow(Date.now());const id=window.setInterval(()=>setNow(Date.now()),1000);return()=>window.clearInterval(id)},[workingEngine]);
 useEffect(()=>{(["ffmpeg","soffice"] as const).forEach(k=>{if(progress?.engine===k&&(progress.stage==="ready"||progress.stage==="removed"))fail(v=>{const n={...v};delete n[k];return n})})},[progress]);
 const local=async(f:()=>Promise<unknown>,after:string,key="control")=>{if(actions.current)return;actions.current=true;setBusy(key);say("");try{const result=await f();if(life.current&&result!==null)say(after);if(life.current){await check();await refresh()}}catch(e){if(life.current)say(errorText(e))}finally{actions.current=false;if(life.current)setBusy(null)}};
 const install=async(k:Engine,a:EngineAction)=>{
   if(a==="official"){try{await engineAction(k,"official");if(life.current)say("Opened the engine setup guide on our website.")}catch(e){if(life.current)say(errorText(e))}return}
   if(a==="cancel"){try{await engineAction(k,"cancel");if(life.current)await check()}catch(e){if(life.current)say(errorText(e))}return}
   if(actions.current)return;actions.current=true;setBusy(k);setConfirm(null);fail(v=>({...v,[k]:undefined}));say("");startedAt.current={engine:k,at:Date.now()};
   try{await engineAction(k,a);if(life.current){await check();await refresh()}}
   catch(e){if(life.current){fail(v=>({...v,[k]:errorText(e)}));await check()}}
   finally{actions.current=false;if(life.current)setBusy(null)}
 };
 const elapsedS=(k:Engine)=>{const s=startedAt.current.at?Math.max(0,Math.round(((now||startedAt.current.at)-startedAt.current.at)/1000)):null;return s==null||startedAt.current.engine!==k?"00:00":[Math.floor(s/60),s%60].map(n=>String(n).padStart(2,"0")).join(":")};
 const expectation=(k:Engine)=>k==="soffice"?"Windows is downloading and installing LibreOffice. After approving Windows permission, this usually takes 2–6 minutes.":"Downloading the Media Engine. A large download can take several minutes on a slow connection.";
 const queueAction=async(action:"convert"|"cancel")=>{if(!job||dropping)return;setDropping(true);try{await call("conversion_pending_action",{id:job.id,action});if(life.current)say(action==="cancel"?"Queued drop cleared.":"Queued conversion requested.")}catch(e){if(life.current)say(errorText(e))}finally{if(life.current)setDropping(false)}};
 return <section id="engine-engines" tabIndex={-1} className="cv-section s101-manager" aria-label="Engine Manager">
   <div className="cv-kicker">ENGINES / OPTIONAL LOCAL TOOLS</div><div className="cv-title-row"><div><h3>Engine Manager</h3><p>Images work offline now. Install optional engines with one click; files waiting to convert resume when ready.</p></div><GlassButton disabled={browserPreview||!!busy||!!workingEngine} onClick={()=>void local(async()=>{},"Detection refreshed.")}>Check again</GlassButton></div>
   {browserPreview&&<small>Open the desktop app to manage real engines. This preview never installs anything.</small>}
   {job&&<aside className="s101-queue" role="status"><span className="cv-kicker">WAITING TO CONVERT</span><b>{privateMode?"Hidden file":job.source_name}{job.count>1?" + "+(job.count-1):""} → {job.target.toUpperCase()}</b><p>Needs the free {names[job.engine]}{job.engine==="ffmpeg"?" (~113 MB; the exact download size varies)":""} once. Your original stays where it is.</p><div className="cv-actions"><GlassButton disabled={dropping} onClick={()=>void queueAction("cancel")}>Not Now</GlassButton>
    <GlassButton disabled={browserPreview} onClick={()=>void install(job.engine,"official")}>Manual Install on Website</GlassButton>
    {storage?.[job.engine==="ffmpeg"?"media":"document"]?.path&&<GlassButton disabled={!!busy||dropping} onClick={()=>void queueAction("convert")}>Convert this drop</GlassButton>}</div></aside>}
   {(["ffmpeg","soffice"] as const).map(k=>{const media=k==="ffmpeg",info=storage?.[media?"media":"document"],p=progress?.engine===k?progress:null,working=isActive(p),installed=!!info?.path;
      const active=working||busy===k,disabled=browserPreview||!!busy||isActive(progress);const err=installed||active?null:failure[k]||(p?.stage==="error"?p.message:null);const stageStarted=busy===k&&!working;
      return <article key={k} id={"engine-"+k} tabIndex={-1} className="s101-engine-card" data-focused={route?.engine===k||job?.engine===k}>
        <div className="cv-engine-name"><h4>{names[k]}</h4><span className="cv-badge" data-ready={installed}>{installed?"Ready":storage?(media?"Needs Media Engine":"Needs Document Engine"):"Not checked"}</span></div>
        <p>{media?"Convert and compress video and audio (MP4, MKV, WebM, MP3, WAV and more) with FFmpeg. No administrator permission or PATH changes needed for the default location.":"Convert DOCX/PPTX to and from PDF (PDF import is best effort), and XLSX to PDF with LibreOffice. Windows may ask for administrator permission during installation."}</p>
        {!media&&storage&&!storage.winget&&!installed&&<small role="status">Windows Package Manager was not found. Use Manual Install on Website, then locate soffice.exe.</small>}
        {info?.path&&<p className="cv-path">{info.version||k} · {info.path}</p>}
        <small>Disk use: {readableBytes(info?.bytes)}{info?.managed?" · Managed here":installed?" · Existing installation":""}{info?.cleanup_bytes!=null?" · Additional managed files: "+readableBytes(info.cleanup_bytes):""}</small>
        <div className="cv-actions">
          {<GlassButton disabled={disabled} className="s101-primary" onClick={()=>void install(k,installed?"update":"install")}>{err?"Retry":installed?(media&&!info?.managed?"Install managed copy":"Update / Reinstall"):"Install Engine"}</GlassButton>}
          <GlassButton disabled={disabled} onClick={()=>void local(()=>conversionApi.pick(k,false),"Location checked.")}>{media?"Locate ffmpeg.exe…":"Locate soffice.exe…"}</GlassButton>
          {active&&<GlassButton disabled={stageStarted&&!working} onClick={()=>void install(k,"cancel")}>Cancel installation</GlassButton>}
          {(info?.managed||info?.cleanup_bytes!=null)&&<GlassButton disabled={disabled} onClick={()=>setConfirm(k)}>Uninstall / Free Space</GlassButton>}
          <GlassButton disabled={browserPreview} onClick={()=>void install(k,"official")}>Manual Install on Website</GlassButton>
        </div>
        {confirm===k&&<div className="cv-confirm"><p>Remove only this app’s managed engine files? Your conversions and separately installed engines stay on disk.</p><GlassButton onClick={()=>setConfirm(null)}>Keep engine</GlassButton><GlassButton onClick={()=>void install(k,"uninstall")}>Confirm uninstall</GlassButton></div>}
        {p&&p.stage!=="error"&&<ProgressLine p={p}/>}
        {active&&<div className="s101-live" role="timer"><b>{k==="soffice"?"Installing… ":""}{elapsedS(k)} elapsed</b><small>{expectation(k)}</small></div>}
        {err&&<p className="s101-error" role="alert">{err}</p>}
        <small>{media?"Gyan’s FFmpeg essentials build (GPLv3) is checked against the publisher’s SHA-256 before use. Disk use counts ffmpeg and ffprobe.":"LibreOffice uses MPL 2.0 and separate licenses for included components. If WinGet is unavailable, use Manual Install on Website."} Not bundled with the app.{installed&&!info?.managed&&(media?" Installing a managed copy leaves this installation untouched.":" Updating can change the existing system installation. Remove it in Windows Settings.")}</small>
      </article>
   })}
   <div className="s101-storage"><b>Engine storage</b><p className="cv-path">{storage?.directory||s.engines_dir||"Local app data / StartUp / engines"}</p>
    <GlassButton disabled={browserPreview||!!busy||isActive(progress)} onClick={()=>{if(dir.current)return;dir.current=true;void local(()=>call("engine_pick_directory"),"Storage location checked.").finally(()=>{dir.current=false})}}>Change Folder…</GlassButton><small>One local engine folder for staging and installation; no separate download directory. System-installed LibreOffice stays in its original location.</small></div>
   <GlassToggle label="Auto-popup on missing engine drop" hint="Open the matching engine card when a dropped file needs it." on={s.conversion_engine_autopopup} change={v=>change({conversion_engine_autopopup:v})}/>
   <GlassToggle label="Convert my dropped file automatically when install finishes" hint="Only the waiting drop is resumed, once." on={s.conversion_auto_resume} change={v=>change({conversion_auto_resume:v})}/>
   <SegmentedPill label="Format visibility" options={[{id:"all",label:"All supported"},{id:"ready",label:"Ready only"}]} value={s.conversion_ready_only?"ready":"all"} change={v=>change({conversion_ready_only:v==="ready"})}/>
   {notice&&<p role="status" className="cv-confirm">{notice}</p>}
 </section>
}
export function SampleFiles(){const [msg,set]=useState(""),[busy,choose]=useState(false);const sample=async(format:"png"|"pdf")=>{choose(true);try{const path=await call<string>("conversion_sample",{format});set("Ready to drag: "+path)}catch(e){set(errorText(e))}finally{choose(false)}};
 return <section className="cv-section s101-samples"><div className="cv-kicker">PLAYGROUND / LOCAL FILES</div><h3>Try a sample file</h3><p>Make a tiny image or a real two-page document. Drag it from the folder onto the bar or Dock to try your first conversion.</p><div className="cv-actions">{(["png","pdf"] as const).map(k=><GlassButton key={k} disabled={busy||browserPreview} onClick={()=>void sample(k)}>Make sample {k.toUpperCase()}</GlassButton>)}</div>{msg&&<small className="cv-path" role="status">{msg}</small>}</section>
}
