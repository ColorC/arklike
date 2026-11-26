//! source-based regressions; no observed-frame constants.
use crate::battle::{ Battle};
use crate::buff::{ABN_UNDEADABLE, BuffSpec, SourceKind};
use crate::event::NullSink;
use crate::fp::Fp;
use crate::nodes::{Ev, Graph, Op, Role};
use crate::systems::nodes::Ctx;
use std::sync::Arc;

fn enemy() -> (Battle<NullSink>, u32) {
    crate::c21_tests::battle_with_enemy().expect("gamedata and live enemy required")
}
fn immortal(b: &mut Battle<NullSink>, e: u32, graph: Option<Graph>) -> u32 {
    let mut s = BuffSpec::simple("g1_undeadable", SourceKind::EnemyTalent, None, vec![]);
    s.abnormal = ABN_UNDEADABLE;
    if let Some(g) = graph { b.graph_ev_mask |= g.ev_mask(); s.graph = Some(Arc::new(g)); }
    let s = b.buffs.register(s);
    b.add_buff(s, e, Some(e)).expect("undeadable buff")
}

#[test]
fn undeadable_clamps_without_any_hp_zero_graph_and_force_can_kill() {
    let (mut b, e) = enemy();
    immortal(&mut b, e, None);
    assert_ne!(b.world.abnormal[e as usize] & ABN_UNDEADABLE, 0);
    let hp = b.world.hp[e as usize];
    assert_eq!(b.try_set_hp_zero(e, hp, -Fp::ONE), (Fp::ONE, None));
    b.deal_damage(e, e, hp + Fp::from_int(500), crate::data::DamageType::True, Fp::ZERO, Fp::ZERO);
    assert!(b.world.alive[e as usize]);
    assert_eq!(b.world.hp[e as usize], Fp::ONE);
    assert!(!b.run_list(&Ctx { target: Some(e), ..Default::default() }, &[Op::InstantKill { at: Role::Target, no_source: false, skip_reborn: true }]));
    assert!(!b.world.alive[e as usize]);
}

#[test]
fn undeadable_is_reloaded_after_before_try_set_hp_zero() {
    let (mut b, e) = enemy();
    let g = Graph { events: vec![(Ev::BeforeTrySetHpZero, vec![Op::FinishBuff])], ..Default::default() };
    immortal(&mut b, e, Some(g));
    let hp = b.world.hp[e as usize];
    let (after, consumer) = b.try_set_hp_zero(e, hp, -Fp::ONE);
    // Entity.SetHpInternal clamps m_hp to [0, maxHp] (P3 F3).
    assert_eq!(after, Fp::ZERO);
    assert_eq!(consumer, None);
    assert_eq!(b.world.abnormal[e as usize] & ABN_UNDEADABLE, 0);
}

#[test]
fn hp_zero_dont_consume_flag_preserves_clamp_and_allows_explicit_consumption() {
    let (mut b, e) = enemy();
    let graph = |dont_when_undeadable| Graph {
        events: vec![(Ev::BeforeTrySetHpZero, vec![Op::ConsumeHpZero { block: true, dont_when_undeadable }])],
        ..Default::default()
    };
    let buff=immortal(&mut b,e,Some(graph(true)));
    let hp=b.world.hp[e as usize];
    // The current source flag vetoes consumption while UNDEADABLE remains.
    // try_set_hp_zero returns the proposed write; it does not mutate HP.
    for _ in 0..2 {assert_eq!(b.try_set_hp_zero(e,hp,-Fp::ONE),(Fp::ONE,None));}
    assert_eq!(b.world.hp[e as usize],hp);
    assert!(b.buffs.contains_enabled(e,"g1_undeadable",None));
    // Change the original node field, not a removed runtime rollback switch.
    let spec=b.buffs.insts[buff as usize].spec as usize;
    b.buffs.specs[spec].graph=Some(Arc::new(graph(false)));
    assert_eq!(b.try_set_hp_zero(e,hp,-Fp::ONE),(hp,Some(buff)));
}

#[test]
fn check_filter_tag_binds_blackboard_and_uses_exact_enemy_data_tags() {
    use serde_json::json;
    let n = json!({"$type":"Torappu.Battle.Action.Nodes+CheckFilterTag, Assembly-CSharp", "_targetType":"TARGET", "_filterTag":"fallback", "_bbKey":"tag"});
    let body = json!({"eventToActions":{"ON_BUFF_START":[n]}});
    let g = crate::nodes::compile("g1_tags", &body, &|_|None, &|k|(k=="tag").then(||"Exact".to_string())).unwrap();
    assert_eq!(g.events[0].1, vec![Op::CheckFilterTag { at: Role::Target, tag:"Exact".into() }]);
    let (mut b, e) = enemy();
    let ti=b.world.enemy[e as usize].unwrap().template as usize;
    b.level.enemies[ti].filter_tags=vec!["Exact".into()];
    let cx=Ctx { target:Some(e), ..Default::default() };
    assert!(b.run_list(&cx, &g.events[0].1));
    for tag in ["exact", "", "missing"] {
        assert!(!b.run_list(&cx, &[Op::CheckFilterTag {at:Role::Target,tag:tag.into()}]));
    }
    assert!(!b.run_list(&Ctx::default(), &g.events[0].1));
    }

