//! [STUB CastSkillWithLimitTimes] Ammo and special-duration skill text.
//! Selected-level blackboards supply values; prose supplies trigger and end conditions.
use crate::{
    attributes::{Attr, FormulaItem},
    buff::AttackMod,
    data::DamageType,
    fp::Fp,
    skill::{blackboard, render},
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    None,
    DelayedSplash,
    Mucus,
    McnistVolley,
    DodgeAmmo,
    CloseVolley,
    CloseVolleyMagic,
    StackingAmmo,
    LethalAmmo,
    MedicalUnit,
    BurningAmmo,
    ShieldBomb,
    AimShot,
    LockBombard,
    ArrowRain,
    EnergyBounce,
    CounterAmmo,
    McnistShield,
    Token,
    Takeoff,
    Steal,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub kind: Kind,
    pub values: BTreeMap<String, Fp>,
    pub charged_capacity: Option<u32>,
    pub capacity: u32,
    pub per_attack: u32,
    pub attack: AttackMod,
    pub mods: Vec<(Attr, FormulaItem, Fp)>,
    pub camouflage: bool,
    pub cost_per_attack: i64,
    pub penetrate_fixed: Fp,
    pub immediate_heal: Option<Fp>,
    pub max_triggers: Option<u32>,
    pub ranged_weapon_first: bool,
    pub trigger_first_talent: bool,
    pub first_talent_stun: Option<Fp>,
    pub stun_scale: Option<Fp>,
    pub frozen_scale: Option<Fp>,
    pub cold_on_hit: Option<Fp>,
    pub abnormal_heal: bool,
    pub heal_scale: Option<Fp>,
    pub trait_heal: Option<Fp>,
    pub close_random: bool,
    pub flying_first: bool,
    pub laterano: BTreeSet<String>,
    pub wanted_interval: Fp,
    pub wanted_damage_scale: Fp,
    pub token: Option<crate::ammo_token::Plan>,
}

fn capacity(text: &str, bb: &BTreeMap<String, f64>) -> Option<u32> {
    for key in ["attack@trigger_time", "trigger_time", "attack@s2.trigger_time", "attack@s3_trigger_time"] {
        if let Some(value) = bb.get(key) {
            return (*value > 0.0).then_some(*value as u32);
        }
    }
    for prefix in ["攻击装有", "技能拥有"] {
        if let Some(tail) = text.split(prefix).nth(1) {
            let digits: String = tail.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect();
            if let Ok(value) = digits.parse::<u32>() {
                return (value > 0).then_some(value);
            }
        }
    }
    None
}

fn allowed(bb: &BTreeMap<String, f64>, keys: &[&str]) -> bool {
    bb.keys().all(|key| keys.contains(&key.as_str()))
}

