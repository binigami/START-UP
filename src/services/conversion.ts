import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { browserPreview } from "./tauri";

export interface EngineState {
  ffmpeg: string | null; ffprobe: string | null; soffice: string | null;
  images: string[]; output_dir: string;
}
export interface HistoryEntry {
  operation?: "compress"|"convert"; source_name: string; output_path: string; format: string;
  source_bytes: number; output_bytes: number; created_at: number;
}
export type PickKind = "ffmpeg" | "soffice" | "output" | "compression_output";
export type Sample = "PNG" | "PDF" | "MP4";
export interface Target {id: string; label: string; hint: string; enabled: boolean; placeholder: boolean}
export function previewTargets(sample:Sample, placeholders:boolean):Target[] {
  const target=(name:string):Target=>({id:name.toLowerCase(),label:name,hint:"Simulator sample only",enabled:true,placeholder:false});
  const placeholder=(id:string,label:string):Target=>({id,label,hint:"Coming soon — placeholder",enabled:false,placeholder:true});
  const targets=(sample==="PNG"?["JPG","BMP","TIFF","GIF","ICO","WEBP"]:sample==="PDF"?["DOCX","PPTX","TXT"]:["MKV","MOV","WEBM","MP3","WAV","M4A"]).map(target);
  targets.push({id:"compress",label:"Compress",hint:"Choose a target size; keep the original",enabled:true,placeholder:false});
  if(placeholders){if(sample==="PNG")targets.push(placeholder("merge_pdf","Merge into PDF"));if(sample==="PDF")targets.push(placeholder("split_images","Split into Images"));}
  return targets;
}
export const conversionApi={
  preview:(sample:Sample)=>invoke<Target[]>("conversion_preview",{sample}),
  engines:()=>browserPreview?Promise.resolve<EngineState|null>(null):invoke<EngineState>("conversion_engines"),
  history:()=>browserPreview?Promise.resolve<HistoryEntry[]>([]):invoke<HistoryEntry[]>("conversion_history"),
  subscribe:(cb:()=>void)=>browserPreview?Promise.resolve(()=>{}):listen("conversion:history",cb),
  pick:(kind:PickKind,reset:boolean)=>invoke<string|null>("conversion_pick",{kind:reset?"reset_"+kind:kind}),
  folder:()=>invoke<void>("conversion_open_folder"),
  historyAction:(index:number,action:"clear"|"open"|"reveal",expectedPath?:string)=>
    invoke<void>("conversion_history_action",{index,action,expectedPath}),
};
