//! Concrete Battle adapter for PC2.7.91 Act46SideBattleManager.
//! EnvironmentState owns `pub act46: Runtime`. Gameplay callbacks run with the
//! manager still registered; no frame-delayed queue or borrowed-state alias.
use crate::{
    act46_environment::{
        self as n, Action, ActionKind, Host, Rebuild, Skill, State, Unit, UnitKind,
    },
    attributes::Attr,
    battle::Battle,
    data::Cell,
    event::Sink,
    fp::Fp,
    world::Uid,
};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub struct Runtime {
    pub managers: BTreeMap<String, Manager>,
    /// Enemy.TryReassignRouteAndCacheOrigin's actual cursor/route snapshot.
    pub cached_routes: BTreeMap<Uid, (crate::world::Mover, Option<crate::route::CursorState>)>,
    /// Source Character externally-withdraw cost flag, consumed by reason12.
    pub no_withdraw_cost: std::collections::BTreeSet<Uid>,
    /// CreateCardBuffByCardWithBlackboard lifeType0 survives until next spawn.
    pub card_buffs: BTreeMap<usize, Vec<CardBuff>>,
    pub push_forces: Vec<f32>,
    pub push_zero_index: i32,
}
#[derive(Clone, Debug)]
pub struct Manager {
    pub state: State,
    pub executors: Vec<Executor>,
}
#[derive(Clone, Debug)]
pub struct Executor {
    pub statuses: Vec<String>,
    pub options: Value,
    pub allow_dead: bool,
    pub actions: Value,
}

#[derive(Clone, Debug)]
pub struct PeriodModifier {
    pub value: Fp,
    pub ratio: bool,
    pub disabled: bool,
    pub stopped: bool,
    pub add_cost_count: bool,
    pub min: Fp,
    pub max: Fp,
}
#[derive(Clone, Debug, Default)]
pub struct MiscOptions {
    pub buildable_type: i32,
    pub advanced_mask: i32,
    pub exclude_no_target: bool,
    pub exclude_walk_enemy: bool,
    pub allow_walk_enemy_in_host_range: bool,
    pub check_manually: bool,
    pub manually_type: i32,
    pub dynamic_mask: i32,
    pub ignore_tile_types: i32,
    pub dont_occupy_deploy: bool,
    pub dont_occupy_max_deploy: bool,
    pub ignore_respawning: bool,
    pub not_valid_to_build: bool,
}
#[derive(Clone, Debug)]
pub struct CardBuff {
    pub period: Option<PeriodModifier>,
    pub cost: Option<(i32, Fp, Fp)>,
    pub cost_id: Option<u64>,
    pub native_id: Option<u64>,
    pub misc: MiscOptions,
}
impl CardBuff {
    fn from_blackboard(bb: &BTreeMap<String, f32>) -> Self {
        let v = |k: &str, d: Fp| bb.get(k).map_or(d, |v| Fp::from_f32(*v));
        let integer = |k: &str| bb.get(k).map_or(0, |v| crate::g3f::pc_blackboard_int(*v));
        // GetBoolOrDefault uses TryGetBool23794f0 -> MathUtil.IsZero6945a80.
        let flag = |k: &str| bb.get(k).is_some_and(|v| v.abs() > 1e-5_f32 || v.is_nan());
        let min = v("min_respawn_time", Fp::ZERO);
        let max = v("max_respawn_time", -Fp::ONE);
        let period = if bb.contains_key("respawn_disabled") {
            Some(PeriodModifier {
                value: Fp::ZERO,
                ratio: false,
                disabled: true,
                stopped: false,
                add_cost_count: true,
                min,
                max,
            })
        } else if bb.contains_key("respawn_stopped") {
            Some(PeriodModifier {
                value: Fp::ZERO,
                ratio: false,
                disabled: false,
                stopped: true,
                add_cost_count: true,
                min,
                max,
            })
        } else if let Some(&value) = bb.get("respawn_time") {
            Some(PeriodModifier {
                value: Fp::from_f32(value),
                ratio: true,
                disabled: false,
                stopped: false,
                add_cost_count: !bb.contains_key("not_add_respawn_cost_cnt"),
                min,
                max,
            })
        } else if bb.contains_key("not_add_respawn_cost_cnt") {
            Some(PeriodModifier {
                value: Fp::ZERO,
                ratio: false,
                disabled: false,
                stopped: false,
                add_cost_count: !flag("not_add_respawn_cost_cnt"),
                min,
                max,
            })
        } else {
            None
        };
        let cost = ["value", "cost_scale", "multiplier_max_offset"]
            .iter()
            .any(|k| bb.contains_key(*k))
            .then(|| {
                (
                    integer("value"),
                    v("cost_scale", Fp::ONE),
                    v("multiplier_max_offset", Fp::ZERO),
                )
            });
        Self {
            period,
            cost,
            cost_id: None,
            native_id: None,
            misc: MiscOptions {
                buildable_type: integer("buildable_type"),
                advanced_mask: integer("advanced_buildable_mask"),
                exclude_no_target: flag("exclude_no_target_tile"),
                exclude_walk_enemy: flag("exclude_occupied_by_walk_enemy"),
                allow_walk_enemy_in_host_range: flag("allow_walk_enemy_in_host_range"),
                check_manually: flag("check_manually_buildable_type"),
                manually_type: integer("manually_buildable_type"),
                dynamic_mask: integer("dynamic_build_condition_mask"),
                ignore_tile_types: integer("ignore_buildable_type_tile_types"),
                dont_occupy_deploy: flag("dont_occupy_deploy_cnt"),
                dont_occupy_max_deploy: flag("dont_occupy_max_deploy_cnt"),
                ignore_respawning: flag("ignore_respawning_state"),
                not_valid_to_build: flag("not_valid_to_build"),
            },
        }
    }
}

