//! Interactive transport over the ordinary battle input queues and event sink.
use crate::{
    battle::{Battle, BattleOpts, EventLevel},
    data::{Cell, GameData},
    event::JsonlSink,
    snapshot::{DeployOrder, Direction, RetreatOrder, SkillOrder, Snapshot, UiOrder},
};
use serde_json::{json, Value};

pub use td_core::session::{direction, Operation};

#[derive(Default)]
pub(crate) struct Input {
    pending: Vec<(u64, Operation)>,
    attempts: Vec<(u64, Operation, String)>,
    pub receipts: Vec<Value>,
    pub log: Vec<Value>,
    next_id: u64,
    pub(crate) targets: std::collections::BTreeMap<(String, u32, String), Vec<Option<u32>>>,
    pub(crate) skill_reasons: std::collections::BTreeMap<u32, String>,
}

impl Input {
    pub(crate) fn from_snapshot(snap: &Snapshot) -> Self {
        let mut input = Self::default();
        for (script, orders) in [
            (
                "skillScript",
                &snap
                    .skill_script
                    .iter()
                    .map(|o| (o.tick, o.char_id.as_str()))
                    .collect::<Vec<_>>(),
            ),
            (
                "retreatScript",
                &snap
                    .retreat_script
                    .iter()
                    .map(|o| (o.tick, o.char_id.as_str()))
                    .collect::<Vec<_>>(),
            ),
        ] {
            for (index, &(tick, char_id)) in orders.iter().enumerate() {
                let uid = snap
                    .operation_targets
                    .iter()
                    .find(|t| t.script == script && t.index == index)
                    .map(|t| t.uid);
                input
                    .targets
                    .entry((script.into(), tick, char_id.into()))
                    .or_default()
                    .push(uid);
            }
        }
        input
    }
}

pub struct Session {
    pub battle: Battle<JsonlSink<Vec<u8>>>,
    seed: i32,
    initialization_deploy_script: Vec<DeployOrder>,
}

/// The additional slot an operation names (None: the main skill).
fn extra_slot(slot: Option<u32>) -> Option<u32> {
    slot.filter(|&s| s > 0)
}

impl Session {
    pub fn new(data: &GameData, snapshot: &Snapshot, options: &Value) -> Result<Self, String> {
        let _profile = crate::startup_profile::span("Session::new");
        let events = EventLevel::parse(
            options
                .get("events")
                .and_then(Value::as_str)
                .unwrap_or("render"),
        )
        .ok_or("events must be core or render")?;
        let battle = Battle::new_with(
            data,
            snapshot,
            JsonlSink::new(Vec::new()),
            options
                .get("strict")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            BattleOpts {
                events,
                evidence: options
                    .get("evidence")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                ..Default::default()
            },
        )?;
        Ok(Self {
            battle,
            seed: snapshot.roguelike_input.meta.seed,
            initialization_deploy_script: snapshot
                .initialization_deploy_script
                .clone()
                .unwrap_or_else(|| snapshot.deploy_script.clone()),
        })
    }

    pub fn push_op(&mut self, op: Operation) -> Value {
        let b = &mut self.battle;
        let id = b.session_input.next_id;
        b.session_input.next_id += 1;
        if b.outcome.is_some() {
            return json!({"id":id,"queued":false,"reason":"battle_finished"});
        }
        b.session_input.pending.push((id, op));
        json!({"id":id,"queued":true,"frame":b.frame+1})
    }

    /// Event lines retain exactly the same bytes and relative order as m1run.
    /// Frame-state/receipt lines are supplemental and excluded from event_sha256.
    pub fn step(&mut self, n: u32) -> Result<String, String> {
        let b = &mut self.battle;
        if let Some(e) = &b.strict_error {
            return Err(e.clone());
        }
        let mut out =
            String::from_utf8(std::mem::take(&mut b.sink.out)).map_err(|e| e.to_string())?;
        for _ in 0..n {
            if b.outcome.is_some() {
                break;
            }
            b.tick();
            out.push_str(std::str::from_utf8(&b.sink.out).map_err(|e| e.to_string())?);
            b.sink.out.clear();
            for receipt in std::mem::take(&mut b.session_input.receipts) {
                out.push_str(&receipt.to_string());
                out.push('\n');
            }
            let mut sample = b.calib_sample();
            b.device_rows_into(&mut sample);
            b.unit_rule_rows_into(&mut sample);
            sample["kind"] = json!("session_units");
            out.push_str(&sample.to_string());
            out.push('\n');
            if let Some(e) = &b.strict_error {
                return Err(e.clone());
            }
        }
        Ok(out)
    }

