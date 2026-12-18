# UI Files

The frontend/UI source from `Demo/` is organized here under `UI/`.

Chinese-language text in the interface and translations is preserved. HTML, CSS, and JavaScript comments have been removed from every file in this folder.

## Main application

- `index.html` - Main notch overlay markup.
- `island.css` - Main notch layout and state styles.
- `app.js` - Main UI state, rendering, lyrics, and notices.
- `main.js` - Start-up and notch input behavior.
- `features.js` - Pomodoro, water, to-dos, shelf, and system feature UI.
- `features2.js` - Additional settings and feature UI.
- `glass.js` / `notchglass.js` - Glass-effect UI behavior.
- `phone.js` - Phone-link UI.
- `mirror.js` - Phone mirror UI.
- `mirror.html` - Phone mirror markup.
- `icons.js` - Icon definitions.
- `i18n_cjk.js` - Chinese, Japanese, and Korean translations.
- `prefs.js` / `prefs_shared.js` - Preferences logic shared by UI pages.
- `reorder.js` - Reorder behavior.
- `satellite.js` - Satellite UI behavior.

## Settings

- `settings.html`
- `settings.css`
- `settings.js`
- `settings_schema.js`

## Documentation website

- `docs/index.html`
- `docs/en/`
- `docs/zh/`
- `docs/ja/`
- `docs/ko/`
- `docs/assets/`

## Shared website source

- `site_src/base.css`
- `site_src/tokens.css`
- `site_src/site.css`
- `site_src/site.js`
- `site_src/feedback.js`

## Animations

Motion in this UI runs through three mechanisms: CSS keyframes/transitions, the Web Animations API (`el.animate`), and `requestAnimationFrame` loops. All respect the user's animation-speed setting (`PREF.rate`, durations divided by rate), the entrance toggle (`PREF.entrance`), and `prefers-reduced-motion`.

### Motion system (`app.js`)

- `anim(el, keyframes, opts)` (app.js:375) — Web Animations wrapper. Defaults: `EASE_OUT` `cubic-bezier(0.22, 1, 0.36, 1)`, `fill: 'backwards'`. Skips when `REDUCED_MOTION`, `PREF.animOff`, or no `el.animate`.
- `SPRING = cubic-bezier(0.34, 1.56, 0.64, 1)` — overshoot spring used for control entrances.
- Keyframe presets: `RISE` (fade + 10px up), `POP` (scale 0.55 → 1), `FADE`.
- `enterEach(els, kf, delay, step)` — staggered entrance (each element offset by `step` ms); `enterAnim(layer)` sequences them per layer on switch, e.g. player: title/sub rise (190 + 55 ms/i, 500 ms), control buttons pop (230 + 40 ms, 560 ms spring), progress/times fade (380 + 40 ms, 420 ms).
- `fadeInLayer` — layer crossfade: 340 ms (from collapsed) or 420 ms (from expanded), `ease-out`.
- `staggerLyrics` (app.js:593) — double-rAF, then visible lyric lines slide in from 22 px right, 620 ms `EASE_OUT`, 260 ms start + 55 ms step.
- `expandWatch` (app.js:1937) — rAF frame-time monitor for the first 900 ms after expand; reports > 60 ms frames to `window.pywebview.api.ui_slow`.

### requestAnimationFrame loops

- Mini-lyric scroll smoothing (app.js:1781) — per-frame lerp toward target X (factor 0.12), updates edge-fade vars `--fl`/`--fr` for the mini lyric view; visualization bars share this loop.
- Water count-up (features.js:1146) — 800 ms cubic ease-out number tween to the water total; skipped under reduced motion.
- Satellite droplets in/out (satellite.js:474, 548) — rAF plan over `SAT_DROP_MS / rate` driving px/neck/goo-pad state for the satellite pill slide; skipped instantly when `PREF.animOff`.
- Notch glass lensing (notchglass.js:108, 141–146) — MutationObserver + rAF re-lens on content changes; a rAF follow loop keeps the displacement-map lens sized to the island while it expands/collapses (`LG.refresh` on width/height transitions).
- Pointer-follow glass highlight (glass.js:210) — rAF-throttled `pointermove` updates `--mx/--my` on `.lg` elements.
- Settings glass (settings.js:2151) — MutationObserver → rAF `applyGlass`, with a 1.5 s garbage-collect timeout.
- Page transitions (settings.js:2028) — new page children stagger in (WAAPI), old children fade out over `140 / rate()` ms with an up/down `translateY` slide.
- Tab-row flash (settings.js:1419) — 700 ms blue background fade-in via WAAPI when a settings tab is opened from outside.
- `--srcw` width measurement (features2.js:687) — one-shot rAF measuring the source button width into a CSS var.

### CSS keyframes — island (`island.css`)

