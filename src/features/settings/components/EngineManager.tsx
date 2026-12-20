import {useCallback,useEffect,useRef,useState} from "react";
import {type Settings,type Patch} from "../types";
import {GlassButton,GlassToggle,SegmentedPill} from "./Glass";
import {browserPreview} from "../../../services/tauri";
import {conversionApi} from "../../../services/conversion";
import {call,sub,engineStatus,engineAction,pendingJob,errorText,readableBytes,type ManagerState,type Pending,type Engine,type EngineAction,type EngineProgress} from "../../../services/studio101";

type Route={engine:Engine;seq:number};
function isActive(p:EngineProgress|null){return !!p&&!["ready","removed","cancelled","error","idle"].includes(p.stage)}
const names={ffmpeg:"Media Engine",soffice:"Document Engine"};
function ProgressLine({p}:{p:EngineProgress}){
 const pct=typeof p.total==="number"&&p.total>0?Math.max(0,Math.min(100,100*p.downloaded/p.total)):null;
 return <div className="s101-progress" role="status">
  {isActive(p)&&<progress aria-label="Installation progress" value={pct??undefined} max={100}/>}
  <b>{p.stage.slice(0,1).toUpperCase()+p.stage.slice(1)}</b><span>{p.message}</span>
  {p.stage==="downloading"&&<small>{readableBytes(p.downloaded)}{p.total!=null&&" of "+readableBytes(p.total)}{p.speed!=null&&" · "+readableBytes(p.speed)+"/s"}{p.eta!=null&&" · about "+Math.ceil(p.eta)+" s left"}</small>}
 </div>
}
export function EngineManager({s,change,route,refresh}:{s:Settings;change:Patch;route:Route|null;refresh:()=>Promise<void>}){
 const [storage,describe]=useState<ManagerState|null>(null),[progress,report]=useState<EngineProgress|null>(null),[job,setJob]=useState<Pending|null>(null),[busy,setBusy]=useState<Engine|string|null>(null),[failure,fail]=useState<Partial<Record<Engine,string>>>({}),[notice,say]=useState(""),[confirm,setConfirm]=useState<Engine|null>(null),[dropping,setDropping]=useState(false);
 const life=useRef(true),seq=useRef(0),stream=useRef(0),actions=useRef(false),dir=useRef(false);
 const check=useCallback(async()=>{const n=++seq.current,stamp=stream.current;if(browserPreview)return;
   try{const st=await engineStatus();if(life.current&&seq.current===n&&st){describe(st);if(stamp===stream.current)report(st.progress)}}catch(e){if(life.current&&seq.current===n)say("Engine status not available: "+errorText(e))}
 },[]);
 useEffect(()=>{life.current=true;let disposed=false;const stops:(()=>void)[]=[];
   const watch=<T,>(event:string,cb:(v:T)=>void)=>sub<T>(event,v=>{if(!disposed)cb(v)}).then(f=>{if(disposed)f();else stops.push(f)});
   const init=async()=>{if(browserPreview)return;
     let q=0;
     await Promise.allSettled([watch<Pending|null>("conversion:pending",v=>{q++;setJob(v)}),
       watch<EngineProgress>("engine:progress",p=>{stream.current++;report(p);if(!isActive(p)){void check();void refresh()}}),
       watch<{status:string;message:string}>("conversion:queue_result",v=>say(v.message))]);
     const n=q;void pendingJob().then(v=>{if(!disposed&&n===q)setJob(v)}).catch(()=>{});
     if(!disposed)void check();
   };void init();return()=>{disposed=true;life.current=false;++seq.current;stops.forEach(f=>f())};
 },[check,refresh]);
 useEffect(()=>{if(!route)return;const card=document.getElementById("engine-"+route.engine);if(!card)return;
   const f=window.requestAnimationFrame(()=>{card.scrollIntoView({block:"center"});card.focus({preventScroll:true})});return()=>window.cancelAnimationFrame(f);
 },[route]);
 const local=async(f:()=>Promise<unknown>,after:string,key="control")=>{if(actions.current)return;actions.current=true;setBusy(key);say("");try{const result=await f();if(life.current&&result!==null)say(after);if(life.current){await check();await refresh()}}catch(e){if(life.current)say(errorText(e))}finally{actions.current=false;if(life.current)setBusy(null)}};
 const install=async(k:Engine,a:EngineAction)=>{
   if(a==="cancel"){try{await engineAction(k,"cancel");if(life.current)await check()}catch(e){if(life.current)say(errorText(e))}return}
   if(actions.current)return;actions.current=true;setBusy(k);setConfirm(null);fail(v=>({...v,[k]:undefined}));say("");
   try{await engineAction(k,a);if(life.current){await check();await refresh()}}
   catch(e){if(life.current)fail(v=>({...v,[k]:errorText(e)}))}
   finally{actions.current=false;if(life.current)setBusy(null)}
 };
 const queueAction=async(action:"convert"|"cancel")=>{if(!job||dropping)return;setDropping(true);try{await call("conversion_pending_action",{id:job.id,action});if(life.current)say(action==="cancel"?"Queued drop cleared.":"Queued conversion requested.")}catch(e){if(life.current)say(errorText(e))}finally{if(life.current)setDropping(false)}};
 return <section className="cv-section s101-manager" aria-label="Engine Manager">
   <div className="cv-kicker">ENGINES / OPTIONAL LOCAL TOOLS</div><div className="cv-title-row"><div><h3>Engine Manager</h3><p>Pictures work now. Add a tool only when you need it.</p></div><GlassButton disabled={browserPreview||!!busy} onClick={()=>void local(async()=>{await check()},"Detection refreshed.")}>Check again</GlassButton></div>
   {browserPreview&&<small>Open the desktop app to manage real engines. This preview never installs anything.</small>}
   {job&&<aside className="s101-queue" role="status"><span className="cv-kicker">WAITING TO CONVERT</span><b>{job.source_name}{job.count>1?" + "+(job.count-1):""} → {job.target.toUpperCase()}</b><p>Needs the free {names[job.engine]}{job.engine==="ffmpeg"?" (~113 MB; the exact download size varies)":""} once. Your original stays where it is.</p><div className="cv-actions"><GlassButton disabled={dropping} onClick={()=>void queueAction("cancel")}>Not Now</GlassButton>
    {storage?.[job.engine==="ffmpeg"?"media":"document"]?.path&&<GlassButton disabled={!!busy||dropping} onClick={()=>void queueAction("convert")}>Convert this drop</GlassButton>}</div></aside>}
   {(["ffmpeg","soffice"] as const).map(k=>{const media=k==="ffmpeg",info=storage?.[media?"media":"document"],p=progress?.engine===k?progress:null,working=isActive(p),installed=!!info?.path;
      const active=working||busy===k,disabled=browserPreview||!!busy||isActive(progress);const err=failure[k]||(p?.stage==="error"?p.message:null);const stageStarted=busy===k&&!working;
      return <article key={k} id={"engine-"+k} tabIndex={-1} className="s101-engine-card" data-focused={route?.engine===k||job?.engine===k}>
        <div className="cv-engine-name"><h4>{names[k]}</h4><span className="cv-badge" data-ready={installed}>{installed?"Ready":storage?(media?"Needs Media Engine":"Needs Document Engine"):"Not checked"}</span></div>
        <p>{media?"Convert videos and sound with FFmpeg. No administrator permission or PATH changes needed.":"Convert documents with LibreOffice. Windows may ask for administrator permission during installation."}</p>
        {info?.path&&<p className="cv-path">{info.version||k} · {info.path}</p>}
        <small>Disk use: {readableBytes(info?.bytes)}{info?.managed?" · Managed here":installed?" · Existing installation":""}</small>
        <div className="cv-actions">
          {<GlassButton disabled={disabled} className="s101-primary" onClick={()=>void install(k,installed?"update":"install")}>{err?"Retry":installed?(media&&!info?.managed?"Install managed copy":"Update / Reinstall"):media?"Download & Install":"Install LibreOffice"}</GlassButton>}
          <GlassButton disabled={disabled} onClick={()=>void local(()=>conversionApi.pick(k,false),"Location checked.")}>I Already Have It (Locate…)</GlassButton>
          {active&&<GlassButton disabled={stageStarted&&!working} onClick={()=>void install(k,"cancel")}>Cancel installation</GlassButton>}
          {info?.managed&&<GlassButton disabled={disabled} onClick={()=>setConfirm(k)}>Uninstall Engine</GlassButton>}
          {!media&&<GlassButton disabled={disabled} onClick={()=>void install(k,"official")}>Open Official Download</GlassButton>}
        </div>
        {confirm===k&&<div className="cv-confirm"><p>Remove this managed engine? Your conversions stay on disk.</p><GlassButton onClick={()=>setConfirm(null)}>Keep engine</GlassButton><GlassButton onClick={()=>void install(k,"uninstall")}>Confirm uninstall</GlassButton></div>}
        {p&&<ProgressLine p={p}/>}
        {err&&<p className="s101-error" role="alert">{err}</p>}
        <small>{media?"Gyan’s FFmpeg essentials build (GPLv3) is checked against the publisher’s SHA-256 before use. Disk use counts ffmpeg and ffprobe.":"LibreOffice uses MPL 2.0 and separate licenses for included components. If Winget is unavailable, use the official download page."} Not bundled with the app.{installed&&!info?.managed&&(media?" Installing a managed copy leaves this installation untouched.":" Updating can change the existing system installation. Remove it in Windows Settings.")}</small>
      </article>
   })}
   <div className="s101-storage"><b>Engine storage</b><p className="cv-path">{storage?.directory||s.engines_dir||"Local app data / START-UP / engines"}</p>
    <GlassButton disabled={browserPreview||!!busy||isActive(progress)} onClick={()=>{if(dir.current)return;dir.current=true;void local(()=>call("engine_pick_directory"),"Storage location checked.").finally(()=>{dir.current=false})}}>Change Engine Folder…</GlassButton><small>Choose a local folder. System-installed LibreOffice stays in its original location.</small></div>
   <GlassToggle label="Auto-popup on missing engine drop" hint="Open the matching engine card when a dropped file needs it." on={s.conversion_engine_autopopup} change={v=>change({conversion_engine_autopopup:v})}/>
   <GlassToggle label="Convert my dropped file automatically when install finishes" hint="Only the waiting drop is resumed, once." on={s.conversion_auto_resume} change={v=>change({conversion_auto_resume:v})}/>
   <SegmentedPill label="Format visibility" options={[{id:"all",label:"All supported"},{id:"ready",label:"Ready only"}]} value={s.conversion_ready_only?"ready":"all"} change={v=>change({conversion_ready_only:v==="ready"})}/>
   {notice&&<p role="status" className="cv-confirm">{notice}</p>}
 </section>
}
export function SampleFiles(){const [msg,set]=useState(""),[busy,choose]=useState(false);const sample=async(format:"png"|"pdf")=>{choose(true);try{const path=await call<string>("conversion_sample",{format});set("Ready to drag: "+path)}catch(e){set(errorText(e))}finally{choose(false)}};
 return <section className="cv-section s101-samples"><div className="cv-kicker">PLAYGROUND / LOCAL FILES</div><h3>Try a sample file</h3><p>Make a tiny image or a real two-page document. Drag it from the folder onto the bar or Dock to try your first conversion.</p><div className="cv-actions">{(["png","pdf"] as const).map(k=><GlassButton key={k} disabled={busy||browserPreview} onClick={()=>void sample(k)}>Make sample {k.toUpperCase()}</GlassButton>)}</div>{msg&&<small className="cv-path" role="status">{msg}</small>}</section>
}
