// Browser demo for td_core (WASM live starter pack + live mini rule-pack mod).
// Uses original CC BY 4.0 cel-shaded chibi sprites (web/assets/) with procedural
// animation (breathing, attack lunge, hit-flash, death fade) and crisp cel VFX.

import { Engine } from "./engine.js";
import { ShaderVfx } from "./shaders.js";

const DIRS = ["right", "down", "left", "up"];
const DIR_VEC = [[1, 0], [0, 1], [-1, 0], [0, -1]];
const TPS = 30;

const $ = (id) => document.getElementById(id);
const cv = $("cv");
const ctx = cv.getContext("2d");
const vfx = new ShaderVfx($("fx"));

// Clean flat-shaded cel tile palette (top face, 3D front lip, subtle inner highlight)
const TILE_STYLE = {
  road:      { top: "#d5dce6", lip: "#aeb8c7", hi: "#edf2f8", grid: "rgba(38,52,72,0.12)" },
  ground:    { top: "#d5dce6", lip: "#aeb8c7", hi: "#edf2f8", grid: "rgba(38,52,72,0.12)" },
  platform:  { top: "#65b89a", lip: "#377863", hi: "#9be4c8", raised: true },
  high:      { top: "#65b89a", lip: "#377863", hi: "#9be4c8", raised: true },
  wall:      { top: "#384357", lip: "#1f2633", hi: "#4e5c75", raised: true },
  forbidden: { top: "#2c3545", lip: "#1a202b", hi: "#3f4b61", raised: true },
  water:     { top: "#3d95cf", lip: "#246796", hi: "#78c8f5" },
  spawn:     { top: "#e35468", lip: "#9e2d3f", hi: "#ff8c9b", badge: "SPAWN" },
  goal:      { top: "#2ea0e6", lip: "#1a689e", hi: "#7dd3fc", badge: "GOAL" },
  mud:       { top: "#c4945a", lip: "#8c6435", hi: "#e3b882" },
  ember:     { top: "#e8723a", lip: "#a6451b", hi: "#ffa773" },
  portal:    { top: "#8c5cf5", lip: "#5934b5", hi: "#c4a7ff", badge: "WARP" },
  shrine:    { top: "#ebc04d", lip: "#b08620", hi: "#ffe38c", badge: "BUFF" },
  hole:      { top: "#151a24", lip: "#0a0d14", hi: "#263042" },
};

// Manifest of all 28 original CC BY 4.0 chibi sprites in web/assets/
const SPRITE_MANIFEST = {
  "starter:player": [
    "knight", "blade", "lancer", "bowman", "pyro", "medic",
    "frost", "summoner", "courier", "sapper", "stone_idol",
  ],
  "starter:hostile": [
    "gloomling", "skitter", "brute", "thornshot", "wisp",
    "hexcaster", "bulwark", "hollow_king",
  ],
  "mini:player": [
    "unit_blade_striker", "unit_iron_bastion", "unit_lantern_medic",
    "unit_prism_caster", "unit_sky_archer",
  ],
  "mini:hostile": [
    "foe_sprinter", "foe_ironback", "foe_hornet", "foe_citadel_warden",
  ],
};

const SPRITES = new Map();      // key -> HTMLImageElement
const WHITE_FLASH = new Map();  // key -> HTMLCanvasElement (pure white silhouette for hit flash)

function spriteUrl(packKey, team, def) {
  const folder = team === "player" ? "units" : "enemies";
  return `assets/${packKey}/${folder}/${def}.png`;
}

function makeWhiteMask(img) {
  const c = document.createElement("canvas");
  c.width = img.naturalWidth || 256;
  c.height = img.naturalHeight || 256;
  const g = c.getContext("2d");
  g.drawImage(img, 0, 0);
  g.globalCompositeOperation = "source-atop";
  g.fillStyle = "#ffffff";
  g.fillRect(0, 0, c.width, c.height);
  return c;
}

function preloadSprites() {
  const jobs = [];
  for (const [group, ids] of Object.entries(SPRITE_MANIFEST)) {
    const [packKey, team] = group.split(":");
    for (const def of ids) {
      const key = `${packKey}:${team}:${def}`;
      const url = spriteUrl(packKey, team, def);
      jobs.push(new Promise((resolve) => {
        const img = new Image();
        img.onload = () => {
          SPRITES.set(key, img);
          WHITE_FLASH.set(key, makeWhiteMask(img));
          resolve(true);
        };
        img.onerror = () => resolve(false);
        img.src = url;
      }));
    }
  }
  return Promise.all(jobs);
}

function lookupSpriteKey(team, def) {
  const primary = S.mode === "starter" ? "starter" : "mini";
  const k1 = `${primary}:${team}:${def}`;
  if (SPRITES.has(k1)) return k1;
  const alt = primary === "starter" ? "mini" : "starter";
  const k2 = `${alt}:${team}:${def}`;
  if (SPRITES.has(k2)) return k2;
  return null;
}

const S = {
  mode: "starter",
  engine: null, rulesEngine: null, bundle: null, pack: null, rulesPack: null, rulepack: null,
  level: null, map: null, view: null,
  prev: new Map(), lastPos: new Map(), lastEnt: new Map(),
  attackPulse: new Map(), hitPulse: new Map(), dying: [],
  sel: null, facing: 0, speed: 1, paused: false,
  auto: false, replay: null, replayIdx: 0,
  rpFrame: 0, rpTimer: 0,
  acc: 0, hover: null, deployable: [], floaters: [],
  log: [], tile: 60, lastFrame: 0, frames: 0,
  spritesReady: false,
};

function isLiveMode() { return S.mode === "starter" || S.mode === "rulepack-live"; }
function activeEngine() { return S.mode === "rulepack-live" ? S.rulesEngine : S.engine; }
function activePack() { return S.mode === "rulepack-live" ? S.rulesPack : S.pack; }
function cmdName(base) { return S.mode === "rulepack-live" ? `ak_${base}` : base; }

function toast(msg) {
  const t = $("toast");
  t.textContent = msg;
  t.classList.add("show");
  clearTimeout(toast.h);
  toast.h = setTimeout(() => t.classList.remove("show"), 1800);
}

function addLog(text) {
  S.log.push(text);
  if (S.log.length > 60) S.log.shift();
  const el = $("log");
  el.textContent = S.log.join("\n");
  el.scrollTop = el.scrollHeight;
}

function unitName(i) { const p = activePack(); return p?.units?.[i]?.name || p?.units?.[i]?.id || "unit"; }
function enemyName(i) { const p = activePack(); return p?.enemies?.[i]?.name || p?.enemies?.[i]?.id || "enemy"; }
function pxOf(pos) { return [pos[0] * S.tile + S.tile * 0.5, pos[1] * S.tile + S.tile * 0.5]; }

