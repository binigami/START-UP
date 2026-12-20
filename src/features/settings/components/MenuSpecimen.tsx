import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties } from "react";
import { motion } from "motion/react";
import {loadMedia,type View} from "../../../services/media";
import { colors, type MenuSlot, type Settings, type Patch } from "../types";
import { Icon } from "./Icon";
import { GlassButton, useQuiet } from "./Glass";
import { SkinArt } from "./SurfaceArt";
import { VideoPreviewLayer } from "./VideoPreviewLayer";

type Controller={update:(s:Settings)=>void;setOpen:(open:boolean,focus?:boolean|{x:number;y:number})=>void|Promise<unknown>;destroy:()=>void;focus?:()=>void};
type Factory={mount:(host:HTMLElement,handlers:{onMedia?:()=>void;carrier?:()=>HTMLElement|null;onSettings:()=>void;onClose:()=>void;onSelect:(slot:MenuSlot)=>void;iconUrl:string;clockElement?:HTMLElement})=>Controller;radius?:(s:Settings)=>number};
declare global{interface Window{StartupWheel?:Factory;StartupBarMenu?:Factory;}}
function mountPreview(factory:Factory,host:HTMLElement,kind:"bar"|"wheel",handlers:Parameters<Factory["mount"]>[1]):Controller{
  let settings:Settings,view:View|undefined,open=false,alive=true;
  const show=async()=>{
    const hud=await loadMedia();
    if(!alive||!open||!settings.media_enabled)return;
    const layer=kind==="bar"?host:host.querySelector<HTMLElement>(".s10-wheel-layer");
    if(layer&&!view)view=hud.mount(layer,kind==="bar"?"bar":"dock",()=>settings,"inline");
    view?.open();
  };
  const menu=factory.mount(host,{...handlers,onMedia:()=>void show(),onSelect:slot=>{
    if(slot.kind==="media")void show();else handlers.onSelect(slot);
  }});
  return {...menu,
    update(s){settings=s;menu.update(s);if(s.media_enabled)view?.render();else view?.close()},
    setOpen(value,edge){
      open=value;
      const done=menu.setOpen(value,edge);
      if(!value)void Promise.resolve(done).then(()=>{if(alive&&!open)view?.close()});
      return done;
    },
    destroy(){alive=false;view?.destroy();menu.destroy()}
  };
}
/** The compact desktop playgrounds and the dedicated editors show the same runtime DOM. */
export function InlineMenu({s,kind,close,settings,hide,focus,clock,visible=true,onClosed,edge,carrier}:{visible?:boolean;onClosed?:()=>void;edge?:{x:number;y:number};carrier?:()=>HTMLElement|null;s:Settings;kind:"bar"|"wheel";close:()=>void;settings:()=>void;hide?:()=>void;focus?:boolean;clock?:string}){
  const host=useRef<HTMLDivElement>(null),api=useRef<Controller|null>(null),clockNode=useRef<HTMLElement|null>(null);
  const live=useRef({close,settings,hide,onClosed,edge,carrier});live.current={close,settings,hide,onClosed,edge,carrier};
  useLayoutEffect(()=>{const target=host.current,factory=kind==="bar"?window.StartupBarMenu:window.StartupWheel;if(!target||!factory)return;
    const node=kind==="bar"?document.createElement("time"):undefined;clockNode.current=node??null;
    const a=mountPreview(factory,target,kind,{carrier:()=>live.current.carrier?.()??null,iconUrl:"./icons/shell-icons.svg",clockElement:node,onClose:()=>live.current.close(),onSettings:()=>live.current.settings(),
      onSelect:slot=>{if(slot.kind==="settings")live.current.settings();else if(slot.kind==="hide_dock")live.current.hide?.()}});
    api.current=a;return()=>{a.destroy();api.current=null;clockNode.current=null};},[kind]);
  useLayoutEffect(()=>{api.current?.update(s)},[s,kind]);
  useLayoutEffect(()=>{let active=true;
    const complete=api.current?.setOpen(visible,kind==="wheel"?live.current.edge:focus);
    if(visible&&focus)api.current?.focus?.();
    if(!visible)Promise.resolve(complete).then(()=>{if(active)live.current.onClosed?.()});
    return()=>{active=false};
  },[kind,focus,visible]);
  useLayoutEffect(()=>{if(clockNode.current)clockNode.current.textContent=clock??""},[clock,kind]);
  return <div className="s9-shared-menu" ref={host}/>;
}
export function MenuSpecimen({s,kind,change,onSettings}:{s:Settings;kind:"bar"|"wheel";change:Patch;onSettings:()=>void}){
  const bar=kind==="bar",quiet=useQuiet(),[open,setOpen]=useState(true),[settledClosed,setSettledClosed]=useState(false),[status,setStatus]=useState(""),[bounds,setBounds]=useState({w:0,h:0});
  const specimen=useRef<HTMLDivElement>(null), canvas=useRef<HTMLDivElement>(null),api=useRef<Controller|null>(null),focusTrigger=useRef<HTMLButtonElement>(null);
  const callbacks=useRef({change,onSettings});callbacks.current={change,onSettings};
  useLayoutEffect(()=>{const el=canvas.current;if(!el)return;const update=()=>setBounds({w:el.clientWidth,h:el.clientHeight});update();
    const observer=new ResizeObserver(update);observer.observe(el);return()=>observer.disconnect();},[]);
  useLayoutEffect(()=>{
    const host=specimen.current,factory=bar?window.StartupBarMenu:window.StartupWheel;if(!host||!factory)return;
    const close=()=>{setOpen(false);requestAnimationFrame(()=>focusTrigger.current?.focus({preventScroll:true}))};
    const renderer=mountPreview(factory,host,kind,{iconUrl:"./icons/shell-icons.svg",onClose:close,onSettings:()=>callbacks.current.onSettings(),onSelect:slot=>{
      if(slot.kind==="settings")callbacks.current.onSettings();
      else if(slot.kind==="hide_dock"){callbacks.current.change({dock_enabled:false});close();setStatus("Dock hidden.");}
    }});api.current=renderer;
    return()=>{api.current=null;renderer.destroy()};},[bar]);
  useLayoutEffect(()=>{api.current?.update(s)},[s,bar]);
  useLayoutEffect(()=>{let alive=true;
    if(open)setSettledClosed(false);
    const completed=api.current?.setOpen(open,false);
    if(!open)Promise.resolve(completed).then(()=>{if(alive)setSettledClosed(true)});
    return()=>{alive=false};
  },[open,bar]);
  useEffect(()=>{if(!status)return;const timer=setTimeout(()=>setStatus(""),1800);return()=>clearTimeout(timer)},[status]);
  const radius=window.StartupWheel?.radius?.(s)??(s.wheel_size_preset==="custom"?s.wheel_radius:{small:108,medium:136,large:166}[s.wheel_size_preset]);
  const w=bar?s.bar_expanded_width:radius*2+16,h=bar?s.bar_expanded_height:w;
  const scale=Math.min(1,Math.max(0.1,(bounds.w-20)/w),Math.max(0.1,(bounds.h-18)/h));
  const surface=bar||s.dock_match_bar_theme?s.glass_theme:s.dock_glass_theme,accent=bar||s.dock_match_bar_theme?s.accent_color:s.dock_accent_color;
  const live=s.live_video_path&&surface==="live_video", skin=s.dock_skin,active=bar?s.bar_slots:s.wheel_slots;
  return <section className="s9-specimen" data-menu-preview={kind} data-open={String(open)} aria-label={bar?"Live bar menu preview":"Live radial wheel preview"}>
    <header><span className="s9-code">LIVE SPECIMEN</span><span className="s9-code">FIG. {bar?"02":"04"}</span></header>
    <div className="s9-specimen-space" ref={canvas}>
      <span className="s9-axis x" aria-hidden="true"/><span className="s9-axis y" aria-hidden="true"/>
      <div className={"s9-specimen-bounds "+(bar?"bar":"wheel")} data-shape={s.bar_shape} data-state={open?"expanded":"collapsed"}
        style={{width:w,height:h,transform:`translate(-50%,-50%) scale(${scale})`,"--s9-radius":s.bar_corner_radius+"px","--p-accent":colors[accent],"--surface-accent":colors[accent]} as CSSProperties}>
        {bar&&open&&<div className="s9-menu-backing s8-surface" data-surface={surface} data-accent={accent} data-lv-paint={live?"":undefined}>{live&&<VideoPreviewLayer s={s} expanded/>}</div>}
        <div className="s9-shared-menu" ref={specimen} hidden={!open&&(bar||settledClosed)} data-surface={surface} data-accent={accent}/>
      </div>
      {!open&&(bar||settledClosed)&&<GlassButton className={"s9-closed-art "+(bar?"bar":"wheel")} aria-label={bar?"Expand specimen bar":"Expand specimen orb"} onClick={()=>setOpen(true)}>
        {bar?<><span className="s9-coil"/><b>{s.bar_shape==="island"?"Island":"Notch"}</b></>:<SkinArt skin={skin} petType={s.dock_pet_follows_bar?s.pet_type:s.dock_pet_type} behavior={s.pet_behavior} accent={accent} quiet={quiet}/>}
      </GlassButton>}
    </div>
    <div className="s9-spec-caption"><div><b>{bar?(s.bar_shape==="island"?"Island menu":"Notch menu"):(skin==="omnitrix"&&s.wheel_omnitrix_green_ring?"Omnitrix wheel":"Dock wheel")}</b>
      <small>{bar?w+" × "+h+" px":s.wheel_sector_count+" sectors · "+radius+" px radius"}</small></div>
      <button ref={focusTrigger} type="button" className="s9-preview-toggle" aria-expanded={open} aria-label={(open?"Close ":"Open ")+(bar?"bar menu":"radial wheel")+" preview"} onClick={()=>setOpen(v=>!v)}>
        <Icon name={open?"close":"ping"} size={13}/>{bar?(open?"Close":"Open"):(open?"Test close":"Test open")}
      </button></div>
    <div className="s9-spec-foot"><span className="s9-code"> {active.filter(v=>v.enabled).length} ENABLED</span><span role="status">{status||"Interactive preview"}</span></div>
    <motion.i key={kind} className="s9-shimmer" aria-hidden="true" initial={quiet?false:{x:"-130%",opacity:0}} animate={quiet?undefined:{x:"130%",opacity:[0,.45,0]}} transition={{duration:.65}}/>
  </section>;
}