    pub fn state(&self) -> Value {
        let b = &self.battle;
        let cards: Vec<_> = (0..b.n_squad)
            .map(|i| {
                json!({"card":b.ops[i].char_id,
            "kind":if b.ops[i].level_token_card.is_some(){"token"}else{"operator"},"cost":b.card_cost(i),"uid":b.cards[i].on_field,
            "cooldown":b.cards[i].ready_frame.saturating_sub(b.frame),"remaining":b.cards[i].remaining,
            "refusal":b.ops[i].level_token_card.as_ref().and_then(|p|p.refusal.as_ref()),
            "hidden":b.game_mode_card_hidden(i)||b.ops[i].level_token_card.as_ref().is_some_and(|p|p.hidden)})
            })
            .chain(b.session_token_cards())
            .collect();
        let skills: Vec<_> = b.live_ops.iter().filter_map(|&u| {
            let s=b.skill_state(u)?;
            let limit=b.ops[s.def as usize].skill.as_ref()?.prefab.as_ref().and_then(|p|p.trigger_limit);
            let remaining=limit.map(|(max,global)| max.saturating_sub(b.skill_trigger_counts.get(&(s.def as usize,(!global).then_some(u))).copied().unwrap_or(0)));
            Some(json!({"uid":u,"ready":b.skill_ready(u),"remaining":remaining,"charges":s.charges}))
        }).chain(b.extra_skill_rows()).chain(b.device_skill_rows()).collect();
        let mut sample = b.calib_sample();
        b.device_rows_into(&mut sample);
        b.unit_rule_rows_into(&mut sample);
        let tiles:Vec<_>=b.level.tiles.iter().enumerate().map(|(i,t)|json!({"col":i as i32%b.level.width,"row":i as i32/b.level.width,"key":t.key,"height":t.height_type,"buildable":t.buildable})).collect();
        let mut v = json!({"frame":b.frame,"status":b.outcome.map(|o|o.name()).unwrap_or("running"),
            "map":{"width":b.level.width,"height":b.level.height,"tiles":tiles},"classes":b.classes,
            "cost":b.cost,"life":b.life,"kills":b.killed,"leaks":b.escaped,"cards":cards,"skills":skills,
            "game_mode":b.game_mode_session_state(),
            "units":sample["units"],"refusals":b.refused.iter().map(|(m,d)|json!({"mechanism":m,"detail":d})).collect::<Vec<_>>()});
        if b.devices_any() {
            v["devices"] = json!(b.device_rows());
        }
        if b.finish_rules.any {
            v["finishRules"] = b.finish_rule_rows();
        }
        v
    }

    pub fn legal_tiles(&self, card: &str) -> Value {
        let b = &self.battle;
        let mut tiles = Vec::new();
        let mut reasons = Vec::new();
        for row in 0..b.level.height {
            for col in 0..b.level.width {
                let o = DeployOrder {
                    tick: b.frame,
                    char_id: card.into(),
                    row,
                    col,
                    direction: Direction::Right,
                };
                match b.session_deploy_check(&o) {
                    Ok(()) => tiles.push(json!([col, row])),
                    Err(reason) => reasons.push(json!({"col":col,"row":row,"reason":reason})),
                }
            }
        }
        json!({"card":card,"frame":b.frame,"tiles":tiles,"rejected":reasons})
    }

