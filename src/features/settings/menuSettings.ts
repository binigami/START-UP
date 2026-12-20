/** Shared Settings editor + browser preview contract; Rust remains authoritative. */
export const ICON_IDS = ['square','diamond','circle','triangle','hexagon','layers','more','settings','hide','grid','star','plus'] as const;
export type MenuIcon = typeof ICON_IDS[number];
export const launcherActions={this_pc:"This PC",browser:"Default Browser",task_manager:"Task Manager",downloads:"Downloads",conversions:"Conversions Folder",custom:"Custom app or folder"} as const;
export type MenuSlotKind = 'shelf'|'clipboard'|'media'|'focus'|'phone'|'placeholder'|'more'|'settings'|'hide_dock'|keyof typeof launcherActions;
export interface MenuSlot { id:string; label:string; icon:MenuIcon; kind:MenuSlotKind; enabled:boolean }
export type WheelSectorCount=4|6|8;
export type BarMenuLayout = "compact_row" | "grid_cards" | "split_panel";
export type BarOpenTrigger = "both" | "hover" | "click";
export type BarAnimSpeed = "standard" | "instant" | "fast" | "slow";
export type BarTabTransition = "morph" | "slide" | "fade";
export type WheelShape = "segmented_ring" | "circle" | "squircle";
export type WheelSizePreset = "medium" | "small" | "large" | "custom";
export type WheelTrigger = "click" | "hover" | "both";
export type WheelAnimSpeed = "normal" | "instant" | "fast" | "slow";
export type WheelOpenStyle = "iris_expand" | "pop" | "spin_sweep";
export type WheelLabelMode = "below_icon" | "always" | "center_only";
export type WheelAtmosphere = "subtle" | "off" | "deep";

export interface MenuSettings {
  bar_menu_layout: BarMenuLayout;
  bar_open_trigger: BarOpenTrigger;
  bar_pin_open: boolean;
  bar_open_on_launch: boolean;
  bar_anim_speed: BarAnimSpeed;
  bar_tab_transition: BarTabTransition;
  bar_corner_radius: number;
  bar_expanded_width: number;
  bar_expanded_height: number;
  bar_side_padding: number;
  bar_show_labels: boolean;
  bar_default_slot: string;
  bar_slots: MenuSlot[];
  wheel_shape: WheelShape;
  wheel_size_preset: WheelSizePreset;
  wheel_radius: number;
  wheel_inner_radius: number;
  wheel_sector_count: WheelSectorCount;
  wheel_trigger: WheelTrigger;
  wheel_release_to_select: boolean;
  wheel_anim_speed: WheelAnimSpeed;
  wheel_open_style: WheelOpenStyle;
  wheel_label_mode: WheelLabelMode;
  wheel_show_center_readout: boolean;
  wheel_accent_hover: boolean;
  wheel_atmosphere: WheelAtmosphere;
  wheel_omnitrix_green_ring: boolean;
  wheel_slots: MenuSlot[];
}
const placeholder=(n:number):MenuSlot=>({id:`placeholder_${n}`, label:`Placeholder ${n}`, icon:ICON_IDS[(n-1)%6]!, kind:'placeholder', enabled:true});
const systemSlot=(id:'more'|'settings'|'hide_dock',label:string,icon:MenuIcon):MenuSlot=>({id,label,icon,kind:id,enabled:true});

export function legacyWheelSlots(count:number=6):MenuSlot[] {
  const slots=Array.from({length:count===4?2:count===8?5:4},(_,i)=>placeholder(i+1));
  slots.push(systemSlot('more','More','more'),systemSlot('settings','Settings','settings'));
  if(count===8)slots.push(systemSlot('hide_dock','Hide Dock','hide'));
  return slots;
}
export function defaultWheelSlots(count=6):MenuSlot[]{const kinds=["this_pc","browser","downloads","task_manager","conversions"] as const;return legacyWheelSlots(count).map((v,i)=>i===(count===4?0:1)?{...v,label:'Shelf',kind:'shelf'}:i===(count===4?1:2)?{...v,label:'Clipboard',kind:'clipboard'}:i===(count===4?2:3)?{...v,label:"Media",kind:"media"}:v.kind==="placeholder"?{...v,kind:kinds[i]!,label:launcherActions[kinds[i]!]}:v)}
export const defaultBarSlots=():MenuSlot[]=>[
  {...placeholder(2),label:'Shelf',kind:'shelf'},
  {...placeholder(3),label:'Clipboard',kind:'clipboard'},
  {...placeholder(4),label:'Media',kind:'media',icon:'circle'},
  {id:'focus',label:'Focus',icon:'circle',kind:'focus',enabled:true},
  {id:'phone',label:'Phone',icon:'circle',kind:'phone',enabled:true},
  systemSlot('settings','Settings','settings'),
];
export const menuDefaults:MenuSettings={
  bar_menu_layout: "compact_row",
  bar_open_trigger: "both",
  bar_pin_open: false,
  bar_open_on_launch: false,
  bar_anim_speed: "standard",
  bar_tab_transition: "morph",
  bar_corner_radius: 22,
  bar_expanded_width: 420,
  bar_expanded_height: 156,
  bar_side_padding: 16,
  bar_show_labels: true,
  bar_default_slot: "last_used",
  bar_slots: defaultBarSlots(),
  wheel_shape: "segmented_ring",
  wheel_size_preset: "medium",
  wheel_radius: 136,
  wheel_inner_radius: 46,
  wheel_sector_count: 6,
  wheel_trigger: "click",
  wheel_release_to_select: false,
  wheel_anim_speed: "normal",
  wheel_open_style: "iris_expand",
  wheel_label_mode: "below_icon",
  wheel_show_center_readout: true,
  wheel_accent_hover: true,
  wheel_atmosphere: "subtle",
  wheel_omnitrix_green_ring: true,
  wheel_slots: defaultWheelSlots(),
};

