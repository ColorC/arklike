//! C51: PassiveAttachmentAbility on an operator -- `_probKey`, `_targetValidator` and the family mask
//! (AbilityAttachment.Apply ), through the lent-talent path a Limbus accessory uses
//! (snapshot operatorBuffs.abilities -> operator_buffs::attach_operator_abilities). Texas carries
//! the lent talent and fights ro1_n_1_1 alone; every enemy whose hp drops was hit by her normal attack.
use crate::c10o_tests::{data, top, B};
use crate::component::CKind;
use crate::world::Uid;
use serde_json::{json, Value};

fn count_buff(b: &B, u: Uid, key: &str) -> usize {
    b.buffs.by_owner.get(u as usize).map_or(0, |l| l.iter().filter(|&&x| !b.buffs.insts[x as usize].finished && b.buffs.specs[b.buffs.insts[x as usize].spec as usize].key == key).count())
}

/// `from`'s talent 1, top candidate, with `prob` overridden (gen_content.py writes the same row).
fn lent(from: &str, prob: Option<f64>) -> Value {
    let d = data().expect("local gamedata");
    let mut cand = d.character_table[from]["talents"][0]["candidates"].as_array().unwrap().last().unwrap().clone();
    if let Some(p) = prob {
        for e in cand["blackboard"].as_array_mut().unwrap() {
            if e["key"] == "prob" {
                e["value"] = json!(p);
            }
        }
    }
    json!({"fromChar": from, "talentIndex": 0, "candidate": cand})
}

fn battle(ability: Value) -> B {
    let d = data().expect("local gamedata");
    let id = "char_102_texas";
    let mut s: crate::snapshot::Snapshot = serde_json::from_value(json!({
        "schema": crate::snapshot::SCHEMA, "stageId": "ro1_n_1_1", "levelId": "Obt/Roguelike/RO1/level_rogue1_1-1", "difficulty": "NORMAL",
        "roguelikeInput": {"shield": 0, "hp": 9999, "maxHp": 9999, "meta": {"zoneType": 0, "topicId": "rogue_1", "seed": 1}},
        "squad": [], "deployScript": [], "maxTicks": 36000,
        "operatorBuffs": [{"char": id, "buffs": [], "abilities": [ability]}]
    })).unwrap();
    s.squad = vec![top(d, id, 0)];
    let b0 = crate::battle::Battle::new(d, &s, crate::event::JsonlSink::new(Vec::new()), false).expect("battle");
    s.deploy_script = crate::sweep::auto_deploy(&b0.level, &b0.ops);
    let b: B = crate::battle::Battle::new(d, &s, crate::event::JsonlSink::new(Vec::new()), false).expect("battle");
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    b
}

/// (enemy hits observed, hits whose target carried `key` right after) over the first `want` hits.
fn hits(b: &mut B, key: &str, want: u32) -> (u32, u32) {
    let (mut n, mut with) = (0, 0);
    for _ in 0..36000 {
        let before: Vec<(Uid, crate::fp::Fp)> = b.live_enemies.iter().map(|&u| (u, b.world.hp[u as usize])).collect();
        b.tick();
        for (u, hp) in before {
            if b.world.alive[u as usize] && b.world.hp[u as usize] < hp {
                n += 1;
                if count_buff(b, u, key) > 0 {
                    with += 1;
                }
            }
        }
        if n >= want || b.outcome.is_some() {
            break;
        }
    }
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    (n, with)
}

/// ethan talent 1 (`_targetFamilyMask` 1, `_probKey` prob): Dice(prob) per hit target.
#[test]
fn attachment_prob_key_rolls_per_hit() {
    if data().is_none() {
        return;
    }
    let mut b = battle(lent("char_355_ethan", Some(1.0)));
    let (n, with) = hits(&mut b, "ethan_t_1", 6);
    assert!(n >= 6 && with == n, "prob 1: {with}/{n}");
    let mut b = battle(lent("char_355_ethan", Some(0.0)));
    let (n, with) = hits(&mut b, "ethan_t_1", 6);
    assert!(n >= 6 && with == 0, "prob 0: {with}/{n}");
    // GetFloatOrDefault(key, -1): a negative prob applies every hit without a roll.
    let mut b = battle(lent("char_355_ethan", Some(-1.0)));
    let (n, with) = hits(&mut b, "ethan_t_1", 6);
    assert!(n >= 6 && with == n, "prob -1: {with}/{n}");
}

