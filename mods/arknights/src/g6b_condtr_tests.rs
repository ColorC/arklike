//! A6 g6b: trap_134_condtr `trap_condtr[side_shield]` (ro4_n_5_3).
//! - Nodes.CheckCharacterDefaultDirection.Execute
//! - Nodes.CheckDirection.Execute  FACE_TARGET
//! - Nodes.FilterDamageModifer.Execute ( L202-211)
//!   `_checkHasScource` / `_isNoSource`
//! - CancelModifier under ON_APPLYING_MODIFIER (Buff.OnApplyingModifier
//!    writes the Modifier back; Entity._OnApplyingModifier pc
//!   ) for a leading-IsDamage list.
use crate::{
    attributes::{Attr, AttrSet, N_ATTR},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    data::DamageType,
    event::{NullSink, Side},
    facing::Direction,
    fp::Fp,
    nodes::{BbRef, Ev, Graph, Op, Role},
    systems::nodes::{Ctx, ModInfo},
    world::Uid,
};
use serde_json::{json, Value};
type B = Battle<NullSink>;

const SIDE_SHIELD: &str = "trap_condtr[side_shield]";

fn field() -> Option<B> {
    let data = crate::c10e_tests::data()?;
    Some(Battle::new(data, &crate::c13_tests::basic(), NullSink, false).unwrap())
}

fn unit(b: &mut B, side: Side, at: (i64, i64), kind: &'static str) -> Uid {
    let mut raw = [Fp::ZERO; N_ATTR];
    raw[Attr::MaxHp.idx()] = Fp::from_int(1000);
    raw[Attr::Atk.idx()] = Fp::from_int(100);
    let u = b.world.spawn(side, 1, (Fp::from_int(at.0), Fp::from_int(at.1)), AttrSet::new(raw));
    b.buffs.ensure_owner(u);
    b.world.unit_meta[u as usize].native_kind = kind;
    b.world.abnormal[u as usize] = 0;
    u
}

fn node(class: &str, extra: Value) -> Value {
    let mut v = json!({"$type": format!("Torappu.Battle.Action.Nodes+{class}, Assembly-CSharp")});
    for (k, x) in extra.as_object().unwrap() {
        v[k] = x.clone();
    }
    v
}

fn filter(extra: Value) -> Value {
    let mut v = node("FilterDamageModifer", json!({
        "_filterAttackType":false,"_attackTypeFilter":"NONE","_filterDamageType":false,"_damageMask":"NONE",
        "_filterSharedMask":false,"_sharedFlag":"IS_CONTINUOUS","_filterModifierSource":false,"_source":"BUFF_OWNER",
        "_filterBySourceId":false,"_sourceId":null,"_checkHasScource":true,"_isNoSource":false,
        "_filterModifierCancelled":false,"_filterApplyWay":false,"_applyWay":"NONE"}));
    for (k, x) in extra.as_object().unwrap() {
        v[k] = x.clone();
    }
    v
}

fn compile_one(n: Value) -> Result<Op, String> {
    let g = crate::nodes::compile("g6b_one", &json!({"eventToActions":{"ON_TAKE_DAMAGE":[n]}}), &|_| None, &|_| None)?;
    Ok(g.events[0].1[0].clone())
}

fn damage_info(dtype: DamageType) -> ModInfo {
    ModInfo { damage: dtype != DamageType::Heal, heal: dtype == DamageType::Heal, dtype, attack_type: None,
        value: Fp::from_int(10), cancelled: false, shared: 0, ignore_for_sp: false }
}

#[test]
// : target isinst Character, m_direction == _direction (or the
// GetIntOrDefault blackboard value); a non-Character / missing target is false.
fn default_direction_compares_character_direction() {
    let Some(mut b) = field() else { return };
    let trap = unit(&mut b, Side::Ally, (5, 5), "Trap");
    b.world.native_facing[trap as usize].body_direction = Direction::Left;
    let enemy = unit(&mut b, Side::Enemy, (3, 5), "Enemy");
    b.world.native_facing[enemy as usize].body_direction = Direction::Left;
    let check = |d: i32, bb: Option<BbRef>| Op::CheckDefaultDirection { at: Role::Target, direction: d, bb };
    let on = |u: Uid| Ctx { target: Some(u), ..Default::default() };
    assert!(b.run_list(&on(trap), &[check(3, None)]), "LEFT == LEFT");
    assert!(!b.run_list(&on(trap), &[check(0, None)]), "UP != LEFT");
    assert!(!b.run_list(&on(enemy), &[check(3, None)]), "an Enemy is not a Character");
    assert!(!b.run_list(&Ctx::default(), &[check(3, None)]), "no target -> false");
    // _useBB: a present value replaces `_direction` (floor), a missing one keeps it.
    assert!(b.run_list(&on(trap), &[check(0, Some(BbRef::Lit(Some(3.7))))]));
    assert!(!b.run_list(&on(trap), &[check(0, Some(BbRef::Lit(None)))]));
    for kind in ["Character", "Token", "MapDependentTrap", "BossHudTrap"] {
        b.world.unit_meta[trap as usize].native_kind = kind;
        assert!(b.run_list(&on(trap), &[check(3, None)]), "{kind}");
    }
    b.world.unit_meta[trap as usize].native_kind = "Entity";
    assert!(!b.run_list(&on(trap), &[check(3, None)]), "plain Entity without OperatorComp");
}

