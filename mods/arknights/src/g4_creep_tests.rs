//! A6 G4 follow-up: trap_061_creep LogCreep (CreepTileLogAbility), the
//! LogSanityBreak ON_BEFORE_TRY_SET_EP_ZERO list and the talent 2
//! ON_OUTPUT_MODIFIER EP scale (`creep_tile_log.rs`, `ep_modifier_events.rs`).
use crate::battle::Battle;
use crate::ep_modifier_events::Node;
use crate::event::NullSink;
use crate::fp::Fp;
use crate::nodes::{BbRef, Ev, Graph, Op};
use serde_json::json;

const LEVELS: [&str; 2] = ["Obt/Roguelike/RO2/level_rogue2_4-5", "Obt/Roguelike/RO2/level_rogue2_5-7"];

fn no_bb(_: &str) -> Option<f64> { None }
fn no_bs(_: &str) -> Option<String> { None }

fn node(class: &str, fields: serde_json::Value) -> serde_json::Value {
    let mut v = fields;
    v["$type"] = json!(format!("Torappu.Battle.Action.Nodes+{class}, Assembly-CSharp"));
    v
}

fn template(key: &str) -> (Vec<String>, serde_json::Value) {
    let ti = crate::prefab::template_info(key).expect("original template");
    (ti.kinds.clone(), ti.body.clone().expect("template body"))
}

fn scale_ops() -> Vec<Op> {
    vec![Op::EpModifier(Box::new(Node::IsElementDamage)), Op::EpModifier(Box::new(Node::ScaleUp { key: BbRef::Lit(Some(2.0)) }))]
}

fn graph_buff(b: &mut Battle<NullSink>, key: &str, g: Graph) -> crate::buff::SpecId {
    let mut spec = crate::buff::BuffSpec::simple(key, crate::buff::SourceKind::EnemyTalent, None, Vec::new());
    b.graph_ev_mask |= g.ev_mask();
    spec.graph = Some(std::sync::Arc::new(g));
    b.buffs.register(spec)
}

/// Element 3 bar delta of one EP packet `amount` from `src` onto `dst`.
fn ep_delta(b: &mut Battle<NullSink>, src: Option<u32>, dst: u32, amount: i64) -> Fp {
    let before = b.world.element[dst as usize].bar[3];
    b.element_add_optional_shared(src, dst, 3, Fp::from_int(amount), Fp::ONE, 0);
    b.world.element[dst as usize].bar[3] - before
}

#[test]
fn ep_scale_template_compiles_as_the_staged_ep_list() {
    let (kinds, body) = template("trap_creep_ep_damage_scale");
    assert!(crate::nodes::covers(&kinds), "{kinds:?}");
    let bb = |k: &str| -> Option<f64> { (k == "ep_damage_scale").then_some(2.0) };
    let g = crate::nodes::compile("trap_creep_ep_damage_scale", &body, &bb, &no_bs).unwrap();
    assert_eq!(g.ops(Ev::OutputModifier).unwrap(), scale_ops().as_slice());
    // A missing blackboard key binds None (GetFpOrDefault -> 1.0 at run time).
    let g = crate::nodes::compile("trap_creep_ep_damage_scale", &body, &no_bb, &no_bs).unwrap();
    assert_eq!(g.ops(Ev::OutputModifier).unwrap()[1], Op::EpModifier(Box::new(Node::ScaleUp { key: BbRef::Lit(None) })));
}

#[test]
fn staged_covers_leaves_other_scale_up_lists_on_their_old_route() {
    let k = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert!(crate::nodes::covers(&k(&["IsElementDamage", "ModifierScaleUp"])));
    assert!(!crate::nodes::covers(&k(&["ModifierScaleUp"])));
    assert!(!crate::nodes::covers(&k(&["IsHeal", "ModifierScaleUp"])), "heal_scale stays off the interpreter");
    assert!(!crate::nodes::covers(&k(&["IsElementDamage", "EpDamageScale"])));
    assert!(!crate::nodes::covers(&k(&["CheckTargetInRange", "IfNot", "ModifierScaleUp"])), "operator traits unchanged");
}

#[test]
fn ep_nodes_refuse_without_a_modifier_or_a_scale_key() {
    let (bb, bs) = (no_bb, no_bs);
    let start = json!({"eventToActions": {"ON_BUFF_START": [node("IsElementDamage", json!({}))]}});
    assert!(crate::nodes::compile("g4_ep_start", &start, &bb, &bs).unwrap_err().contains("outside a modifier context"));
    let empty = json!({"eventToActions": {"ON_OUTPUT_MODIFIER": [node("IsElementDamage", json!({})), node("ModifierScaleUp", json!({"_scaleKey": ""}))]}});
    assert!(crate::nodes::compile("g4_ep_empty", &empty, &bb, &bs).unwrap_err().contains("empty _scaleKey"));
}

