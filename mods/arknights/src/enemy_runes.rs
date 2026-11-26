//! Enemy Rune preprocessing, before the shared talent/skill/component binders.
//! BasicEnemyRune.Verify -> DoPreprocessEnemy; BasicEnemySkillRune also
//! selects each ESkillData.prefabKey. Blackboard arithmetic visits existing
//! numeric target pairs only (Rune.ApplyChangesToBlackboard ).
use crate::{attributes::Attr, backend::Mech, data::EnemyTemplate, fp::Fp, rune_filters::Filters};
use serde_json::Value;

pub fn supports(key: &str) -> bool {
    matches!(
        key,
        "enemy_attribute_add"
            | "enemy_attackradius_mul"
            | "enemy_talent_blackb_add"
            | "enemy_talent_blackb_mul"
            | "enemy_skill_blackb_add"
            | "enemy_skill_blackb_mul"
            | "enemy_skill_cd_mul"
            | "enemy_dynamic_ability_new"
    )
}

fn number(board: &[Value], key: &str) -> Result<Option<f32>, String> {
    crate::rune_blackboard::try_number_with(board, key, &mut |a, b| {
        if a == b {
            return Ok(true);
        }
        if !a.is_ascii() || !b.is_ascii() {
            return Err("enemy Rune numeric key: Unicode comparison Host missing".into());
        }
        Ok(a.eq_ignore_ascii_case(b))
    })
}

fn selected(
    t: &EnemyTemplate,
    board: &[Value],
    skill: Option<&str>,
    map: Option<&Value>,
) -> Result<bool, String> {
    let mut filters = Filters::default();
    filters.populate(Some(board))?;
    if !crate::rune_map_tags::verify(filters.lists[12].as_deref(), map)? {
        return Ok(false);
    }
    for (i, list) in filters.lists.iter().enumerate() {
        let Some(list) = list else { continue };
        let contains = |s: &str| crate::rune_filters::contains_item(list, s);
        let pass = match i {
            2 => contains(&t.key)?,
            3 => !contains(&t.key)?,
            6 => {
                if let Some(s) = skill {
                    contains(s)?
                } else {
                    true
                }
            }
            12 => true,
            _ => {
                return Err(format!(
                    "enemy Rune selector {} consumer missing",
                    crate::rune_filters::KEYS[i]
                ))
            }
        };
        if !pass {
            return Ok(false);
        }
    }
    Ok(true)
}

fn arithmetic(old: f64, value: f32, multiply: bool) -> f64 {
    if multiply {
        ((old as f32) * value) as f64
    } else {
        ((old as f32) + value) as f64
    }
}

fn update_board(target: &mut [Value], board: &[Value], multiply: bool) -> Result<(), String> {
    for pair in target {
        if pair["valueStr"].as_str().is_some_and(|v| !v.is_empty()) {
            continue;
        }
        let key = pair["key"]
            .as_str()
            .ok_or("enemy target blackboard key missing")?;
        if let Some(value) = number(board, key)? {
            let old = pair["value"]
                .as_f64()
                .ok_or("enemy target blackboard number missing")?;
            pair["value"] = serde_json::json!(arithmetic(old, value, multiply));
        }
    }
    Ok(())
}

