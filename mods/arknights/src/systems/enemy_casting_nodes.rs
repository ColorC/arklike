//! [STUB Act47SideAddForceToBalloon/Act31SideAddAreaPollute/Act31SideCheckRootTilePolluteValue/Act31SideAssignAreaPolluteValueToBB/ApplyFixedElementDamage]
//! Action-node adapter to the same real tile counters and ordinary elemental
//! damage path used by casting. Conditions return actual booleans.
use crate::{
    battle::Battle,
    data::Cell,
    enemy_casting_nodes::{Plan, Scalar},
    event::Sink,
    fp::Fp,
    nodes::{BbRef, Role},
    systems::nodes::Ctx,
    world::Uid,
};

impl<S: Sink> Battle<S> {
    fn casting_native_scalar(&self, cx: &Ctx, operand: &Scalar) -> Result<Fp, String> {
        let value = match operand.value {
            BbRef::Lit(v) => cx.buff.and_then(|b|self.rt_numbers.get(&b)).and_then(|v|v.get(&operand.key.to_ascii_lowercase())).copied().or(v),
            BbRef::Rt(_) => cx.buff.and_then(|b| self.bb_get(b, operand.value)),
        };
        value
            .map(Fp::from_f32)
            .or(operand.fallback)
            .ok_or_else(|| format!("casting native runtime blackboard {} missing", operand.key))
    }
    fn casting_native_root(&self, uid: Uid) -> Result<Option<Cell>, String> {
        let u = uid as usize;
        if u >= self.world.len() {
            return Err(format!("casting native target UID {uid} invalid"));
        }
        let cell = self.world.op[u]
            .as_ref()
            .map(|op| op.tile)
            .or(self.world.motion[u].current_tile);
        Ok(cell.filter(|&cell| self.level.tile(cell).is_some()))
    }
    fn casting_native_coordinate(&self, cx: &Ctx, value: &Scalar) -> Result<i32, String> {
        let value = self.casting_native_scalar(cx, value)?;
        let int = value.floor_int();
        if Fp::from_int(int) != value || int < i32::MIN as i64 || int > i32::MAX as i64 {
            return Err("casting native tile coordinate must be a signed integer".into());
        }
        Ok(int as i32)
    }
    fn casting_native_execute(&mut self, cx: &Ctx, plan: &Plan) -> Result<bool, String> {
        match plan {
            Plan::PurifyPollution { source, value } => {
                let Some(uid) = self.node_role(cx, *source) else {
                    return Ok(false);
                };
                let Some(root) = self.casting_native_root(uid)? else {
                    return Ok(false);
                };
                let key = self
                    .level
                    .tile(root)
                    .ok_or("purify root tile missing")?
                    .key
                    .clone();
                // [STUB Act31SidePurifyAreaPollute] Text: drink the polluted
                // field. Assumption: an area is four-connected authored tiles
                // of the root's type; the original serialized zero clears it.
                let mut pending = std::collections::VecDeque::from([root]);
                let mut seen = std::collections::BTreeSet::new();
                while let Some(cell) = pending.pop_front() {
                    if !seen.insert((cell.row, cell.col))
                        || self.level.tile(cell).is_none_or(|t| t.key != key)
                    {
                        continue;
                    }
                    self.enemy_casting_tiles
                        .pollution
                        .insert((cell.row, cell.col), *value);
                    for (dr, dc) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        pending.push_back(Cell {
                            row: cell.row + dr,
                            col: cell.col + dc,
                        });
                    }
                }
                Ok(true)
            }
            Plan::PlayTime { slot } => {
                let buff = cx.buff.ok_or("AssignPlayTimeToBB context buff missing")?;
                if self
                    .rt_bb
                    .get(&buff)
                    .is_none_or(|values| values.get(*slot as usize).is_none())
                {
                    return Err("AssignPlayTimeToBB runtime slot missing".into());
                }
                // [STUB AssignPlayTimeToBB] Read the actual battle play time.
                self.bb_set(buff, *slot, self.play_time.to_f64() as f32);
                Ok(true)
            }
            Plan::AssignBuffBlackboard {
                target,
                buff_key,
                output,
                input,
                string,
                first,
                source,
            } => {
                let Some(target) = self.node_role(cx, *target) else {
                    return Ok(false);
                };
                let required = if let Some(role) = source {
                    let Some(uid) = self.node_role(cx, *role) else {
                        return Ok(false);
                    };
                    Some(uid)
                } else {
                    None
                };
                let text=if let Some((key,bound))=string{Some(cx.buff.and_then(|id|self.rt_strings.get(&id)).and_then(|v|v.get(key)).cloned().or_else(||bound.clone()).ok_or_else(||format!("AssignBuffBlackboard string {key} missing"))?)}else{None};
                let value = if text.is_none(){self.casting_native_scalar(cx, input)?.to_f64() as f32}else{0.};
                let hits = self
                    .buffs
                    .by_owner
                    .get(target as usize)
                    .into_iter()
                    .flatten()
                    .copied()
                    .filter(|&id| {
                        let b = &self.buffs.insts[id as usize];
                        !b.finished
                            && self.buffs.specs[b.spec as usize].key == *buff_key
                            && required.is_none_or(|u| b.source == Some(u))
                    })
                    .collect::<Vec<_>>();
                for id in hits.into_iter().take(if *first { 1 } else { usize::MAX }) {
                    let spec = self.buffs.insts[id as usize].spec;
                    if let Some(text)=&text {self.rt_strings.entry(id).or_default().insert(output.to_ascii_lowercase(),text.clone());}
                    else {
                        self.rt_numbers.entry(id).or_default().insert(output.to_ascii_lowercase(),value);
                        if let Some(slot)=self.buffs.specs[spec as usize].graph.as_ref().and_then(|g|g.rt_keys.iter().position(|k|k.eq_ignore_ascii_case(output))) {self.bb_set(id,slot as u8,value);}
                    }
                }
                Ok(true)
            }
            Plan::Balloon {at,force,up,minus,coords,relocate} => {
                fn has_relocation(op:&crate::nodes::Op)->bool{match op{
                    crate::nodes::Op::CastingNative(p)=>matches!(&**p,Plan::Balloon{relocate:true,..}),
                    crate::nodes::Op::IfElse{cond,then,els}=>has_relocation(cond)||then.iter().chain(els).any(has_relocation),_=>false,
                }}
                let lifecycle=cx.buff.and_then(|b|self.buffs.spec_of(b).graph.as_ref()).is_some_and(|g|g.events.iter().flat_map(|(_,ops)|ops).any(has_relocation));
                let tracked=*relocate||lifecycle;
                let binding=if tracked{
                    let buff=cx.buff.ok_or("balloon relocation requires an actual Buff")?;
                    let uid=self.node_role(cx,*at).ok_or("balloon relocation owner missing")?;
                    Some((buff,uid,force.key.clone(),*up))
                }else{None};
                // [STUB Act47SideAddForceToBalloon] Reverse the stored source
                // contribution, including its old value. Relocation is atomic
                // across connected cells, so it never causes a false collapse.
                if *minus {
                    if let Some(key)=binding {
                        let Some((old,value))=self.enemy_environment_tiles.balloon_forces.remove(&key)else{return Ok(false)};
                        let changed=self.enemy_casting_tile_change_balloon_force(old,value,*up,true)?;
                        if changed{self.enemy_casting_tile_balloon_tick()?;}return Ok(changed);
                    }
                }
                let cell=if let Some((row,col))=coords{Some(Cell{row:self.casting_native_coordinate(cx,row)?,col:self.casting_native_coordinate(cx,col)?})}
                    else{self.node_role(cx,*at).map(|u|self.casting_native_root(u)).transpose()?.flatten()};
                let value=self.casting_native_scalar(cx,force)?;
                if let Some(key)=binding {
                    let old=self.enemy_environment_tiles.balloon_forces.remove(&key);let mut changed=false;
                    if let Some((old,value))=old{changed|=self.enemy_casting_tile_change_balloon_force(old,value,*up,true)?;}
                    let added=if let Some(cell)=cell{self.enemy_casting_tile_change_balloon_force(cell,value,*up,false)?}else{false};
                    if added{self.enemy_environment_tiles.balloon_forces.insert(key,(cell.unwrap(),value));}
                    if changed||added{self.enemy_casting_tile_balloon_tick()?;}Ok(added)
                }else{
                    let Some(cell)=cell else{return Ok(false)};
                    self.enemy_casting_tile_add_balloon_force(cell,value,*up,*minus)
                }
            }
            Plan::AddPollution {
                source,
                snapshot,
                radius,
                amount,
                check_tile,
            } => {
                let cell = if *snapshot {
                    cx.tile
                        .ok_or("Act31SideAddAreaPollute snapshot tile missing")?
                } else {
                    let Some(uid) = self.node_role(cx, *source) else {
                        return Ok(false);
                    };
                    let Some(cell) = self.casting_native_root(uid)? else {
                        return Ok(false);
                    };
                    cell
                };
                self.enemy_casting_tile_add_pollution(cell, *radius, *amount, *check_tile)
            }
            Plan::CheckPollution {
                source,
                compare,
                threshold,
            } => {
                let Some(uid) = self.node_role(cx, *source) else {
                    return Ok(false);
                };
                let Some(cell) = self.casting_native_root(uid)? else {
                    return Ok(false);
                };
                let value = Fp::from_int(self.enemy_casting_tile_pollution(cell) as i64);
                Ok(compare.test_source(value, self.casting_native_scalar(cx, threshold)?, true))
            }
            Plan::InPollution { source } => {
                let Some(uid) = self.node_role(cx, *source) else {
                    return Ok(false);
                };
                let Some(cell) = self.casting_native_root(uid)? else {
                    return Ok(false);
                };
                // [STUB Act31SideCheckInPolluteArea] The description's
                // polluted field is represented by the shared positive PV.
                Ok(self.enemy_casting_tile_pollution(cell) > 0)
            }
            Plan::AssignPollution {
                source,
                slot,
                ratio,
            } => {
                let Some(uid) = self.node_role(cx, *source) else {
                    return Ok(false);
                };
                let Some(cell) = self.casting_native_root(uid)? else {
                    return Ok(false);
                };
                let b = cx
                    .buff
                    .ok_or("Act31SideAssignAreaPolluteValueToBB context buff missing")?;
                if self
                    .rt_bb
                    .get(&b)
                    .is_none_or(|slots| slots.get(*slot as usize).is_none())
                {
                    return Err(
                        "Act31SideAssignAreaPolluteValueToBB runtime output slot missing".into(),
                    );
                }
                let value = self.enemy_casting_tile_pollution(cell) as f32;
                self.bb_set(b, *slot, if *ratio { value / 100. } else { value });
                Ok(true)
            }
            Plan::FixedElement {
                source,
                target,
                element,
                amount,
                scale,
                allow_no_source,
                environment,
                calculate,
            } => {
                let Some(dst) = self.node_role(cx, *target) else {
                    return Ok(false);
                };
                let src = self.node_role(cx, *source);
                if src.is_none() && !*allow_no_source {
                    return Ok(false);
                }
                let amount = self
                    .casting_native_scalar(cx, amount)?
                    .mul(self.casting_native_scalar(cx, scale)?);
                // _calculateDamage uses the ordinary element formula; no
                // represented resistance producer exists beyond its zero raw.
                let amount = if *calculate {
                    super::element::element_formula(amount, Fp::ZERO)
                } else {
                    amount
                };
                Ok(self.element_add_optional_shared(
                    src,
                    dst,
                    *element,
                    amount,
                    Fp::ZERO,
                    if *environment { 1 << 14 } else { 0 },
                ))
            }
        }
    }
    pub(crate) fn run_casting_native_op(&mut self, cx: &Ctx, plan: &Plan) -> bool {
        match self.casting_native_execute(cx, plan) {
            Ok(value) => value,
            Err(reason) => {
                self.refuse(
                    crate::backend::Mech::Component,
                    format!("[STUB casting native] {reason}"),
                );
                false
            }
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        enemy_casting_nodes::compile,
        event::{NullSink, Side},
    };
    fn field() -> (Battle<NullSink>, Uid) {
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            NullSink,
            false,
        )
        .unwrap();
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(10000);
        let uid = b
            .world
            .spawn(Side::Ally, 1, (Fp::ONE, Fp::ONE), AttrSet::new(raw));
        (b, uid)
    }
    #[test]
    // TEXT Act31SideAddAreaPollute/Act31SideCheckRootTilePolluteValue "对田地造成病害污染": empty-cell add and unit-root gate share the real counter.
    fn empty_tile_pollution_add_is_consumed_by_the_root_gate() {
        let (mut b, unit) = field();
        let cell = Cell { row: 1, col: 1 };
        let add=compile("Act31SideAddAreaPollute",&serde_json::json!({"_sourceType":"SOURCE","_useSnapshotTile":true,"_addPolluteV":10,"_needCheckTile":false,"_rangeRadius":0.}),&|_|None,&|_|None).unwrap();
        let gate=compile("Act31SideCheckRootTilePolluteValue",&serde_json::json!({"_sourceType":"TARGET","_condType":"GT","_checkValueKey":"value","_checkValue":0,"_checkSourceBehindTile":false,"_needAreaPV":false}),&|_|None,&|_|None).unwrap();
        assert!(!b.run_casting_native_op(
            &Ctx {
                target: Some(unit),
                ..Default::default()
            },
            &gate
        ));
        assert!(b.run_casting_native_op(
            &Ctx {
                tile: Some(cell),
                ..Default::default()
            },
            &add
        ));
        assert_eq!(b.enemy_casting_tile_pollution(cell), 10);
        assert!(b.run_casting_native_op(
            &Ctx {
                target: Some(unit),
                ..Default::default()
            },
            &gate
        ));
        b.world.motion[unit as usize].current_tile = Some(Cell { row: 1, col: 2 });
        assert!(!b.run_casting_native_op(
            &Ctx {
                target: Some(unit),
                ..Default::default()
            },
            &gate
        ));
    }
    #[test]
    // TEXT Act47SideAddForceToBalloon "抵消2层浮力": a non-balloon really returns false, and minus reverses its exact cell contribution.
    fn balloon_node_has_real_tile_result_and_exact_reverse() {
        let (mut b, unit) = field();
        let cell = Cell { row: 1, col: 1 };
        let v = serde_json::json!({"_force":2,"_targetType":"TARGET","_forceKey":"force","_isUpForce":true,"_isMinus":false,"_updateOldTileVal":false,"_tileKeyRow":"","_tileKeyCol":""});
        let add = compile("Act47SideAddForceToBalloon", &v, &|_| None, &|_| None).unwrap();
        let cx = Ctx {
            target: Some(unit),
            ..Default::default()
        };
        let i = (cell.row * b.level.width + cell.col) as usize;
        b.level.tiles[i].key = "tile_road".into();
        assert!(!b.run_casting_native_op(&cx, &add));
        b.level.tiles[i].key = "tile_balloon".into();
        assert!(b.run_casting_native_op(&cx, &add));
        assert_eq!(b.enemy_casting_tiles.balloons[&(1, 1)].up, Fp::from_int(2));
        let mut v = v;
        v["_isMinus"] = serde_json::Value::Bool(true);
        let minus = compile("Act47SideAddForceToBalloon", &v, &|_| None, &|_| None).unwrap();
        assert!(b.run_casting_native_op(&cx, &minus));
        assert_eq!(b.enemy_casting_tiles.balloons[&(1, 1)].up, Fp::ZERO);
    }
    #[test]
    // TEXT ApplyFixedElementDamage "灼燃损伤" uses 40 fixed ep without a source entity or invented UID.
    fn sourceless_fixed_element_keeps_world_entity_count() {
        let (mut b, unit) = field();
        let count = b.world.len();
        let p=compile("ApplyFixedElementDamage",&serde_json::json!({"_elementType":"FIRE","_sourceType":"SOURCE","_targetType":"TARGET","_damageValueKey":"ep_damage_fixed","_damageScaleKey":null,"_allowNoSourceDamage":true,"_isEnvDamage":true,"_calculateDamage":true}),&|k|(k=="ep_damage_fixed").then_some(40.),&|_|None).unwrap();
        assert!(b.run_casting_native_op(
            &Ctx {
                target: Some(unit),
                ..Default::default()
            },
            &p
        ));
        assert_eq!(b.world.element[unit as usize].bar[3], Fp::from_int(40));
        assert_eq!(b.world.len(), count);
    }
    #[test]
    // TEXT Act31SideAssignAreaPolluteValueToBB "病害污染" writes the same PV into a runtime slot, including its explicit /100 ratio mode.
    fn pollution_assignment_writes_the_buff_runtime_blackboard() {
        let (mut b, unit) = field();
        let cell = Cell { row: 1, col: 1 };
        b.enemy_casting_tile_add_pollution(cell, Fp::ZERO, 25, false)
            .unwrap();
        let spec = b.buffs.register(crate::buff::BuffSpec::simple(
            "text_pollute_slot",
            crate::buff::SourceKind::EnemyTalent,
            None,
            vec![],
        ));
        let buff = b.add_buff(spec, unit, None).unwrap();
        b.rt_bb.insert(buff, vec![None].into_boxed_slice());
        let cx = Ctx {
            buff: Some(buff),
            target: Some(unit),
            ..Default::default()
        };
        let plan = crate::nodes::with_rt_keys(&["dynamic"], || {
            compile("Act31SideAssignAreaPolluteValueToBB",&serde_json::json!({"_sourceType":"TARGET","_polluteVKey":"dynamic","_assignPVRatio":false,"_assignTilePV":true}),&|_|None,&|_|None).unwrap()
        });
        assert!(b.run_casting_native_op(&cx, &plan));
        assert_eq!(b.bb_get(buff, BbRef::Rt(0)), Some(25.));
        let Plan::AssignPollution { source, slot, .. } = plan else {
            panic!("assign")
        };
        assert!(b.run_casting_native_op(
            &cx,
            &Plan::AssignPollution {
                source,
                slot,
                ratio: true
            }
        ));
        assert_eq!(b.bb_get(buff, BbRef::Rt(0)), Some(0.25));
    }
    #[test]
    // TEXT enemy_dhele_check_enhance "位于受病害污染的田地上时，攻击附带法术伤害": the real FirstCheck template creates its 1s gate only after positive PV.
    fn dhele_first_check_consumes_the_pollution_counter_through_normal_buff_actions() {
        let (mut b, unit) = field();
        let cell = Cell { row: 1, col: 1 };
        let prefab = crate::enemy_casting_buff::with_fields(
            crate::prefab::get().enemy("enemy_1393_dhele").unwrap(),
            "enemy_1393_dhele",
        )
        .unwrap();
        let component = prefab
            .at("enemy_1393_dhele/Skills/Drink/FirstCheck")
            .find(|c| c.class == "ActiveBuffAbility")
            .unwrap();
        let raw = &component.buffs["_buffs"][0];
        let bound = crate::nodes::with_owner_side(true, || {
            crate::component::bind_buff(raw, &|_| None, true, true)
        })
        .unwrap()
        .unwrap();
        let spec = super::super::components::spec_of(
            &bound,
            crate::buff::SourceKind::EnemyTalent,
            &mut b.programs,
        );
        let spec = b.buffs.register(spec);
        b.has_programs = !b.programs.is_empty();
        b.add_buff(spec, unit, Some(unit));
        assert!(!b
            .buffs
            .contains_enabled(unit, "enemy_dhele_in_pollute", None));
        b.enemy_casting_tile_add_pollution(cell, Fp::ZERO, 10, false)
            .unwrap();
        b.add_buff(spec, unit, Some(unit));
        assert!(b
            .buffs
            .contains_enabled(unit, "enemy_dhele_in_pollute", None));
        let inst = b.buffs.by_owner[unit as usize]
            .iter()
            .map(|&id| &b.buffs.insts[id as usize])
            .find(|i| !i.finished && b.buffs.specs[i.spec as usize].key == "enemy_dhele_in_pollute")
            .unwrap();
        assert_eq!(inst.remaining, Some(Fp::ONE));
    }
}
#[cfg(all(test, feature = "repo-tests"))]
mod timer_assignment_tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        buff::{BuffSpec, SourceKind},
        event::{NullSink, Side},
        nodes::{Graph, RtInit},
    };
    use std::sync::Arc;
    fn register(b: &mut Battle<NullSink>, key: &str, keys: &[&str]) -> u32 {
        let mut spec = BuffSpec::simple(key, SourceKind::EnemyTalent, None, vec![]);
        spec.native_ability_events_empty = true;
        spec.trigger_actions_known_empty = true;
        spec.graph = Some(Arc::new(Graph {
            rt: keys
                .iter()
                .map(|_| RtInit {
                    init: Some(11.),
                    own: true,
                })
                .collect(),
            rt_keys: keys.iter().map(|k| k.to_string()).collect(),
            ..Default::default()
        }));
        b.buffs.register(spec)
    }
    #[test]
    // TEXT enemy_7072_xbfrog Stun.last_check_time "眩晕结束后重新开始技能检测计时"
    fn real_play_time_resets_the_named_live_timer_board_by_key() {
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            NullSink,
            false,
        )
        .unwrap();
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(1000);
        let unit = b
            .world
            .spawn(Side::Enemy, 1, (Fp::ONE, Fp::ONE), AttrSet::new(raw));
        b.buffs.ensure_owner(unit);
        let source = register(&mut b, "xbpffr[clear_flag]", &["last_check_time"]);
        let source = b.add_buff(source, unit, Some(unit)).unwrap();
        let target = register(
            &mut b,
            "xbpffr[trigger_timer]",
            &["unrelated", "last_check_time"],
        );
        let target = b.add_buff(target, unit, Some(unit)).unwrap();
        let other = register(&mut b, "outside_timer", &["last_check_time"]);
        let other = b.add_buff(other, unit, Some(unit)).unwrap();
        let (time, copy) = crate::nodes::with_rt_keys(&["last_check_time"], || {
            let time = crate::enemy_casting_nodes::compile(
                "AssignPlayTimeToBB",
                &serde_json::json!({"_blackboardKey":"last_check_time"}),
                &|_| None,
                &|_| None,
            )
            .unwrap();
            let copy=crate::enemy_casting_nodes::compile("AssignBuffBlackboard",&serde_json::json!({"_targetType":"BUFF_OWNER","_blackboardKey":"last_check_time","_valueKey":"last_check_time","_buffKey":"xbpffr[trigger_timer]","_buffKeyAssignFrom":null,"_useCurBuffBB":false,"_assignString":false,"_defaultValue":0.,"_assignFirstBuff":true,"_checkAssignToBuffSource":false,"_assignToBuffSourceType":"TARGET","_assignToMainBuff":false}),&|_|None,&|_|None).unwrap();
            (time, copy)
        });
        b.play_time = Fp::from_data(47.5);
        let cx = Ctx {
            buff: Some(source),
            target: Some(unit),
            ..Default::default()
        };
        assert!(b.run_casting_native_op(&cx, &time));
        assert!(b.run_casting_native_op(&cx, &copy));
        assert_eq!(b.rt_bb[&source][0], Some(47.5));
        assert_eq!(b.rt_bb[&target][1], Some(47.5));
        assert_eq!(b.rt_bb[&target][0], Some(11.));
        assert_eq!(b.rt_bb[&other][0], Some(11.));
    }
}