fn assets() -> &'static Value {
    static A: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    A.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("env_system_assets.json")).expect("env assets")
    })
}
fn num(v: &Value, k: &str) -> Result<i64, String> {
    v[k].as_i64()
        .ok_or_else(|| format!("Act46 {k}: source integer missing"))
}
fn yes(v: &Value, k: &str) -> Result<bool, String> {
    match (v[k].as_bool(), v[k].as_i64()) {
        (Some(v), _) => Ok(v),
        (_, Some(0)) => Ok(false),
        (_, Some(1)) => Ok(true),
        _ => Err(format!("Act46 {k}: source bool missing")),
    }
}
fn texts(v: &Value, k: &str) -> Result<Vec<String>, String> {
    v[k].as_array()
        .ok_or_else(|| format!("Act46 {k}: list missing"))?
        .iter()
        .map(|s| {
            s.as_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("Act46 {k}: string missing"))
        })
        .collect()
}
fn role(s: &str) -> Result<crate::nodes::Role, String> {
    use crate::nodes::Role;
    Ok(match s {
        "BUFF_OWNER" => Role::BuffOwner,
        "BUFF_SOURCE" => Role::BuffSource,
        "TARGET" => Role::Target,
        "SOURCE" => Role::Source,
        "MODIFIER_TARGET" => Role::ModifierTarget,
        "MODIFIER_SOURCE" => Role::ModifierSource,
        "PROJECTILE_SOURCE" => Role::ProjectileSource,
        "PROJECTILE_TRACETARGET" => Role::ProjectileTraceTarget,
        "MAIN_TARGET" => Role::MainTarget,
        _ => return Err(format!("Act46 native target role {s:?} unknown")),
    })
}

pub struct BattleHost<'a, S: Sink> {
    pub battle: &'a mut Battle<S>,
    pub key: String,
}
impl<S: Sink> Host for BattleHost<'_, S> {
    fn unit(&mut self, u: Uid) -> n::Result<Option<Unit>> {
        self.battle.act46_unit(u)
    }
    fn tile(&mut self, p: Cell) -> n::Result<Option<n::Tile>> {
        self.battle.act46_tile(p)
    }
    fn env_changed(&mut self, u: Uid, s: &str) -> n::Result<()> {
        self.battle.act46_env_changed(&self.key, u, s)
    }
    fn apply_sp(&mut self, u: Uid, n: Fp) -> n::Result<bool> {
        let epoch = self.battle.node_refusal_epoch;
        let result = self.battle.node_modify_sp_from(u, n, false, false, Some(u));
        if epoch != self.battle.node_refusal_epoch {
            Err("Act46 NewSp callback refused".into())
        } else {
            Ok(result)
        }
    }
    fn avalanche_push(&mut self, u: Uid, d: i32, f: i32) -> n::Result<()> {
        self.battle.act46_knock_back(u, d, f)
    }
    fn rebuild_character(
        &mut self,
        u: Uid,
        r: Rebuild,
        bb: &BTreeMap<String, f32>,
    ) -> n::Result<Option<Uid>> {
        self.battle.act46_rebuild_character(u, r, bb)
    }
    fn reassign_npc_route(&mut self, u: Uid, p: Cell) -> n::Result<bool> {
        self.battle.act46_reassign_npc(u, p)
    }
}