/// spot talent 1 (`_targetFamilyMask` 15, validator targetSide 1 = the owner's side): an enemy hit
/// is refused by the validator; the same ability with targetSide 2 lands on every enemy hit.
#[test]
fn attachment_target_validator_filters_hit_targets() {
    if data().is_none() {
        return;
    }
    let mut b = battle(lent("char_284_spot", None));
    let (n, with) = hits(&mut b, "spot_t_1", 6);
    assert!(n >= 6 && with == 0, "ally-side validator: {with}/{n}");
    let mut b = battle(lent("char_284_spot", None));
    let mut flipped = 0;
    for t in b.comp_abs.iter_mut() {
        for a in std::sync::Arc::make_mut(t).iter_mut() {
            if let CKind::AttachOnHit { gate: Some(g), .. } = &mut a.kind {
                let g = std::sync::Arc::make_mut(g);
                let v = g.validator.as_mut().expect("spot carries a validator");
                assert!(v.filter.same_side);
                v.filter.same_side = false;
                flipped += 1;
            }
        }
    }
    assert_eq!(flipped, 1);
    let (n, with) = hits(&mut b, "spot_t_1", 6);
    assert!(n >= 6 && with == n, "other-side validator: {with}/{n}");
}

/// Every operator talent compiled the way a lent talent is (top candidate, no skill mode): the
/// on-hit attachments it yields, or the refusal naming PassiveAttachmentAbility. The talents only the
/// old option gate refused (probKey / validator / mask 1) must now compile.
#[test]
fn lent_attachment_talents_compile() {
    let Some(d) = data() else { return };
    let mut ok = Vec::new();
    let mut refused = Vec::new();
    for (cid, ch) in d.character_table.as_object().unwrap() {
        for (i, t) in ch["talents"].as_array().into_iter().flatten().enumerate() {
            let Some(cand) = t["candidates"].as_array().and_then(|c| c.last()) else { continue };
            match crate::opcomp::compile_talent(cand, cid, i, None) {
                Some(Ok(p)) => {
                    if p.abilities.iter().any(|a| matches!(a.kind, CKind::AttachOnHit { gate: Some(_), .. })) {
                        ok.push(format!("{cid}#{}", i + 1));
                    }
                }
                Some(Err(e)) if e.contains("PassiveAttachment") => refused.push(format!("{cid}#{}: {e}", i + 1)),
                _ => {}
            }
        }
    }
    eprintln!("ATTACH_OK {} {:?}\nATTACH_REFUSED {} {:?}", ok.len(), ok, refused.len(), refused);
    for want in ["char_355_ethan#1", "char_253_greyy#1", "char_4025_aprot2#2", "char_284_spot#1"] {
        assert!(ok.iter().any(|x| x == want), "{want}: {refused:?}");
    }
}

fn atk_down_row() -> Value {
    json!({"buffKey": "c51_atk_down", "templateKey": "empty", "blackboard": [],
        "attributes": {"attributeModifiers": [{"attributeType": 1, "formulaItem": 0, "value": -5.0, "loadFromBlackboard": false}], "abnormalFlags": []},
        "lifeTimeType": 1, "lifeTime": 5.0, "maxStackCnt": 3, "maxValidStackCnt": -1, "overrideType": 1, "overrideKey": null, "disableOverride": false,
        "triggerLifeType": 0, "triggerCnt": 0, "triggerInterval": -1.0, "waitFirstTriggerInterval": true, "firstTriggerInterval": -1.0,
        "isDurableBuff": false, "onEventPriority": 0, "overrideOnEventPriority": false, "priority": -1, "statusResistable": -254})
}

fn authored(validator: Option<Value>) -> Value {
    let mut opts = json!({"_targetFamilyMask": 1});
    if let Some(v) = validator {
        opts["_targetValidator"] = v;
    }
    json!({"class": "PassiveAttachmentAbility", "opts": opts, "blackboard": [], "buffs": [atk_down_row()]})
}

