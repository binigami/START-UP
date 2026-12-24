export interface ShelfSettings{
 shelf_enabled:boolean;
 shelf_watch_downloads:boolean;
 shelf_downloads_path:string;
 shelf_auto_open_on_output:boolean;
 shelf_auto_close_ms:number;
 shelf_max_items:number;
 shelf_show_downloads_tab:boolean;
 shelf_show_thumbnails:boolean;
}
export const shelfDefaults:ShelfSettings={
  "shelf_enabled": true,
  "shelf_watch_downloads": true,
  "shelf_downloads_path": "",
  "shelf_auto_open_on_output": true,
  "shelf_auto_close_ms": 2500,
  "shelf_max_items": 100,
  "shelf_show_downloads_tab": true,
  "shelf_show_thumbnails": true
};
