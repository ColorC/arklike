//! A6 g9c: run time of `Nodes.AOEElementDamage` and
//! `Nodes.AssignCurrentBlockVolumnToBB` (compile side and method citations:
//! `crate::enemy_element_block_nodes`).
use crate::{
    battle::Battle,
    enemy_element_block_nodes::{Area, Plan},
    event::Sink,
    fp::Fp,
    systems::nodes::Ctx,
    world::{Uid, World},
};

/// FindTargetsInBox a00d60 rotates the range by a facing the spec does
/// not show (the body after the range lookup is truncated); a grid whose
/// four rotations coincide needs no facing.
fn rotation_free(grid: &[(i32, i32)]) -> bool {
    use crate::snapshot::Direction;
    let base: std::collections::BTreeSet<(i32, i32)> = grid.iter().copied().collect();
    [Direction::Up, Direction::Down, Direction::Left].into_iter().all(|d| {
        let r: std::collections::BTreeSet<(i32, i32)> = grid.iter().map(|&(dr, dc)| super::deploy::rotate(dr, dc, d)).collect();
        r == base
    })
}

impl<S: Sink> Battle<S> {
    fn element_block_execute(&mut self, cx: &Ctx, p: &Plan) -> Result<bool, String> {
        let b = cx.buff.unwrap_or(0);
        match p {
            Plan::AoeElement { source, centre, element, fixed, ratio, area, filter, exclude } => {
                // Execute L66-79: either action target null -> false.
                let Some(s) = self.node_role(cx, *source) else { return Ok(false) };
                let Some(c) = self.node_role(cx, *centre) else { return Ok(false) };
                // L105-110: TargetOptions.Init with the side of the snapshot
                // SOURCE (Snapshot+0x00); a null one throws.
                let anchor = cx.source.ok_or("AOEElementDamage TargetOptions.Init without snapshot SOURCE")?;
                // L114-125.
                let ratio = self.bb_get(b, *ratio).map_or(Fp::ZERO, Fp::from_f32);
                let fixed = fixed.map(|(key, base)| key.and_then(|k| self.bb_get(b, k)).map_or(base, Fp::from_f32).max(Fp::ZERO));
                let at = self.world.pos[c as usize];
                let inside: Box<dyn Fn((Fp, Fp)) -> bool> = match area {
                    Area::Circle(r) => {
                        // _GetTargets L108-109: FindTargetsInCircle(target
                        // mapPosition, radius). 猜想：inclusive boundary, as
                        // the AOEDamage circle.
                        let radius = self.bb_get(b, *r).map_or(Fp::ZERO, Fp::from_f32);
                        Box::new(move |p| crate::route::distance(at, p) <= radius)
                    }
                    Area::Box(id) => {
                        // a00d60: empty / unknown range id -> error log, empty list.
                        let Some(grid) = id.as_ref().filter(|s| !s.is_empty()).and_then(|id| self.range_grids.get(id)).cloned() else {
                            return Ok(true);
                        };
                        if !rotation_free(&grid) {
                            return Err(format!("AOEElementDamage range {} needs the FindTargetsInBox facing (host pending)", id.as_deref().unwrap_or("")));
                        }
                        let cell = World::cell_of(at);
                        Box::new(move |p| {
                            let q = World::cell_of(p);
                            grid.iter().any(|&(dr, dc)| q.row == cell.row + dr && q.col == cell.col + dc)
                        })
                    }
                };
                // 猜想：candidate set and order as the AOEDamage node (live
                // enemies and characters, ascending uid); the lambdas'
                // same-mapLayer test (1108100 / 11081b0) is vacuous in M1.
                let mut hit: Vec<Uid> = self
                    .live_enemies
                    .iter()
                    .chain(self.live_ops.iter())
                    .copied()
                    .filter(|&x| self.world.alive[x as usize] && self.passes(anchor, x, *filter) && inside(self.world.pos[x as usize]))
                    .collect();
                hit.sort_unstable();
                hit.dedup();
                for x in hit {
                    // _DealEpDamage 10f4910 L64-71: `_excludeTarget` skips the main target.
                    if *exclude && x == c {
                        continue;
                    }
                    // L73-85: CalculateElementDamage 686700 (atk x ratio) or the
                    // fixed amount, both through 686530 with epRes 0.
                    let raw = fixed.unwrap_or_else(|| self.world.stats[s as usize].atk.mul(ratio));
                    let amount = super::element::element_formula(raw, Fp::ZERO);
                    // L91-117: NewElementDamageModifierAfterCalculate -> ApplyModifier.
                    self.element_add(s, x, *element, amount, ratio);
                }
                Ok(true)
            }
            Plan::BlockVolume { at, out } => {
                // Execute 109a960: GetActionTarget isinst Character (Token,
                // Trap, MapDependentTrap, BossHudTrap derive from it).
                let Some(u) = self.node_role(cx, *at) else { return Ok(false) };
                let meta = &self.world.unit_meta[u as usize];
                if !(matches!(meta.native_kind, "Character" | "Token" | "PropLikeStaticBlockToken") || meta.is_trap()) {
                    return Ok(false);
                }
                let Some(slot) = out else { return Ok(false) };
                let buff = cx.buff.ok_or("AssignCurrentBlockVolumnToBB without its buff blackboard")?;
                // get_blockedTotalVolumn aaf330 -> BlockManager.totalVolume
                // (sum of the blockees' block volume; no BlockManager -> 0).
                let used = self.world.blocker[u as usize].as_ref().map_or(0, |bl| bl.used);
                self.bb_set(buff, *slot, used as f32);
                Ok(true)
            }
        }
    }

