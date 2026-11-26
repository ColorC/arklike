//! C10-O tests: operator prefab attack modes (all-blocked selector, skill
//! mode damage type), mode-stated skill / trait clauses, the operator x
//! skill combination census.

use crate::battle::Battle;
use crate::data::{DamageType, GameData};
use crate::event::JsonlSink;
use crate::fp::Fp;
use crate::snapshot::{Snapshot, SquadChar};
use crate::world::Uid;
use serde_json::{json, Value};
use std::sync::OnceLock;

pub(crate) type B = Battle<JsonlSink<Vec<u8>>>;

pub(crate) fn data() -> Option<&'static GameData> {
    static D: OnceLock<Option<GameData>> = OnceLock::new();
    D.get_or_init(|| {
        let root = crate::default_gamedata(&crate::repo_root());
        root.join("excel/character_table.json").is_file().then(|| GameData::load(&root).expect("gamedata"))
    })
    .as_ref()
}

pub(crate) fn top(data: &GameData, char_id: &str, skill_index: usize) -> SquadChar {
    crate::opcombo::entry(data, char_id, skill_index).expect("census entry")
}

pub(crate) fn events(b: &B) -> Vec<Value> {
    String::from_utf8(b.sink.out.clone()).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

/// RO1 1-1 with one operator deployed by `auto_deploy`, ticked until it is
/// on the field and at least `n` enemies are alive.
pub(crate) fn field(data: &'static GameData, sc: SquadChar, n: usize) -> (B, Uid) {
    let (b, ops) = field_squad(data, vec![sc], n);
    (b, ops[0])
}

/// As `field` with a squad; returns the operator uids in squad order.
pub(crate) fn field_squad(data: &'static GameData, squad: Vec<SquadChar>, n: usize) -> (B, Vec<Uid>) {
    let mut s: Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "ro1_n_1_1", "levelId": "Obt/Roguelike/RO1/level_rogue1_1-1", "difficulty": "NORMAL",
        "roguelikeInput": {"shield":0, "hp": 9999, "maxHp": 9999, "meta": {"zoneType":0, "topicId": "rogue_1", "seed": 1}},
        "squad": [], "deployScript": [], "maxTicks": 36000
    }))
    .unwrap();
    let k = squad.len();
    s.squad = squad;
    let b0 = Battle::new(data, &s, JsonlSink::new(Vec::new()), false).expect("battle");
    s.deploy_script = crate::sweep::auto_deploy(&b0.level, &b0.ops);
    let mut b = Battle::new(data, &s, JsonlSink::new(Vec::new()), false).expect("battle");
    for _ in 0..36000 {
        b.tick();
        if b.cards.iter().take(k).filter(|c|c.on_field.is_some()).count() == k && b.live_enemies.len() >= n {
            break;
        }
    }
    assert_eq!(b.cards.iter().take(k).filter(|c|c.on_field.is_some()).count(), k, "squad cards deployed");
    assert!(b.live_enemies.len() >= n, "{n} enemies alive");
    // A deployed squad operator may immediately create a lawful token. The
    // squad cards, rather than all live allied entities, identify the owners.
    let ops = b.cards.iter().take(k).enumerate().map(|(ti,c)|{
        let uid=c.on_field.unwrap();assert!(b.world.alive[uid as usize]);
        assert_eq!(b.world.op[uid as usize].as_ref().unwrap().template as usize,ti);
        assert_eq!(b.world.unit_meta[uid as usize].id,s.squad[ti].char_id);
        uid
    }).collect();
    (b, ops)
}

/// Make `es` blocked by `op` (in this order) and fire one attack.
fn attack_with_blocked(b: &mut B, op: Uid, es: &[Uid]) -> Vec<Value> {
    for (i, &e) in es.iter().enumerate() {
        b.world.blocked_by[e as usize] = Some(op);
        b.world.block_seq[e as usize] = i as u32;
    }
    if let Some(a) = b.world.attack[op as usize].as_mut() {
        a.timer.remaining = Fp::ZERO;
    }
    // C15 (`1`): the fabricated attack is one of a located operator.
    if b.world.op_state[op as usize] == crate::systems::combat::OP_BORN {
        b.world.op_state[op as usize] = crate::systems::combat::OP_IDLE;
    }
    // C17 (`1`): a fresh cast; its spell lands at the
    // pre-delay, so the operator is updated until it has run.
    b.world.op_cast[op as usize] = None;
    b.sink.out.clear();
    b.operator_update(op);
    for _ in 0..300 {
        if !b.world.op_cast[op as usize].as_ref().is_some_and(|c| c.hit.is_some()) {
            break;
        }
        // (no next attack chained at the cast end: one attack only)
        if let Some(a) = b.world.attack[op as usize].as_mut() {
            a.timer.remaining = a.timer.period;
        }
        b.operator_update(op);
    }
    events(b).into_iter().filter(|e| e["kind"] == "damage_settle" && e["src"]["uid"] == json!(op)).collect()
}

