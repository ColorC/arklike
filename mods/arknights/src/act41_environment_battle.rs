//! Production Act41 environment lifecycle and shared hit-range dispatch.
use crate::{
    act41_environment::{Act41Environment, BattleHost, BattleReader, Config, HitTarget},
    battle::Battle,
    event::Sink,
    world::Uid,
};
use serde_json::Value;

fn env_assets() -> &'static Value {
    static DATA: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("env_system_assets.json"))
            .expect("environment source fields")
    })
}
fn display_assets() -> &'static Value {
    static DATA: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("act41_display_ranges.json"))
            .expect("UnitMode display field source")
    })
}
fn one<'a>(cs: &'a [Value], name: &str) -> Result<&'a Value, String> {
    let mut values = cs.iter().filter(|c| c["class"] == name);
    let first = values
        .next()
        .ok_or_else(|| format!("Act41 component {name} missing"))?;
    if values.next().is_some() {
        return Err(format!("Act41 component {name} duplicated"));
    }
    Ok(&first["fields"])
}

impl<S: Sink> Battle<S> {
    pub(crate) fn init_act41_environment(
        &mut self,
        key: &str,
        rune: &Value,
    ) -> Result<bool, String> {
        let Some(cs) = env_assets()["entities"][key.to_ascii_lowercase()]["components"].as_array()
        else {
            return Ok(false);
        };
        if !cs.iter().any(|c| c["class"] == "Act41SideManager") {
            return Ok(false);
        }
        const CLASSES: [&str; 7] = [
            "GlobalEnvSystem",
            "EnvRegisterViewHitRange",
            "UnitBornFinishManager",
            "DummyBornFinishManager",
            "Act41SideManager",
            "EnvEnableBuffToTargetsOnTile",
            "EnvLineCoverTiles",
        ];
        if cs.len() != CLASSES.len()
            || cs
                .iter()
                .any(|c| !CLASSES.contains(&c["class"].as_str().unwrap_or("")))
        {
            return Err("Act41 component graph contains an unimplemented executor".into());
        }
        for class in CLASSES {
            if one(cs, class)?["m_Enabled"].as_i64() != Some(1) {
                return Err(format!("Act41 disabled {class} lifecycle unsupported"));
            }
        }
        let global = one(cs, "GlobalEnvSystem")?;
        let provider = one(cs, "EnvRegisterViewHitRange")?;
        let manager = one(cs, "Act41SideManager")?;
        let buffer = one(cs, "EnvEnableBuffToTargetsOnTile")?;
        let born = one(cs, "UnitBornFinishManager")?;
        let dummy = one(cs, "DummyBornFinishManager")?;
        if global["_lifeTimeSetting"]["allowAutoLoad"].as_i64() != Some(0)
            || !global["_lifeTimeSetting"]["autoReleaseBehaviour"].is_null()
        {
            return Err("Act41 global auto lifecycle Host missing".into());
        }
        if provider["_allowNotAliveTarget"].as_i64() != Some(0)
            || buffer["_allowNotAliveTarget"].as_i64() != Some(0)
        {
            return Err("Act41 not-alive executor branch Host missing".into());
        }
        if provider["_statusView"] != born["_bornEvent"]
            || provider["_statusNotView"] != born["_finishEvent"]
            || provider["_statusView"] != dummy["_bornEvent"]
            || provider["_statusNotView"] != dummy["_finishEvent"]
            || born["_rebornEvent"].as_str() != Some("")
        {
            return Err("Act41 birth/finish/reborn status routing unsupported".into());
        }
        let side = match global["_sideType"].as_i64() {
            Some(1) => 0,
            Some(2) => 1,
            Some(4) => 2,
            _ => return Err("Act41 global side input missing".into()),
        };
        let mut board = global["_blackboard"]
            .as_array()
            .ok_or("Act41 prefab blackboard missing")?
            .clone();
        for pair in rune["blackboard"]
            .as_array()
            .ok_or("Act41 Rune blackboard missing")?
        {
            let name = pair["key"].as_str().ok_or("Act41 blackboard key missing")?;
            if let Some(i) = board.iter().position(|p| {
                p["key"]
                    .as_str()
                    .is_some_and(|k| k.eq_ignore_ascii_case(name))
            }) {
                board[i] = pair.clone();
            } else {
                board.push(pair.clone());
            }
        }
        let override_interval = board
            .iter()
            .find(|p| {
                p["key"]
                    .as_str()
                    .is_some_and(|k| k.eq_ignore_ascii_case("times"))
            })
            .map(|p| {
                let n = p["value"]
                    .as_f64()
                    .ok_or("Act41 Blackboard.times float missing")? as f32;
                Ok::<i32,&str>(crate::g3f::pc_blackboard_int(n))
            })
            .transpose()?;
        let config = Config::compile(manager, provider, buffer, side, override_interval)?;
        if self.environments.act41.contains_key(key) {
            return Err("Act41 duplicate environment creation unsupported".into());
        }
        self.environments
            .act41
            .insert(key.into(), Act41Environment::new(config));
        // Supports actual environment reinitialization after units already exist.
        // Constructors publish the empty dictionaries separately at Unit birth.
        for uid in self.world.registered_units.clone() {
            let tile = self.faction_root_tile_index(uid);
            self.environments
                .entities
                .born(uid, tile, self.world.side[uid as usize]);
            self.act41_entity_construct(uid)?;
            self.act41_unit_born(uid)?;
        }
        Ok(true)
    }
    pub(crate) fn act41_entity_construct(&mut self, uid: Uid) -> Result<(), String> {
        if !self.world.hit_ranges.constructed(uid) {
            return Err(format!(
                "Entity {uid} native HitRangeManager constructor not published"
            ));
        }
        Ok(())
    }
    pub(crate) fn act41_unit_born(&mut self, uid: Uid) -> Result<(), String> {
        // Entity.HitRangeManager exists before UNIT_BORN; this is also the
        // admission point for legacy spawn paths which publish that callback.
        self.act41_entity_construct(uid)?;
        let mut envs = std::mem::take(&mut self.environments.act41);
        let result: Result<(), String> = (|| {
            for env in envs.values_mut() {
                self.world
                    .hit_ranges
                    .register_view(uid, env.config.clone())?;
                env.born(&BattleReader { battle: self }, uid)?;
            }
            Ok(())
        })();
        self.environments.act41 = envs;
        result?;
        if let Some(tile) = self
            .environments
            .entities
            .entities
            .get(&uid)
            .and_then(|e| e.tile)
        {
            self.act41_tile_event(uid, tile, true)?;
        }
        Ok(())
    }
    pub(crate) fn act41_unit_finish(&mut self, uid: Uid) -> Result<(), String> {
        if let Some(tile) = self
            .environments
            .entities
            .entities
            .get(&uid)
            .and_then(|e| e.tile)
        {
            self.act41_tile_event(uid, tile, false)?;
        }
        for env in self.environments.act41.values_mut() {
            env.finish_with_registry(&mut self.world.hit_ranges, uid)?;
        }
        Ok(())
    }
    pub(crate) fn act41_tile_event(
        &mut self,
        uid: Uid,
        tile: usize,
        enter: bool,
    ) -> Result<(), String> {
        let mut envs = std::mem::take(&mut self.environments.act41);
        let registry = self.world.hit_ranges.clone();
        let result: Result<(), String> = (|| {
            for env in envs.values_mut() {
                let mut h = BattleHost {
                    battle: self,
                    registry: &registry,
                };
                if enter {
                    env.tile_enter(&mut h, tile, uid)?;
                } else {
                    env.tile_leave(&mut h, tile, uid)?;
                }
            }
            Ok(())
        })();
        self.environments.act41 = envs;
        result
    }
    pub(crate) fn reset_act41_environments(&mut self) -> Result<(), String> {
        let mut envs = std::mem::take(&mut self.environments.act41);
        for env in envs.values_mut() {
            env.unregister_all(&mut self.world.hit_ranges)?;
        }
        let registry = self.world.hit_ranges.clone();
        for env in envs.values_mut() {
            env.destroy(&mut BattleHost {
                battle: self,
                registry: &registry,
            })?;
        }
        Ok(())
    }
    pub(crate) fn act41_mark_dirty(&mut self, uid: Uid) {
        for env in self.environments.act41.values_mut() {
            env.mark_dirty(uid);
        }
    }
    pub(crate) fn act41_environment_tick(&mut self) -> Result<(), String> {
        let mut envs = std::mem::take(&mut self.environments.act41);
        let registry = self.world.hit_ranges.clone();
        let frame = self.frame;
        let result: Result<(), String> = (|| {
            for env in envs.values_mut() {
                let mut h = BattleHost {
                    battle: self,
                    registry: &registry,
                };
                env.tick_manager(&mut h, frame)?;
                env.tick_buffs(&mut h)?;
            }
            Ok(())
        })();
        self.environments.act41 = envs;
        result
    }
    pub(crate) fn native_act41_display_tiles(&self, uid: Uid) -> Result<Vec<usize>, String> {
        let u = uid as usize;
        let op = self.world.op[u]
            .as_ref()
            .ok_or("Act41 Character display Host missing")?;
        let key = &self.ops[op.template as usize].char_id;
        let state = self.world.comp[u]
            .as_ref()
            .ok_or("Act41 Unit.currentMode missing")?;
        if !state.mode_known {
            return Err("Act41 Unit.currentMode unknown".into());
        }
        if !state.mode_present {
            return Ok(Vec::new());
        }
        let modes = display_assets()["entities"][key]
            .as_array()
            .ok_or_else(|| format!("Act41 {key}: original Unit._modes display fields missing"))?;
        let mode = modes
            .get(state.mode as usize)
            .ok_or("Act41 current mode index outside original _modes")?;
        if mode["primary_present"].as_bool() != Some(true) {
            return Ok(Vec::new());
        }
        let mut tiles = self.native_sight_tiles(uid)?;
        for extra in mode["extra"]
            .as_array()
            .ok_or("Act41 original extra display array missing")?
        {
            if extra.is_null() {
                return Err("Act41 original extra display range is null".into());
            }
            if extra["class"] == "EmptyRangeSelector" {
                continue;
            }
            if !matches!(
                extra["class"].as_str(),
                Some(
                    "RangeSelector"
                        | "AdvancedSelector"
                        | "SecondaryFilterAdvancedSelector"
                        | "BlockedOrAdvancedSelector"
                )
            ) {
                return Err(format!(
                    "Act41 extra drawable {} Host missing",
                    extra["class"]
                ));
            }
            let ranges = extra["ranges"]
                .as_array()
                .ok_or("Act41 extra range components missing")?;
            let [range] = ranges.as_slice() else {
                return Err("Act41 extra range component identity ambiguous".into());
            };
            let f = &range["fields"];
            if f["m_Enabled"].as_i64() != Some(1) || f["_useBlackboardRangeId"].as_i64() != Some(0)
            {
                return Err("Act41 extra range dynamic lifecycle Host missing".into());
            }
            let base = match range["class"].as_str() {
                Some("ConstBoxRange") => crate::selector_runtime::fixed_grid(
                    f["_rangeId"]
                        .as_str()
                        .ok_or("Act41 ConstBoxRange ID missing")?,
                )
                .ok_or("Act41 extra ConstBoxRange RangeDB missing")?
                .to_vec(),
                Some("AutoLoadBoxRange") => self
                    .current_base_range(uid)
                    .ok_or("Act41 extra AutoLoadBoxRange source missing")?
                    .to_vec(),
                _ => {
                    return Err(format!(
                        "Act41 extra drawable Range {} Host missing",
                        range["class"]
                    ))
                }
            };
            let grids = Self::extend_range(
                &base,
                if f["_extendable"].as_i64() == Some(1) {
                    op.range_extend
                } else {
                    0
                },
            );
            for row in 0..self.level.height {
                for col in 0..self.level.width {
                    let cell = crate::data::Cell { row, col };
                    if self.fixed_grid_contains_cell(uid, &grids, cell) {
                        let tile = (row * self.level.width + col) as usize;
                        if !tiles.contains(&tile) {
                            tiles.push(tile);
                        }
                    }
                }
            }
        }
        Ok(tiles)
    }
    /// Result path for shared selector candidates; the error is additionally
    /// retained so callers which already catch selector errors cannot erase it.
    pub(crate) fn env_target_hit_range(&self, owner: Uid, target: Uid) -> Result<bool, String> {
        let value = self.act41_target_in_hit_range(&self.world.hit_ranges, owner, target);
        if let Err(why) = &value {
            self.environments
                .act41_query_errors
                .borrow_mut()
                .push(why.clone());
        }
        value
    }
    pub(crate) fn env_source_tile_hit_range(
        &self,
        owner: Uid,
        tile: usize,
    ) -> Result<bool, String> {
        let value =
            self.act41_source_hit_range(&self.world.hit_ranges, owner, HitTarget::Tile(tile));
        if let Err(why) = &value {
            self.environments
                .act41_query_errors
                .borrow_mut()
                .push(why.clone());
        }
        value
    }
    /// Legacy bool selection callers have a same-tick fatal error mailbox.
    /// False after an Err is never an unreported target rejection.
    pub(crate) fn env_target_allowed(&self, owner: Uid, target: Uid) -> bool {
        if !self.environments.act41_query_errors.borrow().is_empty() {
            return false;
        }
        match self.env_target_hit_range(owner, target) {
            Ok(v) => v,
            Err(_) => false,
        }
    }
    pub(crate) fn act41_query_failed(&self) -> bool {
        !self.environments.act41_query_errors.borrow().is_empty()
    }
    pub(crate) fn act41_fail(&mut self, why: String) {
        self.environments.act41_failed = true;
        self.refuse(crate::backend::Mech::LevelRunes, why.clone());
        if self.strict_error.is_none() {
            self.strict_error = Some(format!("Act41 source/Host failure: {why}"));
        }
    }
    pub(crate) fn act41_flush_query_errors(&mut self) -> bool {
        let errors = std::mem::take(&mut *self.environments.act41_query_errors.borrow_mut());
        if errors.is_empty() {
            return false;
        }
        for why in errors {
            self.act41_fail(why);
        }
        true
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    fn rune() -> Value {
        serde_json::json!({"key":"env_system_new","blackboard":[{"key":"key","valueStr":"env_026_act41side"}]})
    }
    fn battle() -> Battle<crate::event::NullSink> {
        let data = crate::c10e_tests::data().expect("actual Battle data required");
        let mut b = Battle::new(
            data,
            &crate::c13_tests::basic(),
            crate::event::NullSink,
            false,
        )
        .unwrap();
        b.level.global_env_runes = vec![rune()];
        b.init_environment_systems(data);
        b
    }
    fn deployed(b: &mut Battle<crate::event::NullSink>) -> Uid {
        for _ in 0..100 {
            b.tick();
            if let Some(&u) = b.live_ops.first() {
                return u;
            }
        }
        panic!("actual deployment did not happen")
    }
    #[test]
    fn actual_environment_registers_provider_and_ticks_native_tiles() {
        let mut b = battle();
        let op = deployed(&mut b);
        assert!(b.environments.act41.contains_key("env_026_act41side"));
        assert!(b.world.hit_ranges.constructed(op));
        let wanted = b.native_act41_display_tiles(op).unwrap();
        assert!(!wanted.is_empty());
        for _ in 0..3 {
            b.tick();
        }
        assert!(b.environments.act41["env_026_act41side"]
            .in_view
            .iter()
            .all(|t| wanted.contains(t)));
        assert!(!b
            .refused
            .iter()
            .any(|(_, s)| s.contains("_specialAllowedTag")));
    }
    #[test]
    fn actual_blackboard_fractional_times_uses_pc_floor_then_unsigned_interval() {
        let mut b=battle();
        b.reset_act41_environments().unwrap();
        let rune=serde_json::json!({"key":"env_system_new","blackboard":[
            {"key":"key","value":0.0,"valueStr":"env_026_act41side"},
            {"key":"times","value":-0.5,"valueStr":null}
        ]});
        assert_eq!(b.init_act41_environment("env_026_act41side",&rune),Ok(true));
        assert_eq!(b.environments.act41["env_026_act41side"].config.interval,u32::MAX);
    }
    #[test]
    fn actual_shared_selector_query_propagates_missing_host_to_fatal_boundary() {
        let mut b = battle();
        let op = deployed(&mut b);
        let missing = b.world.len() as Uid + 100;
        assert!(b.env_target_hit_range(op, missing).is_err());
        assert!(b.act41_flush_query_errors());
        assert!(b.strict_error.is_some());
        assert!(b
            .refused
            .iter()
            .any(|(_, s)| s.contains("HitRangeManager ctor")));
    }
    #[test]
    fn actual_filter_tag_changes_shared_target_query_without_id_special_case() {
        let mut b = battle();
        let op = deployed(&mut b);
        let target = loop {
            b.tick();
            if let Some(&u) = b.live_enemies.first() {
                break u;
            }
        };
        b.world.unit_meta[op as usize]
            .filter_tags
            .push(crate::act41_environment::VIEW_BLOCK_TAG.into());
        assert!(!b.env_target_hit_range(op, target).unwrap());
        assert!(!b.env_target_allowed(op, target));
        assert!(b.env_target_hit_range(target, op).unwrap()); // hostile source is unselected
    }
    fn enemy(b: &mut Battle<crate::event::NullSink>) -> Uid {
        for _ in 0..500 {
            if let Some(&e) = b.live_enemies.first() {
                return e;
            }
            b.tick();
        }
        panic!("actual scheduler enemy missing")
    }
    fn locate(b: &mut Battle<crate::event::NullSink>, e: Uid, tile: usize) {
        let cell = crate::data::Cell {
            row: tile as i32 / b.level.width,
            col: tile as i32 % b.level.width,
        };
        b.world.pos[e as usize] = crate::route::centre(cell);
        b.world.motion[e as usize].current_tile = Some(cell);
        b.root_tile_changed_event(e);
    }
    #[test]
    fn actual_fixed_frame_view_adds_and_tile_leave_removes_original_buff() {
        let mut b = battle();
        let op = deployed(&mut b);
        let target = enemy(&mut b);
        let wanted = b.native_act41_display_tiles(op).unwrap();
        let tile = wanted[0];
        locate(&mut b, target, tile);
        // Fresh manager instance and native timers: zero lastUpdatedFrame.
        let cfg = b.environments.act41["env_026_act41side"].config.clone();
        b.reset_act41_environments().unwrap();
        let env = Act41Environment::new(cfg);
        b.environments.act41.insert("env_026_act41side".into(), env);
        for uid in b.world.registered_units.clone() {
            b.act41_unit_born(uid).unwrap();
        }
        b.frame = 2;
        b.act41_environment_tick().unwrap();
        assert!(b.environments.act41["env_026_act41side"].in_view.is_empty());
        assert!(!b
            .buffs
            .contains_enabled(target, "env_act41side[in_sight]", None));
        b.frame = 3;
        b.act41_environment_tick().unwrap();
        assert!(b.environments.act41["env_026_act41side"]
            .in_view
            .contains(&tile));
        assert!(b
            .buffs
            .contains_enabled(target, "env_act41side[in_sight]", None));
        // Synchronous native tile leave removes the exact retained BuffUID.
        b.act41_tile_event(target, tile, false).unwrap();
        assert!(!b
            .buffs
            .contains_enabled(target, "env_act41side[in_sight]", None));
        b.act41_tile_event(target, tile, true).unwrap();
        assert!(b
            .buffs
            .contains_enabled(target, "env_act41side[in_sight]", None));
        b.finish_unit(target, None, "withdraw");
        assert!(!b
            .buffs
            .contains_enabled(target, "env_act41side[in_sight]", None));
    }
    #[test]
    fn actual_ordered_tile_tag_blocker_occludes_shared_entity_and_tile_queries() {
        let mut b = battle();
        let op = deployed(&mut b);
        let target = enemy(&mut b);
        let origin = b.environments.entities.entities[&op].tile.unwrap();
        let row = origin as i32 / b.level.width;
        let col = origin as i32 % b.level.width;
        let direction = if col + 3 < b.level.width { 1 } else { -1 };
        let blocker_tile = (row * b.level.width + col + direction) as usize;
        let target_tile = (row * b.level.width + col + 3 * direction) as usize;
        assert!(target_tile < b.level.tiles.len());
        locate(&mut b, target, target_tile);
        // Obtain a second Enemy through the actual native scheduler spawn path.
        let old = b.world.len();
        let template = b.world.enemy[target as usize].unwrap().template as usize;
        let route = b.world.mover[target as usize].expect("actual enemy has compiled movement").plan as usize;
        b.spawn_enemy(
            template,
            route,
            crate::fp::Fp::ZERO,
            crate::fp::Fp::ZERO,
            (0, 0, 0),
        );
        let blocker = (old..b.world.len())
            .find(|&u| b.world.enemy[u].is_some())
            .expect("actual blocker spawn") as Uid;
        locate(&mut b, blocker, blocker_tile);
        b.world.unit_meta[blocker as usize]
            .filter_tags
            .push(crate::act41_environment::VIEW_BLOCK_TAG.into());
        assert!(!b.env_target_hit_range(op, target).unwrap());
        assert!(!b.env_source_tile_hit_range(op, target_tile).unwrap());
        b.world.unit_meta[blocker as usize].filter_tags.clear();
        assert!(b.env_target_hit_range(op, target).unwrap());
        assert!(b.env_source_tile_hit_range(op, target_tile).unwrap());
    }
}
