(()=>{
 const node=(tag,cls,text)=>{const n=document.createElement(tag);n.className=cls;if(text!=null)n.textContent=text;return n};
 const icon=name=>MediaHUD.icon(name);
 function button(label,action,glyph){
 const b=node('button','dt-button');b.type='button';b.title=label;b.setAttribute('aria-label',label);
 if(glyph)b.append(icon(glyph));else b.textContent=label;b.onclick=action;return b
 }
 function mount(host,kind,get,media,expand,fold,conversion,settings){
 const radial=kind==='dock',root=node('section','dt '+(radial?'dt-wheel':'dt-panel'));
 root.hidden=true;root.dataset.shellNoDrag='';host.append(root);
 const native=window.__TAURI__,ac=new AbortController(),signal=ac.signal;
 let unlisteners=[],dead=false;
 let view='',seq=0,index=0,highlight='',busy=false,peek=false,timeout,noticeTimer,flashTimer,waiting,hover=false,peekingId=0;
 let downloads=null;
 let rows=[],confirm=false,selected=[],search='',filter='All';
 const current=()=>view==='merge'?'shelf':view;
 const disabled=k=>get()?.[k+'_enabled']===false;
 const stop=()=>{clearTimeout(timeout);clearTimeout(noticeTimer);clearTimeout(waiting);peekingId++;peek=false};
 function close(){downloads=null;stop();view='';seq++;root.hidden=true;if(radial)root.classList.remove('mh','mh-wheel');window.ShelfView?.cleanup?.(root);root.replaceChildren();delete host.dataset.tools;selected=[];highlight='';busy=false}
 function schedule(){
 clearTimeout(timeout);
 if(peek&&!hover&&!busy&&view==='shelf'&&!confirm&&!root.matches(':hover'))timeout=setTimeout(()=>{close();fold()},get().shelf_auto_close_ms||2500)
 }
 function interact(on){busy=on;schedule()}
 function flash(text){
 clearTimeout(flashTimer);root.querySelector('.dt-flash')?.remove();
 const toast=node('span','dt-flash',String(text));toast.role='status';root.append(toast);flashTimer=setTimeout(()=>toast.remove(),2200)
 }
 async function call(action,id){
 const k=current();
 if(!native?.core)return action==='list'?[]:null;
 return native.core.invoke(k+'_action',k==='clipboard'?{action,id:id||''}:{action,ids:Array.isArray(id)?id:id?[id]:[]})
 }
 async function act(action,id){
 interact(true);
 try{
 if(current()==='shelf'&&action==='remove'&&rows.some(r=>r.id===id&&r.managed)){
 confirm={id};render();schedule();return
 }
 const removed=await call(action,id);
 if(['dial','whatsapp','open_on_phone'].includes(action)){flash('Sent to Phone');return}
 if(action==='clean'){flash(ClipboardView.cleanFeedback(removed));return}
 action=action.replace(/^confirmed_/,'');
 if(action==='remove'&&Array.isArray(id))id=id[0];
 if(current()==='shelf')ShelfView.invalidate(action,id);
 if(action==='copy'||action==='drag'||action==='reveal'){if(action==='copy')flash('Copied');return}
 if(action==='merge'){selected=[];view='shelf'}
 confirm=false;await refresh();
 if(view==='shelf'&&['clear','keep_managed'].includes(action)&&rows.length&&rows.every(r=>!r.missing&&(r.pinned||r.bookmark))){confirm=true;render();schedule()}
 }catch(e){flash(e)}finally{interact(false)}
 }
 function back(){
 if(confirm){confirm=false;render();schedule();return}
 if(view==='merge'){selected=[];view=MediaWheel.parent(view);render();schedule();return}
 close()
 }
 function open(k,auto=false){
 if(k==='settings'){stop();settings();return}
 if(!['shelf','clipboard'].includes(k))return;
 if(!auto){stop();highlight='';peek=false}
 media.close();host.dispatchEvent(new CustomEvent('tools:opened',{detail:k}));
 downloads=null;view=k;rows=[];index=0;filter='All';search='';selected=[];confirm=false;
 if(radial)root.classList.add('mh','mh-wheel');host.dataset.tools=k;root.hidden=false;render();void refresh()
 }
 async function refresh(){
 if(!view)return;
 const ticket=++seq;
 if(disabled(current())){rows=[];render();return}
 try{const data=await call('list');if(ticket!==seq)return;rows=data||[];selected=selected.filter(id=>rows.some(r=>r.id===id&&!r.missing));render()}catch(e){flash(e)}
 }
 function picker(id){stop();view='merge';selected=id?[id]:[];index=0;render()}
 function patchSelection(){
 if(radial){render();return}
 const pages=new Map(selected.map((id,i)=>[id,i+1]));
 for(const tile of root.querySelectorAll('.dt-tile[data-id]')){
 const page=pages.get(tile.dataset.id),badge=tile.querySelector('.dt-number');
 tile.dataset.selected=String(!!page);tile.setAttribute('aria-pressed',String(!!page));
 if(!page)badge?.remove();
 else if(!badge)tile.append(node('b','dt-number',page));
 else if(badge.textContent!==String(page))badge.textContent=page;
 }
 const all=root.querySelector('.dt-select-all'),submit=root.querySelector('.dt-submit');
 for(const [b,label] of [[all,selected.length===filtered().length?'Deselect All':'Select All'],[submit,'Merge into PDF ('+selected.length+')']]){
 b.title=b.textContent=label;b.setAttribute('aria-label',label)
 }
 submit.disabled=selected.length<2
 }
 function toggle(id){selected=selected.includes(id)?selected.filter(v=>v!==id):[...selected,id];patchSelection()}
 function selectAll(){const items=filtered();selected=items.length===selected.length?[]:items.map(r=>r.id);patchSelection()}
 function page(delta){const n=MediaWheel.pages(filtered().length);index=(index+delta+n)%n;render()}
 const filtered=()=>view==='merge'?rows.filter(r=>(r.image||/\.pdf$/i.test(r.name))&&!r.missing):view==='shelf'?rows.filter(r=>filter==='All'||r.bookmark):rows.filter(r=>(filter==='All'||(filter==='Pinned'?r.pinned:r.kind===filter))&&r.name.toLowerCase().includes(search.toLowerCase()));
 function render(){
 if(!view)return;
 const scroll=root.querySelector('.dt-items')?.scrollTop||0;
 const focused=root.querySelector('input')===document.activeElement;
 window.ShelfView?.cleanup?.(root);
 const feedback=root.querySelector('.dt-flash');
 root.replaceChildren();if(feedback)root.append(feedback);root.dataset.view=view;root.dataset.quiet=String(document.documentElement.dataset.quiet==='true');
 const items=filtered();index=Math.min(index,MediaWheel.pages(items.length)-1);
 const ctx={node,icon,button,act,call,back,flash,root,items,rows,settings:get(),interact,picker,view,selected,toggle,index,render,
 selectAll,merge:()=>act('merge',selected),
 setFilter:v=>{filter=v;index=0;render()},filter,search,setSearch:v=>{search=v;render()}};
 if(radial){
 const devices=items.map(r=>({...r,icon:r.kind==='file'?'shelf':r.kind?'clipboard':r.image?'grid':'shelf',active:r.pinned||r.id===highlight||selected.includes(r.id)}));
 MediaWheel.wheel(root,{t:{},s:get(),output:true,devices,index,icon,back,button:(k,fn,label)=>button(label,fn),send:(_,id)=>view==='merge'?toggle(id):act('copy',id)});
 const hub=root.querySelector('.mh-hub');
 const center=hub.querySelector('button');center.classList.add('mh-back');
 if(!items.length)hub.querySelector('strong').textContent=disabled(current())?'Enable in Settings':'Empty '+view;
 if(view==='shelf'&&rows.some(x=>(x.image||/\.pdf$/i.test(x.name))&&!x.missing))hub.append(button('Merge PDF',()=>picker()));
 if(view==='merge')hub.append(button(selected.length===items.length?'Deselect All':'Select All',ctx.selectAll),button('Merge ('+selected.length+')',()=>selected.length>=2&&act('merge',selected)));
 root.querySelectorAll('.mh-sector').forEach((b,i)=>{
 const row=items[index*6+i];b.title=row.name+(view==='shelf'?(row.managed?' · Phone copy (managed)':' · Linked file'):'');
 if(view==='merge'&&selected.includes(row.id))b.querySelector('small').textContent=(selected.indexOf(row.id)+1)+' · '+row.name.slice(0,7);
 if(view==='shelf')ShelfView.draggable(b,row,ctx)
 });
 return
 }
 const header=node('div','dt-header');root.append(header);
 header.append(button('Back',back,'grid'));
 for(const [k,title,glyph] of [['media','Media','music'],['shelf','Shelf','shelf'],['clipboard','Clipboard','clipboard'],...(get()?.focus_enabled!==false?[['focus','Focus','focus']]:[]),...(get()?.phone_bridge_enabled!==false?[['phone','Phone','phone']]:[]),['settings','Settings','settings']]){
 const b=button(title,()=>host.dispatchEvent(new CustomEvent('tool-tab',{bubbles:true,detail:k})),glyph);b.dataset.active=String(current()===k);header.append(b)
 }
 const tabs=view==='shelf'&&get().shelf_show_downloads_tab!==false&&!confirm&&!disabled('shelf');
 if(!tabs)downloads=null;
 if(tabs)ShelfView.tabs(ctx,header,downloads,value=>{downloads=value;render()});
 else header.append(node('b','dt-caption',view==='merge'?'Merge PDF':view==='shelf'?'Shelf':'Clipboard'));
 if(disabled(current())){root.append(button('Enable '+view+' in Settings',settings));return}
 if(confirm&&view==='shelf'){
 const panel=node('div','dt-confirm');
 root.append(panel);
 if(confirm.id){
 const item=rows.find(r=>r.id===confirm.id);
 if(!item){back();return}
 panel.append(node('span','','Remove managed copy '+item.name+'?'),
 button('Save Copy…',async()=>{try{if(await call('save_copy',item.id)){back();flash('Copy saved')}}catch(e){flash(e)}}),
 button('Remove',()=>act('confirmed_remove',[item.id])),button('Cancel',back));return
 }
 const eligible=rows.filter(r=>r.missing||(!r.pinned&&!r.bookmark));
 const pinned=!eligible.length;
 const targets=pinned?rows:eligible;
 const ids=targets.filter(r=>r.managed).map(r=>r.id);
 panel.append(node('span','',pinned?rows.length+' pinned items kept':'Clear '+targets.length+' items'+(ids.length?' ('+ids.length+' managed phone copies)':'')+'?'));
 if(ids.length)panel.append(node('small','','Also removes '+ids.length+' phone copies'));
 panel.append(button(pinned?'Clear Including Pinned':'Clear All',()=>act(pinned?'confirmed_clear_all':'confirmed_clear',ids)));
 if(ids.length&&!pinned)panel.append(button('Keep Phone Copies',()=>act('keep_managed')));
 panel.append(button(pinned?'Done':'Cancel',back));return
 }
 if(confirm){
 const panel=node('div','dt-confirm');
 panel.append(node('span','','Clear '+view+'?'),button('Cancel',back),button(view==='shelf'?'Keep saved':'Keep pinned',()=>act('clear')),button('Clear all items',()=>act('clear_all')));root.append(panel);return
 }
 const list=node('div','dt-items'),foot=node('div','dt-foot');root.append(list,foot);
 if(downloads){ShelfView.downloads(ctx,list,foot,downloads);return}
 if(view!=='merge'&&rows.length)header.append(button('Clear All',()=>{confirm=true;render();schedule()}));
 if(view==='clipboard')ClipboardView.draw(ctx,list,foot);else {ShelfView.draw(ctx,list,foot,highlight);if(view==='merge')patchSelection()}
 if(!items.length)list.append(node('span','dt-empty',view==='shelf'?'Drop files on the Shelf target':view==='merge'?'No available images or PDFs':'No matches'));
 list.scrollTop=scroll;
 if(focused){const input=root.querySelector('input');input?.focus({preventScroll:true});input?.setSelectionRange(search.length,search.length)}
 }
 root.addEventListener('wheel',e=>{if(radial){e.preventDefault();page(Math.sign(e.deltaY))}else schedule()},{passive:false,signal});
 root.addEventListener('pointerenter',()=>{hover=true;schedule()},{signal});
 root.addEventListener('pointerleave',()=>{hover=false;schedule()},{signal});
 root.addEventListener('pointerdown',()=>{clearTimeout(timeout)},{signal});
 root.addEventListener('pointerup',schedule,{signal});
 root.addEventListener('focusin',()=>clearTimeout(timeout),{signal});
 root.addEventListener('focusout',schedule,{signal});
 window.addEventListener('keydown',e=>{if(view&&e.key==='Escape'){e.preventDefault();e.stopImmediatePropagation();back()}},{capture:true,signal});
 async function landed(payload){
 if(current()==='shelf')await refresh();
 if(!payload?.id||['download','downloads_tab'].includes(payload.origin)||!get()?.shelf_enabled||radial&&get().bar_enabled||!radial&&get().bar_enabled===false)return;
 if(payload.origin!=='dropped'&&get().shelf_auto_open_on_output===false)return;
 stop();const token=peekingId;
 const show=async()=>{
 if(token!==peekingId)return;
 if(busy||view==='merge'&&payload.origin!=='merged'||conversion()?.working){waiting=setTimeout(show,300);return}
 if(conversion()?.active)await conversion().close(true,true);
 if(token!==peekingId)return;
 await expand();if(token!==peekingId)return;
 highlight=payload.id;open('shelf',true);
 if(payload.picker){picker();selected=Array.from(new Set(payload.selection||[]));return}
 peek=payload.origin!=='dropped';
 if(peek&&!radial){
 const unit=n=>(n/1e6).toFixed(1)+' MB';
 const label=payload.origin[0].toUpperCase()+payload.origin.slice(1);
 const toast=node('div','dt-notice',label+' • '+(payload.before?unit(payload.before)+' → ':'')+unit(payload.bytes));
 host.append(toast);setTimeout(()=>toast.remove(),820)
 }
 schedule()
 };
 waiting=setTimeout(show,payload.origin==='dropped'?60:400)
 }
 if(native?.event){
 Promise.all([
 native.event.listen('shelf:changed',e=>landed(e.payload)),
 native.event.listen('clipboard:changed',()=>{if(view==='clipboard')void refresh()}),
 native.event.listen('shelf:error',e=>flash(e.payload))
 ]).then(fns=>{
 if(dead){for(const fn of fns){if(typeof fn==='function')fn()}}
 else unlisteners=fns
 });
 }
 function destroy(){
 if(dead)return;dead=true;
 ac.abort();close();clearTimeout(flashTimer);
 for(const fn of unlisteners.splice(0)){if(typeof fn==='function')fn()}
 root.remove();
 }
 return {open,close,back,refresh,destroy,get active(){return !!view},get hold(){return peek||busy||confirm||view==='merge'},hover(on){hover=on;schedule()}}
 }
 window.DesktopTools={mount}
})();
