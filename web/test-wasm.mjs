// Verifies the td_wasm WebAssembly module under Node.js:
// - loads starter pack bundle
// - verifies every shipped replay reproduces its recorded event hash
// - verifies deterministic autoplay & snapshot/restore roundtrip through JS JSON

import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { Engine } from "./engine.js";

const here = dirname(fileURLToPath(import.meta.url));
const wasm = readFileSync(join(here, "dist/td_wasm.wasm"));
const bundle = JSON.parse(readFileSync(join(here, "starter.bundle.json"), "utf8"));

const engine = await Engine.fromBytes(wasm);
let failures = 0;
const check = (cond, msg) => {
  if (!cond) {
    failures++;
    console.error("FAIL " + msg);
  } else {
    console.log("ok   " + msg);
  }
};

const loaded = engine.call({ cmd: "load_pack", files: bundle.files });
check(loaded.ok, "load starter pack");

for (const [path, text] of Object.entries(bundle.files)) {
  if (!path.startsWith("replays/")) continue;
  const replay = JSON.parse(text);
  const r = engine.call({ cmd: "verify_replay", replay });
  check(r.ok && r.result.event_hash === replay.result.event_hash, `replay ${path} reproduces ${replay.result.event_hash}`);
}

for (const level of loaded.pack.levels) {
  engine.call({ cmd: "new_battle", level: level.id, seed: 1 });
  let outcome = "running";
  for (let i = 0; i < 20000 && outcome === "running"; i++) {
    engine.call({ cmd: "ai" });
    outcome = engine.call({ cmd: "step", ticks: 6 }).view.outcome;
  }
  const h1 = engine.call({ cmd: "hash" });

  engine.call({ cmd: "new_battle", level: level.id, seed: 1 });
  let outcome2 = "running";
  for (let i = 0; i < 20000 && outcome2 === "running"; i++) {
    engine.call({ cmd: "ai" });
    outcome2 = engine.call({ cmd: "step", ticks: 6 }).view.outcome;
  }
  const h2 = engine.call({ cmd: "hash" });
  check(
    outcome === outcome2 && h1.event_hash === h2.event_hash && h1.state_hash === h2.state_hash,
    `deterministic autoplay ${level.id}: ${outcome} at tick ${h1.tick} (${h1.event_hash})`,
  );
}

{
  engine.call({ cmd: "new_battle", level: "twin-lanes", seed: 3 });
  for (let i = 0; i < 60; i++) {
    engine.call({ cmd: "ai" });
    engine.call({ cmd: "step", ticks: 6 });
  }
  const snap = engine.call({ cmd: "snapshot" }).snapshot;
  const before = engine.call({ cmd: "hash" });
  engine.call({ cmd: "step", ticks: 500 });
  const viaJs = JSON.parse(JSON.stringify(snap));
  const r = engine.call({ cmd: "restore", snapshot: viaJs });
  const after = engine.call({ cmd: "hash" });
  check(
    r.ok && after.state_hash === before.state_hash && after.event_hash === before.event_hash,
    "snapshot restored from JS-parsed JSON matches original state",
  );
}

const rulesWasmPath = join(here, "dist/td_wasm_rules.wasm");
if (existsSync(rulesWasmPath)) {
  const rulesEngine = await Engine.fromBytes(readFileSync(rulesWasmPath));
  const miniLoaded = rulesEngine.call({ cmd: "ak_load_mini" });
  check(miniLoaded.ok && miniLoaded.pack.levels.length >= 2, "load bundled mini rule-pack data in WASM");
  for (const level of miniLoaded.pack.levels) {
    const start = rulesEngine.call({ cmd: "ak_new_battle", level: level.id, seed: 1 });
    check(start.ok, `ak_new_battle ${level.id}`);
    let outcome = start.view.outcome;
    for (let i = 0; i < 4000 && outcome === "running"; i++) {
      rulesEngine.call({ cmd: "ak_ai" });
      const st = rulesEngine.call({ cmd: "ak_step", ticks: 6 });
      if (!st.ok) {
        check(false, `ak_step ${level.id}: ${st.error}`);
        break;
      }
      outcome = st.view.outcome;
    }
    const h = rulesEngine.call({ cmd: "ak_hash" });
    check(
      outcome === "won" && h.ok && h.refused_mechanisms === 0 && h.event_sha256.length === 64,
      `live rule-pack ${level.id}: ${outcome} at tick ${h.tick} (refusals=${h.refused_mechanisms}, sha=${h.event_sha256.slice(0, 12)})`,
    );
    const rec = rulesEngine.call({ cmd: "ak_record" });
    const ver = rulesEngine.call({ cmd: "ak_verify_replay", replay: rec.replay });
    check(
      rec.ok && ver.ok && ver.result.event_sha256 === h.event_sha256,
      `live rule-pack ${level.id} replay reproduces ${h.event_sha256.slice(0, 12)}`,
    );
  }

  // Verify dynamic user-directory loading (`ak_load_data`) on a fresh WASM instance
  const miniCandidates = [join(here, "../src/rust/ak_rules/examples/mini")];
  const modsRoot = join(here, "../mods");
  if (existsSync(modsRoot)) {
    for (const d of readdirSync(modsRoot)) {
      miniCandidates.unshift(join(modsRoot, d, "examples/mini"));
    }
  }
  const miniDir = miniCandidates.find((d) => existsSync(d));
  if (miniDir) {
    const files = {};
    const walk = (dir, prefix) => {
      for (const name of readdirSync(dir)) {
        const full = join(dir, name);
        const rel = prefix ? `${prefix}/${name}` : name;
        if (statSync(full).isDirectory()) walk(full, rel);
        else if (name.endsWith(".json") && !rel.startsWith("replays/")) {
          files[`mini/${rel}`] = readFileSync(full, "utf8");
        }
      }
    };
    walk(miniDir, "");
    const dynEngine = await Engine.fromBytes(readFileSync(rulesWasmPath));
    const dynLoad = dynEngine.call({ cmd: "ak_load_data", files });
    check(
      dynLoad.ok && dynLoad.pack?.levels?.length >= 2,
      `dynamic ak_load_data loads ${Object.keys(files).length} user JSON files (${dynLoad.pack?.levels?.length || 0} levels)`,
    );
    const dynStart = dynEngine.call({ cmd: "ak_new_battle", level: "mini_outpost", seed: 1 });
    let dynOut = dynStart.ok ? dynStart.view.outcome : "error";
    for (let i = 0; i < 4000 && dynOut === "running"; i++) {
      dynEngine.call({ cmd: "ak_ai" });
      dynOut = dynEngine.call({ cmd: "ak_step", ticks: 6 }).view.outcome;
    }
    const dynH = dynEngine.call({ cmd: "ak_hash" });
    check(
      dynOut === "won" && dynH.ok && dynH.refused_mechanisms === 0,
      `dynamic ak_load_data mini_outpost clears strictly (${dynH.event_sha256?.slice(0, 12)})`,
    );
  }
}

if (failures) {
  console.error(`${failures} check(s) failed`);
  process.exit(1);
}
console.log("wasm checks passed");