    pub(crate) fn run_element_block_op(&mut self, cx: &Ctx, p: &Plan) -> bool {
        match self.element_block_execute(cx, p) {
            Ok(v) => v,
            Err(why) => {
                self.refuse(crate::backend::Mech::Component, why);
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
        buff::{BuffSpec, SourceKind},
        enemy_element_block_nodes::compile_plan,
        event::{NullSink, Side},
        nodes::{BbRef, Role},
    };
    type B = Battle<NullSink>;

    fn field() -> B {
        Battle::new(crate::c10e_tests::data().unwrap(), &crate::c13_tests::basic(), NullSink, false).unwrap()
    }
    fn unit(b: &mut B, side: Side, x: i64, kind: &'static str) -> Uid {
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(1000);
        raw[Attr::Atk.idx()] = Fp::from_int(100);
        let uid = b.world.spawn(side, 1, (Fp::from_int(x), Fp::ONE), AttrSet::new(raw));
        b.buffs.ensure_owner(uid);
        b.world.unit_meta[uid as usize].native_kind = kind;
        if side == Side::Enemy { b.live_enemies.push(uid) } else { b.live_ops.push(uid) }
        uid
    }
    fn context(b: &mut B, owner: Uid, source: Uid) -> Ctx {
        let spec = b.buffs.register(BuffSpec::simple("element_block_parent", SourceKind::EnemyTalent, None, vec![]));
        let buff = b.add_buff(spec, owner, Some(source)).unwrap();
        Ctx { buff: Some(buff), source: Some(source), target: Some(owner), ..Default::default() }
    }
    fn options() -> serde_json::Value {
        serde_json::json!({"targetSide":"ENEMY","targetMotion":"ALL","targetCategory":"DEFAULT","enableAdvancedOptions":true,
            "ignoreTargetFree":false,"ignoreAllyTargetFree":false,"ignoreHealFree":false,"ignoreMotionMode":false,"ignoreTargetSide":false,
            "excludeSomeAbnormalFlags":false,"containSomeAbnormalFlags":false,"excludeAbnormalFlag":"STUNNED","containAbnormalFlag":"STUNNED",
            "purposeMask":"NONE","professionMask":"NONE","checkUnitType":false,"unitTypeMask":"NONE","onlyIgnoreSomeOfTargetFreeCase":false,
            "abnormalFlag":"STUNNED","abnormalCombo":"SLEEPING"})
    }
    fn aoe(element: &str, fixed: bool, radius: bool, range: Option<&str>, exclude: bool) -> serde_json::Value {
        serde_json::json!({"$type":"Torappu.Battle.Action.Nodes+AOEElementDamage, Assembly-CSharp","_elementDamageType":element,
            "_sourceType":"BUFF_SOURCE","_targetType":"BUFF_OWNER","_isFixedEpDamage":fixed,"_fixedEpDamageKey":if fixed {"ep_value"} else {""},
            "_fixedEpDamage":0.0,"_useRadius":radius,"_rangeId":range,"_excludeTarget":exclude,"_targetOptions":options()})
    }

    #[test]
    // TEXT enemy_2154_shdfb DamageAura ep_value 200 / circle "对周围造成凋亡损伤":
    // the enemy_shdfb_damage node (fixed `ep_value`, `_useRadius`) adds 200
    // DARK to every enemy-of-source unit within bb range_radius of the owner.
    fn fixed_dark_circle_uses_the_blackboard_amount_and_radius() {
        let mut b = field();
        let source = unit(&mut b, Side::Enemy, 0, "Enemy");
        let owner = unit(&mut b, Side::Ally, 2, "Character");
        let near = unit(&mut b, Side::Ally, 3, "Character");
        let far = unit(&mut b, Side::Ally, 6, "Character");
        let other_enemy = unit(&mut b, Side::Enemy, 2, "Enemy");
        let cx = context(&mut b, owner, source);
        let bb = |k: &str| match k { "ep_value" => Some(200.), "range_radius" => Some(1.5), _ => None };
        let plan = compile_plan("AOEElementDamage", &aoe("DARK", true, true, None, false), &bb, &|_| None).unwrap();
        assert!(b.run_element_block_op(&cx, &plan));
        for u in [owner, near] { assert_eq!(b.world.element[u as usize].bar[4], Fp::from_int(200), "uid {u}"); }
        for u in [far, other_enemy, source] { assert_eq!(b.world.element[u as usize].bar[4], Fp::ZERO, "uid {u}"); }
        assert!(b.refused.is_empty(), "{:?}", b.refused);
    }

    #[test]
    // Missing `range_radius` reads the original default 0: only the centre.
    fn circle_without_radius_reaches_only_the_centre_point() {
        let mut b = field();
        let source = unit(&mut b, Side::Enemy, 0, "Enemy");
        let owner = unit(&mut b, Side::Ally, 2, "Character");
        let near = unit(&mut b, Side::Ally, 3, "Character");
        let cx = context(&mut b, owner, source);
        let plan = compile_plan("AOEElementDamage", &aoe("DARK", true, true, None, false), &|k| (k == "ep_value").then_some(50.), &|_| None).unwrap();
        assert!(b.run_element_block_op(&cx, &plan));
        assert_eq!(b.world.element[owner as usize].bar[4], Fp::from_int(50));
        assert_eq!(b.world.element[near as usize].bar[4], Fp::ZERO);
    }

    #[test]
    // TEXT enemy_10067_ftsjc pow.attack@ep_damage_ratio "首次攻击对目标和周围造成灼燃损伤":
    // the original enemy_ftsjc[aoe] node: x-4 box,.25 ATK, primary excluded.
    fn ratio_fire_box_excludes_the_main_target() {
        let mut b = field();
        let source = unit(&mut b, Side::Enemy, 0, "Enemy");
        let centre = unit(&mut b, Side::Ally, 2, "Character");
        let near = unit(&mut b, Side::Ally, 3, "Character");
        let far = unit(&mut b, Side::Ally, 6, "Character");
        let ally = unit(&mut b, Side::Enemy, 3, "Enemy");
        let cx = context(&mut b, centre, source);
        let raw = crate::prefab::template_info("enemy_ftsjc[aoe]").unwrap().body.as_ref().unwrap()["eventToActions"]["ON_BUFF_START"][0]["_succeedNodes"][2].clone();
        assert_eq!(raw["$type"].as_str().map(|t| t.contains("AOEElementDamage")), Some(true));
        let plan = compile_plan("AOEElementDamage", &raw, &|k| (k == "ep_damage_ratio").then_some(0.25), &|k| (k == "range_id").then(|| "x-4".into())).unwrap();
        // x-4 is rotation-symmetric (plus shape); the test grid mirrors it.
        b.range_grids.insert("x-4".into(), vec![(0, 0), (0, 1), (0, -1), (1, 0), (-1, 0)]);
        assert!(b.run_element_block_op(&cx, &plan));
        assert_eq!(b.world.element[near as usize].bar[3], Fp::from_int(25));
        for u in [centre, far, ally] { assert_eq!(b.world.element[u as usize].bar[3], Fp::ZERO, "uid {u}"); }
        assert!(b.refused.is_empty(), "{:?}", b.refused);
    }

    #[test]
    // A box that changes with the facing refuses explicitly (the facing read
    // by FindTargetsInBox a00d60 is not spec).
    fn facing_dependent_box_refuses() {
        let mut b = field();
        let source = unit(&mut b, Side::Enemy, 0, "Enemy");
        let centre = unit(&mut b, Side::Ally, 2, "Character");
        let cx = context(&mut b, centre, source);
        let plan = compile_plan("AOEElementDamage", &aoe("FIRE", true, false, Some("line"), false), &|k| (k == "ep_value").then_some(10.), &|_| None).unwrap();
        b.range_grids.insert("line".into(), vec![(0, 0), (0, 1)]);
        assert!(!b.run_element_block_op(&cx, &plan));
        assert!(b.refused.iter().any(|(_, d)| d.contains("FindTargetsInBox")), "{:?}", b.refused);
    }

    #[test]
    // a00d60: an empty or unknown range id finds nothing; Execute still true.
    fn missing_range_hits_nothing_and_succeeds() {
        let mut b = field();
        let source = unit(&mut b, Side::Enemy, 0, "Enemy");
        let centre = unit(&mut b, Side::Ally, 2, "Character");
        let cx = context(&mut b, centre, source);
        for id in [None, Some("no_such_range")] {
            let plan = compile_plan("AOEElementDamage", &aoe("FIRE", true, false, id, false), &|k| (k == "ep_value").then_some(10.), &|_| None).unwrap();
            assert!(b.run_element_block_op(&cx, &plan));
        }
        assert_eq!(b.world.element[centre as usize].bar[3], Fp::ZERO);
        assert!(b.refused.is_empty(), "{:?}", b.refused);
    }

    #[test]
    // Strict field lists, element mapping and the buff-blackboard requirement.
    fn compile_refuses_what_the_original_does_not_define() {
        let mut v = aoe("ANGER", false, true, None, false);
        assert!(compile_plan("AOEElementDamage", &v, &|_| None, &|_| None).is_err());
        v = aoe("DARK", false, true, None, false);
        v["_unknownField"] = serde_json::json!(1);
        assert!(compile_plan("AOEElementDamage", &v, &|_| None, &|_| None).unwrap_err().contains("_unknownField"));
        let block = serde_json::json!({"$type":"x","_targetType":"BUFF_OWNER","_blackboardKey":"block_cur"});
        // Outside a buff action list there is no blackboard to assign.
        assert!(compile_plan("AssignCurrentBlockVolumnToBB", &block, &|_| None, &|_| None).is_err());
    }

    #[test]
    // TEXT enemy_shdfb_damage block_cur: Character.get_blockedTotalVolumn
    // (BlockManager.totalVolume) goes to the buff's run-time slot; a non
    // Character target or an empty key -> false.
    fn block_volume_writes_the_blocked_total_into_the_buff_slot() {
        let mut b = field();
        let source = unit(&mut b, Side::Enemy, 0, "Enemy");
        let owner = unit(&mut b, Side::Ally, 2, "Character");
        let cx = context(&mut b, owner, source);
        let buff = cx.buff.unwrap();
        b.rt_bb.insert(buff, vec![None].into_boxed_slice());
        b.world.blocker[owner as usize] = Some(crate::world::Blocker { capacity: 3, used: 2 });
        let plan = Plan::BlockVolume { at: Role::BuffOwner, out: Some(0) };
        assert!(b.run_element_block_op(&cx, &plan));
        assert_eq!(b.bb_get(buff, BbRef::Rt(0)), Some(2.0));
        b.world.blocker[owner as usize] = None;
        assert!(b.run_element_block_op(&cx, &plan));
        assert_eq!(b.bb_get(buff, BbRef::Rt(0)), Some(0.0));
        assert!(!b.run_element_block_op(&cx, &Plan::BlockVolume { at: Role::BuffOwner, out: None }));
        // BUFF_SOURCE is the Enemy source: not a Character.
        assert!(!b.run_element_block_op(&cx, &Plan::BlockVolume { at: Role::BuffSource, out: Some(0) }));
        assert!(b.refused.is_empty(), "{:?}", b.refused);
    }

    #[test]
    // AOEDamage `_useDamageFromBB` (10f3990) and the Execute-time radius
    // (10f3cb0): packet atk = bb `_damageKey`, radius = live range_radius.
    fn aoe_damage_reads_bb_damage_and_live_radius() {
        use crate::nodes::Op;
        let mut b = field();
        let source = unit(&mut b, Side::Enemy, 0, "Enemy");
        let owner = unit(&mut b, Side::Ally, 2, "Character");
        let near = unit(&mut b, Side::Ally, 3, "Character");
        let cx = context(&mut b, owner, source);
        let buff = cx.buff.unwrap();
        b.rt_bb.insert(buff, vec![Some(0.5), Some(300.0)].into_boxed_slice());
        let filter = crate::nodes::target_options(&options()).unwrap();
        let op = Op::AoeDamage { src: Role::BuffSource, at: Role::BuffOwner, dtype: crate::data::DamageType::True, scale: Fp::ONE,
            area: crate::nodes::Area::Circle(Fp::ZERO), filter, exclude_at: false, buffs: vec![], attack: None,
            radius_bb: Some(BbRef::Rt(0)), bb_damage: Some(BbRef::Rt(1)) };
        assert!(b.run_op(&cx, &op));
        let hp = |b: &B, u: Uid| b.world.hp[u as usize].to_f64();
        assert!((hp(&b, owner) - 700.).abs() < 1e-3, "{}", hp(&b, owner));
        assert!((hp(&b, near) - 1000.).abs() < 1e-3, "{}", hp(&b, near));
        b.bb_set(buff, 0, 1.5);
        assert!(b.run_op(&cx, &op));
        assert!((hp(&b, near) - 700.).abs() < 1e-3, "{}", hp(&b, near));
        assert!(b.refused.is_empty(), "{:?}", b.refused);
    }

    #[test]
    // ro6_b_3 / ro6_b_3_b: the summoned enemy_2154_shdfb's DamageAura
    // AuraAbility (enemy_shdfb_damage / enemy_shdfb_value) compiles; no
    // component refusal names these classes or the aura.
    fn shdfb_damage_aura_compiles_in_both_rogue_stages() {
        for (stage, level) in [("ro6_b_3", "Obt/Roguelike/RO6/level_rogue6_b-3"), ("ro6_b_3_b", "Obt/Roguelike/RO6/level_rogue6_b-3-b")] {
            let Some(data) = crate::c10e_tests::data() else { return };
            let s = crate::c10e_tests::snap("rogue_6", stage, &serde_json::json!(level));
            let b = Battle::new(data, &s, NullSink, false).unwrap();
            let t = b.level.enemies.iter().find(|t| t.key == "enemy_2154_shdfb").unwrap_or_else(|| panic!("shdfb loaded in {stage}"));
            let bad = |d: &str| d.contains("AOEElementDamage") || d.contains("AssignCurrentBlockVolumnToBB") || d.contains("DamageAura")
                || d.contains("enemy_shdfb_damage") || d.contains("enemy_shdfb_value");
            assert!(!t.comp.refused.iter().any(|d| bad(d)), "{stage}: {:?}", t.comp.refused);
            assert!(!b.level.load_refusals.iter().any(|(_, d)| bad(d)), "{stage}: {:?}", b.level.load_refusals);
        }
    }
}
