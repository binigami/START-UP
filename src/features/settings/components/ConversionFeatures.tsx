import {EngineManager,SampleFiles} from "./EngineManager";
import {type Engine} from "../../../services/studio101";
import {useCallback,useEffect,useRef,useState} from "react";
import {motion} from "motion/react";
import {type Settings, type Patch} from "../types";
import {conversionApi,previewTargets,type EngineState,type HistoryEntry,type PickKind,type Sample,type Target} from "../../../services/conversion";
import {browserPreview} from "../../../services/tauri";
import {GlassButton,GlassToggle,SegmentedPill,useQuiet} from "./Glass";
import {Icon} from "./Icon";
import {Accordion} from "./Accordion";
import {ConversionPreview} from "./ConversionPreview";

const commands={ffmpeg:"winget install -e --id Gyan.FFmpeg.Essentials",soffice:"winget install -e --id TheDocumentFoundation.LibreOffice"} as const;
function bytes(n:number){if(n<1024)return n+" B";if(n<1024*1024)return (n/1024).toFixed(1)+" KB";return (n/1024/1024).toFixed(1)+" MB";}
function message(e:unknown){return e instanceof Error?e.message:String(e)}
function CopyCommand({kind}:{kind:keyof typeof commands}){
  const [copied,setCopied]=useState(false),[failure,setFailure]=useState(""),quiet=useQuiet();
  const live=useRef(true); useEffect(()=>{live.current=true;return()=>{live.current=false}},[]);
  useEffect(()=>{if(!copied)return;const t=setTimeout(()=>setCopied(false),2200);return()=>clearTimeout(t)},[copied]);
  const copy=async()=>{try{await navigator.clipboard.writeText(commands[kind]);if(live.current){setCopied(true);setFailure("")}}
    catch{if(live.current)setFailure("Clipboard unavailable. Select and copy the command below.");}};
  return <div className="cv-command"><code>{commands[kind]}</code><GlassButton className="cv-command-btn"
    aria-label={"Copy "+(kind==="ffmpeg"?"FFmpeg":"LibreOffice")+" winget command"} onClick={()=>void copy()}>
    <motion.span key={String(copied)} initial={quiet?false:{scale:.76,opacity:.3}} animate={{scale:1,opacity:1}}><Icon name={copied?"check":"copy"} size={14}/></motion.span>
    <span aria-live="polite">{copied?"Copied":"Copy winget command"}</span></GlassButton>
    {failure&&<small role="status">{failure}</small>}</div>
}
export function FeaturesIndex({open,compression,media,shelf,clipboard,focus,phone,screenTools}:{shelf:()=>void;clipboard:()=>void;media:()=>void;open:()=>void;compression:()=>void;focus:()=>void;phone:()=>void;screenTools:()=>void}){
  return <div className="cv-index"><div className="cv-kicker"><span>FEATURE LIBRARY</span><span>08 AVAILABLE</span></div>
    <div className="cv-intro"><h2>Desktop tools</h2><p>Choose a desktop feature to configure.</p></div>
    <GlassButton className="cv-feature-row active" onClick={screenTools}><Icon name="layers" size={22}/><span><b>Screen Tools</b><small>Eyedropper loupe, Pixel Ruler, Markup Snip and Recent Swatches.</small></span><i>Available</i><Icon name="chevron" size={17}/></GlassButton>
    <GlassButton className="cv-feature-row active" onClick={open}><Icon name="convert" size={22}/><span><b>Conversion</b><small>Drop a file to change its format locally.</small></span><i>Available</i><Icon name="chevron" size={17}/></GlassButton>
    <GlassButton className="cv-feature-row active" onClick={compression}><Icon name="layers" size={22}/><span><b>Compression</b><small>Make a smaller copy without removing content.</small></span><i>Available</i><Icon name="chevron" size={17}/></GlassButton>
    <GlassButton className="cv-feature-row active" onClick={media}><Icon name="layers" size={22}/><span><b>Media</b><small>Control playback and switch sound output.</small></span><i>Available</i><Icon name="chevron" size={17}/></GlassButton>
    <GlassButton className="cv-feature-row active" onClick={shelf}><Icon name="shelf" size={22}/><span><b>Shelf</b><small>Hold files, collect downloads and merge images.</small></span><Icon name="chevron" size={17}/></GlassButton>
    <GlassButton className="cv-feature-row active" onClick={clipboard}><Icon name="layers" size={22}/><span><b>Clipboard</b><small>Recall copied text, screenshots and files.</small></span><Icon name="chevron" size={17}/></GlassButton>
    <GlassButton className="cv-feature-row active" onClick={focus}><Icon name="clock" size={22}/><span><b>Focus</b><small>Living Pomodoro countdown and gentle break timer.</small></span><i>Available</i><Icon name="chevron" size={17}/></GlassButton>
    <GlassButton className="cv-feature-row active" onClick={phone}><Icon name="phone" size={22}/><span><b>Phone Bridge</b><small>Zero-cloud Android link over Wi-Fi, Bluetooth or USB.</small></span><i>Available</i><Icon name="chevron" size={17}/></GlassButton>
  </div>;
}