function describe(ev) {
  switch (ev.event) {
    case "wave_started": return `t=${(ev.tick / TPS).toFixed(1)}s wave ${ev.wave + 1} starts`;
    case "spawned": return `t=${(ev.tick / TPS).toFixed(1)}s ${ev.label || enemyName(ev.def)} enters`;
    case "deployed": return `t=${(ev.tick / TPS).toFixed(1)}s ${ev.label || unitName(ev.def)} deployed at ${ev.at}`;
    case "retreated": return `t=${(ev.tick / TPS).toFixed(1)}s unit retreated`;
    case "summoned": return `t=${(ev.tick / TPS).toFixed(1)}s ${unitName(ev.def)} summoned`;
    case "skill_started": return `t=${(ev.tick / TPS).toFixed(1)}s skill activated`;
    case "died": return `t=${(ev.tick / TPS).toFixed(1)}s ${ev.team === "hostile" ? (ev.label || enemyName(ev.def)) : (ev.label || unitName(ev.def))} defeated`;
    case "leaked": return `t=${(ev.tick / TPS).toFixed(1)}s hostile reached goal (-${ev.cost})`;
    case "ended": return `battle ended: ${ev.outcome}`;
    default: return null;
  }
}

function handleEvents(events) {
  const now = performance.now();
  const T = S.tile;
  for (const ev of events) {
    const d = describe(ev);
    if (d) addLog(d);
    if (ev.event === "attack") {
      const a = S.lastPos.get(ev.src);
      const b = S.lastPos.get(ev.target);
      const dx = a && b ? b[0] - a[0] : 0;
      const dy = a && b ? b[1] - a[1] : 0;
      S.attackPulse.set(ev.src, { t: now, dx, dy });
      if (a && b) {
        const [x0, y0] = pxOf(a), [x1, y1] = pxOf(b);
        const srcEnt = S.lastEnt.get(ev.src);
        const col = srcEnt?.team === "hostile"
          ? [1.0, 0.36, 0.44, 0.96]
          : [0.30, 0.90, 1.0, 0.98];
        vfx.spawnSlash(x0, y0 - T * 0.08, x1, y1 - T * 0.08, T * 0.56, col, 210, 1.25);
      }
    } else if (ev.event === "damage" && ev.amount > 0) {
      S.hitPulse.set(ev.target, now);
      const p = S.lastPos.get(ev.target);
      if (p) {
        S.floaters.push({ x: p[0], y: p[1], text: Math.round(ev.amount), t: now, heal: false, crit: ev.killed });
        const [cx, cy] = pxOf(p);
        const col = ev.kind === "magical" ? [0.76, 0.44, 1.0, 1.0]
                  : ev.kind === "true" ? [1.0, 0.96, 0.62, 1.0]
                  : [1.0, 0.68, 0.22, 1.0];
        vfx.spawnRing(cx, cy - T * 0.06, T * (ev.killed ? 0.98 : 0.58), col, ev.killed ? 380 : 260, ev.killed ? 1.3 : 1.05);
        vfx.spawnBurst(cx, cy - T * 0.06, T * (ev.killed ? 0.95 : 0.52), col, ev.killed ? 360 : 240, ev.killed ? 1.3 : 1.0);
      }
    } else if (ev.event === "heal" && ev.amount > 0) {
      const p = S.lastPos.get(ev.target);
      if (p) {
        S.floaters.push({ x: p[0], y: p[1], text: "+" + Math.round(ev.amount), t: now, heal: true });
        const [cx, cy] = pxOf(p);
        vfx.spawnPulse(cx, cy, T * 0.72, [0.24, 0.96, 0.58, 0.95], 420, 1.1);
        vfx.spawnBurst(cx, cy - T * 0.1, T * 0.55, [0.46, 1.0, 0.74, 0.95], 300, 0.95);
      }
    } else if (ev.event === "skill_started") {
      const p = S.lastPos.get(ev.id);
      if (p) {
        const [cx, cy] = pxOf(p);
        vfx.spawnPulse(cx, cy, T * 1.25, [1.0, 0.84, 0.22, 1.0], 560, 1.35);
        vfx.spawnRing(cx, cy, T * 1.40, [0.36, 0.90, 1.0, 0.95], 460, 1.2);
        vfx.spawnBurst(cx, cy, T * 1.15, [1.0, 0.92, 0.45, 1.0], 420, 1.25);
      }
    } else if (ev.event === "deployed") {
      const [cx, cy] = pxOf(ev.at);
      vfx.spawnRing(cx, cy, T * 0.92, [0.30, 0.86, 1.0, 0.95], 360, 1.15);
      vfx.spawnBurst(cx, cy, T * 0.72, [0.65, 0.95, 1.0, 0.95], 300, 1.0);
    } else if (ev.event === "died") {
      const prevEnt = S.lastEnt.get(ev.id);
      if (prevEnt) {
        S.dying.push({ ent: prevEnt, pos: [...prevEnt.pos], t0: now, dur: 340 });
      }
    }
  }
}

function setView(view) {
  const now = performance.now();
  const nextIds = new Set(view.entities.map((e) => e.id));
  if (S.view) {
    for (const old of S.view.entities) {
      if (!nextIds.has(old.id) && !S.dying.some((d) => d.ent.id === old.id)) {
        S.dying.push({ ent: old, pos: [...old.pos], t0: now, dur: 320 });
      }
    }
  }
  S.prev = new Map();
  if (S.view) for (const e of S.view.entities) S.prev.set(e.id, e.pos);
  S.view = view;
  for (const e of view.entities) {
    S.lastPos.set(e.id, e.pos);
    S.lastEnt.set(e.id, e);
  }
}

function resizeStage(w, h) {
  const tile = Math.max(40, Math.min(82, Math.floor(1040 / w)));
  S.tile = tile;
  cv.width = tile * w;
  cv.height = tile * h;
  vfx.resize(cv.width, cv.height);
}

function levelInfo(id) { return activePack()?.levels?.find((l) => l.id === id); }

function populateLevels(levels, selectedId) {
  const sel = $("level");
  sel.textContent = "";
  for (const l of levels) {
    const o = document.createElement("option");
    o.value = l.id;
    o.textContent = l.name || l.id;
    sel.appendChild(o);
  }
  if (selectedId && levels.some((l) => l.id === selectedId)) sel.value = selectedId;
  else if (levels.length) sel.value = levels[0].id;
}

function resetVisualState() {
  S.prev = new Map();
  S.view = null;
  S.lastPos.clear();
  S.lastEnt.clear();
  S.attackPulse.clear();
  S.hitPulse.clear();
  S.dying = [];
  S.floaters = [];
  S.log = [];
  vfx.clear();
  $("log").textContent = "";
  $("banner").classList.remove("show");
}

function newStarterBattle(levelId, opts = {}) {
  S.mode = "starter";
  populateLevels(S.pack.levels, levelId);
  const resolved = $("level").value;
  S.level = levelInfo(resolved);
  const squad = opts.squad || S.level.suggested_squad;
  const r = S.engine.call({ cmd: "new_battle", level: resolved, squad, seed: opts.seed || 1 });
  if (!r.ok) { toast(r.error); return; }
  S.map = r.map;
  resetVisualState();
  setView(r.view);
  S.sel = null;
  S.acc = 0;
  S.replay = opts.replay || null;
  S.replayIdx = 0;
  $("replay").classList.toggle("on", !!S.replay);
  $("auto").disabled = false;
  $("replay").disabled = false;
  $("level").disabled = false;
  resizeStage(S.map.width, S.map.height);
  buildSquad();
  refreshInfo();
  updateBadge();
}

