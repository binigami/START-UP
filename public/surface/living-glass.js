/* Shared lightweight pointer-tracking spotlight (--mx, --my) and one-shot rim sweep helper. */
(() => {
  'use strict';
  const SELECTOR =
    '.sb9-slot, .cv-primary-card, .cv-primary-zone .cv-target, .dt-media-tile, .dt-media-grid .dt-item, .dt-media-grid .dt-tile, .ph-card, .ph-notif-item, .ph-btn';
  const prefers = matchMedia('(prefers-reduced-motion: reduce)');
  const ac = new AbortController();
  const signal = ac.signal;
  let sheenTimer = null;

  const isQuiet = () => {
    const mode = document.documentElement.dataset.motionMode;
    return (
      document.documentElement.dataset.quiet === 'true' ||
      document.documentElement.dataset.coreReduced === 'true' ||
      (mode !== 'off' && prefers.matches)
    );
  };

  document.addEventListener(
    'pointermove',
    e => {
      if (isQuiet() || document.hidden) return;
      const target = e.target?.closest?.(SELECTOR);
      if (!target) return;
      const rect = target.getBoundingClientRect();
      if (!rect.width || !rect.height) return;
      const x = Math.max(0, Math.min(rect.width, e.clientX - rect.left));
      const y = Math.max(0, Math.min(rect.height, e.clientY - rect.top));
      target.style.setProperty('--mx', x.toFixed(1) + 'px');
      target.style.setProperty('--my', y.toFixed(1) + 'px');
    },
    { passive: true, signal }
  );

  function sweep(island) {
    if (!island || isQuiet() || document.hidden || island.dataset.barSpeed === 'instant') return;
    const sheen = island.querySelector('.bar-sheen');
    if (!sheen) return;
    clearTimeout(sheenTimer);
    delete sheen.dataset.sheen;
    void sheen.offsetWidth;
    sheen.dataset.sheen = 'go';
    sheenTimer = setTimeout(() => {
      delete sheen.dataset.sheen;
      sheenTimer = null;
    }, 760);
  }

  addEventListener(
    'pagehide',
    () => {
      ac.abort();
      clearTimeout(sheenTimer);
      sheenTimer = null;
    },
    { once: true }
  );

  window.LivingGlass = Object.freeze({ sweep });
})();
