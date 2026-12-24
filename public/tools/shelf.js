(()=>{
 let queue=Promise.resolve();
 const thumbnails=new Map(),stamps=new Map();
 function cacheStamp(r){return `${r.bytes}:${r.mtime||0}`}
 function invalidate(action,id){
 if(action==='remove'){thumbnails.delete(id);stamps.delete(id)}
 if(action==='clear'||action==='clear_all'){thumbnails.clear();stamps.clear()}
 }
 function sync(rows){
 const live=new Map(rows.filter(r=>(r.image||/\.pdf$/i.test(r.name))&&!r.missing).map(r=>[r.id,cacheStamp(r)]));
 for(const [id,stamp] of stamps)if(!live.has(id)||live.get(id)!==stamp)invalidate('remove',id)
 }
 function paint(el,src,ctx){
 const img=ctx.node('img','dt-thumb');img.alt='';img.draggable=false;img.src=src;el.replaceChildren(img)
 }
 const observers=new WeakMap();
 function cleanup(root){
 const old=observers.get(root);
 if(old){old.disconnect();observers.delete(root)}
 }
 function createObserver(ctx){
 cleanup(ctx.root);
 if(!ctx.settings.shelf_show_thumbnails||!window.IntersectionObserver)return null;
 const pending=new WeakMap();
 const observer=new IntersectionObserver(entries=>{
 for(const entry of entries){
 if(!entry.isIntersecting)continue;
 const el=entry.target,row=pending.get(el);
 observer.unobserve(el);pending.delete(el);
 if(!row)continue;
 queue=queue.then(async()=>{
 if(!el.isConnected)return;
 const src=thumbnails.get(row.id)||await ctx.call('thumb',row.id);
 if(!src||!el.isConnected)return;
 if(thumbnails.size>=64)invalidate('remove',thumbnails.keys().next().value);
 thumbnails.set(row.id,src);stamps.set(row.id,cacheStamp(row));paint(el,src,ctx)
 }).catch(()=>{})
 }
 });
 observers.set(ctx.root,observer);
 return {observe(el,row){pending.set(el,row);observer.observe(el)}}
 }
 function thumb(el,row,ctx,obs){
 el.append(ctx.icon(row.image?'grid':'shelf'));
 if(!row.image||row.missing||!ctx.settings.shelf_show_thumbnails||!obs)return;
 if(thumbnails.has(row.id))paint(el,thumbnails.get(row.id),ctx);else obs.observe(el,row)
 }
 function draggable(el,row,ctx){
 if(row.missing)return;
 let start=null,drag=false;
 el.onpointerdown=e=>{if(e.button!==0)return;start=e;drag=false;el.setPointerCapture(e.pointerId);ctx.interact(true)};
 el.onpointermove=e=>{
 if(!start||Math.hypot(start.clientX-e.clientX,start.clientY-e.clientY)<6)return;
 start=null;drag=true;if(el.hasPointerCapture(e.pointerId))el.releasePointerCapture(e.pointerId);
 void ctx.act('drag',row.id)
 };
 el.onpointercancel=el.onpointerup=el.onlostpointercapture=()=>{if(start)ctx.interact(false);start=null};
 el.addEventListener('click',e=>{if(drag){e.stopImmediatePropagation();e.preventDefault();drag=false}},true)
 }
 function draw(ctx,list,foot,highlight){
 const {node,button,items,rows,act,view,toggle,picker,filter,setFilter,back}=ctx;
 sync(rows);
 const obs=createObserver(ctx);
 const grid=node('div','dt-media-grid');
 if(items.some(r=>(r.image||/\.pdf$/i.test(r.name))&&!r.missing))list.append(grid);
 if(view==='merge'){

 for(const item of items){

 const tile=button(item.name,()=>toggle(item.id));tile.classList.add('dt-tile','dt-media-tile');tile.dataset.id=item.id;
 const image=node('span','dt-photo');tile.replaceChildren(image);
 if(item.image)thumb(image,item,ctx,obs);
 else image.append(node('small','dt-name',item.name));
 grid.append(tile)
 }
 const submit=button('Merge into PDF',ctx.merge),all=button('Select All',ctx.selectAll);
 submit.classList.add('dt-submit');all.classList.add('dt-select-all');
 foot.append(button('Cancel',back),all,submit);return
 }
 for(const item of items){
 const preview=item.image&&!item.missing;
 const row=node('div','dt-item'+(preview?' dt-media-tile':''));row.dataset.id=item.id;row.dataset.highlight=String(highlight===item.id);
 const title=button(item.name,()=>act('copy',item.id));title.disabled=item.missing;title.classList.add('dt-name');
 const cover=node('span','dt-photo');thumb(cover,item,ctx,obs);const label=node('span','',item.name);label.dir='auto';
 title.replaceChildren(cover);if(!preview||!ctx.settings.shelf_show_thumbnails)title.append(label);draggable(title,item,ctx);row.append(title);
 if(!preview||item.managed){
 const badge=node('small',preview?'dt-phone-badge':'dt-owner',item.managed?(preview?'Phone':'Phone copy'):'Linked file');
 badge.title=item.managed?'Phone copy (managed)':'Linked file';row.append(badge)
 }
 if(!preview&&(item.missing||item.origin==='download'))row.append(node('small','',item.missing?'Missing':'Download'));
 const actions=node('div','dt-actions');
 for(const [k,name,glyph] of [['pin',item.pinned?'Unpin':'Pin','pin'],['bookmark',item.bookmark?'Unbookmark':'Bookmark','bookmark'],['merge','Merge into PDF','merge'],['copy','Copy file','copy'],['reveal','Reveal in Explorer','reveal'],['remove','Remove from Shelf','remove']]){
 if(k==='merge'&&!item.image&&!/\.pdf$/i.test(item.name)||item.missing&&['merge','copy','reveal'].includes(k))continue;
 const b=button(name,()=>k==='merge'?picker(item.id):act(k,item.id),glyph);
 b.dataset.active=String(k==='pin'&&item.pinned||k==='bookmark'&&item.bookmark);actions.append(b)
 }
 row.append(actions);(preview?grid:list).append(row)
 }
 for(const k of ['All','Bookmarks']){const b=button(k,()=>setFilter(k));b.dataset.active=String(k===filter);foot.append(b)}
 if(rows.some(r=>r.missing))foot.append(button('Clean Missing',()=>act('clean_missing')));
 if(rows.some(r=>(r.image||/\.pdf$/i.test(r.name))&&!r.missing))foot.append(button('Merge into PDF',()=>picker()))
 }
 function tabs({node,button},header,current,select){
   const pill=node('div','dt-tabs');
   const shelf=button('Shelf',()=>select(null));
   const recent=button('Downloads',()=>{if(!current)select({})});
   shelf.setAttribute('aria-pressed',String(!current));
   recent.setAttribute('aria-pressed',String(!!current));
   pill.append(shelf,recent);
   header.append(pill);
 }
 function downloads({node,button,flash,render,root},list,foot,state){
   const invoke=(action,token)=>window.__TAURI__.core.invoke('downloads_action',{action,token});
   const refresh=async()=>{
     if(state.pending)return;
     state.pending=true;
     state.error='';
     state.files=[];
     render();
     try{
       const data=await invoke('list');
       state.files=data.files;
       state.connected=data.connected;
     }catch(error){state.error=String(error)}
     finally{state.pending=false;if(root.isConnected)render()}
   };
   if(!state.files){void refresh();return}
   const reload=button('Refresh',refresh);
   reload.disabled=!!state.pending;
   foot.append(reload,node('small','',state.connected?'Phone connected':'Windows Downloads'));
   if(!state.files.length)list.append(node('span','dt-empty',state.pending?'Reading Downloads…':state.error||'No finished downloads found'));
   for(const file of state.files){
     const row=node('div','dt-item dt-download');
     const name=node('span','dt-name',file.name);
     name.dir='auto';
     name.title=file.name+' · '+new Date(file.modified_ms).toLocaleString();
     row.append(name,node('small','',file.size_bytes<1024?file.size_bytes+' B':Math.ceil(file.size_bytes/1024).toLocaleString()+' KB'));
     const actions=node('div','dt-actions');
     for(const [action,label,glyph] of [['stage','Stage to Shelf','shelf'],['phone','Send to Phone','phone'],['reveal','Reveal in Explorer','reveal']]){
       if(action==='phone'&&!state.connected)continue;
       const control=button(label,async()=>{
         control.disabled=true;
         try{
           await invoke(action,file.token);
           if(action!=='reveal')flash(action==='stage'?'Staged to Shelf':'Queued for phone');
         }catch(error){flash(error)}
         finally{control.disabled=false}
       },glyph);
       actions.append(control);
     }
     row.append(actions);
     list.append(row);
   }
 }
 window.ShelfView={tabs,downloads,draw,draggable,cleanup,invalidate}
})();
