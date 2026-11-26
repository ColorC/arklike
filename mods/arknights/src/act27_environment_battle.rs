//! Concrete Act27 ordinary/roguelike Battle adapter. Core manager is shared
//! with source contract tests; every Buff list runs through faction_buffs.
use crate::{
    act27_environment::{
        self as native, Act27Host, Act27State, CityEvent, EntityClass, Mode, PaintEntity, PaintTile,
    },
    battle::Battle,
    data::Cell,
    event::{Side, Sink},
    faction_tiles::TileSide,
    fp::Fp,
    world::Uid,
};
use serde_json::Value;

struct Host<'a, S: Sink> {
    battle: &'a mut Battle<S>,
    key: String,
}

#[cfg(all(test, feature = "repo-tests"))]
mod source_gap_tests {
    use super::*;
    fn battle() -> Battle<crate::event::NullSink> {
        let mut b = Battle::new(
            crate::c10e_tests::data().expect("actual Battle data"),
            &crate::c13_tests::basic(),
            crate::event::NullSink,
            false,
        )
        .unwrap();
        b.deploy_queue.clear();
        b
    }
    fn state() -> Act27State {
        let assets: Value =
            serde_json::from_str(crate::rule_data_str!("env_system_assets.json")).unwrap();
        Act27State::new(
            native::from_asset(&assets["entities"][native::KEY])
                .unwrap()
                .unwrap(),
            vec![("remaining_respawn_time".into(), 0.5, None)],
            Mode::Ordinary,
            vec![],
        )
        .unwrap()
    }
    #[test]
    fn character_missing_runtime_data_or_template_propagates_from_real_entity_host() {
        let mut b = battle();
        let uid = b.deploy_squad_unit(
            0,
            Cell { row: 0, col: 0 },
            crate::snapshot::Direction::Right,
            0,
        );
        let data = b.world.op[uid as usize].take().unwrap();
        let mut host = Host {
            battle: &mut b,
            key: native::KEY.into(),
        };
        let mut s = state();
        assert!(s
            .on_unit_born(&mut host, uid)
            .unwrap_err()
            .contains("runtime data absent"));
        assert!(!s.registry.entities.contains_key(&uid));
        host.battle.world.op[uid as usize] = Some(data);
        host.battle.world.op[uid as usize]
            .as_mut()
            .unwrap()
            .template = u16::MAX;
        assert!(s
            .on_unit_born(&mut host, uid)
            .unwrap_err()
            .contains("template"));
        assert!(!s.registry.entities.contains_key(&uid));
        host.battle.world.unit_meta[uid as usize].actual_character = false;
        host.battle.world.unit_meta[uid as usize].native_kind = "Unit";
        assert!(host.entity(uid).unwrap().is_some());
    }
    #[test]
    fn stmbot_rejects_missing_cooling_timer_but_skips_ready_and_using_cards() {
        let mut b = battle();
        let mut s = state();
        let mut host = Host {
            battle: &mut b,
            key: native::KEY.into(),
        };
        host.battle.cards[0].ready_frame = host.battle.frame + 2;
        host.battle.cards[0].native.as_mut().unwrap().state = 3;
        host.battle.cards[0].respawn_timer = None;
        let why = host.stmbot_card_buff(&mut s, 0).unwrap_err();
        assert!(why.contains("timer absent for cooling"));
        assert!(host.battle.reduce_card_respawn(0, Fp::ONE).is_err());
        assert!(host.battle.next_respawning_card().is_err());
        host.battle.cards[0].ready_frame = host.battle.frame;
        host.battle.cards[0].native.as_mut().unwrap().state = 1;
        assert!(host.stmbot_card_buff(&mut s, 0).is_ok());
        host.battle.cards[0].ready_frame = host.battle.frame + 2;
        host.battle.cards[0].on_field = Some(0);
        host.battle.cards[0].native.as_mut().unwrap().state = 2;
        assert!(host.stmbot_card_buff(&mut s, 0).is_ok());
    }
    #[test]
    fn stmbot_factory_publishes_all_shared_additional_build_inputs() {
        let mut b = battle();
        b.reset_card_respawn(0, Fp::from_int(5)).unwrap();
        let mut host = Host {
            battle: &mut b,
            key: native::KEY.into(),
        };
        let mut s = state();
        for key in [
            "buildable_type",
            "advanced_buildable_mask",
            "exclude_no_target_tile",
            "exclude_occupied_by_walk_enemy",
            "allow_walk_enemy_in_host_range",
            "check_manually_buildable_type",
            "manually_buildable_type",
            "dynamic_build_condition_mask",
            "ignore_buildable_type_tile_types",
        ] {
            s.board.push((key.into(), 1., None));
        }
        host.stmbot_card_buff(&mut s, 0).unwrap();
        let options = host.battle.native_card_misc(0).unwrap();
        assert_eq!(options.extra_build, crate::native_card_misc::ExtraBuildParameters {
            buildable_type: 1, advanced_mask: 1, exclude_no_target: true,
            exclude_walk_enemy: true, allow_walk_enemy_in_host_range: true,
            check_manually: true, manually_type: 1, dynamic_mask: 1,
            ignore_tile_types: 1,
        });
        assert_eq!(host.battle.native_card_misc_live_ids(0).unwrap().len(), 1);
    }
}
impl<'a, S: Sink> Host<'a, S> {
    /// Publish before the synchronous callback. A nested paint/finish gets
    /// exactly this manager's current state. Pull back all nested mutations;
    /// no aliasing pointer, deferred callback, or disconnected cached state.
    fn published<R>(
        &mut self,
        state: &mut Act27State,
        f: impl FnOnce(&mut Battle<S>) -> Result<R, String>,
    ) -> Result<R, String> {
        if self
            .battle
            .environments
            .act27
            .insert(self.key.clone(), state.clone())
            .is_some()
        {
            return Err("Act27 synchronous callback found duplicate manager state".into());
        }
        let result = f(self.battle);
        let updated = self
            .battle
            .environments
            .act27
            .remove(&self.key)
            .ok_or("Act27 manager removed inside synchronous callback")?;
        *state = updated;
        result
    }
}
impl<'a, S: Sink> Act27Host for Host<'a, S> {
    fn entity(&self, uid: Uid) -> Result<Option<PaintEntity>, String> {
        let u = uid as usize;
        if !self.battle.world.alive.get(u).copied().unwrap_or(false) {
            return Ok(None);
        }
        let meta = &self.battle.world.unit_meta[u];
        let class = if meta.actual_character {
            EntityClass::Character
        } else if meta.native_kind == "RallyPoint" {
            EntityClass::RallyPoint
        } else if self.battle.world.enemy[u].is_some() && !meta.is_trap() {
            EntityClass::Enemy
        } else {
            EntityClass::Other
        };
        let (profession, char_id) = if meta.actual_character {
            let op = self.battle.world.op[u]
                .as_ref()
                .ok_or_else(|| format!("Act27 Character {uid} runtime data absent"))?;
            let template =
                self.battle.ops.get(op.template as usize).ok_or_else(|| {
                    format!("Act27 Character {uid} template {} absent", op.template)
                })?;
            let profession =
                crate::nodes::source_profession_bit(&template.profession).ok_or_else(|| {
                    format!(
                        "Act27 Character {uid} unknown profession {}",
                        template.profession
                    )
                })?;
            if template.char_id.is_empty() {
                return Err(format!("Act27 Character {uid} charId absent"));
            }
            (profession, Some(template.char_id.clone()))
        } else {
            // Non-Character classes do not read CharacterData in the source.
            (0, None)
        };
        Ok(Some(PaintEntity {
            uid,
            root: self.battle.faction_root_tile_index(uid),
            side: self.battle.world.side[u],
            class,
            category: meta.category as i32,
            profession,
            char_id,
        }))
    }
    fn tile_enemies(&self, tile: usize) -> Vec<Uid> {
        self.battle
            .environments
            .entities
            .on_tile
            .get(&tile)
            .into_iter()
            .flatten()
            .copied()
            .filter(|&uid| {
                let u = uid as usize;
                self.battle.world.alive[u]
                    && !self.battle.world.unit_meta[u].actual_character
                    && self.battle.world.unit_meta[u].native_kind != "RallyPoint"
                    && self.battle.world.enemy[u].is_some()
                    && !self.battle.world.unit_meta[u].is_trap()
            })
            .collect()
    }
    fn tile_character(&self, tile: usize) -> Option<Uid> {
        self.battle
            .op_at_cell
            .get(tile)
            .copied()
            .flatten()
            .filter(|&uid| {
                self.battle
                    .world
                    .alive
                    .get(uid as usize)
                    .copied()
                    .unwrap_or(false)
                    && self.battle.world.unit_meta[uid as usize].actual_character
            })
    }
    fn refresh_buffs(
        &mut self,
        state: &mut Act27State,
        uid: Uid,
        tile: usize,
        mut side: TileSide,
        toggle: bool,
        affected: bool,
    ) -> Result<(), String> {
        if state.mode.is_draw()
            && self
                .entity(uid)?
                .is_some_and(|e| e.class == EntityClass::Character && e.side == Side::Ally)
            && !affected
        {
            side = TileSide::None;
        }
        let key = self.key.clone();
        self.published(state, |battle| {
            battle.faction_buffs_refresh(&key, uid, tile, side, toggle)
        })?;
        // Entity.Finish during the graph marks this ObjectPtr before the next
        // native _IsEntityValid. Battle.finish_unit has already removed Buffs.
        if !self
            .battle
            .world
            .alive
            .get(uid as usize)
            .copied()
            .unwrap_or(false)
        {
            state.on_unit_finish(self, uid)?;
        }
        Ok(())
    }
    fn leave_buffs(&mut self, state: &mut Act27State, uid: Uid) -> Result<(), String> {
        let key = self.key.clone();
        self.published(state, |battle| battle.faction_buffs_leave(&key, uid))
    }
    fn stmbot_card_buff(&mut self, state: &mut Act27State, card: usize) -> Result<(), String> {
        if !self.battle.card_respawning(card)?||self.battle.native_card_state(card)?!=3{return Ok(());}
        let board=state.board.iter().map(|(k,v,_)|(k.to_ascii_lowercase(),*v as f32)).collect();
        self.published(state,|battle|{
            battle.add_native_card_buff_from_board(card,&board,false,crate::native_card_misc::Life::Immediately,None,None,None)?;
            Ok(())
        })
    }
    fn city_event(&mut self, _: &mut Act27State, event: CityEvent) -> Result<(), String> {
        Err(format!(
            "Act27 GameCity {} -> {} GlobalEnvSystem.Trigger gameplay Host not restored",
            event.name,
            native::SCORE_ENV
        ))
    }
    fn city_tile_score(&mut self, _: &mut Act27State, _: i32) -> Result<(), String> {
        Err("Act27 GameCityGameMode.GetTileScoreAdd Host not restored".into())
    }
    fn act27_finish_game(&mut self, _: &mut Act27State) -> Result<(), String> {
        Err("Act27SideGameMode.FinishGame Host not restored".into())
    }
}