async function ensureRulesEngine(fresh = false) {
  if (!fresh && S.rulesEngine && S.rulesPack) return true;
  $("badge").textContent = "Loading Rule-Pack WASM (bundled mini data)...";
  try {
    S.rulesEngine = await Engine.fromUrl("dist/td_wasm_rules.wasm");
    if (!fresh) {
      const r = S.rulesEngine.call({ cmd: "ak_load_mini" });
      if (!r.ok) { toast(r.error); return false; }
      S.rulesPack = r.pack;
    }
    return true;
  } catch (e) {
    toast("Could not load dist/td_wasm_rules.wasm: " + e.message);
    return false;
  }
}

async function loadUserRuleDataFiles(fileList) {
  const files = {};
  let jsonCount = 0;
  for (const f of fileList) {
    const rel = (f.webkitRelativePath || f.name).replace(/\\/g, "/");
    if (!rel.toLowerCase().endsWith(".json")) continue;
    files[rel] = await f.text();
    jsonCount++;
  }
  if (!jsonCount) {
    toast("No .json files found in selected directory");
    return;
  }
  $("badge").textContent = `Loading ${jsonCount} local JSON files into Rule-Pack WASM...`;
  const ok = await ensureRulesEngine(true);
  if (!ok) return;
  const r = S.rulesEngine.call({ cmd: "ak_load_data", files });
  if (!r.ok) {
    toast("Load data failed: " + r.error);
    return;
  }
  if (r.pack && r.pack.levels?.length) {
    S.rulesPack = r.pack;
    $("mode").value = "rulepack-live";
    await newRulepackLiveBattle(S.rulesPack.levels[0].id);
    toast(`Loaded ${S.rulesPack.levels.length} level(s), ${r.rule_tables_loaded || 0} rule table(s)`);
  } else {
    // Only rule tables (data/*.json) were picked; keep mini dataset ready on top of them
    const m = S.rulesEngine.call({ cmd: "ak_load_mini" });
    if (m.ok) S.rulesPack = m.pack;
    toast(`Loaded ${r.rule_tables_loaded || 0} rule table(s) into WASM`);
  }
}

async function newRulepackLiveBattle(levelId, opts = {}) {
  const ready = await ensureRulesEngine();
  if (!ready) {
    $("mode").value = "starter";
    newStarterBattle(S.pack.levels[0].id);
    return false;
  }
  S.mode = "rulepack-live";
  populateLevels(S.rulesPack.levels, levelId || S.rulesPack.levels[0].id);
  const resolved = $("level").value;
  S.level = levelInfo(resolved);
  const r = S.rulesEngine.call({ cmd: "ak_new_battle", level: resolved, seed: opts.seed || 1 });
  if (!r.ok) { toast(r.error); return false; }
  S.map = r.map;
  resetVisualState();
  setView(r.view);
  S.sel = null;
  S.acc = 0;
  S.replay = null;
  S.replayIdx = 0;
  $("replay").classList.remove("on");
  $("auto").disabled = false;
  $("replay").disabled = true;
  $("level").disabled = false;
  resizeStage(S.map.width, S.map.height);
  buildSquad();
  refreshInfo();
  updateBadge();
  return true;
}

function startRulepackPlayback() {
  if (!S.rulepack) {
    toast("No pre-recorded rule-pack replay bundled");
    $("mode").value = "starter";
    return;
  }
  S.mode = "rulepack";
  S.auto = false;
  S.replay = null;
  $("auto").classList.remove("on");
  $("auto").disabled = true;
  $("replay").classList.remove("on");
  $("replay").disabled = true;
  populateLevels([{ id: "prerecorded", name: S.rulepack.title || "Pre-recorded Sample" }], "prerecorded");
  $("level").disabled = true;
  S.map = S.rulepack.map;
  S.rpFrame = 0;
  S.rpTimer = 0;
  resetVisualState();
  S.sel = null;
  resizeStage(S.map.width, S.map.height);
  applyRulepackFrame(0);
  buildSquad();
  refreshInfo();
  updateBadge();
}

function applyRulepackFrame(idx, quiet = false) {
  const frames = S.rulepack.frames;
  const f = frames[Math.min(idx, frames.length - 1)];
  setView(f.view);
  if (f.events && f.events.length) {
    if (quiet) {
      for (const ev of f.events) {
        const d = describe(ev);
        if (d) addLog(d);
      }
    } else {
      handleEvents(f.events);
    }
  }
  if (f.view.outcome !== "running") {
    $("bannerText").textContent = f.view.outcome === "won" ? "Rule-Pack Clear" : "Battle Complete";
    $("banner").classList.add("show");
  }
}

function updateBadge() {
  const label = S.mode === "rulepack"
    ? `Rule-Pack 预录回放（需自备数据包复现）· ${vfx.backendName}`
    : S.mode === "rulepack-live"
    ? `Rule-Pack 示例（自带原创数据，实时 WASM · ${S.level?.name || ""}）· Cel Chibi (CC BY 4.0) · ${vfx.backendName}`
    : `Starter Pack (td_core WASM) · Cel Chibi (CC BY 4.0) · ${vfx.backendName}`;
  $("badge").textContent = label;
}

function buildSquad() {
  const box = $("squad");
  box.textContent = "";
  const pack = activePack();
  (S.view?.squad || []).forEach((q, i) => {
    const d = document.createElement("div");
    d.className = "slot";
    d.dataset.unit = q.unit;
    const role = q.role || pack?.units?.find((u) => u.id === q.unit)?.class || "";
    const spKey = lookupSpriteKey("player", q.unit);
    const thumb = spKey
      ? `<img class="thumb" src="${SPRITES.get(spKey).src}" alt="">`
      : `<span class="g">${q.glyph}</span>`;
    d.innerHTML = `${thumb}<div class="meta"><div class="top"><span class="nm">${q.name || q.unit}</span><span class="c">${q.cost}</span></div>` +
      `<span class="s">[${i + 1}] ${role}</span></div><div class="cd"></div>`;
    if (isLiveMode()) d.addEventListener("click", () => selectSquad(q.unit));
    box.appendChild(d);
  });
}

function selectSquad(unit) {
  if (!isLiveMode()) return;
  const q = S.view.squad.find((s) => s.unit === unit);
  if (!q || q.entity !== 0) { toast("Unit is already on the field"); return; }
  S.sel = { kind: "squad", unit };
  refreshDeployable();
  refreshInfo();
}

function refreshDeployable() {
  if (isLiveMode() && S.sel?.kind === "squad") {
    const r = activeEngine().call({ cmd: cmdName("deployable"), unit: S.sel.unit });
    S.deployable = r.ok ? r.tiles : [];
  } else S.deployable = [];
}

