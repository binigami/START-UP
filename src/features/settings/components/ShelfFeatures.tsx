import {useEffect,useState} from "react";
import type {Settings,Patch} from "../types";
import {GlassButton,GlassToggle} from "./Glass";
import "./media.css";
export function ShelfFeatures({s,change,back}:{s:Settings;change:Patch;back:()=>void}){
 const [draftPath,setDraftPath]=useState(s.shelf_downloads_path);
 useEffect(()=>{setDraftPath(s.shelf_downloads_path);},[s.shelf_downloads_path]);
 const commitPath=()=>{const trimmed=draftPath.trim();if(trimmed!==s.shelf_downloads_path)change({shelf_downloads_path:trimmed});};
 return <div className="cv-index mf">
 <div className="cv-actions"><GlassButton onClick={back}>‹ Features</GlassButton></div>
 <section className="cv-section">
 <GlassToggle label="File Shelf" hint="Linked file originals stay on disk. Removing a Phone copy (managed) deletes its bytes. Use Save Copy… first." on={s.shelf_enabled} change={v=>change({shelf_enabled:v})}/>
 <GlassToggle label="Show Downloads tab" hint="Browse the 12 latest files in Windows Downloads on demand." on={s.shelf_show_downloads_tab} change={v=>change({shelf_show_downloads_tab:v})}/>
 <GlassToggle label="Watch Downloads" hint="Add new files after the download finishes." on={s.shelf_watch_downloads} change={v=>change({shelf_watch_downloads:v})}/>
 <label>Downloads folder<input type="text" maxLength={1024} placeholder="Windows Downloads" value={draftPath} onChange={e=>setDraftPath(e.target.value)} onBlur={commitPath} onKeyDown={e=>{if(e.key==="Enter"){e.currentTarget.blur();}}}/></label>
 <small>Enter an absolute local folder path or leave blank for Windows Downloads.</small>
 </section>
 <section className="cv-section">
 <GlassToggle label="Open after saving" hint="Show converted, compressed and merged files. Hover to keep the Shelf open." on={s.shelf_auto_open_on_output} change={v=>change({shelf_auto_open_on_output:v})}/>
 <label>Close after {(s.shelf_auto_close_ms/1000).toFixed(1)} s<input type="range" min="1500" max="6000" step="100" value={s.shelf_auto_close_ms} onChange={e=>change({shelf_auto_close_ms:+e.target.value})}/></label>
 <label>Keep {s.shelf_max_items} files<input type="range" min="20" max="250" value={s.shelf_max_items} onChange={e=>change({shelf_max_items:+e.target.value})}/></label>
 <GlassToggle label="Show image thumbnails" hint="Load previews for visible file tiles." on={s.shelf_show_thumbnails} change={v=>change({shelf_show_thumbnails:v})}/>
 </section></div>
}
