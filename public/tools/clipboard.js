(()=>{
 const MODE_KEY='startup.clipboard.view.v1';
 let selectedMode='list';
 function mode(){
   try{return localStorage.getItem(MODE_KEY)==='large'?'large':'list'}catch{return selectedMode}
 }
 function setMode(value){
   selectedMode=value==='large'?'large':'list';
   try{localStorage.setItem(MODE_KEY,selectedMode)}catch{/* session preference */}
 }
 function switcher(ctx){
   const pill=ctx.node('div','dt-tabs dt-view-toggle');pill.setAttribute('role','group');pill.setAttribute('aria-label','Clipboard view');
   for(const [k,label] of [['list','List'],['large','Large Icons']]){
     const b=ctx.button(label,()=>ctx.setClipMode(k));b.setAttribute('aria-pressed',String(ctx.clipMode===k));pill.append(b);
   }
   return pill;
 }
 function dragAction(ctx,item){
   const b=ctx.button('Drag',()=>ctx.act('start_drag',item.id));b.dataset.action='drag';
   // Begin the synchronous native CF_HDROP loop from a user pointer gesture,
   // not synthetic HTML drag/drop or a renderer-supplied filesystem path.
   b.style.touchAction='none';
   if(window.ShelfView?.draggable){
     window.ShelfView.draggable(b,item,{...ctx,act:(_,id)=>ctx.act('start_drag',id)});
   }
   return b;
 }
 function draw(ctx,list,foot){
 const {node,button,items,act,filter,setFilter}=ctx;
 const input=node('input','dt-search');input.type='search';input.placeholder='Search';input.setAttribute('aria-label','Search clipboard');input.value=ctx.search;input.oninput=()=>ctx.setSearch(input.value);foot.append(input);
 for(const [k,title] of [['All','All'],['text','Text'],['image','Images'],['link','Links'],['Pinned','Pinned']]){
 const b=button(title,()=>setFilter(k));b.dataset.active=String(k===filter);foot.append(b)
 }
 list.classList.toggle('dt-large-icons',ctx.clipMode==='large');
 for(const item of items){
 const row=node('div','dt-item');row.dataset.id=item.id;
 const title=button(item.name,()=>act('copy',item.id));title.dataset.action='item';title.classList.add('dt-name');
 const label=node('span','',item.name);label.dir='auto';title.replaceChildren(label);
 if(item.thumb){const img=node('img','dt-thumb');img.alt='Screenshot';img.src=item.thumb;title.prepend(img)}
 const pin=button(item.pinned?'Unpin':'Pin',()=>act('pin',item.id),'pin');pin.dataset.active=String(item.pinned);pin.dataset.action='pin';
 const actions=node('div','dt-clip-actions');
 const copy=button('Copy',()=>act('copy',item.id),'copy');copy.dataset.action='copy';
 const del=button('Delete',()=>act('remove',item.id),'remove');del.dataset.action='remove';
 actions.append(pin,...(item.kind==='link'?[button('Clean Link',()=>act('clean',item.id))]:[]),copy,...(item.kind==='image'?[dragAction(ctx,item)]:[]),del);
 row.append(title,node('small','',item.kind.toUpperCase()),actions);
 if(!document.documentElement.classList.contains('share-safe')&&['text','link'].includes(item.kind)){
 const value=item.name.trim();
 const chips=node('div','dt-chips');
 if(/^https?:\/\/\S+$/i.test(value))chips.append(button('Open on Phone',()=>act('open_on_phone',item.id)));
 if(/^\+?[0-9]{7,15}$/.test(value.replace(/[ ()-]/g,'')))chips.append(button('Call on Phone',()=>act('dial',item.id)),button('WhatsApp',()=>act('whatsapp',item.id)));
 if(chips.childElementCount)row.append(chips)
 }
 list.append(row)
 }
 }
 window.ClipboardView={cleanFeedback:n=>n?'Removed '+n+' tracking params & copied':'Link is already clean',draw,mode,setMode,switcher,dragAction}
})();