function entityAt(x, y) {
  return S.view?.entities?.find((e) => e.team === "player" && e.tile && e.tile[0] === x && e.tile[1] === y);
}

function refreshInfo() {
  const box = $("info");
  const v = S.view;
  if (!S.sel || !v) { box.textContent = "Click a unit on the map."; return; }
  if (S.sel.kind === "squad") {
    const u = activePack().units.find((x) => x.id === S.sel.unit);
    box.innerHTML = `<b>${u.name}</b> (${u.class})<div class="row"><span>Cost</span><span>${u.cost}</span></div>` +
      `<div class="row"><span>Deploys on</span><span>${u.deploy}</span></div>` +
      `<div class="row"><span>Block</span><span>${u.block}</span></div>` +
      `<div class="hint">Click a highlighted tile to deploy.</div>`;
    return;
  }
  const e = v.entities.find((x) => x.id === S.sel.id);
  if (!e) { S.sel = null; box.textContent = "Click a unit on the map."; return; }
  let html = `<b>${e.name || e.def}</b><div class="row"><span>HP</span><span>${Math.ceil(e.hp)} / ${Math.ceil(e.max_hp)}</span></div>`;
  if (e.shield > 0) html += `<div class="row"><span>Shield</span><span>${Math.ceil(e.shield)}</span></div>`;
  if (e.buffs?.length) html += `<div class="row"><span>Buffs</span><span>${e.buffs.map((b) => b.id + (b.stacks > 1 ? "x" + b.stacks : "")).join(", ")}</span></div>`;
  (e.skills || []).forEach((s, i) => {
    html += `<div class="row"><span>${s.name || s.id}</span><span>${s.active ? "active" : Math.floor(s.sp) + "/" + Math.floor(s.sp_cost)}</span></div>`;
    if (isLiveMode() && s.manual) html += `<button data-skill="${i}" ${s.ready ? "" : "disabled"}>Use ${s.name || s.id}</button>`;
  });
  if (isLiveMode() && e.team === "player" && v.squad.some((q) => q.entity === e.id)) {
    html += `<button data-retreat="1">Retreat</button>`;
  }
  box.innerHTML = html;
  box.querySelectorAll("[data-skill]").forEach((b) => b.addEventListener("click", () => {
    send({ cmd: "skill", at: e.tile, slot: +b.dataset.skill });
  }));
  box.querySelectorAll("[data-retreat]").forEach((b) => b.addEventListener("click", () => {
    send({ cmd: "retreat", at: e.tile });
    S.sel = null;
  }));
}

function send(command) {
  const eng = activeEngine();
  const r = eng.call({ cmd: cmdName("apply"), command });
  if (!r.ok) {
    const reason = r.reject ? String(r.reject.reason).replaceAll("_", " ") : r.error;
    toast("Rejected: " + reason);
    return false;
  }
  const v = eng.call({ cmd: cmdName("view") });
  if (v.ok) setView(v.view);
  return true;
}

// ---- simulation loop -------------------------------------------------------

function advance(n, quiet = false) {
  if (S.mode === "rulepack") {
    const stepStride = Math.max(1, Math.round(n / (S.rulepack.stride || 6)));
    for (let k = 0; k < stepStride && S.rpFrame + 1 < S.rulepack.frames.length; k++) {
      S.rpFrame++;
      applyRulepackFrame(S.rpFrame, quiet);
    }
    return;
  }
  const eng = activeEngine();
  let events = [];
  while (n > 0 && S.view.outcome === "running") {
    let chunk = n;
    if (S.replay && S.mode === "starter") {
      const cmds = S.replay.commands;
      while (S.replayIdx < cmds.length && cmds[S.replayIdx].tick <= S.view.tick) {
        const c = { ...cmds[S.replayIdx] };
        delete c.tick;
        eng.call({ cmd: "apply", command: c });
        S.replayIdx++;
      }
      chunk = 1;
    } else if (S.auto) {
      if (S.view.tick % 6 === 0) eng.call({ cmd: cmdName("ai") });
      chunk = Math.min(n, 6 - (S.view.tick % 6));
    }
    const r = eng.call({ cmd: cmdName("step"), ticks: chunk });
    if (!r.ok) { toast(r.error); S.paused = true; return; }
    events = events.concat(r.events);
    setView(r.view);
    n -= chunk;
  }
  if (quiet) {
    for (const ev of events) {
      const d = describe(ev);
      if (d) addLog(d);
    }
  } else {
    handleEvents(events);
  }
  if (S.view.outcome !== "running") {
    $("bannerText").textContent = S.view.outcome === "won" ? "Victory" : "Defeat";
    $("banner").classList.add("show");
  }
}

function frame(now) {
  requestAnimationFrame(frame);
  if (!S.view) return;
  const dt = Math.min(100, now - (S.lastFrame || now));
  S.lastFrame = now;
  if (!S.paused && S.view.outcome === "running") {
    if (S.mode === "rulepack") {
      S.rpTimer += (dt / 1000) * TPS * S.speed;
      const stride = S.rulepack.stride || 6;
      while (S.rpTimer >= stride && S.rpFrame + 1 < S.rulepack.frames.length) {
        S.rpTimer -= stride;
        S.rpFrame++;
        applyRulepackFrame(S.rpFrame);
      }
    } else {
      S.acc += (dt / 1000) * TPS * S.speed;
      const n = Math.floor(S.acc);
      if (n > 0) {
        S.acc -= n;
        advance(Math.min(n, 60));
      }
    }
  }
  S.frames++;
  if (S.sel?.kind === "squad" && S.frames % 8 === 0) refreshDeployable();
  refreshHud();
  if (S.frames % 3 === 0) { refreshSquad(); if (S.sel?.kind === "entity") refreshInfo(); }
  const alpha = S.paused || S.view.outcome !== "running" ? 1
    : S.mode === "rulepack" ? Math.min(1, S.rpTimer / (S.rulepack?.stride || 6)) : S.acc;
  draw(alpha, now);
  vfx.render(now, S.view.projectiles, S.tile);
}

function refreshHud() {
  const v = S.view;
  $("cost").textContent = Math.floor(v.cost);
  $("lives").textContent = `${v.lives}/${v.max_lives}`;
  $("wave").textContent = `${v.wave}/${v.total_waves}`;
  $("left").textContent = v.enemies_remaining;
  $("time").textContent = Number(v.seconds).toFixed(1);
  $("facing").textContent = DIRS[S.facing];
}

function refreshSquad() {
  const slots = $("squad").children;
  (S.view?.squad || []).forEach((q, i) => {
    const el = slots[i];
    if (!el) return;
    el.classList.toggle("sel", S.sel?.kind === "squad" && S.sel.unit === q.unit);
    el.classList.toggle("dim", q.entity !== 0 || !q.affordable);
    const cd = el.querySelector(".cd");
    const total = activePack()?.units?.find((u) => u.id === q.unit)?.redeploy || 20;
    cd.style.width = q.cooldown_seconds > 0 ? Math.min(100, (q.cooldown_seconds / total) * 100) + "%" : "0";
  });
}

