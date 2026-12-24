(()=>{
 function draw(ctx,list,foot){
 const {node,button,items,act,filter,setFilter}=ctx;
 const input=node('input','dt-search');input.type='search';input.placeholder='Search';input.setAttribute('aria-label','Search clipboard');input.value=ctx.search;input.oninput=()=>ctx.setSearch(input.value);foot.append(input);
 for(const [k,title] of [['All','All'],['text','Text'],['image','Images'],['link','Links'],['Pinned','Pinned']]){
 const b=button(title,()=>setFilter(k));b.dataset.active=String(k===filter);foot.append(b)
 }
 for(const item of items){
 const row=node('div','dt-item');row.dataset.id=item.id;
 const title=button(item.name,()=>act('copy',item.id));title.classList.add('dt-name');
 const label=node('span','',item.name);label.dir='auto';title.replaceChildren(label);
 if(item.thumb){const img=node('img','dt-thumb');img.alt='Screenshot';img.src=item.thumb;title.prepend(img)}
 const pin=button(item.pinned?'Unpin':'Pin',()=>act('pin',item.id),'pin');pin.dataset.active=String(item.pinned);
 row.append(title,node('small','',item.kind.toUpperCase()),pin,...(item.kind==='link'?[button('Clean Link',()=>act('clean',item.id))]:[]),button('Copy',()=>act('copy',item.id),'copy'),button('Delete',()=>act('remove',item.id),'remove'));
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
 window.ClipboardView={cleanFeedback:n=>n?'Removed '+n+' tracking params & copied':'Link is already clean',draw}
})();