#[test]
fn sanity_break_log_compiles_on_before_try_set_ep_zero() {
    let (kinds, body) = template("trap_creep_sanity_break[log]");
    assert!(crate::nodes::covers(&kinds), "{kinds:?}");
    let g = crate::nodes::compile("trap_creep_sanity_break[log]", &body, &no_bb, &no_bs).unwrap();
    assert_eq!(g.ops(Ev::BeforeTrySetEpZero).map(|o| o.len()), Some(1));
    assert_ne!(g.ev_mask() & crate::nodes::ev_bit(Ev::BeforeTrySetEpZero), 0);
}

#[test]
fn output_modifier_doubles_only_the_source_ep_packet() {
    let Some((mut b, e)) = crate::c21_tests::battle_with_enemy() else { return };
    let eu = e as usize;
    let base = ep_delta(&mut b, Some(e), e, 50);
    assert!(base > Fp::ZERO, "EP accumulates on the probe enemy");
    let s = graph_buff(&mut b, "g4_ep_scale", Graph { events: vec![(Ev::OutputModifier, scale_ops())], ..Default::default() });
    let x = b.add_buff(s, e, Some(e)).expect("buff");
    // Source carries the list: the EP packet is x2 (FastMul(value, 2)).
    assert_eq!(ep_delta(&mut b, Some(e), e, 50), base.mul(Fp::from_int(2)));
    // No source: no OnOutputModifier, the packet is unchanged.
    assert_eq!(ep_delta(&mut b, None, e, 50), base);
    // An HP packet from the same source is not an element damage.
    b.world.hp[eu] = Fp::from_int(100000);
    let hp = b.world.hp[eu];
    b.deal_damage(e, e, Fp::from_int(10), crate::data::DamageType::True, Fp::ZERO, Fp::ZERO);
    let with_buff = hp - b.world.hp[eu];
    b.remove_buff(x, "g4_ep_scale_off");
    let hp = b.world.hp[eu];
    b.deal_damage(e, e, Fp::from_int(10), crate::data::DamageType::True, Fp::ZERO, Fp::ZERO);
    assert_eq!(with_buff, hp - b.world.hp[eu]);
    // Removed: back to the base packet.
    assert_eq!(ep_delta(&mut b, Some(e), e, 50), base);
    assert!(b.refused.is_empty(), "{:?}", b.refused);
}

#[test]
fn ep_burst_runs_the_sanity_break_log_once_before_the_break() {
    let Some((mut b, e)) = crate::c21_tests::battle_with_enemy() else { return };
    let eu = e as usize;
    let (_, body) = template("trap_creep_sanity_break[log]");
    let g = crate::nodes::compile("trap_creep_sanity_break[log]", &body, &no_bb, &no_bs).unwrap();
    let s = graph_buff(&mut b, "creep_sanity_break[log]", g);
    b.add_buff(s, e, Some(e)).expect("buff");
    let id = b.world.unit_meta[eu].id.clone();
    let key = (id.clone(), "sanity_break".to_string());
    // A non-burst packet: SetEp keeps a positive EP, no event.
    ep_delta(&mut b, None, e, 1);
    assert!(b.world.element[eu].bar[3] > Fp::ZERO);
    assert_eq!(b.extra_battle_info.get(&key), None);
    // The bursting packet: one event, then the bar is reset by the break.
    ep_delta(&mut b, None, e, 1_000_000);
    assert_eq!(b.extra_battle_info.get(&key), Some(&1));
    assert_eq!(b.world.element[eu].bar[3], Fp::ZERO);
    // Inside the break window nothing accumulates and nothing is logged.
    ep_delta(&mut b, None, e, 1_000_000);
    assert_eq!(b.extra_battle_info.get(&key), Some(&1));
    assert!(b.refused.is_empty(), "{:?}", b.refused);
}

#[test]
fn creep_tile_log_ability_compiles_dormant_from_the_original_fields() {
    let raw = crate::predefined_assets::entity("trap_061_creep").expect("asset");
    let c = raw["components"].as_array().unwrap().iter().find(|c| c["class"] == "CreepTileLogAbility").expect("LogCreep");
    let comp = crate::prefab::comp_of(c);
    assert!(matches!(crate::creep_tile_log::compile(&comp), Ok(crate::component::CKind::Dormant)));
    assert_eq!(crate::creep_tile_log::asset_tile_mode("trap_061_creep", "trap_061_creep/CommonAbilities/LogCreep"), Ok(1));
    let mut odd = comp.clone();
    odd.opts.insert("_unknownField".into(), json!(1));
    assert!(crate::creep_tile_log::compile(&odd).unwrap_err().contains("_unknownField"));
}

