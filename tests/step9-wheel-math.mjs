// No DOM, dependencies or native window. Exercise the exact functions used by both renderers.
import assert from 'node:assert/strict';
import test from 'node:test';
globalThis.window = {};
await import('../public/menus/wheel-menu.js');
const { radius, zone } = window.StartupWheel;
test('desktop and specimen radii match the native presets and validated custom limits', () => {
  assert.deepEqual(['small','medium','large'].map(wheel_size_preset => radius({wheel_size_preset})), [108,136,166]);
  assert.deepEqual([0,123,Infinity,999].map(wheel_radius => radius({wheel_size_preset:'custom',wheel_radius})), [92,123,136,190]);
});
for (const n of [4,6,8]) {
  test(`${n} even full-width wedges: centers, both sides of every ornamental gap, dead zone and exterior`, () => {
    const point = (angle, r) => [Math.sin(angle)*r, -Math.cos(angle)*r];
    for (const shape of ['circle','squircle','segmented_ring']) {
      for (let i=0; i<n; i++) {
        const centre = Math.PI * 2 * i / n, boundary = centre + Math.PI / n;
        assert.equal(zone(...point(centre,90),136,46,n,shape), i);
        assert.equal(zone(...point(boundary-.0001,90),136,46,n,shape), i);
        assert.equal(zone(...point(boundary+.0001,90),136,46,n,shape), (i+1)%n);
      }
      assert.equal(zone(0,46,136,46,n,shape), -1);
      assert.equal(zone(0,136,136,46,n,shape), n/2);
      assert.equal(zone(0,136.001,136,46,n,shape), -2);
      assert.equal(zone(136,136,136,46,n,shape), -2);
    }
  });
}
test('L4 corners (but not bounding box corners) count only on squircle', () => {
  assert.equal(zone(80,80,100,30,8,'squircle'),3);
  assert.equal(zone(80,80,100,30,8,'circle'),-2);
  assert.equal(zone(90,90,100,30,8,'squircle'),-2);
  assert.equal(zone(0,0,0,0,8,'circle'),-2);
});
