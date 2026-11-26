//! Live WebAssembly & JSON bridge for `ak_rules` using its bundled mini example dataset.
//!
//! Exposes `ak_*` commands through `td_wasm::api::Engine` and projects live
//! `ak_rules::session::Session` state/events into the exact map/view/event JSON
//! schema rendered by `web/app.js` (pictogram figures + WebGL GLSL shader VFX).

use ak_rules::data::{GameData, TileKind};
use ak_rules::mini_demo::{
    self, build_mini_snapshot, mini_levels, mini_squad_ids, MiniAi, MiniCommand, MiniReplay,
};
use ak_rules::session::{Operation, Session};
use ak_rules::skill::SkillType;
use ak_rules::snapshot::{DeployOrder, Direction};
use serde_json::{json, Value};

#[derive(Default)]
pub(crate) struct AkBridge {
    data: Option<GameData>,
    session: Option<Session>,
    ai: MiniAi,
    commands: Vec<MiniCommand>,
    level: String,
    seed: i32,
    squad: Vec<String>,
    custom_levels: Vec<String>,
    custom_squad: Vec<String>,
}

fn err(msg: impl std::fmt::Display) -> Value {
    json!({ "ok": false, "error": msg.to_string() })
}

fn profession_role(p: &str) -> &'static str {
    match p {
        "WARRIOR" => "guard",
        "TANK" => "defender",
        "SNIPER" => "sniper",
        "CASTER" => "caster",
        "MEDIC" => "medic",
        "PIONEER" => "vanguard",
        "SUPPORT" => "supporter",
        "SPECIAL" => "specialist",
        _ => "operator",
    }
}

fn profession_glyph(p: &str) -> &'static str {
    match p {
        "WARRIOR" => "GD",
        "TANK" => "DF",
        "SNIPER" => "SN",
        "CASTER" => "CS",
        "MEDIC" => "MD",
        "PIONEER" => "VG",
        "SUPPORT" => "SU",
        "SPECIAL" => "SP",
        _ => "OP",
    }
}

fn rotate_ak_offset(dr: i32, dc: i32, dir: Direction) -> (i32, i32) {
    match dir {
        Direction::Right => (dr, dc),
        Direction::Left => (-dr, -dc),
        Direction::Up => (dc, -dr),
        Direction::Down => (-dc, dr),
    }
}

fn dir_name(d: Direction) -> &'static str {
    match d {
        Direction::Right => "right",
        Direction::Down => "down",
        Direction::Left => "left",
        Direction::Up => "up",
    }
}

fn parse_dir(s: &str) -> (Direction, &'static str) {
    match s.to_ascii_lowercase().as_str() {
        "left" => (Direction::Left, "LEFT"),
        "up" => (Direction::Up, "UP"),
        "down" => (Direction::Down, "DOWN"),
        _ => (Direction::Right, "RIGHT"),
    }
}