#[test]
fn operator_modes_are_read_from_the_prefab() {
    use crate::opprefab::{default_mode, skill_mode};
    // centurion: BlockedOrAdvancedSelector `_limitTargetNum` 0, capped at the block count
    let p = default_mode("char_281_popka").expect("popka Default mode");
    assert!(p.all_blocked() && !p.single(), "{p:?}");
    // a single-target guard
    assert!(default_mode("char_102_texas").is_some_and(|m| m.single() && !m.all_blocked()));
    // artsprotector: PHYSICAL Default, MAGICAL skill modes
    assert_eq!(default_mode("char_260_durnar").and_then(|m| m.dtype()), Some(DamageType::Physical));
    assert_eq!(skill_mode("char_260_durnar", 1).and_then(|m| m.dtype()), Some(DamageType::Magical));
    let Some(data) = data() else { return };
    let ch = |id: &str| &data.character_table[id];
    for id in ["char_281_popka", "char_260_durnar", "char_237_gravel", "char_366_acdrop"] {
        assert!(matches!(crate::optalent::classify_trait_for(ch(id), Some(id)), crate::optalent::TraitFamily::Covered { .. }), "{id} trait");
        // without the prefab only the no-M1-effect clause passes
        assert_eq!(matches!(crate::optalent::classify_trait(ch(id)), crate::optalent::TraitFamily::Covered { .. }), id == "char_237_gravel", "{id} trait without prefab");
    }
    // the trait-covered centurion is no longer a splash refusal
    let t = data.operator(&top(data, "char_281_popka", 0)).unwrap();
    assert!(t.all_blocked && t.refusals.is_empty(), "{:?}", t.refusals);
    // the prefab attack type wins over the description words
    let d = data.operator(&top(data, "char_260_durnar", 1)).unwrap();
    assert_eq!(d.damage_type, DamageType::Physical);
    assert_eq!(d.skill_mode.dtype, Some(DamageType::Magical));
    assert!(d.refusals.is_empty(), "{:?}", d.refusals);
}

#[test]
fn skill_modes_come_from_the_skill_prefab_switch() {
    // C12-O: the skill mode is the `Character._modes` entry the skill
    // prefab's switch_mode buff names (opskill.rs); the C10-O text guard
    // (clauses stated by the mode) is gone with the C2 attribute family.
    let Some(data) = data() else { return };
    let op = |id: &str, si: usize| data.operator(&top(data, id, si)).unwrap();
    let fam = |id: &str, si: usize| op(id, si).skill.unwrap().family.label();
    // S2 all-blocked selector, S1 MAGICAL, S2 with a level rangeId
    assert_eq!(fam("char_274_astesi", 1), "prefab+switch_mode");
    assert!(op("char_274_astesi", 1).skill_mode.all_blocked);
    assert_eq!(fam("char_356_broca", 0), "prefab+switch_mode");
    assert_eq!(op("char_356_broca", 0).skill_mode.dtype, Some(DamageType::Magical));
    assert_eq!(fam("char_135_halo", 1), "prefab+switch_mode");
    // the mode index, not the S<n> name (erato S2 switches into `_modes[1]`
    // = `S1`)
    let m = op("char_4043_erato", 1);
    assert_eq!(m.skill_switch.as_ref().map(|x| (x.0, x.1.as_str())), Some((1, "S1")));
    // a mode attack M1 does not run refuses the whole skill
    let t = op("char_411_tomimi", 0);
    assert_eq!(t.skill.as_ref().unwrap().refusal.as_deref(), Some("comp:mode attack differs from the Default attack"));
    // the skill-id census (no operator) cannot follow a mode switch
    let s = crate::skill::compile(&data.skill_table, "skchr_astesi_2", 7).unwrap();
    assert_eq!(s.refusal.as_deref(), Some("comp:SwitchMode without the operator prefab"));
}

#[test]
fn all_blocked_attack_hits_every_blocked_enemy_up_to_the_block_count() {
    let Some(data) = data() else { return };
    let (mut b, op) = field(data, top(data, "char_281_popka", 0), 3);
    let cap = b.world.attrs[op as usize].get(crate::attributes::Attr::BlockCnt).floor_int() as usize;
    assert!(cap >= 2, "popka blocks {cap}");
    let es: Vec<Uid> = b.live_enemies.iter().copied().take(cap.min(3)).collect();
    let hits = attack_with_blocked(&mut b, op, &es[..2]);
    let dst: Vec<Value> = hits.iter().map(|e| e["dst"]["uid"].clone()).collect();
    assert_eq!(dst, vec![json!(es[0]), json!(es[1])], "both blocked enemies, block order");
    // a single-target guard on the same field hits the first blocked one only
    let (mut b2, op2) = field(data, top(data, "char_102_texas", 0), 2);
    let es2: Vec<Uid> = b2.live_enemies.iter().copied().take(2).collect();
    let hits2 = attack_with_blocked(&mut b2, op2, &es2);
    assert_eq!(hits2.len(), 1);
    assert_eq!(hits2[0]["dst"]["uid"], json!(es2[0]));
}

#[test]
fn skill_mode_damage_type_applies_only_while_the_skill_runs() {
    let Some(data) = data() else { return };
    let (mut b, op) = field(data, top(data, "char_260_durnar", 1), 1);
    let e = b.live_enemies[0];
    let before = attack_with_blocked(&mut b, op, &[e]);
    assert_eq!(before[0]["logic"]["damage_type"], "PHYSICAL");
    if let Some(o) = b.world.op[op as usize].as_mut() {
        let s = o.skill.as_mut().expect("skill");
        s.sp = Fp::from_int(1000);
    }
    assert!(b.cast_skill(op, "manual"));
    let during = attack_with_blocked(&mut b, op, &[e]);
    assert_eq!(during[0]["logic"]["damage_type"], "MAGICAL", "skill mode S2");
    let during_mode = b.world.comp[op as usize].as_ref().unwrap().mode;
    let active = b.world.op[op as usize].as_ref().unwrap().skill.unwrap().active.unwrap();
    b.remove_buff(active, "test_end");
    b.tick_buffs(op); // First inverse snapshot reaches the older skill holder last.
    assert!(b.world.op[op as usize].as_ref().unwrap().skill.unwrap().active.is_none());
    assert_eq!(b.world.comp[op as usize].as_ref().unwrap().mode, during_mode,
        "the newer mode buff was visited before the older holder finished it");
    // _CheckFinishedBuffs does one inverse pass. A member finished
    // after its cursor position is processed by the next real cleanup.
    b.tick_buffs(op);
    let after = attack_with_blocked(&mut b, op, &[e]);
    assert_eq!(after[0]["logic"]["damage_type"], "PHYSICAL");
}

