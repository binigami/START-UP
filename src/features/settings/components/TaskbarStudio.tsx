import { useEffect, useState, type CSSProperties } from "react";
import { BUILTIN_SKINS, skinsApi, type SkinSummary } from "../../../services/skins";
import { browserPreview } from "../../../services/tauri";
import { taskbarApi, taskbarDefaults, type Living, type NativePreference } from "../../../services/taskbar";
import type { Patch, Settings } from "../types";
import { GlassButton, GlassToggle, SegmentedPill } from "./Glass";

const layouts = {split_widgets:"Split into Widgets", island:"Combine into Island", docked:"Docked Taskbar"};
const finishes = ["clear","translucent","blur","acrylic","opaque"] as const;
const density = ["compact","standard","comfortable"] as const;
const choices = <T extends string,>(values:readonly T[]) => values.map(id=>({id,label:id[0].toUpperCase()+id.slice(1)}));
type Flag = Exclude<keyof Living,"density"|"layout"|"margin">;

export function TaskbarStudio({s,change,sync,flush}:{
  s:Settings;change:Patch;sync:(snapshot:Partial<Settings>)=>void;flush:()=>Promise<boolean>;
}){
  const l={...taskbarDefaults.living,...s.living};
  const [packs,setPacks]=useState<SkinSummary[]>([...BUILTIN_SKINS]);
  const [wall,setWall]=useState("#7789cf");
  const [native,setNative]=useState<Record<NativePreference,number|null>>({alignment:null,auto_hide:null});
  const [status,setStatus]=useState("");
  const [error,setError]=useState("");
  const [busy,setBusy]=useState(false);
  const [runtime,setRuntime]=useState("");
  const source=!l.manual?"wall":s.taskbar_use_skin_tint?"skin":"tint";
  const skin=s.skin_slots?.taskbar || "default";
  const color=source==="wall"?wall:source==="skin"?packs.find(p=>p.id===skin)?.tokens.accent || wall:s.taskbar_tint_hex;
  const finish=s.taskbar_style==="normal"?"acrylic":s.taskbar_style;
  const opacity=Math.max(.15,s.taskbar_opacity);
  const alpha=finish==="opaque"?1:opacity*({clear:.34,translucent:.68,blur:.84,acrylic:1}[finish]);
  const style={"--tb-color":color,"--tb-alpha":alpha} as CSSProperties;
  function update(patch:Partial<Living>){change({living:{...l,...patch}})}
  async function run(action:()=>Promise<void>){
    setError("");setStatus("");
    try{await action()}catch(e){setError(String(e))}
  }
  async function refresh(){
    const result=await taskbarApi.state();
    if(result){setNative(result.native);setRuntime(result.error || result.native.warnings.join(" "))}
  }
  async function sample(force=false){
    if(browserPreview)return;
    const result=await taskbarApi.living("palette",force);
    if(typeof result==="string")setWall(result);
  }
  useEffect(()=>{
    const refreshPacks=()=>void run(async()=>setPacks(await skinsApi.list()));
    refreshPacks();
    const subscription=skinsApi.subscribe(refreshPacks);
    return ()=>{void subscription.then(dispose=>dispose())};
  },[]);
  useEffect(()=>{
    const poll=()=>void runRead();
    async function runRead(){try{await refresh();if(source==="wall")await sample()}catch(e){setRuntime(String(e))}}
    poll();const timer=setInterval(poll,5000);return ()=>clearInterval(timer);
  },[source,l.replace,l.enabled]);
  async function recover(reset:boolean){
    setBusy(true);
    try{
      const ok=await flush();
      if(!ok && reset)throw Error("Save pending changes before resetting.");
      if(browserPreview)throw Error("Windows recovery requires the desktop app.");
      const next=reset?await taskbarApi.reset<Settings>():await taskbarApi.revertNow<Settings>();
      if(!next)throw Error("No recovery result");
      const {living,taskbar_enabled,taskbar_style,taskbar_opacity,taskbar_tint_hex,taskbar_use_skin_tint,taskbar_dynamic_maximized,taskbar_maximized_style,taskbar_icon_style,skin_slots}=next;
      sync(reset?{living,taskbar_enabled,taskbar_style,taskbar_opacity,taskbar_tint_hex,taskbar_use_skin_tint,taskbar_dynamic_maximized,taskbar_maximized_style,taskbar_icon_style,skin_slots}:{living,taskbar_enabled,taskbar_style});
      await refresh();
      setStatus(reset?"Adaptive defaults restored.":"Windows taskbar visibility verified.");
    }finally{setBusy(false)}
  }
  function flag(key:Flag,label:string,hint="",disabled=false){
    return <GlassToggle key={key} label={label} hint={hint} on={l[key]} disabled={disabled} change={v=>update({[key]:v})}/>;
  }
  function slider(label:string,min:number,max:number,value:number,unit:string,apply:(n:number)=>void){
    return <label className="tb-range">{label}<input aria-label={label} type="range" min={min} max={max} value={value} onChange={e=>apply(+e.target.value)}/><output>{value}{unit}</output></label>
  }
  function test(key:string,name:string){
    return <GlassButton onClick={()=>void run(async()=>{
      if(!await flush())throw Error("Could not save menu settings.");
      await taskbarApi.living("open",key);
    })}>Test Open {name}</GlassButton>
  }
  function preference(key:NativePreference,label:string,values:string[]){
    return <label className="skins-slot-select">{label}
      <select aria-label={label} data-testid={"native-"+key} value={native[key]??""} disabled={browserPreview || (key==="auto_hide" && l.replace)}
        onChange={e=>{const n=+e.target.value;void run(async()=>{await taskbarApi.setNative(key,n);await refresh()})}}>
        <option value="" disabled>Windows default</option>
        {values.map((v,i)=><option key={v} value={i}>{v}</option>)}
      </select>
    </label>
  }
  return <div className="taskbar-studio" data-testid="living-studio" style={style}>
    <section className="cv-section"><h3>Adaptive Taskbar &amp; Layout</h3>
      <GlassToggle label="Adaptive taskbar" hint="Enabling starts in Safe Preview with Explorer visible." on={l.enabled} change={enabled=>update({enabled,replace:false})}/>
      <fieldset disabled={!l.enabled}>
        <strong>Layout style</strong>
        <div className="tb-layouts">{(Object.keys(layouts) as Living["layout"][]).map(layout=>
          <button key={layout} data-testid={layout} aria-pressed={l.layout===layout} onClick={()=>update({layout})}>
            <span className={"tb-model "+layout}><i/><i/><i/></span>{layouts[layout]}
          </button>)}</div>
        {l.enabled && <SegmentedPill label="Taskbar visibility mode" options={[{id:"preview",label:"Safe Preview"},{id:"replace",label:"Replace Native Taskbar"}]} value={l.replace?"replace":"preview"} change={v=>update({replace:v==="replace"})}/>}
        <SegmentedPill label="Bar size / density" options={choices(density)} value={l.density} change={v=>update({density:v})}/>
        {l.layout!=="docked" && slider("Floating margin",4,20,l.margin,"px",margin=>update({margin}))}
        <GlassToggle label="Maximized window behavior" hint="Applies while the foreground window is maximized." on={s.taskbar_dynamic_maximized} change={v=>change({taskbar_dynamic_maximized:v})}/>
        {s.taskbar_dynamic_maximized && <SegmentedPill label="Maximized finish" options={[{id:"opaque",label:"Opaque"},{id:"acrylic",label:"Acrylic"},{id:"auto_hide",label:"Auto-hide bar"}] as const} value={s.taskbar_maximized_style==="blur"?"opaque":s.taskbar_maximized_style} change={v=>change({taskbar_maximized_style:v})}/>}
      </fieldset>
    </section>
    <section className="cv-section"><h3>Appearance &amp; Living Glass</h3>
      <fieldset disabled={!l.enabled}>
        <div className="tb-scene"><span className={"tb-model "+l.layout} data-finish={finish}><i/><i/><i/></span></div>
        <SegmentedPill label="Color source" options={[{id:"wall",label:"Match Wallpaper"},{id:"skin",label:"Skin Pack"},{id:"tint",label:"Custom Tint"}]} value={source} change={id=>change({living:{...l,manual:id!=="wall"},taskbar_use_skin_tint:id==="skin"})}/>
        {source==="wall"?<div className="tb-row"><span className="tb-palette"/>{wall}<GlassButton onClick={()=>void run(()=>sample(true))}>Resample Wallpaper</GlassButton></div>:
         source==="skin"?<label className="skins-slot-select">Skin Pack<select aria-label="Skin Pack" value={skin} onChange={e=>{const id=e.target.value;void run(async()=>{const slots=await skinsApi.applySlot("taskbar",id);sync({skin_slots:slots})})}}>
          {packs.map(p=><option key={p.id} value={p.id}>{p.name}</option>)}</select></label>:
         <div className="tb-row"><input aria-label="Custom Tint" type="color" value={color} onChange={e=>change({taskbar_tint_hex:e.target.value})}/>{color}
           {["#8b80f9","#437dec","#189e95","#e88567","#d16594"].map(v=><button key={v} aria-label={v} style={{background:v}} className="tb-swatch" onClick={()=>change({taskbar_tint_hex:v})}/>)}
         </div>}
        <SegmentedPill label="Glass finish" options={choices(finishes)} value={finish} change={v=>change({taskbar_style:v})}/>
        {slider("Glass opacity",15,100,Math.round(opacity*100),"%",v=>change({taskbar_opacity:v/100}))}
        {flag("rim","Specular rim & glow")}
        <SegmentedPill label="App icon style" options={choices(["original","monochrome"] as const)} value={s.taskbar_icon_style} change={v=>change({taskbar_icon_style:v})}/>
      </fieldset>
    </section>
    <section className="cv-section"><h3>Bar Modules &amp; Widgets</h3>
      <fieldset disabled={!l.enabled}>
        {flag("telemetry","System Telemetry pill")}
        {flag("cpu","CPU % + Sparkline","",!l.telemetry)}
        {flag("ram","RAM % Ring + GB","",!l.telemetry)}
        {flag("media","Now Playing media pill")}
        <strong>Clock &amp; Date</strong>
        {flag("hour24","24-hour clock")}{flag("seconds","Show clock seconds")}{flag("date","Show date")}
        {flag("bounce","Icon hover & launch bounce")}{flag("tray","System tray chevron & notification badge")}
      </fieldset>
    </section>
    <section className="cv-section"><h3>Menus, Switcher &amp; Shortcuts</h3>
      <fieldset disabled={!l.enabled}>
        {flag("start","Glass Start Menu","Ctrl+Alt+Space")}{flag("solo","Also open with solo Win","Windows key combinations pass through.",!l.start)}
        {test("start","Start")}
        <strong>Calendar &amp; Media Hub</strong>{flag("timer","Focus 25 timer strip")}
        <div className="tb-row">{test("hub","Hub")}{test("quick","Quick Settings")}</div>
        {flag("clipboard","Frosted Clipboard Overlay",s.clipboard_enabled?"Ctrl+Alt+V":"Ctrl+Alt+V opens the overlay. Enable capture in Features > Clipboard Vault.")}{test("clipboard","Clipboard")}
        {flag("switcher","Glass Alt+Tab Switcher")}{flag("thumbnails","Live DWM thumbnails","Turn off for lightweight icon cards.")}{test("switch","Switcher")}
      </fieldset>
    </section>
    <section className="cv-section"><h3>Safety, Native Windows &amp; Recovery</h3>
      <div className="tb-row"><GlassButton onClick={()=>void run(()=>recover(false))}>Restore Native Windows Taskbar Now</GlassButton>
      <GlassButton disabled={busy} onClick={()=>void run(()=>recover(true))}>Reset Adaptive Taskbar Defaults</GlassButton></div>
      <strong>Verified Windows Native Controls</strong>
      {preference("alignment","Native Taskbar Alignment",["Left","Center"])}
      {preference("auto_hide","Native Auto-Hide",["Off","On"])}
      {l.replace && <small>Switch to Safe Preview to change native auto-hide.</small>}
      <div className="tb-row">{["taskbar","personalization-start"].map((v,i)=><GlassButton key={v} onClick={()=>void run(async()=>{await taskbarApi.living("system",v)})}>Open Windows {i?"Start":"Taskbar"} Settings</GlassButton>)}</div>
    </section>
    {(error||runtime)&&<div className="skins-banner error" role="alert">{error||runtime}</div>}
    {status&&<div className="skins-banner ok" role="status">{status}</div>}
  </div>
}