fn mini_pack_info(data: &GameData) -> Value {
    let squad = mini_squad_ids();
    let levels: Vec<Value> = mini_levels()
        .into_iter()
        .map(|l| {
            json!({
                "id": l.id,
                "name": l.name,
                "description": l.description,
                "suggested_squad": squad,
            })
        })
        .collect();
    let units: Vec<Value> = squad
        .iter()
        .map(|id| {
            let entry = &data.character_table[id];
            let name = entry["name"].as_str().unwrap_or(id);
            let prof = entry["profession"].as_str().unwrap_or("");
            let pos = entry["position"].as_str().unwrap_or("MELEE");
            let deploy = if pos == "RANGED" { "high" } else { "ground" };
            let phase = &entry["phases"][0];
            let range_id = phase["rangeId"].as_str().unwrap_or("");
            let base_grids = data.range_grids(range_id).unwrap_or_else(|| vec![(0, 0)]);
            let ranges: Vec<Vec<[i32; 2]>> = [
                Direction::Right,
                Direction::Down,
                Direction::Left,
                Direction::Up,
            ]
            .into_iter()
            .map(|d| {
                base_grids
                    .iter()
                    .map(|&(dr, dc)| {
                        let (r, c) = rotate_ak_offset(dr, dc, d);
                        [c, -r]
                    })
                    .collect()
            })
            .collect();
            let kf = &phase["attributesKeyFrames"][0]["data"];
            let cost = kf["cost"].as_i64().unwrap_or(10);
            let redeploy = kf["respawnTime"].as_i64().unwrap_or(30);
            let block = kf["blockCnt"].as_i64().unwrap_or(1);
            let skills: Vec<String> = entry["skills"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|s| s["skillId"].as_str().map(str::to_string))
                .collect();
            json!({
                "id": id,
                "name": name,
                "glyph": profession_glyph(prof),
                "class": profession_role(prof),
                "deploy": deploy,
                "cost": cost,
                "redeploy": redeploy,
                "block": block,
                "ranges": ranges,
                "skills": skills,
            })
        })
        .collect();
    json!({
        "id": "ak-rules-mini",
        "name": "Rule-Pack Example (Bundled Mini Data)",
        "version": "0.1.0",
        "ticks_per_second": 30,
        "levels": levels,
        "units": units,
        "enemies": [],
    })
}

fn map_view(session: &Session) -> Value {
    let b = &session.battle;
    let w = b.level.width;
    let h = b.level.height;
    let mut tiles = Vec::with_capacity((w * h) as usize);
    let mut deploy = Vec::with_capacity((w * h) as usize);
    let mut glyphs = Vec::with_capacity((w * h) as usize);
    let mut walkable = Vec::with_capacity((w * h) as usize);

    for y in 0..h {
        let row = h - 1 - y;
        for x in 0..w {
            let t = &b.level.tiles[(row * w + x) as usize];
            let (tile_id, glyph) = match t.kind {
                TileKind::Start => ("spawn", "S"),
                TileKind::End => ("goal", "G"),
                TileKind::Hole => ("hole", "O"),
                _ => {
                    if t.height_type == 1 {
                        if t.buildable == 2 || t.buildable == 3 {
                            ("high", ".")
                        } else {
                            ("forbidden", ".")
                        }
                    } else if t.walkable() {
                        ("ground", ".")
                    } else {
                        ("forbidden", ".")
                    }
                }
            };
            let dep = match t.buildable {
                1 => "ground",
                2 => "high",
                3 => "any",
                _ => "none",
            };
            tiles.push(tile_id);
            deploy.push(dep);
            glyphs.push(glyph);
            walkable.push(t.walkable());
        }
    }

    let mut routes = serde_json::Map::new();
    for (idx, r) in b.level.routes.iter().enumerate() {
        let Some(route) = r.as_ref() else { continue };
        let mut pts = Vec::new();
        pts.push(json!([route.start.col, h - 1 - route.start.row]));
        for cp in &route.checkpoints {
            if cp.ty == 0 {
                pts.push(json!([cp.cell.col, h - 1 - cp.cell.row]));
            }
        }
        pts.push(json!([route.end.col, h - 1 - route.end.row]));
        routes.insert(format!("lane_{idx}"), Value::Array(pts));
    }

    json!({
        "width": w,
        "height": h,
        "tiles": tiles,
        "deploy": deploy,
        "glyphs": glyphs,
        "walkable": walkable,
        "routes": routes,
        "teleports": [],
    })
}

fn enemy_glyph(name: &str, level_type: i64, flying: bool) -> String {
    if level_type >= 2 {
        return "BS".into();
    }
    if flying {
        return "FL".into();
    }
    let letters: String = name
        .chars()
        .filter(|c| c.is_ascii_alphabetic())
        .take(2)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if letters.is_empty() {
        "FO".into()
    } else {
        letters
    }
}