/// Accept only complete prose/key shapes whose compound clauses are implemented here.
pub fn compile(lv: &Value) -> Option<Plan> {
    if lv["durationType"].as_i64()? == 0 {
        return None;
    }
    let bb = blackboard(&lv["blackboard"]);
    if bb.values().any(|value| !value.is_finite()) {
        return None;
    }
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    if !missing.is_empty() || !text.contains("弹药") && !text.contains("子弹") {
        return None;
    }
    let scale = text.contains("每次攻击造成相当于攻击力") && bb.contains_key("attack@atk_scale");
    let extra_target = text.contains("额外攻击1名敌人");
    let direct = allowed(&bb, &["attack@atk_scale", "attack@trigger_time"])
        && (scale || extra_target)
        && !text.contains("主动关闭")
        && !text.contains("五连击");
    let cost = allowed(&bb, &["atk", "attack_speed", "cost", "attack@trigger_time"])
        && text.contains("每次攻击时获得")
        && text.contains("迷彩");
    let fuze = allowed(&bb, &["ability_range_forward_extend", "atk", "attack_speed", "attack@trigger_time"])
        && text.contains("攻击距离");
    let penetrate = allowed(&bb, &["atk", "def_penetrate_fixed", "attack@trigger_time"])
        && text.contains("无视目标");
    let immediate_heal = allowed(&bb, &["skill_max_trigger_time", "attack@trigger_time", "heal_scale", "base_attack_time"])
        && text.contains("立即对自身进行一次");
    let inside2 = allowed(&bb, &["atk", "base_attack_time", "attack@trigger_time"])
        && text.contains("优先攻击使用远程武器的敌人");
    let ash = allowed(&bb, &["base_attack_time", "ash_s_2[atk_scale].atk_scale"])
        && text.contains("立即触发第一天赋");
    let aurora = allowed(&bb, &["atk", "base_attack_time", "attack@cold", "atk_scale"])
        && text.contains("若目标已经处于")
        && text.contains("冻结");
    let chen1 = allowed(&bb, &["atk", "attack@trigger_time"])
        && text.contains("对攻击范围内的所有敌人应用特性加成");
    let abnormal_heal = allowed(&bb, &["attack_speed", "heal_scale", "attack@trigger_time", "atk"])
        && text.contains("只在治疗")
        && text.contains("异常状态");
    let toddi = allowed(&bb, &["base_attack_time", "attack@atk_scale", "attack@splash_atk_scale", "attack@trigger_time", "attack@splash_projectile_delay_time"])
        && text.contains("发射龙矢");
    let mucus = (allowed(&bb, &["atk", "attack@move_speed", "attack@def", "attack@projectile_life_time", "attack@trigger_time", "attack@another_trigger_time"])
        || allowed(&bb, &["atk", "attack@move_speed", "attack@def", "attack@projectile_life_time", "attack@trigger_time"]))
        && text.contains("粘液");
    let mcnist = allowed(&bb, &["attack@atk_scale", "attack@trigger_time", "attack@times", "base_attack_time", "attack@projectile_delay_time", "attack@projectile_range", "attack@interval"])
        && text.contains("五连击");
    let dodge = allowed(&bb, &["atk", "def", "block_cnt", "prob", "recover_cnt", "attack@trigger_time"])
        && text.contains("闪避并补充");
    let skybx = allowed(&bb, &["attack@atk_scale", "attack@trigger_time"])
        && text.contains("主动关闭时发射剩余全部弹药");
    let angel1 = allowed(&bb, &["attack@atk_scale", "attack@trigger_time", "range_id"])
        && text.contains("主动关闭时发射剩余所有弹药");
    let horn = allowed(&bb, &["attack@s2.atk_scale", "attack@s2.magic_atk_scale", "attack@s2.hp_ratio", "attack@s2.trigger_time", "hp_ratio"])
        && text.contains("过载");
    let excu3 = allowed(&bb, &["atk", "attack@atk", "trait_ratio", "attack@final_atk_scale", "base_attack_time", "attack@trigger_time", "attack@max_stack_cnt"])
        && text.contains("每消耗1颗弹药攻击力额外");
    let lethal = allowed(&bb, &["atk", "def", "ammo_cost", "attack@trigger_time"])
        && text.contains("致命伤害");
    let medical = allowed(&bb, &["atk", "attack@atk_scale", "attack@heal_scale", "attack@sluggish", "attack@trigger_time"])
        && text.contains("射出医疗单元");
    let burning = allowed(&bb, &["atk", "base_attack_time", "attack@trigger_time", "attack@atk_scale", "lose_hp_scale", "ammo_recover", "skill_max_trigger_time"])
        && text.contains("灼燃损伤");
    let shield_bomb = allowed(&bb, &["atk", "jesca2_s_3_token[def].def", "ability_range_forward_extend", "base_attack_time", "attack@extrabomb.stun", "attack@extrabomb.atk_scale", "attack@trigger_time", "attack@extrabomb.projectile_range", "jesca2_s_3[def].def"])
        && text.contains("机动盾牌存在时");
    let aim = allowed(&bb, &["attack_speed", "atk", "attack@trigger_time", "attack@aim_duration", "attack@trig_cnt", "attack@interval", "attack@ex_atk_scale", "attack@main_atk_scale", "attack@fin_atk_scale"])
        && text.contains("被通缉敌人");
    let lock = allowed(&bb, &["attack@trigger_time", "attack@projectile_range", "attack@aim_interval", "attack@emit_offset", "attack@proj_atk_scale_1", "attack@dist_1", "attack@proj_atk_scale_2", "attack@dist_2", "attack@limited_hit_time"])
        && text.contains("依次锁定敌人");
    let arrow = allowed(&bb, &["base_attack_time", "attack@s3_stun", "attack@s3_atk_scale", "attack@s3_trigger_time", "attack@s3_max_hit_num"])
        && text.contains("箭雨");
    let energy = allowed(&bb, &["attack_speed", "attack@bounce_atk_scale", "attack@delay", "attack@trigger_time", "merge_hit_cnt", "attack@base_atk_scale"])
        && text.contains("转置能量");
    let counter = allowed(&bb, &["atk", "def", "max_hp", "ammo", "attack@max_target", "attack@trigger_time", "base_attack_time"])
        && text.contains("受到攻击时立即向攻击范围内最多");
    let shield = allowed(&bb, &["atk", "hp_ratio", "trigger_time", "range_radius", "atk_scale", "not_combat"])
        && text.contains("屏障被摧毁时");
    let token = crate::ammo_token::compile(lv);
    let takeoff = allowed(&bb, &["attack@atk_scale", "attack@max_target", "move_speed", "aglna2_s_3[unblocked].attack_speed", "aglna2_s_3[blocked].attack_speed", "atk", "damage_resistance", "attack@attack_range_id", "attack@max_walk_target", "attack@trigger_time"])
        && text.contains("对空庇护");
    let steal = allowed(&bb, &["attack@atk_scale", "attack@trigger_time", "addtional_ammo_each", "max_target", "recover_each_cnt", "shield_max_hp_ratio", "shield_max_duration", "steal", "base_attack_time", "steal_max"])
        && text.contains("偷取") && text.contains("攻击速度");
    if !(direct || cost || fuze || penetrate || immediate_heal || inside2 || ash || aurora || chen1 || abnormal_heal || toddi || mucus || mcnist || dodge || skybx || angel1 || horn || excu3 || lethal || medical || burning || shield_bomb || aim || lock || arrow || energy || counter || shield || token.is_some() || takeoff || steal) {
        return None;
    }
    let kind = if let Some((kind, _)) = &token {
        *kind
    } else if takeoff {
        Kind::Takeoff
    } else if steal {
        Kind::Steal
    } else if toddi {
        Kind::DelayedSplash
    } else if mucus {
        Kind::Mucus
    } else if mcnist {
        Kind::McnistVolley
    } else if dodge {
        Kind::DodgeAmmo
    } else if skybx || angel1 {
        Kind::CloseVolley
    } else if horn {
        Kind::CloseVolleyMagic
    } else if excu3 {
        Kind::StackingAmmo
    } else if lethal {
        Kind::LethalAmmo
    } else if medical {
        Kind::MedicalUnit
    } else if burning {
        Kind::BurningAmmo
    } else if shield_bomb {
        Kind::ShieldBomb
    } else if aim {
        Kind::AimShot
    } else if lock {
        Kind::LockBombard
    } else if arrow {
        Kind::ArrowRain
    } else if energy {
        Kind::EnergyBounce
    } else if counter {
        Kind::CounterAmmo
    } else if shield {
        Kind::McnistShield
    } else {
        Kind::None
    };
    let mut mods = Vec::new();
    for (attr, item) in [
        (Attr::MaxHp, FormulaItem::Multiplier),
        (Attr::Atk, FormulaItem::Multiplier),
        (Attr::Def, FormulaItem::Multiplier),
        (Attr::AttackSpeed, FormulaItem::Addition),
        (Attr::BaseAttackTime, FormulaItem::Addition),
        (Attr::BlockCnt, FormulaItem::Addition),
        (Attr::AbilityRangeForwardExtend, FormulaItem::Addition),
    ] {
        if attr == Attr::BaseAttackTime && kind == Kind::CounterAmmo {
            continue;
        }
        if let Some(value) = bb.get(attr.bb_key()) {
            mods.push((attr, item, Fp::from_data(*value)));
        }
    }
    if text.contains("不容易成为敌人的攻击目标") {
        mods.push((Attr::TauntLevel, FormulaItem::Addition, -Fp::ONE));
    }
    if let Some(value) = bb.get("jesca2_s_3[def].def") {
        mods.push((Attr::Def, FormulaItem::Multiplier, Fp::from_data(*value)));
    }
    let value = |key: &str| bb.get(key).copied().map(Fp::from_data);
    let per_attack = if text.contains("每次攻击消耗2发") {
        2
    } else if text.contains("每次攻击消耗5发") {
        5
    } else {
        1
    };
    let all_targets = text.contains("对攻击范围内的所有敌人应用特性加成") || burning;
    let times = if kind == Kind::McnistVolley {
        0
    } else if text.contains("5连击") {
        5
    } else if text.contains("攻击造成两次伤害") {
        2
    } else {
        value("attack@times").map_or(1, |v| v.to_f64().max(1.0) as u32)
    };
    let attack_scale = match kind {
        Kind::ArrowRain => value("attack@s3_atk_scale"),
        Kind::EnergyBounce => value("attack@base_atk_scale"),
        Kind::Token if token.as_ref().is_some_and(|(_, plan)| plan.kind == crate::ammo_token::TokenKind::Wisdel) => value("attack@atk_scale_3"),
        _ if horn => value("attack@s2.atk_scale"),
        _ => value("attack@atk_scale"),
    };
    Some(Plan {
        kind,
        values: bb.clone().into_iter().map(|(key, value)| (key, Fp::from_data(value))).collect(),
        charged_capacity: bb.get("attack@another_trigger_time").map(|value| *value as u32),
        capacity: capacity(&text, &bb)?,
        per_attack,
        attack: AttackMod {
            scale: attack_scale.unwrap_or(Fp::ONE),
            times,
            max_target: if extra_target { 2 } else if all_targets { u32::MAX } else { 1 },
            dtype: if text.contains("物理伤害") {
                Some(DamageType::Physical)
            } else if text.contains("法术伤害") {
                Some(DamageType::Magical)
            } else if text.contains("真实伤害") {
                Some(DamageType::True)
            } else {
                None
            },
        },
        mods,
        camouflage: text.contains("迷彩"),
        cost_per_attack: if cost { bb["cost"] as i64 } else { 0 },
        penetrate_fixed: value("def_penetrate_fixed").unwrap_or(Fp::ZERO),
        immediate_heal: immediate_heal.then(|| value("heal_scale")).flatten(),
        max_triggers: bb.get("skill_max_trigger_time").copied().filter(|v| *v >= 0.0).map(|v| v as u32),
        ranged_weapon_first: inside2,
        trigger_first_talent: ash,
        first_talent_stun: None,
        stun_scale: ash.then(|| value("ash_s_2[atk_scale].atk_scale")).flatten(),
        frozen_scale: aurora.then(|| value("atk_scale")).flatten(),
        cold_on_hit: aurora.then(|| value("attack@cold")).flatten(),
        abnormal_heal,
        heal_scale: abnormal_heal.then(|| value("heal_scale")).flatten(),
        trait_heal: None,
        close_random: skybx || angel1,
        flying_first: angel1,
        laterano: BTreeSet::new(),
        wanted_interval: Fp::ZERO,
        wanted_damage_scale: Fp::ONE,
        token: token.map(|(_, plan)| plan),
    })
}