    pub fn range_tiles(&self, request: &Value) -> Result<Value, String> {
        let b = &self.battle;
        let mut tiles = Vec::new();
        if let Some(uid) = request.get("uid").and_then(Value::as_u64) {
            let op = b
                .world
                .op
                .get(uid as usize)
                .and_then(Option::as_ref)
                .ok_or("unknown operator uid")?;
            for row in 0..b.level.height {
                for col in 0..b.level.width {
                    let i = (row * b.level.width + col) as usize;
                    if op
                        .range_bits
                        .get(i / 64)
                        .is_some_and(|v| v & (1u64 << (i % 64)) != 0)
                    {
                        tiles.push(json!([col, row]));
                    }
                }
            }
        } else {
            let card = request["card"].as_str().ok_or("card or uid required")?;
            let tpl = b
                .ops
                .iter()
                .find(|t| t.char_id == card)
                .ok_or("unknown card")?;
            let col = i32::try_from(request["col"].as_i64().ok_or("col required")?)
                .map_err(|e| e.to_string())?;
            let row = i32::try_from(request["row"].as_i64().ok_or("row required")?)
                .map_err(|e| e.to_string())?;
            let dir = direction(request["dir"].as_str().ok_or("dir required")?)?;
            for &(dr, dc) in &tpl.range {
                let (r, c) = crate::systems::deploy::rotate(dr, dc, dir);
                if b.level
                    .tile(Cell {
                        row: row + r,
                        col: col + c,
                    })
                    .is_some()
                {
                    tiles.push(json!([col + c, row + r]));
                }
            }
        }
        Ok(json!({"frame":b.frame,"tiles":tiles}))
    }

    pub fn oplog(&self) -> Value {
        let mut snap = json!({"deployScript":[],"skillScript":[],"retreatScript":[],"uiScript":[],"extraSkillScript":[],"deviceScript":[],"operationTargets":[]});
        snap["initializationDeployScript"] = json!(self.initialization_deploy_script);
        for row in &self.battle.session_input.log {
            snap[row["script"].as_str().unwrap()]
                .as_array_mut()
                .unwrap()
                .push(row["order"].clone());
            // extraSkillScript orders carry their uid themselves.
            if let Some(uid) = row["order"].get("uid").filter(|_| row["script"] != "extraSkillScript" && row["script"] != "deviceScript") {
                let index = snap[row["script"].as_str().unwrap()]
                    .as_array()
                    .unwrap()
                    .len()
                    - 1;
                snap["operationTargets"].as_array_mut().unwrap().push(json!({"script":row["script"],"tick":row["order"]["tick"],"charId":row["order"]["charId"],"uid":uid,"index":index}));
            }
        }
        json!({"operations":self.battle.session_input.log,"scripts":snap})
    }

    pub fn summary(&self) -> Value {
        let b = &self.battle;
        let mut v = json!({"outcome":b.outcome.map(|o|o.name()),"ticks":b.frame,"game_seconds":b.frame as f64/30.0,
            "life_point":b.life,"killed":b.killed,"escaped":b.escaped,"spawned":b.spawned,
            "refused_mechanisms":b.refused.len(),"events":b.sink.lines,"event_sha256":b.sink.digest_hex(),
            "events_per_kind":b.sink.per_kind,"rng_state":format!("{:?}",b.rng),"map_rng_state":format!("{:?}",b.map_rng),
            "rng_rolls":b.rng_rolls,"seed":self.seed,"random_picks":b.random_picks,"operators":b.settlement_operators()});
        b.fan_summary_into(&mut v);
        v
    }
}

impl<S: crate::event::Sink> Battle<S> {
    /// Summary fields of the fan-content inputs, each only when its input
    /// is present: `flawless` (battleStats), `devices`, `finishRule` /
    /// `finishRules`.
    pub fn fan_summary_into(&self, v: &mut Value) {
        if self.battle_stats.on {
            v["flawless"] = json!(self.stats_flawless());
        }
        if self.devices_any() {
            v["devices"] = self.device_summary();
        }
        if self.finish_rules.any {
            v["finishRule"] = json!(self.finish_rule_hit());
            v["finishRules"] = self.finish_rule_rows();
        }
    }

    /// Settlement retains operators that died or withdrew as well as survivors.
    pub fn settlement_operators(&self) -> Value {
        json!(self.world.op.iter().enumerate().filter_map(|(u,op)|{
            let op=op.as_ref()?;
            let (x,y)=self.world.pos[u];
            let mut row = json!({"uid":u,"id":self.ops[op.template as usize].char_id,
                "alive":self.world.alive[u],"hp":self.world.hp[u].to_f64(),"pos":[x.to_f64(),y.to_f64()],
                "direction":crate::systems::deploy::dir_name(op.range_dir),
                "sp":op.skill.map(|s|s.sp.to_f64()),"skill_active":op.skill.is_some_and(|s|s.active.is_some())});
            if self.battle_stats.on {
                row["stats"] = self.battle_stats.get(u as crate::world::Uid).cloned().unwrap_or_default().to_json();
                row["stats"]["shield_left"] = json!(self.stats_shield_left(u as crate::world::Uid).to_f64());
            }
            Some(row)
        }).collect::<Vec<_>>())
    }

