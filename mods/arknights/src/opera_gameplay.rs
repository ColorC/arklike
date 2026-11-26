//! Gameplay projection of authored Opera commands. Presentation is omitted.
//! PlayOpera b36430 selects the first key, runs each node and locks for duration.
//! OperaNode.Execute b6bd60 -> InvokeFixedDelayGlobal6767e0 -> d__18 5044e70
//! uses the native float fixed wait; even zero delay yields once.
//! MoveCamera.DoExecute b6bac0 only calls CameraController.MoveCameraDirectly
//! (no gameplay consumer). CreateBuffInArea (A6 g9e) is gameplay: see
//! `bind_area_buff` / `opera_buff_area`.
use serde_json::Value;
use std::{collections::BTreeMap, sync::OnceLock};

fn configs() -> &'static Value {
    static INPUT: OnceLock<Value> = OnceLock::new();
    INPUT.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("opera_commands.json"))
            .expect("authored Opera inputs")
    })
}
/// Authored buff_template_data bodies named by a CreateBuffInArea
/// `_buff.templateKey` (`data/opera_buff_templates.json`).
fn buff_templates() -> &'static BTreeMap<String, crate::prefab::TemplateInfo> {
    static TEMPLATES: OnceLock<BTreeMap<String, crate::prefab::TemplateInfo>> = OnceLock::new();
    TEMPLATES.get_or_init(|| {
        let doc: Value = serde_json::from_str(crate::rule_data_str!("opera_buff_templates.json"))
            .expect("Opera buff template inputs");
        assert_eq!(doc["schema"], "ak_game.opera-buff-templates.v1");
        doc["templates"]
            .as_object()
            .expect("Opera buff template map")
            .iter()
            .map(|(key, body)| {
                let mut kinds = Vec::new();
                crate::prefab::node_kinds(&body["eventToActions"], &mut kinds);
                let info = crate::prefab::TemplateInfo {
                    on_event_priority: body.get("onEventPriority").cloned(),
                    kinds,
                    body: Some(serde_json::json!({ "eventToActions": body["eventToActions"] })),
                };
                (key.clone(), info)
            })
            .collect()
    })
}
/// `prefab::template_info` fallback host for the Opera-authored templates.
pub(crate) fn template_info(key: &str) -> Option<&'static crate::prefab::TemplateInfo> {
    buff_templates().get(key)
}
fn commands(config: Option<&str>) -> Result<&'static Vec<Value>, String> {
    let config = config.ok_or("Opera configuration source missing")?;
    configs()["configs"][config]
        .as_array()
        .ok_or_else(|| format!("Opera configuration {config:?} source missing"))
}
fn presentation(node: &Value) -> bool {
    matches!(
        node["$type"].as_str(),
        Some("Torappu.Battle.Opera.PlayEffect" | "Torappu.Battle.Opera.MoveCamera")
    )
}
/// A complete presentation-only config has no gameplay consumer of its lock.
pub(crate) fn omit_presentation(config: Option<&str>, _key: &str) -> Result<(), String> {
    for command in commands(config)? {
        for node in command["nodes"]
            .as_array()
            .ok_or("Opera command nodes source missing")?
        {
            if !presentation(node) {
                return Err(format!(
                    "Opera gameplay projection required for {}",
                    node["$type"]
                ));
            }
        }
    }
    Ok(())
}
#[derive(Default)]
pub(crate) struct State {
    pub locked: bool,
    pub pending: BTreeMap<u64, Pending>,
    /// CreateBuffInArea ctor b63d30 L40-44 allocates one `_buff` BuffData
    /// per serialized node; a replayed key reuses that node's bound specs.
    area_buffs: BTreeMap<(String, String, usize), AreaBuff>,
}
pub(crate) struct Pending {
    frames: i32,
    action: Action,
}
enum Action {
    Rewrite(Value),
    BuffInArea(AreaBuff),
    Unlock,
}
/// CreateBuffInArea serialized fields `_min` / `_max` (GridPosition) and
/// `_buff` (BuffData), bound before PlayOpera queues anything.
#[derive(Clone)]
struct AreaBuff {
    min: (i32, i32),
    max: (i32, i32),
    key: String,
    /// The one native BuffData compiled for a non-Enemy (0) and a CLR
    /// Enemy (1) owner: the interpreter binds a graph per owner side.
    specs: [crate::buff::SpecId; 2],
}

fn coordinate(node: &Value, bound: &str, key: &str) -> Result<i32, String> {
    node[bound][key]
        .as_i64()
        .and_then(|v| i32::try_from(v).ok())
        .ok_or_else(|| format!("Opera {bound}.{key} missing"))
}
fn buildable(node: &Value) -> Result<i32, String> {
    match node["_buildableType"].as_str() {
        Some("NONE") => Ok(0),
        Some("MELEE") => Ok(1),
        Some("RANGED") => Ok(2),
        Some("ALL") => Ok(3),
        _ => Err("Opera buildableType source invalid".into()),
    }
}
fn validate_rewrite(node: &Value) -> Result<(), String> {
    for bound in ["_min", "_max"] {
        for key in ["row", "col"] {
            coordinate(node, bound, key)?;
        }
    }
    if !node["_restoreOptions"]
        .as_bool()
        .ok_or("Opera restoreOptions source missing")?
    {
        buildable(node)?;
    }
    Ok(())
}