#[test]
fn operator_combination_census_counts_the_battle_compile() {
    let Some(data) = data() else { return };
    let v = crate::opcombo::combos(data);
    let rows = v["rows"].as_array().unwrap();
    assert_eq!(v["combos"].as_u64().unwrap() as usize, rows.len());
    let full = rows.iter().filter(|r| r["full"] == json!(true)).count();
    assert_eq!(v["full"].as_u64().unwrap() as usize, full);
    // every full combination compiles without refusal
    for r in rows.iter().filter(|r| r["full"] == json!(true)) {
        let t = data.operator(&top(data, r["char"].as_str().unwrap(), r["skill_index"].as_u64().unwrap() as usize)).unwrap();
        assert!(t.refusals.is_empty());
    }
    let has = |c: &str, s: Option<&str>| rows.iter().any(|r| r["char"] == json!(c) && r["skill"].as_str() == s && r["full"] == json!(true));
    assert!(has("char_281_popka", Some("skcom_atk_up[1]")), "centurion trait from the prefab");
    assert!(has("char_260_durnar", Some("skchr_durnar_2")), "artsprotector skill mode");
}

#[test]
fn field_aura_talent_buffs_the_validated_profession_while_the_owner_lives() {
    use crate::attributes::Attr;
    let Some(data) = data() else { return };
    // prefab GlobalAuraAbility + TargetValidator professionMask, text asserted
    // C11-O: the GlobalAuraAbility is the component interpreter's
    // CKind::Aura (validator masks), the C10-O field-aura family is gone
    let masks = |c: &str| {
        let t = data.operator(&top(data, c, 0)).unwrap();
        t.comp_talents.iter().find_map(|a| match &a.kind {
            crate::component::CKind::Aura { prof_mask, rarity_mask, range, .. } => Some((*prof_mask, *rarity_mask, *range)),
            _ => None,
        })
    };
    assert_eq!(masks("char_136_hsguma"), Some((4, 0, crate::component::CRange::Global)));
    assert_eq!(masks("char_130_doberm").map(|m| (m.0, m.1)), Some((0, 1 << 2)), "doberm: 所有三星干员");
    // silent: 在场时，所有友方【医疗】职业干员攻速+N (ADDITION) on itself and hibiscus
    let squad = vec![top(data, "char_108_silent", 0), top(data, "char_120_hibisc", 0), top(data, "char_102_texas", 0)];
    let (mut b, ops) = field_squad(data, squad, 0);
    let bb = crate::skill::blackboard(&crate::optalent::active_candidate(&data.character_table["char_108_silent"]["talents"][0], 2, 80, 0).unwrap()["blackboard"]);
    let plus = Fp::from_data(bb["attack_speed"]);
    let got = |b: &B, u: Uid| b.world.attrs[u as usize].get(Attr::AttackSpeed);
    let mut pairs: Vec<Uid> = aura_targets(&b, ops[0]);
    pairs.sort();
    let mut want = vec![ops[0], ops[1]];
    want.sort();
    assert_eq!(pairs, want, "the two medics carry silent's aura, the guard does not");
    let (h0, t0) = (got(&b, ops[1]), got(&b, ops[2]));
    b.kill(ops[0], None);
    assert_eq!(h0 - got(&b, ops[1]), plus, "owner death removes +attack_speed (ADDITION)");
    assert_eq!(got(&b, ops[2]), t0);
    assert!(aura_targets(&b, ops[0]).is_empty());
}

/// Targets holding an aura buff granted by `owner`'s component state.
fn aura_targets(b: &B, owner: Uid) -> Vec<Uid> {
    b.world.comp[owner as usize].as_ref().map(|c| c.aura.iter().map(|x| x.1).collect()).unwrap_or_default()
}

