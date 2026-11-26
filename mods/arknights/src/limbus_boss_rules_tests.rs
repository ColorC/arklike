//! Unit rule triggers for the fan bosses (line C, 11-22): the trigger table,
//! `ep_burst` / `controlled` with `selfMaxHpRatio` against a `damageTakenFrom:
//! "others"` x0 row, `device`, `count` with `endBuffs`, and `attackTypes`
//! drawn from the battle's seeded random source (a replay is identical);
//! shared HP through the native damage transfer row on an `aura` with `keys`.
//! On a vanilla RO1 1-1 slime; nothing here is in vanilla input.
use crate::c10e_tests::data;
use crate::session::{Operation, Session};
use crate::snapshot::Snapshot;
use crate::unit_rules::{DeviceEvent, When, TRIGGERS};
use crate::world::Uid;
use serde_json::{json, Value};

const SLIME: &str = "enemy_1007_slime";

fn row(key: &str, extra: Value) -> Value {
    let mut v = json!({"buffKey": key, "attributes": {"attributeModifiers": [], "abnormalFlags": null,
        "abnormalImmunes": null, "abnormalAntis": null, "abnormalCombos": null, "abnormalComboImmunes": null},
        "loadFromDB": false, "isDurableBuff": false, "isDamageMissable": false, "isSilenceable": false, "isStunnable": false,
        "isFreezable": false, "isLevitatable": false, "isGroundBoundable": false, "statusResistable": -254, "templateKey": "empty",
        "disableOverride": false, "overrideKey": null, "overrideType": 0, "maxStackCnt": 1, "refreshRemainingTimeWhenStackMax": false,
        "clearAllStackCntWhenTimeUp": false, "maxValidStackCnt": -1, "independentCharacterSource": false, "overrideEffectKey": null,
        "overrideOnEventPriority": false, "onEventPriority": 0, "audioSignal": null, "lifeTimeType": -2147483646,
        "takeSnapshotWhenExtend": false, "durationKey": null, "remainingTimeKey": null, "lifeTime": 0.0, "triggerLifeType": 0,
        "triggerCnt": 0, "triggerInterval": -1.0, "waitFirstTriggerInterval": true, "firstTriggerInterval": -1.0, "priority": -1,
        "priorityBBKeys": [], "stripBlackboardParamsWithBuffKey": false, "blackboard": [], "enableInitDirectionFromSource": false});
    for (k, x) in extra.as_object().unwrap() {
        v[k] = x.clone();
    }
    v
}

fn session(rules: Value, finish: Value) -> Option<Session> {
    let d = data()?;
    let mut v: Value = serde_json::from_str(include_str!("../../ak_game/fixtures/ro1_n_1_1.skill-squad.snapshot.json")).unwrap();
    for k in ["deployScript", "skillScript", "retreatScript"] {
        v[k] = json!([]);
    }
    v["unitRules"] = rules;
    v["finishRules"] = finish;
    let snap: Snapshot = serde_json::from_value(v).unwrap();
    Some(Session::new(d, &snap, &json!({})).unwrap())
}

fn slimes(s: &Session) -> Vec<Uid> {
    let b = &s.battle;
    b.live_enemies.iter().copied().filter(|&u| b.world.alive[u as usize] && b.world.enemy[u as usize].is_some_and(|e| b.level.enemies[e.template as usize].key == SLIME)).collect()
}

/// Step until a slime is on the field (plus `extra` frames).
fn first_slime(s: &mut Session, extra: u32) -> Uid {
    while slimes(s).is_empty() {
        assert!(s.battle.outcome.is_none() && s.battle.frame < 20000, "no slime");
        s.step(1).unwrap();
    }
    let u = slimes(s)[0];
    s.step(extra).unwrap();
    u
}