impl<S: crate::event::Sink> crate::battle::Battle<S> {
    fn queue_opera(&mut self, delay: f32, action: Action) -> Result<(), String> {
        let frames = crate::bobject_lifecycle::wait_frames(delay, self.dt.as_f32())?;
        self.native_next_coroutine = self.native_next_coroutine.wrapping_add(1);
        let id = self.native_next_coroutine;
        self.opera.pending.insert(id, Pending { frames, action });
        self.native_coroutines
            .push((id, crate::common_ability::NativeCoroutineTarget::Opera));
        Ok(())
    }
    fn play_opera_projection(&mut self, key: &str) -> Result<(), String> {
        let commands = commands(self.level.opera_config.as_deref())?;
        if self.opera.locked {
            return Ok(());
        }
        let Some(command) = commands.iter().find(|v| v["key"] == key) else {
            return Ok(());
        };
        // Pure visual configs need no assets, RNG, timers or lock representation.
        if omit_presentation(self.level.opera_config.as_deref(), key).is_ok() {
            return Ok(());
        }
        let duration = command["duration"]
            .as_f64()
            .filter(|v| v.is_finite())
            .ok_or("Opera command duration missing")? as f32;
        let config = self.level.opera_config.clone().unwrap_or_default();
        let mut pending = vec![];
        for (index, node) in command["nodes"]
            .as_array()
            .ok_or("Opera command nodes source missing")?
            .iter()
            .enumerate()
        {
            if presentation(node) {
                continue;
            }
            let action = match node["$type"].as_str() {
                Some("Torappu.Battle.Opera.RewriteTileOptionsInArea") => {
                    validate_rewrite(node)?;
                    Action::Rewrite(node.clone())
                }
                // Every node is checked before anything is queued: a BuffData
                // the interpreter cannot bind refuses the whole PlayOpera and
                // leaves neither a lock nor a partial node queue.
                Some("Torappu.Battle.Opera.CreateBuffInArea") => {
                    let slot = (config.clone(), key.to_string(), index);
                    let area = match self.opera.area_buffs.get(&slot) {
                        Some(area) => area.clone(),
                        None => {
                            let area = self.bind_area_buff(node).map_err(|why| {
                                format!(
                                    "Opera key {key:?}: CreateBuffInArea {}: {why}",
                                    node["_buff"]["buffKey"].as_str().unwrap_or("")
                                )
                            })?;
                            self.opera.area_buffs.insert(slot, area.clone());
                            area
                        }
                    };
                    Action::BuffInArea(area)
                }
                _ => {
                    return Err(format!(
                        "Opera key {key:?}: gameplay projection not implemented for {}",
                        node["$type"]
                    ))
                }
            };
            let delay = node["_preDelay"]
                .as_f64()
                .filter(|v| v.is_finite())
                .ok_or("Opera node preDelay missing")? as f32;
            pending.push((delay, action));
        }
        // PlayOpera queues node callbacks before its own duration callback.
        for (delay, action) in pending {
            self.queue_opera(delay, action)?;
        }
        self.opera.locked = true;
        self.queue_opera(duration, Action::Unlock)
    }
    pub(crate) fn execute_opera_gameplay(&mut self, key: &str) {
        if let Err(why) = self.play_opera_projection(key) {
            self.refuse(
                crate::backend::Mech::ActionOther,
                format!("PLAY_OPERA {key:?}: {why}"),
            );
        }
    }
    pub(crate) fn opera_coroutine_tick(&mut self, id: u64) -> Result<(), String> {
        let Some(pending) = self.opera.pending.get_mut(&id) else {
            return Ok(());
        };
        pending.frames = pending.frames.wrapping_sub(1);
        if pending.frames > 0 {
            return Ok(());
        }
        let pending = self.opera.pending.remove(&id).unwrap();
        match pending.action {
            Action::Unlock => {
                self.opera.locked = false;
                Ok(())
            }
            Action::Rewrite(node) => self.opera_rewrite_area(&node),
            Action::BuffInArea(area) => self.opera_buff_area(&area),
        }
    }
    /// The serialized `_buff` (CreateBuffInArea ctor b63d30 L40-44 allocates
    /// one BuffData; DoExecute b63820 L122-126 passes that same object to
    /// every Entity.AddBuff(buff, source=null, ability=null, blackboard=null,
    /// ...)): only the BuffData's own blackboard is bound.
    fn bind_area_buff(&mut self, node: &Value) -> Result<AreaBuff, String> {
        let coord = |bound: &str, key: &str| {
            node[bound][key]
                .as_i64()
                .and_then(|v| i32::try_from(v).ok())
                .ok_or_else(|| format!("CreateBuffInArea {bound}.{key} missing"))
        };
        let min = (coord("_min", "row")?, coord("_min", "col")?);
        let max = (coord("_max", "row")?, coord("_max", "col")?);
        let raw = &node["_buff"];
        if !raw.is_object() {
            return Err("CreateBuffInArea _buff BuffData missing".into());
        }
        let data = crate::nodes::prefab_buff_of_template_json(raw)?;
        if !data.load_from_db {
            // The template body must be the original one and every node in
            // it an interpreter kind; a partial graph would silently drop
            // the uncovered actions (e.g. IsRallyPoint / Withdraw).
            let template = crate::prefab::template_info(&data.template)
                .ok_or_else(|| format!("template {}: source missing", data.template))?;
            if template.body.is_none() && crate::prefab::fallback_body(&data.template).is_none() {
                return Err(format!("template {}: body not embedded", data.template));
            }
            if !crate::nodes::covers(&template.kinds) {
                let missing = template
                    .kinds
                    .iter()
                    .filter(|k| {
                        !crate::component::is_inert_node(k.as_str())
                            && !crate::nodes::covers(std::slice::from_ref(*k))
                    })
                    .map(String::as_str)
                    .collect::<Vec<_>>();
                return Err(format!(
                    "template {}: nodes {}",
                    data.template,
                    missing.join(",")
                ));
            }
        }
        let mut specs = [0; 2];
        // The native BuffData is one object; the interpreter compiles its
        // graph per owner CLR side (Enemy vs. everything else), so both
        // bindings must succeed before the node is admitted.
        for (slot, enemy) in [(0, false), (1, true)] {
            let bound = crate::nodes::with_bound_owner_side(enemy, || {
                crate::component::bind_buff(&data, &|_| None, enemy, true)
            })?;
            // Ok(None) = an IMMEDIATELY BuffData without template actions.
            // Its override/stack side effects on an existing same-key buff
            // were not read for this path: refuse instead of dropping it.
            let bound = bound.ok_or_else(|| {
                format!("{}: IMMEDIATELY BuffData without actions not represented", data.key)
            })?;
            // 猜想: SourceKind is a label only; an Opera node is LevelData
            // script like a rune (no Character/Enemy creator).
            let spec = crate::systems::components::spec_of(
                &bound,
                crate::buff::SourceKind::Rune,
                &mut self.programs,
            );
            let id = self.buffs.register(spec);
            self.has_programs = !self.programs.is_empty();
            if !bound.peek.is_empty() {
                self.spec_peek.insert(id, bound.peek.clone());
            }
            specs[slot] = id;
        }
        Ok(AreaBuff {
            min,
            max,
            key: data.key,
            specs,
        })
    }
    /// CreateBuffInArea.DoExecute b63820 (rule-spec, token ).
    /// One pass at the node's fixed delay: units entering the area later are
    /// not touched (no area state survives the call).
    fn opera_buff_area(&mut self, area: &AreaBuff) -> Result<(), String> {
        // L73-74: UnitManager.allUnits.GetEnumerator; UnorderedArray
        // GetEnumerator 56b6620 builds Enumerator(items=[+0x10], count=[+0x20])
        // over the live array with the count at creation. Unregistration
        // happens at Unit.OnRecycle (bobject_lifecycle native_bobject_recycle),
        // so an index past a swap_remove reads as Unity-null and is skipped
        // (L110-111 op_Equality 6dcf290).
        let count = self.world.registered_units.len();
        for index in 0..count {
            let Some(&uid) = self.world.registered_units.get(index) else {
                continue;
            };
            let u = uid as usize;
            // L116-117 il2cpp_virtual_invoke0: asm b63a2b `mov ecx,0x29` ->
            // virtual hook Entity.get_aliveOrDying 732fb0 (-> slot 40
            // get_alive). 猜想: the Character override aae8d0
            // (!isDummy && (DYING 0xb || alive)) adds nothing here: M1 has
            // no isDummy unit and no Character DYING state.
            if !self.world.alive.get(u).copied().unwrap_or(false) {
                continue;
            }
            // L118-120 VisualObject.get_gridPosition b22ec0:
            // GridPosition.FromVectorPosition(localPosition), halves to even.
            let pos = *self
                .world
                .pos
                .get(u)
                .ok_or("CreateBuffInArea Unit position missing")?;
            let grid = crate::act41_environment::grid_of(pos)?;
            // _CheckInArea b63bc0 L49-77: MathUtil.GE/LE on row and col,
            // both bounds inclusive.
            if grid.row < area.min.0
                || grid.col < area.min.1
                || grid.row > area.max.0
                || grid.col > area.max.1
            {
                continue;
            }
            // No side/category filter in DoExecute: every live unit in the
            // area receives the buff; the template's own nodes branch.
            let enemy = self.world.enemy.get(u).is_some_and(Option::is_some);
            let spec = area.specs[usize::from(enemy)];
            self.buffs.ensure_owner(uid);
            let epoch = self.node_refusal_epoch;
            self.add_buff(spec, uid, None);
            if self.node_refusal_epoch != epoch {
                return Err(format!(
                    "Opera CreateBuffInArea {}: original buff action refused",
                    area.key
                ));
            }
        }
        Ok(())
    }
    fn opera_rewrite_area(&mut self, node: &Value) -> Result<(), String> {
        let min = (
            coordinate(node, "_min", "row")?,
            coordinate(node, "_min", "col")?,
        );
        let max = (
            coordinate(node, "_max", "row")?,
            coordinate(node, "_max", "col")?,
        );
        let restore = node["_restoreOptions"]
            .as_bool()
            .ok_or("Opera restoreOptions source missing")?;
        for row in 0..self.level.height {
            for col in 0..self.level.width {
                if row < min.0 || row > max.0 || col < min.1 || col > max.1 {
                    continue;
                }
                let cell = crate::data::Cell { row, col };
                if restore {
                    // b6d660 L77: Tile.RestoreOptions 8f82b0.
                    self.tile_restore_options(cell)?;
                    continue;
                }
                let tile = &mut self.level.tiles[(row * self.level.width + col) as usize];
                let mut options = crate::tile_options::current(tile)?;
                options.buildable = buildable(node)?;
                let maps = self
                    .native_passability
                    .as_mut()
                    .ok_or("Opera Map passability Host missing")?;
                // b6d660: copy all current fields, then TryUpdateOptions(true,true,false).
                crate::tile_options::try_update_zero_dirty_with_map(
                    tile, options, true, true, false, maps, cell,
                )?;
            }
        }
        Ok(())
    }
    /// Tile.RestoreOptions 8f82b0 (rule-spec, token ):
    /// * L46-58: all six m_cachedOptions fields equal m_originOptions -> return.
    /// * L59-67: RewriteOptions(origin) 8f8460 (tile_transaction::rewrite).
    /// * L68-87: token = GetTopToken 8f3b00 (first Token-class Unit in
    ///   m_buildSlots, else null); token != null && token.get_alive (asm
    ///   8f841d: vtable +0x3c0 = slot 40) -> RefreshTileOptionsViaToken 8f7260.
    /// Characters (operators) in the slots are not Tokens and stay untouched;
    /// routes change only through the dirty mask, refused above dirty0.
    /// Every refusal happens before any Tile/Map write.
    pub(crate) fn tile_restore_options(&mut self, cell: crate::data::Cell) -> Result<(), String> {
        let index = (cell.row * self.level.width + cell.col) as usize;
        let tile = self
            .level
            .tiles
            .get(index)
            .ok_or("Tile.RestoreOptions actual Tile missing")?;
        let now = crate::tile_options::current(tile)?;
        if now == tile.native_options.as_ref().unwrap().origin {
            return Ok(());
        }
        // GetTopToken preflight. M1 records each built Unit's root tile as
        // OperatorComp.tile (deploy / predefined / summon hosts). 猜想: every
        // non-"Character" built unit may be a Token subclass (Token, Trap,
        // RallyPoint,...). The native m_buildSlots order among several is
        // not represented, so the refresh must be order-independent:
        // RefreshTileOptionsViaToken 8f7260 returns true with no write
        // when Token.get_rewriteTileOptions b05ab0 (a plain read of the
        // serialized `_rewriteTileOptions`; no writer exists in rule-spec,
        // only readers 8f7260/8f8140/8f5180/8f6210/b04100/af*) is false.
        // Any live candidate whose root rewrites tile options needs the
        // Token.tileOptions / keep* / TryUpdateOptions / event 0x17 Host.
        for u in self.world.registered_units.iter().copied() {
            let u = u as usize;
            if !self.world.alive.get(u).copied().unwrap_or(false)
                || !self.world.op[u].as_ref().is_some_and(|o| o.tile == cell)
                || self.world.unit_meta[u].native_kind == "Character"
            {
                continue;
            }
            let id = &self.world.unit_meta[u].id;
            let rewrites = crate::predefined_assets::entity(id)
                .and_then(|e| e["components"].as_array())
                .and_then(|c| c.iter().find(|c| c["kind"] == "unit"))
                .and_then(|root| match &root["fields"]["_rewriteTileOptions"] {
                    Value::Bool(b) => Some(*b),
                    v => v.as_i64().map(|n| n != 0),
                });
            if rewrites != Some(false) {
                return Err(format!(
                    "Tile.RestoreOptions ({},{}): live Token {id} RefreshTileOptionsViaToken rewriteTileOptions Host unresolved",
                    cell.row, cell.col
                ));
            }
        }
        let maps = self
            .native_passability
            .as_mut()
            .ok_or("Opera Map passability Host missing")?;
        crate::tile_options::restore_origin_zero_dirty_with_map(
            &mut self.level.tiles[index],
            maps,
            cell,
        )?;
        // A dead top Token fails get_alive: no refresh (8f842d). No Token:
        // GetTopToken returns null (8f3b00 loop exhausted). A live one with
        // `_rewriteTileOptions` false refreshes nothing (8f7260 skips its whole body).
        Ok(())
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        battle::{Battle, BattleOpts},
        event::NullSink,
        fp::Fp,
        rng::LegacyRandom,
        systems::scheduler::Scheduler,
    };