#[test]
fn lord_attacks_melee_while_blocking_and_ranged_at_the_trait_scale_otherwise() {
    let Some(data) = data() else { return };
    // prefab UnitMode `_combat` MeleeAttack + `_attack` RangedAttack with
    // UpdateAtkScaleByTraitData; trait text 可以进行远程攻击，但此时攻击力降低至80%
    let t = data.operator(&top(data, "char_172_svrash", 0)).unwrap();
    assert!(t.refusals.iter().all(|r| !format!("{r:?}").contains("Trait")), "{:?}", t.refusals);
    let (k, ad, cd) = t.combat_split.expect("lord split");
    assert_eq!((k, ad, cd), (Fp::from_data(0.8), DamageType::Physical, DamageType::Physical));
    let (mut b, op) = field(data, top(data, "char_172_svrash", 0), 1);
    let e = b.live_enemies[0];
    let start = |b: &B| events(b).into_iter().find(|x| x["kind"] == "attack_start" && x["src"]["uid"] == json!(op)).expect("attack_start");
    // blocking: the `_combat` melee attack, unscaled, settled at once
    let hits = attack_with_blocked(&mut b, op, &[e]);
    assert_eq!(hits.len(), 1);
    assert!(start(&b)["logic"]["atk_scale"].is_null(), "atk scale 1");
    // not blocking, enemy in range: the ranged `_attack` at the trait scale
    // through projectile_svrash
    b.world.blocked_by[e as usize] = None;
    b.world.pos[e as usize] = b.world.pos[op as usize];
    let hp = b.world.hp[e as usize];
    attack_with_blocked(&mut b, op, &[]);
    assert!((start(&b)["logic"]["atk_scale"].as_f64().unwrap() - 0.8).abs() < 1e-6);
    // projectile_svrash has no movement: SimpleProjectile `_lifeTimeType` 1,
    // `_lifeTime` 0.22, `_alwaysHitTraceTargetInTheEnd` (Projectile.OnTick
    // , OnProjectileStop ). Device 02-08
    // (20261118-231941): projectile_svrash born at 738, ticks 739..744 in
    // place, hits nsabr#1 at 745 -> the 7th tick.
    assert_eq!(b.world.hp[e as usize], hp, "no damage at the cast");
    let p = b.projectiles.iter().find(|p| p.source == Some(op)).expect("projectile_svrash");
    assert_eq!((p.spec.key.as_str(), p.spec.speed), ("projectile_svrash", Fp::ZERO));
    let mut ticks = 0;
    while b.world.hp[e as usize] == hp {
        b.projectiles_tick();
        ticks += 1;
        assert!(ticks < 30, "never hit");
    }
    assert_eq!(ticks, 7);
    assert!(b.projectiles.iter().all(|p| p.source != Some(op)));
}

#[test]
fn lord_switches_to_combat_while_its_ranged_cast_runs() {
    use crate::systems::combat::{OP_ATTACK, OP_BORN, OP_COMBAT, OP_IDLE};
    let Some(data) = data() else { return };
    // Device 03-08 (20261119-002714): Lappland (char_140_whitew) searches
    // gopro_2 at 1563 and starts her ranged `_attack`; gopro_2 is blocked by
    // her at 1568; at 1569 she is in COMBAT (AttackState.OnTick ->
    // _CheckSwitchToCombat, OnExit interrupts the ranged cast) and
    // her `_combat` MeleeAttack hits 685 (unscaled) at 1585; no projectile.
    // The `_combat` ability has its own cooldown (Ability.m_cooldownTimer).
    let (mut b, op) = field(data, top(data, "char_140_whitew", 0), 1);
    let (o, e) = (op as usize, b.live_enemies[0]);
    // One unit tick plus the shared coroutine phase (P3 D14: a strike due
    // while the cast runs resumes there, operator_strike_tick).
    let step = |b: &mut B| {
        b.operator_update(op);
        if let Some(id) = b.world.op_cast[o].as_ref().filter(|c| c.strike_due || c.end_due).and_then(|c| c.strike_co) {
            b.operator_strike_tick(id, op);
        }
    };
    b.world.blocked_by[e as usize] = None;
    b.world.pos[e as usize] = b.world.pos[o];
    if let Some(a) = b.world.attack[o].as_mut() { a.timer.remaining = Fp::ZERO; }
    b.world.esm[o].combat_cd = Fp::ZERO;
    if b.world.op_state[o] == OP_BORN { b.world.op_state[o] = OP_IDLE; }
    b.world.op_cast[o] = None;
    b.sink.out.clear();
    step(&mut b);
    assert_eq!((b.world.op_state[o], b.world.op_cast[o].as_ref().map(|c| c.slot)), (OP_ATTACK, Some(1)), "ranged cast at 1563");
    let hp = b.world.hp[e as usize];
    for _ in 1564..=1568 {
        b.frame += 1;
        step(&mut b);
    }
    assert!(b.world.op_cast[o].is_some() && b.world.hp[e as usize] == hp, "the ranged cast still runs at 1568");
    b.world.blocked_by[e as usize] = Some(op);
    b.world.block_seq[e as usize] = 0;
    b.frame += 1;
    step(&mut b);
    assert_eq!((b.world.op_state[o], b.world.op_cast[o].as_ref().map(|c| c.slot)), (OP_COMBAT, Some(2)), "combat cast at 1569");
    let mut f = 1569;
    while b.world.hp[e as usize] == hp {
        b.frame += 1;
        step(&mut b);
        f += 1;
        assert!(f < 1620, "no combat hit");
    }
    assert_eq!(f, 1585);
    let ev = events(&b);
    assert!(!ev.iter().any(|x| x["kind"] == "projectile_emit" && x["src"]["uid"] == json!(op)), "no projectile");
    let starts: Vec<_> = ev.iter().filter(|x| x["kind"] == "attack_start" && x["src"]["uid"] == json!(op)).collect();
    assert_eq!(starts.len(), 2);
    assert!(starts[1]["logic"]["atk_scale"].is_null(), "the combat attack is unscaled");
}