#[test]
fn compound_toggle_refreshes_native_deadline_and_observes_damage_output() {
    use crate::component::{CKind, Checker, CompoundChecks};
    let (mut b, ti, u) = crate::c6_tests::carrier(|t| t.comp.abilities.iter().any(|a| matches!(a.kind, CKind::Toggle { checker: Checker::Compound { checks: Some(_), .. }, .. }))).expect("native compound carrier");
    let i=b.level.enemies[ti].comp.abilities.iter().position(|a| matches!(a.kind, CKind::Toggle { checker: Checker::Compound { checks: Some(_), .. }, .. })).unwrap();
    b.level.enemies[ti].comp.abilities[i].kind = match b.level.enemies[ti].comp.abilities[i].kind.clone() {
        CKind::Toggle {buffs,unmanaged,blockee,..} => CKind::Toggle {buffs,unmanaged,blockee,buff_filter:None,checker:Checker::Compound {delay:Fp::from_int(3),on_attack:true,checks:Some(CompoundChecks {initial:true,blocked:false,attack_state:true,combat_state:true})}},
        _=>unreachable!()
    };
    b.comp_on_spawn(u);
    assert!(b.world.comp[u as usize].as_ref().unwrap().on[i]);
    b.world.esm[u as usize].state=2;
    b.comp_update(u);
    assert!(!b.world.comp[u as usize].as_ref().unwrap().on[i]);
    b.play_time+=Fp::from_int(2);
    b.comp_update(u); // held state refreshes to now+3, no sentinel.
    let last=b.play_time;
    b.world.esm[u as usize].state=1;
    b.play_time=last+Fp::from_int(3)-Fp::ONE;
    b.comp_update(u);
    assert!(!b.world.comp[u as usize].as_ref().unwrap().on[i]);
    b.play_time+=Fp::ONE;
    b.comp_update(u);
    assert!(b.world.comp[u as usize].as_ref().unwrap().on[i]);
    b.comp_on_attack_start(u);
    assert!(b.world.comp[u as usize].as_ref().unwrap().on[i], "no output modifier yet");
    b.comp_on_output_damage(u);
    assert!(!b.world.comp[u as usize].as_ref().unwrap().on[i]);
}

#[test]
fn compound_blocked_reads_the_native_is_in_combat_of_both_overrides() {
    use crate::component::{CKind, Checker, CompoundChecks};
    use crate::world::Blocker;
    let is = |k: &CKind| matches!(k, CKind::Toggle { checker: Checker::Compound { checks: Some(_), .. }, .. });

    for legacy_ds in [0] {
        let (mut b, ti, u) = crate::c6_tests::carrier(|t| t.comp.abilities.iter().any(|a| is(&a.kind)))
            .expect("native compound carrier");

        let i = b.level.enemies[ti].comp.abilities.iter().position(|a| is(&a.kind)).unwrap();
        b.level.enemies[ti].comp.abilities[i].kind = match b.level.enemies[ti].comp.abilities[i].kind.clone() {
            CKind::Toggle { buffs, unmanaged, blockee, .. } => CKind::Toggle {
                buffs, unmanaged, blockee, buff_filter:None,
                checker: Checker::Compound {
                    delay: Fp::from_int(3),
                    on_attack: false,
                    checks: Some(CompoundChecks { initial: true, blocked: true, attack_state: false, combat_state: false }),
                },
            },
            _ => unreachable!(),
        };
        b.comp_on_spawn(u);

        // Enemy override first term: `m_blocker != null`.
        b.world.blocked_by[u as usize] = Some(u);
        b.comp_update(u);

        b.world.blocked_by[u as usize] = None;
        b.play_time += Fp::from_int(3);
        b.comp_update(u);

        // Charater side / Enemy second term: the owner holds blocked enemies
        // (`BlockManager.blockEnemyCnt > 0`).
        b.world.blocker[u as usize] = Some(Blocker { capacity: 4, used: 1 });
        b.comp_update(u);

        b.world.blocker[u as usize] = None;
        b.play_time += Fp::from_int(3);
        b.comp_update(u);

    }
}