/// [STUB Talent] The selected first-talent blackboard supplies Ash's cast stun.
pub(crate) fn bind(
    skill: &mut crate::skill::SkillDef,
    character: &Value,
    squad: &crate::snapshot::SquadChar,
    character_table: &Value,
) {
    if skill.prefab.as_ref().and_then(|p| p.ammo.as_ref()).is_none() {
        return;
    }
    let plan = std::sync::Arc::make_mut(std::sync::Arc::make_mut(skill.prefab.as_mut().unwrap()).ammo.as_mut().unwrap());
    if let Some(candidate) = crate::optalent::active_candidate(&character["trait"], squad.evolve_phase as i64, squad.level, squad.potential_rank) {
        let text = candidate["overrideDescripton"].as_str().unwrap_or("");
        if text.contains("每攻击到一个敌人回复自身") {
            if let Some(value) = blackboard(&candidate["blackboard"]).get("value").copied() {
                let ratio = plan.values.get("trait_ratio").copied().unwrap_or(Fp::ONE);
                plan.trait_heal = Some(Fp::from_data(value).mul(ratio));
            }
        }
    }
    if character["nationId"] == "laterano" {
        for (id, entry) in character_table.as_object().into_iter().flatten() {
            if entry["nationId"] == "laterano" {
                plan.laterano.insert(id.clone());
            }
        }
    }
    if plan.kind == Kind::AimShot {
        if let Some(candidate) = character["talents"].as_array().and_then(|talents| talents.first())
            .and_then(|talent| crate::optalent::active_candidate(talent, squad.evolve_phase as i64, squad.level, squad.potential_rank)) {
            let board = blackboard(&candidate["blackboard"]);
            plan.wanted_interval = Fp::from_data(board["interval"]);
            plan.wanted_damage_scale = Fp::from_data(board["damage_scale"]);
        }
    }
    if let Some(token) = plan.token.as_mut().filter(|token| token.kind == crate::ammo_token::TokenKind::Wisdel) {
        if let Some(candidate) = crate::optalent::active_candidate(&character["trait"], squad.evolve_phase as i64, squad.level, squad.potential_rank) {
            let value = blackboard(&candidate["blackboard"]).get("attack@append_atk_scale").copied().unwrap_or(1.0);
            plan.values.insert("trait@aftershock".into(), Fp::from_data(value));
        }
        if let Some(candidate) = character["talents"].as_array().and_then(|talents| talents.first())
            .and_then(|talent| crate::optalent::active_candidate(talent, squad.evolve_phase as i64, squad.level, squad.potential_rank)) {
            let board = blackboard(&candidate["blackboard"]);
            token.talent_main_scale = Fp::from_data(board["attack@main_atk_scale"]);
            token.talent_bomb_scale = Fp::from_data(board["attack@bomb_atk_scale"]);
            token.talent_bomb_stun = Fp::from_data(board["attack@stun"]);
            token.talent_bomb_radius = Fp::from_data(board["attack@range_radius"]);
        }
    }
    if !plan.trigger_first_talent {
        return;
    }
    let selected = character["talents"].as_array().and_then(|talents| talents.first())
        .and_then(|talent| crate::optalent::active_candidate(talent, squad.evolve_phase as i64, squad.level, squad.potential_rank))
        .and_then(|candidate| blackboard(&candidate["blackboard"]).get("stun").copied());
    let Some(stun) = selected else {
        skill.family = crate::skill::Family::Unsupported("ammo_operand_missing");
        skill.refusal = Some("selected first-talent stun missing".into());
        return;
    };
    plan.first_talent_stun = Some(Fp::from_data(stun));
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn fixed_text_ammo_is_read_from_the_rendered_description() {
        let lv = json!({"durationType":1,"description":"攻击间隔略微增大\\n攻击装有9发子弹，打完后技能结束","blackboard":[{"key":"base_attack_time","value":0.25}]});
        assert_eq!(capacity(&render(lv["description"].as_str().unwrap(), &blackboard(&lv["blackboard"])).0, &blackboard(&lv["blackboard"])), Some(9));
    }

    #[test]
    fn unknown_compound_ammo_text_is_not_partially_accepted() {
        let lv = json!({"durationType":1,"description":"攻击力+{atk:0%}，攻击装有{attack@trigger_time}发弹药，主动关闭时发射全部弹药","blackboard":[{"key":"atk","value":1.0},{"key":"attack@trigger_time","value":6.0}]});
        assert!(compile(&lv).is_none());
    }
}