#[test]
fn scatter_trait_hits_on_the_prefab_attack_event_with_the_front_row_scale() {
    use crate::systems::combat::{OP_BORN, OP_IDLE};
    let Some(data) = data() else { return };
    // Device 03-08 (20261119-002714): Executor (char_279_excu) casts at 1593
    // and hits at 1616 (23 frames, MeleeAttack `_waitForAttackEvent`); the
    // front-row rogue_2 takes 1080 = 1.5 x atk 720, the others 720.
    let (mut b, op) = field(data, top(data, "char_279_excu", 0), 1);
    let (o, e) = (op as usize, b.live_enemies[0]);
    let (tile, dir) = { let c = b.world.op[o].as_ref().unwrap(); (c.tile, c.range_dir) };
    let (dr, dc) = crate::systems::deploy::rotate(0, 1, dir);
    b.world.blocked_by[e as usize] = None;
    b.world.pos[e as usize] = (Fp::from_int(i64::from(tile.col + dc)), Fp::from_int(i64::from(tile.row + dr)));
    if let Some(a) = b.world.attack[o].as_mut() { a.timer.remaining = Fp::ZERO; }
    if b.world.op_state[o] == OP_BORN { b.world.op_state[o] = OP_IDLE; }
    b.world.op_cast[o] = None;
    let step = |b: &mut B| {
        b.operator_update(op);
        if let Some(id) = b.world.op_cast[o].as_ref().filter(|c| c.strike_due || c.end_due).and_then(|c| c.strike_co) {
            b.operator_strike_tick(id, op);
        }
    };
    b.sink.out.clear();
    let hp = b.world.hp[e as usize];
    step(&mut b);
    assert!(b.world.op_cast[o].is_some() && b.world.hp[e as usize] == hp, "the cast starts and waits for its attack event");
    let mut n = 0;
    while b.world.hp[e as usize] == hp {
        b.frame += 1;
        step(&mut b);
        n += 1;
        assert!(n < 60, "no hit");
    }
    assert_eq!(n, 23);
    let ev = events(&b);
    let hit = ev.iter().find(|x| x["kind"] == "damage_settle" && x["src"]["uid"] == json!(op)).expect("hit");
    let atk = b.world.stats[o].atk;
    assert_eq!(hit["logic"]["atk"].as_f64().unwrap(), atk.mul(Fp::from_ratio(3, 2)).to_f64());
}

#[test]
fn double_trait_spells_on_the_prefab_multi_melee_attack_events() {
    use crate::systems::combat::{OP_BORN, OP_IDLE};
    let Some(data) = data() else { return };
    // Device 06-08 (20261118-232745): Chen (char_010_chen) casts at 843 and
    // hits snsbr at 862 and 872 (19 and 29 frames), each at her full atk.
    let (mut b, op) = field(data, top(data, "char_010_chen", 0), 1);
    let (o, e) = (op as usize, b.live_enemies[0]);
    b.world.pos[e as usize] = b.world.pos[o];
    b.world.blocked_by[e as usize] = Some(op);
    b.world.block_seq[e as usize] = 0;
    if let Some(a) = b.world.attack[o].as_mut() { a.timer.remaining = Fp::ZERO; }
    if b.world.op_state[o] == OP_BORN { b.world.op_state[o] = OP_IDLE; }
    b.world.op_cast[o] = None;
    let step = |b: &mut B| {
        b.operator_update(op);
        if let Some(id) = b.world.op_cast[o].as_ref().filter(|c| c.strike_due || c.end_due).and_then(|c| c.strike_co) {
            b.operator_strike_tick(id, op);
        }
    };
    b.sink.out.clear();
    let mut hp = b.world.hp[e as usize];
    step(&mut b);
    assert!(b.world.op_cast[o].is_some() && b.world.hp[e as usize] == hp, "the cast starts and waits for its attack event");
    let mut hits = Vec::new();
    for n in 1..40 {
        b.frame += 1;
        step(&mut b);
        if b.world.hp[e as usize] != hp { hits.push(n); hp = b.world.hp[e as usize]; }
    }
    assert_eq!(hits, vec![19, 29]);
    let atk = b.world.stats[o].atk.to_f64();
    let settles: Vec<_> = events(&b).into_iter().filter(|x| x["kind"] == "damage_settle" && x["src"]["uid"] == json!(op)).collect();
    assert_eq!(settles.len(), 2);
    // The event rounds the FP atk (640.5000004 -> 640.5).
    assert!(settles.iter().all(|x| x["logic"]["atk"].as_f64().is_some_and(|v| (v - atk).abs() < 1e-3)), "atk {atk}: {settles:?}");
}

#[test]
fn shu_profession_aura_counts_and_buffs_allied_non_trap_characters_only() {
    let Some(data) = data() else { return };
    // char_2025_shu Talents/2 (TargetValidator targetSide 1, professionMask
    // 639). Device s6 (20261119-005219) f1058: shu_t_2[different_profession]
    // lands on headbr / thorns / shu; the enemy-side trap_109_smrbox keeps
    // 15000 / 15000. Here a fourth unit on the enemy side drops out while
    // the three allied professions keep it.
    let squad = ["char_2025_shu", "char_115_headbr", "char_293_thorns", "char_103_angel"].map(|c| top(data, c, 0)).to_vec();
    let (mut b, ops) = field_squad(data, squad, 1);
    let shu_buffs = |ev: &[Value], kind: &str, u: Uid| ev.iter().any(|x| x["kind"] == kind && x["dst"]["uid"] == json!(u) && x["logic"]["buff_key"].as_str().is_some_and(|k| k.starts_with("small_c:")) && x["src"]["uid"] == json!(ops[0]));
    let ev = events(&b);
    assert!(ops.iter().all(|&u| shu_buffs(&ev, "buff_add", u)), "four allied professions");
    b.sink.out.clear();
    b.world.side[ops[3] as usize] = crate::event::Side::Enemy;
    b.tick_small_c_talents();
    let ev = events(&b);
    assert!(shu_buffs(&ev, "buff_remove", ops[3]), "an enemy-side unit is not a target");
    assert!(ops[..3].iter().all(|&u| !shu_buffs(&ev, "buff_remove", u)), "three allied professions keep it");
}