export function ConversionFeatures({s,applied,change,back,route}:{route:{engine:Engine|"engines";seq:number}|null;s:Settings;applied:Settings;change:Patch;back:()=>void}){
  const [eng,setEng]=useState<EngineState|null>(null),[history,setHistory]=useState<HistoryEntry[]>([]),
    [revision,recheck]=useState(0),[engineBusy,setEngineBusy]=useState(false),[busy,setBusy]=useState(false),[verified,setVerified]=useState(false),[notice,setNotice]=useState(""),
    [probing,setProbing]=useState(true),[probeError,setProbeError]=useState(""),[clearPending,setClearPending]=useState(false),
    [sample,setSample]=useState<Sample>("PNG");
  const mounted=useRef(true),gen=useRef(0),historySeq=useRef(0),checkTime=useRef<ReturnType<typeof setTimeout>|undefined>(undefined),quiet=useQuiet();
  const preview=browserPreview;
  useEffect(()=>{if(!notice)return;const timer=setTimeout(()=>setNotice(""),4000);return()=>clearTimeout(timer)},[notice]);
  const [targets,setTargets]=useState<Target[]>([]),[sampleError,setSampleError]=useState("");
  useEffect(()=>{let live=true;setSampleError("");setTargets([]);
    if(preview){setTargets(previewTargets(sample,s.conversion_show_placeholders));return}
    conversionApi.preview(sample).then(list=>{if(live)setTargets(list)}).catch(e=>{if(live)setSampleError("Drop preview unavailable: "+message(e))});
    return()=>{live=false};
  },[sample,preview,s.conversion_show_placeholders,applied.conversion_show_placeholders,applied.conversion_ffmpeg_path,applied.conversion_soffice_path,applied.conversion_ready_only,eng]);
  useEffect(()=>{mounted.current=true;return()=>{mounted.current=false;gen.current++;historySeq.current++;clearTimeout(checkTime.current)}},[]);
  const probe=useCallback(async(manual=false)=>{
    const id=++gen.current;setProbing(true);setVerified(false);setProbeError("");
    try{const result=await conversionApi.engines();if(mounted.current&&id===gen.current){setEng(result);if(manual){recheck(v=>v+1);setVerified(true);clearTimeout(checkTime.current);checkTime.current=setTimeout(()=>setVerified(false),1700)}}}
    catch(e){if(mounted.current&&id===gen.current){setEng(null);setProbeError("Could not check engines: "+message(e))}}
    finally{if(mounted.current&&id===gen.current)setProbing(false)}
  },[]);
  const refreshHistory=useCallback(async()=>{const seq=++historySeq.current;try{const items=await conversionApi.history();if(mounted.current&&seq===historySeq.current)setHistory(items)}catch(e){if(mounted.current)setNotice("Could not read history: "+message(e))}},[]);
  useEffect(()=>{void probe()},[probe,s.conversion_ffmpeg_path,s.conversion_soffice_path,s.conversion_output_dir]);
  useEffect(()=>{let disposed=false,off:(()=>void)|undefined;
    const refresh=()=>{if(!disposed)void refreshHistory()};refresh();
    conversionApi.subscribe(refresh).then(stop=>{if(disposed)stop();else{off=stop;refresh()}}).catch(()=>{if(!disposed)setNotice("History live updates unavailable. Refresh to check for new files.")});
    window.addEventListener("focus",refresh);return()=>{disposed=true;off?.();window.removeEventListener("focus",refresh)};
  },[refreshHistory]);
  const act=async(fn:()=>Promise<unknown>,done?:string)=>{if(busy)return;setBusy(true);setNotice("");try{const result=await fn();if(mounted.current&&done&&result!==null)setNotice(done)}catch(e){if(mounted.current)setNotice(message(e))}finally{if(mounted.current)setBusy(false)}};
  const pick=(kind:PickKind,reset=false)=>void act(async()=>{const result=await conversionApi.pick(kind,reset);if(result!==null){await probe();recheck(v=>v+1)}return result;},reset?"Default restored.":"Saved.");
  const visibleDir=s.conversion_output_dir||eng?.output_dir||"Documents / START-UP / Conversions";
  const engine=(kind:"ffmpeg"|"soffice",title:string)=>{const val=eng?.[kind],override=kind==="ffmpeg"?s.conversion_ffmpeg_path:s.conversion_soffice_path;
    return <div className="cv-engine"><div className="cv-engine-name"><strong>{title}</strong><span className="cv-badge" data-ready={Boolean(val)}>{probing?"Checking…":eng?(val?"Detected":"Not found"):preview?"Desktop only":"Not checked"}</span></div>
      <p className="cv-path">{(val||override)?.replace(/^\\\\\?\\/,"")||(kind==="ffmpeg"?"Local video, audio and compatible container remuxes.":"Local Office and supported PDF conversions.")}</p>
      {kind==="ffmpeg"&&eng?.ffmpeg&&<small>{eng.ffprobe?"ffprobe detected · stream-copy checks available":"ffprobe not found · compatible remux detection limited"}</small>}
      <div className="cv-actions"><GlassButton disabled={preview||busy||engineBusy||probing} onClick={()=>pick(kind)}>Choose executable…</GlassButton><GlassButton disabled={preview||busy||engineBusy||probing||!override} onClick={()=>pick(kind,true)}>Use auto-detect</GlassButton></div>
      <CopyCommand kind={kind}/></div>};
  return <div className="cv-detail">
    <nav aria-label="Feature breadcrumb"><GlassButton onClick={back}>Features</GlassButton><Icon name="chevron" size={12}/><span aria-current="page">Conversion</span></nav>
    <section className="cv-section"><div className="cv-kicker"><span>01 / ROUTING</span><span>LOCAL ONLY</span></div>
      <GlassToggle label="Drag conversion" hint="Show output formats when files enter a desktop shell." on={s.conversion_enabled} change={v=>change({conversion_enabled:v})}/>
      <div className="cv-two"><GlassToggle label="Notch / Island drops" hint="Use the bar’s format buttons." on={s.conversion_allow_on_bar} change={v=>change({conversion_allow_on_bar:v})}/>
      <GlassToggle label="Floating Dock drops" hint="Choose a wedge on the Dock wheel." on={s.conversion_allow_on_dock} change={v=>change({conversion_allow_on_dock:v})}/></div>
      <small>{s.conversion_enabled?"Only enabled, visible shells accept conversions.":"Conversion is off. Your per-shell choices are preserved."}</small>
    </section>
    <section className="cv-section"><div className="cv-kicker"><span>02 / BATCH & OUTPUT</span></div>
      <div className="cv-section-heading"><h3>Output folder</h3><p className="cv-path">{visibleDir}</p></div>
      <div className="cv-actions"><GlassButton disabled={preview||busy} onClick={()=>pick("output")}>Choose folder…</GlassButton><GlassButton disabled={preview||busy} onClick={()=>void act(conversionApi.folder)}>Open folder</GlassButton><GlassButton disabled={preview||busy||!s.conversion_output_dir} onClick={()=>pick("output",true)}>Reset to default folder</GlassButton></div>
      <GlassToggle label="Save duplicates" hint={s.conversion_save_duplicates?"Add a number, such as hi-1.docx. Existing files are never overwritten.":"Skip an existing base name + target format. Other formats remain available."} on={s.conversion_save_duplicates} change={v=>change({conversion_save_duplicates:v})}/>
      <GlassToggle label="Open folder after conversion" hint="Reveal the output location after a successful batch." on={s.conversion_open_folder_after} change={v=>change({conversion_open_folder_after:v})}/>
      <GlassToggle label="Show size difference" hint="Show input and output sizes in completion feedback." on={s.conversion_show_size_delta} change={v=>change({conversion_show_size_delta:v})}/>
      <GlassToggle label="PDF tools" hint="Merge images and PDFs on the Shelf or split a PDF into page files." on={s.conversion_show_placeholders} change={v=>change({conversion_show_placeholders:v})}/>
      <SegmentedPill label="Conversion quality" value={s.conversion_quality_preset} options={[{id:"compact",label:"Compact"},{id:"balanced",label:"Balanced"},{id:"high",label:"High"}]} change={v=>change({conversion_quality_preset:v})}/>
      <SegmentedPill label="JPG transparency matte" value={s.conversion_jpg_matte.startsWith("#")?"custom":s.conversion_jpg_matte} options={[{id:"white",label:"White"},{id:"black",label:"Black"},{id:"custom",label:"Custom"}]} change={v=>change({conversion_jpg_matte:v==="custom"?"#d6d6dc":v})}/>
      {s.conversion_jpg_matte.startsWith("#")&&<label className="cv-color">Custom matte color <input type="color" value={s.conversion_jpg_matte} onChange={e=>change({conversion_jpg_matte:e.target.value},true)}/><code>{s.conversion_jpg_matte}</code></label>}
    </section>
    <EngineManager revision={revision} onBusy={setEngineBusy} s={s} change={change} route={route} refresh={probe}/>
    <SampleFiles/>
    <section className="cv-section"><div className="cv-kicker"><span>03 / ADVANCED</span></div>
      <div className="cv-title-row"><div><h3>Engine status</h3><p>Detected local tools. Downloads only start from the Engine Manager after you choose Install.</p></div>
       <GlassButton className="cv-recheck" disabled={preview||probing||busy||engineBusy} onClick={()=>void probe(true)}>
        <motion.span animate={{rotate:probing&&!quiet?360:0}} transition={{duration:quiet?0:.48,repeat:probing&&!quiet?Infinity:0}}><Icon name={verified?"check":"reset"} size={14}/></motion.span>{verified?"Checked":"Re-check"}</GlassButton></div>
      {preview&&<small>Browser preview cannot inspect your computer. Use desktop Settings to check engines and paths.</small>}
      {probeError&&<small role="alert">{probeError}</small>}
      <div className="cv-engine"><div className="cv-engine-name"><strong>Built-in image engine</strong><span className="cv-badge" data-ready={Boolean(eng?.images?.length)}>{eng?.images?.length?"Ready":preview?"Desktop only":probing?"Checking…":"Not checked"}</span></div>
      <p>{eng?.images?.length?eng.images.join(" · "):"Format availability is reported by the desktop engine."}</p></div>
      <Accordion title="Video / audio engine · FFmpeg" detail={eng?.ffmpeg?"Detected":eng?"Not found · setup and path":"Detection and setup"}>{engine("ffmpeg","FFmpeg")}</Accordion>
      <Accordion title="Document / PDF engine · LibreOffice" detail={eng?.soffice?"Detected":eng?"Not found · setup and path":"Detection and setup"}>{engine("soffice","LibreOffice")}</Accordion>
    </section>
    <ConversionPreview s={s} sample={sample} select={setSample} targets={s.conversion_show_placeholders?targets:targets.filter(row=>!row.placeholder)}/>
    {sampleError&&<p role="alert">{sampleError}</p>}
    <section className="cv-section"><div className="cv-kicker"><span>04 / OUTPUT LOG</span></div>
     <Accordion title="Recent conversions" detail={history.length+" of 20 · newest first"}>
      <div className="cv-actions"><GlassButton onClick={()=>void refreshHistory()} disabled={preview||busy}>Refresh history</GlassButton>
      <GlassButton disabled={preview||busy||!history.length} onClick={()=>setClearPending(true)}>Clear history</GlassButton></div>
      {clearPending&&<div className="cv-confirm"><p>Clear the log? Your converted files will stay on disk.</p><GlassButton onClick={()=>setClearPending(false)}>Cancel</GlassButton><GlassButton disabled={busy} onClick={()=>void act(async()=>{await conversionApi.historyAction(0,"clear");setClearPending(false);await refreshHistory()},"History cleared.")}>Confirm clear</GlassButton></div>}
      {!history.length&&<p className="cv-empty">No conversions yet. Completed files will appear here.</p>}
      {history.map((h,i)=><Accordion key={h.created_at+":"+h.output_path} title={h.source_name} detail={(h.operation==="compress"?"Compressed · ":"")+h.format.toUpperCase()+" · "+new Date(h.created_at*1000).toLocaleString()}>
        <p className="cv-path">{h.output_path}</p><small>{s.conversion_show_size_delta?bytes(h.source_bytes)+" → ":""}{bytes(h.output_bytes)}</small>
        <div className="cv-actions"><GlassButton disabled={busy} onClick={()=>void act(()=>conversionApi.historyAction(i,"open",h.output_path))}>Open</GlassButton>
        <GlassButton disabled={busy} onClick={()=>void act(()=>conversionApi.historyAction(i,"reveal",h.output_path))}>Reveal in Explorer</GlassButton></div>
      </Accordion>)}
     </Accordion></section>
    {notice&&<div role="status" className="cv-notice"><Icon name="about" size={14}/>{notice}<GlassButton aria-label="Dismiss conversion feedback" onClick={()=>setNotice("")}><Icon name="close" size={13}/></GlassButton></div>}
  </div>
}
