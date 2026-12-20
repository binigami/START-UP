export interface MediaSettings {
media_surface_finish:"adaptive"|"liquid"|"frosted";
media_enabled:boolean;
media_progress_wave_animate:boolean;
media_progress_seekable:boolean;
media_progress_show_thumb:boolean;
media_show_album_art:boolean;
media_show_app_badge:boolean;
media_notch_mini_indicator:boolean;
media_auto_switch_session:boolean;
media_key_fallback:boolean;
media_smart_loop_fallback:boolean;
media_output_switcher_enabled:boolean;
media_switch_all_roles:boolean;
media_hotkey_enabled:boolean;
media_progress_style:"wave"|"solid"|"segmented"|"glow"|"bars";
media_dock_ring_thickness:number;
media_dock_center_mode:"art_and_time"|"art_only"|"time_and_title";
media_timestamp_format:"elapsed_total"|"elapsed_remaining";
media_excluded_apps:string[];
media_volume_step:number;
media_hotkey:string;
}
export const mediaDefaults:MediaSettings={
media_surface_finish:"adaptive",
  "media_enabled": true,
  "media_progress_wave_animate": true,
  "media_progress_seekable": true,
  "media_progress_show_thumb": true,
  "media_show_album_art": true,
  "media_show_app_badge": true,
  "media_notch_mini_indicator": true,
  "media_auto_switch_session": true,
  "media_key_fallback": true,
  "media_smart_loop_fallback": true,
  "media_output_switcher_enabled": true,
  "media_switch_all_roles": true,
  "media_hotkey_enabled": true,
  "media_progress_style": "wave",
  "media_dock_ring_thickness": 4,
  "media_dock_center_mode": "art_and_time",
  "media_timestamp_format": "elapsed_total",
  "media_excluded_apps": [],
  "media_volume_step": 5,
  "media_hotkey": "Alt+M"
};
export interface Status {tracks:{id:number;source:string;title:string}[];devices:{id:string;name:string;active:boolean}[];error:string}
export interface View {open():void;close():void;render():void;destroy():void}
interface HUD {
 mount(host:HTMLElement,kind:string,get:()=>MediaSettings,preview:boolean|"inline"):View;
 command(action:string,value?:string):void;
 subscribe(cb:(data:Status)=>void):()=>void;
}
let ready:Promise<HUD>|undefined;
export function loadMedia(){
 return ready??=(async()=>{
 const link=document.createElement('link');link.rel='stylesheet';link.href='/media/media-panel.css';document.head.append(link);
 for(const src of ['/media/media-wheel.js','/media/media-panel.js'])await new Promise<void>((resolve,reject)=>{
 const script=document.createElement('script');script.src=src;script.onload=()=>resolve();script.onerror=reject;document.head.append(script);
 });
 return (window as unknown as Window & {MediaHUD:HUD}).MediaHUD;
 })();
}
