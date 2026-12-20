import {useEffect,useLayoutEffect,useRef,useState} from "react";
import type {Settings} from "../types";
import {type Sample, type Target} from "../../../services/conversion";
import {SegmentedPill} from "./Glass";

type Driver={update(args:{settings:Settings;targets:Target[];count:number}):void;track(x:number,y:number):void;destroy():void};
declare global{interface Window{StartupConversion?:{mount(el:HTMLElement,options:{kind:"bar"|"wheel";onSelect:(t:Target)=>void}):Driver}}}

export function ConversionPreview({s,sample,targets,select}:{s:Settings;sample:Sample;targets:Target[];select:(value:Sample)=>void}){
  const [form,setForm]=useState<"bar"|"wheel">("bar"),[status,setStatus]=useState("Choose an output to preview the drop.");
  const stage=useRef<HTMLDivElement>(null),driver=useRef<Driver|null>(null);
  useLayoutEffect(()=>{
    const host=stage.current;if(!host||!window.StartupConversion)return;
    const view=window.StartupConversion.mount(host,{kind:form,onSelect:t=>setStatus(t.placeholder?"Coming soon — placeholder":!t.enabled?t.hint:"Simulated drop → "+t.label+". No file written.")});
    driver.current=view;return()=>{view.destroy();driver.current=null;};
  },[form]);
  useLayoutEffect(()=>{driver.current?.update({settings:s,targets,count:1})},[form,s,targets]);
  useEffect(()=>{setStatus("Choose an output to preview the drop.")},[sample,form]);
  return <section className="cv-preview" aria-label="Conversion drop simulator">
    <div className="cv-kicker"><span>LIVE SPECIMEN</span><span>SIM / 01</span></div>
    <div className="cv-section-heading"><h3>Try a drop</h3><p>No input file, engine, or disk write is needed.</p></div>
    <SegmentedPill label="Sample file" options={([{id:"PNG",label:"PNG"},{id:"PDF",label:"PDF"},{id:"MP4",label:"MP4"}] as const)} value={sample} change={select}/>
    <SegmentedPill label="Drop surface" options={([{id:"bar",label:"Notch / Island"},{id:"wheel",label:"Dock wheel"}] as const)} value={form} change={setForm}/>
    <div className="cv-preview-stage" data-sample={sample} data-kind={form}><div ref={stage} className={"cv-render-"+form} onPointerMove={e=>driver.current?.track(e.clientX,e.clientY)}/></div>
    <p className="cv-caption" role="status">{status}</p>
  </section>
}