fn holds(s: &Session, u: Uid, key: &str) -> bool {
    let b = &s.battle;
    b.buffs.by_owner.get(u as usize).is_some_and(|l| l.iter().any(|&x| {
        let i = &b.buffs.insts[x as usize];
        !i.finished && b.buffs.specs[i.spec as usize].key == key
    }))
}

fn hp(s: &Session, u: Uid) -> f64 {
    s.battle.world.hp[u as usize].to_f64()
}

#[test]
fn triggers_table_is_whole() {
    // A new When without a row fails to compile here.
    fn index(w: When) -> usize {
        match w {
            When::Hit => 0, When::HpBelow => 1, When::Blocked => 2, When::Unblocked => 3, When::Aura => 4,
            When::Interval => 5, When::ChargeFull => 6, When::ChargeEmpty => 7, When::Reborn => 8, When::Kill => 9,
            When::EpBurst => 10, When::Controlled => 11, When::Device => 12, When::Count => 13,
        }
    }
    assert_eq!(TRIGGERS.len(), 14);
    for (i, (w, name, what)) in TRIGGERS.iter().enumerate() {
        assert_eq!(index(*w), i, "{name}");
        assert_eq!(serde_json::to_value(w).unwrap(), json!(name));
        assert_eq!(w.row().1, *name);
        assert!(!what.is_empty());
    }
}