impl<S: Sink> Battle<S> {
    pub(crate) fn init_act46_environment(
        &mut self,
        key: &str,
        bb: BTreeMap<String, f32>,
        data: &crate::data::GameData,
    ) -> Result<bool, String> {
        // GridPosition.DIRECTIONS uses the shared native direction order.
        let directions = [
            crate::facing::Direction::Up,
            crate::facing::Direction::Right,
            crate::facing::Direction::Down,
            crate::facing::Direction::Left,
        ]
        .into_iter()
        .map(|d| {
            let (x, y) = d.vector();
            Cell {
                row: y as i32,
                col: x as i32,
            }
        })
        .collect();
        let Some(state) =
            State::from_asset(key, self.level.width, self.level.height, bb, directions)?
        else {
            return Ok(false);
        };
        let constants = data.read_table("excel/gamedata_const.json")?;
        self.environments.act46.push_forces = constants["pushForces"]
            .as_array()
            .ok_or("Act46 native pushForces absent")?
            .iter()
            .map(|v| {
                v.as_f64()
                    .filter(|v| v.is_finite())
                    .map(|v| v as f32)
                    .ok_or_else(|| "Act46 native force scalar absent".into())
            })
            .collect::<Result<Vec<_>, String>>()?;
        if self.environments.act46.push_forces.is_empty() {
            return Err("Act46 native force array empty".into());
        }
        self.environments.act46.push_zero_index =
            i32::try_from(num(&constants, "pushForceZeroIndex")?)
                .map_err(|_| "Act46 force index overflow")?;
        let mut executors = Vec::new();
        for c in assets()["entities"][key.to_ascii_lowercase()]["components"]
            .as_array()
            .ok_or("Act46 components missing")?
        {
            let class = c["class"].as_str().ok_or("Act46 component class missing")?;
            match class {
                "GlobalEnvSystem" | "Act46SideBattleManager" => {}
                // This executor only creates/releases snow Effect objects.
                "Act46SideEnvEffectToGridPosition" => {}
                "EnvActionToUnit" => {
                    let f = &c["fields"];
                    if !yes(f, "m_Enabled")? {
                        continue;
                    }
                    let actions: Value = serde_json::from_str(
                        f["_actions"]["SerializedState"]
                            .as_str()
                            .ok_or("Act46 actions body missing")?,
                    )
                    .map_err(|e| e.to_string())?;
                    executors.push(Executor {
                        statuses: texts(f, "_envStatus")?,
                        options: f["_options"].clone(),
                        allow_dead: yes(f, "_allowNotAliveTarget")?,
                        actions,
                    });
                }
                _ => {
                    return Err(format!(
                        "Act46 component {class}: source executor not installed"
                    ))
                }
            }
        }
        if self.environments.act46.managers.contains_key(key) {
            return Err(format!("Act46 duplicate environment {key}"));
        }
        self.environments
            .act46
            .managers
            .insert(key.into(), Manager { state, executors });
        Ok(true)
    }
    fn act46_ensure_map(&mut self, key: &str) -> Result<(), String> {
        if self.environments.act46.managers[key].state.map_initialized {
            return Ok(());
        }
        let tiles = self
            .level
            .tiles
            .iter()
            .enumerate()
            .map(|(i, t)| {
                (
                    Cell {
                        row: i as i32 / self.level.width,
                        col: i as i32 % self.level.width,
                    },
                    t.blackboard
                        .iter()
                        .map(|(k, v, _)| (k.clone(), *v as f32))
                        .collect::<BTreeMap<_, _>>(),
                )
            })
            .collect::<Vec<_>>();
        self.environments
            .act46
            .managers
            .get_mut(key)
            .unwrap()
            .state
            .init_map(tiles)
    }
    fn act46_unit(&self, uid: Uid) -> Result<Option<Unit>, String> {
        let u = uid as usize;
        let Some(meta) = self.world.unit_meta.get(u) else {
            return Ok(None);
        };
        let op = self.world.op[u].as_ref();
        let kind = if meta.is_trap() {
            UnitKind::Trap
        } else if op.is_some() && meta.actual_character {
            UnitKind::Character
        } else if self.world.enemy[u].is_some() {
            UnitKind::Enemy
        } else {
            UnitKind::Other
        };
        let profession = if let Some(op) = op {
            let s = &self.ops[op.template as usize].profession;
            let mask = crate::template::profession_bit(s);
            if mask == 0 {
                return Err(format!(
                    "Act46 Character profession {s:?} has no native category"
                ));
            }
            mask
        } else {
            0
        };
        let mode = if matches!(kind, UnitKind::Character | UnitKind::Trap) {
            self.node_current_mode_index(uid)
                .ok_or("Act46 currentModeIndex producer unknown")? as i32
        } else {
            -1
        };
        // PC metadata slot49: Trap inherits Token.get_category aff6d0.
        // That getter reads runtime override, else the authored category; the
        // common UnitMeta.category producer already preserves those facts.
        let trap_category = if kind == UnitKind::Trap {
            i32::try_from(meta.category).map_err(|_| "Act46 Token.category overflow")?
        } else {
            0
        };
        let max_hp = self.world.stats[u].max_hp;
        if max_hp <= Fp::ZERO {
            return Err("Act46 Entity.hpRatio denominator is nonpositive".into());
        }
        let (sp, max_sp, _, _) = self.entity_sp(uid);
        let skill = match self.skill_state(uid) {
            None => Skill::Absent,
            Some(s) if s.active.is_some() => Skill::Running,
            Some(_) => Skill::Recovering,
        };
        let direction = self.world.native_facing[u].body_direction as i32;
        Ok(Some(Unit {
            id: meta.id.clone(),
            kind,
            valid: self.unit_is_valid(uid)?,
            alive: self.world.alive[u],
            grid_position: self.native_grid(uid),
            root_tile: if self.world.enemy[u].is_some() {
                self.world.motion[u].current_tile
            } else {
                op.map(|o| o.tile)
            },
            direction,
            profession,
            mode,
            last_finish_reason: i32::from(self.world.last_death_reason[u]),
            trap_category,
            hp_ratio: self.world.hp[u].div(max_hp).clamp(Fp::ZERO, Fp::ONE),
            // PC FP.op_Division695dde0 returns -1 on divisor0, then Clamp01 is0.
            sp_ratio: if max_sp > 0 {
                sp.div(Fp::from_int(max_sp)).clamp(Fp::ZERO, Fp::ONE)
            } else {
                Fp::ZERO
            },
            skill,
            motion: self.changeable_motion_mode(uid),
            mass_level: self.world.attrs[u].get(Attr::MassLevel),
        }))
    }
    fn act46_tile(&self, p: Cell) -> Result<Option<n::Tile>, String> {
        let Some(t) = self.level.tile(p) else {
            return Ok(None);
        };
        let i = (p.row * self.level.width + p.col) as usize;
        let units = self
            .environments
            .entities
            .on_tile
            .get(&i)
            .cloned()
            .unwrap_or_default();
        let characters = units
            .iter()
            .copied()
            .filter(|&uid| self.world.op[uid as usize].is_some())
            .collect();
        let enemies = units
            .iter()
            .copied()
            .filter(|&uid| self.world.enemy[uid as usize].is_some())
            .collect();
        Ok(Some(n::Tile {
            buildable_type: crate::tile_options::current(t)?.buildable,
            character: self.op_at_cell[i],
            characters,
            enemies,
        }))
    }
    fn act46_filter(&self, uid: Uid, v: &Value) -> Result<bool, String> {
        // EnvActionToUnit.RunActionsOnTarget 772cf0 verifies the real target.
        // Admit the complete serialized current executor Options shape.
        if !yes(v, "enableAdvancedOptions")? {
            return Err("Act46 executor basic Options shape not supplied".into());
        }
        for k in [
            "excludeSomeAbnormalFlags",
            "containSomeAbnormalFlags",
            "excludeAbnormalFlag",
            "containAbnormalFlag",
            "purposeMask",
            "professionMask",
            "checkUnitType",
            "unitTypeMask",
            "onlyIgnoreSomeOfTargetFreeCase",
            "abnormalFlag",
            "abnormalCombo",
        ] {
            if num(v, k)? != 0 {
                return Err(format!(
                    "Act46 executor advanced Options {k}: uninstalled native branch"
                ));
            }
        }
        if !yes(v, "ignoreTargetSide")? {
            return Err("Act46 executor side-relative Options source missing".into());
        }
        let filter = crate::component::TargetFilter {
            same_side: false,
            side_any: true,
            motion: num(v, "targetMotion")?,
            category: num(v, "targetCategory")?,
            tf: !yes(v, "ignoreTargetFree")?,
            atf: !yes(v, "ignoreAllyTargetFree")?,
         selective: None, };
        if yes(v, "ignoreMotionMode")? {
            return Err("Act46 executor ignoreMotionMode branch not supplied".into());
        }
        Ok(self.passes(uid, uid, filter))
    }
    fn act46_env_changed(&mut self, key: &str, uid: Uid, status: &str) -> Result<(), String> {
        let manager = self
            .environments
            .act46
            .managers
            .get(key)
            .ok_or("Act46 event environment absent")?;
        let executors = manager.executors.clone();
        let bb = manager.state.blackboard.clone();
        for e in executors {
            if !e.statuses.is_empty() && !e.statuses.iter().any(|s| s == status) {
                continue;
            }
            if !e.allow_dead && !self.world.alive.get(uid as usize).copied().unwrap_or(false) {
                continue;
            }
            if !self.act46_filter(uid, &e.options)? {
                continue;
            }
            let ops = crate::nodes::compile_tile_actions(
                &e.actions,
                &|k| bb.get(k).map(|v| f64::from(*v)),
                &|_| None,
            )?;
            let epoch = self.node_refusal_epoch;
            self.run_list(
                &crate::systems::nodes::Ctx {
                    target: Some(uid),
                    source: None,
                    ..Default::default()
                },
                &ops,
            );
            if epoch != self.node_refusal_epoch {
                return Err(format!(
                    "Act46 EnvActionToUnit status {status} graph refused"
                ));
            }
        }
        Ok(())
    }
    /// Pure reads/state changes only: no native callbacks occur while the
    /// manager is temporarily removed. Every side-effecting operation below
    /// uses short field borrows, with the manager registered throughout.
    fn act46_pure<T>(
        &mut self,
        key: &str,
        run: impl FnOnce(&mut State, &mut BattleHost<'_, S>) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut manager = self
            .environments
            .act46
            .managers
            .remove(key)
            .ok_or("Act46 manager missing")?;
        let result = run(
            &mut manager.state,
            &mut BattleHost {
                battle: self,
                key: key.into(),
            },
        );
        self.environments.act46.managers.insert(key.into(), manager);
        result
    }
    pub(crate) fn act46_born(&mut self, uid: Uid) -> Result<(), String> {
        // _OnUnitBorn7cf740 calls _InitMapIfNot before any type/valid checks.
        for key in self
            .environments
            .act46
            .managers
            .keys()
            .cloned()
            .collect::<Vec<_>>()
        {
            self.act46_ensure_map(&key)?;
        }

        let Some(u) = self.act46_unit(uid)? else {
            return Ok(());
        };
        if !u.valid || !u.alive {
            return Ok(());
        }
        let keys = self
            .environments
            .act46
            .managers
            .keys()
            .cloned()
            .collect::<Vec<_>>();
        for key in keys {
            match u.kind {
                UnitKind::Enemy => {
                    let c = self.environments.act46.managers[&key].state.config.clone();
                    if u.id == c.npc_id {
                        self.act46_env_changed(&key, uid, &c.npc_born)?;
                        self.environments
                            .act46
                            .managers
                            .get_mut(&key)
                            .unwrap()
                            .state
                            .npc = Some(uid);
                    }
                    self.act46_env_changed(&key, uid, &c.enemy_born)?;
                }
                UnitKind::Character | UnitKind::Trap => {
                    // Use the state kernel only for trap registration. Ordinary
                    // character registration is followed by a synchronous event.
                    let trap = u.profession & 0x100 == u.profession
                        && self.environments.act46.managers[&key]
                            .state
                            .config
                            .avalanche_traps
                            .contains(&u.id);
                    if trap {
                        self.act46_pure(&key, |s, h| s.born(h, uid))?;
                        continue;
                    }
                    let state = &mut self
                        .environments
                        .act46
                        .managers
                        .get_mut(&key)
                        .unwrap()
                        .state;
                    let index = state.area_index(u.grid_position);
                    let mut status = None;
                    if let Some(a) = state.areas.get_mut(&index) {
                        a.characters.insert(uid);
                        if u.profession & 0x27f == u.profession && u.last_finish_reason != 12 {
                            status = Some(state.config.character_born.clone());
                        }
                    }
                    if let Some(status) = status {
                        self.act46_env_changed(&key, uid, &status)?;
                    }
                }
                UnitKind::Other => {}
            }
        }
        Ok(())
    }
    pub(crate) fn act46_finished(&mut self, uid: Uid) -> Result<(), String> {
        for key in self
            .environments
            .act46
            .managers
            .keys()
            .cloned()
            .collect::<Vec<_>>()
        {
            self.act46_pure(&key, |s, h| s.finished(h, uid))?;
        }
        Ok(())
    }
    pub(crate) fn act46_battle_event(&mut self, event: i32) -> Result<(), String> {
        for key in self
            .environments
            .act46
            .managers
            .keys()
            .cloned()
            .collect::<Vec<_>>()
        {
            match event {
                2 => self
                    .environments
                    .act46
                    .managers
                    .get_mut(&key)
                    .unwrap()
                    .state
                    .game_start(),
                3 => self
                    .environments
                    .act46
                    .managers
                    .get_mut(&key)
                    .unwrap()
                    .state
                    .game_over(),
                44 => {
                    let s = &self.environments.act46.managers[&key].state;
                    if let Some(npc) = s.npc {
                        let status = s.config.wave_start.clone();
                        if self.act46_unit(npc)?.is_some_and(|u| u.valid) {
                            self.act46_env_changed(&key, npc, &status)?;
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
    fn act46_check_buildable(
        &mut self,
        key: &str,
        uid: Uid,
        direction: i32,
        recursive: bool,
    ) -> Result<bool, String> {
        // This kernel has only getter calls and dictionary writes.
        self.act46_pure(key, |s, h| s.check_buildable(h, uid, direction, recursive))
    }
    fn act46_deal_rebuilds(&mut self, key: &str) -> Result<(), String> {
        let list = self.environments.act46.managers[key]
            .state
            .wait_to_rebuild
            .clone();
        for (uid, saved) in list {
            let bb = self.environments.act46.managers[key]
                .state
                .blackboard
                .clone();
            if self.act46_rebuild_character(uid, saved, &bb)?.is_some() {
                let status = self.environments.act46.managers[key]
                    .state
                    .config
                    .character_success
                    .clone();
                self.act46_env_changed(key, uid, &status)?;
            }
        }
        let s = &mut self.environments.act46.managers.get_mut(key).unwrap().state;
        s.wait_to_rebuild.clear();
        s.checked.clear();
        Ok(())
    }
    fn act46_trigger(&mut self, key: &str, p: Cell) -> Result<(), String> {
        let s = &self.environments.act46.managers[key].state;
        let index = s.area_index(p);
        let Some(a) = s.areas.get(&index) else {
            return Ok(());
        };
        let (enemies, chars, blockers, direction, force) = (
            a.enemies.values(),
            a.characters.values(),
            a.blockers.values(),
            a.direction,
            s.config.force_level,
        );
        for uid in enemies {
            let Some(u) = self.act46_unit(uid)? else {
                continue;
            };
            if !u.valid || !u.alive {
                continue;
            }
            if self.environments.act46.managers[key].state.areas[&index]
                .protected
                .get(&(u.grid_position.row, u.grid_position.col))
                .copied()
                .unwrap_or(0)
                > 0
            {
                continue;
            }
            let status = self.environments.act46.managers[key]
                .state
                .config
                .enemy_avalanche
                .clone();
            self.act46_env_changed(key, uid, &status)?;
            self.act46_knock_back(uid, direction, force)?;
        }
        {
            let s = &mut self.environments.act46.managers.get_mut(key).unwrap().state;
            s.wait_to_rebuild.clear();
            s.checked.clear();
        }
        let d = self.environments.act46.managers[key].state.directions[direction as usize];
        let mut chars = chars
            .into_iter()
            .map(|uid| {
                self.act46_unit(uid)?
                    .map(|u| (uid, u.grid_position))
                    .ok_or_else(|| "Act46 native avalanche sort null Character".into())
            })
            .collect::<Result<Vec<_>, String>>()?;
        crate::systems::sched_k2::introsort(&mut chars, &|a, b| {
            let diff = if d.row == 0 {
                b.1.col.wrapping_sub(a.1.col)
            } else {
                b.1.row.wrapping_sub(a.1.row)
            };
            if d.row + d.col < 1 {
                diff.wrapping_neg()
            } else {
                diff
            }
        });
        for (uid, _) in chars {
            let Some(u) = self.act46_unit(uid)? else {
                continue;
            };
            if !u.valid {
                continue;
            }
            if self.environments.act46.managers[key].state.areas[&index]
                .protected
                .get(&(u.grid_position.row, u.grid_position.col))
                .copied()
                .unwrap_or(0)
                > 0
            {
                continue;
            }
            if u.kind == UnitKind::Trap {
                if u.trap_category != 1 {
                    continue;
                }
            } else if u.profession & 0x2ff == u.profession {
                let s = &mut self.environments.act46.managers.get_mut(key).unwrap().state;
                let i = s.area_index(u.grid_position);
                let Some(a) = s.areas.get(&i) else { continue };
                let direction = a.direction;
                if s.checked.contains(&uid) {
                    continue;
                }
                s.checked.push(uid);
                if self.act46_check_buildable(key, uid, direction, true)? {
                    continue;
                }
            }
            let status = self.environments.act46.managers[key]
                .state
                .config
                .character_fail
                .clone();
            self.act46_env_changed(key, uid, &status)?;
        }
        self.act46_deal_rebuilds(key)?;
        for uid in blockers {
            if self.act46_unit(uid)?.is_some_and(|u| u.valid && u.alive) {
                let status = self.environments.act46.managers[key]
                    .state
                    .config
                    .blocker_avalanche
                    .clone();
                self.act46_env_changed(key, uid, &status)?;
            }
        }
        Ok(())
    }
    pub(crate) fn act46_action(
        &mut self,
        cx: &crate::systems::nodes::Ctx,
        a: &Action,
    ) -> Result<bool, String> {
        let Some(key) = self.environments.act46.managers.keys().next().cloned() else {
            return Ok(false);
        };
        if self.environments.act46.managers.len() != 1 {
            return Err("Act46 GetSystemByType duplicate manager order missing".into());
        }
        let Some(uid) = self.node_role(cx, role(&a.target_type)?) else {
            return Ok(false);
        };
        let Some(u) = self.act46_unit(uid)? else {
            return Ok(false);
        };
        let p = u.grid_position;
        let read = |this: &Self, k: &str, default: i32| {
            cx.buff
                .and_then(|b| this.act46_bb_lookup(b, k))
                .map_or_else(
                    || {
                        a.initial
                            .get(k)
                            .map_or(default, |v| crate::g3f::pc_blackboard_int(*v))
                    },
                    crate::g3f::pc_blackboard_int,
                )
        };
        match &a.kind {
            ActionKind::Expand { expand } => {
                self.act46_pure(&key, |s, h| {
                    if *expand {
                        s.expand(h, p)
                    } else {
                        s.reset(h, p)
                    }
                })?;
                Ok(true)
            }
            ActionKind::AssignIndex { key: out } => {
                if out.is_empty() {
                    return Ok(false);
                }
                let b = cx
                    .buff
                    .ok_or("Act46 AssignIndex runtime blackboard missing")?;
                let index = self.environments.act46.managers[&key].state.area_index(p);
                self.act46_bb_assign(b, out, index as f32)?;
                Ok(true)
            }
            ActionKind::IsArea => Ok(self.environments.act46.managers[&key]
                .state
                .is_avalanche_area(p)),
            ActionKind::Block { activate } => {
                self.act46_pure(&key, |s, h| s.block_changed(h, uid, *activate))?;
                Ok(true)
            }
            ActionKind::Ban { ban } => {
                let s = &self.environments.act46.managers[&key].state;
                let Some(ar) = s.areas.get(&s.area_index(p)) else {
                    return Ok(false);
                };
                let trap = ar.trap;
                let status = if *ban {
                    s.config.trap_banned.clone()
                } else {
                    s.config.trap_unbanned.clone()
                };
                if self.act46_unit(trap)?.is_none() {
                    return Ok(false);
                }
                self.act46_env_changed(&key, trap, &status)?;
                Ok(true)
            }
            ActionKind::AddSp { key: sp_key, value } => {
                let value = read(self, sp_key, *value);
                let s = &self.environments.act46.managers[&key].state;
                let Some(ar) = s.areas.get(&s.area_index(p)) else {
                    return Ok(false);
                };
                let trap = ar.trap;
                let value = if value < 0 { s.char_sp } else { value };
                let Some(t) = self.act46_unit(trap)? else {
                    return Ok(false);
                };
                if t.skill != Skill::Recovering {
                    return Ok(true);
                }
                BattleHost { battle: self, key }.apply_sp(trap, Fp::from_int(i64::from(value)))
            }
            ActionKind::EnemyInteract { key: area, enter } => {
                if u.kind != UnitKind::Enemy {
                    return Ok(false);
                }
                let index = read(self, area, -1);
                self.act46_enemy_interact(&key, uid, *enter, index)?;
                Ok(true)
            }
            ActionKind::Trigger => {
                self.act46_trigger(&key, p)?;
                Ok(true)
            }
            ActionKind::Outside => {
                let Some(source) = self.node_role(
                    cx,
                    role(
                        a.source_type
                            .as_deref()
                            .ok_or("Act46 outside source role missing")?,
                    )?,
                ) else {
                    return Ok(false);
                };
                let Some(source) = self.act46_unit(source)? else {
                    return Ok(false);
                };
                if !u.valid || !u.alive || !matches!(u.kind, UnitKind::Character | UnitKind::Trap) {
                    return Ok(false);
                }
                let status = self.environments.act46.managers[&key]
                    .state
                    .config
                    .character_fail
                    .clone();
                if u.kind == UnitKind::Trap {
                    if u.trap_category != 1 {
                        return Ok(false);
                    }
                    self.act46_env_changed(&key, uid, &status)?;
                    return Ok(true);
                }
                if u.profession & 0x27f != u.profession {
                    return Ok(false);
                }
                self.environments
                    .act46
                    .managers
                    .get_mut(&key)
                    .unwrap()
                    .state
                    .wait_to_rebuild
                    .clear();
                if self.act46_check_buildable(&key, uid, source.direction, false)? {
                    self.act46_deal_rebuilds(&key)?;
                    Ok(true)
                } else {
                    self.act46_env_changed(&key, uid, &status)?;
                    Ok(false)
                }
            }
            ActionKind::RebuildNpc => {
                if u.kind != UnitKind::Enemy {
                    return Ok(false);
                }
                let s = &mut self
                    .environments
                    .act46
                    .managers
                    .get_mut(&key)
                    .unwrap()
                    .state;
                if s.check_point_index < 0 || s.check_point_index as usize >= s.check_points.len() {
                    return Ok(false);
                }
                let p = *s
                    .check_points
                    .get(&s.check_point_index)
                    .ok_or("Act46 NPC missing sequential checkpoint")?;
                s.check_point_index += 1;
                self.act46_reassign_npc(uid, p)
            }
        }
    }
    fn act46_bb_lookup(&self, b: crate::buff::BuffUid, key: &str) -> Option<f32> {
        if let Some(v) = self.rt_numbers.get(&b).and_then(|bb| bb.get(key)) {
            return Some(*v);
        }
        let g = self.buffs.spec_of(b).graph.as_ref()?;
        let slot = g.rt_keys.iter().position(|k| k.eq_ignore_ascii_case(key))?;
        self.bb_get(b, crate::nodes::BbRef::Rt(slot as u8))
    }
    fn act46_bb_assign(
        &mut self,
        b: crate::buff::BuffUid,
        key: &str,
        value: f32,
    ) -> Result<(), String> {
        let slot = self
            .buffs
            .spec_of(b)
            .graph
            .as_ref()
            .and_then(|g| g.rt_keys.iter().position(|k| k.eq_ignore_ascii_case(key)));
        if let Some(slot) = slot {
            self.bb_set(
                b,
                u8::try_from(slot).map_err(|_| "Act46 blackboard slot overflow")?,
                value,
            );
        }
        self.rt_numbers
            .entry(b)
            .or_default()
            .insert(key.into(), value);
        Ok(())
    }
    fn act46_enemy_interact(
        &mut self,
        key: &str,
        uid: Uid,
        enter: bool,
        index: i32,
    ) -> Result<(), String> {
        if index < 1 {
            return Ok(());
        }
        let Some(u) = self.act46_unit(uid)? else {
            return Ok(());
        };
        if !u.valid || !u.alive || u.root_tile.is_none() {
            return Ok(());
        }
        let s = &mut self.environments.act46.managers.get_mut(key).unwrap().state;
        let Some(a) = s.areas.get_mut(&index) else {
            return Ok(());
        };
        if !enter {
            a.enemies.remove(&uid);
            return Ok(());
        }
        a.enemies.insert(uid);
        let trap = a.trap;
        let Some(t) = self.act46_unit(trap)? else {
            return Ok(());
        };
        let sp = u.mass_level.floor_int();
        if u.motion == 1 || sp < 1 || t.skill != Skill::Recovering {
            return Ok(());
        }
        BattleHost {
            battle: self,
            key: key.into(),
        }
        .apply_sp(trap, Fp::from_int(sp))?;
        Ok(())
    }
    fn act46_reassign_npc(&mut self, uid: Uid, end: Cell) -> Result<bool, String> {
        let u = uid as usize;
        let old = self.world.mover[u].ok_or("Act46 NPC actual DirectionCursor absent")?;
        let cursor = self.world.native_cursor[u].clone();
        self.environments
            .act46
            .cached_routes
            .insert(uid, (old, cursor.clone()));
        let route = crate::data::Route {
            motion_mode: 0,
            start: end,
            end,
            checkpoints: vec![],
            allow_diagonal: true,
            visit_every_tile_center: false,
            visit_every_node_center: false,
            visit_every_check_point: false,
            spawn_offset: (Fp::ZERO, Fp::ZERO),
            spawn_random_range: (Fp::ZERO, Fp::ZERO),
        };
        let installed = self.route_lifecycle_install(uid, route)?;
        let p = self.native_grid(uid);
        // Route.CheckReachable(GridPosition)8dccf0 reads m_targetNextMap:
        // valid grid AND node.distance>=0 AND actual node.tile nonnull.
        let native = self.plans[installed as usize]
            .as_ref()
            .and_then(|p| p.native.as_ref())
            .ok_or("Act46 runtime Route native target map absent")?;
        let segment = native
            .segments
            .iter()
            .rev()
            .find_map(Option::as_ref)
            .ok_or("Act46 runtime Route targetNextMap absent")?;
        let reachable = self.level.tile(p).is_some()
            && segment
                .map
                .index::<()>(crate::native_path_source::Cell {
                    row: p.row,
                    col: p.col,
                })
                .ok()
                .is_some_and(|i| {
                    segment.map.nodes[i].distance >= 0 && segment.map.nodes[i].tile.is_some()
                });
        if !reachable {
            self.world.mover[u] = Some(old);
            self.world.native_cursor[u] = cursor;
            self.environments.act46.cached_routes.remove(&uid);
            return Ok(false);
        }
        Ok(true)
    }

    /// RuntimeRespawnTimeModifier 719440/719610/7194f0, three source passes.
    /// Result is m_newRespawnTimePeriod; it is not a remaining-time rewrite.
    pub(crate) fn act46_card_period(&self, ti: usize, mut period: Fp) -> Result<Fp, String> {
        self.native_card_runtime_period(ti,period)
    }
    pub(crate) fn act46_card_add_cost_count(&self, ti: usize) -> bool {
        self.cards.get(ti).and_then(|c|c.native).is_some_and(|n|n.add_cost_count)
    }
    pub(crate) fn act46_card_respawn_disabled(&self, ti: usize) -> bool {
        self.cards.get(ti).is_some_and(|c|c.respawn_disabled)
    }
    pub(crate) fn act46_card_timer_stopped(&self, ti: usize) -> bool {
        self.cards.get(ti).is_some_and(|c|c.respawn_timer_stopped)
    }
    pub(crate) fn act46_card_spawned(&mut self, ti: usize, uid: Uid) -> Result<(), String> {
        // One Card.FinishCardBuffsOnSpawned pass for every producer.
        self.native_card_buffs_on_spawned(ti)?;
        self.environments.act46.card_buffs.remove(&ti);
        self.act46_refresh_card_options(ti,uid)
    }
    fn act46_refresh_card_options(&mut self, ti: usize, uid: Uid) -> Result<(), String> {

        let period=self.native_card_period_for(uid,ti)?;
        self.cards.get_mut(ti).ok_or("CardBuff Card slot absent")?.native.as_mut().ok_or("CardBuff Card ctor absent")?.new_respawn_period=period;
        Ok(())
    }
    pub(crate) fn act46_card_misc(&self, ti: usize) -> MiscOptions {
        let mut v = MiscOptions::default();
        for m in self
            .environments
            .act46
            .card_buffs
            .get(&ti)
            .into_iter()
            .flatten()
            .map(|b| &b.misc)
        {
            v.buildable_type |= m.buildable_type;
            v.advanced_mask |= m.advanced_mask;
            v.exclude_no_target |= m.exclude_no_target;
            v.exclude_walk_enemy |= m.exclude_walk_enemy;
            v.allow_walk_enemy_in_host_range |= m.allow_walk_enemy_in_host_range;
            v.check_manually |= m.check_manually;
            v.manually_type |= m.manually_type;
            v.dynamic_mask |= m.dynamic_mask;
            v.ignore_tile_types |= m.ignore_tile_types;
            v.dont_occupy_deploy |= m.dont_occupy_deploy;
            v.dont_occupy_max_deploy |= m.dont_occupy_max_deploy;
            v.ignore_respawning |= m.ignore_respawning;
            v.not_valid_to_build |= m.not_valid_to_build;
        }
        v
    }
    fn act46_create_card_buff(
        &mut self,
        ti: usize,
        owner: Uid,
        bb: &BTreeMap<String, f32>,
    ) -> Result<(), String> {
        let mut modifier=CardBuff::from_blackboard(bb);
        let added=self.add_native_card_buff_by_card(ti,bb,true,crate::native_card_misc::Life::UntilNextSpawn,None,ti)?;
        modifier.native_id=Some(added.id);modifier.cost_id=added.cost_id;
        self.environments.act46.card_buffs.entry(ti).or_default().push(modifier);
        self.act46_refresh_card_options(ti,owner)
    }
    fn act46_rebuild_character(
        &mut self,
        uid: Uid,
        saved: Rebuild,
        bb: &BTreeMap<String, f32>,
    ) -> Result<Option<Uid>, String> {
        let old = self
            .world
            .op
            .get(uid as usize)
            .and_then(Option::as_ref)
            .ok_or("Act46 rebuild Character absent")?
            .clone();
        let ti = old.template as usize;
        // Native Deck.FindCard(cardUid) can be absent (predefined no deck card).
        if ti >= self.cards.len() {
            return Ok(None);
        }
        if self.cards[ti].on_field != Some(uid) && self.ops[ti].level_token_card.is_none() {
            return Ok(None);
        }
        if self.level.tile(saved.destination).is_none() {
            return Err("Act46 MoveLikeRespawnExternal destination Tile missing".into());
        }
        self.squad_deploy_source_check(ti, saved.destination)?;
        self.environments.act46.no_withdraw_cost.insert(uid);
        self.act46_create_card_buff(ti, uid, bb)?;
        // Character.MoveLikeRespawnExternal aa1820 first invokes virtual
        // Withdraw(reason12), then _MoveLikeRespawn aac3d0 creates a NEW entity.
        // Freely=true bypasses cost/available; forceSpawn=true bypasses tile
        // checks, ignoreAdvancedBuildableMask=true is not a guessed build rule.
        let epoch = self.node_refusal_epoch;
        self.finish_unit_code(uid, None, "external_move", 12);
        self.environments.act46.no_withdraw_cost.remove(&uid);
        if self.node_refusal_epoch != epoch {
            return Err("Act46 external move Withdraw dependency refused".into());
        }
        self.cards[ti].last_death_reason = 12;
        let new = self.try_deploy_squad_unit_with_card_draw(
            ti,
            saved.destination,
            old.range_dir,
            0,
            true,
            false,
            false,
        )?;
        if self.node_refusal_epoch != epoch {
            return Err("Act46 external move BuildAt/Card.Draw dependency refused".into());
        }
        if !self.world.alive[new as usize] {
            return Ok(None);
        }
        let u = new as usize;
        let max = self.world.stats[u].max_hp;
        if max <= Fp::ZERO {
            return Err("Act46 new Character HP ratio denominator nonpositive".into());
        }
        let delta = (saved.hp_ratio - self.world.hp[u].div(max)).mul(max);
        // Modifier.NewHp: no damage/heal type, isDamageMissable=false; bit7
        // skips modifier events. It is a raw HP delta, never a Heal packet.
        let next = (self.world.hp[u] + delta).min(max);
        if next <= Fp::ZERO {
            let (hp, consumer) = self.try_set_hp_zero(new, self.world.hp[u], next);
            self.world.hp[u] = hp;
            self.post_hp_zero(new, consumer);
        } else {
            self.world.hp[u] = next;
        }
        let (sp, max_sp, _, _) = self.entity_sp(new);
        let current = if max_sp > 0 {
            sp.div(Fp::from_int(max_sp)).clamp(Fp::ZERO, Fp::ONE)
        } else {
            Fp::ZERO
        };
        let delta = (saved.sp_ratio - current).mul(Fp::from_int(max_sp));
        self.modify_entity_sp(new, delta, false, "external_move_restore");
        if self.node_refusal_epoch != epoch {
            return Err("Act46 external move HP/SP restore dependency refused".into());
        }
        Ok(Some(new))
    }
    fn act46_knock_back(
        &mut self,
        uid: Uid,
        direction: i32,
        force_level: i32,
    ) -> Result<(), String> {
        let u = uid as usize;
        if !self.world.alive.get(u).copied().unwrap_or(false)
            || self.world.abnormal[u] & crate::buff::ABN_UNBALANCE_IMMUNE != 0
        {
            return Ok(());
        }
        let mass = crate::g3f::round_fp_to_i32(self.world.attrs[u].get(Attr::MassLevel));
        let force_table = &self.environments.act46.push_forces;
        if force_table.is_empty() {
            return Err("Act46 BattleFormula.pushForces producer absent".into());
        }
        let index = (self
            .environments
            .act46
            .push_zero_index
            .wrapping_sub(mass as i32)
            .wrapping_add(force_level))
        .clamp(0, force_table.len() as i32 - 1);
        let force = force_table[index as usize];
        if force < 0.00001 {
            return Ok(());
        }
        let direction = crate::facing::Direction::from_native(direction)
            .map_err(|_| "Act46 native direction outside4")?
            .vector();
        // KnockBack abd6f0 calls Rigidbody2D.AddForce thunk186e326f0 in
        // Impulse mode. A native body/scene is required before this call.
        // The source multiplication is direction*force*timeScale*.02.
        // The legacy literal_cc_shift's.5s impulse is not this method.
        Err(format!("Act46 Enemy.KnockBack abd6f0: Rigidbody2D.AddForce(Impulse) engine body/scene source not produced; uid={uid}, dir=({},{}), force={force}; refusing this displacement only",direction.0,direction.1))
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod blackboard_tests {
    use super::*;

    fn live_card() -> (Battle<crate::event::NullSink>, usize, Uid) {
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            crate::event::NullSink,
            false,
        )
        .unwrap();
        while b.live_ops.is_empty() {
            b.tick();
            assert!(b.frame < 100);
        }
        let uid = b.live_ops[0];
        let ti = b.world.op[uid as usize].as_ref().unwrap().template as usize;
        (b, ti, uid)
    }

    #[test]
    fn unit_adapter_reads_allocation_validity_independently_of_init_and_finish() {
        let (mut b, _, uid) = live_card();
        assert!(b.act46_unit(uid).unwrap().unwrap().valid);
        b.world.inited[uid as usize] = false;
        assert!(b.act46_unit(uid).unwrap().unwrap().valid);
        b.world.alive[uid as usize] = false;
        let unit = b.act46_unit(uid).unwrap().unwrap();
        assert!(unit.valid);
        assert!(!unit.alive);
        b.world.bobject_on_recycle(uid).unwrap();
        assert!(!b.act46_unit(uid).unwrap().unwrap().valid);
    }

    #[test]
    fn actual_card_consumes_period_cost_and_flags_then_removes_its_modifier_ids() {
        let (mut b, ti, uid) = live_card();
        let cost = b.card_cost(ti);
        let period = b.native_card_period_for(uid, ti).unwrap();
        let bb = BTreeMap::from([
            ("respawn_time".into(), -0.5_f32),
            ("not_add_respawn_cost_cnt".into(), 1.0_f32),
            ("dont_occupy_max_deploy_cnt".into(), 1.0_f32),
            ("value".into(), -3.0_f32),
        ]);
        b.act46_create_card_buff(ti, uid, &bb).unwrap();
        let native = b.cards[ti].native.unwrap();
        assert_eq!(native.new_respawn_period, period.mul(Fp::from_f32(0.5)));
        assert!(!native.add_cost_count);
        assert!(native.dont_occupy_max_deploy);
        assert_eq!(b.card_cost(ti), (cost - 3).max(0));
        assert!(b.environments.act46.card_buffs[&ti][0].cost_id.is_some());
        b.act46_card_spawned(ti, uid).unwrap();
        let native = b.cards[ti].native.unwrap();
        assert!(native.add_cost_count);
        assert!(!native.dont_occupy_max_deploy);
        assert_eq!(native.new_respawn_period, period);
        assert_eq!(b.card_cost(ti), cost);
    }

    #[test]
    fn native_card_misc_consumer_publishes_real_shared_build_parameters() {
        let (mut b, ti, uid) = live_card();
        let bb = BTreeMap::from([("buildable_type".into(), 1.0_f32)]);
        b.act46_create_card_buff(ti,uid,&bb).unwrap();
        assert_eq!(b.native_card_misc(ti).unwrap().extra_build.buildable_type,1);
        assert!(b.environments.act46.card_buffs.contains_key(&ti));
    }

    #[test]
    fn card_integer_options_keep_single_until_pc_conversion() {
        let b = CardBuff::from_blackboard(&BTreeMap::from([
            ("value".into(), -1e-12_f32),
            ("buildable_type".into(), -0.25_f32),
            ("advanced_buildable_mask".into(), 2147483648.0_f32),
            ("manually_buildable_type".into(), f32::NAN),
            ("dynamic_build_condition_mask".into(), f32::INFINITY),
            ("ignore_buildable_type_tile_types".into(), 1.75_f32),
        ]));
        assert_eq!(b.cost.unwrap().0, -1);
        assert_eq!(b.misc.buildable_type, -1);
        assert_eq!(b.misc.advanced_mask, i32::MIN);
        assert_eq!(b.misc.manually_type, i32::MIN);
        assert_eq!(b.misc.dynamic_mask, i32::MIN);
        assert_eq!(b.misc.ignore_tile_types, 1);
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod graph_registration_tests {
    use super::*;

    #[test]
    fn original_xdmac1_buff_reaches_shared_graph_and_keeps_bound_area_sp() {
        for class in n::NODE_KINDS {
            assert!(crate::nodes::covers(&[(*class).into()]), "{class}");
            assert!(
                crate::component::EXECUTABLE_NODES.contains(class),
                "{class}"
            );
        }
        let source = &crate::predefined_assets::level_cards()["skills"]["sktok_xdmac1"];
        let raw = source["components"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|c| c["fields"]["_buffs"].as_array().into_iter().flatten())
            .find(|b| b["templateKey"] == "trap_xdmac1_s")
            .unwrap();
        let buff = crate::prefab::buff_of(raw);
        let data = crate::c10e_tests::data().unwrap();
        let level = &data.skill_table["sktok_xdmac1"]["levels"][0];
        let mut board = crate::skill::blackboard(&level["blackboard"]);
        // Match SkillData.InitIfNot before the actual Buff factory bind.
        let duration = level["duration"].as_f64().unwrap();
        if duration >= 0.0 {
            board.insert("duration".into(), duration);
        }
        let _strings = crate::component::AbilityBbStr::set(
            level["blackboard"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|row| {
                    Some((
                        row["key"].as_str()?.to_ascii_lowercase(),
                        row["valueStr"].as_str()?.to_owned(),
                    ))
                })
                .collect(),
        );
        let template = crate::prefab::template_info(&buff.template).unwrap();
        assert!(crate::nodes::covers(&template.kinds));
        let bound = crate::component::bind_buff(&buff, &|key| board.get(key).copied(), false, true)
            .unwrap()
            .unwrap();
        let graph = bound
            .graph
            .as_ref()
            .expect("original Act46 gameplay graph compiled");
        assert!(graph.ops(crate::nodes::Ev::BuffStart).is_some());
        assert!(graph.ops(crate::nodes::Ev::BuffFinish).is_some());
        let ops = graph.ops(crate::nodes::Ev::BuffTrigger).unwrap();
        let crate::nodes::Op::Act46(action) = &ops[0] else {
            panic!("original Act46SideAddAreaSP was lost from the real trigger list");
        };
        assert_eq!(action.target_type, "BUFF_OWNER");
        assert!(matches!(&action.kind, ActionKind::AddSp { key, value: 1 } if key == "sp"));
        assert_eq!(action.initial["sp"], board["sp"] as f32);
        assert!(graph.rt_keys.iter().any(|key| key == "sp"));
    }

    #[test]
    fn original_area_fx_actions_are_filtered_in_every_graph_event_list() {
        let template = crate::prefab::template_info("trap_xdice1_s_fx").unwrap();
        assert!(template
            .kinds
            .iter()
            .all(|k| crate::component::is_inert_node(k)));
        assert!(template
            .kinds
            .iter()
            .all(|k| crate::component::EXECUTABLE_NODES.contains(&k.as_str())));
        let graph = crate::nodes::compile(
            "trap_xdice1_s_fx",
            template.body.as_ref().unwrap(),
            &|_| None,
            &|_| None,
        )
        .unwrap();
        assert!(graph.events.is_empty());
    }
}