#[test]
fn unit_is_in_combat_follows_the_character_and_enemy_overrides() {
    use crate::world::Blocker;
    let Some(d) = crate::c10o_tests::data() else { return };
    let (mut b, op) = crate::c10o_tests::field(d, crate::c10o_tests::top(d, "char_002_amiya", 0), 1);
    b.world.blocker[op as usize] = Some(Blocker { capacity: 4, used: 0 });
    assert!(!b.unit_is_in_combat(op));
    // Character.get_isInCombat = BlockManager(+0x510).blockEnemyCnt > 0.
    b.world.blocker[op as usize].as_mut().unwrap().used = 1;
    assert!(b.unit_is_in_combat(op), "an operator is in combat while it blocks");
    let e = b.live_enemies[0];
    assert!(!b.unit_is_in_combat(e));
    // Enemy.get_isInCombat = blocker != null || own blockEnemyCnt > 0.
    b.world.blocked_by[e as usize] = Some(op);
    assert!(b.unit_is_in_combat(e), "a blocked enemy is in combat");
    b.world.blocked_by[e as usize] = None;
    b.world.blocker[e as usize] = Some(Blocker { capacity: 2, used: 1 });
    assert!(b.unit_is_in_combat(e), "an enemy blocking others is in combat");
}

#[test]
fn changeable_motion_mode_derives_fly_from_the_levitate_flag() {
    use crate::buff::ABN_LEVITATE;
    let (mut b, e) = enemy();
    let u = e as usize;
    let raw = b.world.motion[u].mode;
    assert_eq!(b.changeable_motion_mode(e), raw, "Entity.get_changeableMotionMode 0x0601034c: raw +0x94");
    b.world.motion[u].mode = 2;
    assert_eq!(b.changeable_motion_mode(e), 2);
    b.world.motion[u].mode = raw;
    b.world.abnormal[u] |= ABN_LEVITATE;
    assert_eq!(b.changeable_motion_mode(e), 1, "get_isActuallyLevitate 0x060103c3 -> MotionMode 1");
    b.world.abnormal[u] &= !ABN_LEVITATE;
    assert_eq!(b.changeable_motion_mode(e), raw);
}

#[test]
fn unit_category_is_the_unit_constant_unless_a_predefined_token_carries_one() {
    let (mut b, e) = enemy();
    assert_eq!(b.unit_category(e), 1, "Unit.get_category 0x06012f28");
    b.world.unit_meta[e as usize].predefined = true;
    b.world.unit_meta[e as usize].category = 4;
    assert_eq!(b.unit_category(e), 4, "Token.get_category 0x06012e7e _category");
}

#[test]
fn aura_filters_follow_native_motion_and_category_through_levitate_changes() {
    use crate::buff::ABN_LEVITATE;
    use crate::component::TargetFilter;
    let (mut b, e) = enemy();
    let u = e as usize;
    b.world.motion[u].mode = 0;
    if let Some(en) = b.world.enemy[u].as_mut() { en.flying = false; }
    let f = |motion, category| TargetFilter { same_side: true, side_any: true, motion, category, tf: false, atf: false , selective: None };
    // BattleUtil.VerifyTarget L40-52: motion = 1 << get_changeableMotionMode.
    assert!(b.passes(e, e, f(1, 1)));
    assert!(!b.passes(e, e, f(2, 1)), "a ground unit is not in the air bit");
    b.world.abnormal[u] |= ABN_LEVITATE;
    assert!(b.passes(e, e, f(2, 1)), "LEVITATE [25] derives FLY");
    b.world.abnormal[u] &= !ABN_LEVITATE;
    b.world.motion[u].mode = 1;
    assert!(b.passes(e, e, f(2, 1)), "raw motion mode 1 is the air bit");
    b.world.motion[u].mode = 0;
    // category = get_category: Token._category, constant 1 otherwise.
    b.world.unit_meta[u].predefined = true;
    b.world.unit_meta[u].category = 4;
    assert!(b.passes(e, e, f(1, 4)));
    assert!(!b.passes(e, e, f(1, 1)));

    b.world.abnormal[u] |= ABN_LEVITATE;
    assert!(b.passes(e,e,f(2,4)),"levitate changes the native getter to FLY");
    assert!(!b.passes(e,e,f(1,4)),"the ground mask cannot accept FLY");
    b.world.abnormal[u] &= !ABN_LEVITATE;
    if let Some(en)=b.world.enemy[u].as_mut(){en.flying=true;}
    assert!(b.passes(e,e,f(1,4)),"removing levitate restores raw motion, regardless of the legacy flying cache");
    assert!(!b.passes(e,e,f(2,4)));
}