#[test]
fn default_direction_compiler_is_strict() {
    let base = || node("CheckCharacterDefaultDirection", json!({"_target":"BUFF_OWNER","_direction":"UP","_useBB":false,"_bbKey":"direction"}));
    assert!(matches!(compile_one(base()).unwrap(), Op::CheckDefaultDirection { at: Role::BuffOwner, direction: 0, bb: None }));
    for (name, index) in [("UP", 0), ("RIGHT", 1), ("DOWN", 2), ("LEFT", 3)] {
        let mut n = base();
        n["_direction"] = json!(name);
        assert!(matches!(compile_one(n).unwrap(), Op::CheckDefaultDirection { direction, .. } if direction == index));
    }
    let mut n = base();
    n["_direction"] = json!("E_NUM");
    assert!(compile_one(n).unwrap_err().contains("_direction"));
    let mut n = base();
    n["_extra"] = json!(1);
    assert!(compile_one(n).unwrap_err().contains("unknown field _extra"));
    let mut n = base();
    n["_useBB"] = json!(true);
    assert!(matches!(compile_one(n).unwrap(), Op::CheckDefaultDirection { bb: Some(BbRef::Lit(None)), .. }));
    assert!(crate::nodes::covers(&["CheckCharacterDefaultDirection".to_string()]));
}

#[test]
//  JudgeType 3: dot(source direction, target.mapPosition -
// source.mapPosition) > 1e-5 (MathUtil.GT ).
fn check_direction_face_target_is_in_front_of_the_source() {
    let Some(mut b) = field() else { return };
    let trap = unit(&mut b, Side::Ally, (5, 5), "Trap");
    b.world.native_facing[trap as usize].body_direction = Direction::Left;
    let face = Op::CheckDirection { source: Role::Source, target: Role::Target, judge: 3 };
    let probe = |b: &mut B, at: (i64, i64)| {
        let e = unit(b, Side::Enemy, at, "Enemy");
        b.run_list(&Ctx { source: Some(trap), target: Some(e), ..Default::default() }, &[face.clone()])
    };
    assert!(probe(&mut b, (3, 5)), "left of a LEFT-facing source");
    assert!(probe(&mut b, (4, 9)), "any positive x-component in front");
    assert!(!probe(&mut b, (7, 5)), "behind");
    assert!(!probe(&mut b, (5, 8)), "perpendicular: dot 0");
    assert!(!probe(&mut b, (5, 5)), "same position: dot 0");
    b.world.native_facing[trap as usize].body_direction = Direction::Up;
    assert!(probe(&mut b, (5, 8)), "above an UP-facing source");
    assert!(!probe(&mut b, (3, 5)));
    assert!(b.refused.is_empty(), "{:?}", b.refused);
}

