import {useEffect,useRef,useState} from "react";
import type {Settings,Patch} from "../types";
import {loadMedia,type MediaSettings,type Status} from "../../../services/media";
import {GlassButton,GlassToggle} from "./Glass";
import {browserPreview} from "../../../services/tauri";
import "./media.css";

type Flag = {[K in keyof MediaSettings]:MediaSettings[K] extends boolean?K:never}[keyof MediaSettings];
const styles=["wave","solid","segmented","glow","bars"] as const;
export function MediaFeatures({s,change,back}:{s:Settings;change:Patch;back:()=>void}){
 const bar=useRef<HTMLDivElement>(null),dock=useRef<HTMLDivElement>(null),latest=useRef(s);
 const refresh=useRef(()=>{});
 const [data,set]=useState<Status>({tracks:[],devices:[],error:""});
 const [tag,edit]=useState(""),[target,choose]=useState(""),[key,shortcut]=useState(s.media_hotkey);
 useEffect(()=>{shortcut(s.media_hotkey)},[s.media_hotkey]);
 useEffect(()=>{latest.current=s;refresh.current()},[s]);
 useEffect(()=>{
  let alive=true,dispose=()=>{};
  loadMedia().then(api=>{
   if(!alive||!bar.current||!dock.current)return;
   const finish=(e:Event)=>change({media_surface_finish:(e as CustomEvent).detail});
   const surface=bar.current;
   surface.addEventListener("media-finish",finish);
   const views=[api.mount(bar.current,"bar",()=>latest.current,true),api.mount(dock.current,"dock",()=>latest.current,true)];
   const unsubscribe=api.subscribe(set);
   refresh.current=()=>views.forEach(v=>v.render());
   dispose=()=>{surface.removeEventListener("media-finish",finish);unsubscribe();views.forEach(v=>v.destroy())};
   if(latest.current.media_enabled)api.command("refresh");
  }).catch(()=>set(d=>({...d,error:"Preview unavailable"})));
  return()=>{alive=false;dispose()};
 },[]);
 const toggle=(k:Flag,label:string,hint="")=><GlassToggle label={label} hint={hint} on={s[k]} change={v=>change({[k]:v})}/>;
 const range=(k:"media_volume_step"|"media_dock_ring_thickness",label:string,max:number)=><label>{label} · {s[k]}<input type="range" min="2" max={max} value={s[k]} onChange={e=>change({[k]:Number(e.target.value)})}/></label>;
 const action=(k:string,v?:string)=>void loadMedia().then(api=>api.command(k,v));
 const disabled=browserPreview||!s.media_enabled;
 const tags=s.media_excluded_apps;
 const valid=/^(?:(?:Alt|Ctrl|Shift|Win)\+)+[A-Z0-9]$/i.test(key);
 return <div className="cv-index mf">
 <div className="cv-actions"><GlassButton onClick={back}>‹ Features</GlassButton></div>
 {toggle("media_enabled","Media controls","Listen for playback and audio device changes.")}
 <section className="mf-stage" aria-label="Media previews"><div ref={bar}/><div ref={dock}/></section>
 <small>{data.tracks.length?"Live controls affect your player.":"Sample track · Midnight Drive"}</small>
 <details className="cv-section" open><summary>Progress and timing</summary>
 <label>Surface finish<select value={s.media_surface_finish} onChange={e=>change({media_surface_finish:e.target.value as Settings["media_surface_finish"]})}>{["adaptive","liquid","frosted"].map(k=><option key={k} value={k}>{k[0]?.toUpperCase()}{k.slice(1)}</option>)}</select></label>
 <div className="mf-styles">{styles.map(v=><button type="button" key={v} aria-pressed={s.media_progress_style===v} onClick={()=>change({media_progress_style:v})}>
 <svg viewBox="0 0 80 20"><path d={v==="wave"?"M2 10q5-10 10 0t10 0t10 0t10 0t10 0t10 0t10 0":v==="bars"?"M5 6v8m6-12v16m6-14v12m6-8v4m6-11v18m6-12v6m6-9v12m6-11v10m6-14v18m6-14v10m6-13v16m6-12v8":"M2 10H78"} fill="none" stroke="currentColor" strokeWidth="3" strokeDasharray={v==="segmented"?"5 3":undefined}/></svg>{v}</button>)}</div>
 {toggle("media_progress_wave_animate","Animate wave","Pauses with reduced motion or Battery Saver.")}
 {toggle("media_progress_seekable","Click or drag to seek")}
 {toggle("media_progress_show_thumb","Show position dot")}
 {range("media_dock_ring_thickness","Ring thickness",10)}
 <label>Dock center<select value={s.media_dock_center_mode} onChange={e=>change({media_dock_center_mode:e.target.value as Settings["media_dock_center_mode"]})}><option value="art_and_time">Art and time</option><option value="art_only">Art only</option><option value="time_and_title">Time and title</option></select></label>
 <label>Timestamp<select value={s.media_timestamp_format} onChange={e=>change({media_timestamp_format:e.target.value as Settings["media_timestamp_format"]})}><option value="elapsed_total">Elapsed / total</option><option value="elapsed_remaining">Elapsed / remaining</option></select></label>
 </details>
 <details className="cv-section"><summary>Artwork and sessions</summary>
 {toggle("media_show_album_art","Show album art")}
 {toggle("media_show_app_badge","Show source app")}
 {toggle("media_notch_mini_indicator","Show playback dot on the resting bar")}
 {toggle("media_auto_switch_session","Follow the playing session")}
 <form onSubmit={e=>{e.preventDefault();const name=tag.trim();if(name&&tags.length<32&&!tags.includes(name)){change({media_excluded_apps:[...tags,name]});edit("")}}}>
 <label>Excluded apps<input placeholder="Name or app ID" maxLength={64} value={tag} onChange={e=>edit(e.target.value)}/><button type="submit">Add</button></label>
 <div className="cv-actions">{tags.map((name,i)=><GlassButton key={i} onClick={()=>change({media_excluded_apps:tags.filter((_,j)=>i!==j)})}>{name} ×</GlassButton>)}</div></form>
 </details>
 <details className="cv-section"><summary>Volume, outputs and shortcuts</summary>
 {range("media_volume_step","Volume step (%)",15)}
 {toggle("media_output_switcher_enabled","Output switcher")}
 {toggle("media_switch_all_roles","Switch all Windows audio roles","Includes console and communications. Turn off for multimedia only.")}
 {toggle("media_key_fallback","Use media keys if the player declines")}
 {toggle("media_smart_loop_fallback","Restart the track if repeat is unavailable")}
 {toggle("media_hotkey_enabled","Global shortcut")}
 <label>Shortcut<input value={key} aria-invalid={!valid} maxLength={40} onChange={e=>shortcut(e.target.value)} onBlur={()=>valid?change({media_hotkey:key}):shortcut(s.media_hotkey)}/></label>
 <small>Use Alt, Ctrl, Shift or Win plus a letter or digit.</small>
 </details>
 <section className="cv-section"><h3>Detected Sessions / Output Devices</h3>
 {data.tracks.map(t=><p key={t.id} dir="auto">{t.source} · {t.title}</p>)}
 {!data.tracks.length&&<p>No sessions detected</p>}
 <label>Output<select value={target} onChange={e=>choose(e.target.value)}><option value="">Select device</option>{data.devices.map(d=><option key={d.id} value={d.id}>{d.active?"✓ ":""}{d.name}</option>)}</select></label>
 <div className="cv-actions"><GlassButton disabled={disabled} onClick={()=>action("refresh")}>Refresh</GlassButton><GlassButton disabled={disabled||!s.media_output_switcher_enabled||!target} onClick={()=>action("switch",target)}>Test Switch</GlassButton><GlassButton disabled={disabled} onClick={()=>action("sound")}>Open Windows Sound Settings</GlassButton></div>
 <p role="status">{data.error}</p></section>
 </div>
}