fn battle_view(session: &Session) -> Value {
    let b = &session.battle;
    let w = b.level.width;
    let h = b.level.height;
    let outcome = match b.outcome {
        None => "running",
        Some(o) if o.name() == "win" => "won",
        Some(_) => "lost",
    };
    let total_waves = b.level.waves.len().max(1);
    let total_enemies = b.sched.total_enemies_count.max(0) as u64;
    let done = (b.killed + b.escaped) as u64;
    let remaining = total_enemies.saturating_sub(done);

    let squad: Vec<Value> = (0..b.n_squad)
        .map(|i| {
            let tpl = &b.ops[i];
            let cost = b.card_cost(i);
            let cd_frames = b.cards[i].ready_frame.saturating_sub(b.frame);
            let on_field = b.cards[i].on_field.map(|u| u + 1).unwrap_or(0);
            let affordable =
                on_field == 0 && cd_frames == 0 && b.cost >= cost;
            json!({
                "unit": tpl.char_id,
                "name": tpl.name,
                "role": profession_role(&tpl.profession),
                "glyph": profession_glyph(&tpl.profession),
                "cost": cost,
                "entity": on_field,
                "affordable": affordable,
                "cooldown_seconds": (cd_frames as f64) / 30.0,
            })
        })
        .collect();

    let mut entities = Vec::with_capacity(b.live_ops.len() + b.live_enemies.len());
    for &uid in &b.live_ops {
        let u = uid as usize;
        let Some(op) = b.world.op[u].as_ref() else {
            continue;
        };
        let tpl = &b.ops[op.template as usize];
        let pos = b.world.pos[u];
        let cx = pos.0.to_f64();
        let cy = (h - 1) as f64 - pos.1.to_f64();
        let mut range = Vec::new();
        for row in 0..h {
            for col in 0..w {
                let idx = (row * w + col) as usize;
                if op
                    .range_bits
                    .get(idx / 64)
                    .is_some_and(|bits| bits & (1u64 << (idx % 64)) != 0)
                {
                    range.push(json!([col, h - 1 - row]));
                }
            }
        }
        let mut skills = Vec::new();
        if let (Some(sk_def), Some(st)) = (&tpl.skill, b.skill_state(uid)) {
            skills.push(json!({
                "id": sk_def.skill_id,
                "name": sk_def.skill_id,
                "sp": st.sp.to_f64(),
                "sp_cost": sk_def.sp_cost.to_f64(),
                "active": st.active.is_some(),
                "ready": b.skill_ready(uid),
                "manual": sk_def.skill_type == SkillType::Manual,
            }));
        }
        entities.push(json!({
            "id": uid + 1,
            "team": "player",
            "def": tpl.char_id,
            "name": tpl.name,
            "glyph": profession_glyph(&tpl.profession),
            "pos": [cx, cy],
            "tile": [op.tile.col, h - 1 - op.tile.row],
            "dir": dir_name(op.range_dir),
            "hp": b.world.hp[u].to_f64(),
            "max_hp": b.world.stats[u].max_hp.to_f64(),
            "shield": 0.0,
            "flying": false,
            "blocked_by": 0,
            "range": range,
            "skills": skills,
            "buffs": [],
        }));
    }

    for &uid in &b.live_enemies {
        let u = uid as usize;
        let Some(ec) = b.world.enemy[u].as_ref() else {
            continue;
        };
        let tpl = &b.level.enemies[ec.template as usize];
        let pos = b.world.pos[u];
        let cx = pos.0.to_f64();
        let cy = (h - 1) as f64 - pos.1.to_f64();
        let dir = if b.world.facing[u] < 0 {
            "left"
        } else {
            "right"
        };
        entities.push(json!({
            "id": uid + 1,
            "team": "hostile",
            "def": tpl.key,
            "name": tpl.name,
            "glyph": enemy_glyph(&tpl.name, tpl.level_type, ec.flying),
            "pos": [cx, cy],
            "dir": dir,
            "hp": b.world.hp[u].to_f64(),
            "max_hp": b.world.stats[u].max_hp.to_f64(),
            "shield": 0.0,
            "flying": ec.flying,
            "blocked_by": b.world.blocked_by[u].map(|x| x + 1).unwrap_or(0),
            "skills": [],
            "buffs": [],
        }));
    }

    json!({
        "tick": b.frame,
        "seconds": (b.frame as f64) / 30.0,
        "outcome": outcome,
        "cost": b.cost,
        "lives": b.life,
        "max_lives": b.level.options.max_life_point,
        "wave": 1,
        "total_waves": total_waves,
        "enemies_remaining": remaining,
        "refused_mechanisms": b.refused.len(),
        "squad": squad,
        "entities": entities,
        "projectiles": [],
    })
}