    #[test]
    fn r1_opera_restore_uses_native_equal_origin_short_circuit_and_restores_changed_origin() {
        let snapshot=crate::c13_tests::level_snap("Obt/Roguelike/RO4/level_rogue4_b-7","rogue_4");
        let mut b=Battle::new_with(crate::c10e_tests::data().unwrap(),&snapshot,NullSink,false,BattleOpts::default()).unwrap();
        let mut node=commands(b.level.opera_config.as_deref()).unwrap().iter()
            .find(|v|v["key"]=="init").unwrap()["nodes"][0].clone();
        node["_restoreOptions"]=serde_json::json!(true);node["_max"]=node["_min"].clone();
        b.opera_rewrite_area(&node).unwrap();
        let index=15;
        let original=b.level.tiles[index].buildable;
        b.level.tiles[index].buildable=(original+1)%4;
        // A6 g9e: the changed branch (RewriteOptions(origin), no Token on
        // the empty tile) now restores instead of refusing.
        b.opera_rewrite_area(&node).unwrap();
        assert_eq!(b.level.tiles[index].buildable,original,"RestoreOptions copies m_originOptions");
    }

    #[test]
    fn r1_opera_init_selects_exact_command_and_runs_native_deferred_tile_transaction() {
        let snapshot =
            crate::c13_tests::level_snap("Obt/Roguelike/RO4/level_rogue4_b-7", "rogue_4");
        let mut b = Battle::new_with(
            crate::c10e_tests::data().unwrap(),
            &snapshot,
            NullSink,
            false,
            BattleOpts::default(),
        )
        .unwrap();
        assert_eq!(
            b.level.opera_config.as_deref(),
            Some("rogue_4_boss4_formal")
        );
        let inside = (15_i32, 0_i32);
        let outside = (14_i32, 0_i32);
        let index = |col, row| (row * b.level.width + col) as usize;
        let (i, o) = (index(inside.0, inside.1), index(outside.0, outside.1));
        b.level.tiles[i].buildable = 3;
        b.level.tiles[o].buildable = 3;
        b.execute_opera_gameplay("init");
        assert_eq!(
            b.level.tiles[i].buildable, 3,
            "zero preDelay still yields native fixed wait"
        );
        assert!(b.opera.locked);
        assert_eq!(
            b.opera.pending.len(),
            2,
            "one exact node and duration callback; other key is not scanned"
        );
        let ids = b
            .native_coroutines
            .iter()
            .filter_map(|(id, target)| {
                matches!(target, crate::common_ability::NativeCoroutineTarget::Opera).then_some(*id)
            })
            .collect::<Vec<_>>();
        for id in ids {
            b.opera_coroutine_tick(id).unwrap();
        }
        assert_eq!(b.level.tiles[i].buildable, 0);
        assert_eq!(
            b.level.tiles[o].buildable, 3,
            "inclusive source bounds exclude col14"
        );
        assert!(!b.opera.locked);
        assert!(
            !b.refused
                .iter()
                .any(|(m, _)| *m == crate::backend::Mech::ActionOther),
            "{:?}",
            b.refused
        );
    }

