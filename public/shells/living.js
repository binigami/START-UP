"use strict";
const api = window.__TAURI__,
  label = api.webviewWindow.getCurrentWebviewWindow().label;
const part = label.split("-")[1],
  menu = part === "menu";
const $ = (s) => document.querySelector(s),
  root = $("main"),
  invoke = api.core.invoke;
const call = (action, value = null) =>
  invoke("living_action", { action, value });
const listen = (name, fn) => api.event.listen(name, (e) => fn(e.payload));
const media = (action, value) =>
  invoke("media_action", { command: { action, value }, sessionId: null });
const vault = (action, id = "") => invoke("clipboard_action", { action, id });
const phone = (action = "snapshot", args = {}) =>
  invoke("phone_bridge_action", { action, ...args });
function render(node, markup) {
  if (node) node.replaceChildren(document.createRange().createContextualFragment(markup));
}
const esc = (s) =>
  String(s ?? "").replace(
    /[&<>"']/g,
    (c) =>
      ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[
        c
      ],
  );
const symbols = {
  start: "e80f",
  volume: "e767",
  mute: "e74f",
  battery: "e83f",
  wifi: "e701",
  bluetooth: "e702",
  power: "e7e8",
  sound: "e7f6",
  plan: "ec4a",
  settings: "e713",
  lock: "e72e",
  folder: "e8b7",
  prev: "e892",
  play: "e768",
  pause: "e769",
  next: "e893",
  music: "e8d6",
  search: "e721",
  left: "e76b",
  right: "e76c",
  up: "e70e",
  down: "e70d",
  close: "e711",
  pin: "e718",
  delete: "e74d",
  copy: "e8c8",
  clipboard: "e77f",
  link: "e71b",
  file: "e8a5",
  quiet: "ea8f",
  focus: "e916",
  dark: "e790",
  snip: "e7c5",
  eyedropper: "ef3c",
  sun: "e706",
  night: "e708",
  cast: "ec15",
  access: "e776",
  clock: "e917",
  bell: "ea8f",
  app: "e71d",
  cpu: "e950",
  check: "e73e",
  add: "e710",
  switch: "e7c4",
};
const icon = (k) =>
  '<i aria-hidden="true">&#x' + (symbols[k] || symbols.app) + ";</i>";
const btn = (act, title, body, cls = "", value = "") =>
  '<button data-do="' +
  act +
  '" data-value="' +
  esc(value) +
  '" class="' +
  cls +
  '" title="' +
  esc(title) +
  '" aria-label="' +
  esc(title) +
  '">' +
  (body ?? esc(title)) +
  "</button>";
const image = (src, fallback) =>
  /^data:image\/(png|jpeg|webp|x-icon);base64,/.test(src)
    ? '<img alt="" src="' + esc(src) + '">'
    : icon(fallback);
const lines = (a, b) =>
  '<span class="lines"><b>' +
  esc(a) +
  "</b><small>" +
  esc(b) +
  "</small></span>";
const empty = (s) => '<p class="empty">' + esc(s) + "</p>";
const search = (placeholder) =>
  '<label class="search">' +
  icon("search") +
  '<input id="search" placeholder="' +
  placeholder +
  '" aria-label="' +
  placeholder +
  '" autocomplete="off"></label>';
const tabs = (names, current, act) =>
  '<div class="tabs">' +
  names
    .map((n) => btn(act, n, null, n === current ? "active" : "", n))
    .join("") +
  "</div>";
let cfg = { pins: [], living: {} },
  route = "",
  track,
  outputs = [],
  volume = {},
  stats = {},
  running = [],
  apps = [],
  files = [],
  timer = {},
  messages = [],
  graph = [],
  index = 0,
  filter = "All",
  clips = [],
  visible = [],
  tab = "Notifications",
  month = new Date(),
  sub = "",
  wifi = [],
  plans = [],
  radio = {},
  brightness,
  mixer = [],
  rev = 0,
  toastId;
const fmt = (n) =>
  Math.floor(n / 60) + ":" + String(Math.floor(n % 60)).padStart(2, "0");
const time = () =>
  new Date().toLocaleTimeString([], {
    hour12: !cfg.living.hour24,
    hour: "2-digit",
    minute: "2-digit",
    ...(cfg.living.seconds ? { second: "2-digit" } : {}),
  });
const hide = () => call("hide");
const open = (key) => call("open", key);
function error(message) {
  const out = $("output");
  out.textContent = String(message);
  out.hidden = false;
  clearTimeout(toastId);
  toastId = setTimeout(() => (out.hidden = true), 3100);
}
window.addEventListener("unhandledrejection", (e) => error(e.reason));
let generation=0;
async function options() {
  const id=++generation;
  const next=await call("options");
  if(id!==generation)return;
  const changed=JSON.stringify(cfg.living)!==JSON.stringify(next.living);
  cfg=next;
  const b=document.body, l=cfg.living;
  b.dataset.density=l.density || "standard";
  b.dataset.finish=cfg.finish || "acrylic";
  b.style.setProperty("--opacity",String(cfg.opacity ?? 0.55));
  b.classList.toggle("plain",l.rim===false);
  b.classList.toggle("mono",cfg.icons==="monochrome");
  b.classList.toggle("bounce",l.bounce!==false);
  b.classList.toggle("no-timer",l.timer===false);
  if(!menu && changed && root.classList.contains("bar")) {bar();if($("#metrics")||$("#status")) sample();}
  if(menu && route==="switch" && changed) thumbnails();
  if(menu && route==="clipboard" && cfg.vault===false){clips=[];preview();}
  if(cfg.mediaEnabled===false)track=null;
  if (/^#[a-f0-9]{6}$/i.test(cfg.color))
    document.documentElement.style.setProperty("--seed", cfg.color);
  document.body.classList.toggle(
    "low",
    ["eco", "legacy", "low"].includes(cfg.tier),
  );
}
function clock() {
  document.querySelectorAll("time").forEach((el) => (el.textContent = time()));
  if ($("#dateLabel"))
    $("#dateLabel").textContent = new Date().toLocaleDateString([], {
      month: "short",
      day: "numeric",
    });
}
function music(full = false) {
  const t = track || {},
    art = image(t.art, "music");
  return (
    '<div class="record ' +
    (t.playing ? "playing" : "") +
    '">' +
    art +
    '<div class="track">' +
    lines(t.title || "Now playing", t.artist || (cfg.mediaEnabled===false?"Media disabled in Settings":"No active session")) +
    (full && track
      ? '<input aria-label="Seek" type="range" id="seek" min="0" max="' +
        t.duration_ms +
        '" value="' +
        t.position_ms +
        '" ' +
        (t.can_seek ? "" : "disabled") +
        '><div class="row"><small>' +
        fmt(t.position_ms / 1000) +
        "</small>" +
        ["prev", "play", "next"]
          .map((a) => btn(a, a, icon(a === "play" && t.playing ? "pause" : a)))
          .join("") +
        "<small>" +
        fmt(t.duration_ms / 1000) +
        "</small></div>"
      : "") +
    "</div>" +
    (full ? "" : "<em><u></u><u></u><u></u><u></u><u></u></em>") +
    "</div>"
  );
}
function normAppKey(v) {
  return String(v || "")
    .trim()
    .replace(/^\\\\\?\\UNC\\/i, "\\\\")
    .replace(/^\\\\\?\\/, "")
    .replace(/\//g, "\\")
    .toLowerCase();
}
function sameApp(a, b) {
  if (!a || !b) return false;
  const at = normAppKey(a.target),
    bt = normAppKey(b.target);
  if (at && bt && at === bt) return true;
  const ar = normAppKey(a.resolvedTarget || a.matchKey),
    br = normAppKey(b.resolvedTarget || b.matchKey);
  if (ar && br && ar === br) return true;
  if (ar && bt && ar === bt) return true;
  if (at && br && at === br) return true;
  const aa = String(a.aumid || "").trim().toLowerCase(),
    ba = String(b.aumid || "").trim().toLowerCase();
  if (aa && ba && aa === ba) return true;
  const as = String(a.stem || "").trim().toLowerCase(),
    bs = String(b.stem || "").trim().toLowerCase();
  if (as && bs && as === bs) return true;
  return false;
}
function pins() {
  return cfg.pins.map((p) => {
    const appMatch = apps.find((a) => sameApp(a, p));
    const runMatch = running.find((a) => sameApp(a, p));
    const base = appMatch || runMatch || p;
    return {
      ...base,
      ...p,
      icon: p.icon || appMatch?.icon || runMatch?.icon || base.icon,
      resolvedTarget:
        p.resolvedTarget ||
        appMatch?.resolvedTarget ||
        runMatch?.matchKey ||
        base.resolvedTarget,
      aumid: p.aumid || appMatch?.aumid || runMatch?.aumid || base.aumid,
      stem: p.stem || appMatch?.stem || runMatch?.stem || base.stem,
    };
  });
}
function appButton(a, grid = false) {
  const matches = running.filter((w) => sameApp(w, a));
  const cmd = !grid && matches.length ? "activate" : "launch";
  const title = grid ? a.name : a.app || a.name;
  const body =
    image(a.icon, "app") + (grid ? "<span>" + esc(title) + "</span>" : "");
  return (
    '<div class="item" data-target="' +
    esc(a.target) +
    '" data-match="' +
    esc(a.resolvedTarget || a.matchKey || a.stem || a.target) +
    '" data-id="' +
    esc(matches[0]?.id) +
    '">' +
    btn(
      cmd,
      title,
      body,
      "app " +
        (matches.length ? "running " : "") +
        (matches.some((w) => w.active) ? "current" : ""),
      cmd === "activate" ? matches[0].id : a.target,
    ) +
    "</div>"
  );
}
function bar() {
  const combined = ["island", "docked"].includes(part);
  root.className = "bar " + part;
  render(root, (combined ? ["metrics", "music", "apps", "status"] : [part])
    .filter(p=>p!=="metrics" || cfg.living.telemetry!==false && (cfg.living.cpu!==false || cfg.living.ram!==false))
    .filter(p=>p!=="music" || cfg.living.media!==false)
    .map((p) => '<section id="' + p + '"></section>')
    .join(""));
  if ($("#music")) render($("#music"), btn("hub", "Media hub", music()));
  if ($("#status"))
    render($("#status"),
      btn("tray", "Tray overflow", icon("up")) +
      btn(
        "quick",
        "Quick settings",
        icon("wifi") + icon("volume") + '<span id="battery"></span>',
      ) +
      btn(
        "date",
        "Calendar and notifications",
        '<span><time></time><small id="dateLabel"></small></span><span id="count"></span>',
      ));
  if ($("#apps"))
    render($("#apps"),
      btn("start", "Start", '<span class="logo"></span>') +
      '<div id="strip"></div>' +
      btn("switch", "Switch windows", icon("switch")));
  for(const [selector,key] of [["[data-do=start]","start"],["[data-do=tray]","tray"],["#count","tray"],["#dateLabel","date"]]){
    if(cfg.living[key]===false) $(selector)?.remove();
  }
  clock();
  drawApps();
}
function drawApps() {
  if (!$("#strip")) return;
  const list = pins();
  for (const a of running)
    if (!list.some((p) => sameApp(p, a))) list.push(a);
  const html = list.map((a) => appButton(a)).join("");
  if ($("#strip").dataset.last !== html) {
    render($("#strip"), html);
    $("#strip").dataset.last = html;
  }
}
async function sample() {
  stats = await call("status");
  if ($("#metrics")) {
    graph.push(stats.cpu);
    if (graph.length > 24) graph.shift();
    const points = (graph.length === 1 ? [graph[0], graph[0]] : graph)
      .map(
        (v, i) =>
          (i * 72) / Math.max(1, graph.length - 1) + "," + (23 - v * 0.21),
      )
      .join(" ");
    render($("#metrics"),
      (cfg.living.cpu===false ? "" : icon("cpu") +
      stats.cpu +
      '%<svg width="72" height="25" viewBox="0 0 72 25" preserveAspectRatio="none"><polyline fill="none" stroke="var(--accent)" stroke-width="2" points="' +
      points +
      '"/></svg>') + (cfg.living.ram===false ? "" : '<span class="ring"></span>' +
      stats.ram +
      "%<small>" +
      (stats.gb / 1024).toFixed(1) +
      " GB</small>"));
  }
  if ($(".ring")) $(".ring").style.setProperty("--p", stats.ram + "%");
  if ($("#battery"))
    render($("#battery"), stats.battery != null ? icon("battery") : "");
}
async function tasks() {
  const token=rev;
  const result=await call("windows");
  if(token!==rev)return;
  running = cfg.safe ? [] : result;
  drawApps();
}
function footer() {
  return (
    '<footer><strong class="avatar">' +
    esc(cfg.user?.[0] || "•") +
    "</strong><b>" +
    esc(cfg.user) +
    '</b><span class="space"></span>' +
    btn("explorer", "File Explorer", icon("folder")) +
    btn("settings", "Settings", icon("settings")) +
    btn("power", "Power", icon("power")) +
    "</footer>"
  );
}
function power() {
  popup(
    ["Lock", "Sleep", "Restart", "Shut down"]
      .map((n) => btn("confirm", n, null, "", n.toLowerCase().replace(" ", "")))
      .join(""),
  );
}
function popup(html, anchor) {
  $(".popup")?.remove();
  const el = document.createElement("aside");
  el.className = "popup";
  render(el, html);
  root.append(el);
  if (anchor) {
    const b = anchor.getBoundingClientRect();
    el.style.left =
      Math.max(4, Math.min(b.x, innerWidth - el.offsetWidth - 5)) + "px";
    el.style.top =
      Math.max(4, Math.min(b.bottom, innerHeight - el.offsetHeight - 5)) + "px";
    el.style.bottom = "auto";
  }
  el.querySelector("button")?.focus();
}
function shelf(items) {
  return (
    items
      .map((f) =>
        btn("reveal", f.name, icon("file") + esc(f.name), "file", f.id),
      )
      .join("") || empty(cfg.safe ? "Hidden in Safe Mode" : "Shelf is empty")
  );
}
let all = false;
function start() {
  render(root,
    search("Search apps, settings and Shelf, or calculate") +
    '<div class="scroll" id="results"></div>' +
    footer());
  $("#search").focus();
  results();
}
async function results() {
  const q = $("#search").value.trim().toLowerCase();
  const match = (x) => x.name.toLowerCase().includes(q);
  const list = q || all ? apps.filter(match) : pins();
  const out = $("#results");
  render(out,
    "<header><b>" +
    (q ? "Results" : all ? "All apps" : "Pinned apps") +
    "</b>" +
    btn("all", all ? "Pinned" : "All apps", null, "soft") +
    '</header><div id="answer"></div>' +
    (q && "settings".includes(q)
      ? btn("settings", "Settings", icon("settings") + " Settings")
      : "") +
    '<div class="' +
    (all || q ? "list" : "grid") +
    '">' +
    list.map((a) => appButton(a, true)).join("") +
    "</div>" +
    (!list.length
      ? empty(
          q ? "No matching apps" : "Right-click an app in All apps to pin it.",
        )
      : "") +
    (!q && !all && list.length < 6
      ? '<header><b>Apps</b></header><div class="grid">' +
        apps
          .filter((a) => !list.some((p) => a.target === p.target))
          .slice(0, 6)
          .map((a) => appButton(a, true))
          .join("") +
        "</div>"
      : "") +
    "<header><b>Recent · Shelf</b></header>" +
    shelf(files.filter(match).slice(0, 4)));
  if (q) {
    for (const span of out.querySelectorAll(".app span")) {
      const v = span.textContent,
        i = v.toLowerCase().indexOf(q);
      render(span,
        esc(v.slice(0, i)) +
        "<mark>" +
        esc(v.slice(i, i + q.length)) +
        "</mark>" +
        esc(v.slice(i + q.length)));
    }
    const a = await invoke("inline_calc", { query: q, copy: false });
    if (
      a &&
      $("#results") === out &&
      $("#search").value.trim().toLowerCase() === q
    )
      render($("#answer"), btn(
        "answer",
        "Copy answer",
        esc(a) + " " + icon("copy"),
        "accent",
        q,
      ));
  }
}
function calendar() {
  const now = new Date(),
    m = month.getMonth(),
    y = month.getFullYear(),
    first = new Date(y, m, 1),
    days = new Date(y, m + 1, 0).getDate();
  return (
    "<header>" +
    btn("left", "Previous month", icon("left")) +
    "<b>" +
    first.toLocaleDateString([], { month: "long", year: "numeric" }) +
    "</b>" +
    btn("right", "Next month", icon("right")) +
    btn("today", "Today", null, "soft") +
    '</header><div class="days">' +
    ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"]
      .map((v) => "<small>" + v + "</small>")
      .join("") +
    "<span></span>".repeat(first.getDay()) +
    Array.from(
      { length: days },
      (_, i) =>
        '<span class="' +
        (now.toDateString() === new Date(y, m, i + 1).toDateString()
          ? "today"
          : "") +
        '">' +
        (i + 1) +
        "</span>",
    ).join("") +
    "</div>"
  );
}
function focus() {
  if (!$("#timer")) return;
  if(cfg.focus===false)return render($("#timer"),empty("Enable Focus timer in Settings to start a countdown."));
  const on = ["running", "paused"].includes(timer.phase);
  render($("#timer"),
    icon("clock") +
    (on
      ? fmt(timer.remaining_secs) +
        btn(
          "toggle",
          "Pause or resume",
          icon(timer.phase === "running" ? "pause" : "play"),
        ) +
        btn("reset", "Reset timer", icon("close"))
      : "Timer") +
    '<span class="space"></span>' +
    [5, 15, 25]
      .map((n) =>
        btn(
          "timer",
          n === 25 ? "Focus 25" : n + " min",
          null,
          n === 25 ? "accent" : "soft",
          n,
        ),
      )
      .join(""));
}
function hub() {
  const now = new Date(),
    hr = now.getHours();
  render(root,
    "<header>" +
    lines(
      "Good " +
        (hr < 12 ? "morning" : hr < 18 ? "afternoon" : "evening") +
        ", " +
        cfg.user,
      now.toLocaleDateString([], {
        weekday: "long",
        month: "long",
        day: "numeric",
      }),
    ) +
    "<time></time>" +
    btn("settings", "Settings", icon("settings")) +
    "</header><details " +
    (route === "date" ? "open" : "") +
    '><summary>Calendar</summary><div id="calendar">' +
    calendar() +
    '</div></details><div id="player">' +
    music(true) +
    '</div><div class="row" id="timer"></div><div id="drawer"></div>');
  clock();
  focus();
  drawer();
}
let todos = JSON.parse(localStorage.getItem("living-todos") || "[]");
function drawer() {
  if (!$("#drawer")) return;
  render($("#drawer"),
    tabs(["Notifications", "Stash", "To-do"], tab, "tab") +
    (cfg.safe
      ? empty("Hidden in Safe Mode")
      : tab === "Stash"
        ? shelf(files)
        : tab === "To-do"
          ? '<form><input maxlength="160" required placeholder="Add a task" aria-label="New task"><button type="submit">Add</button></form>' +
            todos
              .map(
                (t, i) =>
                  '<div class="row">' +
                  btn("done", t.text, esc(t.text), t.done ? "done" : "", i) +
                  btn("remove", "Remove", icon("close"), "", i) +
                  "</div>",
              )
              .join("")
          : messages.length
            ? btn("clear", "Clear all") +
              messages
                .map(
                  (n, i) =>
                    "<article>" +
                    lines(n.title || n.app, n.text) +
                    btn("dismiss", "Dismiss", icon("close"), "", i) +
                    (n.can_reply
                      ? '<form data-reply="' +
                        i +
                        '"><input placeholder="Reply" aria-label="Reply" required><button type="submit">Send</button></form>'
                      : "") +
                    "</article>",
                )
                .join("")
            : empty("No new notifications")));
}
async function notifications() {
  if (cfg.safe) return;
  const data = await phone();
  messages = cfg.safe ? [] : [...data.notifications, ...data.pc_notifications];
  if (tab === "Notifications" && !$("form:focus-within")) drawer();
}

const titles = {
  wifi: "Wi-Fi",
  bluetooth: "Bluetooth",
  sound: "Sound",
  plan: "Power",
};
function slider(id, title, value, glyph) {
  return (
    '<label class="slider">' +
    (id === "volume"
      ? btn("mute", "Mute", icon(volume.muted ? "mute" : glyph))
      : icon(glyph)) +
    '<input aria-label="' +
    title +
    '" type="range" id="' +
    id +
    '" value="' +
    Number(value) +
    '" min="0" max="100"><b>' +
    Number(value) +
    "%</b></label>"
  );
}
function quick() {
  if (route !== "quick") return;
  const connected = wifi.find((n) => n.active),
    bt = radio.devices?.find((d) => d.active);
  const labels = {
    wifi: connected
      ? connected.name + " · " + connected.signal + "%"
      : radio.wifi
        ? "On"
        : radio.wifi === false
          ? "Off"
          : "Networks",
    bluetooth:
      bt?.name ||
      (radio.bluetooth ? "On" : radio.bluetooth === false ? "Off" : "Devices"),
    sound: outputs.find((o) => o.active)?.name || "Output",
    plan: plans.find((p) => p.active)?.name || "Power plans",
  };
  const row = (name, info, action, v, active, glyph) =>
    btn(
      action,
      name,
      icon(glyph) + lines(name, info) + (active ? icon("check") : ""),
      "device " + (active ? "selected" : ""),
      v,
    );
  if (sub) {
    render(root,
      "<header>" +
      btn("back", "Back", icon("left")) +
      "<h2>" +
      titles[sub] +
      '</h2><span class="space"></span>' +
      btn("refresh", "Refresh", "↻") +
      '</header><div class="scroll">' +
      (sub === "wifi"
        ? (wifi
            .map((n) =>
              row(
                n.name,
                n.signal +
                  "% " +
                  (n.secure ? " · Secured" : " · Open") +
                  (n.active
                    ? " · Disconnect"
                    : n.known
                      ? " · Connect"
                      : " · Set up in Settings"),
                n.active || n.known ? "net" : "wifi-settings",
                n.id,
                n.active,
                "wifi",
              ),
            )
            .join("") ||
            empty("No networks available. Check Wi-Fi and location access.")) +
          btn("wifi-settings", "Open Windows Wi-Fi Settings", null, "soft")
        : sub === "bluetooth"
          ? ((radio.devices || [])
              .map((d) =>
                row(
                  d.name,
                  d.active ? "Connected" : "Paired",
                  "pair",
                  "",
                  d.active,
                  "bluetooth",
                ),
              )
              .join("") || empty("No paired devices reported.")) +
            btn("pair", "Pair or manage devices in Settings", null, "soft")
          : sub === "plan"
            ? plans
                .map((p) =>
                  row(
                    p.name,
                    p.active ? "Active" : "Switch plan",
                    "scheme",
                    p.id,
                    p.active,
                    "plan",
                  ),
                )
                .join("") || empty("No power plans reported.")
            : (outputs
                .map((o) =>
                  row(
                    o.name,
                    o.active ? "Active" : "Use this output",
                    "output",
                    o.id,
                    o.active,
                    "sound",
                  ),
                )
                .join("") || empty("No audio devices reported.")) +
              "<header>App volume</header>" +
              mixer
                .slice(0, 6)
                .map(a=>'<div class="device">'+icon("volume")+lines(a.name,a.muted?"Muted":Math.round(a.volume*100)+"%")+"</div>")
                .join("")) +
      "</div>");
    return;
  }
  const quiet = cfg.living.quiet;
  render(root,
    '<div class="cards">' +
    Object.keys(titles)
      .map(
        (k) =>
          '<section class="' +
          ((k === "sound" ? !volume.muted : radio[k]) ? "on" : "") +
          '">' +
          btn(
            "card",
            titles[k],
            "<strong>" + icon(k) + "</strong>" + lines(titles[k], labels[k]),
            "",
            k,
          ) +
          btn("more", titles[k] + " details", icon("right"), "", k) +
          "</section>",
      )
      .join("") +
    "</div>" +
    (brightness != null
      ? slider("brightness", "Brightness", brightness, "sun")
      : "") +
    (volume.level != null
      ? slider("volume", "Master volume", volume.level, "volume")
      : "") +
    '<div class="tiles">' +
    Object.entries({
      quiet: "Quiet",
      focus: "Safe mode",
      dark: "Colors",
      snip: "Screenshot",
      eyedropper: "Colour picker",
      night: "Night light",
      cast: "Cast",
      access: "Accessibility",
    })
      .map(([k, v]) =>
        btn(
          k,
          k === "quiet"
            ? "Quiet taskbar badges and Notch notifications"
            : k === "focus"
              ? "Screen-Share Safe Mode"
              : v,
          icon(k) + v,
          (k === "quiet" && quiet) ||
            (k === "focus" && cfg.safe)
            ? "accent"
            : "",
        ),
      )
      .join("") +
    "</div>" +
    "<footer>" +
    icon("battery") +
    esc(
      (stats.battery == null ? "" : stats.battery + "% · ") +
        (stats.charging
          ? "Charging"
          : stats.ac
            ? "AC power"
            : stats.remaining
              ? Math.floor(stats.remaining / 3600) +
                "h " +
                Math.floor((stats.remaining % 3600) / 60) +
                "m"
              : "On battery"),
    ) +
    '<span class="space"></span>' +
    ["lock", "settings", "power"].map((a) => btn(a, a, icon(a))).join("") +
    "</footer>");
  document
    .querySelectorAll(".slider input")
    .forEach((el) => el.parentNode.style.setProperty("--fill", el.value + "%"));
}
async function refresh() {
  const id = rev;
  await Promise.allSettled([
    call("networks").then((v) => (wifi = v)),
    call("plans").then((v) => (plans = v)),
    call("radios").then((v) => (radio = v)),
    invoke("audio_mixer_list").then((v) => (mixer = v)),
    sample(),
  ]);
  if (rev === id) quick();
}
function clipboard() {
  render(root,
    '<div class="row">' +
    search("Search what you copied") +
    tabs(["All", "Pictures", "Texts", "Files"], filter, "filter") +
    '</div><div class="vault"><div class="scroll" id="items"></div><section id="preview"></section></div><small class="hints">Enter　Paste　　 Ctrl + Enter　Copy　　 Ctrl + P　Pin　　 Del　Delete　　 Esc　Close</small>');
  $("#search").focus();
  preview();
}
const kind = (a) =>
  a.kind === "image" ? "Pictures" : a.kind === "file" ? "Files" : "Texts";
function preview() {
  if (!$("#items")) return;
  const q = $("#search").value.toLowerCase();
  visible = clips
    .filter(
      (a) =>
        (filter === "All" || kind(a) === filter) &&
        a.name.toLowerCase().includes(q),
    )
    .sort((a, b) => Number(b.pinned) - Number(a.pinned));
  index = Math.max(0, Math.min(visible.length - 1, index));
  render($("#items"),
    visible
      .map(
        (a, i) =>
          (!i || visible[i - 1].pinned !== a.pinned
            ? "<small>" + (a.pinned ? "Kept" : "Recent") + "</small>"
            : "") +
          btn(
            "clip",
            a.name,
            image(a.thumb, a.kind) + lines(a.name, a.kind),
            "device " + (index === i ? "selected" : ""),
            i,
          ),
      )
      .join("") ||
    empty(cfg.safe ? "Hidden in Safe Mode" : cfg.vault===false ? "Enable Clipboard Vault in Settings to capture items." : "No matching items"));
  $("#items .selected")?.scrollIntoView({ block: "nearest" });
  const a = visible[index];
  render($("#preview"), !a
    ? ""
    : '<div class="detail">' +
      (/^#[\da-f]{6}$/i.test(a.name)
        ? '<div class="swatch"></div>'
        : image(a.thumb, a.kind)) +
      "<p>" +
      esc(a.name) +
      '</p></div><div class="row">' +
      btn("paste", "Paste", null, "accent") +
      btn("copy", "Copy", icon("copy")) +
      btn(
        "pin",
        a.pinned ? "Unpin" : "Pin",
        icon("pin"),
        a.pinned ? "active" : "",
      ) +
      btn("delete", "Delete", icon("delete")) +
      "</div>");
  if ($(".swatch")) $(".swatch").style.backgroundColor = a.name;
}
async function reloadClips() {
  const token=rev;
  const data = cfg.vault===false ? [] : await vault("list");
  if(token!==rev || route!=="clipboard")return;
  clips = cfg.safe || cfg.vault===false ? [] : data;
  preview();
}
let group = "",
  pendingGroup = "",
  hover;
function thumbnails() {
  if (route !== "switch") return;
  const items = Array.from(
    document.querySelectorAll(".windows [data-do=activate]"),
    (el) => {
      const b = el.getBoundingClientRect();
      return { id: el.dataset.value, x: b.x + b.width / 2, y: b.y + 91 };
    },
  );
  call("thumbnails", cfg.living.thumbnails===false ? [] : items.filter(x=>x.x>0 && x.x<innerWidth));
}
function switcher() {
  render(root,
    '<div class="windows">' +
    running
      .map(
        (a, i) =>
          '<section class="' +
          (i === index ? "selected" : "") +
          '">' +
          btn("close", "Close window", icon("close"), "", a.id) +
          btn(
            "activate",
            a.name,
            "<b>" + esc(a.name) + "</b>" + image(a.icon, "app"),
            "",
            a.id,
          ) +
          "</section>",
      )
      .join("") +
    "</div>");
  if (!running.length)
    render(root, empty(
      cfg.safe ? "Hidden in Safe Mode" : "No windows to switch to",
    ));
  if (group)
    root.insertAdjacentHTML(
      "beforeend",
      '<div class="row">' +
        btn(
          "pin-app",
          cfg.pins.some((p) => p.target === group) ? "Unpin" : "Pin",
          null,
          "",
          group,
        ) +
        btn("launch", "Run", null, "", group) +
        "</div>",
    );
  $(".selected")?.scrollIntoView({ inline: "nearest" });
  if ($(".windows")) $(".windows").onscroll = thumbnails;
  requestAnimationFrame(thumbnails);
}
let serial = Promise.resolve();
async function show(key) {
  if (key === "commit") {
    if (route === "switch" && running[index])
      await act("activate", running[index].id);
    else if(route==="switch") await hide();
    return;
  }
  if (
    ["next", "previous"].includes(key) &&
    route === "switch" &&
    !document.hidden &&
    document.hasFocus()
  ) {
    index =
      (index + (key === "next" ? 1 : -1) + running.length) %
      (running.length || 1);
    switcher();
    return;
  }
  const token = ++rev;
  route = ["next", "previous"].includes(key) ? "switch" : key;
  root.className = "menu " + route;
  render(root, "");
  $("output").hidden = true;
  sub = "";
  all = false;
  filter = "All";
  index = 0;
  month = new Date();
  if (route === "start") {
    start();
    call("apps").then((a) => {
      apps = a;
      if (token === rev) results();
    });
  } else if (route === "tray-menu") {
    render(
      root,
      '<div class="tray-menu-list">' +
        btn("settings", "Open Settings", icon("settings") + "Open Settings", "device") +
        btn(
          "restore-taskbar",
          "Restore Native Taskbar",
          icon("switch") + "Restore Native Taskbar",
          "device",
        ) +
        btn("quit", "Quit Start Up", icon("power") + "Quit Start Up", "device danger") +
        "</div>",
    );
  } else if (route === "clipboard") {
    clipboard();
    reloadClips();
  } else if (route === "switch") {
    group = pendingGroup;
    pendingGroup = "";
    await tasks();
    if(token!==rev)return;
    if (group) {
      const ref =
        apps.find((a) => sameApp(a, { target: group })) ||
        cfg.pins.find((a) => sameApp(a, { target: group })) ||
        { target: group };
      running = running.filter((w) => sameApp(w, ref));
    }
    index =
      key === "previous"
        ? Math.max(0, running.length - 1)
        : key === "next" && running.length > 1
          ? 1
          : 0;
    switcher();
  } else if (route === "quick") {
    quick();
    refresh();
    call("brightness").then((v) => {
      brightness = v;
      if (token === rev) quick();
    });
  } else {
    hub();
    notifications();
    updateTimer();
  }
  if (["date", "hub", "start"].includes(route) && !cfg.safe) {
    invoke("shelf_action", { action: "list", ids: [] }).then((data) => {
      if (token !== rev || cfg.safe) return;
      files = data;
      route === "start" ? results() : drawer();
    });
  }
}
async function updateTimer(action = "snapshot", minutes) {
  timer = await invoke("focus_action", { action, minutes });
  focus();
}
async function act(a, v) {
  if (["start", "switch", "date", "hub", "quick", "clipboard"].includes(a))
    return open(a);
  if (
    [
      "settings",
      "restore-taskbar",
      "quit",
      "snip",
      "eyedropper",
      "launch",
      "activate",
      "reveal",
    ].includes(a)
  ) {
    clearTimeout(hover);
    if (menu) await hide();
    if (a === "reveal")
      return invoke("shelf_action", { action: "reveal", ids: [v] });
    if (a === "snip" || a === "eyedropper")
      await new Promise((r) => setTimeout(r, 140));
    return call(a, v);
  }
  if (a === "close") {
    await call(a, v);
    setTimeout(async () => {
      await tasks();
      if (route === "switch") {
        if (group) {
          const ref =
            apps.find((x) => sameApp(x, { target: group })) ||
            cfg.pins.find((x) => sameApp(x, { target: group })) ||
            { target: group };
          running = running.filter((w) => sameApp(w, ref));
        }
        switcher();
      }
    }, 250);
    return;
  }
  if (["prev", "next", "play", "mute", "output"].includes(a))
    return media(a === "output" ? "switch" : a, v || undefined);
  if (a === "all") {
    all = !all;
    return results();
  }
  if (a === "answer") {
    await invoke("inline_calc", { query: v, copy: true });
    return hide();
  }
  if (a === "power") return power();
  if (a === "confirm") {
    if (v === "lock") return call("system", v);
    return popup(
      "<b>Confirm " +
        esc(v) +
        "?</b>" +
        btn("execute", "Confirm", null, "accent", v) +
        btn("cancel", "Cancel"),
    );
  }
  if (a === "tray") {
    await call("system", a);
    return;
  }
  if (
    a === "execute" ||
    [
      "pair",
      "wifi-settings",
      "lock",
      "explorer",
      "night",
      "cast",
      "access",
      "dark",
    ].includes(a)
  ) {
    await call("system", a === "execute" ? v : a);
    if(menu && document.hasFocus()) await hide();
    return;
  }
  if (a === "pin-app") {
    cfg.pins = await call("pin", v);
    if (route === "start") results();
    else hide();
    return;
  }
  if (["left", "right", "today"].includes(a)) {
    month =
      a === "today"
        ? new Date()
        : new Date(
            month.getFullYear(),
            month.getMonth() + (a === "right" ? 1 : -1),
            1,
          );
    render($("#calendar"), calendar());
  }
  if (a === "timer") return updateTimer("start", Number(v));
  if (["reset", "toggle"].includes(a)) return updateTimer(a);
  if (a === "tab") {
    tab = v;
    drawer();
  }
  if (a === "dismiss" || a === "clear") {
    await phone(
      a === "clear" ? "clear_notifications" : "dismiss_notification",
      { id: messages[v]?.id },
    );
    return notifications();
  }
  if (a === "remove" || a === "done") {
    if (a === "remove") todos.splice(v, 1);
    else todos[v].done = !todos[v].done;
    save();
  }
  if (a === "back") {
    sub = "";
    quick();
  }
  if (a === "more") {
    if(v==="sound" && cfg.mediaEnabled===false)return call("system","sound");
    sub = v;
    quick();
    $("[data-do=back]")?.focus();
  }
  if (a === "refresh") return refresh();
  if (a === "card") {
    if(v==="sound" && cfg.mediaEnabled===false)return call("system","sound");
    if (v === "sound") return media("mute");
    if (v === "plan" || radio[v] == null) {
      sub = v;
      quick();
      return;
    }
    radio = await call("radios", v);
    quick();
  }
  if (a === "net" || a === "scheme") {
    await call(a === "net" ? "networks" : "plans", v);
    setTimeout(refresh, 800);
  }
  if (a === "quiet") {
    cfg.living.quiet = await call("quiet");
    quick();
  }
  if (a === "focus") {
    cfg.safe = await invoke("safe_mode", { enabled: !cfg.safe });
    quick();
  }
  if (a === "filter") {
    filter = v;
    index = 0;
    $(".tabs").replaceWith(document.createRange().createContextualFragment(tabs(
      ["All", "Pictures", "Texts", "Files"],
      filter,
      "filter",
    )));
    preview();
  }
  if (a === "clip") {
    index = +v;
    preview();
  }
  if (["paste", "copy", "pin", "delete"].includes(a) && visible[index]) {
    await vault(
      a === "delete" ? "remove" : a === "paste" ? "copy" : a,
      visible[index].id,
    );
    if (a === "paste") return call("paste");
    if (a === "copy") return hide();
    await reloadClips();
  }
}
function save() {
  localStorage.setItem("living-todos", JSON.stringify(todos));
  drawer();
}
root.onsubmit = async (e) => {
  e.preventDefault();
  const f = e.target,
    text = f.querySelector("input").value.trim();
  if (!text || cfg.safe) return;
  if (f.dataset.reply) {
    const n = messages[f.dataset.reply];
    await phone("notification_reply", {
      id: n.id,
      text,
      actionRevision: n.action_revision,
    });
    f.reset();
    error("Reply sent");
  } else {
    todos.push({ text, done: false });
    save();
  }
};
root.onclick = (e) => {
  const b = e.target.closest("button");
  $(".popup")?.remove();
  if(b && !menu && b.classList.contains("app") && cfg.living.bounce!==false && !matchMedia("(prefers-reduced-motion: reduce)").matches)b.animate([{transform:"translateY(0)"},{transform:"translateY(-4px)"},{transform:"translateY(0)"}],260);
  if (b?.dataset.do) act(b.dataset.do, b.dataset.value);
};
root.onmouseover = (e) => {
  if (menu || !matchMedia("(hover:hover)").matches) return;
  const item = e.target.closest(".item");
  if (!item || item.contains(e.relatedTarget) || !item.dataset.id) return;
  const ref =
    apps.find((x) => sameApp(x, { target: item.dataset.target })) ||
    cfg.pins.find((x) => sameApp(x, { target: item.dataset.target })) ||
    { target: item.dataset.target };
  if(running.filter(x=>sameApp(x,ref)).length<2)return;
  clearTimeout(hover);
  hover = setTimeout(() => call("group", item.dataset.target), 600);
};
root.onmouseout = (e) => {
  const item = e.target.closest(".item");
  if (item && !item.contains(e.relatedTarget)) clearTimeout(hover);
};
root.oncontextmenu = (e) => {
  e.preventDefault();
  if (!menu && e.target.closest('[data-do="tray"]')) {
    clearTimeout(hover);
    open("tray-menu");
    return;
  }
  const item = e.target.closest(".item");
  if (!item) return;
  const { target, id } = item.dataset;
  if (!menu) {
    clearTimeout(hover);
    call("group", target);
    return;
  }
  popup(
    btn("launch", "Run", null, "", target) +
      btn(
        "pin-app",
        cfg.pins.some((p) => p.target === target) ? "Unpin" : "Pin",
        null,
        "",
        target,
      ) +
      (id ? btn("close", "Close", null, "", id) : ""),
    item,
  );
};
root.oninput = (e) => {
  const el = e.target;
  if (el.id === "search") {
    index = 0;
    if (route === "clipboard") preview();
    else results();
  }
  if (el.closest(".slider")) {
    el.parentNode.style.setProperty("--fill", el.value + "%");
    el.nextElementSibling.textContent = el.value + "%";
  }
};
root.onchange = (e) => {
  const { id, value } = e.target;
  if (id === "volume" || id === "seek") media(id, +value);
  if (id === "brightness")
    call(id, +value).then((level) => {
      brightness = level;
      quick();
    });
};
root.onwheel = (e) => {
  if (e.target.closest("[data-do=quick]")) media(e.deltaY < 0 ? "up" : "down");
  else if (e.target.closest("#strip")) $("#strip").scrollLeft += e.deltaY;
};
document.onkeydown = (e) => {
  let cmd;
  if (e.key === "Escape") {
    if ($(".popup")) $(".popup").remove();
    else if (sub) {
      sub = "";
      quick();
    } else hide();
    return;
  }
  if (
    route === "switch" &&
    ["ArrowLeft", "ArrowRight", "Enter"].includes(e.key) &&
    running.length &&
    e.target.tagName !== "BUTTON"
  ) {
    e.preventDefault();
    if (e.key === "Enter") act("activate", running[index].id);
    else {
      index =
        (index + (e.key === "ArrowLeft" ? -1 : 1) + running.length) %
        running.length;
      switcher();
    }
    return;
  }
  if (route === "clipboard") {
    if (e.key === "Enter" && e.target.tagName !== "BUTTON")
      cmd = e.ctrlKey ? "copy" : "paste";
    if (e.key === "Delete" && e.target.id!=="search") cmd = "delete";
    if (e.ctrlKey && e.key.toLowerCase() === "p") cmd = "pin";
    if (["ArrowUp", "ArrowDown"].includes(e.key)) {
      index += e.key === "ArrowUp" ? -1 : 1;
      preview();
      e.preventDefault();
    }
  }
  if (route === "start" && e.target.id === "search" && e.key === "Enter")
    $("#results button:not([data-do=all])")?.click();
  if (cmd) {
    e.preventDefault();
    act(cmd);
  }
};
async function boot() {
  await listen("living:options",options);
  await listen("living:quiet", (v) => (cfg.living.quiet = v));
  if (menu) await listen("living:group", (path) => (pendingGroup = path));
  if (menu)
    await listen("living:open", (key) => {
      serial = serial.then(() => show(key)).catch(async e=>{
        error(e);
        if (["switch","next","previous","commit"].includes(key)) await hide();
      });
    });
  await options();
  await listen("living:pins", (p) => {
    cfg.pins = p;
    drawApps();
  });
  await listen("privacy:changed", (safe) => {
    cfg.safe = safe;
    clips = [];
    files = [];
    messages = [];
    running = [];
    visible = [];
    track = null;
    if (menu && safe && route !== "quick") {
      rev++;
      render(root, "");
      hide();
    } else if (!menu) bar();
  });
  if (!menu) {
    bar();
    async function beat() {
      await call("beat");
    }
    beat();
    setInterval(beat, 1800);
    if ($("#apps")) {
      tasks();
      setInterval(tasks, 2500);
      call("apps").then((a) => {
        apps = a;
        drawApps();
      });
    }
    if ($("#metrics") || $("#status")) {
      sample();
      setInterval(sample, 2400);
    }
    if ($("#status")) {
      const count = async () => {
        if (!$("#count")) return;
        const n =
          cfg.safe || cfg.living.quiet
            ? 0
            : await invoke("taskbar_phone_count");
        if ($("#count")) $("#count").textContent = n || "";
      };
      count();
      setInterval(count, 5000);
    }
  } else {
    await call("beat");
    await listen("clipboard:changed", () => {
      if (route === "clipboard" && !document.hidden) reloadClips();
    });
    window.onblur = () => {
      route = "";
      rev++;
      render(root, "");
    };
    setInterval(() => {
      if (cfg.living.timer!==false && cfg.focus!==false && (route === "hub" || route === "date")) updateTimer();
    }, 1000);
    setInterval(() => {
      if (route === "hub" || route === "date") notifications();
    }, 6000);
  }
  if (menu || ["music","island","docked"].includes(part)) {
    await listen("media:state", (s) => {
      track = cfg.safe
        ? null
        : s.sessions.find((t) => t.id === s.selected) || s.sessions[0];
      if ($("#music")) render($("#music button"), music());
      if ($("#player") && !$("#seek:active"))
        render($("#player"), music(true));
    });
    await listen("media:volume", (v) => {
      volume = v;
      if (route === "quick" && !sub && !$(".popup") && !$("input:active")) {
        const el = $("#volume");
        if (el) {
          el.value = v.level;
          el.parentNode.style.setProperty("--fill", v.level + "%");
          el.nextElementSibling.textContent = v.level + "%";
          render(el.previousElementSibling, icon(
            v.muted ? "mute" : "volume",
          ));
        } else quick();
      }
    });
    await listen("media:outputs", (v) => {
      outputs = v;
      if (route === "quick") quick();
    });
    media("refresh").catch(() => {});
  }
  setInterval(clock, 1000);
  setInterval(()=>{if(!cfg.living.manual)options()}, 15000);
}
boot().catch(error);