export function sanitizeSlotLabel(text:string):string{
  return Array.from(text.replace(/\p{White_Space}+/gu,' ').replace(/[<>\u0000-\u001f\u007f-\u009f\u061c\u200b-\u200f\u202a-\u202e\u2060-\u206f\ufeff]/gu,'').replace(/ +/gu,' ').trim()).slice(0,32).join('').trimEnd();
}
const validRow=(s:MenuSlot,wheel:boolean,prior:MenuSlot[])=>s && typeof s.id==='string' && /^[a-z0-9_-]{1,32}$/u.test(s.id) && s.id!=='last_used' &&
  typeof s.label==='string' && typeof s.enabled==='boolean' && (['shelf','clipboard','media','focus','placeholder','more','settings',...(wheel?['hide_dock',...Object.keys(launcherActions)]:[])] as string[]).includes(s.kind) &&
  !prior.some(p=>p.id===s.id||(s.kind!=='placeholder'&&s.kind!=='custom'&&p.kind===s.kind));
function cleanRows(rows:MenuSlot[],wheel:boolean):MenuSlot[]{
  const out:MenuSlot[]=[];
  for(const s of rows.slice(0,8)){
    if(!validRow(s,wheel,out))throw new Error('Invalid, duplicate or reserved menu slot.');
    const fall={shelf:['Shelf','layers'],clipboard:['Clipboard','square'],media:['Media','circle'],focus:['Focus','circle'],placeholder:['Placeholder','square'],more:['More','more'],settings:['Settings','settings'],hide_dock:['Hide Dock','hide']} as const;
    const [label,icon]=s.kind in launcherActions?[launcherActions[s.kind as keyof typeof launcherActions],'square' as const]:fall[s.kind as keyof typeof fall];out.push({...s,label:sanitizeSlotLabel(s.label)||label,icon:ICON_IDS.includes(s.icon)?s.icon:icon});
  }
  return out;
}
export function fitWheelSlots(original:MenuSlot[],count:WheelSectorCount):MenuSlot[]{
  const rows=cleanRows(original,true);
  if(rows.length===count)return rows;
  const same=(a:MenuSlot,b:MenuSlot)=>a.id===b.id&&a.kind===b.kind&&a.icon===b.icon&&a.enabled===b.enabled&&a.label===b.label;
  if(rows.length===0 || [4,6,8].some(c=>rows.length===c&&defaultWheelSlots(c).every((s,i)=>same(s,rows[i]!))))return defaultWheelSlots(count);
  while(rows.length>count){
    let i=rows.length-1;while(i>=0 && rows[i]!.kind!=='placeholder')i--;
    rows.splice(i>=0?i:rows.length-1,1);
  }
  for(const row of [...defaultWheelSlots(count),...Array.from({length:16},(_,i)=>placeholder(i+1))]){
    if(rows.length===count)break;
    if(validRow(row,true,rows))rows.push(row);
  }
  return rows;
}
/** Mirror menu validation for the in-memory, non-native Settings playground. */
export function normalizePreviewMenus<T extends MenuSettings>(input:T):T {
  const value={...input};
  for(const [key,lo,hi] of [
    ['bar_corner_radius',8,36],
    ['bar_expanded_width',300,620],
    ['bar_expanded_height',96,260],
    ['bar_side_padding',8,32],
    ['wheel_radius',92,190],
    ['wheel_inner_radius',28,72],
  ] as const){
    const n=value[key];if(!Number.isInteger(n))throw new Error('Expected an integer: '+key);
    value[key]=Math.max(lo,Math.min(hi,n));
  }
  if(![4,6,8].includes(value.wheel_sector_count))throw new Error('Sector count must be 4, 6 or 8.');
  value.bar_slots=cleanRows(value.bar_slots,false);
  value.wheel_slots=fitWheelSlots(value.wheel_slots,value.wheel_sector_count);
  if(!value.bar_slots.some(s=>s.enabled&&s.id===value.bar_default_slot))value.bar_default_slot='last_used';
  return value;
}