    #[test]
    fn r1_opera_visual_camera_and_known_absent_key_need_no_gameplay_host() {
        let n = serde_json::json!({"$type":"Torappu.Battle.Opera.MoveCamera"});
        assert!(presentation(&n));
        let snapshot =
            crate::c13_tests::level_snap("Obt/Roguelike/RO4/level_rogue4_b-7", "rogue_4");
        let mut b = Battle::new_with(
            crate::c10e_tests::data().unwrap(),
            &snapshot,
            NullSink,
            false,
            BattleOpts::default(),
        )
        .unwrap();
        b.execute_opera_gameplay("absent");
        assert!(b.opera.pending.is_empty());
        assert!(!b.opera.locked);
        assert!(!b
            .refused
            .iter()
            .any(|(m, _)| *m == crate::backend::Mech::ActionOther));
        b.execute_opera_gameplay("move_camera");
        // A6 g9e: every b-7 CreateBuffInArea template (clean_area with
        // IsRallyPoint, start_card with FinishCardBuffsByKey Deck(0) and
        // CreateCardBuffMarkInAbilityBlackboard, clean_enemy with
        // CheckEnemyLevelType) now binds, so PlayOpera queues and locks.
        assert!(
            !b.refused.iter().any(|(m, _)| *m == crate::backend::Mech::ActionOther),
            "{:?}",
            b.refused
        );
        // MoveCamera omitted: restore, clean_area, start_card, rewrite,
        // 8 clean_enemy, then the duration callback.
        assert_eq!(b.opera.pending.len(), 13);
        assert!(b.opera.locked);
    }

    // ---- A6 g9e: Battle.Opera.CreateBuffInArea (ro4_b_8 move_camera_1)