/// An authored PassiveAttachmentAbility (operatorBuffs.abilities with `class`): each hit adds its row to
/// the target -- ATK -5 for 5 s, STACK up to 3 -- so the k-th hit on one enemy leaves it at -5 * min(k, 3).
#[test]
fn authored_attachment_stacks_on_each_hit_target() {
    if data().is_none() {
        return;
    }
    let mut b = battle(authored(None));
    let mut seen: std::collections::BTreeMap<Uid, (crate::fp::Fp, i64)> = Default::default();
    let mut checked = 0;
    for _ in 0..36000 {
        let before: Vec<(Uid, crate::fp::Fp, crate::fp::Fp)> = b.live_enemies.iter()
            .map(|&u| (u, b.world.hp[u as usize], b.world.attrs[u as usize].get(crate::attributes::Attr::Atk))).collect();
        b.tick();
        for (u, hp, def) in before {
            if b.world.alive[u as usize] && b.world.hp[u as usize] < hp {
                let e = seen.entry(u).or_insert((def, 0));
                e.1 += 1;
                let want = e.0 - crate::fp::Fp::from_int(5 * e.1.min(3));
                assert_eq!(b.world.attrs[u as usize].get(crate::attributes::Attr::Atk), want, "enemy {u} hit {}", e.1);
                assert!(count_buff(&b, u, "c51_atk_down") == 1);
                checked += 1;
            }
        }
        if seen.values().any(|e| e.1 >= 4) && checked >= 6 || b.outcome.is_some() {
            break;
        }
    }
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    assert!(seen.values().any(|e| e.1 >= 4), "no enemy took four hits: {seen:?}");
}

/// The validator's advanced abnormal filters (TargetOptions._VerifyAdvanced): containSomeAbnormalFlags STUNNED
/// refuses every unstunned hit target, excludeSomeAbnormalFlags STUNNED lets each through.
#[test]
fn authored_attachment_abnormal_filters() {
    if data().is_none() {
        return;
    }
    let opts = |contain: bool| json!({"class": "TargetValidator", "_targetOptions": {"targetSide": 2, "targetMotion": 3, "targetCategory": 1,
        "enableAdvancedOptions": 1, "containSomeAbnormalFlags": i64::from(contain), "containAbnormalFlag": "STUNNED",
        "excludeSomeAbnormalFlags": i64::from(!contain), "excludeAbnormalFlag": "STUNNED"}});
    let mut b = battle(authored(Some(opts(true))));
    let (n, with) = hits(&mut b, "c51_atk_down", 6);
    assert!(n >= 6 && with == 0, "contain STUNNED: {with}/{n}");
    let mut b = battle(authored(Some(opts(false))));
    let (n, with) = hits(&mut b, "c51_atk_down", 6);
    assert!(n >= 6 && with == n, "exclude STUNNED: {with}/{n}");
}

/// One authored row on `template` with `bb`, compiled through the attachment path, added `k` times to an enemy:
/// the hp each 10000-point magic packet from a probe takes off before the k-th add.
fn taken_after_layers(template: &str, bb: Value, extra: Value, layers: usize) -> Vec<f64> {
    let mut b = battle(authored(None));
    let r = loop {
        if let Some(&u) = b.live_enemies.first() { break u; }
        b.tick();
        assert!(b.outcome.is_none());
    };
    let mut row = atk_down_row();
    row["buffKey"] = json!(format!("c51_{template}"));
    row["templateKey"] = json!(template);
    row["attributes"]["attributeModifiers"] = json!([]);
    row["blackboard"] = bb;
    for (k, v) in extra.as_object().unwrap() { row[k] = v.clone(); }
    let (_, specs) = b.authored_attachment(&json!({"class": "PassiveAttachmentAbility", "opts": {"_targetFamilyMask": 1}, "blackboard": [], "buffs": [row]}))
        .expect("the row compiles on the attachment path");
    use crate::attributes::{Attr, AttrSet, N_ATTR};
    let mut raw = [crate::fp::Fp::ZERO; N_ATTR];
    raw[Attr::MaxHp.idx()] = crate::fp::Fp::from_int(1_000_000);
    raw[Attr::Atk.idx()] = crate::fp::Fp::from_int(100);
    raw[Attr::AttackSpeed.idx()] = crate::fp::Fp::from_int(100);
    raw[Attr::BaseAttackTime.idx()] = crate::fp::Fp::ONE;
    let p = b.world.spawn(crate::event::Side::Ally, 0, b.world.pos[r as usize], AttrSet::new(raw));
    b.buffs.ensure_owner(p);
    b.world.hp[r as usize] = crate::fp::Fp::from_int(1_000_000);
    let mut out = Vec::new();
    for _ in 0..=layers {
        let hp = b.world.hp[r as usize];
        b.deal_damage(p, r, crate::fp::Fp::from_int(10000), crate::data::DamageType::Magical, crate::fp::Fp::ZERO, crate::fp::Fp::ZERO);
        out.push((hp - b.world.hp[r as usize]).to_f64());
        b.add_buff(specs[0], r, Some(p)).expect("added");
    }
    out
}