fn apply(t: &mut EnemyTemplate, rune: &Value, map: Option<&Value>) -> Result<(), String> {
    let key = rune["key"].as_str().ok_or("enemy Rune key missing")?;
    let board = rune["blackboard"]
        .as_array()
        .ok_or("enemy Rune blackboard missing")?;
    if !selected(t, board, None, map)? {
        return Ok(());
    }
    match key {
        "enemy_attribute_add" => {
            for pair in board {
                let name = pair["key"]
                    .as_str()
                    .ok_or("enemy Rune attribute key missing")?;
                if crate::rune_filters::is_filter_key(name) {
                    continue;
                }
                if !matches!(
                    name,
                    "max_hp"
                        | "atk"
                        | "def"
                        | "magic_resistance"
                        | "move_speed"
                        | "attack_speed"
                        | "base_attack_time"
                        | "taunt_level"
                        | "hp_recovery_per_sec"
                ) {
                    return Err(format!("enemy additive attribute {name}: consumer missing"));
                }
            }
            // EAttribuesAdd -> Rune.ApplyChangesToAttributesAdd ->
            // ApplyChangesToAttributes: FP add, clamp, field
            // writeback (attributes_data::rune_change).
            for (name, field, attr) in [
                ("max_hp", "maxHp", &mut t.max_hp),
                ("atk", "atk", &mut t.atk),
                ("def", "def", &mut t.def),
                ("magic_resistance", "magicResistance", &mut t.res),
                ("move_speed", "moveSpeed", &mut t.move_speed),
                ("attack_speed", "attackSpeed", &mut t.attack_speed),
                ("base_attack_time", "baseAttackTime", &mut t.base_attack_time),
                ("taunt_level", "tauntLevel", &mut t.taunt_level),
                ("hp_recovery_per_sec", "hpRecoveryPerSec", &mut t.hp_recovery),
            ] {
                if let Some(v) = number(board, name)? {
                    *attr = crate::attributes_data::rune_change(field, *attr, Fp::from_f32(v), false);
                }
            }
        }
        "enemy_attackradius_mul" => {
            if let Some(scale) = number(board, "scale")? {
                let radius = t
                    .native_ability_range_radius
                    .ok_or("enemy range radius source missing")?
                    * scale;
                t.native_ability_range_radius = Some(radius);
                t.range_radius = Fp::from_data(radius as f64);
            }
        }
        "enemy_talent_blackb_add" | "enemy_talent_blackb_mul" => {
            for (name, value, string) in &mut t.talent_bb {
                if string.as_ref().is_some_and(|s| !s.is_empty()) {
                    continue;
                }
                if let Some(v) = number(board, name)? {
                    *value = arithmetic(*value, v, key.ends_with("mul"));
                }
            }
        }
        "enemy_skill_cd_mul" | "enemy_skill_blackb_add" | "enemy_skill_blackb_mul" => {
            let mut skills = t.skills_raw.clone();
            for skill in &mut skills {
                let name = skill["prefabKey"]
                    .as_str()
                    .ok_or("enemy skill prefabKey missing")?;
                if !selected(t, board, Some(name), map)? {
                    continue;
                }
                if key == "enemy_skill_cd_mul" {
                    if let Some(scale) = number(board, "scale")? {
                        let old = skill["cooldown"]
                            .as_f64()
                            .ok_or("enemy skill cooldown missing")?;
                        skill["cooldown"] = serde_json::json!(arithmetic(old, scale, true));
                    }
                } else if let Some(target) = skill["blackboard"].as_array_mut() {
                    update_board(target, board, key.ends_with("mul"))?;
                }
            }
            t.skills_raw = skills;
        }
        "enemy_dynamic_ability_new" => {
            if let Some(name) = crate::rune_filters::try_string(Some(board), "key")? {
                // Full rune board is the DynamicAbilityData's own copy.
                dynamic_prefab(name)?;
                t.rune_dynamic_abilities.push(rune.clone());
            }
        }
        _ => return Err(format!("enemy Rune {key} not implemented")),
    }
    Ok(())
}

pub(crate) fn prepare(
    t: &mut EnemyTemplate,
    runes: &[Value],
    difficulty: i64,
    map: Option<&Value>,
    refused: &mut Vec<(Mech, String)>,
) {
    // Multiplicative classes have priority501, additive/default classes500;
    // native manager executes high priority first and reverses equal ties.
    let mut rows = Vec::new();
    for (i, r) in runes.iter().enumerate() {
        let Some(key) = r["key"].as_str().filter(|key| supports(key)) else {
            continue;
        };
        match r["difficultyMask"].as_i64() {
            Some(mask) if mask & difficulty != 0 => rows.push((i, r)),
            Some(_) => {}
            None => refused.push((
                Mech::RuneOther,
                format!("{key}: difficulty mask source missing"),
            )),
        }
    }
    rows.sort_by_key(|(i, r)| {
        std::cmp::Reverse((
            i32::from(r["key"].as_str().is_some_and(|k| k.ends_with("mul"))),
            *i,
        ))
    });
    for (_, r) in rows {
        if let Err(why) = apply(t, r, map) {
            refused.push((
                Mech::RuneOther,
                format!("{}: {why}", r["key"].as_str().unwrap()),
            ));
        }
    }
}

