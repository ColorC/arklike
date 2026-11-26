//! acc104 (line C 11-23): its enemy rows -- global_buff_normal enemy_def_down def -0.7 (FINAL_SCALER, native
//! ProcessFinalScaler: -0.7 -> x0.3) and enemy_attribute_mul magic_resistance -1.0 (base multiplier, x0) --
//! take their full effect on a live enemy, alone and next to a difficulty-style enemy_attribute_mul row.
use serde_json::{json, Value};

fn first_enemy_attrs(outer: Vec<Value>, relic: Vec<Value>) -> (f64, f64) {
    let d = crate::c10e_tests::data().expect("gamedata");
    let mut snap = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_1-3", "rogue_3");
    snap.roguelike_input.outer_buffs = outer;
    snap.roguelike_input.relic_buffs = relic.into_iter().map(|r| json!({"id": "probe", "buffs": [r]})).collect();
    let mut b = crate::battle::Battle::new(d, &snap, crate::event::NullSink, false).unwrap();
    while b.live_enemies.is_empty() && b.outcome.is_none() { b.tick(); }
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    let u = b.live_enemies[0] as usize;
    use crate::attributes::Attr;
    (b.world.attrs[u].get(Attr::Def).to_f64(), b.world.attrs[u].get(Attr::MagicResistance).to_f64())
}

#[test]
fn acc104_enemy_rows_take_full_effect() {
    if crate::c10e_tests::data().is_none() {
        return;
    }
    let diff = json!({"key": "enemy_attribute_mul", "blackboard": [{"key": "def", "value": 0.15, "valueStr": null}]});
    let def_down = json!({"key": "global_buff_normal", "blackboard": [{"key": "key", "value": 0.0, "valueStr": "enemy_def_down"}, {"key": "def", "value": -0.7, "valueStr": null}]});
    let res0 = json!({"key": "enemy_attribute_mul", "blackboard": [{"key": "magic_resistance", "value": -1.0, "valueStr": null}]});
    let near = |a: f64, b: f64| (a - b).abs() < 0.01;
    let (def, res) = first_enemy_attrs(vec![], vec![]);
    assert!(def > 0.0 && res > 0.0, "the probe enemy needs def and resistance: {def} {res}");
    let (d1, _) = first_enemy_attrs(vec![], vec![def_down.clone()]);
    assert!(near(d1, def * 0.3), "def_down alone: {d1} vs {def}");
    let (d2, _) = first_enemy_attrs(vec![diff.clone()], vec![def_down.clone()]);
    // The difficulty row folds into EnemyData first (PreprocessEnemy, integer writeback ties-to-even),
    // the runtime global buff scales the folded value.
    assert!(near(d2, (def * 1.15).round_ties_even() * 0.3), "difficulty x def_down: {d2} vs {def}");
    let (_, r1) = first_enemy_attrs(vec![diff.clone()], vec![res0.clone()]);
    assert!(near(r1, 0.0), "resistance x0: {r1}");
}

/// Region K (line B traitRowsWaiting, 11-23): the original global buff enemy_period_hp_recover with hp_ratio 0.02
/// and interval 10 -- ON_BUFF_TRIGGER HealViaMaxHpRatio on its owner. An enemy set to half hp, left alone for
/// 35 s, must heal in jumps of 2% max hp exactly 10 s apart (the card text: every 10 s, 2%).
/// The row is the original relic form (GBuffNormal: `key` names the GlobalBuff prefab, the rest is its
/// blackboard, as main 15-11's rune env_gbuff_new_with_verify writes enemy_period_hp_recover); the prefab's
/// BuffData triggerLifeType 2 / triggerInterval -1 runs ON_BUFF_TRIGGER every blackboard `interval` (C53:
/// the extracted GlobalBuffs now carry their trigger fields).
#[test]
fn region_k_period_hp_recover_heals_two_percent_every_ten_seconds() {
    let Some(d) = crate::c10e_tests::data() else { return };
    let mut snap = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_1-3", "rogue_3");
    let row = json!({"key": "global_buff_normal", "blackboard": [{"key": "key", "value": 0.0, "valueStr": "enemy_period_hp_recover"}, {"key": "hp_ratio", "value": 0.02, "valueStr": null}, {"key": "interval", "value": 10.0, "valueStr": null}]});
    snap.roguelike_input.relic_buffs = vec![json!({"id": "probe", "buffs": [row]})];
    let mut b = crate::battle::Battle::new(d, &snap, crate::event::NullSink, false).unwrap();
    while b.live_enemies.is_empty() && b.outcome.is_none() { b.tick(); }
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    let u = b.live_enemies[0];
    let max = b.world.attrs[u as usize].get(crate::attributes::Attr::MaxHp);
    b.world.hp[u as usize] = max.mul(crate::fp::Fp::from_f32(0.5));
    let mut jumps: Vec<(u32, f64)> = Vec::new();
    for _ in 0..35 * crate::battle::TICKS_PER_SECOND {
        let hp = b.world.hp[u as usize];
        b.tick();
        if !b.world.alive[u as usize] { break; }
        let now = b.world.hp[u as usize];
        if now > hp { jumps.push((b.frame, (now - hp).to_f64() / max.to_f64())); }
    }
    assert!(b.refused.is_empty(), "{:?}", b.refused);
    eprintln!("REGION_K_HEAL {jumps:?}");
    assert!(jumps.len() >= 3, "{jumps:?}");
    // The buff's trigger clock counts FP dt (1/30 s each): a 10 s period lands 300 or 301 frames apart,
    // as every BuffData-timed trigger does.
    for w in jumps.windows(2) {
        let gap = w[1].0 - w[0].0;
        let want = 10 * crate::battle::TICKS_PER_SECOND as u32;
        assert!(gap == want || gap == want + 1, "{jumps:?}");
    }
    for &(_, r) in &jumps {
        assert!((r - 0.02).abs() < 0.0005, "{jumps:?}");
    }
}