/// Stackable taken-damage rows on the attachment path (DamageScale `_isStackable`, C49): vulnerability as
/// enemy_etouch_dmg_resist with per_damage_resistance -0.1 (1 - (-0.1) n: +10% a layer, no cap) and guard as
/// enemy_fireseed with damage_resistance 0.3 and maxValidStackCnt 3 (1 - 0.3 min(n, 3): -30% a layer, 90% at most).
#[test]
fn attachment_rows_carry_stackable_taken_damage() {
    if data().is_none() {
        return;
    }
    let v = taken_after_layers("enemy_etouch_dmg_resist", json!([{"key": "per_damage_resistance", "value": -0.1}]), json!({"overrideType": 1, "maxStackCnt": 99}), 4);
    eprintln!("VULN {v:?}");
    assert!(v[0] > 10.0, "{v:?}");
    for (n, d) in v.iter().enumerate() {
        assert!((d - v[0] * (1.0 + 0.1 * n as f64)).abs() < v[0] * 0.01, "vulnerability layer {n}: {v:?}");
    }
    let g = taken_after_layers("enemy_fireseed", json!([{"key": "damage_resistance", "value": 0.3}]), json!({"overrideType": 1, "maxStackCnt": 99, "maxValidStackCnt": 3}), 5);
    eprintln!("GUARD {g:?}");
    assert!(g[0] > 10.0, "{g:?}");
    for (n, d) in g.iter().enumerate() {
        assert!((d - g[0] * (1.0 - 0.3 * n.min(3) as f64)).abs() < g[0] * 0.01, "guard layer {n}: {g:?}");
    }
}

/// The hp one authored row on `template` takes off an enemy when the attachment adds it (its ON_BUFF_START),
/// source = a probe ally with atk 100; and the enemy's magic resistance / def at that moment.
fn start_damage(template: &str, bb: Value) -> (f64, f64, f64) {
    let mut b = battle(authored(None));
    let r = loop {
        if let Some(&u) = b.live_enemies.first() { break u; }
        b.tick();
        assert!(b.outcome.is_none());
    };
    let mut row = atk_down_row();
    row["buffKey"] = json!(format!("c51_{template}"));
    row["templateKey"] = json!(template);
    row["attributes"]["attributeModifiers"] = json!([]);
    row["blackboard"] = bb;
    row["lifeTimeType"] = json!(0);
    let (_, specs) = b.authored_attachment(&json!({"class": "PassiveAttachmentAbility", "opts": {"_targetFamilyMask": 1}, "blackboard": [], "buffs": [row]}))
        .unwrap_or_else(|e| panic!("{template}: {e}"));
    use crate::attributes::{Attr, AttrSet, N_ATTR};
    let mut raw = [crate::fp::Fp::ZERO; N_ATTR];
    raw[Attr::MaxHp.idx()] = crate::fp::Fp::from_int(1_000_000);
    raw[Attr::Atk.idx()] = crate::fp::Fp::from_int(1000);
    raw[Attr::AttackSpeed.idx()] = crate::fp::Fp::from_int(100);
    raw[Attr::BaseAttackTime.idx()] = crate::fp::Fp::ONE;
    let p = b.world.spawn(crate::event::Side::Ally, 0, b.world.pos[r as usize], AttrSet::new(raw));
    b.buffs.ensure_owner(p);
    b.world.hp[r as usize] = crate::fp::Fp::from_int(1_000_000);
    let hp = b.world.hp[r as usize];
    let refused = b.refused.len();
    // IMMEDIATELY: the row starts (ON_BUFF_START) and finishes at once, so nothing stays to return.
    let _ = b.add_buff(specs[0], r, Some(p));
    assert_eq!(b.refused.len(), refused, "{template}: {:?}", b.refused);
    ((hp - b.world.hp[r as usize]).to_f64(), b.world.attrs[r as usize].get(Attr::MagicResistance).to_f64(), b.world.attrs[r as usize].get(Attr::Def).to_f64())
}

