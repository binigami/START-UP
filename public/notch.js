/* ========================================================
   Start Up Notch — hover state machine + premium spring motion.
   Collapsed "idle" pill; hover expands to the panel; leave
   collapses after a calm delay. Windows tracks the pointer independently;
   the transparent OS window and its alpha surface stay fixed.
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
/* Browser previews and non-Windows builds keep ordinary DOM hover. Windows
   supplies ordered edges even while the native window is passing input through. */
function useDomHover() {
  island.addEventListener('mouseenter', expand);
  island.addEventListener('mouseleave', collapse);
  if (island.matches(':hover')) expand();
}

async function connectHover() {
  const core = window.__TAURI__?.core;
  if (!core?.Channel) {
    console.warn(window.__TAURI_INTERNALS__
      ? '[notch] Tauri hover channel unavailable; using DOM hover.'
      : '[notch] Browser preview: no Tauri bridge; using DOM hover.');
    useDomHover();
    return;
  }

  try {
    const edges = new core.Channel();
    edges.onmessage = edge => {
      if (edge === 'enter') expand();
      else if (edge === 'leave') collapse();
      else if (edge === 'hidden') {
        clearTimeout(collapseTimer);
        if (isExpanded) doCollapse();
      }
    };
    const session = await core.invoke('notch_connect', { edges });
    if (session === null) { useDomHover(); return; } // Non-Windows.

    // No animation replica: sample the actual CSS spring (including reversals).
    // ResizeObserver is dormant at rest. Coalesce during motion, trailing sample included.
    let pending = null, seq = 0, last = '';
    function report() {
      pending = null;
      const { width: w, height: h } = island.getBoundingClientRect();
      const style = getComputedStyle(island);
      const e = parseFloat(style.getPropertyValue('--e'));
      const r = parseFloat(style.borderBottomLeftRadius);
      if (!w || !h) return; // A hidden WebView may have no layout.
      const key = [w, h, e, r].join('/');
      if (key === last) return;
      last = key;
      core.invoke('notch_shape', { session, seq: ++seq, shape: { w, h, e, r } })
        .catch(error => { last = ''; console.warn('[notch] Rust notch_shape failed:', error); });
    }
    const observer = new ResizeObserver(() => {
      if (pending === null) pending = setTimeout(report, 40);
    });
    observer.observe(island);
    report();
  } catch (error) {
    console.warn('[notch] Rust notch_connect failed; using DOM hover:', error);
    useDomHover();
  }
}

/* Web Animations entrance, matching the reference `anim()`/`enterEach`. */
function anim(el, keyframes, opts) {
  if (!el || !el.animate) return;
  try {
    el.animate(keyframes, Object.assign({ easing: EASE_OUT, fill: 'backwards' }, opts));
  } catch (error) { console.warn('[notch] Optional entrance animation failed:', error); }
}
function enterEach(els, keyframes, delay, step, opts) {
  Array.from(els).forEach((el, i) => anim(el, keyframes, Object.assign({ delay: delay + i * step }, opts)));
}

/* ------------------------------------------------------------------ */
/* Expand / collapse                                                   */
function expand() {
  clearTimeout(collapseTimer);
  if (isExpanded) return;
  isExpanded = true;

  island.dataset.s = 'expanded';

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
}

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
/* Boot: start the cat and register the hover source.                 */
initCat();
connectHover();
