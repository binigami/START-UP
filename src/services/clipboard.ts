export interface ClipboardSettings{
 clipboard_enabled:boolean;
 clipboard_capture_images:boolean;
 clipboard_capture_files:boolean;
 clipboard_max_items:number;
 clipboard_filter_sensitive:boolean;
 clipboard_deduplicate:boolean;
}
export const clipboardDefaults:ClipboardSettings={
  "clipboard_enabled": false,
  "clipboard_capture_images": true,
  "clipboard_capture_files": true,
  "clipboard_max_items": 100,
  "clipboard_filter_sensitive": true,
  "clipboard_deduplicate": true
};