fn translate_events(jsonl: &str, h: i32, session: &Session) -> Vec<Value> {
    let b = &session.battle;
    let mut out = Vec::new();
    let label_of = |uid: u32| -> String {
        let u = uid as usize;
        if let Some(op) = b.world.op.get(u).and_then(|o| o.as_ref()) {
            return b.ops[op.template as usize].name.clone();
        }
        if let Some(ec) = b.world.enemy.get(u).and_then(|e| e.as_ref()) {
            return b.level.enemies[ec.template as usize].name.clone();
        }
        format!("unit-{uid}")
    };

    for line in jsonl.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let Some(kind) = v.get("kind").and_then(Value::as_str) else {
            continue;
        };
        let tick = v
            .get("frame")
            .and_then(Value::as_u64)
            .unwrap_or(b.frame as u64);
        let src_uid = v
            .get("src")
            .and_then(|x| x.get("uid"))
            .and_then(Value::as_u64)
            .map(|u| u as u32);
        let dst_uid = v
            .get("dst")
            .and_then(|x| x.get("uid"))
            .and_then(Value::as_u64)
            .map(|u| u as u32);
        let logic = &v["logic"];
        match kind {
            "deploy" => {
                if let Some(su) = src_uid {
                    let col = logic["tile"]["col"].as_i64().unwrap_or(0) as i32;
                    let row = logic["tile"]["row"].as_i64().unwrap_or(0) as i32;
                    out.push(json!({
                        "event": "deployed",
                        "tick": tick,
                        "label": label_of(su),
                        "at": [col, h - 1 - row],
                    }));
                }
            }
            "spawn" => {
                if let Some(su) = src_uid {
                    out.push(json!({
                        "event": "spawned",
                        "tick": tick,
                        "label": label_of(su),
                    }));
                }
            }
            "attack_start" => {
                if let (Some(su), Some(du)) = (src_uid, dst_uid) {
                    out.push(json!({
                        "event": "attack",
                        "tick": tick,
                        "src": su + 1,
                        "target": du + 1,
                    }));
                }
            }
            "damage_settle" => {
                if let Some(du) = dst_uid {
                    let amt = logic["stages"]["hp_damage"]
                        .as_f64()
                        .or_else(|| logic["amount"].as_f64())
                        .unwrap_or(0.0);
                    let dtype = logic["damage_type"]
                        .as_str()
                        .unwrap_or("physical")
                        .to_ascii_lowercase();
                    let killed = v["post"]["hp"].as_f64().is_some_and(|hp| hp <= 0.0);
                    if amt > 0.0 {
                        out.push(json!({
                            "event": "damage",
                            "tick": tick,
                            "target": du + 1,
                            "amount": amt,
                            "kind": dtype,
                            "killed": killed,
                        }));
                    }
                }
            }
            "heal" => {
                if let Some(du) = dst_uid {
                    let amt = logic["amount"]
                        .as_f64()
                        .or_else(|| {
                            Some(v["post"]["hp"].as_f64()? - v["pre"]["hp"].as_f64()?)
                        })
                        .unwrap_or(0.0);
                    if amt > 0.0 {
                        out.push(json!({
                            "event": "heal",
                            "tick": tick,
                            "target": du + 1,
                            "amount": amt,
                        }));
                    }
                }
            }
            "skill_start" => {
                if let Some(su) = src_uid {
                    out.push(json!({
                        "event": "skill_started",
                        "tick": tick,
                        "id": su + 1,
                    }));
                }
            }
            "death" => {
                if let Some(su) = src_uid {
                    let side = v["src"]["side"].as_str().unwrap_or("");
                    let team = if side == "enemy" { "hostile" } else { "player" };
                    out.push(json!({
                        "event": "died",
                        "tick": tick,
                        "team": team,
                        "label": label_of(su),
                    }));
                }
            }
            "escape" => {
                let cost = logic["life"].as_i64().unwrap_or(1);
                out.push(json!({
                    "event": "leaked",
                    "tick": tick,
                    "cost": cost,
                }));
            }
            "battle_end" => {
                let outcome = match logic["result"].as_str() {
                    Some("win") => "won",
                    _ => "lost",
                };
                out.push(json!({
                    "event": "ended",
                    "tick": tick,
                    "outcome": outcome,
                }));
            }
            _ => {}
        }
    }
    out
}

