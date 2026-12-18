/* ========================================================
   Start Up Notch — hover state machine + premium spring motion.
   Collapsed "idle" pill; hover expands to the panel; leave
   collapses after a calm delay. The Rust side resizes the
   OS window to match via the `notch_state` command.
   ======================================================== */

const STATES = {
  idle:     { w: 150, h: 32,  e: 10 },
  expanded: { w: 420, h: 140, e: 22 },
};

const SPRING   = 'cubic-bezier(0.34, 1.56, 0.64, 1)';
const EASE_OUT = 'cubic-bezier(0.22, 1, 0.36, 1)';
const RISE = [
  { opacity: 0, translate: '0 10px' },
  { opacity: 1, translate: '0 0' },
];

// Leave the notch for this long before it folds back (the reference notch uses 850ms).
const COLLAPSE_DELAY = 850;

const island = document.getElementById('island');
const lExp = island.querySelector('.l-exp');
const $ = (sel, root = island) => root.querySelector(sel);
const $$ = (sel, root = island) => Array.from(root.querySelectorAll(sel));

let isExpanded = false;
let collapseTimer = null;
let shrinkTimer = null;
let catAnim = null;

/* Sleeping cat (Lottie) shown centered in the collapsed pill. */
function initCat() {
  const el = document.getElementById('cat');
  if (!el || !window.lottie) return;
  catAnim = window.lottie.loadAnimation({
    container: el,
    renderer: 'svg',
    loop: true,
    autoplay: true,
    path: 'cat_sleeping.json',
  });
}

/* ------------------------------------------------------------------ */
/* Tauri bridge: ask Rust to resize + recenter the transparent window.
   In v2 the IPC bridge is __TAURI_INTERNALS__ (plain static frontend).
   No-op when opened in a plain browser (the UI still animates).       */
const invoke =
  (window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.invoke) ||
  (window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke) ||
  null;

function notchState(state) {
  if (invoke) invoke('notch_state', { state }).catch(() => {});
}

/* Web Animations entrance, matching the reference `anim()`/`enterEach`. */
function anim(el, keyframes, opts) {
  if (!el || !el.animate) return;
  try {
    el.animate(keyframes, Object.assign({ easing: EASE_OUT, fill: 'backwards' }, opts));
  } catch (e) { /* animation not critical */ }
}
function enterEach(els, keyframes, delay, step, opts) {
  Array.from(els).forEach((el, i) => anim(el, keyframes, Object.assign({ delay: delay + i * step }, opts)));
}

/* ------------------------------------------------------------------ */
/* Expand / collapse                                                   */
function expand() {
  clearTimeout(collapseTimer);
  clearTimeout(shrinkTimer);
  if (isExpanded) return;
  isExpanded = true;

  // Grow the window immediately (extra area is transparent) so the panel is never clipped.
  island.dataset.s = 'expanded';
  notchState('expanded');

  // The cat only shows while collapsed; pause it so it isn't rendered off-screen.
  if (catAnim) catAnim.pause();

  // Stagger the expanded content in with a spring, like the reference player entrance.
  enterEach($$('.hh, .mm, .bdate', lExp), RISE, 230, 40, { duration: 560, easing: SPRING });
  anim($('.hint', lExp), [{ opacity: 0 }, { opacity: 1 }], { delay: 340, duration: 500, easing: EASE_OUT });
}

function collapse() {
  if (!isExpanded) return;
  clearTimeout(collapseTimer);
  collapseTimer = setTimeout(doCollapse, COLLAPSE_DELAY);
}

function doCollapse() {
  isExpanded = false;
  island.dataset.s = 'idle';
  // The cat fades back in with the .l-idle layer; resume its loop now.
  if (catAnim) catAnim.play();
  // Shrink the SetWindowRgn only after the 620ms CSS spring finishes settling,
  // so neither the ears nor shadow are ever clipped mid-collapse.
  shrinkTimer = setTimeout(() => notchState('idle'), 780);
}

island.addEventListener('mouseenter', expand);
island.addEventListener('mouseleave', collapse);

/* ------------------------------------------------------------------ */
/* Live clock                                                          */
function tick() {
  const now = new Date();
  let h = now.getHours();
  const mer = h >= 12 ? 'PM' : 'AM';
  h = h % 12 || 12;
  const m = String(now.getMinutes()).padStart(2, '0');
  const date = now.toLocaleDateString(undefined, { weekday: 'short', month: 'short', day: 'numeric' });

  $$('.l-exp .hh').forEach((el) => (el.textContent = String(h)));
  $$('.l-exp .mm').forEach((el) => (el.textContent = m));
  $$('.l-exp .mer').forEach((el) => (el.textContent = mer));
  const bd = $('.bdate');
  if (bd) bd.textContent = date;
}
tick();
setInterval(tick, 1000);

/* ------------------------------------------------------------------ */
/* Boot: start the cat, then sync the window to the idle box.          */
initCat();
notchState('idle');
