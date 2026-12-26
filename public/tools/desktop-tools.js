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
 let unlisteners=[],dead=false,privacyReady=!native?.core?.invoke,privacyRevision=0;
 let view='',seq=0,index=0,highlight='',busy=false,peek=false,timeout,noticeTimer,flashTimer,waiting,hover=false,peekingId=0;
 let downloads=null,copyUntil=0,copyTimer=null;
 let rows=[],confirm=false,selected=[],search='',filter='All',pendingScroll=null;
 const privateView=()=>!privacyReady||document.documentElement.classList.contains('share-safe');
 const clipMode=()=>window.ClipboardView.mode();
 const current=()=>view==='merge'?'shelf':view;
 const disabled=k=>get()?.[k+'_enabled']===false;
 const stop=()=>{clearTimeout(timeout);clearTimeout(noticeTimer);clearTimeout(waiting);peekingId++;peek=false};
 function close(){downloads=null;copyUntil=0;clearTimeout(copyTimer);stop();view='';seq++;pendingScroll=null;rows=[];search='';root.hidden=true;if(radial)root.classList.remove('mh','mh-wheel');window.ShelfView?.cleanup?.(root);root.replaceChildren();delete host.dataset.tools;selected=[];highlight='';busy=false}
 function schedule(){
 clearTimeout(timeout);
 if(peek&&!hover&&!busy&&view==='shelf'&&!confirm&&!root.matches(':hover'))timeout=setTimeout(()=>{close();fold()},get().shelf_auto_close_ms||2500)
 }
 function interact(on){busy=on;schedule()}
 function flash(text){
 if(privateView())return;
 clearTimeout(flashTimer);root.querySelector('.dt-flash')?.remove();
 const toast=node('span','dt-flash',String(text));toast.role='status';root.append(toast);flashTimer=setTimeout(()=>toast.remove(),2200)
 }
 async function call(action,id){
 const k=current();
 if(privateView())return action==='list'?[]:Promise.reject('Hidden in Screen-Share Safe Mode');
 if(action==='start_drag')return native?.core?.invoke('clipboard_start_drag',{id});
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
 if(action==='copy'||action==='drag'||action==='start_drag'||action==='reveal'){
 if(action==='copy'){
   flash('Copied');copyUntil=performance.now()+1100;clearTimeout(copyTimer);
   copyTimer=setTimeout(()=>{copyUntil=0;host.dispatchEvent(new Event('tools:copy-settled'))},1100);
 }
 return
 }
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
 function open(k,auto=false,remember=null){
 if(k==='settings'){stop();settings();return}
 if(!['shelf','clipboard'].includes(k))return;
 if(!auto){stop();highlight='';peek=false}
 media.close();host.dispatchEvent(new CustomEvent('tools:opened',{detail:k}));
 downloads=null;view=k;rows=[];index=0;filter=remember?.filter||'All';search=remember?.search||'';pendingScroll=remember?.scroll||null;selected=[];confirm=false;
 if(radial)root.classList.add('mh','mh-wheel');host.dataset.tools=k;root.hidden=false;render();void refresh()
 }
 async function refresh(){
 if(!view)return;
 const ticket=++seq;
 if(privateView()||disabled(current())){rows=[];render();return}
 try{const data=await call('list');if(ticket!==seq||dead||privateView())return;rows=Array.isArray(data)?data:[];selected=selected.filter(id=>rows.some(r=>r.id===id&&!r.missing));render()}catch(e){if(ticket===seq)flash(e)}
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
 const previousList=root.querySelector('.dt-items');
 const scroll={top:previousList?.scrollTop||0,left:previousList?.scrollLeft||0};
 const focused=document.activeElement;
 const focusKey=root.contains(focused)?{id:focused.closest('[data-id]')?.dataset.id,action:focused.dataset.action||focused.getAttribute('aria-label'),search:focused.matches('.dt-search'),start:focused.selectionStart,end:focused.selectionEnd,direction:focused.selectionDirection}:null;
 window.ShelfView?.cleanup?.(root);
 const feedback=root.querySelector('.dt-flash');
 root.replaceChildren();if(feedback)root.append(feedback);root.dataset.view=view;root.dataset.quiet=String(document.documentElement.dataset.quiet==='true');
 if(privateView()){
   root.classList.remove('mh','mh-wheel');
   root.append(button('Back',back,'grid'),node('p','dt-privacy','Hidden in Screen-Share Safe Mode'));
   return;
 }
 if(radial)root.classList.add('mh','mh-wheel');
 const items=filtered();index=Math.min(index,MediaWheel.pages(items.length)-1);
 const ctx={node,icon,button,act,call,back,flash,root,items,rows,settings:get(),interact,picker,view,selected,toggle,index,render,
 selectAll,merge:()=>act('merge',selected),
 setFilter:v=>{filter=v;index=0;render()},filter,search,setSearch:v=>{search=v;render()},clipMode:clipMode(),setClipMode:v=>{window.ClipboardView.setMode(v);render()}};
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
 if(view==='clipboard')header.append(window.ClipboardView.switcher(ctx));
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
  const restore=pendingScroll&&items.length?pendingScroll:scroll;
 list.scrollTop=restore.top;list.scrollLeft=restore.left;
 if(pendingScroll&&items.length)pendingScroll=null;
 if(focusKey){
   const next=focusKey.search?root.querySelector('.dt-search'):[...root.querySelectorAll('button')].find(b=>(b.dataset.action||b.getAttribute('aria-label'))===focusKey.action&&b.closest('[data-id]')?.dataset.id===focusKey.id);
   next?.focus({preventScroll:true});
   if(focusKey.search&&next&&focusKey.start!=null)next.setSelectionRange(focusKey.start,focusKey.end,focusKey.direction||'none');
 }
 }
 root.addEventListener('wheel',e=>{if(radial){e.preventDefault();if(!privateView())page(Math.sign(e.deltaY))}else {
   const list=e.target.closest('.dt-items.dt-large-icons');
   if(list&&Math.abs(e.deltaY)>Math.abs(e.deltaX)){e.preventDefault();list.scrollLeft+=e.deltaY}
   schedule();
 }},{passive:false,signal});
 root.addEventListener('pointerenter',()=>{hover=true;schedule()},{signal});
 root.addEventListener('pointerleave',()=>{hover=false;schedule()},{signal});
 root.addEventListener('pointerdown',()=>{clearTimeout(timeout)},{signal});
 root.addEventListener('pointerup',schedule,{signal});
 root.addEventListener('focusin',()=>clearTimeout(timeout),{signal});
 root.addEventListener('focusout',schedule,{signal});
 window.addEventListener('keydown',e=>{if(view&&e.key==='Escape'){e.preventDefault();e.stopImmediatePropagation();back()}},{capture:true,signal});
 async function landed(payload){
 if(privateView())return;
 if(current()==='shelf')await refresh();
 if(!payload?.id||['download','downloads_tab'].includes(payload.origin)||!get()?.shelf_enabled||radial&&get().bar_enabled||!radial&&get().bar_enabled===false)return;
 if(payload.origin!=='dropped'&&get().shelf_auto_open_on_output===false)return;
 stop();const token=peekingId;
 const show=async()=>{
 if(token!==peekingId||privateView())return;
 if(busy||view==='merge'&&payload.origin!=='merged'||conversion()?.working){waiting=setTimeout(show,300);return}
 if(conversion()?.active)await conversion().close(true,true);
 if(token!==peekingId||privateView())return;
 await expand();if(token!==peekingId||privateView())return;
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
 function clearPrivate(){
   seq++;rows=[];selected=[];search='';confirm=false;downloads=null;pendingScroll=null;stop();
   root.querySelector('.dt-flash')?.remove();
   render();
 }
 function privacy(on){
   if(dead)return;
   privacyReady=true;
   const active=on===true;
   const changed=document.documentElement.classList.contains('share-safe')!==active;
   document.documentElement.classList.toggle('share-safe',active);
   if(active){clearPrivate();if(changed)document.dispatchEvent(new Event('privacy-clear'))}
   else if(view){render();void refresh()}
   document.dispatchEvent(new CustomEvent('privacy-state',{detail:active}));
 }
 document.addEventListener('privacy-clear',clearPrivate,{signal});
 if(native?.event?.listen){
   // Each successful subscription owns its cleanup independently; a failed
   // sibling may not discard unlisteners from successful registrations.
   function listen(name,fn){return Promise.resolve().then(()=>native.event.listen(name,e=>{if(!dead)fn(e)})).then(off=>{if(dead){off?.();return false}unlisteners.push(off);return true}).catch(()=>false)}
   void listen('shelf:changed',e=>landed(e.payload));
   void listen('clipboard:changed',()=>{if(view==='clipboard')void refresh()});
   void listen('shelf:error',e=>flash(e.payload));
   void listen('privacy:changed',e=>{privacyRevision++;privacy(e.payload)}).then(async subscribed=>{
     if(!subscribed)return;
     const rev=privacyRevision;
     try{const value=await native.core.invoke('safe_mode',{});if(rev===privacyRevision)privacy(value)}catch{/* fail closed until a privacy event succeeds */}
   });
 } else if(native?.core?.invoke){
   // A native window without event support cannot safely display private data.
   privacyReady=false;
 }
 function remember(){
   const list=root.querySelector('.dt-items');
   if(privateView()||!view)return null;
   return {tab:current(),filter,search,scroll:{top:list?.scrollTop||0,left:list?.scrollLeft||0}};
 }
 function destroy(){
 if(dead)return;dead=true;
 ac.abort();close();clearTimeout(flashTimer);
 for(const fn of unlisteners.splice(0)){if(typeof fn==='function')fn()}
 root.remove();
 }
 return {open,close,back,refresh,destroy,remember,get tab(){return current()},get active(){return !!view},get copyHold(){return busy||copyUntil>performance.now()},get hold(){return peek||busy||copyUntil>performance.now()||confirm||view==='merge'},hover(on){hover=on;schedule()}}
 }
 window.DesktopTools={mount}
})();