#[test]
fn skill_hit_crowd_control_follows_the_prefab_buffs_and_the_text() {
    use crate::attributes::Attr;
    let Some(data) = data() else { return };
    // next attack: skill prefab MeleeAttack `_activeBuffs` [sluggish] + bb sluggish, text 并使目标停顿2.5秒
    let t = data.operator(&top(data, "char_133_mm", 0)).unwrap();
    assert!(t.refusals.is_empty(), "{:?}", t.refusals);
    let sk = t.skill.as_ref().unwrap();
    assert_eq!(sk.hit_cc.on_hit, vec![("sluggish".to_string(), Fp::from_data(2.5))]);
    let chen = data.operator(&top(data, "char_010_chen", 0)).unwrap();
    assert_eq!(chen.skill.as_ref().unwrap().hit_cc.on_hit, vec![("stun".to_string(), Fp::from_data(1.5))], "inline stun buff");
    // a probability stun (mm S2) stays refused
    assert_eq!(data.operator(&top(data, "char_133_mm", 1)).unwrap().skill.as_ref().unwrap().refusal.as_deref(), Some("comp:attack blackboard key prob"));
    let (mut b, op) = field(data, top(data, "char_133_mm", 0), 2);
    let (e, e2) = (b.live_enemies[0], b.live_enemies[1]);
    let ms = |b: &B, e: Uid| b.world.attrs[e as usize].get(Attr::MoveSpeed);
    // a sniper: the target in range, settled at once (C9 instant hit)

    b.world.pos[e as usize] = b.world.pos[op as usize];
    let (m0, m2) = (ms(&b, e), ms(&b, e2));
    attack_with_blocked(&mut b, op, &[e]);
    assert_eq!(ms(&b, e), m0, "a normal attack carries nothing");
    if let Some(o) = b.world.op[op as usize].as_mut() {
        o.skill.as_mut().expect("skill").sp = Fp::from_int(1000);
    }
    assert!(b.cast_skill(op, "manual"));
    let hits = attack_with_blocked(&mut b, op, &[e]);
    assert_eq!(hits.len(), 1);
    assert!(ms(&b, e) < m0, "sluggish (MOVE_SPEED FINAL_SCALER) on the hit target");
    assert_eq!(ms(&b, e2), m2, "others untouched");
    // through the projectile (lord ayer, not blocking: the ranged `_attack`):
    // the buffs land at the reach
    let (mut b, op) = field(data, top(data, "char_294_ayer", 0), 1);
    let e = b.live_enemies[0];
    b.world.pos[e as usize] = b.world.pos[op as usize];
    let m0 = ms(&b, e);
    if let Some(o) = b.world.op[op as usize].as_mut() {
        o.skill.as_mut().expect("skill").sp = Fp::from_int(1000);
    }
    assert!(b.cast_skill(op, "manual"));
    let hp = b.world.hp[e as usize];
    attack_with_blocked(&mut b, op, &[]);
    assert!(b.projectiles.is_empty(), "strict replacement refuses unhosted projectile-invalid lifecycle");
    assert_eq!(b.world.hp[e as usize], hp, "refusal has no damage");
    assert!(b.refused.iter().any(|(m,why)| *m == crate::backend::Mech::AttackCastTiming && why.contains("_waitForProjectileInvalid")));
    assert_eq!(ms(&b, e), m0, "refused replacement has no crowd-control output");

    attack_with_blocked(&mut b, op, &[]);
    // A retry uses the same refused replacement profile. It cannot also
    // produce the projectile/slow that the refusal above explicitly forbids.
    assert!(b.projectiles.is_empty(), "retry keeps the refused profile");
    assert_eq!(b.world.hp[e as usize], hp, "retry has no damage");
    assert_eq!(ms(&b, e), m0, "retry has no crowd-control output");
    // Duration skills now use the literal runtime and their text suites;
    // an obsolete native-host refusal is not a hit-control requirement.
}

#[test]
fn evade_talents_bind_the_prefab_template_with_the_talent_prob() {
    let Some(data) = data() else { return };
    // self: Talents/1 PassiveBuffAbility, template evade_magic, text 获得50%的法术闪避
    let t = data.operator(&top(data, "char_501_durin", 0)).unwrap();
    assert!(t.refusals.is_empty(), "{:?}", t.refusals);
    // C11-O: the PassiveBuffAbility `_buffs` template is bound by the
    // component interpreter (bind_buff), no talent_templates family
    assert_eq!(t.comp_talents.len(), 1);
    assert!(t.comp_talents[0].kind.buffs().iter().any(|x| x.graph.is_some() || !x.program.is_empty()), "evade_magic template bound");
    let (mut b, op) = field(data, top(data, "char_501_durin", 0), 1);
    let e = b.live_enemies[0];
    let n = 400;
    let magic = (0..n).filter(|_| b.buff_evades(e, op, DamageType::Magical)).count();
    let phys = (0..n).filter(|_| b.buff_evades(e, op, DamageType::Physical)).count();
    assert!(magic > n / 4 && magic < n * 3 / 4, "about half the magical packets dodged ({magic}/{n})");
    assert_eq!(phys, 0);
    // field aura: grani GlobalAuraAbility (professionMask PIONEER), template
    // evade_physical, 在场时，所有【先锋】职业干员获得N%的物理闪避
    let squad = vec![top(data, "char_220_grani", 0), top(data, "char_192_falco", 0), top(data, "char_150_snakek", 0)];
    let (mut b, ops) = field_squad(data, squad, 1);
    let e = b.live_enemies[0];
    let mut pairs = aura_targets(&b, ops[0]);
    pairs.sort();
    let mut want = vec![ops[0], ops[1]];
    want.sort();
    assert_eq!(pairs, want);
    let falco = (0..n).filter(|_| b.buff_evades(e, ops[1], DamageType::Physical)).count();
    let snakek = (0..n).filter(|_| b.buff_evades(e, ops[2], DamageType::Physical)).count();
    assert!(falco > 0 && snakek == 0, "{falco} {snakek}");
}