impl AkBridge {
    pub(crate) fn dispatch(&mut self, cmd: &str, req: &Value) -> Option<Value> {
        match cmd {
            "ak_load_mini" => Some(self.load_mini()),
            "ak_load_rule_data" => Some(self.load_rule_data(req)),
            "ak_load_data" => Some(self.load_data(req)),
            "ak_new_battle" => Some(self.new_battle(req)),
            "ak_step" => Some(self.step(req)),
            "ak_apply" => Some(self.apply(req)),
            "ak_deployable" => Some(self.deployable(req)),
            "ak_ai" => Some(self.ai_think()),
            "ak_view" => Some(match self.session.as_ref() {
                Some(s) => json!({ "ok": true, "view": battle_view(s) }),
                None => err("no rule-pack battle: call ak_new_battle first"),
            }),
            "ak_hash" => Some(match self.session.as_ref() {
                Some(s) => {
                    let sum = s.summary();
                    json!({
                        "ok": true,
                        "tick": sum["ticks"],
                        "outcome": sum["outcome"],
                        "events": sum["events"],
                        "event_sha256": sum["event_sha256"],
                        "refused_mechanisms": sum["refused_mechanisms"],
                    })
                }
                None => err("no rule-pack battle: call ak_new_battle first"),
            }),
            "ak_record" => Some(self.record()),
            "ak_verify_replay" => Some(self.verify_replay(req)),
            _ => None,
        }
    }

    fn load_mini(&mut self) -> Value {
        match GameData::load_embedded_mini() {
            Ok(data) => {
                let info = mini_pack_info(&data);
                self.data = Some(data);
                self.session = None;
                self.custom_levels.clear();
                self.custom_squad.clear();
                json!({ "ok": true, "pack": info })
            }
            Err(e) => err(e),
        }
    }

    fn load_rule_data(&mut self, req: &Value) -> Value {
        let Some(obj) = req.get("files").and_then(Value::as_object) else {
            return err("ak_load_rule_data needs `files` object mapping filename -> JSON string");
        };
        let mut pairs = Vec::with_capacity(obj.len());
        for (k, v) in obj {
            let Some(s) = v.as_str() else { continue };
            pairs.push((k.clone(), s.to_string()));
        }
        let loaded = ak_rules::rule_data::load_files(pairs);
        json!({
            "ok": true,
            "loaded": loaded,
            "total": ak_rules::rule_data::loaded_count(),
        })
    }