fn board_entries(value: &Value) -> Result<native::Blackboard, String> {
    value
        .as_array()
        .ok_or("Act27 blackboard array absent")?
        .iter()
        .map(|e| {
            Ok((
                e["key"]
                    .as_str()
                    .ok_or("Act27 blackboard key absent")?
                    .to_owned(),
                e["value"]
                    .as_f64()
                    .ok_or("Act27 blackboard number absent")?,
                e["valueStr"].as_str().map(str::to_owned),
            ))
        })
        .collect()
}
impl<S: Sink> Battle<S> {
    fn with_act27<R>(
        &mut self,
        key: &str,
        f: impl FnOnce(&mut Act27State, &mut Host<'_, S>) -> Result<R, String>,
    ) -> Result<R, String> {
        if let Some(reason) = self.environments.failures.get(key) {
            return Err(reason.clone());
        }
        let mut state = self
            .environments
            .act27
            .remove(key)
            .ok_or_else(|| format!("Act27 manager {key} absent"))?;
        let mut host = Host {
            battle: self,
            key: key.to_owned(),
        };
        let result = f(&mut state, &mut host);
        if host
            .battle
            .environments
            .act27
            .insert(key.to_owned(), state)
            .is_some()
        {
            return Err("Act27 callback retained duplicate state".into());
        }
        result
    }
    /// Called from the common GlobalEnvSystem rune construction, class based.
    pub(crate) fn init_act27_environment(
        &mut self,
        key: &str,
        rune: &Value,
    ) -> Result<bool, String> {
        static ASSETS: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
        let assets = ASSETS.get_or_init(|| {
            serde_json::from_str(crate::rule_data_str!("env_system_assets.json"))
                .expect("authored environment assets")
        });
        let resource = &assets["entities"][key.to_ascii_lowercase()];
        let Some(config) = native::from_asset(resource)? else {
            return Ok(false);
        };
        let global = resource["components"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["class"] == "GlobalEnvSystem")
            .unwrap();
        let mut board = board_entries(&global["fields"]["_blackboard"])?;
        for entry in board_entries(&rune["blackboard"])? {
            if let Some(old) = board
                .iter_mut()
                .find(|(k, _, _)| k.eq_ignore_ascii_case(&entry.0))
            {
                *old = entry;
            } else {
                board.push(entry);
            }
        }
        let tiles = self
            .level
            .tiles
            .iter()
            .enumerate()
            .map(|(index, t)| {
                Ok(PaintTile {
                    index,
                    cell: Cell {
                        row: index as i32 / self.level.width,
                        col: index as i32 % self.level.width,
                    },
                    key: t.key.clone(),
                    height_type: i32::try_from(t.height_type)
                        .map_err(|_| "Act27 heightType outside i32")?,
                    buildable_type: i32::try_from(t.buildable)
                        .map_err(|_| "Act27 buildableType outside i32")?,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let buff_host = self.compile_faction_buff_host(&config.buffs, &board, false)?;
        let state = Act27State::new(config, board, Mode::Ordinary, tiles)?;
        if self.environments.act27.contains_key(key) {
            return Err("Act27 duplicate environment creation".into());
        }
        self.environments
            .faction_buffs
            .insert(key.to_owned(), buff_host);
        self.environments.act27.insert(key.to_owned(), state);
        Ok(true)
    }
    /// Native OnGameStart after manager construction and actual deck creation.
    pub(crate) fn act27_game_start(&mut self) -> Result<(), String> {
        let keys = self
            .ops
            .iter()
            .take(self.cards.len())
            .map(|t| t.char_id.clone())
            .collect::<Vec<_>>();
        for key in self.environments.act27.keys().cloned().collect::<Vec<_>>() {
            self.with_act27(&key, |s, h| s.on_game_start(h, &keys))?;
            for uid in self
                .environments
                .entities
                .entities
                .keys()
                .copied()
                .collect::<Vec<_>>()
            {
                self.with_act27(&key, |s, h| s.on_unit_born(h, uid))?;
            }
        }
        Ok(())
    }
    pub(crate) fn act27_unit_born(&mut self, uid: Uid) -> Result<(), String> {
        for key in self.environments.act27.keys().cloned().collect::<Vec<_>>() {
            self.with_act27(&key, |s, h| s.on_unit_born(h, uid))?;
        }
        Ok(())
    }
    pub(crate) fn act27_unit_finished(&mut self, uid: Uid) -> Result<(), String> {
        for key in self.environments.act27.keys().cloned().collect::<Vec<_>>() {
            self.with_act27(&key, |s, h| s.on_unit_finish(h, uid))?;
        }
        Ok(())
    }
    pub(crate) fn act27_unit_side_changed(&mut self, uid: Uid) -> Result<(), String> {
        for key in self.environments.act27.keys().cloned().collect::<Vec<_>>() {
            self.with_act27(&key, |s, h| s.on_unit_switch_side(h, uid))?;
        }
        Ok(())
    }
    pub(crate) fn act27_trigger_entity(&mut self, key: &str, uid: Uid) -> Result<bool, String> {
        if !self.environments.act27.contains_key(key) {
            return Ok(false);
        }
        self.with_act27(key, |s, h| s.on_trigger_entity(h, uid))?;
        Ok(true)
    }
    pub(crate) fn act27_tick(&mut self) -> Result<(), String> {
        for key in self.environments.act27.keys().cloned().collect::<Vec<_>>() {
            self.with_act27(&key, |s, h| s.on_tick(h))?;
        }
        Ok(())
    }
    pub(crate) fn act27_paint(&mut self, cell: Cell, side: TileSide) -> Result<bool, String> {
        if self.level.tile(cell).is_none() {
            return Ok(false);
        }
        let tile = (cell.row * self.level.width + cell.col) as usize;
        if let Some(reason) = self.environments.failures.get(native::KEY) {
            return Err(reason.clone());
        }
        if !self.environments.act27.contains_key(native::KEY) {
            return Ok(false);
        }
        self.with_act27(native::KEY, |s, h| s.toggle(h, tile, side))?;
        Ok(true)
    }
    pub(crate) fn act27_tile_side(&self, cell: Cell) -> Result<Option<TileSide>, String> {
        if self.level.tile(cell).is_none() {
            return Ok(None);
        }
        if let Some(reason) = self.environments.failures.get(native::KEY) {
            return Err(reason.clone());
        }
        let tile = (cell.row * self.level.width + cell.col) as usize;
        Ok(self
            .environments
            .act27
            .get(native::KEY)
            .and_then(|s| s.try_get_tile_side(tile)))
    }
    pub(crate) fn act27_entity_side_check(&self, uid: Uid, side: TileSide) -> Result<bool, String> {
        if let Some(reason) = self.environments.failures.get(native::KEY) {
            return Err(reason.clone());
        }
        let Some(state) = self.environments.act27.get(native::KEY) else {
            return Ok(false);
        };
        let Some(tile) = self.faction_root_tile_index(uid) else {
            return Ok(false);
        };
        Ok(state
            .registry
            .entities
            .get(&uid)
            .is_some_and(|e| !e.finished)
            && !state.blacklisted(tile)
            && state.try_get_tile_side(tile) == Some(side))
    }
    #[cfg(all(test, feature = "repo-tests"))]
    pub(crate) fn act27_test_init(&mut self) {
        if !self.environments.act27.contains_key(native::KEY) {
            let rune = serde_json::json!({"blackboard":[
                {"key":"remaining_respawn_time","value":1.0},
                {"key":"damage_scale","value":1.5},
                {"key":"damage_resistance","value":0.75},
                {"key":"ep_damage","value":350.0},
                {"key":"enemy_damage","value":0.0},
                {"key":"ally_damage","value":250.0},
                {"key":"duration","value":999.0}
            ]});
            self.init_act27_environment(native::KEY, &rune).unwrap();
        }
        for uid in 0..self.world.len() as Uid {
            if !self.world.alive[uid as usize] {
                continue;
            }
            let tile = self.faction_root_tile_index(uid);
            self.environments
                .entities
                .born(uid, tile, self.world.side[uid as usize]);
            self.act27_unit_born(uid).unwrap();
        }
    }
    #[cfg(all(test, feature = "repo-tests"))]
    pub(crate) fn act27_test_cells(&self) -> std::collections::BTreeMap<(i32, i32), i64> {
        self.environments
            .act27
            .get(native::KEY)
            .into_iter()
            .flat_map(|s| {
                s.tiles.iter().filter_map(|(&tile, state)| {
                    let side = match state.side {
                        TileSide::None => return None,
                        TileSide::Ally => 1,
                        TileSide::Enemy => 2,
                    };
                    let cell = s.tile_data[&tile].cell;
                    Some(((cell.row, cell.col), side))
                })
            })
            .collect()
    }
    #[cfg(all(test, feature = "repo-tests"))]
    pub(crate) fn act27_test_force_side(&mut self, cell: Cell, side: i64) {
        self.act27_test_init();
        let side = match side {
            0 => TileSide::None,
            1 => TileSide::Ally,
            2 => TileSide::Enemy,
            _ => panic!("test native side"),
        };
        let tile = (cell.row * self.level.width + cell.col) as usize;
        self.with_act27(native::KEY, |s, h| s.do_toggle(h, tile, side, false))
            .unwrap();
    }
    #[cfg(all(test, feature = "repo-tests"))]
    pub(crate) fn act27_test_clear(&mut self) {
        let cells = self.act27_test_cells().keys().copied().collect::<Vec<_>>();
        for (row, col) in cells {
            self.act27_test_force_side(Cell { row, col }, 0);
        }
    }
    #[cfg(all(test, feature = "repo-tests"))]
    pub(crate) fn act27_test_refresh(&mut self) {
        for _ in 0..6 {
            self.act27_tick().unwrap();
        }
    }
}