// ---- cel-shaded flat tactical tiles & chibi sprite rendering ---------------

function styleOfTile(i) {
  const id = S.map.tiles[i];
  if (TILE_STYLE[id]) return { id, ...TILE_STYLE[id] };
  const d = S.map.deploy[i];
  if (d === "ground") return { id: "ground", ...TILE_STYLE.ground };
  if (d === "high" || d === "any") return { id: "high", ...TILE_STYLE.high };
  return S.map.walkable[i] ? { id: "road", ...TILE_STYLE.road } : { id: "wall", ...TILE_STYLE.wall };
}

function drawTileCell(x, y, T, idx, now) {
  const st = styleOfTile(idx);
  const px = x * T;
  const py = y * T;
  const pad = 1.5;
  const lipH = st.raised ? Math.max(5, Math.round(T * 0.13)) : Math.max(3, Math.round(T * 0.07));
  const w = T - pad * 2;
  const h = T - pad * 2;

  // Base 3D cel lip
  ctx.fillStyle = st.lip;
  ctx.beginPath();
  ctx.roundRect(px + pad, py + pad, w, h, 5);
  ctx.fill();

  // Flat cel top face
  ctx.fillStyle = st.top;
  ctx.beginPath();
  ctx.roundRect(px + pad, py + pad, w, h - lipH, 5);
  ctx.fill();

  // Crisp top highlight bevel
  ctx.fillStyle = st.hi;
  ctx.fillRect(px + pad + 4, py + pad + 1.5, w - 8, 2.2);

  // Subtle deployable grid tick marks for ground/platform
  const dep = S.map.deploy[idx];
  if (dep === "ground" || dep === "high" || dep === "any") {
    ctx.strokeStyle = dep === "ground" ? "rgba(42,60,86,0.18)" : "rgba(255,255,255,0.26)";
    ctx.lineWidth = 1.2;
    const m = 6;
    const bx = px + pad + m, by = py + pad + m, bw = w - m * 2, bh = h - lipH - m * 2;
    const c = 5;
    ctx.beginPath();
    ctx.moveTo(bx, by + c); ctx.lineTo(bx, by); ctx.lineTo(bx + c, by);
    ctx.moveTo(bx + bw - c, by); ctx.lineTo(bx + bw, by); ctx.lineTo(bx + bw, by + c);
    ctx.moveTo(bx, by + bh - c); ctx.lineTo(bx, by + bh); ctx.lineTo(bx + c, by + bh);
    ctx.moveTo(bx + bw - c, by + bh); ctx.lineTo(bx + bw, by + bh); ctx.lineTo(bx + bw, by + bh - c);
    ctx.stroke();
  }

  // Crisp cel motifs on special tiles
  const cx = px + T * 0.5;
  const cy = py + (T - lipH) * 0.5;
  if (st.id === "spawn") {
    ctx.strokeStyle = "#fff1f2";
    ctx.lineWidth = 2.4;
    ctx.beginPath();
    ctx.arc(cx, cy, T * 0.24, 0, Math.PI * 2);
    ctx.stroke();
    ctx.fillStyle = "#fff1f2";
    ctx.beginPath();
    ctx.moveTo(cx - T * 0.08, cy - T * 0.11);
    ctx.lineTo(cx + T * 0.13, cy);
    ctx.lineTo(cx - T * 0.08, cy + T * 0.11);
    ctx.closePath();
    ctx.fill();
  } else if (st.id === "goal") {
    ctx.fillStyle = "#effaff";
    ctx.beginPath();
    ctx.moveTo(cx, cy - T * 0.23);
    ctx.lineTo(cx + T * 0.18, cy - T * 0.11);
    ctx.lineTo(cx + T * 0.14, cy + T * 0.11);
    ctx.lineTo(cx, cy + T * 0.23);
    ctx.lineTo(cx - T * 0.14, cy + T * 0.11);
    ctx.lineTo(cx - T * 0.18, cy - T * 0.11);
    ctx.closePath();
    ctx.fill();
  } else if (st.id === "portal") {
    const pulse = 0.88 + 0.12 * Math.sin(now * 0.005);
    ctx.strokeStyle = "#ede9fe";
    ctx.lineWidth = 2.2;
    ctx.beginPath();
    ctx.arc(cx, cy, T * 0.24 * pulse, 0, Math.PI * 2);
    ctx.stroke();
    ctx.beginPath();
    ctx.arc(cx, cy, T * 0.12 * pulse, 0, Math.PI * 2);
    ctx.stroke();
  } else if (st.id === "shrine") {
    ctx.fillStyle = "#fffbe0";
    ctx.beginPath();
    for (let k = 0; k < 8; k++) {
      const ang = k * Math.PI * 0.25;
      const rr = k % 2 === 0 ? T * 0.22 : T * 0.09;
      const sx = cx + Math.cos(ang) * rr, sy = cy + Math.sin(ang) * rr;
      if (k === 0) ctx.moveTo(sx, sy); else ctx.lineTo(sx, sy);
    }
    ctx.closePath();
    ctx.fill();
  } else if (st.id === "mud" || st.id === "water") {
    ctx.strokeStyle = st.id === "water" ? "rgba(255,255,255,0.45)" : "rgba(74,48,18,0.28)";
    ctx.lineWidth = 1.8;
    ctx.beginPath();
    ctx.moveTo(cx - T * 0.20, cy - T * 0.06);
    ctx.quadraticCurveTo(cx - T * 0.06, cy - T * 0.14, cx + T * 0.08, cy - T * 0.06);
    ctx.moveTo(cx - T * 0.12, cy + T * 0.10);
    ctx.quadraticCurveTo(cx + T * 0.02, cy + T * 0.02, cx + T * 0.18, cy + T * 0.10);
    ctx.stroke();
  }

  // Crisp ink border around every tile
  ctx.strokeStyle = "rgba(15, 22, 34, 0.42)";
  ctx.lineWidth = 1.2;
  ctx.beginPath();
  ctx.roundRect(px + pad, py + pad, w, h, 5);
  ctx.stroke();
}

