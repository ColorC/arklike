//! [STUB EquipmentData/PassiveBuffAbility] Module clauses compile from their
//! selected text and blackboard into the ordinary attribute/damage consumers.
use crate::{
    cond::CondPart,
    equipment_talent_hosts::{Kind as Host, Plan},
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;
fn f(v: f64) -> Fp {
    Fp::from_data(v)
}
fn text(c: &Value) -> String {
    let raw = [
        "description",
        "upgradeDescription",
        "additionalDescription",
        "overrideDescripton",
    ]
    .into_iter()
    .filter_map(|k| c[k].as_str())
    .find(|s| !s.is_empty())
    .unwrap_or("");
    render(raw, &blackboard(&c["blackboard"]))
        .0
        .replace('％', "%")
}
/// [STUB RechargeToken] Some equipment candidates retain the explicit
/// "携带3个支援装置" sentence but put the upgraded capacity (4) in `cnt`.
/// The literal initial stock is three; `tokenAttributeBlackboard` independently
/// raises maxDeckStackCnt to four. Keep the two ordinary consumers separate.
pub fn normalize_stock(c: &mut Value) {
    if !c["tokenKey"].is_string() {
        return;
    }
    let t = text(c);
    let Some(rest) = t.split_once("携带").map(|(_, s)| s) else {
        return;
    };
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let Ok(initial) = digits.parse::<u32>() else {
        return;
    };
    let tail = &rest[digits.len()..];
    if !tail.starts_with("个") || !tail.contains("支援装置") {
        return;
    }
    for item in c["blackboard"].as_array_mut().into_iter().flatten() {
        if item["key"] == "cnt" {
            item["value"] = serde_json::json!(initial);
        }
    }
}
/// [STUB CalculateTraitAbilityBlackboard/EquipmentData] Both ordinary device
/// producers must bind the selected token board, including module costs,
/// shield ratio and quiet regeneration, rather than re-reading the base token.
pub fn bind_device(
    skill: &mut crate::skill::SkillDef,
    data: &crate::data::GameData,
    c: &Value,
    sc: &crate::snapshot::SquadChar,
    game_tag: Option<&str>,
) -> Result<(), String> {
    let Some(prefab) = skill.prefab.as_ref() else {
        return Ok(());
    };
    let passive = prefab.passive.as_ref().filter(|p| {
        matches!(
            p.kind,
            crate::passive::Kind::BarrierDevice | crate::passive::Kind::SpeedDevice
        )
    });
    let active = prefab
        .active_buff_text
        .as_ref()
        .and_then(|p| p.support.as_ref())
        .is_some_and(|p| p.kind == crate::prefab_active_support::Kind::Device);
    if passive.is_none() && !active {
        return Ok(());
    }
    let id = if let Some(p) = passive {
        p.device
            .as_ref()
            .ok_or("ordinary passive device data missing")?
            .token
            .clone()
    } else {
        let ids = c["displayTokenDict"]
            .as_object()
            .ok_or("ordinary device token link missing")?;
        if ids.len() != 1 {
            return Err("ordinary device token link ambiguous".into());
        }
        ids.keys().next().unwrap().clone()
    };
    let raw = data.equipment_token_in_map(
        &id,
        sc,
        game_tag,
        c.get("$equipmentMapData").filter(|m| !m.is_null()),
    )?;
    let phase = sc.evolve_phase.min(
        raw["phases"]
            .as_array()
            .ok_or("device phases missing")?
            .len()
            .checked_sub(1)
            .ok_or("device phases empty")?,
    );
    let board = crate::optalent::active_candidate(
        &raw["talents"][0],
        sc.evolve_phase as i64,
        sc.level,
        sc.potential_rank,
    )
    .map(|t| blackboard(&t["blackboard"]))
    .ok_or("device selected talent missing")?;
    if board.values().any(|v| !v.is_finite()) {
        return Err("device selected operand invalid".into());
    }
    let attrs = &raw["phases"][phase]["attributesKeyFrames"]
        .as_array()
        .and_then(|a| a.last())
        .ok_or("device attributes missing")?["data"];
    let cost = attrs["cost"]
        .as_f64()
        .filter(|v| v.is_finite() && v.fract() == 0.)
        .ok_or("device selected cost missing")? as i64;
    let cap = attrs["maxDeployCount"]
        .as_u64()
        .ok_or("device selected deployment cap missing")? as u32;
    let p = std::sync::Arc::make_mut(skill.prefab.as_mut().unwrap());
    if let Some(p) = p.passive.as_mut().map(std::sync::Arc::make_mut) {
        if matches!(
            p.kind,
            crate::passive::Kind::BarrierDevice | crate::passive::Kind::SpeedDevice
        ) {
            let d = p
                .device
                .as_mut()
                .ok_or("ordinary passive device data missing")?;
            if p.kind == crate::passive::Kind::BarrierDevice
                && ["max_shield_ratio", "shield_ratio_each_trigger", "interval"]
                    .iter()
                    .any(|k| !board.contains_key(*k))
            {
                return Err("selected barrier device operand missing".into());
            }
            if p.kind == crate::passive::Kind::SpeedDevice && !board.contains_key("duration") {
                return Err("selected timed device duration missing".into());
            }
            d.board = board.iter().map(|(k, v)| (k.clone(), f(*v))).collect();
            d.cost = cost;
            d.cap = cap;
            let stock_cap=attrs["maxDeckStackCnt"].as_u64().ok_or("device selected stock capacity missing")?;
            p.talent.insert("device_stock_cap".into(),Fp::from_int(stock_cap as i64));
        }
    }
    if let Some(p) = p
        .active_buff_text
        .as_mut()
        .map(std::sync::Arc::make_mut)
        .and_then(|p| p.support.as_mut())
    {
        if p.kind == crate::prefab_active_support::Kind::Device {
            p.shield_cap = f(*board
                .get("max_shield_ratio")
                .ok_or("selected barrier cap missing")?);
            p.device_limit = cap;
            p.values.insert(
                "module_quiet_shield_ratio".into(),
                f(*board
                    .get("shield_ratio_each_trigger")
                    .ok_or("selected barrier regeneration missing")?),
            );
        }
    }
    Ok(())
}
#[derive(Clone, Debug)]
pub enum Kind {
    RangeOnly,
    EnemyRangeSp { value: Fp },
    NearScale { scale: Fp },
    DoubleAttack { attack: Fp, chance: f64 },
    CountDodge { count: u32, attack: Fp, chance: f64 },
    SkillDefense { value: Fp },
}
pub fn talent(c: &Value) -> Option<Plan> {
    if !c["$equipmentResource"].is_string() {
        return None;
    }
    let b = blackboard(&c["blackboard"]);
    if b.values().any(|v| !v.is_finite()) {
        return None;
    }
    let t = text(c);
    let phase = c["$equipmentPhaseText"].as_str().unwrap_or(&t);
    let mut range_override = None;
    let k = if b.is_empty() && t == "攻击范围扩大" && c["rangeId"].is_string() {
        range_override = Some(c["rangeId"].as_str()?.into());
        Kind::RangeOnly
    } else if b.len() == 1
        && b.contains_key("sp_recovery_per_sec")
        && phase.contains("攻击范围内存在敌人时技力自然恢复速度+")
    {
        Kind::EnemyRangeSp {
            value: f(b["sp_recovery_per_sec"]),
        }
    } else if b.len() == 1
        && b.contains_key("atk_scale")
        && phase.contains("攻击周围8格的敌人时攻击力提升至")
    {
        Kind::NearScale {
            scale: f(b["atk_scale"]),
        }
    } else if b.len() == 3
        && ["atk", "attack@prob", "attack@normal_prob"]
            .iter()
            .all(|k| b.contains_key(*k))
        && t.contains("攻击时有")
        && t.contains("概率造成二连击")
        && (0.0..=1.0).contains(&b["attack@prob"])
        && (0.0..=1.0).contains(&b["attack@normal_prob"])
        && (b["attack@prob"] + b["attack@normal_prob"] - 1.).abs() < 1e-6
    {
        Kind::DoubleAttack {
            attack: f(b["atk"]),
            chance: b["attack@prob"],
        }
    } else if b.len() == 3
        && ["atk", "prob", "trigger_damage_count"]
            .iter()
            .all(|k| b.contains_key(*k))
        && t.contains("次伤害后，攻击力+")
        && t.contains("物理闪避")
        && b["trigger_damage_count"] >= 1.
        && b["trigger_damage_count"] <= u32::MAX as f64
        && b["trigger_damage_count"].fract() == 0.
        && (0.0..=1.0).contains(&b["prob"])
    {
        Kind::CountDodge {
            count: b["trigger_damage_count"] as u32,
            attack: f(b["atk"]),
            chance: b["prob"],
        }
    } else if b.len() == 1
        && b.contains_key("def")
        && phase.contains("技能期间防御力+")
        && phase.contains("技能结束时恢复自身")
    {
        Kind::SkillDefense { value: f(b["def"]) }
    } else {
        return None;
    };
    Some(Plan {
        kind: Host::Wave48A(k),
        profession: String::new(),
        tag: String::new(),
        members: Default::default(),
        skill_index: 0,
        heal_received: Fp::ONE,
        range_override,
    })
}
pub fn parts(_c: &Value) -> Option<Vec<CondPart>> {
    None
}
/// [STUB UpdateAtkScaleByTraitData] A hidden copy of an attack-rule board is
/// consumed by the matching ordinary TRAIT host. Validate that mapping once
/// during compilation; it must not create a second multiplicative bonus.
pub fn project_traits(
    ch: &mut Value,
    phase: &Value,
    sc: &crate::snapshot::SquadChar,
) -> Result<(), String> {
    for talent in ch["talents"].as_array_mut().into_iter().flatten() {
        for c in talent["candidates"].as_array_mut().into_iter().flatten() {
            let b = blackboard(&c["blackboard"]);
            if !c["$equipmentResource"].is_string()
                || b.len() != 2
                || !b.contains_key("attack@cnt")
                || !b.contains_key("attack@e_002_atk_scale")
            {
                continue;
            }
            let count = b["attack@cnt"];
            let scale = b["attack@e_002_atk_scale"];
            if !count.is_finite()
                || count < 1.
                || count.fract() != 0.
                || !scale.is_finite()
                || scale < 1.
            {
                return Err("module splash definition operands invalid".into());
            }
            let valid=phase["parts"].as_array().into_iter().flatten().filter(|p|p["target"]=="TRAIT"&&p["isToken"]==false).filter_map(|p|crate::optalent::active_candidate(&p["overrideTraitDataBundle"],sc.evolve_phase as i64,sc.level,sc.potential_rank)).filter_map(trait_plan).any(|p|p.effects.iter().any(|e|matches!(e,crate::equipment_trait_hosts::Effect::SplashAttack{scale:s,count:n}if *s==f(scale)&&*n==count as usize)));
            if !valid {
                return Err(
                    "module splash definition has no matching ordinary trait consumer".into(),
                );
            }
            c["$equipmentLiteralPartHandled"] = serde_json::json!(true);
        }
    }
    Ok(())
}
pub fn trait_plan(c: &Value) -> Option<crate::equipment_trait_hosts::Plan> {
    let b = blackboard(&c["blackboard"]);
    let t = text(c);
    if b.values().any(|v| !v.is_finite()) {
        return None;
    }
    if b.len() == 4
        && b.get("attack@atk_scale_2").is_some_and(|v| *v >= 0.)
        && b.get("attack@ability_range_radius")
            .is_some_and(|v| *v > 0.)
        && b.get("atk_scale_e").is_some_and(|v| *v >= 1.)
        && b.get("cnt").is_some_and(|v| *v >= 1. && v.fract() == 0.)
        && t.contains("溅射范围内有大于或等于")
        && t.contains("使当次攻击力提升至")
    {
        return Some(crate::equipment_trait_hosts::Plan {
            effects: vec![crate::equipment_trait_hosts::Effect::SplashAttack {
                scale: f(b["atk_scale_e"]),
                count: b["cnt"] as usize,
            }],
            ..Default::default()
        });
    }
    if b.len() == 1
        && b.get("atk_scale").is_some_and(|v| *v >= 0.)
        && t == format!(
            "技能开启时普通攻击会造成法术伤害，且攻击和受到攻击时对目标额外造成{}%攻击力的法术伤害",
            format!("{:.4}", b["atk_scale"] * 100.)
                .trim_end_matches('0')
                .trim_end_matches('.')
        )
    {
        return Some(crate::equipment_trait_hosts::Plan {
            effects: vec![crate::equipment_trait_hosts::Effect::SkillArts {
                scale: f(b["atk_scale"]),
            }],
            ordinary_description: c["overrideDescripton"]
                .as_str()
                .map(|_| "技能开启时普通攻击会造成法术伤害".into()),
            ..Default::default()
        });
    }
    if b.len() == 1
        && b.contains_key("damage_scale")
        && t.contains("自身阻挡的敌人受到")
        && t.contains("法术脆弱")
    {
        return Some(crate::equipment_trait_hosts::Plan {
            effects: vec![crate::equipment_trait_hosts::Effect::BlockedMagicFragile {
                scale: f(b["damage_scale"]),
            }],
            ..Default::default()
        });
    }
    None
}
pub fn token(
    c: &Value,
    prose: &str,
    is_token: bool,
    target: &str,
) -> Option<Vec<crate::equipment_token_hosts::Effect>> {
    if !is_token || target != "TALENT_DATA_ONLY" {
        return None;
    }
    let b = blackboard(&c["blackboard"]);
    if b.values().any(|v| !v.is_finite()) {
        return None;
    }
    if b.len() == 4
        && [
            "interval",
            "max_shield_ratio",
            "catsld_t_1[timer][interval].interval",
            "shield_ratio_each_trigger",
        ]
        .iter()
        .all(|k| b.contains_key(*k))
        && prose.contains("屏障")
        && prose.contains("装置效果不叠加")
    {
        return Some(vec![
            crate::equipment_token_hosts::Effect::ExistingDeviceBoard,
        ]);
    }
    if b.len() == 1
        && b.contains_key("duration")
        && prose.contains("中继器")
        && prose.contains("持续时间")
    {
        return Some(vec![crate::equipment_token_hosts::Effect::Lifetime {
            seconds: f(b["duration"]),
        }]);
    }
    if b.len() == 1
        && b.get("duration").is_some_and(|v| *v > 0.)
        && prose.contains("支援装置")
        && prose.contains("无视其")
        && prose.contains("装置效果不叠加")
    {
        // [STUB RechargeToken/DevicePen] The ordinary device producer binds
        // this selected duration and the owner's penetration blackboard.
        return Some(vec![
            crate::equipment_token_hosts::Effect::ExistingDeviceBoard,
        ]);
    }
    None
}

/// [STUB UnitMode._generalAbilities] These native ability families already
/// have complete ordinary skill consumers. Resolve the declared skill and
/// verify its typed consumer before delegating: installing the native copy
/// would apply the same field, heal, shield or transformation twice.
pub fn general(
    data: &crate::data::GameData,
    c: &Value,
    sc: &crate::snapshot::SquadChar,
    selected_skill: Option<&crate::skill::SkillDef>,
    mode: u8,
    comps: &[crate::prefab::Comp],
) -> Option<Result<crate::opcomp::GeneralPlan, String>> {
    if let Some(p) = general_talent_hosts(data, c, sc, comps) {
        return Some(p);
    }
    if let Some(p) = general_dependents(data, c, sc, selected_skill, mode, comps) {
        return Some(p);
    }
    #[derive(Clone, Copy)]
    enum Delegate {
        Burn,
        Erosion,
        Medic,
        Chain,
        Sticky,
        Shield,
        Transform,
        SelfHeal,
    }
    let passive = if comps.len() == 1 && comps[0].class == "PassiveBuffAbility" {
        let buffs = comps[0].buffs.get("_buffs")?;
        if buffs.len() != 1 {
            return None;
        }
        let b = &buffs[0];
        if !b.mods.is_empty() {
            return None;
        }
        // [STUB init_animation] The body is not embedded. Under the literal
        // contract the whole stated sticky-cut sequence is already owned by
        // Sticky's selected interval/cut-duration consumer; it gains no second
        // combat effect merely from an initialization-animation carrier.
        if b.template.ends_with("[init_animation]") {
            Some(Delegate::Sticky)
        } else if b.template.ends_with("[update_shield]") {
            Some(Delegate::Shield)
        } else if b.template.ends_with("[route]") || b.template.ends_with("[restore_mode]") {
            Some(Delegate::Transform)
        } else {
            None
        }
    } else {
        None
    };
    let shape = passive.or_else(|| {
        if comps.iter().any(|a| a.class == "ProjectileToTileAbility")
            && comps.iter().all(|a| {
                matches!(
                    a.class.as_str(),
                    "ProjectileToTileAbility"
                        | "AutoLoadBoxRange"
                        | "AlwaysTrigger"
                        | "BobbTileSelector"
                        | "AdvancedSelector"
                        | "SelectorTrigger"
                )
            })
        {
            let a = comps
                .iter()
                .find(|a| a.class == "ProjectileToTileAbility")?;
            return (a.opt_i64("_damageType") == 2
                && a.opts.get("_atkScaleKey").is_some_and(|v| v == "atk_scale")
                && a.opts.get("_cooldownKey").is_some_and(|v| v == "duration"))
            .then_some(Delegate::Burn);
        }
        if comps
            .iter()
            .any(|a| a.class == "FilterIsInEpBreakRecoveryValidator")
            && comps.iter().all(|a| {
                matches!(
                    a.class.as_str(),
                    "AuraAbility" | "AutoLoadBoxRange" | "FilterIsInEpBreakRecoveryValidator"
                )
            })
        {
            return comps
                .iter()
                .any(|a| {
                    a.class == "FilterIsInEpBreakRecoveryValidator"
                        && a.opt_i64("_elementType") == 2
                })
                .then_some(Delegate::Erosion);
        }
        if comps.len() == 2
            && comps.iter().any(|a| {
                a.class == "GlobalAuraAbility"
                    && a.buffs.get("_buffs").is_some_and(|bs| {
                        bs.len() == 1
                            && bs[0].template == "empty"
                            && bs[0].mods == vec![(1, 1, 0., true)]
                    })
            })
            && comps.iter().any(|a| {
                a.class == "TargetValidator"
                    && a.opts
                        .get("_targetOptions")
                        .is_some_and(|v| v["professionMask"] == 8 && v["targetSide"] == 1)
            })
        {
            return Some(Delegate::Medic);
        }
        if comps
            .iter()
            .any(|a| a.class == "AnimatedActionToTargetAbility")
            && comps.iter().all(|a| {
                matches!(
                    a.class.as_str(),
                    "AnimatedActionToTargetAbility" | "ConstBoxRange" | "AdvancedSelector"
                )
            })
        {
            let a = comps.iter().find(|a| a.class == "AdvancedSelector")?;
            return (a.opt_i64("_targetSide") == 1 && a.opt_i64("_excludeOwner") == 1)
                .then_some(Delegate::Chain);
        }
        if comps.len() == 2
            && comps.iter().any(|a| a.class == "RangedHeal")
            && comps.iter().any(|a| a.class == "SelfSelector")
        {
            return Some(Delegate::SelfHeal);
        }
        None
    })?;
    let mut proved = false;
    for entry in c["skills"].as_array().into_iter().flatten() {
        let Some(id) = entry["skillId"].as_str() else {
            continue;
        };
        let level = sc.main_skill_lvl;
        let lv = &data.skill_table[id]["levels"][level.saturating_sub(1)];
        let Some(prefab) = lv["prefabId"].as_str() else {
            continue;
        };
        let native = crate::opcomp::data().skills.get(prefab);
        let owns_mode = native.is_some_and(|items| {
            items.iter().any(|a| {
                a.opts
                    .get("_attackBlackboardModeIndex")
                    .and_then(Value::as_u64)
                    == Some(mode as u64)
                    || a.buffs
                        .values()
                        .flatten()
                        .flat_map(|b| &b.bb)
                        .any(|(key, value, _)| key == "mode" && *value == mode as f64)
            })
        });
        let raw = lv["description"].as_str().unwrap_or("");
        let text = render(raw, &blackboard(&lv["blackboard"])).0;
        // Tile-projectile channel variants share one TargetBurn consumer;
        // that source skill owns both directional native modes.
        let owns_variant =
            matches!(shape, Delegate::Burn) && text.contains("敌人所在位置释放灼烧地段");
        // Transformation's route, restoration and self-heal modes all belong
        // to the same selected full transformation clause.
        let owns_transform = matches!(shape, Delegate::Transform | Delegate::SelfHeal)
            && text.contains("移动至重构体位置")
            && text.contains("返回初始位置");
        // Some token skills live in the separate literal skill-asset bundle.
        // Their selected blackboard explicitly names this exact mode buff,
        // providing ownership without guessing from a mode ordinal.
        let owns_shield = matches!(shape, Delegate::Shield)
            && comps[0].buffs.get("_buffs").is_some_and(|bs| {
                bs.len() == 1
                    && blackboard(&lv["blackboard"])
                        .contains_key(&format!("attack@{}.interval", bs[0].template))
                    && blackboard(&lv["blackboard"])
                        .contains_key(&format!("attack@{}.shield_each_hp_rate", bs[0].template))
            });
        if !owns_mode && !owns_variant && !owns_transform && !owns_shield {
            continue;
        }
        let compiled = selected_skill
            .filter(|s| s.skill_id == id)
            .cloned()
            .or_else(|| crate::skill::compile_for(&data.skill_table, id, level, Some(&sc.char_id)));
        let Some(def) = compiled.filter(|s| {
            s.refusal.is_none()
                && s.text_unresolved.is_empty()
                && !matches!(s.family, crate::skill::Family::Unsupported(_))
        }) else {
            continue;
        };
        let Some(p) = def.prefab.as_ref() else {
            continue;
        };
        let active = p.active_buff_text.as_ref();
        let valid = match shape {
            Delegate::Burn => p
                .other_ak
                .as_ref()
                .and_then(|p| p.special.as_ref())
                .is_some_and(|p| {
                    p.kind == crate::prefab_other_ak_attack::Kind::TargetBurn
                        && p.values.contains_key("attack@projectile_life_time")
                        && p.values.contains_key("attack@ep_damage_ratio")
                }),
            Delegate::Erosion => active.and_then(|p| p.field.as_ref()).is_some_and(|p| {
                p.kind == crate::prefab_active_field::Kind::Erosion
                    && p.values.contains_key("attack@ep_break_recover_speed")
            }),
            Delegate::Medic => active.and_then(|p| p.extra.as_ref()).is_some_and(|p| {
                p.kind == crate::prefab_active_extra::Kind::MedicAura
                    && p.values.contains_key("attack@atk")
            }),
            Delegate::Chain => active.and_then(|p| p.extra.as_ref()).is_some_and(|p| {
                p.kind == crate::prefab_active_extra::Kind::ChainHeal
                    && p.values.contains_key("attack@addition_heal_scale")
            }),
            Delegate::Sticky => active.and_then(|p| p.on_attack.as_ref()).is_some_and(|p| {
                p.kind == crate::prefab_active_attack::Kind::Sticky
                    && p.values.contains_key("attack@cut_scale")
                    && p.values.contains_key("attack@cut_duration")
            }),
            Delegate::Shield => p.other_lz_tokens.as_ref().is_some_and(|p| {
                p.kind == crate::prefab_other_lz_tokens::Kind::DeviceCharge
                    && p.values.keys().any(|k| k.ends_with("shield_each_hp_rate"))
                    && p.values.keys().any(|k| k.ends_with(".interval"))
            }),
            Delegate::Transform => p
                .healing
                .as_ref()
                .and_then(|p| p.mode.as_ref())
                .is_some_and(|p| p.transform && p.drain > Fp::ZERO),
            Delegate::SelfHeal => p
                .healing
                .as_ref()
                .and_then(|p| p.mode.as_ref())
                .is_some_and(|p| p.transform && p.self_heal > Fp::ZERO),
        };
        proved |= valid;
    }
    // A familiar shape is not ownership. If no typed consumer was proved,
    // preserve the complete native component compiler's own decision and
    // diagnostics; it may support a different member of the same class.
    proved.then(|| {
        Ok(crate::opcomp::GeneralPlan {
            abilities: vec![],
            controlled_marks: vec![],
        })
    })
}

/// [STUB PassiveBuffAbility/AbilityFirstSucceedGroup] Default-mode carriers
/// may belong to a talent rather than a skill. Prove the same candidate is
/// selected by the ordinary router and bind its real consumer, including the
/// authored companion asset; a familiar template suffix alone is insufficient.
fn general_talent_hosts(
    data: &crate::data::GameData,
    c: &Value,
    sc: &crate::snapshot::SquadChar,
    comps: &[crate::prefab::Comp],
) -> Option<Result<crate::opcomp::GeneralPlan, String>> {
    let buffs: Vec<_> = comps
        .iter()
        .flat_map(|a| a.buffs.values().flatten())
        .collect();
    let default_wanted = comps.len() == 1
        && comps[0].class == "PassiveBuffAbility"
        && buffs.len() == 1
        && buffs[0].key == buffs[0].template
        && buffs[0].template.ends_with("_mode_default")
        && buffs[0].life_type == 2
        && buffs[0].mods.is_empty()
        && buffs[0].abnormal_flags.is_empty()
        && crate::trait_combat::compile(c, sc.evolve_phase as i64, sc.level, sc.potential_rank)
            .is_some_and(|p| p.kind == crate::trait_combat::Kind::LowestDef);
    let servant = comps.iter().all(|a| {
        matches!(
            a.class.as_str(),
            "AbilityFirstSucceedGroup"
                | "SpawnTokenOnTileByIDAbility"
                | "AutoLoadBoxRange"
                | "NecromancerQueueTileSelector"
                | "AnimatedActionToTargetAbility"
                | "EmptyRange"
                | "AdvancedSelectorTokenOrHost"
        )
    }) && comps
        .iter()
        .filter(|a| a.class == "AbilityFirstSucceedGroup")
        .count()
        == 2
        && comps
            .iter()
            .filter(|a| a.class == "SpawnTokenOnTileByIDAbility")
            .count()
            == 1
        && comps
            .iter()
            .any(|a| a.class == "SpawnTokenOnTileByIDAbility" && a.opt_i64("_applyWay") == 2)
        && comps.iter().any(|a| {
            a.class == "NecromancerQueueTileSelector"
                && a.opt_i64("_verifyInRange") == 1
                && a.opt_i64("_verifyQueueTile") == 1
        })
        && buffs.len() == 2
        && buffs.iter().all(|b| {
            b.mods.is_empty() && b.bb.len() == 1 && b.bb[0].0 == "hp_ratio" && b.bb[0].1 == 1.
        })
        && buffs.iter().any(|b| {
            b.key == b.template
                && b.template.ends_with("[upgrade]")
                && comps.iter().any(|a| {
                    a.class == "AdvancedSelectorTokenOrHost"
                        && a.opt_i64("_checkBuff") == 1
                        && a.opt_i64("_isExcluded") == 1
                        && a.opts.get("_buffKey").and_then(Value::as_str) == Some(b.key.as_str())
                })
        })
        && buffs
            .iter()
            .any(|b| b.key == b.template && b.template.ends_with("_token_heal"));
    if !default_wanted && !servant {
        return None;
    }
    for (i, talent) in c["talents"].as_array().into_iter().flatten().enumerate() {
        let Some(cand) = crate::optalent::active_candidate(
            talent,
            sc.evolve_phase as i64,
            sc.level,
            sc.potential_rank,
        ) else {
            continue;
        };
        let crate::opcomp::Route::AuraText(mut p) =
            crate::opcomp::route(cand, &sc.char_id, i, None)
        else {
            continue;
        };
        if crate::talent_aura::bind(&mut p, data, sc.skill_index).is_err() {
            continue;
        }
        // No original default-template body is asserted here. The full stated
        // normal attack is already LowestDef plus Wanted's range/watch/damage
        // consumer; the literal initialization carrier adds no second clause.
        let wanted_owner = default_wanted
            && p.kind == crate::talent_aura::Kind::Wanted
            && p.bb.get("interval").is_some_and(|v| *v > Fp::ZERO)
            && p.bb.get("damage_scale").is_some_and(|v| *v > Fp::ZERO)
            && p.groups.get("laterano").is_some_and(|v| !v.is_empty());
        // Literal Servant text specifies death-triggered spawn and a full-cap
        // stat upgrade. Both are consumed in aura_extra_death. Native's extra
        // already-upgraded-token heal fallback is not claimed as restored by
        // this literal route; it is not an additional handbook clause.
        let servant_owner = servant
            && p.kind == crate::talent_aura::Kind::Servant
            && comps
                .iter()
                .find(|a| a.class == "SpawnTokenOnTileByIDAbility")
                .and_then(|a| a.opts.get("_tokenId"))
                .and_then(Value::as_str)
                == p.token_id.as_deref()
            && p.summon.as_ref().is_some_and(|s| {
                s.kind == crate::crowd_summons::Kind::Necras
                    && s.necras_basic.as_ref().is_some_and(|u| {
                        u.max_tokens > 0
                            && u.atk > Fp::ZERO
                            && u.def > Fp::ZERO
                            && u.max_hp > Fp::ZERO
                    })
            });
        if wanted_owner || servant_owner {
            return Some(Ok(crate::opcomp::GeneralPlan {
                abilities: vec![],
                controlled_marks: vec![],
            }));
        }
    }
    None
}

/// [STUB UnitMode._generalAbilities] The remaining aura/selector/periodic
/// families delegate only when the declared skill's full typed consumer owns
/// the same native asset and every gameplay clause represented by the group.
fn general_dependents(
    data: &crate::data::GameData,
    c: &Value,
    sc: &crate::snapshot::SquadChar,
    selected: Option<&crate::skill::SkillDef>,
    mode: u8,
    comps: &[crate::prefab::Comp],
) -> Option<Result<crate::opcomp::GeneralPlan, String>> {
    #[derive(Clone, Copy)]
    enum D {
        PartnerAura,
        Orbit,
        Inspire,
        InspirePulse,
        DuelDot,
        ChargeEnd,
        MoveDuel,
        Rings,
        Candle,
        Steal,
        DamageElement(u8),
        LockBombard,
        Timbre,
        Notes,
        StackSplash,
    }
    let classes = |allow: &[&str]| comps.iter().all(|a| allow.contains(&a.class.as_str()));
    let buffs: Vec<_> = comps
        .iter()
        .flat_map(|a| a.buffs.values().flatten())
        .collect();
    let dynamic_timbre = buffs.len() == 1
        && buffs[0].template == "empty"
        && buffs[0].abnormal_flags.is_empty()
        && (buffs[0].mods == vec![(7, 0, 0., true)] || buffs[0].mods == vec![(1, 1, 0., true)]);
    let note_sources = comps
        .iter()
        .filter(|a| a.class == "UpdateAtkScaleFromSourceData")
        .all(|a| {
            a.opts
                .get("_atkScaleConfig")
                .and_then(Value::as_array)
                .is_some_and(|cs| {
                    cs.len() == 1
                        && cs[0]["source"] == 1
                        && cs[0]["defaultValue"] == 1.
                        && cs[0]["atkScaleKey"] == "atk_scale"
                })
        });
    let shape = if classes(&[
        "AuraAbility",
        "AutoLoadBoxRange",
        "TargetValidator",
        "EmptyAbility",
        "AdvancedSelector",
        "PassiveBuffAbility",
    ]) && comps.iter().any(|a| a.class == "EmptyAbility")
        && comps.iter().any(|a| {
            a.class == "AdvancedSelector"
                && a.opt_i64("_postFilter") == 9
                && a.opt_i64("_targetSide") == 2
                && a.opt_i64("_maxNum") == 1
        })
        && buffs.len() == 1
        && buffs[0].template == "empty"
        && buffs[0].mods.is_empty()
        && (buffs[0].abnormal_flags.is_empty() || buffs[0].abnormal_flags == ["24"])
    {
        // [STUB EmptyAbility/AdvancedSelector] LockBombard already owns
        // stopping normal attacks, repeated locks, and the final bombardment.
        D::LockBombard
    } else if comps.len() == 1
        && comps[0].class == "ActiveBuffAbility"
        && comps[0].opt_i64("_waitForAttackEvent") == 1
        && buffs.len() == 1
        && buffs[0].mods.is_empty()
        && buffs[0].template.ends_with("_range")
        && buffs[0].key == buffs[0].template
    {
        D::StackSplash
    } else if dynamic_timbre && comps.len() == 1 && comps[0].class == "PassiveBuffAbility" {
        D::Timbre
    } else if dynamic_timbre
        && note_sources
        && classes(&[
            "PassiveBuffAbility",
            "MultiRangedAttack",
            "BlockedSelector",
            "AbilitySelectableGroup",
            "FilterBuffTargetValidator",
            "UpdateAtkScaleFromSourceData",
            "ComposedRange",
            "BlockedOrAdvancedSelector",
            "SelectorTrigger",
            "ProjectileToTileAbility",
            "AlwaysTrigger",
            "PhysicsRange",
            "TileSelector",
        ])
        && comps
            .iter()
            .any(|a| a.class == "AbilitySelectableGroup" && a.opt_i64("_category") == 4)
        && comps
            .iter()
            .filter(|a| a.class == "MultiRangedAttack")
            .count()
            == 2
        && comps
            .iter()
            .filter(|a| a.class == "MultiRangedAttack")
            .all(|a| {
                a.opt_i64("_additionalTimes") == 1 && matches!(a.opt_i64("_damageType"), 1 | 2)
            })
        && comps
            .iter()
            .filter(|a| a.class == "ProjectileToTileAbility")
            .count()
            == 1
        && comps
            .iter()
            .filter(|a| a.class == "ProjectileToTileAbility")
            .all(|a| a.opt_i64("_damageType") == 2)
    {
        // [STUB AbilitySelectableGroup/MultiRangedAttack] Timbre's ordinary
        // attack emits the selected physical/magical note twice during Fever.
        D::Timbre
    } else if dynamic_timbre
        && note_sources
        && buffs[0].mods == vec![(7, 0, 0., true)]
        && classes(&[
            "AbilitySelectableGroup",
            "MultiRangedAttack",
            "MultiProjectileToTileAbility",
            "UpdateAtkScaleFromSourceData",
            "MultiTargetValidator",
            "FilterBuffTargetValidator",
            "AdvancedCharacterValidator",
            "ComposedRange",
            "BlockedOrAdvancedSelector",
            "SelectorTrigger",
            "AlwaysTrigger",
            "PhysicsRange",
            "TileSelector",
            "PassiveBuffAbility",
        ])
        && comps
            .iter()
            .any(|a| a.class == "AbilitySelectableGroup" && a.opt_i64("_category") == 4)
        && comps
            .iter()
            .filter(|a| {
                matches!(
                    a.class.as_str(),
                    "MultiRangedAttack" | "MultiProjectileToTileAbility"
                )
            })
            .count()
            == 2
        && comps
            .iter()
            .filter(|a| {
                matches!(
                    a.class.as_str(),
                    "MultiRangedAttack" | "MultiProjectileToTileAbility"
                )
            })
            .all(|a| a.opt_i64("_additionalTimes") == 1 && a.opt_i64("_damageType") == 2)
        && comps
            .iter()
            .any(|a| a.class == "BlockedOrAdvancedSelector" && a.opt_i64("_postFilter") == 8)
    {
        D::Notes
    } else if comps.len() == 1
        && comps[0].class == "StealAttributeAbility"
        && comps[0].opt_i64("_attributeType") == 7
        && comps[0].opt_i64("_formulaType") == 2
        && comps[0].opt_i64("_finishTargetBuffWhenInvalid") == 1
    {
        D::Steal
    } else if comps.len() == 1
        && comps[0].class == "PassiveBuffAbility"
        && buffs.len() == 1
        && buffs[0].key == "ep_damage_based_on_damage_value"
        && buffs[0].mods.is_empty()
    {
        let element = buffs[0].bb.iter().find(|(k, _, _)| k == "element_type")?.1;
        let damage = buffs[0].bb.iter().find(|(k, _, _)| k == "damage_type")?.1;
        if damage != 4. || !(element == 1. || element == 4.) {
            return None;
        }
        D::DamageElement(element as u8)
    } else if classes(&[
        "AuraAbility",
        "AutoLoadBoxRange",
        "TargetValidator",
        "EmptyAbility",
        "AdvancedSelector",
    ]) && buffs.len() == 1
        && buffs[0].template.ends_with("[aura_trigger]")
        && buffs[0].mods.is_empty()
    {
        // The same class selects a highest-ATK partner in one skill and
        // independent highest-attribute recipients in the other.
        D::PartnerAura
    } else if classes(&[
        "AuraAbility",
        "AutoLoadBoxRange",
        "FilterBuffTargetValidator",
    ]) && buffs.len() == 1
        && buffs
            .iter()
            .any(|b| b.template == "atk_to_atk[final_addition]")
        && comps.iter().any(|a| {
            a.class == "FilterBuffTargetValidator"
                && a.opts
                    .get("_buffs")
                    .is_some_and(|v| v == &serde_json::json!(["immune_to_encourage"]))
        })
    {
        D::Orbit
    } else if classes(&[
        "EmptyAbility",
        "AutoLoadBoxRange",
        "AdvancedSelectorWithTagAndBuffKey",
        "AuraAbility",
        "TargetValidator",
        "FilterBuffTargetValidator",
    ]) && comps.iter().any(|a| {
        a.class == "TargetValidator"
            && a.opts
                .get("_targetOptions")
                .is_some_and(|v| v["purposeMask"] == 2 && v["targetSide"] == 1)
    }) && buffs
        .iter()
        .any(|b| b.template == "atk_to_atk[final_addition]")
        && buffs
            .iter()
            .any(|b| b.template == "def_to_def[final_addition]")
    {
        D::Inspire
    } else if classes(&[
        "AbilityFirstSucceedGroup",
        "Heal",
        "AutoLoadBoxRange",
        "AdvancedSelectorWithTagAndBuffKey",
        "AdvancedSelector",
        "MeleeAttack",
        "AuraAbility",
        "FilterBuffTargetValidator",
    ]) && comps.iter().any(|a| a.class == "AbilityFirstSucceedGroup")
        && comps.iter().filter(|a| a.class == "Heal").count() == 2
        && buffs
            .iter()
            .any(|b| b.template == "atk_to_atk[final_addition]")
    {
        D::InspirePulse
    } else if comps.len() == 1
        && comps[0].class == "PassiveBuffAbility"
        && buffs.len() == 3
        && buffs.iter().filter(|b| b.template == "empty").count() == 2
        && buffs.iter().any(|b| {
            b.template.ends_with("[damage]")
                && b.trigger
                    .is_some_and(|(_, _, dt, _, _)| (dt - 1.).abs() < 1e-6)
        })
    {
        D::DuelDot
    } else if comps.len() == 1
        && comps[0].class == "PassiveBuffAbility"
        && buffs.len() == 1
        && buffs[0].template.ends_with("_end[check]")
    {
        D::ChargeEnd
    } else if comps.len() == 1
        && comps[0].class == "PassiveBuffAbility"
        && buffs
            .iter()
            .any(|b| b.template.ends_with("[bonus]") || b.template.ends_with("[restore]"))
        && buffs.iter().all(|b| {
            [
                "[bonus]",
                "[disable_sp]",
                "[target_holder]",
                "[target_timer]",
                "[undeadable]",
                "[restore]",
            ]
            .iter()
            .any(|end| b.template.ends_with(end))
        })
    {
        D::MoveDuel
    } else if classes(&["TargetValidator", "GlobalAuraAbility"])
        && buffs.len() == 1
        && buffs[0].template.ends_with("[aura]")
    {
        D::Rings
    } else if classes(&[
        "EmptyAbility",
        "AutoLoadBoxRange",
        "BlockedAndAdvancedSelector",
        "GlobalRange",
        "AdvancedSelectorWithTagAndBuffKey",
        "PassiveBuffAbility",
    ]) && buffs.len() == 1
        && buffs[0].template.ends_with("[create_entlec]")
    {
        D::Candle
    } else {
        return None;
    };
    fn identity(s: &str) -> String {
        // Asset identity only: native skill and mode-buff names use both
        // `_s_2` and `_s2` spellings. This never selects a behavior by ID.
        let mut out = s.strip_prefix("skchr_").unwrap_or(s).to_string();
        for n in 1..=9 {
            out = out
                .replace(&format!("_s_{n}"), &format!("_{n}"))
                .replace(&format!("_s{n}"), &format!("_{n}"));
        }
        out
    }
    for entry in c["skills"].as_array().into_iter().flatten() {
        let Some(id) = entry["skillId"].as_str() else {
            continue;
        };
        let level = sc.main_skill_lvl;
        let lv = &data.skill_table[id]["levels"][level.saturating_sub(1)];
        let Some(prefab) = lv["prefabId"].as_str() else {
            continue;
        };
        let bb = blackboard(&lv["blackboard"]);
        let native = crate::opcomp::data().skills.get(prefab);
        let native_mode = native.is_some_and(|items| {
            items.iter().any(|a| {
                a.opts
                    .get("_attackBlackboardModeIndex")
                    .and_then(Value::as_u64)
                    == Some(mode as u64)
                    || a.buffs
                        .values()
                        .flatten()
                        .flat_map(|b| &b.bb)
                        .any(|(key, value, _)| key == "mode" && *value == mode as f64)
            })
        });
        let resource = identity(prefab);
        let named_owner = buffs.iter().any(|b| {
            let key = identity(&b.key);
            key == resource
                || key.starts_with(&format!("{resource}["))
                || key.starts_with(&format!("{resource}_"))
        });
        let steal_owner = matches!(shape, D::Steal)
            && ["_stealOnceBBKey", "_stealMaxBBKey"].iter().all(|key| {
                comps[0]
                    .opts
                    .get(*key)
                    .and_then(Value::as_str)
                    .is_some_and(|key| bb.contains_key(&format!("attack@{key}")))
            });
        let elemental_owner =
            matches!(shape, D::DamageElement(_)) && bb.contains_key("attack@ep_damage_ratio");
        if !native_mode && !named_owner && !steal_owner && !elemental_owner {
            continue;
        }
        let def = selected
            .filter(|s| s.skill_id == id)
            .cloned()
            .or_else(|| crate::skill::compile_for(&data.skill_table, id, level, Some(&sc.char_id)));
        let Some(def) = def.filter(|s| {
            s.refusal.is_none()
                && s.text_unresolved.is_empty()
                && !matches!(s.family, crate::skill::Family::Unsupported(_))
        }) else {
            continue;
        };
        let Some(p) = def.prefab.as_ref() else {
            continue;
        };
        let active = p.active_buff_text.as_ref();
        let social = p.other_ak.as_ref().and_then(|p| p.social.as_ref());
        let valid = match shape {
            D::PartnerAura => social.is_some_and(|p| match p.kind {
                crate::prefab_other_ak_social::Kind::ElementShare => {
                    p.values.contains_key("ep_damage_ratio")
                        && p.values.contains_key("attack_speed")
                }
                crate::prefab_other_ak_social::Kind::Highest => [
                    "cello_s_3[max_hp].max_hp",
                    "cello_s_3[atk].atk",
                    "cello_s_3[def].def",
                ]
                .iter()
                .all(|k| p.values.contains_key(*k)),
                _ => false,
            }),
            D::Orbit => active.and_then(|p| p.field.as_ref()).is_some_and(|p| {
                p.kind == crate::prefab_active_field::Kind::Orbit
                    && p.values.contains_key("attack@atk")
                    && p.values.contains_key("extra_cnt")
            }),
            D::Inspire => p
                .healing
                .as_ref()
                .and_then(|p| p.mode.as_ref())
                .is_some_and(|p| {
                    p.inspire_atk > Fp::ZERO
                        && p.inspire_def > Fp::ZERO
                        && p.fixed_on_damage > Fp::ZERO
                }),
            D::InspirePulse => p
                .healing
                .as_ref()
                .and_then(|p| p.mode.as_ref())
                .is_some_and(|p| {
                    p.inspire_atk > Fp::ZERO
                        && p.random_enemy
                        && p.pulse > Fp::ZERO
                        && p.damage > Fp::ZERO
                        && p.heal > Fp::ZERO
                }),
            D::DuelDot => active.and_then(|p| p.clauses.as_ref()).is_some_and(|p| {
                p.kind == crate::prefab_active_clauses::Kind::DuelDot
                    && p.values.contains_key("attack@value")
                    && p.values.contains_key("attack@damage")
            }),
            D::ChargeEnd => p.special_cc.as_ref().is_some_and(|p| {
                p.kind == crate::crowd_special::Kind::ChargeEndBlast
                    && [
                        "atk",
                        "attack@atk_scale",
                        "attack@stun",
                        "damage_resistance",
                    ]
                    .iter()
                    .all(|k| p.values.contains_key(*k))
            }),
            D::MoveDuel => p
                .other_ak
                .as_ref()
                .and_then(|p| p.moves.as_ref())
                .is_some_and(|p| {
                    p.kind == crate::prefab_other_ak_moves::Kind::Duel
                        && p.values.contains_key("attack@finish_listener_duration")
                }),
            D::Rings => p.ability_group.as_ref().is_some_and(|p| {
                p.kind == crate::prefab_ability_group::Kind::PhysicalRings
                    && p.values.contains_key("interval")
                    && p.values.contains_key("atk_scale")
            }),
            D::Candle => active.and_then(|p| p.field.as_ref()).is_some_and(|p| {
                p.kind == crate::prefab_active_field::Kind::Candle
                    && p.values.contains_key("attack@max_hp_scale")
                    && p.values.contains_key("attack@max_target")
            }),
            D::Steal => active.and_then(|p| p.clauses.as_ref()).is_some_and(|p| {
                p.kind == crate::prefab_active_clauses::Kind::InvisSteal
                    && p.values.contains_key("attack@steal_atk_speed")
                    && p.values.contains_key("attack@steal_atk_speed_max")
            }),
            D::DamageElement(1) => active.and_then(|p| p.on_attack.as_ref()).is_some_and(|p| {
                p.kind == crate::prefab_active_attack::Kind::Neural
                    && p.values.contains_key("attack@ep_damage_ratio")
            }),
            D::DamageElement(4) => active.and_then(|p| p.clauses.as_ref()).is_some_and(|p| {
                p.kind == crate::prefab_active_clauses::Kind::Apoptosis
                    && p.values.contains_key("attack@ep_damage_ratio")
            }),
            D::DamageElement(_) => false,
            D::LockBombard => p.ammo.as_ref().is_some_and(|p| {
                p.kind == crate::ammo::Kind::LockBombard
                    && p.capacity > 0
                    && [
                        "attack@aim_interval",
                        "attack@emit_offset",
                        "attack@proj_atk_scale_1",
                        "attack@dist_1",
                        "attack@proj_atk_scale_2",
                        "attack@dist_2",
                    ]
                    .iter()
                    .all(|k| p.values.contains_key(*k))
            }),
            D::Timbre => p.other_modes_remaining.as_ref().is_some_and(|p| {
                p.kind == crate::skill_other_modes::Kind::Timbre
                    && ["attack@atk", "attack@attack_speed", "attack@passby_delay"]
                        .iter()
                        .all(|k| p.values.contains_key(*k))
            }),
            D::Notes => p.other_lz_attacks.as_ref().is_some_and(|p| {
                p.kind == crate::prefab_other_lz_attacks::Kind::Notes
                    && p.values.contains_key("attack@atk_scale")
                    // This native sidecar is an authored zero AS modifier;
                    // it must not acquire a new unconsumed nonzero operand.
                    && p.values.get("attack@attack_speed") == Some(&Fp::ZERO)
            }),
            D::StackSplash => p.special_cc.as_ref().is_some_and(|p| {
                p.kind == crate::crowd_special::Kind::StackSplash
                    && [
                        "atk",
                        "attack@atk",
                        "attack@stun",
                        "attack@stun_main",
                        "attack@max_stack_cnt",
                        "base_attack_time",
                        "attack@ability_range_forward_extend",
                    ]
                    .iter()
                    .all(|k| p.values.contains_key(*k))
            }),
        };
        if valid {
            return Some(Ok(crate::opcomp::GeneralPlan {
                abilities: vec![],
                controlled_marks: vec![],
            }));
        }
    }
    None
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn explicit_initial_device_stock_does_not_rewrite_capacity_or_other_talents() {
        let mut c = serde_json::json!({"tokenKey":"device","description":"携带3个支援装置（最多部署2个）","blackboard":[{"key":"cnt","value":4},{"key":"max_deploy_count","value":2}]});
        normalize_stock(&mut c);
        assert_eq!(c["blackboard"][0]["value"], 3);
        assert_eq!(c["blackboard"][1]["value"], 2);
        c["description"] = serde_json::json!("可以使用4个幻影");
        c["blackboard"][0]["value"] = serde_json::json!(4);
        normalize_stock(&mut c);
        assert_eq!(c["blackboard"][0]["value"], 4);
    }
    #[test]
    fn splash_carrier_needs_matching_selected_trait_consumer() {
        let sc: crate::snapshot::SquadChar = serde_json::from_value(
            serde_json::json!({"charId":"example","evolvePhase":2,"level":80}),
        )
        .unwrap();
        let mut ch = serde_json::json!({"talents":[{"candidates":[{"$equipmentResource":"module","blackboard":[{"key":"attack@cnt","value":3},{"key":"attack@e_002_atk_scale","value":1.15}]}]}]});
        assert!(project_traits(&mut ch, &serde_json::json!({"parts":[]}), &sc).is_err());
        assert!(ch["talents"][0]["candidates"][0]["$equipmentLiteralPartHandled"].is_null());
    }
    #[test]
    fn general_delegation_requires_the_matching_declared_typed_skill_consumer() {
        let data =
            crate::data::GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap();
        let sc:crate::snapshot::SquadChar=serde_json::from_value(serde_json::json!({"charId":"char_613_acmedc","evolvePhase":2,"level":80,"mainSkillLvl":1,"skillIndex":0})).unwrap();
        let c = &data.character_table[&sc.char_id];
        let comps = &crate::opcomp::traits_data().mode_general[&sc.char_id][&2];
        assert!(general(&data, c, &sc, None, 2, comps).unwrap().is_ok());
        let mut missing = c.clone();
        missing["skills"] = serde_json::json!([]);
        assert!(general(&data, &missing, &sc, None, 2, comps).is_none());
        let native = crate::opcomp::compile_mode_general_with_context(
            &sc.char_id,
            false,
            Some((&data, &missing, &sc, None)),
        );
        assert!(
            native
                .iter()
                .find(|(mode, _)| *mode == 2)
                .unwrap()
                .1
                .is_err(),
            "missing typed owner must not turn the native missing-blackboard refusal into success"
        );
    }
    #[test]
    fn attribute_steal_delegation_checks_the_native_attribute_and_blackboard_names() {
        let data =
            crate::data::GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap();
        let sc:crate::snapshot::SquadChar=serde_json::from_value(serde_json::json!({"charId":"char_4087_ines","evolvePhase":2,"level":90,"mainSkillLvl":1,"skillIndex":0})).unwrap();
        let c = &data.character_table[&sc.char_id];
        let comps = &crate::opcomp::traits_data().mode_general[&sc.char_id][&1];
        assert!(general(&data, c, &sc, None, 1, comps).unwrap().is_ok());
        let mut different = comps.clone();
        different[0]
            .opts
            .insert("_attributeType".into(), serde_json::json!(9));
        assert!(general(&data, c, &sc, None, 1, &different).is_none());
        let mut missing = c.clone();
        missing["skills"] = serde_json::json!([]);
        assert!(general(&data, &missing, &sc, None, 1, comps).is_none());
    }
    #[test]
    fn servant_general_requires_the_selected_real_companion_host() {
        let data =
            crate::data::GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap();
        let sc: crate::snapshot::SquadChar = serde_json::from_value(serde_json::json!({
            "charId":"char_450_necras","evolvePhase":2,"level":80,"mainSkillLvl":1,"skillIndex":0
        }))
        .unwrap();
        let c = &data.character_table[&sc.char_id];
        let comps = &crate::opcomp::traits_data().mode_general[&sc.char_id][&0];
        // TEXT: the full death-spawn/upgrade clause delegates only to its
        // actual bound Servant host, never merely to an ability-group shape.
        assert!(general(&data, c, &sc, None, 0, comps).unwrap().is_ok());
        let mut different = comps.clone();
        different
            .iter_mut()
            .find(|a| a.class == "SpawnTokenOnTileByIDAbility")
            .unwrap()
            .opts
            .insert("_tokenId".into(), serde_json::json!("unbound_companion"));
        assert!(general(&data, c, &sc, None, 0, &different).is_none());
        let mut missing = c.clone();
        missing["talents"] = serde_json::json!([]);
        assert!(general(&data, &missing, &sc, None, 0, comps).is_none());
    }
    #[test]
    fn timbre_general_rejects_an_unowned_extra_hit_damage_type() {
        let data =
            crate::data::GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap();
        let sc: crate::snapshot::SquadChar = serde_json::from_value(serde_json::json!({
            "charId":"char_4182_oblvns","evolvePhase":2,"level":90,"mainSkillLvl":1,"skillIndex":1
        }))
        .unwrap();
        let c = &data.character_table[&sc.char_id];
        let comps = &crate::opcomp::traits_data().mode_general[&sc.char_id][&3];
        // TEXT: Fever's extra note is the selected physical/magical Timbre
        // packet. The same asset cannot silently delegate a true-damage copy.
        assert!(general(&data, c, &sc, None, 3, comps).unwrap().is_ok());
        let mut different = comps.clone();
        different
            .iter_mut()
            .find(|a| a.class == "MultiRangedAttack")
            .unwrap()
            .opts
            .insert("_damageType".into(), serde_json::json!(3));
        assert!(general(&data, c, &sc, None, 3, &different).is_none());
        let mut missing = c.clone();
        missing["skills"] = serde_json::json!([]);
        assert!(general(&data, &missing, &sc, None, 3, comps).is_none());
    }
}
