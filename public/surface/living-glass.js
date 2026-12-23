/* Shared lightweight pointer-tracking spotlight (--mx, --my) and one-shot rim sweep helper. */
(() => {
  'use strict';
  const SELECTOR =
    '.sb9-slot, .cv-primary-card, .cv-primary-zone .cv-target, .dt-media-tile, .dt-media-grid .dt-item, .dt-media-grid .dt-tile, .ph-card, .ph-notif-item, .ph-btn';
  const prefers = matchMedia('(prefers-reduced-motion: reduce)');
  const ac = new AbortController();
  const signal = ac.signal;
  let sheenTimer = null;
  let sheenRaf1 = 0;
  let sheenRaf2 = 0;
  let moveRaf = 0;
  let lastPointer = null;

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
      lastPointer = { target, x: e.clientX, y: e.clientY };
      if (moveRaf) return;
      moveRaf = requestAnimationFrame(() => {
        moveRaf = 0;
        const p = lastPointer;
        lastPointer = null;
        if (!p || !p.target.isConnected) return;
        const rect = p.target.getBoundingClientRect();
        if (!rect.width || !rect.height) return;
        const x = Math.max(0, Math.min(rect.width, p.x - rect.left));
        const y = Math.max(0, Math.min(rect.height, p.y - rect.top));
        p.target.style.setProperty('--mx', x.toFixed(1) + 'px');
        p.target.style.setProperty('--my', y.toFixed(1) + 'px');
      });
    },
    { passive: true, signal }
  );

  function sweep(island) {
    if (!island || isQuiet() || document.hidden || island.dataset.barSpeed === 'instant') return;
    const sheen = island.querySelector('.bar-sheen');
    if (!sheen) return;
    clearTimeout(sheenTimer);
    cancelAnimationFrame(sheenRaf1);
    cancelAnimationFrame(sheenRaf2);
    delete sheen.dataset.sheen;
    sheenRaf1 = requestAnimationFrame(() => {
      sheenRaf1 = 0;
      sheenRaf2 = requestAnimationFrame(() => {
        sheenRaf2 = 0;
        if (!sheen.isConnected || isQuiet() || document.hidden) return;
        sheen.dataset.sheen = 'go';
        sheenTimer = setTimeout(() => {
          delete sheen.dataset.sheen;
          sheenTimer = null;
        }, 760);
      });
    });
  }

  addEventListener(
    'pagehide',
    () => {
      ac.abort();
      clearTimeout(sheenTimer);
      cancelAnimationFrame(sheenRaf1);
      cancelAnimationFrame(sheenRaf2);
      cancelAnimationFrame(moveRaf);
      sheenTimer = null;
    },
    { once: true }
  );

  window.LivingGlass = Object.freeze({ sweep });
})();
