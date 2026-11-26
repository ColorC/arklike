//! [STUB DynamicBuffTileModeOneLine] Literal contiguous bridge tiles,
//! ordered construction and exact stored origin on interruption/destruction.
use crate::{
    battle::Battle,
    buff::BuffUid,
    data::Cell,
    enemy_casting_bridge::Plan,
    event::Sink,
    fp::Fp,
    systems::nodes::Ctx,
    world::{Uid, World},
};
impl<S: Sink> Battle<S> {
    fn bridge_buff(&self, owner: Uid, key: &str) -> Option<BuffUid> {
        self.buffs
            .by_owner
            .get(owner as usize)?
            .iter()
            .copied()
            .find(|&id| {
                let b = &self.buffs.insts[id as usize];
                !b.finished && self.buffs.specs[b.spec as usize].key == key
            })
    }
    fn bridge_read(&self, id: BuffUid, key: &str) -> Option<f64> {
        let b = self.buffs.insts.get(id as usize)?;
        let graph = self.buffs.specs[b.spec as usize].graph.as_ref()?;
        let slot = graph
            .rt_keys
            .iter()
            .position(|k| k.eq_ignore_ascii_case(key))?;
        self.rt_bb.get(&id)?.get(slot)?.map(f64::from)
    }
    fn bridge_write(&mut self, id: BuffUid, key: &str, value: f64) -> Result<(), String> {
        let b = self
            .buffs
            .insts
            .get(id as usize)
            .ok_or("bridge buff missing")?;
        let graph = self.buffs.specs[b.spec as usize]
            .graph
            .as_ref()
            .ok_or("bridge buff graph missing")?;
        let slot = graph
            .rt_keys
            .iter()
            .position(|k| k.eq_ignore_ascii_case(key))
            .ok_or_else(|| format!("bridge runtime writer {key} missing"))?;
        self.bb_set(id, slot as u8, value as f32);
        Ok(())
    }
    fn bridge_root(&mut self, cx: &Ctx, role: crate::nodes::Role) -> Option<Cell> {
        self.node_role(cx, role)
            .map(|u| {
                self.world.op[u as usize].as_ref().map_or_else(
                    || {
                        self.world.motion[u as usize]
                            .current_tile
                            .unwrap_or_else(|| World::cell_of(self.world.pos[u as usize]))
                    },
                    |o| o.tile,
                )
            })
            .or(cx.tile)
    }
    fn bridge_direction(
        &self,
        cell: Cell,
        fallback: &str,
        current: bool,
    ) -> Result<String, String> {
        if current {
            if let Some((_, n, text)) = self.level.tile(cell).and_then(|t| {
                t.blackboard
                    .iter()
                    .find(|e| e.0.eq_ignore_ascii_case("direction"))
            }) {
                if let Some(s) = text.as_ref().filter(|s| !s.is_empty()) {
                    return Ok(s.to_ascii_uppercase());
                }
                return match *n as i32 {
                    0 => Ok("UP".into()),
                    1 => Ok("RIGHT".into()),
                    2 => Ok("DOWN".into()),
                    3 => Ok("LEFT".into()),
                    _ => Err("bridge tile direction invalid".into()),
                };
            }
        }
        // The serialized direction supplies the default when this level
        // does not override the DirectionTile's direction blackboard.
        Ok(fallback.to_string())
    }
    fn bridge_line(&self, root: Cell, direction: &str, except: bool) -> Result<Vec<Cell>, String> {
        let (dr, dc) = match direction {
            "UP" => (1, 0),
            "RIGHT" => (0, 1),
            "DOWN" => (-1, 0),
            "LEFT" => (0, -1),
            _ => return Err("bridge direction string invalid".into()),
        };
        let mut out = Vec::new();
        let mut cell = root;
        if except {
            cell = Cell {
                row: cell.row + dr,
                col: cell.col + dc,
            };
        }
        for _ in 0..(self.level.width + self.level.height).max(0) {
            if self.level.tile(cell).is_none() {
                break;
            }
            let index = (cell.row * self.level.width + cell.col) as usize;
            if self
                .tile_plans
                .get(index)
                .and_then(Option::as_ref)
                .and_then(|p| p.dynamic.as_ref())
                .is_none()
            {
                break;
            }
            out.push(cell);
            cell = Cell {
                row: cell.row + dr,
                col: cell.col + dc,
            };
        }
        Ok(out)
    }
    pub(crate) fn refresh_casting_tile_routes(&mut self) -> Result<(), String> {
        // [STUB RewriteDynamicBuffTileOptionsOneLine] Obstacle changes
        // rebuild the existing native path fields. Live cursors keep their
        // checkpoint and position, then query the replacement path fields.
        let opts = crate::route::CompileOpts {
            teleport: true,
            hole_route: true,
            native_route: true,
            native_flying: true,
            native_no_grid: true,
            native_checkpoint: true,
            native_appear_turns: true,
            native_final_distance: true,
            native_tile_cost: true,
            native_tile_obstacle: true,
        };
        for i in 0..self.plans.len().min(self.level.routes.len()) {
            if self.plans[i].is_some() {
                if let Some(route) = self.level.routes[i].as_ref() {
                    self.plans[i] = Some(crate::route::compile_with(&self.level, route, opts)?);
                }
            }
        }
        Ok(())
    }
    fn bridge_execute(&mut self, cx: &Ctx, p: &Plan) -> Result<bool, String> {
        let a = &p.args;
        let role = |field: &str| p.roles.get(field).copied().ok_or_else(||format!("bridge role {field} missing"));
        let string = |field: &str| a[field].as_str().unwrap_or("");
        let source = role("_sourceType").unwrap_or(crate::nodes::Role::BuffOwner);
        let owner = self
            .node_role(cx, source)
            .or_else(|| cx.buff.map(|id| self.buffs.insts[id as usize].owner));
        match p.class.as_str() {
            "FilterByGlobalBlackboard"=>{
                // [STUB FilterByGlobalBlackboard] Absent battle counters start
                // at zero; existing nonnumeric values are rejected.
                let key=(string("_channel").to_ascii_uppercase(),string("_blackboardKey").to_ascii_lowercase());
                let value=match self.enemy_casting_bridge.global.get(&key){None=>Fp::ZERO,Some(crate::enemy_casting_bridge::GlobalValue::Number(v))=>*v,_=>return Err("global counter is a string".into())};
                let cmp=match string("_condType"){"LT"=>crate::nodes::Cmp::Lt,"LE"=>crate::nodes::Cmp::Le,"GT"=>crate::nodes::Cmp::Gt,"GE"=>crate::nodes::Cmp::Ge,"EQ"=>crate::nodes::Cmp::Eq,_=>return Err("global comparison missing".into())};
                Ok(cmp.test_source(value,Fp::from_data(a["_valueToCompare"].as_f64().ok_or("global compare value missing")?),true))
            },
            "AddGlobalBlackboard"=>{
                use crate::enemy_casting_bridge::GlobalValue;
                let key=(string("_channel").to_ascii_uppercase(),string("_blackboardKey").to_ascii_lowercase());
                let value=if a["_addString"]==true {
                    // [STUB AddGlobalBlackboard] UID writers use the ordinary
                    // live Buff string board and the existing global channel.
                    let value=if let Some(key)=a["_valueBlackboardKey"].as_str().filter(|s|!s.is_empty()) {
                        cx.buff.and_then(|id|self.rt_strings.get(&id)).and_then(|bb|bb.get(&key.to_ascii_lowercase()))
                            .cloned().ok_or("global string input missing")?
                    }else{a["_valueStr"].as_str().ok_or("global string value missing")?.into()};
                    GlobalValue::Text(value)
                }else{
                    let value=if let Some(key)=a["_valueBlackboardKey"].as_str().filter(|s|!s.is_empty()) {
                        cx.buff.and_then(|id|self.bridge_read(id,key)).or_else(||p.values.get(&key.to_ascii_lowercase()).copied())
                    }else{a["_value"].as_f64()}.filter(|v|v.is_finite()).ok_or("global numeric value missing")?;
                    GlobalValue::Number(Fp::from_data(value))
                };
                // [STUB AddGlobalBlackboard] The final-phase marker adds a
                // named entry to its authored channel. 假设： _overwrite=false
                // preserves an existing entry; it does not add a numeric delta.
                if a["_overwrite"]==true||!self.enemy_casting_bridge.global.contains_key(&key){self.enemy_casting_bridge.global.insert(key,value);}
                Ok(true)
            },
            "AssignRootTileToBB" => {
                let Some(root) = self.bridge_root(cx, role("_targetType")?) else {
                    return Ok(false);
                };
                let id = cx.buff.ok_or("bridge assign root outside buff")?;
                self.enemy_casting_bridge.roots.insert(id, root);
                self.bridge_write(id, string("_colKey"), root.col as f64)?;
                self.bridge_write(id, string("_rowKey"), root.row as f64)?;
                Ok(true)
            }
            "CheckCurrentTileKey" => {
                let Some(root) = self.bridge_root(cx, role("_targetType")?) else {
                    return Ok(false);
                };
                let found = self.level.tile(root).is_some_and(|t| {
                    a["_tileKey"]
                        .as_array()
                        .is_some_and(|ks| ks.iter().any(|k| k.as_str() == Some(&t.key)))
                });
                Ok(found != (a["_isExclude"] == true))
            }
            "CheckDistanceToTileCenter" => {
                let Some(u) = self.node_role(cx, role("_targetType")?) else {
                    return Ok(false);
                };
                let Some(root) = self.bridge_root(cx, role("_targetType")?) else {
                    return Ok(false);
                };
                let pos = self.world.pos[u as usize];
                let x = Fp::from_int(root.col as i64);
                let y = Fp::from_int(root.row as i64);
                let distance = Fp::from_data(
                    a["_distance"]
                        .as_f64()
                        .ok_or("bridge center distance missing")?,
                );
                let delta = (pos.0 - x).mul(pos.0 - x) + (pos.1 - y).mul(pos.1 - y);
                Ok(match string("_condType") {
                    "LE" => delta <= distance.mul(distance),
                    "LT" => delta < distance.mul(distance),
                    "GE" => delta >= distance.mul(distance),
                    "GT" => delta > distance.mul(distance),
                    _ => return Err("bridge center distance comparison".into()),
                })
            }
            "CheckDynamicBuffTileModeInEnum" => {
                let Some(root) = self.bridge_root(cx, crate::nodes::Role::BuffOwner) else {
                    return Ok(false);
                };
                let mode = self
                    .tile_plans
                    .get((root.row * self.level.width + root.col) as usize)
                    .and_then(Option::as_ref)
                    .and_then(|p| p.dynamic.as_ref())
                    .map(|d| d.mode as i64);
                let yes = mode.is_some_and(|m| {
                    a["_modes"]
                        .as_array()
                        .is_some_and(|xs| xs.iter().any(|x| x.as_i64() == Some(m)))
                });
                Ok(yes != (a["_exclude"] == true))
            }
            "CheckMotionMode" => {
                let Some(u) = self.node_role(cx, role("_targetType")?) else {
                    return Ok(false);
                };
                Ok(self.changeable_motion_mode(u)
                    == match string("_mode") {
                        "WALK" => 0,
                        "FLY" => 1,
                        _ => return Err("bridge motion mode unsupported".into()),
                    })
            }
            "EnemyFallDown" => {
                let Some(u) = self.node_role(cx, role("_target")?) else {
                    return Ok(false);
                };
                if !self.world.alive[u as usize]
                    || self.world.enemy[u as usize].is_none()
                    || self.changeable_motion_mode(u) != 0
                {
                    return Ok(false);
                };
                if a["_exceptDisappearedEnemy"] == true && self.world.disappeared[u as usize] {
                    return Ok(false);
                };
                // [STUB ON_BEFORE_FALLDOWN] Forced fall uses the same owner callback.
                self.route_lifecycle_before_fall(u);
                if !self.world.alive[u as usize] {return Ok(true);}
                self.fell += 1;
                self.finish_unit(u, None, "fall_down");
                Ok(true)
            }
            "DynamicChangeUnitShadow" => Ok(true), // shadow visibility is presentation only; falling/HP logic stays above.
            "CheckDynamicBuffTileModeOneLine"
            | "SwitchDynamicBuffTileModeOneLine"
            | "RewriteDynamicBuffTileOptionsOneLine" => {
                let Some(o) = owner else { return Ok(false) };
                let storage = if !string("_buffKey").is_empty() {
                    self.bridge_buff(o, string("_buffKey"))
                } else {
                    cx.buff
                };
                let root = if a["_useLocationFromBBAsCurrentTile"] == true {
                    storage
                        .and_then(|b| self.enemy_casting_bridge.roots.get(&b).copied())
                        .ok_or("bridge stored root missing")?
                } else {
                    let Some(root) = self.bridge_root(cx, source) else {
                        return Ok(false);
                    };
                    root
                };
                let dir = self.bridge_direction(
                    root,
                    string("_direction"),
                    a["_useCurrentTileDirection"] == true,
                )?;
                if p.class == "CheckDynamicBuffTileModeOneLine"
                    && a["_dontCheckButRecordDirectionToBb"] == true
                {
                    let id = cx.buff.ok_or("bridge direction recorder outside buff")?;
                    self.enemy_casting_bridge
                        .strings
                        .insert((id, string("_blackBoardKey").into()), dir);
                    return Ok(true);
                }
                let cells = self.bridge_line(root, &dir, a["_exceptCurrentTile"] == true)?;
                if p.class == "CheckDynamicBuffTileModeOneLine" {
                    let expected = a["_modeIndex"]
                        .as_i64()
                        .ok_or("bridge expected mode missing")?;
                    return Ok(!cells.is_empty()
                        && cells.iter().all(|c| {
                            self.tile_plans[(c.row * self.level.width + c.col) as usize]
                                .as_ref()
                                .unwrap()
                                .dynamic
                                .as_ref()
                                .unwrap()
                                .mode as i64
                                == expected
                        }));
                }
                if a["_dontSwitchModeOnlyAssignTileCntToAbilityBb"] == true {
                    self.enemy_casting_bridge.ability.insert(
                        (
                            o,
                            string("_abilityName").into(),
                            string("_blackboardKey").to_ascii_lowercase(),
                        ),
                        cells.len() as f64,
                    );
                    return Ok(!cells.is_empty());
                }
                if cells.is_empty() {
                    return Ok(false);
                };
                if p.class == "RewriteDynamicBuffTileOptionsOneLine" {
                    if a["_keepCurrentObstacleLike"] != true {
                        for c in &cells {
                            let i = (c.row * self.level.width + c.col) as usize;
                            let tile = &mut self.level.tiles[i];
                            let state = tile
                                .native_options
                                .as_mut()
                                .ok_or("bridge Tile.Options missing")?;
                            state.obstacle_like = a["_isObstacleLike"] == true;
                            if let Some(maps) = self.native_passability.as_mut() {
                                maps.update(*c, tile.passable_mask as i32)?;
                            }
                        }
                        self.refresh_casting_tile_routes()?;
                    }
                    return Ok(true);
                }
                let selected = if a["_switchOneTileEachTime"] == true {
                    let index = storage
                        .and_then(|b| self.bridge_read(b, string("_tileIndexKey")))
                        .ok_or("bridge switch index missing")?;
                    if index.fract() != 0. || index < 1. {
                        return Err("bridge switch index must be positive integer".into());
                    };
                    let i = index as usize - 1;
                    if i >= cells.len() {
                        return Ok(false);
                    };
                    vec![(i, cells[i])]
                } else {
                    cells.iter().copied().enumerate().collect()
                };
                let mode = a["_modeIndex"]
                    .as_i64()
                    .ok_or("bridge switch mode missing")? as i32;
                for (i, c) in selected {
                    let next = mode
                        + if i + 1 == cells.len() {
                            a["_modeIndexDeltaWhenFinalTile"].as_i64().unwrap_or(0) as i32
                        } else {
                            0
                        };
                    self.switch_tile_mode(c, next)?;
                }
                Ok(true)
            }
            "IsBlackboardEqualWithString" => {
                let Some(o) = owner else { return Ok(false) };
                let Some(b) = self.bridge_buff(o, string("_buffKey")) else {
                    return Ok(false);
                };
                Ok(self
                    .enemy_casting_bridge
                    .strings
                    .get(&(b, string("_var").into()))
                    .is_some_and(|s| s == string("_compareValue")))
            }
            "AddBuffBlackboard" => {
                let Some(o) = self.node_role(cx, role("_targetType")?) else {
                    return Ok(false);
                };
                let required_source=(a["_checkBuffSource"]==true).then(||cx.buff.and_then(|b|self.buffs.insts[b as usize].source).or(cx.source));
                let target=self.buffs.by_owner.get(o as usize).into_iter().flatten().copied().find(|&id|{
                    let buff=self.buffs.insts[id as usize];!buff.finished&&self.buffs.specs[buff.spec as usize].key==string("_buffKey")
                        &&required_source.is_none_or(|source|buff.source==source)
                });
                let Some(b) = target else {
                    return Ok(false);
                };
                // [STUB AddBuffBlackboard] Addition/max flags choose the
                // actual current or target Buff blackboard. The serialized
                // _addition is the source default; a missing destination
                // accumulator starts at numeric zero, like BlackboardAdd.
                let read=|uid:BuffUid,key:&str|self.bridge_read(uid,key)
                    .or_else(||self.rt_numbers.get(&uid).and_then(|v|v.get(&key.to_ascii_lowercase())).copied().map(f64::from));
                let delta_source=if a["_useCurBuffBBWhenDoAddition"]==true{cx.buff.ok_or("AddBuffBlackboard current Buff missing")?}else{b};
                let delta=read(delta_source,string("_additionKey"))
                    .or_else(||(cx.buff==Some(delta_source)).then(||p.values.get(&string("_additionKey").to_ascii_lowercase()).copied()).flatten())
                    .or_else(||a["_addition"].as_f64())
                    .ok_or("bridge buff addition missing")?;
                let old=read(b,string("_blackboardKey")).unwrap_or(0.);
                let mut value=old+if a["_isMinus"]==true{-delta}else{delta};
                if !string("_maxValueKey").is_empty(){
                    let max_source=if a["_useCurBuffBBWhenCheckMaxValue"]==true{cx.buff.ok_or("AddBuffBlackboard current max Buff missing")?}else{b};
                    if let Some(max)=read(max_source,string("_maxValueKey")).or_else(||(cx.buff==Some(max_source)).then(||p.values.get(&string("_maxValueKey").to_ascii_lowercase()).copied()).flatten()){value=value.min(max);}
                }
                self.bridge_write(
                    b,
                    string("_blackboardKey"),
                    value,
                )?;
                Ok(true)
            }
            "CalculateBlackboardValueViaParams"
            | "AddAbilityBlackboard"
            | "ModifyAbilityAttackTime" => {
                let ability_owner = if p.class=="AddAbilityBlackboard" {
                    self.node_role(cx,role("_abilityOwnerType")?)
                } else { owner };
                let Some(o) = ability_owner else { return Ok(false) };
                let name = string("_abilityName").to_string();
                let read = |battle: &Self, key: &str| {
                    battle
                        .enemy_casting_bridge
                        .ability
                        .get(&(o, name.clone(), key.to_ascii_lowercase()))
                        .copied()
                        .or_else(|| p.values.get(&key.to_ascii_lowercase()).copied())
                };
                if p.class == "ModifyAbilityAttackTime" {
                    let key = string("_bbKey");
                    let value = if key.is_empty() {
                        a["_value"].as_f64()
                    } else {
                        read(self, key)
                    }
                    .ok_or("bridge ability duration missing")?;
                    self.enemy_casting_bridge
                        .durations
                        .insert((o, name), Fp::from_data(value).max(Fp::ZERO));
                    return Ok(true);
                }
                let (key, value) = if p.class == "AddAbilityBlackboard" {
                    let key = string("_blackboardKeys");
                    // [STUB AddAbilityBlackboard] The operand is this Buff's
                    // live board when authored; the output uses the selected ability owner.
                    let input=string("_addBlackboardKey");
                    let add = if a["_fromOwnerBlackBoard"]==true {
                        cx.buff.and_then(|id|self.bridge_read(id,input))
                            .or_else(||p.values.get(&input.to_ascii_lowercase()).copied())
                    }else{read(self,input)}.ok_or("bridge ability add operand missing")?;
                    let old = if a["_overwrite"] == true {
                        0.
                    } else {
                        read(self, key).ok_or("bridge ability output missing")?
                    };
                    (key, old + if a["_isMinus"] == true { -add } else { add })
                } else {
                    let mut value = read(self, string("_inputKey"))
                        .ok_or("bridge ability calculation input missing")?;
                    for (field, op) in [
                        ("_multiplyParamKey", 0),
                        ("_dividedParamKey", 1),
                        ("_addParamKey", 2),
                        ("_minusParamKey", 3),
                        ("_minValueKey", 4),
                        ("_maxValueKey", 5),
                    ] {
                        if !string(field).is_empty() {
                            let n = read(self, string(field))
                                .ok_or("bridge ability calculation operand missing")?;
                            value = match op {
                                0 => value * n,
                                1 if n != 0. => value / n,
                                1 => return Err("bridge division by zero".into()),
                                2 => value + n,
                                3 => value - n,
                                4 => value.max(n),
                                _ => value.min(n),
                            };
                        }
                    }
                    if a["_finalAbs"] == true {
                        value = value.abs();
                    }
                    if a["_finalCeil"] == true {
                        value = value.ceil();
                    }
                    if a["_finalFloor"] == true {
                        value = value.floor();
                    }
                    if a["_finalRound"] == true {
                        value = value.round();
                    }
                    (string("_outputKey"), value)
                };
                self.enemy_casting_bridge
                    .ability
                    .insert((o, name, key.to_ascii_lowercase()), value);
                Ok(true)
            }
            "TriggerEnemySkill" => {
                let Some(o) = self.node_role(cx, role("_ownerType")?) else {
                    return Ok(false);
                };
                let Some(component) = self.comp_enemy_skill(o, string("_skillName")) else {
                    return Ok(false);
                };
                let Some(e) = self.world.enemy[o as usize] else {
                    return Ok(false);
                };
                let path = self.level.enemies[e.template as usize].comp.abilities[component]
                    .path
                    .clone();
                let Some(i)=self.level.enemies[e.template as usize].skills.iter().position(|s|matches!(s,crate::enemy_skill::EnemySkillImpl::CastingBuff{plan} if plan.path==path))else{return Ok(false)};
                let crate::enemy_skill::EnemySkillImpl::CastingBuff { plan } =
                    self.level.enemies[e.template as usize].skills[i].clone()
                else {
                    return Err("checked skill trigger requires ordinary casting host".into());
                };
                if a["_checkSkillActive"] == true && !plan.enabled {
                    return Ok(false);
                };
                if a["_checkSkillReady"] == true
                    && (self.enemy_casting_held.casts.contains_key(&(o, i))
                        || self.world.enemy_skill_cd[o as usize].get(i).is_some_and(
                            |(left, count)| {
                                *left > Fp::ZERO
                                    || (plan.max_trigger >= 0 && *count >= plan.max_trigger as u32)
                            },
                        ))
                {
                    return Ok(false);
                };
                let target = self.node_role(cx, role("_targetType")?);
                if target.is_none() && a["_tryCastDirectlyWhenNoTarget"] != true {
                    return Ok(false);
                };
                let started = self.casting_start(o, i, target);
                if started {
                    if self.world.enemy_skill_cd[o as usize].len() <= i {
                        self.world.enemy_skill_cd[o as usize].resize(i + 1, (Fp::ZERO, 0));
                    }
                    let count = self.world.enemy_skill_cd[o as usize][i].1;
                    self.world.enemy_skill_cd[o as usize][i] = (plan.cooldown, count + 1);
                }
                Ok(started)
            }
            _ => Err(format!("unhandled bridge node {}", p.class)),
        }
    }
    pub(crate) fn run_casting_bridge_op(&mut self, cx: &Ctx, p: &Plan) -> bool {
        match self.bridge_execute(cx, p) {
            Ok(v) => v,
            Err(e) => {
                self.refuse(
                    crate::backend::Mech::Component,
                    format!("[STUB bridge] {e}"),
                );
                false
            }
        }
    }
    pub(crate) fn bridge_cast_duration(&self, owner: Uid, path: &str) -> Option<Fp> {
        self.enemy_casting_bridge
            .durations
            .get(&(owner, path.rsplit('/').next()?.into()))
            .copied()
    }
    pub(crate) fn bridge_ability_interrupted(&mut self, owner: Uid) {
        self.run_owner_event(owner, crate::nodes::Ev::AbilityInterrupted, None);
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        buff::SourceKind,
        event::{NullSink, Side},
    };
    #[test]
    // TEXT AddBuffBlackboard negative_existing_time "消失前记录已飞行时间": writes use the selected live Buff, initialize the actual accumulator, respect source filtering and clamp with the selected live maximum.
    fn buff_addition_uses_live_selected_boards_and_initializes_its_destination(){
        use crate::{buff::BuffSpec,nodes::{Graph,RtInit}};
        let (mut b,owner)=field();
        let attrs=b.world.attrs[owner as usize];let foreign=b.world.spawn(Side::Enemy,1,(Fp::ONE,Fp::ONE),attrs);b.buffs.ensure_owner(foreign);
        let mut make=|key:&str,values:[Option<f32>;3],source:Uid|{
            let mut spec=BuffSpec::simple(key,SourceKind::EnemyTalent,None,vec![]);spec.override_key.clear();
            spec.graph=Some(std::sync::Arc::new(Graph{rt_keys:vec!["sum".into(),"delta".into(),"cap".into()],rt:values.into_iter().map(|init|RtInit{init,own:true}).collect(),..Default::default()}));
            let spec=b.buffs.register(spec);b.add_buff(spec,owner,Some(source)).unwrap()
        };
        let wrong=make("add_target",[None,Some(99.),Some(100.)],foreign);
        let target=make("add_target",[None,Some(2.),Some(9.)],owner);
        let current=make("add_current",[None,Some(5.),Some(8.)],owner);
        let cx=Ctx{buff:Some(current),source:Some(owner),target:Some(owner),..Default::default()};
        let mut raw=serde_json::json!({"_targetType":"BUFF_OWNER","_buffKey":"add_target","_blackboardKey":"sum","_addition":0.,"_additionKey":"delta","_maxValueKey":"cap","_useCurBuffBBWhenDoAddition":false,"_useCurBuffBBWhenCheckMaxValue":false,"_checkBuffSource":true,"_isMinus":false});
        let plan=crate::enemy_casting_bridge::compile("AddBuffBlackboard",&raw,&|_|None).unwrap();
        assert!(b.run_casting_bridge_op(&cx,&plan));assert_eq!(b.rt_bb[&target][0],Some(2.));assert_eq!(b.rt_bb[&wrong][0],None);
        raw["_useCurBuffBBWhenDoAddition"]=true.into();raw["_useCurBuffBBWhenCheckMaxValue"]=true.into();
        let plan=crate::enemy_casting_bridge::compile("AddBuffBlackboard",&raw,&|_|None).unwrap();
        assert!(b.run_casting_bridge_op(&cx,&plan));assert_eq!(b.rt_bb[&target][0],Some(7.));
        assert!(b.run_casting_bridge_op(&cx,&plan));assert_eq!(b.rt_bb[&target][0],Some(8.));
        raw["_isMinus"]=true.into();let plan=crate::enemy_casting_bridge::compile("AddBuffBlackboard",&raw,&|_|None).unwrap();
        assert!(b.run_casting_bridge_op(&cx,&plan));assert_eq!(b.rt_bb[&target][0],Some(3.));
    }
    #[test]
    // TEXT enemy_2092_skzamy AmiyDoom.enemy_skzamy_dead "最终阶段结束": the original start callback writes1 to the ENEMY global channel, preserves it without overwrite, and supports explicit replacement.
    fn final_phase_marker_writes_the_actual_global_channel() {
        use crate::enemy_casting_bridge::GlobalValue;
        let (mut b,owner)=field();
        let body=crate::prefab::template_info("enemy_amiy[mark_dead]").unwrap().body.as_ref().unwrap();
        let graph=crate::nodes::with_owner_side(true,||crate::nodes::compile("enemy_amiy[mark_dead]",body,&|_|None,&|_|None)).unwrap();
        let mut spec=crate::buff::BuffSpec::simple("doom_global_text",crate::buff::SourceKind::EnemyTalent,None,vec![]);
        spec.graph=Some(std::sync::Arc::new(graph));let spec=b.buffs.register(spec);b.add_buff(spec,owner,Some(owner));
        let key=("ENEMY".into(),"enemy_skzamy_dead".into());
        assert_eq!(b.enemy_casting_bridge.global.get(&key),Some(&GlobalValue::Number(Fp::ONE)));
        assert!(!b.enemy_casting_bridge.global.contains_key(&("CHARACTER".into(),"enemy_skzamy_dead".into())));
        let mut raw=body["eventToActions"]["ON_BUFF_START"][0].clone();raw["_value"]=serde_json::json!(2.);
        let plan=crate::enemy_casting_bridge::compile("AddGlobalBlackboard",&raw,&|_|None).unwrap();
        assert!(b.run_casting_bridge_op(&Ctx::default(),&plan));
        assert_eq!(b.enemy_casting_bridge.global.get(&key),Some(&GlobalValue::Number(Fp::ONE)));
        raw["_overwrite"]=true.into();let plan=crate::enemy_casting_bridge::compile("AddGlobalBlackboard",&raw,&|_|None).unwrap();
        assert!(b.run_casting_bridge_op(&Ctx::default(),&plan));
        assert_eq!(b.enemy_casting_bridge.global.get(&key),Some(&GlobalValue::Number(Fp::from_int(2))));
        raw["_valueBlackboardKey"]="missing_input".into();
        assert!(crate::enemy_casting_bridge::compile("AddGlobalBlackboard",&raw,&|_|None).is_err());
    }
    fn field() -> (Battle<NullSink>, Uid) {
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            NullSink,
            false,
        )
        .unwrap();
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(1000);
        let u = b
            .world
            .spawn(Side::Enemy, 1, (Fp::ONE, Fp::ONE), AttrSet::new(raw));
        b.buffs.ensure_owner(u);
        b.world.motion[u as usize].current_tile = Some(Cell { row: 1, col: 1 });
        let root = &mut b.level.tiles[(b.level.width + 1) as usize];
        root.blackboard
            .push(("direction".into(), 1., Some("RIGHT".into())));
        for col in [2, 3] {
            let i = (b.level.width + col) as usize;
            b.tile_plans[i] = Some(crate::tiles::TilePlan {
                dynamic: Some(crate::tiles_dynamic::DynamicPlan {
                    mode: 0,
                    initial_mode: 0,
                    fixed: false,
                    apply_enemy_on_switch: true,
                    modes: vec![crate::tiles::TilePlan::default(); 17],
                }),
                ..Default::default()
            });
        }
        b.tile_plans[(b.level.width + 4) as usize] = None;
        (b, u)
    }
    fn add_original(b: &mut Battle<NullSink>, owner: Uid, key: &str) -> BuffUid {
        let pb = crate::prefab::PrefabBuff {
            key: key.into(),
            template: key.into(),
            life_type: 2,
            max_stack: 1,
            max_valid_stack: -1,
            override_on_event_priority: Some(false),
            ..Default::default()
        };
        let cb = crate::component::bind_buff(
            &pb,
            &|k| match k {
                "time_each_tile" => Some(2.),
                "extra_skill_time" => Some(1.),
                "interval" => Some(2.),
                _ => None,
            },
            true,
            true,
        )
        .unwrap()
        .unwrap();
        let spec =
            crate::systems::components::spec_of(&cb, SourceKind::EnemyTalent, &mut b.programs);
        let sid = b.buffs.register(spec);
        b.add_buff(sid, owner, Some(owner)).unwrap()
    }
    #[test]
    // TEXT enemy_10042_prtrop BuildBridge "在流沙上搭建绳桥": original stored tile/direction, per-cell build modes, duration and finish/interrupt restore the same cells.
    fn original_bridge_graphs_build_the_ordered_line_and_destroy_from_the_stored_origin() {
        let (mut b, u) = field();
        let epoch = b.node_refusal_epoch;
        let storage = add_original(&mut b, u, "prtrop_s[tile_storage]");
        assert_eq!(
            b.enemy_casting_bridge.roots[&storage],
            Cell { row: 1, col: 1 }
        );
        assert_eq!(b.bridge_read(storage, "switch_tile_index"), Some(1.));
        let cooldown = add_original(&mut b, u, "prtrop_m0_s1[cooldown]");
        assert_eq!(
            b.bridge_cast_duration(u, "x/Building"),
            Some(Fp::from_int(5))
        );
        // TEXT ModifyAbilityAttackTime.skill_time "搭建绳桥": the same
        // compiled original graph counts the actual line each time, using
        // 2 seconds per sand tile plus the authored extra 1 second.
        let third = (b.level.width + 4) as usize;
        b.tile_plans[third] = b.tile_plans[(b.level.width + 3) as usize].clone();
        b.tile_plans[(b.level.width + 5) as usize] = None;
        b.run_buff_graph(cooldown, crate::nodes::Ev::BuffStart);
        assert_eq!(
            b.bridge_cast_duration(u, "x/Building"),
            Some(Fp::from_int(7))
        );
        b.tile_plans[third] = None;
        b.run_buff_graph(cooldown, crate::nodes::Ev::BuffStart);
        assert_eq!(
            b.bridge_cast_duration(u, "x/Building"),
            Some(Fp::from_int(5))
        );
        let build = add_original(&mut b, u, "prtrop_s[build_one_bridge]");
        b.run_buff_graph(build, crate::nodes::Ev::BuffTrigger);
        let mode = |b: &Battle<NullSink>, col: i32| {
            b.tile_plans[(b.level.width + col) as usize]
                .as_ref()
                .unwrap()
                .dynamic
                .as_ref()
                .unwrap()
                .mode
        };
        assert_eq!((mode(&b, 2), mode(&b, 3)), (2, 0));
        assert_eq!(b.bridge_read(storage, "switch_tile_index"), Some(2.));
        b.run_buff_graph(build, crate::nodes::Ev::BuffTrigger);
        assert_eq!((mode(&b, 2), mode(&b, 3)), (2, 10));
        let _ = add_original(&mut b, u, "prtrop_s[finish_bridge]");
        assert_eq!((mode(&b, 2), mode(&b, 3)), (6, 14));
        for col in [2, 3] {
            assert!(
                !b.level.tiles[(b.level.width + col) as usize]
                    .native_options
                    .unwrap()
                    .obstacle_like
            );
        }
        let _guard = add_original(&mut b, u, "prtrop_s[destroy_bridge_interrupt]");
        b.world.pos[u as usize] = (Fp::from_int(5), Fp::ONE);
        b.world.motion[u as usize].current_tile = Some(Cell { row: 1, col: 5 });
        b.bridge_ability_interrupted(u);
        assert_eq!((mode(&b, 2), mode(&b, 3)), (0, 0));
        for col in [2, 3] {
            assert!(
                b.level.tiles[(b.level.width + col) as usize]
                    .native_options
                    .unwrap()
                    .obstacle_like
            );
        }
        assert!(b.buffs.insts[storage as usize].finished);
        assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
    }
    #[test]
    // TEXT DynamicBuffTileModeOneLine "搭建绳桥" stops at the first non-dynamic cell and does not switch disconnected sand.
    fn one_line_does_not_jump_a_gap_or_invent_targets() {
        let (mut b, u) = field();
        b.tile_plans[(b.level.width + 2) as usize] = None;
        let node=crate::enemy_casting_bridge::compile("SwitchDynamicBuffTileModeOneLine",&serde_json::json!({"_sourceType":"TARGET","_direction":"RIGHT","_useCurrentTileDirection":true,"_modeIndex":5,"_exceptCurrentTile":true}),&|_|None).unwrap();
        assert!(!b.run_casting_bridge_op(
            &Ctx {
                target: Some(u),
                ..Default::default()
            },
            &node
        ));
        assert_eq!(
            b.tile_plans[(b.level.width + 3) as usize]
                .as_ref()
                .unwrap()
                .dynamic
                .as_ref()
                .unwrap()
                .mode,
            0
        );
    }
    #[test]
    // TEXT enemy_10042_prtrop BuildBridge.bridge_duration "可以搭建并维持悬索桥": the original EnemySkill row owns all four real child casts and their original Buff lifecycles.
    fn original_skill_row_keeps_bridge_lifetime_and_normal_child_chain() {
        let data = crate::c10e_tests::data().unwrap();
        let json: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(data.root.join("levels/enemydata/enemy_database.json"))
                .unwrap(),
        )
        .unwrap();
        let row = json["enemies"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["key"] == "enemy_10042_prtrop")
            .unwrap()["value"][0]["enemyData"]["skills"][0]
            .clone();
        let mut t = crate::data::Level::load(&data, &crate::c13_tests::basic())
            .unwrap()
            .enemies
            .remove(0);
        t.prefab = "enemy_10042_prtrop".into();
        t.skills_raw = vec![row.clone()];
        t.talent_bb.clear();
        let object = &crate::enemy_skill_objects::catalog().enemies[&t.prefab][0];
        let plan = crate::enemy_casting_buff::compile_skill(&t, &row, object).unwrap();
        assert_eq!(plan.children.len(), 4);
        let mut modes=Vec::new();crate::enemy_casting_buff::target_modes(&plan,&mut modes);
        // The original unit has only Default (index 0). Its switch template
        // defaults to 0; the unrelated inline key "1" is not a mode override.
        assert!(modes.contains(&0),"the completed-bridge buff restores the actual default mode");
        let maintain = plan
            .children
            .iter()
            .find(|c| c.path.ends_with("/MaintainBridge"))
            .unwrap();
        assert_eq!(maintain.duration, Fp::from_int(150));
        assert!(
            maintain
                .during
                .iter()
                .flat_map(|d| &d.buffs)
                .any(|b| b.key == "prtrop_s[destroy_bridge]")
        );
        let building = plan
            .children
            .iter()
            .find(|c| c.path.ends_with("/Building"))
            .unwrap();
        assert!(
            building
                .during
                .iter()
                .flat_map(|d| &d.buffs)
                .any(|b| b.key == "prtrop_s[destroy_bridge_interrupt]")
        );
    }
    #[test]
    // TEXT enemy_crvln_p[hit] crvln_hit "处于摄影区域内攻击变为二连击": hit counters use the same global channel for writes and conditional reads.
    fn global_hit_filter_reads_real_counter_and_channel(){
        let(mut b,owner)=field();let cx=Ctx{source:Some(owner),target:Some(owner),..Default::default()};
        let raw=serde_json::json!({"_blackboardKey":"crvln_hit","_channel":"ENEMY","_valueToCompare":1.,"_condType":"GE"});
        let op=crate::enemy_casting_bridge::compile("FilterByGlobalBlackboard",&raw,&|_|None).unwrap();assert!(!b.run_casting_bridge_op(&cx,&op));
        b.enemy_casting_bridge.global.insert(("CHARACTER".into(),"crvln_hit".into()),crate::enemy_casting_bridge::GlobalValue::Number(Fp::ONE));assert!(!b.run_casting_bridge_op(&cx,&op));
        b.enemy_casting_bridge.global.insert(("ENEMY".into(),"crvln_hit".into()),crate::enemy_casting_bridge::GlobalValue::Number(Fp::ONE));assert!(b.run_casting_bridge_op(&cx,&op));
    }

}
