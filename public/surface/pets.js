/* A single, DOM-only sprite player for the desktop shells and React Settings.
   Inputs select from built-in art; no user markup, assets, remote fonts or shaders. */
(() => {
  "use strict";
  const NS = "http://www.w3.org/2000/svg";
  const types = ["cat", "dog", "fox", "bunny", "bot"];
  const poses = ["auto", "sleep", "walk", "sit", "eat"];
  const live = new WeakMap();
  const reduced = window.matchMedia("(prefers-reduced-motion: reduce)");
  // All windows resolve the same wall-clock phase, even after hide/show or remount.
  const cycle = [["sleep", 17000], ["sit", 14000], ["walk", 16000], ["eat", 13000]];
  const period = cycle.reduce((ms, [,duration]) => ms + duration, 0);
  let playerReady;
  function loadPlayer() {
    if (window.lottie) return Promise.resolve(window.lottie);
    return playerReady ??= new Promise((resolve,reject)=>{
      const script=document.createElement("script");
      script.src="./vendor/lottie.min.js";
      script.onload=()=>resolve(window.lottie);
      script.onerror=()=>{playerReady=null;reject(new Error("Local player unavailable"));};
      document.head.append(script);
    });
  }
  function svg(tag, attrs = {}, children = []) {
    const el = document.createElementNS(NS, tag);
    for (const [key, value] of Object.entries(attrs)) el.setAttribute(key, value);
    el.append(...children); return el;
  }
  const path = (cls,d) => svg("path",{class:cls,d});
  const group = (cls, children) => svg("g",{class:cls},children);
  const oval = (cls,cx,cy,rx,ry) => svg("ellipse",{class:cls,cx,cy,rx,ry});
  const div = cls => {const d = document.createElement("div"); d.className = cls; return d;};
  // Three-quarter silhouettes, looking right. Features are drawn at their final size,
  // so ears, snouts, paws and a tiny tagged collar still read at ~25 logical pixels.
  function tail(type) {
    if (type === "fox") return group("sp-tail",[
      path("sp-fur sp-out","M21 25C15 29 6 27 4 22Q2 18 5 12Q7 16 12 17Q18 18 22 23Z"),
      path("sp-cream","M5 12Q7 16 11.8 17L10 20L7.2 19.5L6.5 22.4Q2.3 18.7 5 12Z"),
    ]);
    if (type === "bunny") return group("sp-tail",[
      path("sp-cream sp-out","M15 26Q9 28 8 24Q5.5 21 9 19Q10 16.8 13 19Q17 19 16.4 23Z"),
    ]);
    if (type === "dog") return group("sp-tail",[
      path("sp-shade sp-out","M21 25Q15 25 10 21Q6 17.5 7 14Q8 12.5 10 15Q13 19.7 20 19.7Z"),
    ]);
    return group("sp-tail",[
      path("sp-fur sp-out","M21 26C13 29 5 25 5 20Q4 15 7 14Q9 14 9 17Q7 23 18 22Z"),
      path("sp-stripe","M5.1 18.8L8.9 19.5M7.4 24.1L10.1 22.1"),
    ]);
  }
  function ears(type) {
    if (type === "dog") return [
      path("sp-shade sp-out","M26 10Q20 8.7 19.3 14.3L20 20.2Q21.1 23 24.5 19.2L28.4 12Z"),
      path("sp-shade sp-out","M36.6 9.3Q41.3 7.7 43.3 11.4L44 16.7Q43.5 18.5 41.1 16.6L37.6 12Z"),
    ];
    if (type === "bunny") return [
      path("sp-fur sp-out","M26 13Q20.9 5.4 22.7 2.6Q24.7 .5 27.2 5.1L30 12Z"),
      path("sp-fur sp-out","M31.9 11.5Q32.7 2.7 35.4 1.5Q39.5 1.2 36.2 9.4L35.2 12Z"),
      path("sp-ear","M26.6 10Q23.2 5.9 23.7 3.8Q25 3.5 26.5 6.7Z M33.4 9.5Q34 4.1 35.7 3.4Q36.6 3.8 34.7 8.9Z"),
    ];
    return [
      path("sp-fur sp-out","M24.8 14.4L24.1 5.5Q24.3 4.4 25.4 4.9L32 9.5ZM34 9.7L39.6 5.1Q40.6 4.4 40.9 5.6L41.5 15Z"),
      path("sp-ear","M25.6 7.1L26.2 12.5L29.2 9.7ZM36.4 10.2L39.4 7.3L39.9 12.1Z"),
      ...(type==="fox" ? [path("sp-ink","M24.1 5.3L24.5 8.9L26.9 6.1ZM39 5.9L41 8.8L40.8 5.1Z")] : []),
    ];
  }
  function face(type, sleeping) {
    const snout = type === "fox" ? "M25 15L24.2 17.5L27.2 18L26.1 19.1Q27.6 24.1 36.4 24.6L45 19.7L43 16.7Q40.5 8.9 33.4 9Q27 8.5 25 15Z" :
      type === "dog" ? "M23.4 17Q23.1 9 32.3 8.7Q40.1 8.1 41.9 16L45 18Q47.1 22.4 41.4 23L33.7 24Q24.4 23.9 23.4 17Z" :
      "M23.9 16.5Q24.5 9.3 32.5 9.1Q39.8 8.5 42.3 15.5Q45 19.7 41.4 22.2Q37.4 25.6 29.4 23.1Q23.5 21.7 23.9 16.5Z";
    const muzzle = type === "fox" ? "M24.6 17.5Q30.4 18.3 34.2 21.1L38.4 19.2L44 18.1L44.7 19.5L36.3 24.1Q28.8 23.6 26.6 20.7Z" :
      "M32.9 19.4Q35.5 17.3 38.3 18.8Q41.9 16.9 43.3 19.2Q44.5 22.3 39.1 23.2Q35.2 24.3 32.8 22.1Z";
    const features = [path("sp-fur sp-out",snout),path("sp-cream",muzzle)];
    if (type==="cat") features.push(path("sp-stripe","M28.8 11.3L30.2 13.1M32 10.6L32.8 12.5"));
    if (type==="dog") features.push(path("sp-shade","M24 16Q23.3 9.4 27.7 10.4Q32.1 10.9 28.1 17.3Q25.3 20.8 24 17Z"));
    const eyes = sleeping ? path("sp-line","M30.6 17.2q1.3 1.3 2.7 -.2m4.4 -.4q.9 1 2.1 -.1") :
      group("sp-eyes", [oval("sp-ink",32,16.7,1.18,1.4),oval("sp-ink",38.7,16.3,1.02,1.22),
        oval("sp-shine",32.27,16.29,.35,.36),oval("sp-shine",38.93,15.96,.28,.29)]);
    return group("sp-head", [...ears(type), ...features, eyes,
      path("sp-ink",type==="fox"?"M41 18.6q2.2-1 3.8 .1l-1.3 1.9-1.4-.1Z":"M36.5 19q1.2-1.2 2.7-.2l-1 1.6h-.8Z"),
      path("sp-line","M37.7 20.7q-.3 1-1.5.8"),
      ...(type==="cat" || type==="bunny" ? [path("sp-whiskers","M31.8 19.3l-5.1-.7m5.4 2.1-4.5.6m13.1-1.5 3.5-1m-3.3 2.3 3.4.2")] : []),
    ]);
  }
  function critter(type, pose) {
    const sleep = pose === "sleep", walk = pose === "walk" || pose === "eat";
    const body = [
      tail(type),
      group("sp-back-paw", [path("sp-shade sp-out","M17.2 25.4Q16.5 27 16.7 29.8L19.7 30.1L22.5 25.4ZM28.5 25L29.4 29.9L32.1 29.9L32.7 25Z")]),
      path("sp-fur sp-out",walk || sleep ?
        "M13.8 23.3Q14.2 17.2 22 16.5Q30.7 14.9 35.8 19.7Q38.8 24.6 33.9 27Q29.9 29.3 19.3 28.4Q12.6 28.1 13.8 23.3Z" :
        "M14.8 25.7Q15.4 20.3 20.9 18Q22.3 13.8 26.8 13.9Q34.8 14.9 35.4 22.8L34 28.3Q26.5 30.2 19.4 29.3Q14.1 29 14.8 25.7Z"),
      path("sp-cream","M28.3 20Q31.4 18.4 34.3 20.2Q35.9 25 31.4 27.4Q30.3 24 28.3 20Z"),
      group("sp-front-paw", [path("sp-fur sp-out",walk?
        "M20 26L18.8 29.9Q20 31.2 22.3 30.4L24.5 26.8M32.3 25.8L33.3 30.2Q35.6 31 37 30L35.4 25.8":
        "M17.2 26.2Q16.5 29 19.3 29.9L25.7 30Q27 29.1 25.8 28.3L22.7 27.8M31 25.6L30.7 29.3Q32.2 30.5 35.6 29.7L34.8 26")]),
      group(sleep?"sp-sleep-head":"sp-head-anchor", [face(type,sleep)]),
    ];
    if (!sleep) body.push(path("sp-tag","M26 21.7l2.7 1.1-1.9 2.2-1.7-1.4Z"));
    return group("sp-body",body);
  }
  function robot(pose) {
    const sleep = pose==="sleep";
    return group("sp-body",[
      group("sp-back-paw",[path("sp-shade sp-out","M18.4 23.2h4.4l-.2 5.4 2.2 1.1-.6 1.2h-6.7Z")]),
      group("sp-front-paw",[path("sp-cream sp-out","M28.7 24.8h4.1l.3 4 2.6 1.3-.4 1h-6.7Z")]),
      path("sp-shade sp-out","M14.4 21.2Q15.1 16.2 22.8 16l6.3 3.1 1.6 8.7-10.9 1.4q-6.6-.6-5.4-8Z"),
      path("sp-fur sp-out","M24 21.1l11.1-1.5 1.8 5.2-4.8 3.8-9.6.2Z"),
      group(sleep?"sp-sleep-head":"sp-head-anchor",[group("sp-head",[
        path("sp-line","M29.8 10.6L27.5 5.9"),oval("sp-tag",27.3,5.2,1.9,1.9),
        path("sp-fur sp-out","M22.2 11.5Q22.8 9.2 25.1 8.9l12.6-.8q3.2.2 3.8 3.1l1.1 7.5q-.4 3.2-3.5 3.9l-13.2.7q-3.7-.3-4-3.4Z"),
        path("sp-ink","M25.1 13.1l13.4-.9q1.3.1 1.4 1.6l.1 4.3q-.2 1.3-1.5 1.4l-12.7.9q-1.3-.1-1.5-1.3l-.4-4.2q0-1.4 1.2-1.8Z"),
        sleep ? path("sp-screen-line","M27.1 16.4q1.3 1.7 2.9-.1m4.2-.4q1.4 1.5 2.8-.2") :
          group("sp-eyes",[oval("sp-tag",28.5,16.3,1.2,1.7),oval("sp-tag",35.5,15.8,1.2,1.6)]),
        path("sp-highlight","M24.9 10.8l9.6-.6"),
      ])]),
      path("sp-tag","M18.2 23.5l2.4-.2.2 1.4-2.4.2Z"),
    ]);
  }
  function sprite(type,pose) {
    const art = svg("svg",{viewBox:"0 0 54 34","aria-hidden":"true",focusable:"false",class:"sp-svg"},[
      oval("sp-shadow",26,30,16,1.7),
      type==="bot"?robot(pose):critter(type,pose),
      ...(pose==="eat"?[group("sp-snack",[
        path("sp-treat","M41.3 26q1.5-3.4 3.6-.6 1.6-2.4 3.7.6l-.5 1.4-6.8-.1Z"),
        path("sp-bowl sp-out","M39.9 26.8h10.6l-1.3 3.8q-3.9 1.1-8.2 0Z"),
        path("sp-highlight","M41.6 28.1h6.2"),
        path("sp-crumb","M43.2 24.1l.7-.5m2.4.3.6-.7"),
      ])]:[]),
      ...(pose==="sleep"?[group("sp-nap",[
        path("sp-zzz","M40.8 10h3.1l-2.7 2.9h3.1M45.1 4.6h3.8L45.6 8h3.6"),
      ])]:[]),
    ]);
    return art;
  }
  function autoPhase() {
    let n = Date.now() % period;
    for (const [pose, duration] of cycle) {
      if (n < duration) return {pose, next:duration-n+8};
      n -= duration;
    }
    return {pose:"sleep", next:1000}; // defensive: system clock changed unexpectedly
  }

  function mount(host, initial={}) {
    if (!(host instanceof Element)) throw new TypeError("NotchPets.mount requires a host element");
    live.get(host)?.destroy();
    const root = div("s8-pet-root");
    root.setAttribute("aria-hidden","true"); host.append(root);
    let opt={type:"cat",behavior:"auto",quiet:false,active:true,travel:true};
    let seen=!window.IntersectionObserver, dead=false, timer=0, outgoing=null, scene=null;
    const normal = v => ({type:types.includes(v.type)?v.type:"cat",behavior:poses.includes(v.behavior)?v.behavior:"auto",
      enabled:v.enabled!==false,quiet:Boolean(v.quiet),active:v.active!==false,travel:v.travel!==false});
    const currentTier = () => document.documentElement.dataset.tier || "modern";
    let idle=false, idleTimer;
    const wake=()=>{
      clearTimeout(idleTimer);
      idleTimer=setTimeout(()=>{idle=true;sync()},8000);
      idle=false;
      sync();
    };
    const running = () => {
      if(idle || document.documentElement.dataset.ambientPaused==="true")return false;
      const tier = currentTier();
      if (tier === "legacy" || tier === "standard") return false;
      return opt.active && seen && !document.hidden && !opt.quiet && !reduced.matches;
    };
    const dispose = s => {
      if (!s || s.dead) return;
      s.dead=true; clearTimeout(s.remove); s.abort?.abort(); s.player?.destroy(); s.player=null; s.node.remove();
    };
    function playback(s) {
      if (!s?.player || s.dead) return;
      if (running() && s===scene) s.player.play(); else s.player.pause();
    }
    function sleepCat(s) {
      if (s.loading || s.dead || !seen || !opt.active || document.hidden) return;
      s.loading=true;
      s.abort=new AbortController();
      loadPlayer().then(async player => {
        if (dead || s.dead || s!==scene || !opt.active) return;
        const response=await fetch("./cat_sleeping.json",{signal:s.abort.signal});
        if (!response.ok) throw new Error("HTTP "+response.status);
        const source=await response.text();
        if (dead || s.dead || s!==scene || !opt.active) return;
        const data=JSON.parse(source);
        const holder=div("sp-lottie");
        s.node.append(holder);
        s.player=player.loadAnimation({container:holder,renderer:"svg",loop:true,autoplay:false,
          animationData:data,rendererSettings:{preserveAspectRatio:"xMidYMid meet",progressiveLoad:true}});
        const show=()=>{
          if (dead || s.dead || s!==scene) return;
          s.node.dataset.renderer="lottie";
          s.player.goToAndStop(0,true); playback(s);
        };
        if (s.player.isLoaded) show(); else s.player.addEventListener("DOMLoaded",show);
      }).catch(err => { if (!dead && !s.dead) console.warn("[pets] Local sleeping cat could not be loaded.",err); });
    }
    function sync() {
      if (dead) return;
      clearTimeout(timer);
      if (!opt.enabled || (!opt.active && scene?.loading && !scene.player)) {
        dispose(outgoing); dispose(scene); outgoing=scene=null;
        return;
      }
      const tier = currentTier();
      const quiet = opt.quiet || reduced.matches || tier === "legacy" || tier === "standard";
      const active = running();
      const phase=autoPhase();
      const pose=opt.behavior==="auto" ? (quiet?"sleep":phase.pose) :opt.behavior;
      const key=opt.type+":"+pose;
      root.dataset.petType=opt.type; root.dataset.petPose=pose;
      root.dataset.petPaused=String(!active); root.dataset.travel=String(opt.travel);
      if (!scene || scene.key!==key) {
        dispose(outgoing); outgoing=null;
        if (scene) {
          const old=scene;
          if (active && !old.player && !old.loading) {
            outgoing=old; old.node.classList.add("sp-leaving"); old.player?.pause();
            old.remove=setTimeout(()=>{dispose(old); if(outgoing===old)outgoing=null;},180);
          } else dispose(old);
        }
        const node=div("sp-scene"), slot=div("sp-travel"), unit=div("sp-unit");
        node.dataset.pose=pose; node.dataset.type=opt.type; node.dataset.renderer="sprite";
        unit.append(sprite(opt.type,pose)); slot.append(unit); node.append(slot); root.append(node);
        scene={key,node,player:null,dead:false,loading:false,remove:0};
      }
      if (key==="cat:sleep" && !scene.player) sleepCat(scene);
      playback(scene);
      if (active && opt.behavior==="auto") timer=setTimeout(sync,phase.next);
    }
    const obs=window.IntersectionObserver?new IntersectionObserver(entries=>{
      seen=Boolean(entries[entries.length-1]?.isIntersecting); sync();
    }):null;
    obs?.observe(host);
    const surface=host.closest("#island,#orb") || host;
    surface.addEventListener("pointerenter",wake);
    surface.addEventListener("focusin",wake);
    document.addEventListener("ambientchange",wake);
    idleTimer=setTimeout(()=>{idle=true;sync()},8000);
    reduced.addEventListener("change",sync); document.addEventListener("visibilitychange",wake);
    const handle = {update(patch={}) {opt=normal({...opt,...patch});sync();},
      destroy() {if(dead)return;dead=true;clearTimeout(timer);obs?.disconnect();
        reduced.removeEventListener("change",sync);document.removeEventListener("visibilitychange",wake);
        clearTimeout(idleTimer);
        surface.removeEventListener("pointerenter",wake);
        surface.removeEventListener("focusin",wake);
        document.removeEventListener("ambientchange",wake);
        dispose(scene);dispose(outgoing);root.remove();if(live.get(host)===handle)live.delete(host);}};
    live.set(host,handle); handle.update(initial); return handle;
  }
  window.NotchPets=Object.freeze({mount,loadPlayer});
})();