/// Extra damage on hit through original ON_BUFF_START templates: a fixed amount (instant_damage_magic[buff],
/// instant_damage_pure; magic against the enemy's resistance with the 5% floor).
#[test]
fn attachment_rows_deal_extra_damage_on_start() {
    if data().is_none() {
        return;
    }
    let (d, res, _) = start_damage("instant_damage_magic[buff]", json!([{"key": "damage", "value": 500.0}]));
    eprintln!("MAGIC500 {d} res {res}");
    assert!((d - (500.0 * (1.0 - res / 100.0)).max(25.0)).abs() < 1.0, "fixed magic 500: {d} res {res}");
    let (d, _, _) = start_damage("instant_damage_pure", json!([{"key": "damage", "value": 500.0}]));
    eprintln!("PURE500 {d}");
    assert!((d - 500.0).abs() < 1.0, "fixed pure 500: {d}");
}

/// Extra damage on hit as a share of the wearer's ATK through original ON_BUFF_START DamageViaAttr templates
/// (BUFF_OWNER <- BUFF_SOURCE, ATK x bb atk_scale): rogue_3_damageViaDef[pure] (true), enemy_dylnpp_t[damage]
/// (magic, against the enemy's resistance with the 5% floor), enemy_dyjsfg_t[aoe_damage] (physical, against def).
/// Source atk 1000, atk_scale 0.15 -> 150 before defences.
#[test]
fn attachment_rows_deal_atk_ratio_damage_on_start() {
    if data().is_none() {
        return;
    }
    let bb = json!([{"key": "atk_scale", "value": 0.15}]);
    let (d, _, _) = start_damage("rogue_3_damageViaDef[pure]", bb.clone());
    eprintln!("ATK15_PURE {d}");
    assert!((d - 150.0).abs() < 1.0, "true 15% atk: {d}");
    let (d, res, _) = start_damage("enemy_dylnpp_t[damage]", bb.clone());
    eprintln!("ATK15_MAGIC {d} res {res}");
    assert!((d - (150.0 * (1.0 - res / 100.0)).max(7.5)).abs() < 1.0, "magic 15% atk: {d} res {res}");
    let (d, _, def) = start_damage("enemy_dyjsfg_t[aoe_damage]", bb);
    eprintln!("ATK15_PHYS {d} def {def}");
    assert!((d - (150.0 - def).max(7.5)).abs() < 1.0, "physical 15% atk: {d} def {def}");
}

fn enemy_opts() -> Value {
    json!({"targetSide": 2, "targetMotion": 3, "targetCategory": 1})
}

