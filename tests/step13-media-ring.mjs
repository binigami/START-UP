import assert from 'node:assert/strict';
import '../public/media/media-wheel.js';
const {fraction,pages,page,stamp,position}=globalThis.MediaWheel;
for(const [x,y,n] of [[0,-1,0],[1,0,.25],[0,1,.5],[-1,0,.75],[Math.sin(2*Math.PI),-1,0]]) assert.ok(Math.abs(fraction(x,y)-n)<1e-10);
for(const n of [0,1,6,7,12,13,40]){
 const rows=Array.from({length:n},(_,i)=>i);
 assert.equal(pages(n),Math.max(1,Math.ceil(n/6)));
 assert.deepEqual(Array.from({length:pages(n)},(_,i)=>page(rows,i)).flat(),rows);
}
assert.equal(stamp({duration_ms:225000},84000,true),'1:24 / -2:21');
assert.equal(stamp({duration_ms:3601000},0,false),'0:00 / 1:00:01');
assert.equal(stamp({duration_ms:0},0),'Live');
assert.equal(position({position_ms:500},1199,{pos:0,until:1200}),0);
assert.equal(position({position_ms:500},1200,{pos:0,until:1200}),500);
console.log('5 angles, 7 page sizes, 3 timestamps and 2 seek-lock cases passed');

for(const [view,parent] of Object.entries({media:'root',output:'media',shelf:'root',merge:'shelf',clipboard:'root',conversion:'root',compression:'conversion'}))assert.equal(MediaWheel.parent(view),parent);
assert.deepEqual(page([1,2,3,4,5,6,7,8],1),[7,8]);
console.log('7 Back destinations and overflow paging passed');