fn dynamic_prefab(key: &str) -> Result<crate::prefab::EnemyPrefab, String> {
    static ASSETS: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    let assets = ASSETS.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_dynamic_rune_abilities.json"))
            .expect("dynamic Rune assets")
    });
    let rows = assets["abilities"][key.to_ascii_lowercase()]
        .as_array()
        .ok_or_else(|| format!("dynamic ability {key}: asset not extracted"))?;
    Ok(crate::prefab::EnemyPrefab {
        comps: rows.iter().map(crate::prefab::comp_of).collect(),
        ..Default::default()
    })
}

pub(crate) fn bind_dynamic(t: &mut EnemyTemplate) {
    for rune in &t.rune_dynamic_abilities {
        let result = (|| -> Result<crate::component::CompPlan, String> {
            let board = rune["blackboard"]
                .as_array()
                .ok_or("dynamic board missing")?;
            let key = crate::rune_filters::try_string(Some(board), "key")?
                .ok_or("dynamic key missing")?;
            let p = dynamic_prefab(key)?;
            let mut plan = crate::component::CompPlan::default();
            // DynamicAbilityData resolves a separate ability prefab, not a
            // component identity inside this enemy's native casting catalog.
            // Enemy ownership is still explicit (op=false); the runtime
            // attaches the resulting ability to the actual enemy instance.
            crate::component::compile_prefab(None, &[], &p, &|_| false, &mut plan, false);
            if !plan.refused.is_empty() {
                return Err(plan.refused.join("; "));
            }
            Ok(plan)
        })();
        match result {
            Ok(p) => {
                t.comp.mode_slot.extend(p.mode_slot);
                t.comp.abilities.extend(p.abilities);
            }
            Err(e) => t.comp.refused.push(format!("dynamic Rune: {e}")),
        }
    }
}

/// The `EnemyData.attributes` field an `Attr` names, as the roguelike enemy
/// preprocessing (RoguelikeBattleManager.PreprocessEnemy ->
/// `_ApplyFinalAttributes` over `AttributesData.fieldMetas`) reads and writes it
/// on an `EnemyTemplate`. None: the template keeps no such field.
pub(crate) fn field_name(attr: Attr) -> Option<&'static str> {
    Some(match attr {
        Attr::MaxHp => "maxHp",
        Attr::Atk => "atk",
        Attr::Def => "def",
        Attr::MagicResistance => "magicResistance",
        Attr::MoveSpeed => "moveSpeed",
        Attr::AttackSpeed => "attackSpeed",
        Attr::BaseAttackTime => "baseAttackTime",
        Attr::BlockCnt => "blockCnt",
        Attr::TauntLevel => "tauntLevel",
        Attr::HpRecoveryPerSec => "hpRecoveryPerSec",
        Attr::MassLevel => "massLevel",
        Attr::OneMinusStatusResistance => "oneMinusStatusResistance",
        _ => return None,
    })
}

pub(crate) fn read_attribute(t: &EnemyTemplate, attr: Attr) -> Option<Fp> {
    Some(match attr {
        Attr::MaxHp => t.max_hp,
        Attr::Atk => t.atk,
        Attr::Def => t.def,
        Attr::MagicResistance => t.res,
        Attr::MoveSpeed => t.move_speed,
        Attr::AttackSpeed => t.attack_speed,
        Attr::BaseAttackTime => t.base_attack_time,
        Attr::BlockCnt => Fp::from_int(t.block_cnt),
        Attr::TauntLevel => t.taunt_level,
        Attr::HpRecoveryPerSec => t.hp_recovery,
        Attr::MassLevel => Fp::from_int(t.mass_level),
        Attr::OneMinusStatusResistance => t.one_minus_status_resistance,
        _ => return None,
    })
}