#[test]
// : the remaining filters run first, then
// `(Modifier.source == null) == _isNoSource`.
fn filter_has_source_runs_after_the_other_filters() {
    let Some(mut b) = field() else { return };
    let src = unit(&mut b, Side::Enemy, (3, 5), "Enemy");
    let dst = unit(&mut b, Side::Ally, (5, 5), "Trap");
    let has = compile_one(filter(json!({}))).unwrap();
    assert!(matches!(&has, Op::FilterModifierHasSource { no_source: false, filter } if matches!(**filter, Op::FilterDamageContext { attack: None, damage: None, shared: None, exclude_cancelled: false })), "{has:?}");
    let none = compile_one(filter(json!({"_isNoSource": true}))).unwrap();
    let pure = compile_one(filter(json!({"_filterDamageType": true, "_damageMask": "PURE"}))).unwrap();
    let cx = |src: Option<Uid>, dtype: DamageType| Ctx { modifier: Some((src, dst)), modk: Some(damage_info(dtype)), ..Default::default() };
    assert!(b.run_list(&cx(Some(src), DamageType::Physical), &[has.clone()]));
    assert!(!b.run_list(&cx(None, DamageType::Physical), &[has.clone()]));
    assert!(!b.run_list(&cx(Some(src), DamageType::Physical), &[none.clone()]));
    assert!(b.run_list(&cx(None, DamageType::Physical), &[none.clone()]));
    // isDamage first: a heal never reaches the source query.
    assert!(!b.run_list(&cx(Some(src), DamageType::Heal), &[has.clone()]));
    assert!(!b.run_list(&cx(None, DamageType::Heal), &[none]));
    // Damage mask before the source query.
    assert!(b.run_list(&cx(Some(src), DamageType::True), &[pure.clone()]));
    assert!(!b.run_list(&cx(Some(src), DamageType::Physical), &[pure]));
    // Still-unhosted fields of the same node keep refusing.
    for k in ["_filterModifierSource", "_filterBySourceId", "_filterApplyWay"] {
        let mut over = json!({});
        over[k] = json!(true);
        assert!(compile_one(filter(over)).unwrap_err().contains(k), "{k}");
    }
    assert!(compile_one(filter(json!({"_isNoSource": null}))).unwrap_err().contains("_isNoSource"));
}

fn side_shield_body() -> Option<Value> {
    crate::prefab::template_info(SIDE_SHIELD).and_then(|t| t.body.clone())
}

fn side_shield_graph() -> Option<Graph> {
    let body = side_shield_body()?;
    Some(crate::nodes::with_owner_side(false, || crate::nodes::compile(SIDE_SHIELD, &body, &|_| None, &|_| None)).unwrap())
}

#[test]
// The template now passes covers and compiles on the graph: the
// ON_APPLYING_MODIFIER list (IsDamage + IF_SUCCEED) may hold CancelModifier.
fn side_shield_template_compiles_on_the_node_graph() {
    let Some(ti) = crate::prefab::template_info(SIDE_SHIELD) else { return };
    assert!(crate::nodes::covers(&ti.kinds), "{:?}", ti.kinds);
    let Some(g) = side_shield_graph() else { return };
    assert!(g.ops(Ev::ApplyingModifier).is_some());
    assert!(g.ops(Ev::BuffStart).is_some());
    assert!(g.uses_cancel_modifier());
    // Without a leading IsDamage the event still has no mutable lane.
    let cancel = node("CancelModifier", json!({"_reason":"UNHURTABLE"}));
    let bare = json!({"eventToActions":{"ON_APPLYING_MODIFIER":[cancel.clone()]}});
    assert!(crate::nodes::compile("g6b_bare", &bare, &|_| None, &|_| None).unwrap_err().contains("mutable native"));
    let heal = json!({"eventToActions":{"ON_APPLYING_MODIFIER":[node("IsHeal", json!({})), cancel.clone()]}});
    assert!(crate::nodes::compile("g6b_heal", &heal, &|_| None, &|_| None).unwrap_err().contains("mutable native"));
    let escape = json!({"eventToActions":{"ON_APPLYING_MODIFIER":[node("IsDamage", json!({})), node("IfNot", json!({})), cancel.clone()]}});
    assert!(crate::nodes::compile("g6b_escape", &escape, &|_| None, &|_| None).unwrap_err().contains("HP guard"));
    let ok = json!({"eventToActions":{"ON_APPLYING_MODIFIER":[node("IsDamage", json!({})), cancel]}});
    assert!(crate::nodes::compile("g6b_ok", &ok, &|_| None, &|_| None).is_ok());
}

fn packet(src: Option<Uid>, dst: Uid, dtype: DamageType) -> crate::systems::damage::NodePacket {
    crate::systems::damage::NodePacket { attack_type: None, src, at: dst, dst, atk: Fp::from_int(100),
        dtype, calc: false, skip: false, unhurtable: false, ignore_for_sp: false }
}