    pub(crate) fn session_begin_input(&mut self) {
        self.session_input.skill_reasons.clear();
        let mut seen = std::collections::BTreeSet::new();
        for (id, op) in std::mem::take(&mut self.session_input.pending) {
            let key = match &op {
                Operation::Deploy { card, .. } => Some(format!("deploy:{card}")),
                Operation::Skill { uid, slot } => Some(format!("skill:{uid}:{}", extra_slot(*slot).unwrap_or(0))),
                Operation::SkillStop { uid, slot } => Some(format!("skill_stop:{uid}:{}", slot.unwrap_or(0))),
                Operation::DeviceRelease { uid } => Some(format!("device_release:{uid}")),
                Operation::Retreat { uid } => Some(format!("retreat:{uid}")),
                Operation::Ui { action } => Some(format!("ui:{action}")),
                _ => None,
            };
            if key.is_some_and(|k| !seen.insert(k)) {
                self.session_input.receipts.push(json!({"kind":"op_receipt","id":id,"frame":self.frame,"accepted":false,"reason":"duplicate_operation_in_frame"}));
                continue;
            }
            let result = self.session_enqueue(&op);
            match result {
                Ok((script,order)) => {
                    if matches!(op,Operation::Script{..}|Operation::Ui{..}) {
                        self.session_accept(id,script,order);
                    } else {
                        self.session_input.attempts.push((id,op,script));
                    }
                }
                Err(reason)=>self.session_input.receipts.push(json!({"kind":"op_receipt","id":id,"frame":self.frame,"accepted":false,"reason":reason})),
            }
        }
    }

    fn session_accept(&mut self, id: u64, script: String, order: Value) {
        self.session_input
            .log
            .push(json!({"id":id,"frame":self.frame,"script":script,"order":order}));
        self.session_input
            .receipts
            .push(json!({"kind":"op_receipt","id":id,"frame":self.frame,"accepted":true}));
    }