    const KILL_ALL: &str = "rogue4_boss5_killAll";
    fn g9e_attrs() -> crate::attributes::AttrSet {
        let mut raw = [Fp::ZERO; crate::attributes::N_ATTR];
        raw[crate::attributes::Attr::MaxHp.idx()] = Fp::from_int(1000);
        crate::attributes::AttrSet::new(raw)
    }
    /// Same raw fixture as the seal kill-template tests
    /// (systems/enemy_casting_seal.rs): an ordinary Enemy with its own id,
    /// registered in UnitManager.allUnits by World::spawn.
    fn g9e_enemy(b: &mut Battle<NullSink>, key: &str, pos: (Fp, Fp)) -> crate::world::Uid {
        let mut t = b.level.enemies[0].clone();
        t.key = key.into();
        t.prefab = key.into();
        t.comp = Default::default();
        t.talents.clear();
        t.skills.clear();
        let template = b.level.enemies.len();
        b.level.enemies.push(t);
        let uid = b
            .world
            .spawn(crate::event::Side::Enemy, 1, pos, g9e_attrs());
        b.world.enemy[uid as usize] = Some(crate::world::EnemyComp {
            template: template as u16,
            block_cost: 1,
            apply_way: 1,
            range_radius: Fp::ONE,
            life_point_reduce: 1,
            flying: false,
            unblockable: false,
            unharmful: false,
            always_count_as_killed: false,
        });
        b.world.unit_meta[uid as usize].native_kind = "Enemy";
        b.world.unit_meta[uid as usize].id = key.into();
        b.buffs.ensure_owner(uid);
        b.sched.wave_live += 1;
        uid
    }
    fn g9e_mark(b: &mut Battle<NullSink>, uid: crate::world::Uid, key: &str) {
        let id = b.buffs.register(crate::buff::BuffSpec::simple(
            key,
            crate::buff::SourceKind::EnemyTalent,
            None,
            vec![],
        ));
        b.add_buff(id, uid, Some(uid));
    }
    fn g9e_cell(row: i32, col: i32) -> (Fp, Fp) {
        crate::route::centre(crate::data::Cell { row, col })
    }
    /// The first CreateBuffInArea of a rogue_4_boss5_formal command.
    fn g9e_area_node(key: &str) -> Value {
        commands(Some("rogue_4_boss5_formal"))
            .unwrap()
            .iter()
            .find(|c| c["key"] == key)
            .unwrap()["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["$type"] == "Torappu.Battle.Opera.CreateBuffInArea")
            .unwrap()
            .clone()
    }
    /// The killAll Buff reached UID `uid` (instances are never reused).
    fn g9e_received(b: &Battle<NullSink>, uid: crate::world::Uid) -> bool {
        b.buffs.insts.iter().any(|i| {
            i.owner == uid && i.source.is_none() && b.buffs.specs[i.spec as usize].key == KILL_ALL
        })
    }
    /// Plain fixture level (no predefined units) for the kill template.
    fn g9e_field() -> Option<Battle<NullSink>> {
        let mut b = Battle::new(
            crate::c10e_tests::data()?,
            &crate::c13_tests::basic(),
            NullSink,
            false,
        )
        .unwrap();
        b.life = 20;
        b.relic_buff_event_runtime.shield = 0;
        Some(b)
    }
    fn g9e_b8() -> Option<Battle<NullSink>> {
        let snapshot =
            crate::c13_tests::level_snap("Obt/Roguelike/RO4/level_rogue4_b-8", "rogue_4");
        let mut b = Battle::new_with(
            crate::c10e_tests::data()?,
            &snapshot,
            NullSink,
            false,
            BattleOpts::default(),
        )
        .unwrap();
        assert_eq!(b.level.opera_config.as_deref(), Some("rogue_4_boss5_formal"));
        b.life = 20;
        b.relic_buff_event_runtime.shield = 0;
        Some(b)
    }

    #[test]
    fn g9e_create_buff_in_area_binds_the_original_kill_template_for_both_owner_sides() {
        // move_camera_1 `_buff`: template rogue4_boss5_killAll, IMMEDIATELY,
        // blackboard lifepoint=-1 / lifepoint_boss=-5; area rows 0..8 cols 0..12.
        let node = g9e_area_node("move_camera_1");
        assert_eq!(node["_buff"]["templateKey"], KILL_ALL);
        assert_eq!(node["_buff"]["lifeTimeType"], "IMMEDIATELY");
        let info = template_info(KILL_ALL).expect("embedded original template");
        assert!(info.body.as_ref().unwrap()["eventToActions"]["ON_BUFF_START"].is_array());
        for kind in [
            "IfElse",
            "CheckContainsBuff",
            "AssignBuffBlackboard",
            "ModifyLifePoint",
            "InstantKill",
            "CheckEnemyId",
            "IsCharacterOrTokenOrTrap",
            "AlwaysNext",
        ] {
            assert!(info.kinds.iter().any(|k| k == kind), "{kind} {:?}", info.kinds);
        }
        assert!(crate::nodes::covers(&info.kinds), "{:?}", info.kinds);
        assert!(
            crate::prefab::template_info(KILL_ALL).is_some_and(|t| t.body.is_some()),
            "prefab template lookup reaches the Opera template body"
        );
        let Some(mut b) = g9e_field() else { return };
        let area = b.bind_area_buff(&node).unwrap();
        assert_eq!((area.min, area.max), ((0, 0), (8, 12)));
        assert_eq!(area.key, KILL_ALL);
        assert_ne!(area.specs[0], area.specs[1], "one spec per owner side");
        for spec in area.specs {
            let s = &b.buffs.specs[spec as usize];
            assert_eq!(s.key, KILL_ALL);
            assert!(s.finish_immediately, "IMMEDIATELY: no lasting buff state");
            assert!(s.graph.is_some(), "ON_BUFF_START graph bound");
        }
    }

    #[test]
    fn g9e_create_buff_in_area_hits_every_live_unit_by_rounded_grid_inclusive_bounds() {
        let Some(mut b) = g9e_field() else { return };
        let area = b.bind_area_buff(&g9e_area_node("move_camera_1")).unwrap();
        let normal = g9e_enemy(&mut b, "g9e-ordinary-enemy", g9e_cell(1, 1));
        let boss = g9e_enemy(&mut b, "g9e-marked-boss", g9e_cell(2, 2));
        g9e_mark(&mut b, boss, "enemy_rogue4_dlc2_passive_boss");
        let exempt = g9e_enemy(&mut b, "enemy_3001_upeopl", g9e_cell(3, 3));
        let ally = b
            .world
            .spawn(crate::event::Side::Ally, 1, g9e_cell(4, 4), g9e_attrs());
        b.world.unit_meta[ally as usize].native_kind = "Character";
        b.world.unit_meta[ally as usize].actual_character = true;
        b.buffs.ensure_owner(ally);
        // GridPosition.FromVectorPosition rounds halves to even: x=12.5 ->
        // col 12 (inside max col 12); x=12.6 -> col 13 (outside).
        let half = g9e_enemy(&mut b, "g9e-half-col", (Fp::from_ratio(25, 2), Fp::ONE));
        let beyond = g9e_enemy(&mut b, "g9e-beyond-col", (Fp::from_ratio(63, 5), Fp::ONE));
        let below = g9e_enemy(&mut b, "g9e-beyond-row", g9e_cell(9, 0));
        let dead = g9e_enemy(&mut b, "g9e-dead-inside", g9e_cell(5, 5));
        b.world.alive[dead as usize] = false;
        let epoch = b.node_refusal_epoch;
        b.opera_buff_area(&area).unwrap();
        assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
        // No side/category filter: enemies and the Character all get it.
        for uid in [normal, boss, exempt, ally, half] {
            assert!(g9e_received(&b, uid), "UID {uid} inside the area gets the Buff");
            assert!(!b.world.alive[uid as usize], "UID {uid} inside the area must die");
        }
        for uid in [beyond, below, dead] {
            assert!(!g9e_received(&b, uid), "UID {uid} is never offered the Buff");
        }
        for uid in [beyond, below] {
            assert!(b.world.alive[uid as usize], "UID {uid} outside the area must live");
        }
        assert_eq!(
            b.life, 13,
            "ordinary -1, marked boss -5, half-col -1; exempt ID and Character cost nothing"
        );
        // One pass only: a unit arriving in the area afterwards is untouched.
        let later = g9e_enemy(&mut b, "g9e-later-arrival", g9e_cell(1, 1));
        assert!(b.world.alive[later as usize]);
        assert!(!g9e_received(&b, later));
        assert_eq!(b.life, 13);
    }

    #[test]
    fn g9e_ro4_b_8_move_camera_1_runs_area_buffs_at_their_native_delays() {
        let Some(mut b) = g9e_b8() else { return };
        let target = g9e_enemy(&mut b, "g9e-area-target", g9e_cell(1, 1));
        let outside = g9e_enemy(&mut b, "g9e-area-outside", g9e_cell(1, 20));
        b.execute_opera_gameplay("move_camera_1");
        assert!(
            !b.refused.iter().any(|(m, s)| *m == crate::backend::Mech::ActionOther
                || s.contains("gameplay projection not implemented")),
            "{:?}",
            b.refused
        );
        assert!(b.opera.locked);
        // MoveCamera omitted; two CreateBuffInArea, two RewriteTileOptionsInArea,
        // one duration callback.
        assert_eq!(b.opera.pending.len(), 5);
        let dt = b.dt.as_f32();
        let first = crate::bobject_lifecycle::wait_frames(3.1, dt).unwrap();
        let second = crate::bobject_lifecycle::wait_frames(3.6, dt).unwrap();
        let mut areas = b
            .opera
            .pending
            .iter()
            .filter(|(_, p)| matches!(p.action, Action::BuffInArea(_)))
            .map(|(id, p)| (p.frames, *id))
            .collect::<Vec<_>>();
        areas.sort();
        assert_eq!(
            areas.iter().map(|(f, _)| *f).collect::<Vec<_>>(),
            vec![first, second]
        );
        let id = areas[0].1;
        for _ in 1..first {
            b.opera_coroutine_tick(id).unwrap();
            assert!(b.world.alive[target as usize], "no kill before preDelay 3.1");
        }
        b.opera_coroutine_tick(id).unwrap();
        assert!(g9e_received(&b, target), "the area target carries the Opera Buff");
        assert!(!b.world.alive[target as usize]);
        assert!(!g9e_received(&b, outside));
        assert!(b.world.alive[outside as usize], "col 20 is outside cols 0..12");
        assert_eq!(b.life, 19);
        assert!(b.opera.locked, "duration 5.0 still holds the lock");
        assert!(
            !b.refused.iter().any(|(m, _)| *m == crate::backend::Mech::ActionOther),
            "{:?}",
            b.refused
        );
    }

    #[test]
    fn g9e_create_buff_in_area_without_source_refuses_explicitly() {
        let Some(mut b) = g9e_field() else { return };
        let mut node = g9e_area_node("move_camera_1");
        node["_buff"]["templateKey"] = serde_json::json!("g9e_template_not_extracted");
        let why = b
            .bind_area_buff(&node)
            .err()
            .expect("missing template source must refuse");
        assert!(why.contains("g9e_template_not_extracted"), "{why}");
        let mut node = g9e_area_node("move_camera_1");
        node["_max"] = Value::Null;
        assert!(b.bind_area_buff(&node).err().unwrap().contains("_max.row"));
    }

    // ---- A6 g9e (2): Tile.RestoreOptions changed branch, IsRallyPoint,
    // CheckEnemyLevelType, FinishCardBuffsByKey Deck(0),
    // CreateCardBuffMarkInAbilityBlackboard.

    /// Run every queued Opera callback in native coroutine order.
    fn g9e_tick_all(b: &mut Battle<NullSink>) {
        for _ in 0..100_000 {
            if b.opera.pending.is_empty() {
                return;
            }
            let ids = b
                .native_coroutines
                .iter()
                .filter_map(|(id, target)| {
                    matches!(target, crate::common_ability::NativeCoroutineTarget::Opera)
                        .then_some(*id)
                })
                .collect::<Vec<_>>();
            for id in ids {
                b.opera_coroutine_tick(id).unwrap();
            }
        }
        panic!("Opera callbacks never drained");
    }
    /// A built unit whose root tile is `cell` (OperatorComp.tile), as the
    /// deploy / predefined hosts record it.
    fn g9e_built(
        b: &mut Battle<NullSink>,
        cell: crate::data::Cell,
        kind: &'static str,
        id: &str,
        template: u16,
    ) -> crate::world::Uid {
        let u = b.world.spawn(
            crate::event::Side::Ally,
            1,
            crate::route::centre(cell),
            g9e_attrs(),
        );
        b.world.unit_meta[u as usize].native_kind = kind;
        b.world.unit_meta[u as usize].id = id.into();
        b.world.op[u as usize] = Some(crate::world::OperatorComp {
            template,
            tile: cell,
            melee: true,
            deploy_seq: u,
            range_bits: Default::default(),
            range_dir: crate::snapshot::Direction::Right,
            range_extend: 0,
            skill: None,
            fly_first: false,
            selector: crate::world::Selector::Advanced,
            deployed_at: Fp::ZERO,
            cond: vec![],
            skill_buffs: vec![],
        });
        b.buffs.ensure_owner(u);
        u
    }
    /// move_camera_1's restore node narrowed to one cell.
    fn g9e_restore_node(cell: crate::data::Cell) -> Value {
        let mut node = commands(Some("rogue_4_boss5_formal"))
            .unwrap()
            .iter()
            .find(|c| c["key"] == "move_camera_1")
            .unwrap()["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["_restoreOptions"] == true)
            .unwrap()
            .clone();
        let at = serde_json::json!({"row": cell.row, "col": cell.col});
        node["_min"] = at.clone();
        node["_max"] = at;
        node
    }
    fn g9e_tile(b: &Battle<NullSink>, cell: crate::data::Cell) -> &crate::data::Tile {
        &b.level.tiles[(cell.row * b.level.width + cell.col) as usize]
    }
    fn g9e_origin(b: &Battle<NullSink>, cell: crate::data::Cell) -> crate::tile_options::Options {
        g9e_tile(b, cell).native_options.as_ref().unwrap().origin
    }
    fn g9e_current(b: &Battle<NullSink>, cell: crate::data::Cell) -> crate::tile_options::Options {
        crate::tile_options::current(g9e_tile(b, cell)).unwrap()
    }

    #[test]
    fn g9e_restore_changed_tile_copies_origin_and_leaves_operators_alone() {
        let Some(mut b) = g9e_b8() else { return };
        let cell = crate::data::Cell { row: 1, col: 16 };
        let node = g9e_restore_node(cell);
        let origin = g9e_origin(&b, cell);
        // Unchanged: 8f82b0 returns before RewriteOptions / GetTopToken.
        b.opera_rewrite_area(&node).unwrap();
        assert_eq!(g9e_current(&b, cell), origin);
        // An operator (Character, not Token) on the tile is not a GetTopToken
        // result and does not block the restore.
        let index = (cell.row * b.level.width + cell.col) as usize;
        b.level.tiles[index].buildable = (b.level.tiles[index].buildable + 1) % 4;
        b.level.tiles[index].advanced_buildable_mask ^= 1;
        assert_ne!(g9e_current(&b, cell), origin);
        let op = g9e_built(&mut b, cell, "Character", "char_g9e_operator", 0);
        b.opera_rewrite_area(&node).unwrap();
        assert_eq!(g9e_current(&b, cell), origin, "RewriteOptions(m_originOptions)");
        assert!(b.world.alive[op as usize], "restore does not touch the operator");
    }

    #[test]
    fn g9e_restore_refreshes_through_the_top_token_only_when_its_root_rewrites() {
        let Some(mut b) = g9e_b8() else { return };
        let cell = crate::data::Cell { row: 2, col: 18 };
        let node = g9e_restore_node(cell);
        let origin = g9e_origin(&b, cell);
        let index = (cell.row * b.level.width + cell.col) as usize;
        let changed = (b.level.tiles[index].buildable + 1) % 4;
        b.level.tiles[index].buildable = changed;
        // A Token whose root rewrites tile options (trap_005_sensor:
        // `_rewriteTileOptions` 1) needs RefreshTileOptionsViaToken: refuse
        // before any write.
        let rewriting = g9e_built(&mut b, cell, "Trap", "trap_005_sensor", 0);
        let why = b.opera_rewrite_area(&node).unwrap_err();
        assert!(why.contains("RefreshTileOptionsViaToken"), "{why}");
        assert_eq!(b.level.tiles[index].buildable, changed, "refusal precedes the write");
        // Unknown root: no `_rewriteTileOptions` source either.
        b.world.unit_meta[rewriting as usize].id = "token_g9e_unknown_root".into();
        assert!(b.opera_rewrite_area(&node).unwrap_err().contains("token_g9e_unknown_root"));
        assert_eq!(b.level.tiles[index].buildable, changed);
        // A dead top Token fails get_alive (8f841d): no refresh.
        b.world.alive[rewriting as usize] = false;
        // A live Token whose root does not rewrite (trap_779_skzth, b-7's
        // predefined trap) skips the whole refresh body (8f7260).
        let plain = g9e_built(&mut b, cell, "Trap", "trap_779_skzth", 0);
        b.opera_rewrite_area(&node).unwrap();
        assert_eq!(g9e_current(&b, cell), origin);
        assert!(b.world.alive[plain as usize]);
    }

    #[test]
    fn g9e_restore_with_route_change_refuses_before_any_write() {
        let Some(mut b) = g9e_b8() else { return };
        let cell = crate::data::Cell { row: 1, col: 16 };
        let node = g9e_restore_node(cell);
        let index = (cell.row * b.level.width + cell.col) as usize;
        let origin = g9e_origin(&b, cell);
        // Flip the ground passability bit: RewriteOptions would dirty routes
        // (Map.UpdateRoutes / CheckAllRoutesReachable not hosted here).
        b.level.tiles[index].passable_mask ^= 1;
        let before = g9e_current(&b, cell);
        assert_ne!(before, origin);
        let why = b.opera_rewrite_area(&node).unwrap_err();
        assert!(why.contains("Tile.RestoreOptions RewriteOptions dirty="), "{why}");
        assert_eq!(g9e_current(&b, cell), before);
    }

    #[test]
    fn g9e_is_rally_point_tests_the_actual_class_and_refuses_mode_check() {
        let node = |mode: bool| {
            serde_json::json!({"$type":"Torappu.Battle.Action.Nodes+IsRallyPoint, Assembly-CSharp",
                "_targetType":"BUFF_OWNER","_checkIsInRallyPointMode":mode})
        };
        let plan = crate::enemy_casting_seal::compile("IsRallyPoint", &node(false), &|_| None).unwrap();
        assert_eq!(
            plan,
            crate::enemy_casting_seal::Plan::RallyPoint { target: crate::nodes::Role::BuffOwner }
        );
        let why = crate::enemy_casting_seal::compile("IsRallyPoint", &node(true), &|_| None).unwrap_err();
        assert!(why.contains("inRallyPointMode"), "{why}");
        let Some(mut b) = g9e_field() else { return };
        let plan = crate::enemy_casting_seal::Plan::RallyPoint { target: crate::nodes::Role::Target };
        let cell = crate::data::Cell { row: 1, col: 1 };
        let rally = g9e_built(&mut b, cell, "RallyPoint", "token_10014_bstalk_crab", 0);
        let token = g9e_built(&mut b, cell, "Token", "token_g9e_plain", 0);
        let operator = g9e_built(&mut b, cell, "Character", "char_g9e_operator", 0);
        let cx = |u| crate::systems::nodes::Ctx { target: Some(u), ..Default::default() };
        assert!(b.run_casting_seal_op(&cx(rally), &plan));
        assert!(!b.run_casting_seal_op(&cx(token), &plan));
        assert!(!b.run_casting_seal_op(&cx(operator), &plan));
        assert!(!b.run_casting_seal_op(&Default::default(), &plan), "null target -> false");
        assert!(b.refused.is_empty(), "{:?}", b.refused);
    }

    #[test]
    fn g9e_check_enemy_level_type_compares_enemy_data_level() {
        let node = |level: &str| {
            serde_json::json!({"$type":"Torappu.Battle.Action.Nodes+CheckEnemyLevelType, Assembly-CSharp",
                "_targetType":"BUFF_OWNER","_targetLevelType":level})
        };
        let compile = |level| crate::enemy_casting_seal::compile("CheckEnemyLevelType", &node(level), &|_| None);
        for (name, value) in [("NORMAL", 0), ("ELITE", 1), ("BOSS", 2)] {
            assert_eq!(
                compile(name).unwrap(),
                crate::enemy_casting_seal::Plan::EnemyLevel {
                    target: crate::nodes::Role::BuffOwner,
                    level: value
                }
            );
        }
        assert!(compile("G9E").is_err());
        let Some(mut b) = g9e_field() else { return };
        let elite = g9e_enemy(&mut b, "g9e-elite", g9e_cell(1, 1));
        let t = b.world.enemy[elite as usize].unwrap().template as usize;
        b.level.enemies[t].level_type = 1;
        let normal = g9e_enemy(&mut b, "g9e-normal", g9e_cell(1, 2));
        let t = b.world.enemy[normal as usize].unwrap().template as usize;
        b.level.enemies[t].level_type = 0;
        let operator = g9e_built(&mut b, crate::data::Cell { row: 2, col: 2 }, "Character", "char_g9e", 0);
        let plan = |level| crate::enemy_casting_seal::Plan::EnemyLevel {
            target: crate::nodes::Role::Target,
            level,
        };
        let cx = |u| crate::systems::nodes::Ctx { target: Some(u), ..Default::default() };
        assert!(b.run_casting_seal_op(&cx(elite), &plan(1)));
        assert!(!b.run_casting_seal_op(&cx(elite), &plan(0)));
        assert!(b.run_casting_seal_op(&cx(normal), &plan(0)));
        assert!(!b.run_casting_seal_op(&cx(operator), &plan(0)), "not an Enemy -> false");
        // An enemy-side Trap is a Token, not an Enemy.
        b.world.unit_meta[normal as usize].native_kind = "Trap";
        assert!(!b.run_casting_seal_op(&cx(normal), &plan(0)));
        assert!(b.refused.is_empty(), "{:?}", b.refused);
    }

    fn g9e_start_card_node(index: usize) -> &'static Value {
        &template_info("enemy_skzjkl_start_card").unwrap().body.as_ref().unwrap()["eventToActions"]
            ["ON_BUFF_START"][index]
    }

    #[test]
    fn g9e_finish_card_buffs_by_key_admits_only_the_deck0_query() {
        let node = g9e_start_card_node(1);
        assert_eq!(node["_findAllCard"], false);
        let plan = crate::enemy_casting_card::compile("FinishCardBuffsByKey", node, &|_| None, &|_| None).unwrap();
        assert_eq!(
            plan,
            crate::enemy_casting_card::Plan::FinishKey {
                key: "PassengerStorage".into(),
                ignore_owner: true,
                only_owner: false
            }
        );
        // GetDeck(owner) (ignoreOwner false), Deck(0)+onlyOwner and the uid
        // query stay explicit refusals.
        for (field, value) in [("_ignoreOwner", false), ("_onlyOwner", true), ("_useUid", true)] {
            let mut n = node.clone();
            n[field] = serde_json::json!(value);
            assert!(
                crate::enemy_casting_card::compile("FinishCardBuffsByKey", &n, &|_| None, &|_| None)
                    .unwrap_err()
                    .contains("alternate card query"),
                "{field}"
            );
        }
    }

    #[test]
    fn g9e_card_buff_mark_creates_card_buffs_for_remembered_squad_cards_only() {
        let node = g9e_start_card_node(2);
        let bb = |k: &str| (k == "remaining_respawn_time").then_some(999.);
        let plan = crate::enemy_casting_card::compile(
            "CreateCardBuffMarkInAbilityBlackboard",
            node,
            &bb,
            &|_| None,
        )
        .unwrap();
        assert!(matches!(
            &plan,
            crate::enemy_casting_card::Plan::MarkRemembered { ability, .. } if ability == "PassengerStorage"
        ));
        let mut wrong = node.clone();
        wrong["_infoType"] = serde_json::json!("CHARACTER_ID");
        assert!(crate::enemy_casting_card::compile(
            "CreateCardBuffMarkInAbilityBlackboard",
            &wrong,
            &bb,
            &|_| None
        )
        .is_err());
        // The b-7 boss template carries the PassengerStorage EmptyAbility.
        let Some(data) = crate::c10e_tests::data() else { return };
        let b7 = Battle::new_with(
            data,
            &crate::c13_tests::level_snap("Obt/Roguelike/RO4/level_rogue4_b-7", "rogue_4"),
            NullSink,
            false,
            BattleOpts::default(),
        )
        .unwrap();
        let boss_tpl = b7
            .level
            .enemies
            .iter()
            .find(|e| e.key == "enemy_2089_skzjkl")
            .expect("b-7 boss template")
            .clone();
        assert!(
            boss_tpl.comp.abilities.iter().any(|a| a.alias == "PassengerStorage"),
            "{:?}",
            boss_tpl.comp.refused
        );
        let Some(mut b) = g9e_field() else { return };
        b.deploy_queue.clear();
        assert!(b.n_squad.min(b.cards.len()) >= 3, "basic squad has deck cards");
        let boss = g9e_enemy(&mut b, "enemy_2089_skzjkl", g9e_cell(1, 1));
        let plain = g9e_enemy(&mut b, "g9e-no-storage", g9e_cell(2, 2));
        let spec = b.buffs.register(crate::buff::BuffSpec::simple(
            "enemy_skzjkl_start_card",
            crate::buff::SourceKind::Rune,
            None,
            vec![],
        ));
        // Buffs are attached while both templates are the plain fixture;
        // only then does the boss get the original b-7 component table.
        let buff = b.add_buff(spec, boss, None).unwrap();
        let other = b.add_buff(spec, plain, None).unwrap();
        let t = b.world.enemy[boss as usize].unwrap().template as usize;
        b.level.enemies[t] = boss_tpl;
        // Cards 0..3 cooling for 12 s. The IMMEDIATELY CardBuff with
        // remaining_respawn_time 999 (enemy_skzjkl_start_card blackboard)
        // cuts a cooling card's remaining time to zero.
        for ti in 0..3 {
            b.reset_card_respawn(ti, Fp::from_int(12)).unwrap();
        }
        let remaining = |b: &Battle<NullSink>, ti: usize| b.cards[ti].respawn_timer.as_ref().unwrap().remaining;
        let cooling = remaining(&b, 0);
        assert!(cooling > Fp::ZERO);
        // ContainsKey is presence: a stored 0 still counts. Card 1 is not
        // remembered; card 2 is remembered but TOKEN profession.
        b.ops[2].profession = "TOKEN".into();
        b.enemy_casting_cards.remembered.insert(
            (boss, "PassengerStorage".into()),
            [(0usize, 0.0), (2usize, 1.0)].into_iter().collect(),
        );
        // A source without the named ability: TryFindFirstAttachedAbility
        // fails -> false, nothing created.
        let cx = crate::systems::nodes::Ctx { buff: Some(other), ..Default::default() };
        assert!(!b.run_casting_card_op(&cx, &plan));
        assert_eq!(remaining(&b, 0), cooling);
        let cx = crate::systems::nodes::Ctx { buff: Some(buff), ..Default::default() };
        assert!(b.run_casting_card_op(&cx, &plan));
        assert_eq!(remaining(&b, 0), Fp::ZERO, "remembered card gets DoCreateCardBuff");
        assert_eq!(remaining(&b, 1), cooling, "unremembered card untouched");
        assert_eq!(remaining(&b, 2), cooling, "TOKEN (0x80) / TRAP (0x100) cards skipped");
        assert!(b.native_card_misc_live_ids(0).unwrap().is_empty(), "IMMEDIATELY rows are raw-removed");
        // No snapshot buff -> false.
        assert!(!b.run_casting_card_op(&Default::default(), &plan));
        assert!(b.refused.is_empty(), "{:?}", b.refused);
    }

    #[test]
    fn g9e_ro4_b_8_move_camera_1_restores_and_rewrites_without_refusal() {
        let Some(mut b) = g9e_b8() else { return };
        b.execute_opera_gameplay("init");
        g9e_tick_all(&mut b);
        let restored = (0..=8)
            .flat_map(|row| (14..=22).map(move |col| crate::data::Cell { row, col }))
            .collect::<Vec<_>>();
        assert!(
            restored.iter().any(|&c| g9e_current(&b, c) != g9e_origin(&b, c)),
            "init (cols 11..35 NONE) changed some restore-area tile"
        );
        let target = g9e_enemy(&mut b, "g9e-area-target", g9e_cell(1, 1));
        b.execute_opera_gameplay("move_camera_1");
        g9e_tick_all(&mut b);
        assert!(
            !b.refused.iter().any(|(m, _)| *m == crate::backend::Mech::ActionOther),
            "{:?}",
            b.refused
        );
        for &c in &restored {
            assert_eq!(g9e_current(&b, c), g9e_origin(&b, c), "{c:?} restored");
        }
        for row in 0..=8 {
            for col in [0, 11, 23, 35] {
                let c = crate::data::Cell { row, col };
                assert_eq!(g9e_tile(&b, c).buildable, 0, "{c:?} stays NONE");
            }
        }
        assert!(!b.world.alive[target as usize]);
        assert!(!b.opera.locked);
    }

    #[test]
    fn g9e_ro4_b_7_move_camera_adds_no_refusal_text() {
        let snapshot = crate::c13_tests::level_snap("Obt/Roguelike/RO4/level_rogue4_b-7", "rogue_4");
        let Some(data) = crate::c10e_tests::data() else { return };
        let mut b = Battle::new_with(data, &snapshot, NullSink, false, BattleOpts::default()).unwrap();
        b.life = 20;
        b.relic_buff_event_runtime.shield = 0;
        b.execute_opera_gameplay("init");
        g9e_tick_all(&mut b);
        // A live b-7 predefined trap (root `_rewriteTileOptions` 0) inside
        // the restore area cols 15..24, using its own predefined template.
        let trap = b.ops.iter().position(|o| o.char_id == "trap_779_skzth").map(|ti| {
            g9e_built(&mut b, crate::data::Cell { row: 2, col: 18 }, "Trap", "trap_779_skzth", ti as u16)
        });
        let normal = g9e_enemy(&mut b, "g9e-left-normal", g9e_cell(3, 3));
        let t = b.world.enemy[normal as usize].unwrap().template as usize;
        b.level.enemies[t].level_type = 0;
        let before = b.refused.clone();
        b.execute_opera_gameplay("move_camera");
        g9e_tick_all(&mut b);
        assert_eq!(b.refused, before, "move_camera adds no refusal text");
        for row in 0..=7 {
            for col in 15..=24 {
                let c = crate::data::Cell { row, col };
                assert_eq!(g9e_current(&b, c), g9e_origin(&b, c), "{c:?} restored");
            }
            assert_eq!(g9e_tile(&b, crate::data::Cell { row, col: 0 }).buildable, 0);
        }
        assert!(!b.world.alive[normal as usize], "clean_enemy kills a NORMAL enemy");
        if let Some(trap) = trap {
            assert!(b.world.alive[trap as usize], "start_card stops at CheckContainsBuff");
        }
        assert!(!b.opera.locked);
    }

    #[test]
    fn e1c_opera_real_action_releases_block_without_gameplay_mutation_or_duration_wait() {
        let snapshot =
            crate::c13_tests::level_snap("Obt/Roguelike/RO1/level_rogue1_b-6", "rogue_1");
        let mut battle = Battle::new_with(
            crate::c10e_tests::data().unwrap(),
            &snapshot,
            NullSink,
            false,
            BattleOpts::default(),
        )
        .unwrap();
        assert_eq!(battle.level.opera_config.as_deref(), Some("rune_05-01"));
        let mut action = battle
            .level
            .waves
            .iter()
            .flat_map(|w| &w.fragments)
            .flat_map(|f| &f.actions)
            .find(|a| a.ty == 7)
            .unwrap()
            .clone();
        assert_eq!(action.key, "dscout_skill_start");
        action.pre_delay = Fp::ZERO;
        action.block_fragment = true;
        action.count = 9; // Non-SPAWN still executes once and releases one block.
        battle.level.waves = vec![crate::data::Wave {
            pre_delay: Fp::ZERO,
            post_delay: Fp::ZERO,
            max_wait: Fp::from_int(-1),
            fragments: vec![crate::data::Fragment {
                pre_delay: Fp::ZERO,
                actions: vec![action],
            }],
        }];
        battle.sched = Scheduler::new(&battle.level, &[], &mut LegacyRandom::new(0));
        let before = (
            battle.world.len(),
            battle.spawned,
            battle.killed,
            battle.escaped,
            battle.rng_rolls,
        );
        for _ in 0..128 {
            battle.frame += 1;
            battle.play_time += battle.dt;
            battle.phase_scheduler();
            if battle.sched.done {
                break;
            }
        }
        assert!(
            battle.sched.done,
            "the source's one-yield action must release its fragment block"
        );
        assert_eq!(
            (
                battle.world.len(),
                battle.spawned,
                battle.killed,
                battle.escaped,
                battle.rng_rolls
            ),
            before
        );
        assert!(
            !battle
                .refused
                .iter()
                .any(|(m, _)| *m == crate::backend::Mech::ActionOther),
            "{:?}",
            battle.refused
        );
    }

    #[test]
    fn e1c_opera_preserves_refusal_for_gameplay_and_missing_sources() {
        assert!(omit_presentation(Some("act24side"), "move_camera").is_err());
        assert!(omit_presentation(None, "x").is_err());
        assert!(omit_presentation(Some("unextracted"), "x").is_err());
        assert!(omit_presentation(Some("rune_05-01"), "known_absent_key").is_ok());
        assert!(omit_presentation(Some("act12side"), "screen_submerged_start").is_ok());
    }
}
