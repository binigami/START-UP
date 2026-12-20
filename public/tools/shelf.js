(()=>{
 let queue=Promise.resolve();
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
 const src=await ctx.call('thumb',row.id);if(!src||!el.isConnected)return;
 const img=ctx.node('img','dt-thumb');img.alt='';img.src=src;el.replaceChildren(img)
 }).catch(()=>{})
 }
 });
 observers.set(ctx.root,observer);
 return {observe(el,row){pending.set(el,row);observer.observe(el)}}
 }
 function thumb(el,row,ctx,obs){
 el.append(ctx.icon(row.image?'grid':'shelf'));
 if(!row.image||row.missing||!ctx.settings.shelf_show_thumbnails||!obs)return;
 obs.observe(el,row)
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
 const {node,button,items,rows,act,view,selected,toggle,picker,filter,setFilter,back}=ctx;
 const obs=createObserver(ctx);
 if(view==='merge'){
 list.classList.add('dt-grid');
 for(const item of items){
 const i=selected.indexOf(item.id);
 const tile=button(item.name,()=>toggle(item.id));tile.classList.add('dt-tile');tile.dataset.id=item.id;
 const image=node('span','dt-photo');tile.replaceChildren(image);thumb(image,item,ctx,obs);
 if(i>=0)tile.append(node('b','dt-number',i+1));list.append(tile)
 }
 const submit=button('Merge into PDF ('+selected.length+')',()=>act('merge',selected));submit.disabled=!selected.length;
 foot.append(button('Cancel',back),button(selected.length===items.length?'Deselect All':'Select All',ctx.selectAll),submit);return
 }
 for(const item of items){
 const row=node('div','dt-item');row.dataset.id=item.id;row.dataset.highlight=String(highlight===item.id);
 const title=button(item.name,()=>act('copy',item.id));title.disabled=item.missing;title.classList.add('dt-name');
 const cover=node('span','dt-photo');thumb(cover,item,ctx,obs);const label=node('span','',item.name);label.dir='auto';
 title.replaceChildren(cover,label);draggable(title,item,ctx);row.append(title);
 if(item.missing||item.origin==='download')row.append(node('small','',item.missing?'Missing':'Download'));
 const actions=node('div','dt-actions');
 for(const [k,name,glyph] of [['pin',item.pinned?'Unpin':'Pin','pin'],['bookmark',item.bookmark?'Unbookmark':'Bookmark','bookmark'],['merge','Merge into PDF','merge'],['copy','Copy file','copy'],['reveal','Reveal in Explorer','reveal'],['remove','Remove from Shelf','remove']]){
 if(k==='merge'&&!item.image||item.missing&&['merge','copy','reveal'].includes(k))continue;
 const b=button(name,()=>k==='merge'?picker(item.id):act(k,item.id),glyph);
 b.dataset.active=String(k==='pin'&&item.pinned||k==='bookmark'&&item.bookmark);actions.append(b)
 }
 row.append(actions);list.append(row)
 }
 for(const k of ['All','Bookmarks']){const b=button(k,()=>setFilter(k));b.dataset.active=String(k===filter);foot.append(b)}
 if(rows.some(r=>r.image&&!r.missing))foot.append(button('Merge into PDF',()=>picker()))
 }
 window.ShelfView={draw,draggable,cleanup}
})();