    fn session_enqueue(&mut self, op: &Operation) -> Result<(String, Value), String> {
        let (script, order) = match op {
            Operation::Deploy {
                card,
                col,
                row,
                dir,
            } => {
                let o = DeployOrder {
                    tick: self.frame,
                    char_id: card.clone(),
                    col: *col,
                    row: *row,
                    direction: direction(dir)?,
                };
                self.session_deploy_check(&o)?;
                ("deployScript".into(), serde_json::to_value(o).unwrap())
            }
            Operation::Skill { uid, slot } | Operation::SkillStop { uid, slot }
                if extra_slot(*slot).is_some() || matches!(op, Operation::SkillStop { .. }) =>
            {
                let slot = extra_slot(*slot).ok_or("skill_stop_needs_extra_slot")?;
                let u = *uid as usize;
                let p = self.world.op.get(u).and_then(Option::as_ref).filter(|_| self.world.alive[u]).ok_or("unit_not_alive")?;
                let o = crate::extra_skill::ExtraSkillOrder {
                    tick: self.frame,
                    char_id: self.ops[p.template as usize].char_id.clone(),
                    uid: Some(*uid),
                    slot,
                    stop: matches!(op, Operation::SkillStop { .. }),
                };
                ("extraSkillScript".into(), serde_json::to_value(o).unwrap())
            }
            Operation::DeviceRelease { uid } => {
                let id = self.device_id_of(*uid).ok_or("device_not_present")?;
                let o = crate::device_work::DeviceOrder { tick: self.frame, id, uid: Some(*uid), op: "release".into() };
                ("deviceScript".into(), serde_json::to_value(o).unwrap())
            }
            Operation::Retreat { uid } | Operation::Skill { uid, .. } | Operation::SkillStop { uid, .. } => {
                let u = *uid as usize;
                let p = self
                    .world
                    .op
                    .get(u)
                    .and_then(Option::as_ref)
                    .filter(|_| self.world.alive[u])
                    .ok_or("unit_not_alive")?;
                let card = &self.ops[p.template as usize].char_id;
                let script = if matches!(op, Operation::Skill { .. }) {
                    "skillScript"
                } else {
                    "retreatScript"
                };
                (
                    script.into(),
                    json!({"tick":self.frame,"charId":card,"uid":uid}),
                )
            }
            Operation::Ui { action } => {
                self.game_mode_check_ui_action(action)?;
                ("uiScript".into(), json!({"tick":self.frame,"action":action}))
            }
            Operation::Script { script, order } => (script.clone(), order.clone()),
        };
        if script == "skillScript" || script == "retreatScript" {
            let uid = order
                .get("uid")
                .and_then(Value::as_u64)
                .map(u32::try_from)
                .transpose()
                .map_err(|e| e.to_string())?;
            self.session_input
                .targets
                .entry((
                    script.clone(),
                    order["tick"].as_u64().ok_or("tick required")? as u32,
                    order["charId"].as_str().ok_or("charId required")?.into(),
                ))
                .or_default()
                .push(uid);
        }
        match script.as_str() {
            "deployScript" => {
                let o: DeployOrder =
                    serde_json::from_value(order.clone()).map_err(|e| e.to_string())?;
                direction(crate::systems::deploy::dir_name(o.direction))?;
                if self
                    .level
                    .tile(Cell {
                        row: o.row,
                        col: o.col,
                    })
                    .is_none()
                {
                    return Err("tile_outside_map".into());
                }
                if !self.ops.iter().any(|t| t.char_id == o.char_id)
                    && !self.remaining_is_card(&o.char_id)
                    && !crate::crowd_summons::is_summon_deploy_id(&o.char_id)
                    && !crate::enemy_casting_tokens::has_card_source(&o.char_id)
                {
                    return Err("unknown_card".into());
                }
                self.deploy_queue.push_back(o);
                self.deploy_queue.make_contiguous().sort_by_key(|o| o.tick);
            }
            "skillScript" => {
                self.skill_orders.push(
                    serde_json::from_value::<SkillOrder>(order.clone())
                        .map_err(|e| e.to_string())?,
                );
                self.skill_orders.sort_by_key(|o| o.tick);
            }
            "retreatScript" => {
                self.retreat_orders.push_back(
                    serde_json::from_value::<RetreatOrder>(order.clone())
                        .map_err(|e| e.to_string())?,
                );
                self.retreat_orders
                    .make_contiguous()
                    .sort_by_key(|o| o.tick);
            }
            "uiScript" => {
                self.game_mode.ui.push(serde_json::from_value::<UiOrder>(order.clone())
                    .map_err(|e| e.to_string())?);
                self.game_mode.ui.sort_by_key(|o| o.tick);
            }
            "extraSkillScript" => {
                let o = serde_json::from_value::<crate::extra_skill::ExtraSkillOrder>(order.clone()).map_err(|e| e.to_string())?;
                let at = self.extra_skills.orders.partition_point(|x| x.tick <= o.tick);
                self.extra_skills.orders.insert(at, o);
            }
            "deviceScript" => {
                let o = serde_json::from_value::<crate::device_work::DeviceOrder>(order.clone()).map_err(|e| e.to_string())?;
                let at = self.devices.orders.partition_point(|x| x.tick <= o.tick);
                self.devices.orders.insert(at, o);
            }
            _ => return Err("unknown_script".into()),
        }
        Ok((script, order))
    }

