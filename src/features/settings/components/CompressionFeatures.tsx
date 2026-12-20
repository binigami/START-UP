import {useCallback,useEffect,useRef,useState} from "react";
import type {Settings,Patch} from "../types";
import {conversionApi,type HistoryEntry} from "../../../services/conversion";
import {browserPreview} from "../../../services/tauri";
import {GlassButton,GlassToggle,SegmentedPill} from "./Glass";
import {Icon} from "./Icon";

const bytes=(n:number)=>n<1000?n+" B":n<1e6?(n/1000).toFixed(2)+" KB":(n/1e6).toFixed(2)+" MB";
const explain=(e:unknown)=>e instanceof Error?e.message:String(e);
function CustomSize({value,change}:{value:number;change:(v:number)=>void}){
  const [draft,setDraft]=useState(String(value/1e6));useEffect(()=>setDraft(String(value/1e6)),[value]);
  const n=Math.round(Number(draft)*1e6),valid=draft.trim()!==""&&Number.isSafeInteger(n)&&n>=1&&n<=1_000_000_000_000;
  return <div className="cv-section-heading"><label className="sc-custom">Custom target (MB) <input type="number" min=".000001" step="any" value={draft}
    onChange={e=>setDraft(e.target.value)} onBlur={()=>{if(valid&&value!==n)change(n)}} onKeyDown={e=>{if(e.key==="Enter")e.currentTarget.blur()}}/></label>
    <small>{valid?"Applies to the next drop; 1 MB = 1,000,000 bytes.":"Enter a positive size of up to 1 TB."}</small></div>
}
export function CompressionFeatures({s,change,back}:{s:Settings;change:Patch;back:()=>void}){
  const [busy,setBusy]=useState(false),[notice,setNotice]=useState(""),[all,setAll]=useState<HistoryEntry[]>([]);
  const live=useRef(true),seq=useRef(0);
  const refresh=useCallback(async()=>{const id=++seq.current;
    try{const list=await conversionApi.history();if(live.current&&seq.current===id)setAll(list);}
    catch(e){if(live.current&&seq.current===id)setNotice("Could not load history: "+explain(e));}
  },[]);
  useEffect(()=>{live.current=true;let active=true,stop:(()=>void)|undefined;
    const update=()=>{if(active)void refresh()};update();conversionApi.subscribe(update).then(f=>{if(active){stop=f;update()}else f()}).catch(()=>{if(active)setNotice("Live history unavailable. Use Refresh.")});
    window.addEventListener("focus",update);return()=>{active=false;live.current=false;seq.current++;stop?.();window.removeEventListener("focus",update)}
  },[refresh]);
  async function act(fn:()=>Promise<unknown>,msg:string){if(busy)return;setBusy(true);setNotice("");try{const v=await fn();if(live.current&&v!==null)setNotice(msg)}catch(e){if(live.current)setNotice(explain(e))}finally{if(live.current)setBusy(false)}}
  const list=all.map((entry,index)=>({entry,index})).filter(x=>x.entry.operation==="compress");
  return <div className="cv-detail sc-settings">
    <nav aria-label="Feature breadcrumb"><GlassButton onClick={back}>Features</GlassButton><Icon name="chevron" size={12}/><span aria-current="page">Compression</span></nav>
    <section className="cv-section" aria-label="Safe-window defaults"><div className="cv-kicker"><span>01 / SAFE WINDOW</span><span>NON-DESTRUCTIVE</span></div>
      <div className="cv-section-heading"><h3>Make a smaller copy</h3><p>Drop a single file on Compress. Choose a target on the bar or Dock before anything is saved. Your original stays where it is.</p></div>
      <SegmentedPill label="Default compression mode" value={s.compression_mode} options={[{id:"safe_recommended",label:"Safe recommended"},{id:"lossless_first",label:"Lossless first"},{id:"custom_target",label:"Custom target"}]} change={v=>change({compression_mode:v})}/>
      {s.compression_mode==="custom_target"&&<CustomSize value={s.compression_custom_target_bytes} change={n=>change({compression_custom_target_bytes:n})}/>}
      <GlassToggle label="Allow aggressive targets" hint="Let me request less than the estimated safe floor. A safe copy can be larger than the requested size." on={s.compression_allow_aggressive} change={v=>change({compression_allow_aggressive:v})}/>
    </section>
    <section className="cv-section" aria-label="Compression output"><div className="cv-kicker">02 / OUTPUT & SAFETY</div><h3>Output folder</h3>
      <p className="cv-path">{s.compression_output_dir||s.conversion_output_dir||"Same as Conversion · Documents / START-UP / Conversions"}</p>
      <div className="cv-actions"><GlassButton disabled={browserPreview||busy} onClick={()=>void act(()=>conversionApi.pick("compression_output",false),"Compression folder saved.")}>Choose compression folder…</GlassButton>
        <GlassButton disabled={browserPreview||busy||!s.compression_output_dir} onClick={()=>void act(()=>conversionApi.pick("compression_output",true),"Using the conversion folder.")}>Use conversion folder</GlassButton></div>
      <GlassToggle label="Save duplicate compressed copies" hint="Add a number if a compressed copy already exists. No file is overwritten." on={s.compression_save_duplicates} change={v=>change({compression_save_duplicates:v})}/>
      <GlassToggle label="Notify when already optimized" hint="An equal-size or larger copy is never saved. This setting controls the extra notice, not the safety rule." on={s.compression_notify_optimized} change={v=>change({compression_notify_optimized:v})}/>
    </section>
    <section className="cv-section" aria-label="Recent compression history"><div className="cv-kicker">03 / OUTPUT LOG</div><div className="cv-title-row"><h3>Recent compression history</h3>
      <GlassButton disabled={browserPreview||busy} onClick={()=>void refresh()}>Refresh</GlassButton></div>
      {!list.length&&<p className="cv-empty">No smaller copies saved yet. Your next saved result will appear here.</p>}
      {list.map(({entry:h,index})=><div key={h.created_at+":"+h.output_path} className="cv-engine"><strong>{h.source_name}</strong>
        <p>{bytes(h.source_bytes)} → {bytes(h.output_bytes)} ({h.source_bytes?Math.round((1-h.output_bytes/h.source_bytes)*100):0}% smaller)</p><p className="cv-path">{h.output_path}</p>
        <GlassButton disabled={busy||browserPreview} onClick={()=>void act(()=>conversionApi.historyAction(index,"reveal",h.output_path),"Opened the containing folder.")}>Open folder</GlassButton></div>)}
    </section>{notice&&<div className="cv-notice" role="status">{notice}</div>}
  </div>
}