/// The marksman: ordinary damage x0 (every packet but its own), an element
/// burst or a control start on it costs 5% of its max HP.
#[test]
fn burst_and_control_cost_max_hp_through_a_zero_taken_row() {
    let stun = json!({"attributeModifiers": [], "abnormalFlags": ["STUNNED"], "abnormalImmunes": null, "abnormalAntis": null, "abnormalCombos": null, "abnormalComboImmunes": null});
    let rules = json!([{"enemy": SLIME, "rules": [
        {"when": "hp_below", "ratio": 1.01, "buff": row("t_only_rules", json!({"damageTakenScale": 0.0, "damageTakenFrom": "others"}))},
        {"when": "ep_burst", "selfMaxHpRatio": 0.05},
        {"when": "controlled", "selfMaxHpRatio": 0.05},
        {"when": "device", "device": "dev_a", "deviceEvent": "up", "buff": row("t_device_up", json!({"attributes": stun})), "duration": 1.0}
    ]}]);
    let Some(mut s) = session(rules, json!([])) else { return };
    let u = first_slime(&mut s, 2);
    assert!(holds(&s, u, "t_only_rules"));
    let max = s.battle.world.stats[u as usize].max_hp.to_f64();
    let h0 = hp(&s, u);
    // An ally packet: x0.
    let p = {
        use crate::attributes::{Attr, AttrSet, N_ATTR};
        let mut raw = [crate::fp::Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = crate::fp::Fp::from_int(1_000_000);
        raw[Attr::Atk.idx()] = crate::fp::Fp::from_int(100);
        raw[Attr::AttackSpeed.idx()] = crate::fp::Fp::from_int(100);
        raw[Attr::BaseAttackTime.idx()] = crate::fp::Fp::ONE;
        let pos = s.battle.world.pos[u as usize];
        let p = s.battle.world.spawn(crate::event::Side::Ally, 0, pos, AttrSet::new(raw));
        s.battle.buffs.ensure_owner(p);
        p
    };
    s.battle.deal_damage(p, u, crate::fp::Fp::from_int(1000), crate::data::DamageType::Physical, crate::fp::Fp::ZERO, crate::fp::Fp::ZERO);
    assert_eq!(hp(&s, u), h0, "ordinary damage x0");
    // A burst on it: -5%.
    s.battle.unit_rule_burst(u, 0);
    s.step(1).unwrap();
    assert!((h0 - hp(&s, u) - max * 0.05).abs() < 1.0, "burst: {h0} -> {}", hp(&s, u));
    // A device event of another device: nothing; of dev_a going up: the
    // stun row (control starts) -> -5% once, not again while it lasts.
    let h1 = hp(&s, u);
    s.battle.unit_rule_device("dev_b", DeviceEvent::Up);
    s.battle.unit_rule_device("dev_a", DeviceEvent::Down);
    s.step(2).unwrap();
    assert!(!holds(&s, u, "t_device_up"));
    assert_eq!(hp(&s, u), h1);
    s.battle.unit_rule_device("dev_a", DeviceEvent::Up);
    s.step(10).unwrap();
    assert!(holds(&s, u, "t_device_up"));
    assert!((h1 - hp(&s, u) - max * 0.05).abs() < 1.0, "control: {h1} -> {}", hp(&s, u));
}

/// A level counter without `result` never ends the battle; `count` fires
/// once when it reaches the count and ends the holder's buffs by key.
#[test]
fn count_rule_ends_a_shell_once() {
    let rules = json!([{"enemy": SLIME, "rules": [
        {"when": "hp_below", "ratio": 1.01, "buff": row("t_shell", json!({"damageTakenScale": 0.0}))},
        {"when": "count", "counter": 0, "count": 1, "endBuffs": ["t_shell"], "buff": row("t_opened", json!({}))}
    ]}]);
    // Counter: enemies that reached the end or fell (any death).
    let finish = json!([{"on": "death", "srcSide": "enemy"}]);
    let Some(mut s) = session(rules, finish) else { return };
    let u = first_slime(&mut s, 2);
    assert!(holds(&s, u, "t_shell"));
    // Finish the first slime by a kill of any cause: the counter reaches 1.
    s.battle.kill(u, None);
    let mut seen = false;
    for _ in 0..3000 {
        if s.battle.outcome.is_some() {
            break;
        }
        s.step(1).unwrap();
        for v in slimes(&s) {
            if holds(&s, v, "t_opened") {
                assert!(!holds(&s, v, "t_shell"), "shell ended");
                seen = true;
            }
        }
        if seen {
            break;
        }
    }
    assert_eq!(s.battle.finish_rule_counts(), vec![1]);
    assert!(s.battle.finish_rule_hit().is_none(), "a counter only");
    assert!(seen, "a later slime fired count");
}

fn types_of(rules: &Value) -> Vec<(u64, String)> {
    let Some(mut s) = session(rules.clone(), json!([])) else { return vec![] };
    s.battle.cost = 30;
    s.push_op(Operation::Deploy { card: "char_123_fang".into(), col: 4, row: 1, dir: "left".into() });
    let mut out = Vec::new();
    for _ in 0..2400 {
        if s.battle.outcome.is_some() {
            break;
        }
        for l in s.step(1).unwrap().lines() {
            let v: Value = serde_json::from_str(l).unwrap();
            if v["kind"] == "damage_settle" && v["src"]["class"] == SLIME {
                out.push((v["frame"].as_u64().unwrap(), v["logic"]["damage_type"].as_str().unwrap_or("").to_string()));
            }
        }
    }
    out
}

/// Each packet of the holder takes a drawn type; the same input replays
/// frame for frame.
#[test]
fn attack_types_draw_from_the_seeded_source() {
    if data().is_none() {
        return;
    }
    let rules = json!([{"enemy": SLIME, "attackTypes": ["physical", "magical", "true"], "rules": []}]);
    let a = types_of(&rules);
    let b = types_of(&rules);
    assert!(a.len() >= 6, "slime hits: {a:?}");
    assert_eq!(a, b, "replay");
    let kinds: std::collections::BTreeSet<&str> = a.iter().map(|x| x.1.as_str()).collect();
    assert!(kinds.len() >= 2, "drawn types: {kinds:?}");
    // Without the field the slime keeps its own type.
    let plain = types_of(&json!([{"enemy": SLIME, "rules": []}]));
    let own: std::collections::BTreeSet<&str> = plain.iter().map(|x| x.1.as_str()).collect();
    assert_eq!(own.len(), 1, "{own:?}");
}

const SLIME2: &str = "enemy_1007_slime_2";

fn alive_of(s: &Session, key: &str) -> Vec<Uid> {
    let b = &s.battle;
    b.live_enemies.iter().copied().filter(|&u| b.world.alive[u as usize] && b.world.enemy[u as usize].is_some_and(|e| b.level.enemies[e.template as usize].key == key)).collect()
}

/// An ally probe with plain stats at `at`'s position (a packet source).
fn probe(s: &mut Session, at: Uid) -> Uid {
    use crate::attributes::{Attr, AttrSet, N_ATTR};
    let mut raw = [crate::fp::Fp::ZERO; N_ATTR];
    raw[Attr::MaxHp.idx()] = crate::fp::Fp::from_int(1_000_000);
    raw[Attr::Atk.idx()] = crate::fp::Fp::from_int(100);
    raw[Attr::AttackSpeed.idx()] = crate::fp::Fp::from_int(100);
    raw[Attr::BaseAttackTime.idx()] = crate::fp::Fp::ONE;
    let pos = s.battle.world.pos[at as usize];
    let p = s.battle.world.spawn(crate::event::Side::Ally, 0, pos, AttrSet::new(raw));
    s.battle.buffs.ensure_owner(p);
    p
}

/// Shared HP: the host holds an `aura` of the native damage transfer row
/// (skadi2_s_1[protect], `damage_resistance` 1) on units with the member
/// key only. A member hit for N costs the host N and the member nothing.
/// The host's fall moves a level counter; members fire `count` and leave
/// by `selfMaxHpRatio` 1.
#[test]
fn members_pass_their_damage_to_the_host() {
    let share = row("t_share", json!({"templateKey": "skadi2_s_1[protect]", "blackboard": [{"key": "damage_resistance", "value": 1.0}]}));
    let rules = json!([
        {"enemy": SLIME, "rules": [{"when": "aura", "who": "same", "radius": 99.0, "keys": [SLIME2], "buff": share}]},
        {"enemy": SLIME2, "rules": [{"when": "count", "counter": 0, "count": 1, "selfMaxHpRatio": 1.0}]}
    ]);
    let finish = json!([{"on": "death", "src": SLIME}]);
    let Some(mut s) = session(rules, finish) else { return };
    while alive_of(&s, SLIME).is_empty() || alive_of(&s, SLIME2).is_empty() {
        assert!(s.battle.outcome.is_none() && s.battle.frame < 20000, "no host with a member");
        s.step(1).unwrap();
    }
    s.step(2).unwrap();
    let m = alive_of(&s, SLIME2)[0];
    let hosts = alive_of(&s, SLIME);
    assert!(holds(&s, m, "t_share"), "member holds the transfer row");
    for &h in &hosts {
        assert!(!holds(&s, h, "t_share"), "keys: hosts do not");
    }
    let host_hp = |s: &Session| hosts.iter().map(|&h| hp(s, h)).sum::<f64>();
    let (h0, m0) = (host_hp(&s), hp(&s, m));
    let p = probe(&mut s, m);
    s.battle.deal_damage(p, m, crate::fp::Fp::from_int(100), crate::data::DamageType::True, crate::fp::Fp::ZERO, crate::fp::Fp::ZERO);
    assert_eq!(hp(&s, m), m0, "member unchanged");
    assert!((h0 - host_hp(&s) - 100.0).abs() < 1.0, "host -100: {h0} -> {}", host_hp(&s));
    // The hosts fall: the transfer ends with the aura, the members leave.
    for h in alive_of(&s, SLIME) {
        s.battle.kill(h, None);
    }
    for _ in 0..30 {
        if !s.battle.world.alive[m as usize] || s.battle.outcome.is_some() {
            break;
        }
        s.step(1).unwrap();
    }
    assert!(!s.battle.world.alive[m as usize], "member left after the host");
}
