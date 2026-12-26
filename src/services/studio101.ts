import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { browserPreview } from "./tauri";

export const activityReceipt=(reset=false)=>invoke<number[]>("activity_receipt",{reset});
export const watchReceipt=(update:(counts:number[])=>void)=>listen<number[]>("receipt:changed",e=>update(e.payload));
export const sharePrivacy=(enabled?:boolean)=>invoke<boolean>("safe_mode",{enabled});

export type Engine = "ffmpeg" | "soffice";
export type EngineAction = "install" | "update" | "cancel" | "uninstall" | "official";
export interface EngineInfo {path:string|null;version:string|null;bytes:number|null;managed:boolean;cleanup_bytes?:number|null}
export interface EngineProgress {
  engine:Engine; stage:string; downloaded:number; total:number|null; speed:number|null; eta:number|null; message:string
}
export interface ManagerState {directory:string;winget:boolean;media:EngineInfo;document:EngineInfo;progress:EngineProgress|null}
export interface Pending {id:string;source_name:string;count:number;target:string;engine:Engine;auto_popup:boolean}
export interface Tier {tier:"modern"|"standard"|"legacy";interval_ms:number}
export interface Sample extends Tier {
  cpu_pct:number|null; ram_pct:number|null; ram_used:number|null;ram_total:number|null;
  net_down_bps:number|null;net_up_bps:number|null;gpu_pct:number|null;host_bytes:number|null;
  webview_bytes:number|null;other_child_bytes:number|null;process_tree_bytes:number|null;scope:string;studio_active:boolean
}
export const exportDiagnostics = () => invoke<void>("export_diagnostics");
export const call = <T,>(cmd:string,args?:Record<string,unknown>)=>invoke<T>(cmd,args);
export const sub = <T,>(event:string,cb:(value:T)=>void)=>browserPreview?Promise.resolve(()=>{}):listen<T>(event,e=>cb(e.payload));
export const engineStatus=()=>call<ManagerState>("engine_status");
export const engineAction=(engine:Engine,action:EngineAction)=>call<void>("engine_action",{engine,action});
export const pendingJob=()=>call<Pending|null>("conversion_pending");
export const errorText=(e:unknown)=>e instanceof Error?e.message:String(e);
export function readableBytes(n:number|null|undefined) {
  if(n==null||!Number.isFinite(n)||n<0)return "—";
  const units=["B","KiB","MiB","GiB","TiB"];let i=0;let v=n;
  while(v>=1024&&i<units.length-1){v/=1024;i++}
  return v.toLocaleString(undefined,{maximumFractionDigits:i===0?0:1})+" "+units[i];
}
export function percentage(n:number|null|undefined){return n!=null&&Number.isFinite(n)?n.toFixed(1)+"%":"—"}