function drawChibiUnit(cx, cy, T, e, now, isSelected, fadeAlpha = 1.0, deathProg = 0.0) {
  const isAlly = e.team === "player";
  const isBoss = !isAlly && (e.max_hp >= 5000 || e.def === "hollow_king" || e.def === "foe_citadel_warden");
  const skillActive = (e.skills || []).some((s) => s.active);

  // Procedural motion parameters
  const atk = S.attackPulse.get(e.id);
  const atkElapsed = atk ? now - atk.t : 9999;
  const atkPhase = atkElapsed < 220 ? Math.sin((atkElapsed / 220) * Math.PI) : 0;

  const hitT = S.hitPulse.get(e.id);
  const hitElapsed = hitT ? now - hitT : 9999;
  const hitFlash = hitElapsed < 140 ? 1 - hitElapsed / 140 : 0;

  const breath = Math.sin(now * 0.0052 + e.id * 1.9);
  const moving = !isAlly && !e.blocked_by && deathProg === 0;
  const walkBob = moving ? Math.abs(Math.sin(now * 0.015 + e.id * 1.3)) * T * 0.075 : 0;
  const walkTilt = moving ? Math.sin(now * 0.015 + e.id * 1.3) * 0.055 : 0;
  const hoverY = e.flying ? -T * 0.22 + Math.sin(now * 0.007 + e.id) * 3.5 : 0;

  // Facing direction: allies respect e.dir (default right); enemies flip based on movement
  let flipX = false;
  if (isAlly) {
    flipX = e.dir === "left";
  } else {
    const prev = S.prev.get(e.id);
    if (prev && Math.abs(e.pos[0] - prev[0]) > 0.001) {
      // Enemy sprites are drawn facing slightly left by default
      flipX = (e.pos[0] - prev[0]) > 0;
    } else if (e.dir === "right") {
      flipX = true;
    }
  }

  // Attack lunge offset toward target
  let lungeX = 0, lungeY = 0;
  if (atkPhase > 0 && atk) {
    const len = Math.hypot(atk.dx, atk.dy) || 1;
    lungeX = (atk.dx / len) * atkPhase * T * 0.20;
    lungeY = (atk.dy / len) * atkPhase * T * 0.14;
  }
  const lungeTilt = atkPhase * (flipX ? -0.14 : 0.14);
  const recoilX = hitFlash * (isAlly ? -2.5 : 2.5);

  const footY = cy + T * 0.30;

  ctx.save();
  ctx.globalAlpha = fadeAlpha;

  // 1. Crisp ground ring / skill magic circle & contact shadow
  if (isAlly && (skillActive || isSelected)) {
    const ringR = T * (skillActive ? 0.44 : 0.40);
    ctx.strokeStyle = skillActive ? "#ffd94a" : "#4cc9ff";
    ctx.lineWidth = skillActive ? 2.8 : 2.2;
    ctx.beginPath();
    ctx.ellipse(cx, footY, ringR, ringR * 0.44, 0, 0, Math.PI * 2);
    ctx.stroke();
    if (skillActive) {
      ctx.fillStyle = "rgba(255, 217, 74, 0.22)";
      ctx.fill();
    }
  } else if (isBoss) {
    ctx.strokeStyle = "rgba(255, 84, 102, 0.78)";
    ctx.lineWidth = 2.4;
    ctx.beginPath();
    ctx.ellipse(cx, footY, T * 0.46, T * 0.20, 0, 0, Math.PI * 2);
    ctx.stroke();
  }

  // Crisp cel oval shadow under feet
  ctx.fillStyle = e.flying ? "rgba(10, 16, 28, 0.28)" : "rgba(10, 16, 28, 0.42)";
  ctx.beginPath();
  const shW = T * (isBoss ? 0.40 : e.flying ? 0.24 : 0.32);
  ctx.ellipse(cx, footY, shW, shW * 0.34, 0, 0, Math.PI * 2);
  ctx.fill();

  // Facing indicator chevron on ground for allies
  if (isAlly && deathProg === 0) {
    const dv = DIR_VEC[Math.max(0, DIRS.indexOf(e.dir || "right"))];
    ctx.fillStyle = skillActive ? "#ffe066" : "#56ccff";
    ctx.strokeStyle = "#102033";
    ctx.lineWidth = 1.4;
    ctx.beginPath();
    ctx.moveTo(cx + dv[0] * T * 0.46, footY + dv[1] * T * 0.26);
    ctx.lineTo(cx + dv[0] * T * 0.32 - dv[1] * T * 0.11, footY + dv[1] * T * 0.16 + dv[0] * T * 0.08);
    ctx.lineTo(cx + dv[0] * T * 0.32 + dv[1] * T * 0.11, footY + dv[1] * T * 0.16 - dv[0] * T * 0.08);
    ctx.closePath();
    ctx.fill();
    ctx.stroke();
  }

  // 2. Draw cel-shaded chibi sprite with procedural squash/stretch, lunge, flash & death dissolve
  const spKey = lookupSpriteKey(e.team, e.def);
  const baseScale = isBoss ? 1.46 : isAlly ? 1.24 : 1.08;
  const extraScale = e.def === "lancer" ? 1.14 : 1.0;
  const spriteSize = T * baseScale * extraScale;
  const sx = (1 - breath * 0.022 + atkPhase * 0.06) * (1 - deathProg * 0.18);
  const sy = (1 + breath * 0.032 - atkPhase * 0.04) * (1 + deathProg * 0.08);

  const drawX = cx + lungeX + recoilX;
  const drawY = footY + hoverY - walkBob + lungeY - deathProg * T * 0.26;

  ctx.save();
  ctx.translate(drawX, drawY);
  ctx.rotate(walkTilt + lungeTilt);
  ctx.scale(flipX ? -sx : sx, sy);

  if (spKey) {
    const img = SPRITES.get(spKey);
    ctx.drawImage(img, -spriteSize * 0.5, -spriteSize * 0.94, spriteSize, spriteSize);
    const flash = Math.max(hitFlash, deathProg > 0 ? Math.max(0, 1 - deathProg * 2.5) * 0.85 : 0);
    if (flash > 0.05) {
      const mask = WHITE_FLASH.get(spKey);
      if (mask) {
        ctx.save();
        ctx.globalAlpha = fadeAlpha * Math.min(0.92, flash * 0.88);
        ctx.drawImage(mask, -spriteSize * 0.5, -spriteSize * 0.94, spriteSize, spriteSize);
        ctx.restore();
      }
    }
  } else {
    // Crisp cel badge fallback for external packs with custom IDs
    const r = T * 0.36;
    ctx.fillStyle = isAlly ? "#2c7be5" : "#e3495b";
    ctx.strokeStyle = "#111827";
    ctx.lineWidth = 2.2;
    ctx.beginPath();
    ctx.arc(0, -r, r, 0, Math.PI * 2);
    ctx.fill();
    ctx.stroke();
    ctx.fillStyle = "#ffffff";
    ctx.font = `700 ${Math.round(T * 0.26)}px system-ui`;
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText(e.glyph || "?", 0, -r);
  }
  ctx.restore();

  // 3. Crisp dark-outlined HP bar, shield bar & skill ready badge (only while alive)
  if (deathProg === 0) {
    const barW = T * (isBoss ? 0.92 : 0.72);
    const barY = drawY - spriteSize * 0.92 - 6;
    hpBar(cx - barW * 0.5, barY, barW, Math.max(0, Math.min(1, e.hp / Math.max(1, e.max_hp))),
          isAlly ? "#34e38d" : isBoss ? "#ff4d6d" : "#ff6b52");
    if (e.shield > 0) {
      hpBar(cx - barW * 0.5, barY - 6, barW, Math.min(1, e.shield / Math.max(1, e.max_hp)), "#66d1ff");
    }
    if (isAlly && (e.skills || []).some((s) => s.ready)) {
      ctx.fillStyle = "#ffe047";
      ctx.strokeStyle = "#1a1f2b";
      ctx.lineWidth = 1.6;
      ctx.beginPath();
      ctx.arc(cx + barW * 0.5 + 4, barY + 2, 4.8, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();
    }
    if (e.buffs?.length) {
      ctx.fillStyle = "#ffd65c";
      ctx.fillRect(cx - barW * 0.5, footY + 4, Math.min(barW, e.buffs.length * 7), 3.5);
    }
  }

  ctx.restore();
}

function lerpPos(e, alpha) {
  const p = S.prev.get(e.id);
  if (!p || e.team === "player") return e.pos;
  return [p[0] + (e.pos[0] - p[0]) * alpha, p[1] + (e.pos[1] - p[1]) * alpha];
}

function hpBar(x, y, w, ratio, color) {
  ctx.fillStyle = "#111722";
  ctx.beginPath();
  ctx.roundRect(x - 1, y - 1, w + 2, 7, 3);
  ctx.fill();
  ctx.fillStyle = "#263042";
  ctx.fillRect(x, y, w, 5);
  ctx.fillStyle = color;
  ctx.fillRect(x, y, Math.max(0, w * ratio), 5);
}

function draw(alpha, now) {
  const T = S.tile, m = S.map, v = S.view;
  ctx.fillStyle = "#141b26";
  ctx.fillRect(0, 0, cv.width, cv.height);

  // 1. Flat-shaded cel tiles
  for (let y = 0; y < m.height; y++) {
    for (let x = 0; x < m.width; x++) {
      drawTileCell(x, y, T, y * m.width + x, now);
    }
  }

  // 2. Crisp tactical route lines with directional chevrons
  ctx.save();
  ctx.strokeStyle = "rgba(255, 108, 108, 0.42)";
  ctx.lineWidth = 2.6;
  ctx.lineCap = "round";
  ctx.lineJoin = "round";
  ctx.setLineDash([8, 7]);
  ctx.lineDashOffset = -(now * 0.025) % 15;
  for (const pts of Object.values(m.routes || {})) {
    ctx.beginPath();
    pts.forEach((p, i) => {
      const px = p[0] * T + T * 0.5, py = p[1] * T + T * 0.46;
      if (i) ctx.lineTo(px, py); else ctx.moveTo(px, py);
    });
    ctx.stroke();
  }
  ctx.restore();

  // Teleport links
  for (const [a, b] of m.teleports || []) {
    ctx.strokeStyle = "rgba(184, 140, 255, 0.78)";
    ctx.lineWidth = 2.6;
    ctx.beginPath();
    ctx.moveTo(a[0] * T + T * 0.5, a[1] * T + T * 0.46);
    ctx.lineTo(b[0] * T + T * 0.5, b[1] * T + T * 0.46);
    ctx.stroke();
  }

  // 3. Clean cel deployable & attack range overlays
  const rangeTiles = (offsets, tx, ty) => {
    ctx.fillStyle = "rgba(66, 194, 255, 0.24)";
    ctx.strokeStyle = "rgba(110, 214, 255, 0.90)";
    ctx.lineWidth = 2;
    for (const [dx, dy] of offsets) {
      const x = tx + dx, y = ty + dy;
      if (x < 0 || y < 0 || x >= m.width || y >= m.height) continue;
      ctx.beginPath();
      ctx.roundRect(x * T + 3, y * T + 3, T - 6, T - 9, 4);
      ctx.fill();
      ctx.stroke();
    }
  };
  if (S.sel?.kind === "squad") {
    for (const [x, y] of S.deployable) {
      ctx.fillStyle = "rgba(66, 227, 152, 0.26)";
      ctx.strokeStyle = "#52f0a8";
      ctx.lineWidth = 2.2;
      ctx.beginPath();
      ctx.roundRect(x * T + 3, y * T + 3, T - 6, T - 9, 4);
      ctx.fill();
      ctx.stroke();
    }
    if (S.hover && S.deployable.some((t) => t[0] === S.hover[0] && t[1] === S.hover[1])) {
      const u = activePack().units.find((x) => x.id === S.sel.unit);
      if (u?.ranges) rangeTiles(u.ranges[S.facing], S.hover[0], S.hover[1]);
    }
  } else if (S.sel?.kind === "entity") {
    const e = v.entities.find((x) => x.id === S.sel.id);
    if (e && e.range?.length && e.tile) {
      rangeTiles(e.range.map((r) => [r[0] - e.tile[0], r[1] - e.tile[1]]), e.tile[0], e.tile[1]);
    }
  }

  // 4. Depth-sorted chibi sprites (ground by Y, then flying on top) + dying fade ghosts
  S.dying = S.dying.filter((d) => now - d.t0 < d.dur);
  const drawList = [];
  for (const d of S.dying) {
    const prog = Math.min(1, (now - d.t0) / d.dur);
    drawList.push({
      ent: d.ent,
      pos: d.pos,
      flying: !!d.ent.flying,
      isSel: false,
      fade: 1 - prog,
      deathProg: prog,
    });
  }
  for (const e of v.entities) {
    drawList.push({
      ent: e,
      pos: lerpPos(e, alpha),
      flying: !!e.flying,
      isSel: S.sel?.kind === "entity" && S.sel.id === e.id,
      fade: 1,
      deathProg: 0,
    });
  }
  drawList.sort((a, b) => (Number(a.flying) - Number(b.flying)) || (a.pos[1] - b.pos[1]));
  for (const item of drawList) {
    const cx = item.pos[0] * T + T * 0.5;
    const cy = item.pos[1] * T + T * 0.5;
    drawChibiUnit(cx, cy, T, item.ent, now, item.isSel, item.fade, item.deathProg);
  }

  // 5. Crisp projectile cores (amplified by WebGL cel streaks on #fx)
  for (const p of v.projectiles || []) {
    const px = p.pos[0] * T + T * 0.5;
    const py = p.pos[1] * T + T * 0.5;
    ctx.fillStyle = "#ffffff";
    ctx.strokeStyle = p.team === "player" ? "#26d0ff" : "#ff4d63";
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.arc(px, py, 3.6, 0, Math.PI * 2);
    ctx.fill();
    ctx.stroke();
  }

  // 6. Crisp outlined floating combat numbers
  S.floaters = S.floaters.filter((f) => now - f.t < 820);
  for (const f of S.floaters) {
    const k = (now - f.t) / 820;
    const fx = f.x * T + T * 0.5;
    const fy = f.y * T + T * 0.5 - T * 0.52 - k * T * 0.56;
    ctx.save();
    ctx.globalAlpha = 1 - Math.max(0, (k - 0.55) / 0.45);
    const sz = Math.round(T * (f.crit ? 0.34 : 0.28));
    ctx.font = `800 ${sz}px "Segoe UI", system-ui, sans-serif`;
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.lineWidth = 3.5;
    ctx.strokeStyle = "#101622";
    ctx.strokeText(String(f.text), fx, fy);
    ctx.fillStyle = f.heal ? "#5ef2a0" : f.crit ? "#ff7a8a" : "#ffe66b";
    ctx.fillText(String(f.text), fx, fy);
    ctx.restore();
  }
}

// ---- input -----------------------------------------------------------------

function tileFromEvent(ev) {
  const r = cv.getBoundingClientRect();
  const x = Math.floor(((ev.clientX - r.left) * (cv.width / r.width)) / S.tile);
  const y = Math.floor(((ev.clientY - r.top) * (cv.height / r.height)) / S.tile);
  if (x < 0 || y < 0 || x >= S.map.width || y >= S.map.height) return null;
  return [x, y];
}

cv.addEventListener("mousemove", (ev) => { S.hover = S.map ? tileFromEvent(ev) : null; });
cv.addEventListener("mouseleave", () => { S.hover = null; });
cv.addEventListener("contextmenu", (ev) => { ev.preventDefault(); S.facing = (S.facing + 1) % 4; });
cv.addEventListener("click", (ev) => {
  const t = tileFromEvent(ev);
  if (!t || !S.view) return;
  const here = entityAt(t[0], t[1]);
  if (isLiveMode() && S.sel?.kind === "squad" && !here) {
    if (send({ cmd: "deploy", unit: S.sel.unit, at: t, dir: DIRS[S.facing] })) {
      const placed = entityAt(t[0], t[1]);
      S.sel = placed ? { kind: "entity", id: placed.id } : null;
    }
  } else if (here) {
    S.sel = { kind: "entity", id: here.id };
  } else {
    const enemy = S.view.entities.find((e) => e.team === "hostile" && Math.hypot(e.pos[0] - t[0], e.pos[1] - t[1]) < 0.65);
    S.sel = enemy ? { kind: "entity", id: enemy.id } : null;
  }
  refreshInfo();
});

window.addEventListener("keydown", (ev) => {
  if (ev.target.tagName === "SELECT") return;
  if (ev.key === " ") { ev.preventDefault(); togglePause(); }
  else if (ev.key === "r" || ev.key === "R") S.facing = (S.facing + 1) % 4;
  else if (ev.key === "Escape") { S.sel = null; refreshInfo(); }
  else if (/^[1-9]$/.test(ev.key) && S.view && isLiveMode()) {
    const q = S.view.squad[+ev.key - 1];
    if (q) selectSquad(q.unit);
  }
});

function togglePause() {
  S.paused = !S.paused;
  $("pause").textContent = S.paused ? "Resume" : "Pause";
  $("pause").classList.toggle("on", S.paused);
}

$("pause").addEventListener("click", togglePause);
document.querySelectorAll("[data-speed]").forEach((b) => b.addEventListener("click", () => {
  S.speed = +b.dataset.speed;
  document.querySelectorAll("[data-speed]").forEach((x) => x.classList.toggle("on", x === b));
}));
$("auto").addEventListener("click", () => {
  S.auto = !S.auto;
  $("auto").classList.toggle("on", S.auto);
});
$("vfx").addEventListener("click", () => {
  vfx.enabled = !vfx.enabled;
  $("vfx").classList.toggle("on", vfx.enabled);
});
$("loadData").addEventListener("click", () => $("dataDirInput").click());
$("dataDirInput").addEventListener("change", async (ev) => {
  const list = ev.target.files;
  if (list && list.length) await loadUserRuleDataFiles(list);
  ev.target.value = "";
});
$("restart").addEventListener("click", () => {
  if (S.mode === "rulepack") startRulepackPlayback();
  else if (S.mode === "rulepack-live") newRulepackLiveBattle($("level").value);
  else newStarterBattle($("level").value);
});
$("replay").addEventListener("click", () => {
  if (S.mode !== "starter") return;
  const text = S.bundle.files[`replays/${$("level").value}.json`];
  if (!text) { toast("No recorded replay for this level"); return; }
  const rp = JSON.parse(text);
  S.auto = false;
  $("auto").classList.remove("on");
  newStarterBattle(rp.level, { squad: rp.squad, seed: rp.seed, replay: rp });
});
$("level").addEventListener("change", () => {
  if (S.mode === "starter") newStarterBattle($("level").value);
  else if (S.mode === "rulepack-live") newRulepackLiveBattle($("level").value);
});
$("mode").addEventListener("change", () => {
  const m = $("mode").value;
  if (m === "rulepack") startRulepackPlayback();
  else if (m === "rulepack-live") newRulepackLiveBattle();
  else newStarterBattle(S.pack.levels[0].id);
});

// ---- boot ------------------------------------------------------------------

async function main() {
  const spritesPromise = preloadSprites().then(() => { S.spritesReady = true; });
  try {
    S.engine = await Engine.fromUrl("dist/td_wasm.wasm");
    const res = await fetch("starter.bundle.json");
    S.bundle = await res.json();
  } catch (e) {
    document.body.insertAdjacentHTML("afterbegin",
      `<p style="padding:14px;color:#ff6b6b">Could not load dist/td_wasm.wasm / starter.bundle.json (${e.message}). Build web assets and serve over HTTP.</p>`);
    return;
  }
  await spritesPromise;
  try {
    const rpRes = await fetch("rulepack-replay.json");
    if (rpRes.ok) S.rulepack = await rpRes.json();
  } catch (_e) {
    S.rulepack = null;
  }
  const r = S.engine.call({ cmd: "load_pack", files: S.bundle.files });
  if (!r.ok) { toast(r.error); return; }
  S.pack = r.pack;
  const q = new URLSearchParams(location.search);
  const reqMode = q.get("mode") || "starter";
  const level = q.get("level") || S.pack.levels[0].id;
  if (q.get("speed")) {
    S.speed = +q.get("speed");
    document.querySelectorAll("[data-speed]").forEach((x) => x.classList.toggle("on", +x.dataset.speed === S.speed));
  }
  if (reqMode === "rulepack" && S.rulepack) {
    $("mode").value = "rulepack";
    startRulepackPlayback();
  } else if (reqMode === "rulepack-live") {
    $("mode").value = "rulepack-live";
    await newRulepackLiveBattle(q.get("level") || "mini_outpost", { seed: +(q.get("seed") || 1) });
    if (q.get("auto") === "1") { S.auto = true; $("auto").classList.add("on"); }
  } else {
    newStarterBattle(level, { seed: +(q.get("seed") || 1) });
    if (q.get("auto") === "1") { S.auto = true; $("auto").classList.add("on"); }
  }
  if (q.get("skip")) {
    const sk = +q.get("skip");
    if (sk > 24) {
      advance(sk - 24, true);
      advance(24, false);
    } else {
      advance(sk, false);
    }
  }
  S.advance = advance;
  S.drawNow = () => {
    const now = performance.now();
    refreshHud();
    refreshSquad();
    draw(1, now);
    vfx.render(now, S.view.projectiles, S.tile);
  };
  window.__tdDemo = S;
  requestAnimationFrame(frame);
}

main();