    fn load_data(&mut self, req: &Value) -> Value {
        let Some(obj) = req.get("files").and_then(Value::as_object) else {
            return err("ak_load_data needs `files` object mapping relative path -> JSON string");
        };
        let pairs: Vec<(String, String)> = obj
            .iter()
            .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
            .collect();
        let (maybe_data, levels, rule_loaded) = match mini_demo::load_user_files(pairs) {
            Ok(res) => res,
            Err(e) => return err(format!("load user data: {e}")),
        };
        let Some(data) = maybe_data else {
            return json!({
                "ok": true,
                "rule_tables_loaded": rule_loaded,
                "total_rule_tables": ak_rules::rule_data::loaded_count(),
            });
        };

        // Build squad list: prefer mini_squad_ids if present, otherwise first 12 non-token characters
        let mini_ids = mini_squad_ids();
        let squad: Vec<String> = if mini_ids.iter().all(|id| data.character_table.get(id).is_some()) {
            mini_ids
        } else {
            data.character_table
                .as_object()
                .into_iter()
                .flatten()
                .filter(|(id, v)| {
                    !id.starts_with("token_")
                        && !id.starts_with("trap_")
                        && v.get("profession").and_then(Value::as_str).is_some_and(|p| p != "TOKEN" && p != "TRAP")
                })
                .take(12)
                .map(|(id, _)| id.clone())
                .collect()
        };

        let level_infos: Vec<Value> = levels
            .iter()
            .map(|id| {
                json!({
                    "id": id,
                    "name": id,
                    "description": "User-loaded stage.",
                    "suggested_squad": squad,
                })
            })
            .collect();
        let unit_infos: Vec<Value> = squad
            .iter()
            .map(|id| {
                let entry = &data.character_table[id];
                let name = entry["name"].as_str().unwrap_or(id);
                let prof = entry["profession"].as_str().unwrap_or("");
                let pos = entry["position"].as_str().unwrap_or("MELEE");
                let deploy = if pos == "RANGED" { "high" } else { "ground" };
                let phase = &entry["phases"][0];
                let range_id = phase["rangeId"].as_str().unwrap_or("");
                let base_grids = data.range_grids(range_id).unwrap_or_else(|| vec![(0, 0)]);
                let ranges: Vec<Vec<[i32; 2]>> = [
                    Direction::Right,
                    Direction::Down,
                    Direction::Left,
                    Direction::Up,
                ]
                .into_iter()
                .map(|d| {
                    base_grids
                        .iter()
                        .map(|&(dr, dc)| {
                            let (r, c) = rotate_ak_offset(dr, dc, d);
                            [c, -r]
                        })
                        .collect()
                })
                .collect();
                let kf = &phase["attributesKeyFrames"][0]["data"];
                let cost = kf["cost"].as_i64().unwrap_or(10);
                let redeploy = kf["respawnTime"].as_i64().unwrap_or(30);
                let block = kf["blockCnt"].as_i64().unwrap_or(1);
                let skills: Vec<String> = entry["skills"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|s| s["skillId"].as_str().map(str::to_string))
                    .collect();
                json!({
                    "id": id,
                    "name": name,
                    "glyph": profession_glyph(prof),
                    "class": profession_role(prof),
                    "deploy": deploy,
                    "cost": cost,
                    "redeploy": redeploy,
                    "block": block,
                    "ranges": ranges,
                    "skills": skills,
                })
            })
            .collect();

        let pack = json!({
            "id": "ak-rules-user",
            "name": "Rule-Pack (User-Loaded Data)",
            "version": "0.1.0",
            "ticks_per_second": 30,
            "levels": level_infos,
            "units": unit_infos,
            "enemies": [],
        });

        self.custom_levels = levels;
        self.custom_squad = squad;
        self.data = Some(data);
        self.session = None;
        json!({
            "ok": true,
            "pack": pack,
            "rule_tables_loaded": rule_loaded,
            "total_rule_tables": ak_rules::rule_data::loaded_count(),
        })
    }

