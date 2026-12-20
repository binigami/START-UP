(()=>{
 const parent=view=>({output:'media',media:'root',shelf:'root',clipboard:'root',merge:'shelf',conversion:'root',compression:'conversion'})[view]||'root';
 const fraction=(x,y)=>(Math.atan2(x,-y)/(2*Math.PI)+1)%1;
 const pages=n=>Math.max(1,Math.ceil(n/6));
 const page=(rows,i)=>rows.slice(i*6,i*6+6);
 const time=ms=>{let n=Math.max(0,Math.floor(ms/1000)),h=Math.floor(n/3600),m=Math.floor(n/60)%60,p=v=>String(v).padStart(2,'0');return (h?h+':'+p(m):m)+':'+p(n%60)};
 const position=(track,now,lock)=>Math.min(track.duration_ms||Infinity,Math.max(0,lock&&now<lock.until?lock.pos:track.position_ms+(track.playing&&track.last_updated_ms?Math.max(0,now-track.last_updated_ms)*(track.playback_rate??1):0)));
 const stamp=(t,n,remaining)=>!t.duration_ms?'Live':time(n)+' / '+(remaining?'-'+time(t.duration_ms-n):time(t.duration_ms));
 const polar=(a,r)=>[150+r*Math.sin(a),150-r*Math.cos(a)];
 function wheel(root,c){
 const {t,s,output,devices,index,button,icon,art,back,send,progress}=c;
 const list=output?page(devices,index):['prev','play','next','loop','down','up','output'];
 const face=document.createElement('div');face.className='mh-face';root.append(face);
 const hub=document.createElement('div');hub.className='mh-hub';face.append(hub);
 const n=output?Math.max(2,list.length):list.length;
 list.forEach((row,i)=>{
 const a=i*2*Math.PI/n,d=Math.PI/n-.009;
 const points=[];
 for(let j=0;j<=32;j++)points.push(polar(a-d+2*d*j/32,149));
 for(let j=32;j>=0;j--)points.push(polar(a-d+2*d*j/32,84));
 const b=output?button('switch',()=>send('switch',row.id),row.name):button(row);
 if(output){b.replaceChildren(icon(row.icon));b.dataset.on=String(row.active)}
 const content=document.createElement('span');content.append(...b.childNodes);
 const label=document.createElement('small');label.textContent=output?Array.from(row.name).slice(0,11).join(''):b.title;content.append(label);
 const [x,y]=polar(a,115);content.style.left=x/3+'%';content.style.top=y/3+'%';
 b.style.clipPath='polygon('+points.map(([x,y])=>x/3+'% '+y/3+'%').join(',')+')';
 b.classList.add('mh-sector');b.append(content);face.append(b);
 });
 if(output){
 const title=document.createElement('strong');title.textContent=devices.length?'Page '+(index+1)+' / '+pages(devices.length):'No outputs';hub.append(title);
 }else{
 if(s.media_dock_center_mode!=='time_and_title')hub.append(art());
 else{const name=document.createElement('strong');name.dir='auto';name.textContent=t.title;hub.append(name)}
 const clock=document.createElement('span');clock.className='mh-time';clock.hidden=s.media_dock_center_mode==='art_only';hub.append(clock);
 face.append(progress(true));
 }
 if(output||c.preview!==true)hub.append(button('back',back,'‹ Back'));
 }
 globalThis.MediaWheel={parent,fraction,pages,page,time,position,stamp,wheel};
})();
