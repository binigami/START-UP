/* The desktop orb, Settings playground and skin thumbnails use this one registry.
   Register a new skin with a CSS paint layer or a small mount/update/teardown renderer. */
(() => {
  "use strict";
  const NS = "http://www.w3.org/2000/svg";
  function el(className) {
    const node = document.createElement("span");
    node.className = className;
    return node;
  }
  const staticSkin = make => host => { host.append(make()); return {}; };
  function plate(name, parts) {
    const plate = el("skin-" + name);
    for (const part of parts) plate.append(el("skin-" + part));
    return plate;
  }
  // New faceplates are local geometry, not image assets. Use a unique paint
  // namespace: Settings can mount the same face in several places at once.
  let paintSerial = 0;
  function faceplate(flavor) {
    const prefix = "dock81-" + (++paintSerial) + "-";
    const el = (tag, attrs, parent) => {
      const out = document.createElementNS(NS, tag);
      for (const [key, value] of Object.entries(attrs)) out.setAttribute(key, String(value));
      if (parent) parent.append(out);
      return out;
    };
    const svg = el("svg", {viewBox:"0 0 100 100", class:"d81-face d81-" + flavor, "aria-hidden":"true", focusable:"false"});
    const defs = el("defs", {}, svg);
    const url = key => "url(#" + prefix + key + ")";
    function gradient(key, radial, coordinates, stops) {
      const g = el(radial ? "radialGradient" : "linearGradient", {id:prefix+key,...coordinates}, defs);
      for (const [offset,color,alpha=1] of stops)
        el("stop",{offset, "stop-color":color, "stop-opacity":alpha},g);
      return url(key);
    }
    const circle = (r,fill,extra={},parent=svg) => el("circle",{cx:50,cy:50,r,fill,...extra},parent);
    const path = (d,fill,extra={},parent=svg) => el("path",{d,fill,...extra},parent);
    const line = {x1:"0%",y1:"0%",x2:"72%",y2:"100%"};
    if (flavor === "omnitrix") {
      const armor = gradient("armor",false,line,[[0,"#c0cacc"],[.14,"#899694"],[.28,"#344041"],[.55,"#161c20"],[.68,"#687371"],[.85,"#333d3d"],[1,"#121719"]]);
      const bezel = gradient("bezel",false,line,[[0,"#6a7875"],[.35,"#262e2e"],[.65,"#0b0f10"],[1,"#6e7a76"]]);
      const face = gradient("face",true,{cx:"40%",cy:"28%",r:"75%"},[[0,"#344a3a"],[.55,"#192820"],[1,"#09120d"]]);
      const lime = gradient("lume",false,line,[[0,"#dfff88"],[.18,"#b7fa5c"],[.52,"#74dd3d"],[1,"#3aa93c"]]);
      circle(48,"#111616",{stroke:"#48504d","stroke-width":1.6});
      // Two watch shoulders and four cut-metal lugs frame the green face.
      path("M24 13Q50 2 76 13L70 25H30ZM26 87Q50 98 74 87L70 75H30Z",armor);
      for(const angle of [38,142,218,322]){
        path("M45 4H55L57 15L53 20H47L43 15Z",armor,{transform:"rotate("+angle+" 50 50)"});
        path("M47 8H53L53.7 12H46.3Z","#92d85b",{transform:"rotate("+angle+" 50 50)"});
      }
      circle(37,bezel,{stroke:"#050907","stroke-width":2});
      circle(32,"#080d0a",{stroke:"#7c8a7c","stroke-width":1});
      circle(28,face,{stroke:"#3b6242","stroke-width":1.1});
      const dial=el("g",{class:"d81-dial"},svg);
      // Angular green hourglass, with a central black joint and an etched edge.
      path("M33.2 31.7L66.8 31.7L52.6 49.1H47.4Z",lime,{stroke:"#bef879","stroke-width":1,"stroke-linejoin":"round"},dial);
      path("M47.4 50.9H52.6L66.8 68.3H33.2Z",lime,{stroke:"#90d760","stroke-width":1,"stroke-linejoin":"round"},dial);
      path("M27 37A27 27 0 0 1 54 23.6","none",{stroke:"#efffe7","stroke-width":1.4,opacity:.32,"stroke-linecap":"round"});
      // The six bezel marks are the closed-state echo of the interactive wheel.
      const ring = el("g",{class:"d81-wheel-hint",fill:"none",stroke:"#b6ff66","stroke-width":2.5,"stroke-linecap":"round"},svg);
      for(const angle of [0,60,120,180,240,300])
        path("M34.2 13.4A40 40 0 0 1 54.8 10.3","none",{transform:"rotate("+angle+" 50 50)"},ring);
      circle(29.3,"none",{class:"d81-light-echo",stroke:"#b4ff62","stroke-width":1.9});
    } else {
      const shade = gradient("ivory",true,{cx:"35%",cy:"25%",r:"80%"},[[0,"#ffffff"],[.56,"#faf9f3"],[.79,"#d4d6d3"],[.94,"#afb3b3"],[1,"#747b80"]]);
      const red = gradient("vermilion",true,{cx:"33%",cy:"19%",r:"87%"},[[0,"#ff9691"],[.24,"#ff5c56"],[.58,"#e63237"],[.85,"#bd1826"],[1,"#810e21"]]);
      const band = gradient("band",false,line,[[0,"#373741"],[.37,"#1d1f28"],[1,"#090d14"]]);
      const latch = gradient("button",false,line,[[0,"#fff"],[.5,"#f3f3ed"],[.82,"#d7d9d9"],[1,"#a5a9ac"]]);
      const coat = gradient("gloss",false,{x1:"35%",y1:"0%",x2:"65%",y2:"100%"},[[0,"#fff",.83],[.47,"#fff",.39],[1,"#fff",.03]]);
      const body=el("g",{class:"d81-ball-body"},svg);
      circle(46.8,shade,{stroke:"#767e88","stroke-width":1.1},body);
      const seam=el("g",{transform:"rotate(-8 50 50)"},body);
      path("M3.4 46A46.8 46.8 0 0 1 96.6 46Q51 58 3.4 46Z",red,{},seam);
      path("M3.4 45.4Q50 57.2 96.6 45.4Q97.1 50 96.7 54.1Q50 65.2 3.3 54.1Q2.8 50 3.4 45.4Z",band,{},seam);
      path("M4.3 54.8Q48 65.3 95.4 54.8","none",{stroke:"#fff","stroke-width":1,opacity:.85},seam);
      const catchGroup=el("g",{class:"d81-ball-latch"},seam);
      el("circle",{cx:50,cy:53.5,r:15.6,fill:band},catchGroup);
      el("circle",{cx:50,cy:53.5,r:10.9,fill:latch,stroke:"#b9bcbf","stroke-width":1},catchGroup);
      el("circle",{cx:50,cy:53.5,r:7.9,fill:latch,stroke:"#c1c5c9","stroke-width":1.2},catchGroup);
      path("M19 25C25 10 49.5 4.2 63.5 10.3C71.6 14.3 63.1 20 55.8 20.8C43.4 21.1 39.2 32.5 29.2 34.1C21.6 35.3 15.2 32.5 19 25Z",coat,{},body);
      path("M24.5 80.1C35.2 90.5 54.7 94.4 70 87.3","none",{stroke:"#fff","stroke-width":1.3,opacity:.46,"stroke-linecap":"round"},body);
    }
    return svg;
  }
  const skins = {
    icon_orb: staticSkin(() => {
      const icon = document.createElementNS(NS, "svg");
      icon.setAttribute("class", "skin-original-mark");
      icon.setAttribute("viewBox","0 0 40 40");
      const use = document.createElementNS(NS, "use");
      use.setAttribute("href", "./icons/shell-icons.svg#orbit");
      icon.append(use);
      return icon;
    }),
    pet(host) {
      const seat = el("skin-pet-seat");
      host.append(seat);
      let instance;
      return {
        update(o) {
          const input = {type:o.petType, behavior:o.behavior, quiet:o.paused, active:o.active, travel:false};
          if (instance) instance.update(input);
          else if (window.NotchPets) instance = window.NotchPets.mount(seat, input);
        },
        destroy() { instance?.destroy(); },
      };
    },
    chroma_sphere: staticSkin(() => plate("chrome", ["chrome-glass","chrome-rim"])),
    pulse_ring: staticSkin(() => plate("pulse", ["wave","wave-second","pulse-center"])),
    minimal_core: staticSkin(() => plate("core", ["core-seed"])),
    omnitrix: staticSkin(() => faceplate("omnitrix")),
    pokeball: staticSkin(() => faceplate("pokeball")),
  };
  function mount(host) {
    host.classList.add("dock-skin-host");
    host.setAttribute("aria-hidden","true");
    let options = {skin:"icon_orb",petType:"cat",behavior:"auto",accent:"",paused:false,active:true};
    let current, mounted, dead = false;
    function update(partial = {}) {
      if (dead) return;
      options = {...options, ...partial};
      const name = Object.hasOwn(skins,options.skin) ? options.skin : "icon_orb";
      host.dataset.dockSkin = name;
      host.dataset.skinQuiet = String(Boolean(options.paused || !options.active));
      host.dataset.wheelLinked = String(Boolean(options.wheelOpen && name === "omnitrix"));
      if (options.accent && CSS.supports("color", options.accent)) {
        host.style.setProperty("--skin-color",options.accent);
        host.style.setProperty("--pet-accent",options.accent);
      } else {
        host.style.removeProperty("--skin-color");
        host.style.removeProperty("--pet-accent");
      }
      if (current !== name) {
        mounted?.destroy?.();
        host.replaceChildren();
        current = name;
        mounted = skins[name](host);
      }
      mounted.update?.(options);
    }
    update();
    return {update, destroy() {
      if (dead) return;
      dead = true;
      mounted?.destroy?.();
      host.replaceChildren();
      host.classList.remove("dock-skin-host");
      delete host.dataset.dockSkin; delete host.dataset.skinQuiet; delete host.dataset.wheelLinked;
      host.style.removeProperty("--skin-color"); host.style.removeProperty("--pet-accent");
    }};
  }
  window.DockSkins = Object.freeze({mount, names:Object.freeze(Object.keys(skins))});
})();