    fn new_battle(&mut self, req: &Value) -> Value {
        if self.data.is_none() {
            match GameData::load_embedded_mini() {
                Ok(d) => self.data = Some(d),
                Err(e) => return err(e),
            }
        }
        let data = self.data.as_ref().expect("data loaded");
        let default_level = self
            .custom_levels
            .first()
            .map(String::as_str)
            .unwrap_or("mini_outpost");
        let level = req
            .get("level")
            .and_then(Value::as_str)
            .unwrap_or(default_level)
            .to_string();
        let seed = req.get("seed").and_then(Value::as_i64).unwrap_or(1) as i32;
        let squad: Option<Vec<String>> = req
            .get("squad")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .or_else(|| {
                if self.custom_squad.is_empty() {
                    None
                } else {
                    Some(self.custom_squad.clone())
                }
            });
        let snap = build_mini_snapshot(&level, seed, squad.as_deref());
        let opts = json!({ "strict": true, "events": "core" });
        match Session::new(data, &snap, &opts) {
            Ok(session) => {
                let map = map_view(&session);
                let view = battle_view(&session);
                self.level = level;
                self.seed = seed;
                self.squad = snap.squad.iter().map(|s| s.char_id.clone()).collect();
                self.ai = MiniAi::new();
                self.commands.clear();
                self.session = Some(session);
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
        let Some(session) = self.session.as_mut() else {
            return err("no rule-pack battle: call ak_new_battle first");
        };
        let h = session.battle.level.height;
        match session.step(ticks) {
            Ok(jsonl) => {
                let events = translate_events(&jsonl, h, session);
                let view = battle_view(session);
                json!({ "ok": true, "events": events, "view": view })
            }
            Err(e) => err(e),
        }
    }

    fn deployable(&self, req: &Value) -> Value {
        let Some(session) = self.session.as_ref() else {
            return err("no rule-pack battle: call ak_new_battle first");
        };
        let unit = req.get("unit").and_then(Value::as_str).unwrap_or("");
        let h = session.battle.level.height;
        let legal = session.legal_tiles(unit);
        let tiles: Vec<[i32; 2]> = legal["tiles"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| {
                let col = t.get(0)?.as_i64()? as i32;
                let row = t.get(1)?.as_i64()? as i32;
                Some([col, h - 1 - row])
            })
            .collect();
        json!({ "ok": true, "tiles": tiles })
    }

    fn apply(&mut self, req: &Value) -> Value {
        let Some(session) = self.session.as_mut() else {
            return err("no rule-pack battle: call ak_new_battle first");
        };
        let Some(cmd) = req.get("command") else {
            return err("ak_apply needs `command`");
        };
        let kind = cmd.get("cmd").and_then(Value::as_str).unwrap_or("");
        let h = session.battle.level.height;
        let frame = session.battle.frame;
        match kind {
            "deploy" => {
                let Some(unit) = cmd.get("unit").and_then(Value::as_str) else {
                    return err("deploy needs `unit`");
                };
                let Some(at) = cmd.get("at").and_then(Value::as_array) else {
                    return err("deploy needs `at`");
                };
                let col = at.first().and_then(Value::as_i64).unwrap_or(-1) as i32;
                let cy = at.get(1).and_then(Value::as_i64).unwrap_or(-1) as i32;
                let row = h - 1 - cy;
                let (dir, dir_str) = parse_dir(cmd.get("dir").and_then(Value::as_str).unwrap_or("right"));
                let check = DeployOrder {
                    tick: frame,
                    char_id: unit.to_string(),
                    row,
                    col,
                    direction: dir,
                };
                if let Err(reason) = session.battle.session_deploy_check(&check) {
                    return json!({ "ok": false, "reject": { "reason": reason } });
                }
                let r = session.push_op(Operation::Deploy {
                    card: unit.to_string(),
                    col,
                    row,
                    dir: dir_str.into(),
                });
                if r["queued"] != true {
                    return json!({ "ok": false, "reject": { "reason": r["reason"].as_str().unwrap_or("rejected") } });
                }
                self.commands.push(MiniCommand {
                    tick: frame,
                    op: "deploy".into(),
                    card: Some(unit.to_string()),
                    col: Some(col),
                    row: Some(row),
                    dir: Some(dir_str.into()),
                    uid: None,
                });
                json!({ "ok": true })
            }
            "skill" => {
                let uid = self.find_op_uid(cmd, h);
                let Some(uid) = uid else {
                    return json!({ "ok": false, "reject": { "reason": "no operator at tile" } });
                };
                let session = self.session.as_mut().unwrap();
                if !session.battle.skill_ready(uid) {
                    return json!({ "ok": false, "reject": { "reason": "skill_not_ready" } });
                }
                let card = session.battle.world.op[uid as usize]
                    .as_ref()
                    .map(|o| session.battle.ops[o.template as usize].char_id.clone());
                let r = session.push_op(Operation::Skill { uid, slot: None });
                if r["queued"] != true {
                    return json!({ "ok": false, "reject": { "reason": "rejected" } });
                }
                self.commands.push(MiniCommand {
                    tick: frame,
                    op: "skill".into(),
                    card,
                    col: None,
                    row: None,
                    dir: None,
                    uid: Some(uid),
                });
                json!({ "ok": true })
            }
            "retreat" => {
                let uid = self.find_op_uid(cmd, h);
                let Some(uid) = uid else {
                    return json!({ "ok": false, "reject": { "reason": "no operator at tile" } });
                };
                let session = self.session.as_mut().unwrap();
                let card = session.battle.world.op[uid as usize]
                    .as_ref()
                    .map(|o| session.battle.ops[o.template as usize].char_id.clone());
                let r = session.push_op(Operation::Retreat { uid });
                if r["queued"] != true {
                    return json!({ "ok": false, "reject": { "reason": "rejected" } });
                }
                self.commands.push(MiniCommand {
                    tick: frame,
                    op: "retreat".into(),
                    card,
                    col: None,
                    row: None,
                    dir: None,
                    uid: Some(uid),
                });
                json!({ "ok": true })
            }
            other => err(format!("unknown rule-pack command `{other}`")),
        }
    }

    fn find_op_uid(&self, cmd: &Value, h: i32) -> Option<u32> {
        let session = self.session.as_ref()?;
        if let Some(uid) = cmd.get("uid").and_then(Value::as_u64) {
            return Some(uid as u32);
        }
        let at = cmd.get("at").and_then(Value::as_array)?;
        let col = at.first()?.as_i64()? as i32;
        let row = h - 1 - at.get(1)?.as_i64()? as i32;
        session.battle.live_ops.iter().copied().find(|&u| {
            session.battle.world.op[u as usize]
                .as_ref()
                .is_some_and(|op| op.tile.col == col && op.tile.row == row)
        })
    }

    fn ai_think(&mut self) -> Value {
        let Some(session) = self.session.as_mut() else {
            return err("no rule-pack battle: call ak_new_battle first");
        };
        let issued = self.ai.step(session);
        self.commands.extend(issued.iter().cloned());
        json!({ "ok": true, "applied": issued })
    }

    fn record(&self) -> Value {
        let Some(session) = self.session.as_ref() else {
            return err("no rule-pack battle: call ak_new_battle first");
        };
        let sum = session.summary();
        let replay = MiniReplay {
            schema: mini_demo::MINI_REPLAY_SCHEMA.into(),
            level: self.level.clone(),
            seed: self.seed,
            squad: self.squad.clone(),
            commands: self.commands.clone(),
            outcome: sum["outcome"].as_str().unwrap_or("running").into(),
            ticks: sum["ticks"].as_u64().unwrap_or(0) as u32,
            life_point: sum["life_point"].as_i64().unwrap_or(0),
            killed: sum["killed"].as_u64().unwrap_or(0) as u32,
            escaped: sum["escaped"].as_u64().unwrap_or(0) as u32,
            refused_mechanisms: sum["refused_mechanisms"].as_u64().unwrap_or(0) as usize,
            event_sha256: sum["event_sha256"].as_str().unwrap_or("").into(),
        };
        json!({ "ok": true, "replay": replay })
    }

    fn verify_replay(&mut self, req: &Value) -> Value {
        if self.data.is_none() {
            match GameData::load_embedded_mini() {
                Ok(d) => self.data = Some(d),
                Err(e) => return err(e),
            }
        }
        let data = self.data.as_ref().expect("data loaded");
        let rp: MiniReplay = match req.get("replay").cloned().map(serde_json::from_value) {
            Some(Ok(r)) => r,
            Some(Err(e)) => return err(format!("bad rule-pack replay: {e}")),
            None => return err("ak_verify_replay needs `replay`"),
        };
        match mini_demo::verify_mini_replay(data, &rp, true) {
            Ok(res) => json!({ "ok": true, "result": res }),
            Err(e) => err(e),
        }
    }
}
