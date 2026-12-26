import {useEffect,useState} from "react";
import {invoke,isTauri} from "@tauri-apps/api/core";
import {sharePrivacy} from "../../../services/studio101";
import {listen} from "@tauri-apps/api/event";
import type {Settings,Patch} from "../types";
import {GlassToggle,GlassButton} from "./Glass";

const tools = [
  ["mic_hotkey","Mute microphone","Ctrl+Alt+M"],
  ["pin_hotkey","Pin foreground window","Ctrl+Alt+T"],
  ["plain_paste_hotkey","Paste plain text","Ctrl+Alt+Shift+V · replaces clipboard formatting"],
  ["push_selection_hotkey","Send selection to phone","Ctrl+Shift+C · falls back to current clipboard text"],
  ["caps_hud","Caps Lock HUD","Show a brief indicator on the Notch"],
  ["clean_tracking_links","Auto-clean tracking links","Remove tracking parameters from phone handoffs"]
,["media_unplug_autopause","Pause on headphone disconnect","Offer Resume for six seconds"],
  ["battery_alerts_enabled","Battery alerts","Remind me when to plug in and unplug"]
] as const;
type State={awake:number;shortcuts:string[];caps:boolean};
export function PowerToolsFeatures({s,change}:{s:Settings;change:Patch}){
  const [safe,setSafe]=useState(false);
  useEffect(()=>{
    if(!isTauri())return;
    const sub=listen<boolean>("privacy:changed",e=>setSafe(e.payload));
    void sub.then(()=>sharePrivacy()).then(setSafe).catch(()=>{});
    return ()=>{void sub.then(off=>off()).catch(()=>{})};
  },[]);
  const [live,setLive]=useState<State>();
  useEffect(()=>{
    if(!isTauri())return;
    const sub=listen<State>("power-tools:state",e=>setLive(e.payload));
    void sub.then(()=>invoke("power_action",{action:"status"})).catch(()=>setLive(undefined));
    return ()=>{void sub.then(off=>off()).catch(()=>{})};
  },[]);
  const until=live?.awake??s.awake_until;
  return <section className="cv-section" data-testid="power-tools">
    <div className="cv-intro"><h2>Power Utilities</h2></div>
    <GlassToggle label="Screen-Share Safe Mode" hint="Hide previews and pause wallpaper until switched off or you quit" on={safe}
      change={value=>{if(isTauri())void sharePrivacy(value).then(setSafe).catch(()=>{});else setSafe(value)}}/>
    {tools.map(([key,label,hint],i)=><GlassToggle key={key} label={label} on={s[key]}
      hint={[hint,i<4?live?.shortcuts[i]:i===4&&s.caps_hud&&live&&!live.caps?"Unavailable":""].filter(Boolean).join(" · ")}
      change={v=>change({[key]:v})}/>)}
    {s.battery_alerts_enabled&&(["battery_low_alert_pct","battery_high_alert_pct"] as const).map((key,i)=><label key={key}>{i?"Charged":"Low"} · {s[key]}%
      <input type="range" min={i?51:1} max={i?100:49} value={s[key]} onChange={e=>change({[key]:Number(e.target.value)})}/></label>)}
    <div className="cv-kicker"><span>Keep Awake</span><span>{until===1?"Indefinite":until*1000>Date.now()?"Until "+new Date(until*1000).toLocaleTimeString():"Off"}</span></div>
    <div role="group" aria-label="Keep Awake">
      {[0,30,60,120,1].map((m,i)=><GlassButton key={m} onClick={()=>change({awake_until:m<=1?m:Math.floor(Date.now()/1000)+m*60})}>{["Off","30m","1h","2h","Indefinite"][i]}</GlassButton>)}
    </div>
  </section>
}