/// Write a value already passed through `WriteAttributesField` (integer
/// fields hold whole numbers).
pub(crate) fn write_attribute(t: &mut EnemyTemplate, attr: Attr, value: Fp) -> bool {
    match attr {
        Attr::MaxHp => t.max_hp = value,
        Attr::Atk => t.atk = value,
        Attr::Def => t.def = value,
        Attr::MagicResistance => t.res = value,
        Attr::MoveSpeed => t.move_speed = value,
        Attr::AttackSpeed => t.attack_speed = value,
        Attr::BaseAttackTime => t.base_attack_time = value,
        Attr::BlockCnt => t.block_cnt = crate::attributes_data::int_from_float(value.as_f32()),
        Attr::TauntLevel => t.taunt_level = value,
        Attr::HpRecoveryPerSec => t.hp_recovery = value,
        Attr::MassLevel => t.mass_level = crate::attributes_data::int_from_float(value.as_f32()),
        Attr::OneMinusStatusResistance => t.one_minus_status_resistance = value,
        _ => return false,
    }
    true
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use serde_json::json;
    fn enemy(level: &str, difficulty: &str, key: &str) -> EnemyTemplate {
        let data = crate::c10e_tests::data().expect("gamedata required");
        let mut snap = crate::c13_tests::level_snap(level, "rogue_3");
        snap.difficulty = difficulty.into();
        crate::data::Level::load(data, &snap)
            .unwrap()
            .enemies
            .into_iter()
            .find(|t| t.key == key)
            .unwrap()
    }
    fn rune(key: &str, values: Value) -> Value {
        json!({"key":key,"difficultyMask":15,"blackboard":values})
    }
    #[test]
    // TEXT 止变 “朔壳、妄躯技能释放更加频繁”；紧急作战“特定敌人能力增强”。
    // Numeric Rune data reaches shared skill/talent consumers; dynamic 隐匿
    // uses the authored blocked gate and three-second restoration delay.
    fn text_enemy_runes_apply_to_selected_enemy_data_and_dynamic_components() {
        let mut t = enemy(
            "Obt/Roguelike/RO3/level_rogue3_3-7",
            "NORMAL",
            "enemy_1352_eslime",
        );
        let old = t
            .talent_bb
            .iter()
            .find(|(k, _, _)| k.eq_ignore_ascii_case("Boom.add_count"))
            .unwrap()
            .1;
        apply(
            &mut t,
            &rune(
                "enemy_talent_blackb_add",
                json!([{"key":"Boom.add_count","value":3,"valueStr":null}]),
            ),
            None,
        )
        .unwrap();
        assert_eq!(
            t.talent_bb
                .iter()
                .find(|(k, _, _)| k.eq_ignore_ascii_case("Boom.add_count"))
                .unwrap()
                .1,
            old + 3.0
        );
        let speed = t.attack_speed;
        apply(
            &mut t,
            &rune(
                "enemy_attribute_add",
                json!([{"key":"attack_speed","value":50,"valueStr":null}]),
            ),
            None,
        )
        .unwrap();
        assert_eq!(t.attack_speed, speed + Fp::from_int(50));
        t.native_ability_range_radius = Some(2.0);
        apply(
            &mut t,
            &rune(
                "enemy_attackradius_mul",
                json!([{"key":"scale","value":1.5,"valueStr":null}]),
            ),
            None,
        )
        .unwrap();
        assert_eq!(t.native_ability_range_radius, Some(3.0));
        t.skills_raw = vec![
            json!({"prefabKey":"skill_a","cooldown":10,"blackboard":[{"key":"atk_scale","value":2,"valueStr":null}]}),
            json!({"prefabKey":"skill_b","cooldown":10,"blackboard":[]}),
        ];
        apply(&mut t,&rune("enemy_skill_cd_mul",json!([{"key":"scale","value":0.5,"valueStr":null},{"key":"skill","value":0,"valueStr":"skill_a"}])),None).unwrap();
        apply(&mut t,&rune("enemy_skill_blackb_mul",json!([{"key":"atk_scale","value":2,"valueStr":null},{"key":"skill","value":0,"valueStr":"skill_a"}])),None).unwrap();
        assert_eq!(t.skills_raw[0]["cooldown"], 5.0);
        assert_eq!(t.skills_raw[1]["cooldown"], 10);
        assert_eq!(t.skills_raw[0]["blackboard"][0]["value"], 4.0);
        apply(
            &mut t,
            &rune(
                "enemy_dynamic_ability_new",
                json!([{"key":"key","value":0,"valueStr":"invisible"}]),
            ),
            None,
        )
        .unwrap();
        t.comp = Default::default();
        bind_dynamic(&mut t);
        assert!(t.comp.refused.is_empty(), "{:?}", t.comp.refused);
        let a = t
            .comp
            .abilities
            .iter()
            .find(|a| a.class == "ToggleablePassiveBuffAbility")
            .expect("real dynamic ability compiled");
        assert!(
            matches!(&a.kind,crate::component::CKind::Toggle{buffs,checker:crate::component::Checker::Compound{delay,checks:Some(c),..},..}
            if *delay==Fp::from_int(3)&&c.blocked&&c.initial&&buffs.iter().any(|b|b.abnormal&(1<<9)!=0))
        );
        let data = crate::c10e_tests::data().unwrap();
        let mut snap = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_4-8", "rogue_3");
        snap.difficulty = "FOUR_STAR".into();
        let mut b = crate::battle::Battle::new_with(
            data,
            &snap,
            crate::event::NullSink,
            false,
            Default::default(),
        )
        .unwrap();
        let ti = b
            .level
            .enemies
            .iter()
            .position(|t| !t.rune_dynamic_abilities.is_empty())
            .expect("the recorded emergency stage has an actual matching dynamic-ability target");
        let route = b.plans.iter().position(Option::is_some).unwrap();
        b.spawn_enemy(ti, route, Fp::ZERO, Fp::ZERO, (0, 0, 0));
        let uid = *b.live_enemies.last().expect("explicitly spawned rune target");
        assert_eq!(b.world.enemy[uid as usize].unwrap().template as usize, ti);
        assert_ne!(
            b.world.abnormal[uid as usize] & crate::buff::ABN_INVISIBLE,
            0,
            "dynamic ability attaches real invisibility; key={} refused={:?} state={:?} dynamic_slots={:?}",
            b.level.enemies[ti].key, b.refused, b.world.comp[uid as usize],
            b.level.enemies[ti].comp.abilities.iter().filter(|a|a.path=="Invisible").collect::<Vec<_>>()
        );
        b.world.blocked_by[uid as usize] = Some(uid);
        b.comp_update(uid);
        assert_eq!(
            b.world.abnormal[uid as usize] & crate::buff::ABN_INVISIBLE,
            0,
            "blocked enemy loses invisibility"
        );
        b.world.blocked_by[uid as usize] = None;
        b.comp_update(uid);
        assert_eq!(
            b.world.abnormal[uid as usize] & crate::buff::ABN_INVISIBLE,
            0,
            "restoration waits for authored delay"
        );
        b.play_time += Fp::from_int(3);
        b.comp_update(uid);
        assert_ne!(
            b.world.abnormal[uid as usize] & crate::buff::ABN_INVISIBLE,
            0,
            "invisibility returns after three seconds"
        );
    }
    #[test]
    // TEXT “特定敌人能力增强”不作用于未选中的敌人；非紧急难度不获得紧急附加条件。
    fn text_enemy_runes_leave_excluded_and_wrong_difficulty_enemies_unchanged() {
        let mut t = enemy(
            "Obt/Roguelike/RO3/level_rogue3_3-7",
            "NORMAL",
            "enemy_1352_eslime",
        );
        let old = t.attack_speed;
        let mut r = rune(
            "enemy_attribute_add",
            json!([{"key":"enemy_exclude","value":0,"valueStr":t.key},{"key":"attack_speed","value":50,"valueStr":null}]),
        );
        apply(&mut t, &r, None).unwrap();
        assert_eq!(t.attack_speed, old);
        r["blackboard"] = json!([{"key":"attack_speed","value":50,"valueStr":null}]);
        r["difficultyMask"] = json!(2);
        let mut refused = vec![];
        prepare(&mut t, &[r], 1, None, &mut refused);
        assert_eq!(t.attack_speed, old);
        assert!(refused.is_empty());
        assert!(apply(
            &mut t,
            &rune(
                "enemy_dynamic_ability_new",
                json!([{"key":"key","value":0,"valueStr":"missing_asset"}])
            ),
            None
        )
        .is_err());
    }
    #[test]
    fn blackboard_only_changes_existing_numeric_values() {
        let mut target = vec![
            json!({"key":"power","value":4,"valueStr":null}),
            json!({"key":"name","value":9,"valueStr":"text"}),
        ];
        let board = vec![
            json!({"key":"power","value":2,"valueStr":null}),
            json!({"key":"missing","value":8,"valueStr":null}),
            json!({"key":"name","value":2,"valueStr":null}),
        ];
        update_board(&mut target, &board, true).unwrap();
        assert_eq!(target[0]["value"], 8.0);
        assert_eq!(target[1]["value"], 9);
        assert_eq!(target.len(), 2);
    }
}