#[test]
fn game_over_log_counts_creep_tiles_of_the_mode_and_combat_characters_on_them() {
    let data = crate::c10e_tests::data().expect("real gamedata");
    let mut s = crate::c13_tests::level_snap(LEVELS[0], "rogue_2");
    s.squad = crate::c13_tests::basic().squad.into_iter().filter(|c| c.char_id == "char_123_fang").collect();
    let probe = Battle::new(data, &s, NullSink, false).unwrap();
    let deploy = probe.level.tiles.iter().position(|t| t.buildable & 1 != 0 && t.kind == crate::data::TileKind::Plain).unwrap();
    s.deploy_script = vec![crate::snapshot::DeployOrder { tick: 0, char_id: "char_123_fang".into(), row: deploy as i32 / probe.level.width, col: deploy as i32 % probe.level.width, direction: crate::snapshot::Direction::Right }];
    let mut b = Battle::new(data, &s, NullSink, false).unwrap();
    // The predefined trap_061_creep is a live op too once it is created.
    let fang = |b: &Battle<NullSink>| b.live_ops.iter().copied().find(|&u| b.world.unit_meta[u as usize].id == "char_123_fang");
    while fang(&b).is_none() && b.frame < 1000 { b.tick(); }
    let u = fang(&b).expect("fang deployed");
    // Every original CreepTile to mode 0, then two of them to mode 1.
    let creep: Vec<usize> = (0..b.tile_plans.len()).filter(|&i| b.tile_plans[i].as_ref().is_some_and(|p| p.creep.is_some())).collect();
    assert!(creep.len() >= 2, "ro2_n_4_5 has original CreepTiles");
    for &i in &creep { b.tile_plans[i].as_mut().unwrap().dynamic.as_mut().unwrap().mode = 0; b.op_at_cell[i] = None; }
    for &i in &creep[..2] { b.tile_plans[i].as_mut().unwrap().dynamic.as_mut().unwrap().mode = 1; }
    b.op_at_cell[creep[0]] = Some(u);
    let id = b.world.unit_meta[u as usize].id.clone();
    let get = |b: &Battle<NullSink>, id: &str, k: &str| b.extra_battle_info.get(&(id.to_string(), k.to_string())).copied();
    b.creep_tile_log_on_game_over(1).unwrap();
    assert_eq!(get(&b, "creep_tile", "cnt"), Some(2));
    assert_eq!(get(&b, "", "creep_tile"), Some(2));
    assert_eq!(get(&b, &id, "character_on_creep_tile"), Some(1), "PIONEER is inside mask 0x27f");
    // Mode 0 instance: the other creep tiles, nobody stands on them.
    b.creep_tile_log_on_game_over(0).unwrap();
    assert_eq!(get(&b, "creep_tile", "cnt"), Some(creep.len() as i64));
    assert_eq!(get(&b, &id, "character_on_creep_tile"), Some(1));
    // TRAP (256) is outside the mask: no character entry.
    let t = b.world.op[u as usize].as_ref().unwrap().template as usize;
    b.ops[t].profession = "TRAP".into();
    b.creep_tile_log_on_game_over(1).unwrap();
    assert_eq!(get(&b, &id, "character_on_creep_tile"), Some(1));
    assert_eq!(get(&b, "creep_tile", "cnt"), Some(creep.len() as i64 + 2));
}

#[test]
fn creep_levels_lose_the_three_g4_refusals() {
    let data = crate::c10e_tests::data().expect("real gamedata");
    for level in LEVELS {
        let s = crate::c13_tests::level_snap(level, "rogue_2");
        let b = Battle::new(data, &s, NullSink, false).unwrap();
        let decl = b.level.predefined.iter().find(|p| p.key == "trap_061_creep").expect("declaration");
        let why = decl.creation_refusal.clone().unwrap_or_default();
        for gone in ["CreepTileLogAbility", "ON_BEFORE_TRY_SET_EP_ZERO", "ON_OUTPUT_MODIFIER"] {
            assert!(!why.contains(gone), "{level}: {why}");
        }
        if decl.creation_refusal.is_none() {
            // Created (with the talent-1 fix): talent 2 carries the compiled
            // EP scale bound to the flowed `ep_damage_scale` 2.
            let t = b.ops.iter().find(|t| t.char_id == "trap_061_creep").expect("template");
            let aura = t.comp_talents.iter().find(|a| a.path == "trap_061_creep/Others/Direction/Talents/2").expect("talent 2");
            let crate::component::CKind::Aura { buffs, .. } = &aura.kind else { panic!("talent 2 is a GlobalAuraAbility") };
            let ops = buffs.iter().filter(|x| x.template == "trap_creep_ep_damage_scale")
                .find_map(|x| x.graph.as_ref().and_then(|g| g.ops(Ev::OutputModifier)).map(|o| o.to_vec())).expect("compiled EP scale");
            assert_eq!(ops, scale_ops(), "{level}");
        }
    }
}