#[test]
// TEXT trap_134_condtr side shield: a condtr not facing UP is immune to
// non-PURE, non-ELEMENT damage whose source stands in front of it.
fn side_shield_cancels_ordinary_damage_from_the_front_only() {
    let Some(mut b) = field() else { return };
    let Some(g) = side_shield_graph() else { return };
    let trap = unit(&mut b, Side::Ally, (5, 5), "Trap");
    b.world.native_facing[trap as usize].body_direction = Direction::Left;
    let mut spec = BuffSpec::simple(SIDE_SHIELD, SourceKind::Talent, None, vec![]);
    b.graph_ev_mask |= g.ev_mask();
    spec.graph = Some(std::sync::Arc::new(g));
    let spec = b.buffs.register(spec);
    b.add_buff(spec, trap, Some(trap)).expect("side shield buff");
    let front = unit(&mut b, Side::Enemy, (3, 5), "Enemy");
    let back = unit(&mut b, Side::Enemy, (7, 5), "Enemy");
    let hp = b.world.hp[trap as usize];
    assert!(!b.node_damage(packet(Some(front), trap, DamageType::Physical)), "front physical cancelled");
    assert!(!b.node_damage(packet(Some(front), trap, DamageType::Magical)), "front magical cancelled");
    assert_eq!(b.world.hp[trap as usize], hp);
    assert!(b.node_damage(packet(Some(front), trap, DamageType::True)), "PURE passes the shield");
    let hp = b.world.hp[trap as usize];
    assert!(hp < Fp::from_int(1000));
    assert!(b.node_damage(packet(Some(back), trap, DamageType::Physical)), "behind is not shielded");
    let hp2 = b.world.hp[trap as usize];
    assert!(hp2 < hp);
    assert!(b.node_damage(packet(None, trap, DamageType::Physical)), "sourceless damage is not shielded");
    assert!(b.world.hp[trap as usize] < hp2);
    // UP-facing: the two CheckCharacterDefaultDirection(UP) nodes end the list.
    b.world.native_facing[trap as usize].body_direction = Direction::Up;
    let above = unit(&mut b, Side::Enemy, (5, 8), "Enemy");
    let hp3 = b.world.hp[trap as usize];
    assert!(b.node_damage(packet(Some(above), trap, DamageType::Physical)), "UP-facing condtr has no shield");
    assert!(b.world.hp[trap as usize] < hp3);
    assert!(!b.refused.iter().any(|(_, k)| k.contains("CancelModifier") || k.contains("CheckDirection")), "{:?}", b.refused);
}

fn condtrs(b: &B) -> Vec<Uid> {
    b.live_ops.iter().copied().filter(|&u| b.world.unit_meta[u as usize].id == "trap_134_condtr").collect()
}

fn has_buff(b: &B, u: Uid, key: &str) -> bool {
    b.buffs.by_owner[u as usize].iter().any(|&i| b.buffs.spec_of(i).key == key && !b.buffs.insts[i as usize].finished)
}

#[test]
// ro4_n_5_3: the four visible trap_134_condtr predefines are created; the
// side-shield refusal and its three hosted pieces no longer appear. The
// ON_BUFF_START branch marks the LEFT-facing condtr (#2, direction 3) with
// shield_fx_L and the UP-facing ones with neither.
fn ro4_n_5_3_creates_condtr_without_side_shield_refusal() {
    let Some(data) = crate::c10e_tests::data() else { return };
    let s = crate::c10e_tests::snap("rogue_4", "ro4_n_5_3", &json!("Obt/Roguelike/RO4/level_rogue4_5-3"));
    let mut b = Battle::new(data, &s, NullSink, false).unwrap();
    b.sched.done = true;
    assert!(!b.level.load_refusals.iter().any(|(_, k)| k.contains("trap_134_condtr")), "{:?}", b.level.load_refusals);
    for _ in 0..30 {
        b.tick();
    }
    let bad = ["trap_condtr[side_shield]", "CheckCharacterDefaultDirection", "FACE_TARGET", "_checkHasScource", "ON_APPLYING_MODIFIER"];
    assert!(!b.refused.iter().any(|(_, k)| bad.iter().any(|x| k.contains(x))), "{:?}", b.refused);
    let all = condtrs(&b);
    assert_eq!(all.len(), 4, "visible predefines #1..#4");
    let left: Vec<Uid> = all.iter().copied().filter(|&u| b.node_entity_direction(u) == Direction::Left).collect();
    assert_eq!(left.len(), 1, "condtr#2 (direction 3)");
    for &u in &all {
        assert!(has_buff(&b, u, SIDE_SHIELD), "side shield attached");
        let is_left = left.contains(&u);
        assert_eq!(has_buff(&b, u, "trap_condtr[shield_fx_L]"), is_left);
        assert!(!has_buff(&b, u, "trap_condtr[shield_fx_R]"));
    }
}
