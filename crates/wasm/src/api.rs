//! Safe JSON command dispatcher shared by the WebAssembly build and native tests.

use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::Arc;
use td_core::pack::ai::GreedyAi;
use td_core::pack::battle::{map_view_of, Battle, BattleConfig, Command, Registry, Snapshot};
use td_core::pack::content::{model::Deploy, ContentPack, TICKS_PER_SECOND};
use td_core::pack::replay::{self, Replay};

#[derive(Default)]
pub struct Engine {
    pack: Option<Arc<ContentPack>>,
    battle: Option<Battle>,
    ai: GreedyAi,
    #[cfg(feature = "ak-rules")]
    ak: crate::ak_bridge::AkBridge,
}

fn err(msg: impl std::fmt::Display) -> Value {
    json!({ "ok": false, "error": msg.to_string() })
}

fn deploy_name(d: Deploy) -> &'static str {
    match d {
        Deploy::None => "none",
        Deploy::Ground => "ground",
        Deploy::High => "high",
        Deploy::Any => "any",
        Deploy::Summon => "summon",
    }
}

fn pack_info(pack: &ContentPack) -> Value {
    let levels: Vec<Value> = pack
        .levels
        .iter()
        .enumerate()
        .map(|(i, l)| {
            json!({
                "id": l.def.id,
                "name": l.def.name,
                "description": l.def.description,
                "suggested_squad": l.def.suggested_squad,
                "width": l.grid.w,
                "height": l.grid.h,
                "map": map_view_of(pack, i),
            })
        })
        .collect();
    let units: Vec<Value> = pack
        .units
        .iter()
        .enumerate()
        .map(|(i, u)| {
            let ranges: Vec<Vec<[i32; 2]>> = pack.unit_ranges[i]
                .by_dir
                .iter()
                .map(|v| v.iter().map(|&(x, y)| [x, y]).collect())
                .collect();
            json!({
                "id": u.id,
                "name": u.name,
                "glyph": u.glyph.map(|c| c.to_string()).unwrap_or_else(|| u.id.chars().take(1).collect()),
                "class": u.class,
                "deploy": deploy_name(u.deploy),
                "cost": u.cost,
                "redeploy": u.redeploy,
                "block": u.block,
                "ranges": ranges,
                "skills": u.skills,
            })
        })
        .collect();
    let enemies: Vec<Value> = pack
        .enemies
        .iter()
        .map(|e| {
            json!({
                "id": e.id,
                "name": e.name,
                "glyph": e.glyph.map(|c| c.to_string()).unwrap_or_else(|| e.id.chars().take(1).collect()),
            })
        })
        .collect();
    json!({
        "id": pack.manifest.id,
        "name": pack.manifest.name,
        "version": pack.manifest.version,
        "ticks_per_second": TICKS_PER_SECOND,
        "levels": levels,
        "units": units,
        "enemies": enemies,
    })
}

fn hex(h: u64) -> String {
    format!("{h:016x}")
}

impl Engine {
    pub fn new() -> Engine {
        Engine::default()
    }

    pub fn handle(&mut self, request: &str) -> String {
        let v = match serde_json::from_str::<Value>(request) {
            Ok(v) => self.dispatch(&v),
            Err(e) => err(format!("invalid JSON request: {e}")),
        };
        v.to_string()
    }

    fn battle(&mut self) -> Result<&mut Battle, Value> {
        self.battle
            .as_mut()
            .ok_or_else(|| err("no battle: call new_battle first"))
    }

    fn dispatch(&mut self, req: &Value) -> Value {
        let Some(cmd) = req.get("cmd").and_then(Value::as_str) else {
            return err("request needs a string field `cmd`");
        };
        #[cfg(feature = "ak-rules")]
        if let Some(resp) = self.ak.dispatch(cmd, req) {
            return resp;
        }
        match cmd {
            "load_pack" => self.load_pack(req),
            "new_battle" => self.new_battle(req),
            "step" => self.step(req),
            "apply" => self.apply(req),
            "view" => match self.battle() {
                Ok(b) => json!({ "ok": true, "view": b.view() }),
                Err(e) => e,
            },
            "deployable" => {
                let unit = req.get("unit").and_then(Value::as_str).unwrap_or("");
                match self.battle() {
                    Ok(b) => json!({ "ok": true, "tiles": b.deployable_tiles(unit) }),
                    Err(e) => e,
                }
            }
            "ai" => self.ai_think(),
            "hash" => match self.battle() {
                Ok(b) => json!({
                    "ok": true,
                    "tick": b.tick(),
                    "events": b.event_count(),
                    "event_hash": hex(b.event_hash()),
                    "state_hash": hex(b.state_hash()),
                }),
                Err(e) => e,
            },
            "snapshot" => match self.battle() {
                Ok(b) => json!({ "ok": true, "snapshot": b.snapshot() }),
                Err(e) => e,
            },
            "restore" => self.restore(req),
            "verify_replay" => self.verify_replay(req),
            "commands" => match self.battle() {
                Ok(b) => json!({ "ok": true, "commands": b.command_log() }),
                Err(e) => e,
            },
            "record" => match self.battle() {
                Ok(b) => json!({ "ok": true, "replay": replay::record(b) }),
                Err(e) => e,
            },
            other => err(format!("unknown command `{other}`")),
        }
    }