/// A7 census (count only): operators whose literal trait host
/// (`trait_combat_attack`, run before the prefab cast) still settles at once
/// although the Default mode has a prefab `_attack` slot with extracted
/// timing, i.e. none of the prefab yields in trait_combat_attack applies.
/// Template-level approximation (Default mode, potential 0 entry).
#[test]
#[ignore]
fn census_literal_trait_hosts_ahead_of_a_prefab_attack() {
    use crate::trait_combat::Kind;
    let Some(data) = data() else { return };
    let mut by_kind: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    let mut yielded = 0;
    let ids: Vec<String> = data.character_table.as_object().unwrap().keys().filter(|k| k.starts_with("char_")).cloned().collect();
    for cid in ids {
        let Some(sc) = crate::opcombo::entry(data, &cid, 0) else { continue };
        let Ok(t) = data.operator(&sc) else { continue };
        let Some(p) = t.trait_combat.as_ref() else { continue };
        let Ok(m) = crate::character_attack_flow::mode(&t.char_id, t.default_mode_index.map(usize::from)) else { continue };
        let Some(slot) = m.slot("_attack").ok().flatten() else { continue };
        let timed = crate::attack_timing::lookup(&t.char_id, &m.name, "Attack").is_some_and(|r| r.refused.is_none());
        if !timed { continue; }
        let trig = m.slot("_attackTrigger").ok().flatten().map(|s| s.class.as_str()) == Some("SelectorOrAlwaysTrigger");
        let yields = match p.kind {
            Kind::Slow => true,
            Kind::Lord => t.combat_split.is_some(),
            Kind::Chain => t.attack_hits.as_ref().is_some_and(|h| h.chain.is_some()),
            Kind::Aftershock => t.attack_hits.is_some(),
            Kind::Charge => trig,
            Kind::Scatter => t.area_melee.is_some(),
            Kind::Double => slot.class == "MultiMeleeAttack",
            _ => false,
        };
        if yields { yielded += 1; continue; }
        by_kind.entry(format!("{:?}", p.kind)).or_default().push(format!("{cid}({})", slot.class));
    }
    let n: usize = by_kind.values().map(Vec::len).sum();
    eprintln!("CENSUS ahead={n} yielded={yielded}");
    for (k, v) in &by_kind { eprintln!("CENSUS {k} {}: {}", v.len(), v.join(" ")); }
}

/// Device 03-08 (P3 trace 20261119-002714) f1611: enemy_1014_rogue_2's
/// Combat MultiMeleeAttack (`_splitDamage` 1, `_additionalTimes` 1, atk 450)
/// runs on the casting host and hits Bagpipe (def 382) for 34 =
/// (450 - 382) / 2: the calculated damage is split (Modifier.Split
/// after CreateDamageModifier ), not the atk (225 -> the 5% floor
/// 11.25 the host gave before).
#[test]
fn casting_host_split_damage_divides_the_calculated_damage() {
    let Some(data) = data() else { return };
    let p = std::env::var("AK_B1_SNAPSHOT").unwrap_or_default();
    let Ok(text) = std::fs::read_to_string(p) else { return };
    let s: Snapshot = serde_json::from_str(&text).unwrap();
    let mut b = Battle::new(data, &s, JsonlSink::new(Vec::new()), false).unwrap();
    while b.frame < 1612 && b.outcome.is_none() { b.tick(); }
    let ev = events(&b);
    let hit = ev.iter().find(|x| x["kind"] == "damage_settle" && x["src"]["class"] == "enemy_1014_rogue_2" && x["dst"]["class"] == "char_222_bpipe").expect("rogue_2 hits bagpipe");
    assert_eq!(hit["frame"], json!(1611));
    assert_eq!(hit["logic"]["atk"].as_f64(), Some(450.0));
    assert_eq!(hit["logic"]["def"].as_f64(), Some(382.0));
    assert_eq!(hit["logic"]["stages"]["hp_damage"].as_f64(), Some(34.0));
}