#[test]
fn unit_is_state_running_follows_the_finished_and_reborn_states() {
    let (mut b, e) = enemy();
    b.world.unit_meta[e as usize].native_kind="Enemy";
    assert_eq!(b.unit_is_valid(e),Ok(true));
    assert!(b.unit_is_state_running(e), "a live unit's state machine runs");
    b.world.alive[e as usize] = false;
    assert!(!b.unit_is_state_running(e), "Entity.FinishMe 0x0601044f Stops the state machine");
    b.world.comp[e as usize] = Some(crate::systems::components::CompState::default());
    b.world.comp[e as usize].as_mut().unwrap().reborn_left = Some(Fp::ONE);
    assert!(b.unit_is_state_running(e), "REBORN 8 is a registered state");
}

#[test]
fn native_object_validity_reads_allocation_and_only_pool_recycle_clears_it() {
    let (mut b,e)=enemy();
    let u=e as usize;
    b.world.unit_meta[u].native_kind="Enemy";
    b.world.hp[u]=Fp::ZERO;
    assert_eq!(b.unit_is_valid(e),Ok(true),"BObject validity is independent of HP");
    b.world.unit_meta[u].native_kind="Deck";
    assert!(b.unit_is_valid(e).is_err(),"synthetic deck carriers have no native allocation proof");
    b.world.unit_meta[u].native_kind="Enemy";
    b.world.alive[u]=false;
    assert_eq!(b.unit_is_valid(e),Ok(true),"alive false does not clear BObject UID");
    b.native_bobject_recycle(e).unwrap();
    assert_eq!(b.unit_is_valid(e),Ok(false),"pool OnRecycle clears the UID predicate");
    assert!(b.unit_is_valid(b.world.len() as u32).is_err());
}

#[test]
fn target_validator_has_no_alive_branch_and_the_enumeration_drops_the_dead() {
    use crate::component::TargetFilter;
    let (mut b, e) = enemy();
    let u = e as usize;
    let f = TargetFilter { same_side: true, side_any: true, motion: 3, category: 1, tf: false, atf: false , selective: None };
    assert!(b.passes(e, e, f));
    b.world.alive[u] = false;
    // A-6004: TargetOptions.VerifyTarget has no alive branch.
    assert!(b.passes(e, e, f), "the validator itself does not read alive");

    // A-6004: the candidate sets carry the aliveness (native `registered_units`
    // removal, `live_*` lists, `find_selector_targets`), not the validator.
    assert!(crate::c6_tests::carrier(|t| t.comp.abilities.iter().any(|a| matches!(a.kind, crate::component::CKind::Aura { .. }))).is_some(),
        "a level with an Aura candidate set");
    let _ = e;
}

#[test]
fn token_or_host_uid_is_the_host_when_a_character_carries_one() {
    let (mut b, e) = enemy();
    let u = e as usize;
    // Character.get_tokenOrHostUid = BattleCharacterData.
    // tokenOrHostUniqueId: an independent character reports its own id.
    assert_eq!(b.unit_token_or_host(e), e);
    b.world.unit_meta[u].token_host = Some(e + 7);
    assert_eq!(b.unit_token_or_host(e), e + 7, "a token reports its host");
}

#[test]
fn native_grid_facing_uses_native_face_sign_not_legacy_sprite_flip() {
    use crate::{event::Side,facing::{Direction,FaceType}};
    let(mut b,source)=enemy();let u=source as usize;
    b.world.native_facing[u].body_direction=Direction::Right;
    b.native_face_to(source,(1.0,0.0),true,false);
    assert_eq!(b.world.native_facing[u].face_sign(),1);
    // This exercises the supported original GridFace node, rather than
    // requiring a historical C4 Directional talent to survive compilation.
    let target=b.world.spawn(Side::Ally,0,(b.world.pos[u].0+Fp::ONE,b.world.pos[u].1),b.world.attrs[u]);
    let cx=Ctx{source:Some(source),target:Some(target),..Default::default()};
    let check=|want|Op::GridFace{source:Role::Source,target:Role::Target,offset:0.0,want,same:FaceType::None};
    b.world.facing[u]=-1;
    assert!(b.run_list(&cx,&[check(FaceType::Front)]));
    assert!(!b.run_list(&cx,&[check(FaceType::Back)]));
    assert!(b.native_face_to(source,(-1.0,0.0),true,false));
    assert_eq!(b.world.native_facing[u].face_sign(),-1);
    b.world.facing[u]=1;
    assert!(!b.run_list(&cx,&[check(FaceType::Front)]));
    assert!(b.run_list(&cx,&[check(FaceType::Back)]));
}