    pub(crate) fn session_end_input(&mut self) {
        for (id, op, script) in std::mem::take(&mut self.session_input.attempts) {
            let (order, reason) = match &op {
                Operation::Deploy { card, col, row, .. } => {
                    if let Some(i) = self.deploy_queue.iter().position(|o| {
                        o.tick == self.frame && o.char_id == *card && o.col == *col && o.row == *row
                    }) {
                        let o = self.deploy_queue.remove(i).unwrap();
                        let reason = self
                            .session_deploy_check(&o)
                            .err()
                            .unwrap_or_else(|| "deployment_not_ready".into());
                        (serde_json::to_value(o).unwrap(), Some(reason))
                    } else {
                        (
                            json!({"tick":self.frame,"charId":card,"col":col,"row":row,"direction":match &op{Operation::Deploy{dir,..}=>dir.to_ascii_uppercase(),_=>unreachable!()}}),
                            None,
                        )
                    }
                }
                Operation::Skill { uid, slot } | Operation::SkillStop { uid, slot } if script == "extraSkillScript" => {
                    let slot = extra_slot(*slot).unwrap_or(0);
                    let stop = matches!(op, Operation::SkillStop { .. });
                    let card = self.ops[self.world.op[*uid as usize].as_ref().unwrap().template as usize].char_id.clone();
                    let order = serde_json::to_value(crate::extra_skill::ExtraSkillOrder {
                        tick: self.frame, char_id: card, uid: Some(*uid), slot, stop,
                    })
                    .unwrap();
                    let reason = match self.extra_skills.results.iter().find(|r| r.0 == *uid && r.1 == slot && r.2 == stop) {
                        Some((.., Ok(()))) => None,
                        Some((.., Err(why))) => Some(why.clone()),
                        None => Some("extra_skill_not_processed".into()),
                    };
                    (order, reason)
                }
                Operation::DeviceRelease { uid } => {
                    let order = json!({"tick":self.frame,"id":self.device_id_bound(*uid),"uid":uid,"op":"release"});
                    let reason = match self.devices.results.iter().find(|r| r.0 == *uid && r.1 == "release") {
                        Some((.., Ok(()))) => None,
                        Some((.., Err(why))) => Some(why.clone()),
                        None => Some("device_order_not_processed".into()),
                    };
                    (order, reason)
                }
                Operation::SkillStop { .. } => unreachable!(),
                Operation::Skill { uid, .. } => {
                    let card = self.ops
                        [self.world.op[*uid as usize].as_ref().unwrap().template as usize]
                        .char_id
                        .clone();
                    let order = json!({"tick":self.frame,"charId":card,"uid":uid});
                    let reason = self
                        .skill_orders
                        .iter()
                        .enumerate()
                        .position(|(i, o)| {
                            o.tick == self.frame
                                && o.char_id == card
                                && self.skill_order_target(i, &card) == Some(*uid)
                        })
                        .map(|i| {
                            self.pop_skill_order(i, &card);
                            self.session_input
                                .skill_reasons
                                .get(uid)
                                .cloned()
                                .unwrap_or_else(|| "skill_not_ready_or_locked".into())
                        });
                    (order, reason)
                }
                Operation::Retreat { uid } => {
                    let card = self.ops
                        [self.world.op[*uid as usize].as_ref().unwrap().template as usize]
                        .char_id
                        .clone();
                    (
                        json!({"tick":self.frame,"charId":card,"uid":uid}),
                        self.world.alive[*uid as usize].then(|| if self.fan_forbid_retreat(*uid) { "retreat_forbidden" } else { "unit_not_withdrawable" }.into()),
                    )
                }
                Operation::Script { .. } | Operation::Ui { .. } => unreachable!(),
            };
            if let Some(reason) = reason {
                self.session_input.receipts.push(json!({"kind":"op_receipt","id":id,"frame":self.frame,"accepted":false,"reason":reason}));
            } else {
                self.session_accept(id, script, order);
            }
        }
    }

    pub(crate) fn session_token_cards(&self) -> std::vec::IntoIter<Value> {
        let mut cards:Vec<_>=self.token_cards.iter().filter_map(|c|{let key=c.key.as_ref()?;
            self.remaining_is_card(key).then(||json!({"card":key,"kind":"token","remaining":self.remaining_card_count(key),"cooldown":0,
                "cost":self.ops.iter().position(|o|o.char_id==*key).map(|i|self.remaining_card_cost(i,self.ops[i].cost))}))
        }).collect();
        cards.extend(self.session_crowd_cards());
        cards.extend(self.session_passive_cards());
        cards.extend(self.session_small_a_cards());
        cards.extend(self.session_casting_cards());
        let mut seen = std::collections::BTreeSet::new();
        cards.retain(|c| seen.insert(c["card"].as_str().unwrap_or_default().to_string()));
        cards.into_iter()
    }
}
