import type {Settings,Patch} from "../types";
import {GlassButton,GlassToggle} from "./Glass";
import "./media.css";
export function ClipboardFeatures({s,change,back}:{s:Settings;change:Patch;back:()=>void}){
 return <div className="cv-index mf">
 <div className="cv-actions"><GlassButton onClick={back}>‹ Features</GlassButton></div>
 <section className="cv-section">
 <GlassToggle label="Clipboard Vault" hint="Keep a private history for this app session. Quitting clears the history, including pins." on={s.clipboard_enabled} change={v=>change({clipboard_enabled:v})}/>
 <GlassToggle label="Images and screenshots" hint="Store bounded PNG copies in temporary storage." on={s.clipboard_capture_images} change={v=>change({clipboard_capture_images:v})}/>
 <GlassToggle label="Copied files" hint="Keep file references separately from the Shelf." on={s.clipboard_capture_files} change={v=>change({clipboard_capture_files:v})}/>
 <label>History limit · {s.clipboard_max_items}<input type="range" min="20" max="250" value={s.clipboard_max_items} onChange={e=>change({clipboard_max_items:+e.target.value})}/></label>
 </section>
 <section className="cv-section">
 <GlassToggle label="Skip likely secrets" hint="Skip recognizable tokens and credentials. This filter can miss sensitive text. Windows exclusion hints are always respected." on={s.clipboard_filter_sensitive} change={v=>change({clipboard_filter_sensitive:v})}/>
 <GlassToggle label="Group duplicates" hint="Move a matching item to the top and preserve its pin." on={s.clipboard_deduplicate} change={v=>change({clipboard_deduplicate:v})}/>
 </section></div>
}