/// The first live enemy of a Texas battle, a probe ally next to it, and the gate of an authored attachment
/// with `validator`; `mark` is the spec of an authored INFINITY row keyed c52_mark.
fn gate_bench(validator: Value) -> (B, Uid, Uid, std::sync::Arc<crate::component::AttachGate>, crate::buff::SpecId) {
    let mut b = battle(authored(None));
    let r = loop {
        if let Some(&u) = b.live_enemies.first() { break u; }
        b.tick();
        assert!(b.outcome.is_none());
    };
    let (gate, _) = b.authored_attachment(&json!({"class": "PassiveAttachmentAbility", "opts": {"_targetFamilyMask": 1, "_targetValidator": validator}, "blackboard": [], "buffs": [atk_down_row()]}))
        .expect("the validator compiles");
    let mut row = atk_down_row();
    row["buffKey"] = json!("c52_mark");
    row["attributes"]["attributeModifiers"] = json!([]);
    row["lifeTimeType"] = json!(2);
    let (_, mark) = b.authored_attachment(&json!({"class": "PassiveAttachmentAbility", "opts": {"_targetFamilyMask": 1}, "blackboard": [], "buffs": [row]})).unwrap();
    use crate::attributes::{Attr, AttrSet, N_ATTR};
    let mut raw = [crate::fp::Fp::ZERO; N_ATTR];
    raw[Attr::MaxHp.idx()] = crate::fp::Fp::from_int(1000);
    raw[Attr::Atk.idx()] = crate::fp::Fp::from_int(100);
    let p = b.world.spawn(crate::event::Side::Ally, 0, b.world.pos[r as usize], AttrSet::new(raw));
    b.buffs.ensure_owner(p);
    (b, p, r, gate, mark[0])
}

/// MultiTargetValidator (OR) over a FilterBuffTargetValidator (target carries a buff by key, as 停顿 =
/// sluggish) and a TargetValidator whose advanced options require STUNNED: the hit target passes with either
/// and fails with neither; `_invertedValidators` under AND passes only without the buff.
#[test]
fn authored_multi_validator_combines_buff_and_abnormal() {
    if data().is_none() {
        return;
    }
    let stunned = json!({"class": "TargetValidator", "_targetOptions": {"targetSide": 2, "targetMotion": 3, "targetCategory": 1,
        "enableAdvancedOptions": 1, "containSomeAbnormalFlags": 1, "containAbnormalFlag": "STUNNED"}});
    let marked = json!({"class": "FilterBuffTargetValidator", "_targetOptions": enemy_opts(), "_buffs": ["c52_mark"], "_excludeKey": 0, "_filterBuffSource": 0, "_hostAsTarget": 0});
    let or = json!({"class": "MultiTargetValidator", "_targetOptions": enemy_opts(), "_isAnd": 0, "_validators": [marked.clone(), stunned]});
    let (mut b, p, r, g, mark) = gate_bench(or);
    let bit = crate::buff::abn_from_native(0).expect("STUNNED bit");
    assert!(!b.attach_gate_passes(p, r, &g, 1), "neither");
    b.world.abnormal[r as usize] |= bit;
    assert!(b.attach_gate_passes(p, r, &g, 1), "stunned");
    b.world.abnormal[r as usize] &= !bit;
    assert!(!b.attach_gate_passes(p, r, &g, 1), "stun cleared");
    b.add_buff(mark, r, Some(p)).expect("mark added");
    assert!(b.attach_gate_passes(p, r, &g, 1), "marked");
    let not_marked = json!({"class": "MultiTargetValidator", "_targetOptions": enemy_opts(), "_isAnd": 1, "_invertedValidators": [marked]});
    let (mut b, p, r, g, mark) = gate_bench(not_marked);
    assert!(b.attach_gate_passes(p, r, &g, 1), "inverted, unmarked");
    b.add_buff(mark, r, Some(p)).expect("mark added");
    assert!(!b.attach_gate_passes(p, r, &g, 1), "inverted, marked");
}

/// AdvancedEnemyValidator `_checkIsBlockedByOwner`: only a target blocked by the attachment's owner passes
/// (攻击阻挡的敌人).
#[test]
fn authored_validator_blocked_by_owner() {
    if data().is_none() {
        return;
    }
    let v = json!({"class": "AdvancedEnemyValidator", "_targetOptions": enemy_opts(), "_enemyLevelMask": 7, "_motionMask": 3,
        "_allowNoneApplyWay": 1, "_applyWay": 3, "_checkIsBlockedByOwner": 1});
    let (mut b, p, r, g, _) = gate_bench(v);
    b.world.blocked_by[r as usize] = None;
    assert!(!b.attach_gate_passes(p, r, &g, 1), "not blocked");
    b.world.blocked_by[r as usize] = Some(p);
    assert!(b.attach_gate_passes(p, r, &g, 1), "blocked by the owner");
    b.world.blocked_by[r as usize] = Some(r);
    assert!(!b.attach_gate_passes(p, r, &g, 1), "blocked by someone else");
}