    fn load_pack(&mut self, req: &Value) -> Value {
        let Some(files) = req.get("files").and_then(Value::as_object) else {
            return err("load_pack needs a `files` object");
        };
        let mut map = BTreeMap::new();
        for (k, v) in files {
            match v.as_str() {
                Some(s) => {
                    map.insert(k.clone(), s.to_string());
                }
                None => return err(format!("file `{k}` must be a string")),
            }
        }
        match ContentPack::from_files(&map) {
            Ok(p) => {
                let info = pack_info(&p);
                self.pack = Some(Arc::new(p));
                self.battle = None;
                json!({ "ok": true, "pack": info })
            }
            Err(e) => json!({ "ok": false, "error": e.to_string(), "problems": e.problems }),
        }
    }

    fn new_battle(&mut self, req: &Value) -> Value {
        let Some(pack) = self.pack.clone() else {
            return err("no pack loaded");
        };
        let Some(level) = req.get("level").and_then(Value::as_str) else {
            return err("new_battle needs `level`");
        };
        let squad: Vec<String> = match req.get("squad").and_then(Value::as_array) {
            Some(a) => a
                .iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect(),
            None => match pack.level(level) {
                Some(l) => l.def.suggested_squad.clone(),
                None => return err(format!("unknown level `{level}`")),
            },
        };
        let seed = req.get("seed").and_then(Value::as_u64).unwrap_or(1);
        match Battle::new(
            pack,
            BattleConfig {
                level: level.to_string(),
                squad,
                seed,
            },
        ) {
            Ok(b) => {
                let view = b.view();
                let map = b.map_view();
                self.ai = GreedyAi::new();
                self.battle = Some(b);
                json!({ "ok": true, "map": map, "view": view })
            }
            Err(e) => err(e),
        }
    }

    fn step(&mut self, req: &Value) -> Value {
        let ticks = req
            .get("ticks")
            .and_then(Value::as_u64)
            .unwrap_or(1)
            .min(100_000) as u32;
        match self.battle() {
            Ok(b) => {
                b.run_ticks(ticks);
                let events = b.take_events();
                json!({ "ok": true, "events": events, "view": b.view() })
            }
            Err(e) => e,
        }
    }

    fn apply(&mut self, req: &Value) -> Value {
        let cmd: Command = match req.get("command").cloned().map(serde_json::from_value) {
            Some(Ok(c)) => c,
            Some(Err(e)) => return err(format!("bad command: {e}")),
            None => return err("apply needs `command`"),
        };
        match self.battle() {
            Ok(b) => match b.apply(cmd) {
                Ok(()) => json!({ "ok": true }),
                Err(r) => json!({ "ok": false, "reject": r }),
            },
            Err(e) => e,
        }
    }

    fn ai_think(&mut self) -> Value {
        let Some(b) = self.battle.as_mut() else {
            return err("no battle: call new_battle first");
        };
        let cmds = self.ai.decide(b);
        let mut applied: Vec<Command> = Vec::new();
        for c in cmds {
            if b.apply(c.clone()).is_ok() {
                applied.push(c);
            }
        }
        json!({ "ok": true, "applied": applied })
    }

    fn restore(&mut self, req: &Value) -> Value {
        let Some(pack) = self.pack.clone() else {
            return err("no pack loaded");
        };
        let snap: Snapshot = match req.get("snapshot").cloned().map(serde_json::from_value) {
            Some(Ok(s)) => s,
            Some(Err(e)) => return err(format!("bad snapshot: {e}")),
            None => return err("restore needs `snapshot`"),
        };
        match Battle::restore(pack, &snap, Registry::new()) {
            Ok(b) => {
                let view = b.view();
                let map = b.map_view();
                self.battle = Some(b);
                json!({ "ok": true, "map": map, "view": view })
            }
            Err(e) => err(e),
        }
    }

    fn verify_replay(&mut self, req: &Value) -> Value {
        let Some(pack) = self.pack.clone() else {
            return err("no pack loaded");
        };
        let rp: Replay = match req.get("replay").cloned().map(serde_json::from_value) {
            Some(Ok(r)) => r,
            Some(Err(e)) => return err(format!("bad replay: {e}")),
            None => return err("verify_replay needs `replay`"),
        };
        match replay::verify(pack, &rp, Registry::new()) {
            Ok(res) => json!({ "ok": true, "result": res }),
            Err(e) => err(e),
        }
    }
}