/// Respawn-time relic rows (acc097 / acc079 / ev002, line C C52): CAttributeMul / CAttributeFinalScaler
/// respawn_time fold into the deploy card the way cost does -- (base + add) x (1 + mul sum) x final scaler,
/// written back as an integer -- instead of being left inert. Final scaler -0.5 halves (ProcessFinalScaler:
/// 1 + v below zero), 1.1 is x1.1; mul 0.1 is +10%.
#[test]
fn respawn_time_relic_rows_fold_into_the_card() {
    let Some(d) = crate::c10e_tests::data() else { return };
    let id = "char_102_texas";
    let respawn = |rows: Vec<Value>| -> (i64, i64) {
        let mut snap = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_1-3", "rogue_3");
        snap.squad = vec![crate::c10o_tests::top(d, id, 0)];
        snap.roguelike_input.relic_buffs = rows.into_iter().map(|r| json!({"id": "probe", "buffs": [r]})).collect();
        let b = crate::battle::Battle::new(d, &snap, crate::event::NullSink, false).unwrap();
        assert!(b.refused.is_empty(), "{:?}", b.refused);
        let t = b.ops.iter().find(|t| t.char_id == id).unwrap();
        (t.respawn_time, t.respawn_time_data.unwrap_or(t.respawn_time))
    };
    let row = |key: &str, v: f64| json!({"key": key, "blackboard": [{"key": "respawn_time", "value": v, "valueStr": null}, {"key": "selector.char", "value": 0.0, "valueStr": id}]});
    let (base, _) = respawn(vec![]);
    assert!(base > 0, "{base}");
    let half = respawn(vec![row("char_attribute_final_scaler", -0.5)]);
    let up = respawn(vec![row("char_attribute_final_scaler", 1.1)]);
    let mul = respawn(vec![row("char_attribute_mul", 0.1)]);
    let both = respawn(vec![row("char_attribute_mul", 0.1), row("char_attribute_final_scaler", -0.5)]);
    eprintln!("RESPAWN base {base} half {half:?} x1.1 {up:?} mul {mul:?} both {both:?}");
    // WriteAttributesField: round to nearest even (70 x 1.1 x 0.5 = 38.5 -> 38)
    let r = |x: f64| x.round_ties_even() as i64;
    assert_eq!(half, (r(base as f64 * 0.5), r(base as f64 * 0.5)));
    assert_eq!(up.0, r(base as f64 * 1.1));
    assert_eq!(mul.0, r(base as f64 * 1.1));
    assert_eq!(both.0, r(base as f64 * 1.1 * 0.5));
}

/// C53 census: the original relic rows whose GlobalBuff prefab runs ON_BUFF_TRIGGER (periodic) -- how each
/// compiles now that the extracted GlobalBuffs carry their trigger fields. Prints `PERIODIC_GLOBAL` lines
/// (relic, prefab key, resolution); every one must compile.
#[test]
fn periodic_global_relic_rows_compile() {
    let Some(d) = crate::c10e_tests::data() else { return };
    let table = d.roguelike_topic_table().expect("roguelike_topic_table");
    let mut refused = Vec::new();
    let mut n = 0;
    for (topic, id, _, row) in crate::relic::table_rows(&table) {
        let Some(key) = row.bb.text("key").map(str::to_ascii_lowercase) else { continue };
        let Some(p) = crate::template::prefabs().globals.get(&key) else { continue };
        let periodic = p.parts.iter().flat_map(|x| &x.buffs).any(|b| {
            b.trigger.is_some() && crate::template::prefabs().templates.get(&b.template).is_some_and(|t| t["eventToActions"].get("ON_BUFF_TRIGGER").is_some())
        });
        if !periodic {
            continue;
        }
        n += 1;
        let r = match crate::relic::compile(&row) {
            crate::relic::Resolution::Applied(_) => "applied".to_string(),
            crate::relic::Resolution::NoBattleClass => "no battle class".to_string(),
            crate::relic::Resolution::Refused(why) => { refused.push(format!("{id} {key}: {why}")); format!("refused {why}") }
        };
        eprintln!("PERIODIC_GLOBAL {topic} {id} {} {key} {r}", row.key);
    }
    eprintln!("PERIODIC_GLOBAL rows {n} refused {}", refused.len());
    assert!(n > 0);
    assert!(refused.is_empty(), "{refused:#?}");
}