| Keyframe | Line | What it animates | Timing / trigger |
|---|---|---|---|
| `colon` | 292 | clock `:` blink | 2 s infinite |
| `glow-off` | 378 | lyric word text-shadow fade on completion | 0.8 s ease-out, on `.completed` |
| `dotsIn` / `dotsBreathe` | 399–400 | mini "playing" dots enter + breathing scale | 0.38 s in, then 2.6 s scale (1 → 1.09) infinite |
| `drift` | 467 | ambient art background drift (translate + scale 1.05 → 1.18) | 16 s ease-in-out alternate infinite; paused unless music/lyrics playing |
| `charge-breathe` | 839 | battery ring opacity while charging | 2.2 s infinite |
| `modePulse` | 877 | Bluetooth mode button "busy" mic pulse | 0.7 s ease-in-out alternate infinite |
| `swBreath` | 1262 | software-switch icon breath while running | 1.8 s infinite |
| `bellRing` | 1300 | notification bell swing (±16/14/10/7 deg) | 1.1 s, 0.3 s delay, 2 iterations |
| `tkIn` | 1577 | timer picker slide up + fade | 0.28 s `var(--spring)`, on `.picking` |
| `holdRingIn` / `holdRingFill` / `holdRingOut` | 1723–1725 | long-press progress ring: scale-in, stroke fill, scale-out | 0.12 s in; fill over `var(--hold)`; 0.26 s out on `.done` |
| `spkMore` | 1729 | "more" hint bob + fade | 1.4 s infinite; disabled under `prefers-reduced-motion` |
| `reorderArm` | 1875 | reorder grab ring (inset box-shadow grow) | 0.21 s ease-out on `.reorder-arm` |
| `phPanelIn` / `phFadeIn` | 1926–1927 | phone cards slide 5 px + fade; lists fade | 0.26 s / 0.2–0.24 s on open |
| `ph-ring` | 1939 | incoming-call status text pulse | 1 s alternate infinite on `.ring` |
| `mc-shake` | 2003 | mic/cam icon shake while a call is ringing | 0.9 s infinite on `data-call-ring="1"` |

### CSS keyframes — settings (`settings.css`)

| Keyframe | Line | What it animates | Timing / trigger |
|---|---|---|---|
| `panel-in` | 44 | settings panel fade + settle | `0.55 s / var(--rate)` `var(--spring)`, 50 ms delay |
| `hit` | 134 | settings-row highlight flash | blue background fading to transparent |
| `rise` | 277 | demo art/meta pop-in | `0.6 s / var(--nrate)` spring-hard on `.demo.pop` |
| `ddIn` | 337 | dropdown panel drop | 0.16 s `var(--ease)` |
| `pop-in` | 402 | tooltip/popover pop | `0.3 s / var(--rate)` `var(--spring-hard)` |
| `cardflash` | 486 | settings-card attention flash (scale 0.94 → 1 + blue glow ring) | 0.9 s ease-out on `.pcard.flash` |

### CSS keyframes — other

- `pulse` (mirror.html:20) — mirror connection indicator dot: opacity 0.25 → 1, scale 0.8 → 1.1, infinite.

### Web Animations API effects (JS-driven, not keyframes)

- `LG.stretch(el, axis, ms)` (glass.js:225) — notch squash & stretch on open/close: scale to `.94 1.14` (y) or `1.16 .93` (x) at 42 % offset, then back; 520 ms default, `cubic-bezier(0.34, 1.3, 0.5, 1)`.
- Media-control backdrop blur (features2.js:1528–1532) — lyrics/artwork behind the list blur to `7px / 0.72` over 220 ms, un-blur 200 ms on close.
- Media-control list open/close (features2.js:1542, 1558) — close: fade + up 8 px + scale to 0.96 in 180 ms; open: reverse over 220 ms `cubic-bezier(0.2, 0.9, 0.3, 1.1)`.

### Docs website (`docs/` + `site_src/`, same keyframes in both)

Scroll-driven CSS (gated by `@supports (animation-timeline: view())` and `prefers-reduced-motion: no-preference`), plus rAF-throttled scroll sequences in `site.js:57`.

| Keyframe | Element | What it does |
|---|---|---|
| `rise` (site.css:274) | `.rise` | element rises into view (7 svh up + 0.95 scale) on `view()` entry 4–70 % |
| `fx-zoom` / `fx-out` / `fx-in` (341–344) | hero `.bg`, `__a`, `__b` | slow 1 → 1.1 zoom across the hero `view-timeline`; panel A slides out / panel B in over a fixed cover range |
| `word-on` (344) | `.lyrics .words span` | lyric words light up one by one (0.16 → 1 opacity) as the section scrolls (per-word `animation-range` 27 → 66 %) |
| `kf-ph-0…2` (358–362) | `.phone__cap` panels | phone demo panels slide/swap over the `--ph` timeline |
| `kf-pg-0…4` / `kf-rail-0…4` (393–411) | chapter `.pg` pages + `.rail` list | book "flip" through pages with synced rail highlights over the `--ch` timeline |
| `wipe-clip` / `wipe-bar` (421–422) | `.compare` before/after | clip-path wipe reveal with a tracking bar, 32–68 % of the `--cp` timeline |
| `gl-img-1/2` (433–437) | glass demo images | sequential image swaps in the glass effect demo |
| `lg-in` (445) | dock legend + items | legend items rise in staggered over the `--dk` timeline |

