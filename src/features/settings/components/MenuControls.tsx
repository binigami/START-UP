import { useEffect, useRef, useState, type ReactNode } from "react";
import { AnimatePresence, motion } from "motion/react";
import { type Settings, type Patch, type MenuSlot, ICON_IDS, sanitizeSlotLabel, defaultBarSlots, defaultWheelSlots, legacyWheelSlots, launcherActions } from "../types";
import { GlassButton, GlassToggle, PrecisionSlider, SegmentedPill, useQuiet } from "./Glass";
import { Accordion } from "./Accordion";
import { Icon } from "./Icon";
import {call,errorText} from "../../../services/studio101";
import {browserPreview,supportsLauncherSlots} from "../../../services/tauri";

type Props={s:Settings;change:Patch};
type SectionKind="bar"|"wheel";
const option=<T extends string>(pairs:readonly (readonly [T,string])[])=>pairs.map(([id,label])=>({id,label}));
function Header({index,title,description}:{index:string;title:string;description:string}){
  return <header className="s9-block-head"><span className="s9-code">{index}</span><h2>{title}</h2><p>{description}</p></header>;
}
function Row({label,children}:{label:string;children:ReactNode}){
  return <div className="s9-form-row"><b>{label}</b>{children}</div>;
}
export function Glyph({id}:{id:string}){
  return <svg className="s9-glyph" viewBox="0 0 24 24" aria-hidden="true"><use href={"./icons/shell-icons.svg#"+id}/></svg>;
}
function LabelField({slot,save}:{slot:MenuSlot;save:(v:string)=>void}){
  const [draft, setDraft]=useState(slot.label);
  useEffect(()=>{setDraft(slot.label)},[slot.id,slot.label]);
  const commit=()=>{const next=sanitizeSlotLabel(draft)||slot.label;setDraft(next);if(next!==slot.label)save(next)};
  return <label className="s9-input-label">Slot label<input aria-label={"Rename "+slot.label} value={draft} maxLength={64}
    onChange={e=>setDraft(e.currentTarget.value)} onBlur={commit}
    onKeyDown={e=>{if(e.key==="Enter"){e.preventDefault();e.currentTarget.blur()}else if(e.key==="Escape"){e.preventDefault();setDraft(slot.label);e.stopPropagation()}}}/></label>;
}
function SlotEditor({kind,s,change}:Props&{kind:SectionKind}){
  const bar=kind==="bar",slots=bar?s.bar_slots:s.wheel_slots,quiet=useQuiet();
  const [editing,setEditing]=useState<string|null>(null),[inputStatus,status]=useState("");
  const editor=useRef<HTMLElement>(null),handles=useRef(new Map<string,HTMLButtonElement>());
  function patch(values:MenuSlot[], message:string){
    const next:Partial<Settings>=bar?{bar_slots:values}:{wheel_slots:values};
    if(bar && s.bar_default_slot!=="last_used" && !values.some(v=>v.id===s.bar_default_slot&&v.enabled))next.bar_default_slot="last_used";
    change(next);status(message);
  }
  const modify=(slot:MenuSlot,part:Partial<MenuSlot>,msg:string)=>patch(slots.map(v=>v.id===slot.id?{...v,...part}:v),msg);
  function move(at:number,by:number){const list=[...slots],to=at+by;if(to<0||to>=list.length)return;[list[at],list[to]]=[list[to],list[at]];patch(list,`Moved to position ${to+1}.`);}
  function add(){if(slots.length>=8)return;let n=1;while(slots.some(slot=>slot.id==="placeholder_"+n))n++;
    const id="placeholder_"+n;patch([...slots,{id,label:"Placeholder "+n,icon:"square",kind:"placeholder",enabled:true}],"Placeholder added.");setEditing(id);
    requestAnimationFrame(()=>handles.current.get(id)?.focus());}
  function remove(id:string){const at=slots.findIndex(v=>v.id===id);const next=slots.filter(v=>v.id!==id);patch(next,"Placeholder deleted.");setEditing(null);
    requestAnimationFrame(()=>{const target=next[Math.min(at,next.length-1)];(target?handles.current.get(target.id):editor.current?.querySelector<HTMLButtonElement>('[data-add]'))?.focus()});}
  return <section className="s9-editor" aria-label={bar?"Bar slot editor":"Wheel slot editor"} ref={editor}>
    <div className="s9-editor-heading"><span className="s9-code">SEQUENCE / {String(slots.length).padStart(2,"0")}</span>
      <GlassButton className="s9-text-action" aria-label={bar?"Reset bar slots to defaults":"Reset wheel slots to defaults"} onClick={()=>{patch(bar?defaultBarSlots():(supportsLauncherSlots?defaultWheelSlots:legacyWheelSlots)(s.wheel_sector_count),"Default slots restored.");setEditing(null);}}><Icon name="reset" size={13}/>Reset slots</GlassButton></div>
    <ol className="s9-slot-list">{slots.map((slot,index)=><motion.li key={slot.id} layout={quiet?false:"position"} transition={{type:"spring",stiffness:440,damping:34}} data-enabled={slot.enabled}>
      <button type="button" ref={n=>{if(n)handles.current.set(slot.id,n);else handles.current.delete(slot.id)}} className="s9-slot-summary"
        aria-label={"Edit "+slot.label} aria-expanded={editing===slot.id} onClick={()=>setEditing(v=>v===slot.id?null:slot.id)}>
        <span className="s9-order">{String(index+1).padStart(2,"0")}</span><Glyph id={slot.icon}/><span>{slot.label}<small>{slot.kind==="placeholder"?"Placeholder":slot.kind==="more"?"Secondary view":"System action"}{!slot.enabled?" · Hidden":""}</small></span><Icon name="chevron" size={13}/>
      </button>
      <AnimatePresence initial={false}>{editing===slot.id&&<motion.div className="s9-slot-details" key="details" initial={{opacity:0,height:0}} animate={{opacity:1,height:"auto"}} exit={{opacity:0,height:0}} transition={quiet?{duration:0}:{type:"spring",stiffness:330,damping:34}}>
        <div className="s9-slot-inner">
          <LabelField slot={slot} save={label=>modify(slot,{label},"Label updated.")}/>
          <label className="s9-input-label">Icon<select aria-label={"Icon for "+slot.label} value={slot.icon} onChange={e=>modify(slot,{icon:e.currentTarget.value as MenuSlot["icon"]},"Icon updated.")}>{ICON_IDS.map(id=><option value={id} key={id}>{id}</option>)}</select></label>
          <div className="s9-icon-palette" role="group" aria-label={"Icon palette for "+slot.label}>{ICON_IDS.map(id=><GlassButton key={id} title={id} aria-label={"Use "+id+" icon"} aria-pressed={id===slot.icon} onClick={()=>modify(slot,{icon:id},"Icon updated.")}><Glyph id={id}/></GlassButton>)}</div>
          <GlassToggle label="Show slot" hint="Hidden slots keep their order." on={slot.enabled} change={enabled=>modify(slot,{enabled},"Visibility updated.")}/>
          <div className="s9-row-tools"><GlassButton disabled={index===0} aria-label={"Move "+slot.label+" up"} onClick={()=>move(index,-1)}>↑ Up</GlassButton><GlassButton disabled={index===slots.length-1} aria-label={"Move "+slot.label+" down"} onClick={()=>move(index,1)}>↓ Down</GlassButton>
          {bar&&slot.kind==="placeholder"&&<GlassButton className="s9-delete" aria-label={"Delete "+slot.label} onClick={()=>remove(slot.id)}>Delete</GlassButton>}</div>
          {(!bar||slot.kind==="placeholder"||slot.kind==="media"||slot.kind==="shelf"||slot.kind==="clipboard"||slot.kind==="focus"||slot.kind==="phone")&&<label className="s9-input-label">Action<select aria-label={"Action for "+slot.label} value={slot.kind} onChange={e=>{const kind=e.currentTarget.value as MenuSlot["kind"];const names:Record<MenuSlot["kind"],string>={...launcherActions,shelf:"Shelf",clipboard:"Clipboard",media:"Media",focus:"Focus",phone:"Phone",hide_dock:"Hide Dock",more:"More",settings:"Settings",placeholder:"Placeholder "+(index+1)};
            modify(slot,{kind,label:names[kind],icon:kind==="hide_dock"?"hide":kind==="more"?"more":kind==="settings"?"settings":kind==="focus"||kind==="phone"?"circle":"square"},"Action updated.");}}>{Object.entries(bar?{shelf:"Shelf",clipboard:"Clipboard",media:"Media",focus:"Focus",phone:"Phone",placeholder:"Placeholder"}:{shelf:"Shelf",clipboard:"Clipboard",media:"Media",focus:"Focus",phone:"Phone",placeholder:"Placeholder",more:"More",settings:"Settings",hide_dock:"Hide Dock",...(supportsLauncherSlots?launcherActions:{})}).map(([v,label])=><option value={v} key={v} disabled={v!=="placeholder"&&v!=="custom"&&slots.some(o=>o.id!==slot.id&&o.kind===v)}>{label}</option>)}</select></label>}
          {!bar&&slot.kind==="custom"&&<div className="cv-actions">{[false,true].map(folder=><GlassButton disabled={browserPreview} key={String(folder)} onClick={()=>void call<string|null>("wheel_pick_custom",{slotId:slot.id,folder}).then(v=>status(v?"Custom launcher saved.":"No change.")).catch(e=>status(errorText(e)))}>{folder?"Locate folder…":"Locate app…"}</GlassButton>)}</div>}
        </div>
      </motion.div>}</AnimatePresence>
    </motion.li>)}</ol>
    {bar&&<GlassButton data-add className="s9-add" disabled={slots.length>=8} onClick={add}><Glyph id="plus"/> Add placeholder <span>{slots.length}/8</span></GlassButton>}
    <span className="s9-edit-status" role="status">{inputStatus}</span>
  </section>;
}
export function BarMenuControls({s,change}:Props){
  return <div className="s9-controls"><Header index="01 / COMPOSITION" title="Menu layout" description="Arrange the expanded surface. Changes appear in the live specimen."/>
    <SegmentedPill label="Bar menu layout" options={option([["compact_row","Compact row"],["grid_cards","Grid cards"],["split_panel","Split panel"]] as const)} value={s.bar_menu_layout} change={v=>change({bar_menu_layout:v})}/>
    <SegmentedPill
      label="Open trigger"
      options={option([["hover","Hover"],["click","Click"],["both","Both"]] as const)}
      value={s.bar_open_trigger}
      change={v=>change(
        v==="click"&&s.collapsed_click_through==="passthrough_hover"
          ? {bar_open_trigger:v,collapsed_click_through:"interactive"}
          : {bar_open_trigger:v}
      )}
    />
    <GlassToggle label="Pin open" hint="Keep this bar expanded until unpinned." on={s.bar_pin_open} change={v=>change({bar_pin_open:v})}/>
    <GlassToggle label="Open on launch" hint="Start your next session expanded." on={s.bar_open_on_launch} change={v=>change({bar_open_on_launch:v})}/>
    <GlassToggle label="Show labels" hint="Show text beside the slot icons." on={s.bar_show_labels} change={v=>change({bar_show_labels:v})}/>
    <Row label="Default slot"><select aria-label="Default slot" value={s.bar_default_slot} onChange={e=>change({bar_default_slot:e.currentTarget.value})}><option value="last_used">Last used</option>{s.bar_slots.filter(v=>v.enabled).map(v=><option key={v.id} value={v.id}>{v.label}</option>)}</select></Row>
    <Accordion title="Size & motion" detail="Panel dimensions, speed and transitions">
      <PrecisionSlider label="Expanded width" min={300} max={620} unit=" px" value={s.bar_expanded_width} change={v=>change({bar_expanded_width:v},true)}/>
      <PrecisionSlider label="Expanded height" min={96} max={260} unit=" px" value={s.bar_expanded_height} change={v=>change({bar_expanded_height:v},true)}/>
      <PrecisionSlider label="Side padding" min={8} max={32} unit=" px" value={s.bar_side_padding} change={v=>change({bar_side_padding:v},true)}/>
      <PrecisionSlider label="Corner radius" min={8} max={36} unit=" px" value={s.bar_corner_radius} change={v=>change({bar_corner_radius:v},true)}/>
      <SegmentedPill label="Menu animation" options={option([["instant","Instant"],["fast","Fast"],["standard","Standard"],["slow","Slow"]] as const)} value={s.bar_anim_speed} change={v=>change({bar_anim_speed:v})}/>
      <SegmentedPill label="Tab transition" options={option([["morph","Morph"],["slide","Slide"],["fade","Fade"]] as const)} value={s.bar_tab_transition} change={v=>change({bar_tab_transition:v})}/>
    </Accordion>
    <Header index="02 / CONTENTS" title="Menu slots" description="Select a slot to rename it, choose its icon or change its position."/>
    <SlotEditor kind="bar" s={s} change={change}/>
  </div>;
}
export function WheelControls({s,change}:Props){
  return <div className="s9-controls"><Header index="01 / CONSTRUCTION" title="Wheel geometry" description="A ring of actions around the Dock. The inner circle is its dead zone."/>
    <SegmentedPill label="Wheel shape" options={option([["circle","Circle"],["squircle","Squircle"],["segmented_ring","Segmented ring"]] as const)} value={s.wheel_shape} change={v=>change({wheel_shape:v})}/>
    <SegmentedPill label="Wheel sectors" options={option([["4","4"],["6","6"],["8","8"]] as const)} value={String(s.wheel_sector_count)} change={v=>change({wheel_sector_count:Number(v) as 4|6|8})}/>
    <SegmentedPill label="Wheel size" options={option([["small","Small"],["medium","Medium"],["large","Large"],["custom","Custom"]] as const)} value={s.wheel_size_preset} change={v=>change({wheel_size_preset:v})}/>
    {s.wheel_size_preset==="custom"&&<PrecisionSlider label="Wheel radius" min={92} max={190} value={s.wheel_radius} unit=" px" change={v=>change({wheel_radius:v},true)}/>}
    <PrecisionSlider label="Center dead zone" min={28} max={72} value={s.wheel_inner_radius} unit=" px" change={v=>change({wheel_inner_radius:v},true)}/>
    <Accordion title="Trigger & movement" detail="Press, hover and release gestures">
      <SegmentedPill label="Wheel trigger" options={option([["click","Click"],["hover","Hover"],["both","Both"]] as const)} value={s.wheel_trigger} change={v=>change({wheel_trigger:v})}/>
      <GlassToggle label="Release to select" hint="Press the orb, flick toward a wedge, then release." on={s.wheel_release_to_select} change={v=>change({wheel_release_to_select:v})}/>
      <SegmentedPill label="Wheel motion preset" options={option([["instant","Reduced"],["fast","Snappy"],["normal","Balanced"],["slow","Relaxed"]] as const)} value={s.wheel_anim_speed} change={v=>change({wheel_anim_speed:v})}/>
      <PrecisionSlider label="Safe-edge padding" min={0} max={32} unit=" px" value={s.wheel_safe_padding_px} change={v=>change({wheel_safe_padding_px:v},true)}/>
      <small className="cv-duration">{({instant:0,fast:190,normal:370,slow:540})[s.wheel_anim_speed]} ms open · {Math.min(({instant:0,fast:160,normal:300,slow:440})[s.wheel_anim_speed], s.wheel_close_animation==="quick_fade"?140:500)} ms close. Reduced motion and Battery snap instantly.</small>
      <SegmentedPill label="Closing style" options={option([["smooth_reverse","Smooth reverse"],["quick_fade","Quick fade"]] as const)} value={s.wheel_close_animation} change={v=>change({wheel_close_animation:v})}/>
      <SegmentedPill label="Near monitor edges" options={option([["glide","Glide inward"],["instant","Instant clamp"]] as const)} value={s.wheel_edge_behavior} change={v=>change({wheel_edge_behavior:v})}/>
      <SegmentedPill label="Opening style" options={option([["pop","Pop"],["spin_sweep","Spin sweep"],["iris_expand","Iris expand"]] as const)} value={s.wheel_open_style} change={v=>change({wheel_open_style:v})}/>
    </Accordion>
    <Accordion title="Finish & readout" detail="Labels, atmosphere and Omnitrix color">
      <SegmentedPill label="Wheel label mode" options={option([["always","Always"],["center_only","Center only"],["below_icon","Below icon"]] as const)} value={s.wheel_label_mode} change={v=>change({wheel_label_mode:v})}/>
      <GlassToggle label="Center readout" hint="Name the active wedge at the hub." on={s.wheel_show_center_readout} change={v=>change({wheel_show_center_readout:v})}/>
      <GlassToggle label="Accent on hover" hint="Color the active sector with the Dock accent." on={s.wheel_accent_hover} change={v=>change({wheel_accent_hover:v})}/>
      <SegmentedPill label="Wheel atmosphere" options={option([["off","Off"],["subtle","Subtle"],["deep","Deep"]] as const)} value={s.wheel_atmosphere} change={v=>change({wheel_atmosphere:v})}/>
      <GlassToggle label="Omnitrix green ring" hint="Use the green watch palette when Omnitrix is the Dock skin." on={s.wheel_omnitrix_green_ring} change={v=>change({wheel_omnitrix_green_ring:v})}/>
    </Accordion>
    <Header index="02 / CONTENTS" title="Wheel slots" description="Choose each wedge’s position, icon and action. Placeholders never run a feature."/>
    <SlotEditor kind="wheel" s={s} change={change}/>
  </div>;
}
