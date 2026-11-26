//! [STUB Act29SideManager] Ordinary node and Rune environment entry points.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    data::Cell,
    enemy_environment_tile_condition_hosts::Plan,
    event::Sink,
    fp::Fp,
    nodes::BbRef,
    systems::nodes::Ctx,
    world::Uid,
};
impl<S: Sink> Battle<S> {
    pub(crate) fn init_tile_condition_environment(&mut self, key: &str) -> Result<bool, String> {
        // Class dispatch from the existing source asset catalog, not stage IDs.
        let assets: serde_json::Value =
            serde_json::from_str(crate::rule_data_str!("env_system_assets.json"))
                .expect("environment assets");
        let Some(components) = assets["entities"][key]["components"].as_array() else {
            return Ok(false);
        };
        if components.iter().any(|c| c["class"] == "Act29SideManager") {
            self.enemy_environment_tiles.present.insert(key.into());
            self.enemy_environment_tiles
                .audio
                .insert(key.into(), "None".into());
            return Ok(true);
        }
        if components
            .iter()
            .any(|c| c["class"] == "PollutedAreaManager")
        {
            self.enemy_environment_tiles.pollution_environment = true;
            self.enemy_environment_tiles.present.insert(key.into());
            return Ok(true);
        }
        if components
            .iter()
            .any(|c| c["class"] == "Act35SideBattleManager")
        {
            self.enemy_environment_tiles.present.insert(key.into());
            self.enemy_environment_tiles
                .gems
                .entry(key.into())
                .or_default();
            return Ok(true);
        }
        Ok(false)
    }
    pub(crate) fn tile_condition_contains_environment(&self, key: &str) -> Result<bool, String> {
        if let Some(reason) = self.environments.failures.get(key) {
            return Err(reason.clone());
        }
        Ok(self.enemy_environment_tiles.present.contains(key)
            || self.environments.systems.contains_key(key))
    }
    pub(crate) fn current_run_gold(&self) -> Option<u32> {
        self.game_mode.gold.or(self.enemy_environment_tiles.gold)
    }
    fn ensure_current_run_gold(&mut self) -> Option<u32> {
        if self.game_mode.gold.is_none() {
            self.game_mode.gold = self.enemy_environment_tiles.gold;
        }
        self.game_mode.gold
    }
    pub(crate) fn environment_root(&self, uid: Uid) -> Option<Cell> {
        self.world.op[uid as usize]
            .as_ref()
            .map(|o| o.tile)
            .or(self.world.motion[uid as usize].current_tile)
            .filter(|&c| self.level.tile(c).is_some())
    }
    fn environment_value(
        &self,
        cx: &Ctx,
        value: BbRef,
        fallback: Option<f32>,
    ) -> Result<f32, String> {
        match value {
            BbRef::Lit(v) => v.or(fallback),
            BbRef::Rt(_) => cx.buff.and_then(|b| self.bb_get(b, value)),
        }
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("environment operand {value:?} missing"))
    }
    pub(crate) fn clear_tile_global(&mut self, key: &str) {
        if let Some(host) = self.enemy_environment_tiles.globals.remove(key) {
            for (_, id) in host.held {
                if !self.buffs.insts[id as usize].finished {
                    self.remove_buff(id, "tile_global_removed");
                }
            }
        }
    }
    // [STUB CreateTileBindingGlobalBuff] The emitted global Buff owns
    // persistent cells (INFINITY in the prefab), and actual recipient Buff
    // UIDs. Leaving its cells or removing the global Host revokes only them.
    pub(crate) fn sync_environment_tile_globals(&mut self) {
        if self.enemy_environment_tiles.globals.is_empty() {
            return;
        }
        let shared = self.shared_global_cells();
        for (key, mut host) in std::mem::take(&mut self.enemy_environment_tiles.globals) {
            let mut wanted = std::collections::BTreeMap::new();
            for &uid in &self.world.registered_units {
                if !self.world.alive[uid as usize]
                    // [STUB RemovableSharedRandomTileGlobalBuff] The global
                    // prefab's targetSide includes enemies on 年代印痕 (3).
                    // Keep the original Buff template's side branches; an
                    // allied-only query suppresses enemy mode listeners.
                    || self.world.side[uid as usize].mask() & host.target_side == 0
                {
                    continue;
                }
                if let Some(c) = self.environment_root(uid) {
                    if let Some(&source) = host.cells.get(&(c.row, c.col)) {
                        wanted.insert(uid, source);
                    } else if host.shared.is_some() && shared.contains(&c) {
                        // Shared inputs from another global retain this
                        // producer's source and the common prefab's payload.
                        if let Some(&source) = host.cells.values().next() { wanted.insert(uid, source); }
                    }
                }
            }
            for (&uid, &id) in &host.held {
                if !wanted.contains_key(&uid) && !self.buffs.insts[id as usize].finished {
                    self.remove_buff(id, "tile_global_leave");
                }
            }
            host.held.retain(|uid, id| {
                wanted.contains_key(uid) && !self.buffs.insts[*id as usize].finished
            });
            for (uid, source) in wanted {
                if !host.held.contains_key(&uid) {
                    if let Some(id) = self.add_buff(host.spec, uid, Some(source)) {
                        host.held.insert(uid, id);
                    }
                }
            }
            self.enemy_environment_tiles.globals.insert(key, host);
        }
    }
    pub(crate) fn execute_environment_tile_node(
        &mut self,
        cx: &Ctx,
        p: &Plan,
    ) -> Result<bool, String> {
        match p {
            Plan::HasUnit {
                at,
                radius,
                fallback,
                side,
                buff,
                exclude,
            } => {
                let Some(center) = self.node_role(cx, *at) else {
                    return Ok(false);
                };
                let radius = Fp::from_f32(self.environment_value(cx, *radius, Some(*fallback))?);
                if radius < Fp::ZERO {
                    return Err("unit range radius negative".into());
                }
                let pos = self.world.pos[center as usize];
                Ok(self.world.registered_units.iter().copied().any(|u| {
                    self.world.alive[u as usize]
                        && (!*exclude || u != center)
                        && side.is_none_or(|s| self.world.side[u as usize].mask() == s as i64)
                        && buff
                            .as_ref()
                            .is_none_or(|key| self.buffs.contains_enabled(u, key, None))
                        && crate::route::distance(pos, self.world.pos[u as usize]) <= radius
                }))
            }
            Plan::StealGold => {
                // RoguelikeShowToastRL05.Execute (token, RVA
                // , rule-spec file L53-58): without a roguelike game
                // mode the node returns false; otherwise (L59-72) it only
                // hands {_toastTypeRL05, _lastTime} to UIToastController.Show
                // and returns true. It never reads or writes
                // RoguelikeInput.meta.gold: the in-battle gold is the fixed
                // battle-start input (only written by
                // RoguelikeBattleStartControllerPlugin.OverrideInParams,
                // token L809). The toast is presentation, so the
                // node keeps only its success/failure; the stolen ingot is
                // settled outside battle from rogue_thief_reach_exit.
                // 【猜想】FUN_1805b2a10(IGameMode) is the roguelike-mode test,
                // the same equivalence IsMimicEnemy uses (systems/nodes.rs).
                Ok(!self.topic_id.is_empty())
            }
            Plan::Gold { out } => {
                // AssignGoldToBlackboard.Execute (token, RVA
                // , L58-89) assigns RoguelikeGameMode.get_gold
                // (RVA L144-145: m_input.meta.gold) to
                // _blackboardKey; a non-roguelike mode returns false. The
                // value is the battle-start RoguelikeInput.meta.gold, carried
                // by the snapshot seam roguelikeInput.meta.gold. Absent input
                // stays an explicit refusal, never 0.
                if self.topic_id.is_empty() {
                    return Ok(false);
                }
                let value = self.ensure_current_run_gold()
                    .ok_or("AssignGoldToBlackboard current run gold input missing")?;
                let buff = cx.buff.ok_or("gold output Buff missing")?;
                if self
                    .rt_bb
                    .get(&buff)
                    .is_none_or(|v| v.get(*out as usize).is_none())
                {
                    return Err("gold output RT storage missing".into());
                }
                self.bb_set(buff, *out, value as f32);
                Ok(true)
            }
            Plan::TileKey { at, keys, exclude } => {
                let Some(c) = self
                    .node_role(cx, *at)
                    .and_then(|u| self.environment_root(u))
                else {
                    return Ok(false);
                };
                Ok(keys.contains(&self.level.tile(c).ok_or("root tile missing")?.key) != *exclude)
            }
            Plan::GemsOn {
                key,
                at,
                exclude_link,
                not,
            } => {
                if !self.tile_condition_contains_environment(key)? {
                    return Ok(false);
                }
                let Some(c) = self
                    .node_role(cx, *at)
                    .and_then(|u| self.environment_root(u))
                else {
                    return Ok(false);
                };
                let gems = self
                    .enemy_environment_tiles
                    .gems
                    .get(key)
                    .ok_or("Act35Side gems manager missing")?;
                Ok(gems
                    .get(&(c.row, c.col))
                    .is_some_and(|g| !exclude_link || g.kind != "Link")
                    != *not)
            }
            Plan::GemsCount {
                key,
                at,
                exclude_link,
                out,
                max,
                fallback,
            } => {
                if !self.tile_condition_contains_environment(key)?
                    || self.node_role(cx, *at).is_none()
                {
                    return Ok(false);
                }
                let gems = self
                    .enemy_environment_tiles
                    .gems
                    .get(key)
                    .ok_or("Act35Side gems manager missing")?;
                let count = gems
                    .values()
                    .filter(|g| !*exclude_link || g.kind != "Link")
                    .count();
                let max = self.environment_value(cx, *max, Some(*fallback))?;
                if max < 0. {
                    return Err("Act35Side negative gems cap".into());
                }
                let buff = cx.buff.ok_or("gems output Buff missing")?;
                if self
                    .rt_bb
                    .get(&buff)
                    .is_none_or(|v| v.get(*out as usize).is_none())
                {
                    return Err("gems output RT storage missing".into());
                }
                self.bb_set(buff, *out, (count as f32).min(max));
                Ok(true)
            }
            Plan::GemsWrite { key, at, kind } => {
                if !self.tile_condition_contains_environment(key)? {
                    return Ok(false);
                }
                let Some(uid) = self.node_role(cx, *at) else {
                    return Ok(false);
                };
                let Some(c) = self.environment_root(uid) else {
                    return Ok(false);
                };
                let gems = self
                    .enemy_environment_tiles
                    .gems
                    .get_mut(key)
                    .ok_or("Act35Side gems manager missing")?;
                if let Some(kind) = kind {
                    gems.insert(
                        (c.row, c.col),
                        crate::enemy_environment_tile_condition_hosts::Gem {
                            kind: kind.clone(),
                            source: uid,
                        },
                    );
                } else {
                    gems.remove(&(c.row, c.col));
                }
                Ok(true)
            }
            Plan::Loop {
                count,
                fallback,
                body,
                stop_on_success,
            } => {
                let n = self.environment_value(cx, *count, Some(*fallback))?;
                if n < 0. || n > i32::MAX as f32 {
                    return Err("Loop count outside supported counter".into());
                }
                for _ in 0..n as i32 {
                    let epoch = self.node_refusal_epoch;
                    let result = self.run_list(cx, body);
                    if self.node_refusal_epoch != epoch {
                        return Err("Loop body refused".into());
                    }
                    if *stop_on_success && result {
                        break;
                    }
                }
                Ok(true)
            }
            Plan::DeathPollute {
                at,
                radius,
                fallback,
                amount,
            } => {
                // [STUB Act31SideDeathPolluteTile] 假设：ground cells in
                // this actual farmland manager are its pollutable fields.
                // Ordinary stages without that manager have no farmland.
                if !self.enemy_environment_tiles.pollution_environment {
                    return Ok(false);
                }
                let Some(c) = self
                    .node_role(cx, *at)
                    .and_then(|u| self.environment_root(u))
                else {
                    return Ok(false);
                };
                let radius = self.environment_value(cx, *radius, Some(*fallback))?;
                let amount = self.environment_value(cx, *amount, None)?;
                if amount.fract() != 0. || amount < 0. || amount > i32::MAX as f32 {
                    return Err("death pollution counter malformed".into());
                }
                self.enemy_casting_tile_add_pollution(c, Fp::from_f32(radius), amount as i32, true)
            }
            Plan::TileGlobal {
                source,
                at,
                prefab,
                key,
                range,
                speed,
            } => {
                let (Some(source), Some(center)) = (
                    self.node_role(cx, *source),
                    self.node_role(cx, *at)
                        .and_then(|u| self.environment_root(u)),
                ) else {
                    return Ok(false);
                };
                let grids = self
                    .range_grids
                    .get(range)
                    .ok_or_else(|| format!("tile global range {range} missing"))?
                    .clone();
                // [STUB SharedRandomTileGlobalBuff] This node supplies its
                // authored tile selector's cells; the global prefab supplies
                // the key/lifetime. The handbook's allied penalty reads the
                // talent's attack_speed (-50), never a fixed enemy answer.
                let asset = crate::template::prefabs()
                    .globals
                    .get(prefab)
                    .ok_or("tile global prefab missing")?;
                if !asset
                    .classes
                    .iter()
                    .any(|c| c == "SharedRandomTileGlobalBuff")
                {
                    return Err("tile global prefab class unsupported".into());
                }
                let speed = Fp::from_f32(self.environment_value(cx, *speed, None)?);
                let buildable = crate::relic_global_remaining_spatial::fields(prefab)
                    .and_then(|f|f["fields"]["_buildableType"].as_i64())
                    .ok_or("shared tile buildable mask missing")?;
                let mut cells = Vec::new();
                for (dr, dc) in grids {
                    let c = Cell {
                        row: center.row + dr,
                        col: center.col + dc,
                    };
                    if self.level.tile(c).is_some_and(|t| t.buildable & buildable != 0) {
                        cells.push((c.row, c.col));
                    }
                }
                if !self.enemy_environment_tiles.globals.contains_key(key) {
                    let (spec,target_side) = self.shared_environment_spec(prefab, speed)?;
                    self.enemy_environment_tiles.globals.insert(
                        key.clone(),
                        crate::enemy_environment_tile_condition_hosts::TileGlobal {
                            cells: Default::default(),
                            shared: Some((prefab.clone(),speed)),
                            target_side,
                            spec,
                            held: Default::default(),
                        },
                    );
                }
                let host = self.enemy_environment_tiles.globals.get_mut(key).unwrap();
                for c in cells {
                    host.cells.entry(c).or_insert(source);
                }
                self.sync_environment_tile_globals();
                Ok(true)
            }
            Plan::Contains(key) => self.tile_condition_contains_environment(key),
            Plan::Audio { key, value } => {
                if !self.tile_condition_contains_environment(key)? {
                    return Ok(false);
                }
                Ok(self
                    .enemy_environment_tiles
                    .audio
                    .get(key)
                    .ok_or("Act29Side audio manager missing")?
                    == value)
            }
            Plan::SwitchAudio {
                key,
                opposite,
                value,
                text,
            } => {
                if !self.tile_condition_contains_environment(key)? {
                    return Ok(false);
                }
                let value = if *opposite {
                    match self
                        .enemy_environment_tiles
                        .audio
                        .get(key)
                        .map(String::as_str)
                    {
                        Some("Enthusiastic") => "Depressed",
                        Some("Depressed") => "Enthusiastic",
                        Some("None") => "Enthusiastic",
                        _ => return Err("Act29Side audio manager missing".into()),
                    }
                } else if let Some(text) = text {
                    match text.to_ascii_lowercase().as_str() {
                        "none" => "None",
                        "enthusiastic" => "Enthusiastic",
                        "depressed" => "Depressed",
                        _ => return Err("Act29Side audio name invalid".into()),
                    }
                } else {
                    let v = match value {
                        crate::nodes::BbRef::Lit(v) => *v,
                        crate::nodes::BbRef::Rt(i) => cx
                            .buff
                            .and_then(|b| self.bb_get(b, crate::nodes::BbRef::Rt(*i))),
                    }
                    .ok_or("Act29Side audio type input missing")?;
                    match v as i32 {
                        0 => "None",
                        1 => "Enthusiastic",
                        2 => "Depressed",
                        _ => return Err("Act29Side audio type out of range".into()),
                    }
                };
                self.enemy_environment_tiles
                    .audio
                    .insert(key.clone(), value.into());
                Ok(true)
            }
        }
    }
    pub(crate) fn run_environment_tile_node(&mut self, cx: &Ctx, p: &Plan) -> bool {
        match self.execute_environment_tile_node(cx, p) {
            Ok(v) => v,
            Err(e) => {
                self.refuse(
                    crate::backend::Mech::Component,
                    format!("[STUB environment tile] {e}"),
                );
                false
            }
        }
    }
}