/// A7 B1 path census (no behaviour change): for every unit of the six B1
/// jobs, which host its normal attack / skill / talents / trait take
/// (prefab-native, literal text plan, refused). Writes
/// b1-path-census.json; the attack timing,
/// event times and the mismatch intersection are joined outside (A7
/// b1-path-census.md). B1_SNAP_DIR overrides the snapshot directory.
#[test]
#[ignore]
fn b1_path_census() {
    use crate::trait_combat::Kind;
    let Some(data) = data() else { return };
    let snap_dir = std::env::var("B1_SNAP_DIR").map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from("."));
    // Top-level fields of a pretty Debug that hold something.
    let set_fields = |dbg: String| -> Vec<String> {
        dbg.lines().filter_map(|l| {
            let rest = l.strip_prefix("    ")?;
            if rest.starts_with(' ') { return None; }
            let (k, v) = rest.split_once(": ")?;
            let v = v.trim_end_matches(',');
            (!matches!(v, "None" | "[]" | "false" | "0" | "{}" | "0.0" | "\"\"")).then(|| k.to_string())
        }).collect()
    };
    let short = |s: String| -> String { s.chars().take(160).collect() };
    let mut jobs = Vec::new();
    for n in 1..=6 {
        let p = snap_dir.join(format!("b1-s{n}-g.snapshot.json"));
        let Ok(text) = std::fs::read_to_string(&p) else { jobs.push(json!({"job": n, "error": format!("no {}", p.display())})); continue };
        let s: Snapshot = serde_json::from_str(&text).expect("snapshot");
        let b = match Battle::new(data, &s, JsonlSink::new(Vec::new()), false) {
            Ok(b) => b,
            Err(e) => { jobs.push(json!({"job": n, "error": e})); continue }
        };
        let ops: Vec<Value> = b.ops.iter().map(|t| {
            let mode = crate::character_attack_flow::mode(&t.char_id, t.default_mode_index.map(usize::from)).ok();
            let slot = |k: &str| mode.and_then(|m| m.slot(k).ok().flatten()).map(|s| json!({"path": s.path, "class": s.class}));
            let attack_class = mode.and_then(|m| m.slot("_attack").ok().flatten()).map(|s| s.class.clone());
            let trig = mode.and_then(|m| m.slot("_attackTrigger").ok().flatten()).map(|s| s.class.as_str()) == Some("SelectorOrAlwaysTrigger");
            let yields = t.trait_combat.as_ref().map(|p| match p.kind {
                Kind::Slow => attack_class.is_some(),
                Kind::Lord => t.combat_split.is_some(),
                Kind::Chain => t.attack_hits.as_ref().is_some_and(|h| h.chain.is_some()),
                Kind::Aftershock => t.attack_hits.is_some(),
                Kind::Charge => trig,
                Kind::Scatter => t.area_melee.is_some(),
                Kind::Double => attack_class.as_deref() == Some("MultiMeleeAttack"),
                _ => false,
            });
            let skill = t.skill.as_ref().map(|sk| json!({
                "id": sk.skill_id, "prefab_id": sk.prefab_id, "family": sk.family.label(),
                "refusal": sk.refusal, "text_unresolved": sk.text_unresolved,
                "plan_fields": sk.prefab.as_ref().map(|p| set_fields(format!("{:#?}", p))),
                "text_diffs": t.skill_text_diffs, "switch": t.skill_switch,
            }));
            json!({
                "char_id": t.char_id, "profession": t.profession, "sub_profession": t.sub_profession,
                "default_mode": mode.map(|m| m.name.clone()),
                "attack": slot("_attack"), "combat": slot("_combat"),
                "trait": {
                    "combat": t.trait_combat.as_ref().map(|p| format!("{:?}", p.kind)), "yields": yields,
                    "support": t.support_trait.as_ref().map(|p| format!("{:?}", p.kind)),
                    "summon": t.summon_trait.is_some(),
                    "area_melee": t.area_melee.is_some(), "attack_hits": t.attack_hits.is_some(), "combat_split": t.combat_split.is_some(),
                },
                "skill": skill,
                "talents": {
                    "comp": t.comp_talents.iter().map(|c| format!("{}#{}", c.path, c.class)).collect::<Vec<_>>(),
                    "passive": t.passive_talents.len(), "small_a": t.small_a_talents.len(), "small_b": t.small_b_talents.len(),
                    "small_c": t.small_c_talents.len(), "misc": t.misc_talents.len(), "aura": t.aura_talents.len(), "global": t.global_talents.len(),
                    "text_diffs": t.talent_text_diffs,
                },
                "refusals": t.refusals.iter().map(|(m, w)| short(format!("{m:?}: {w}"))).collect::<Vec<_>>(),
            })
        }).collect();
        let enemies: Vec<Value> = b.level.enemies.iter().map(|e| json!({
            "key": e.key, "prefab": e.prefab,
            "abilities": e.abilities,
            "talents": e.talents.iter().map(|x| short(format!("{x:?}"))).collect::<Vec<_>>(),
            "talent_refused": e.talent_refused, "talent_done": e.talent_done,
            "skills": e.skills.iter().map(|x| short(format!("{x:?}"))).collect::<Vec<_>>(),
            "skill_refused": e.skill_refused,
            "comp": e.comp.abilities.iter().map(|c| format!("{}#{}", c.path, c.class)).collect::<Vec<_>>(),
            "comp_refused": e.comp.refused, "comp_refused_attacks": e.comp.refused_attacks,
        })).collect();
        jobs.push(json!({"job": n, "level": s.level_id, "ops": ops, "enemies": enemies}));
    }
    let out = std::env::var("AK_B1_CENSUS_OUT").unwrap_or_else(|_| "b1-path-census.json".into());
    std::fs::write(out, serde_json::to_string_pretty(&json!({"snap_dir": snap_dir.display().to_string(), "jobs": jobs})).unwrap()).unwrap();
    eprintln!("B1CENSUS wrote {out}");
}
