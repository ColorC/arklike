//! [STUB TriggerWhenTakenDamageAbility/ProbReplaceNextAtkTalent/AtkScaleUp]
//! Complete equipped talent clauses compile to shared ordinary combat hooks.
use crate::{
    data::GameData,
    fp::Fp,
    opcomp::TalentObjs,
    skill::{blackboard, render},
};
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Clone, Debug)]
pub enum Kind {
    NativeRemaining(crate::equipment_native_attack_remaining::Kind),
    Projectile(crate::equipment_projectile_hosts::Kind),
    /// [STUB FilterByTargetHpRatio/AtkScaleUp] Literal strict “低于”.
    TargetHpAttack { below_percent:Fp, scale:Fp },
    NearbyDeathSp {
        own: Fp,
        other: Fp,
    },
    NearbyDeathSpAux {
        other: Fp,
    },
    ReceivedDeployHeal {
        received: Fp,
        scale: Fp,
        modes: Vec<u8>,
    },
    TakenSp {
        sp: Fp,
        extra: Fp,
        prob: f64,
    },
    TakenExtra {
        sp: Fp,
        prob: f64,
    },
    RangedOrUnarmed {
        scale: Fp,
    },
    FrontCritical {
        prob: f64,
        front_prob: f64,
        scale: Fp,
    },
    HeavyScale {
        mass: i64,
        scale: Fp,
    },
    HeavyExtra {
        mass: i64,
        penetration: Fp,
        extra: Fp,
    },
    SkillTargetHits {
        hits: u32,
        scale: Fp,
        slow: Fp,
    },
    SkillTailAttack {
        attack: Fp,
        extra: Fp,
        tail: Fp,
        extra_key: std::sync::Arc<str>,
    },
    ExtraAttack {
        prob: f64,
        prob_add: f64,
        penetration: Fp,
        delay: Fp,
    },
    AmmoStats {
        per: u32,
        cap: u32,
        attack: Fp,
        evade: f64,
        ratio: Fp,
    },
    RangeEnemySpeed {
        count: u32,
        speed: Fp,
    },
    ArtsGrowth {
        append: Fp,
        step: Fp,
        max: u32,
        respawn: Fp,
    },
    ArtsGrowthAux {
        step: Fp,
        max: u32,
        respawn: Fp,
    },
    SkillDamage {
        scale: Fp,
    },
    FirstDeployCost {
        delta: i64,
    },
}
#[derive(Clone, Debug)]
pub struct Plan {
    /// Original selected talent slot for ordinary effect/source attribution.
    pub source_talent: Option<usize>,
    pub kind: Kind,
    pub initial_cost: i64,
    pub members: BTreeSet<String>,
    pub range_id: Option<String>,
    pub grids: Option<Vec<(i32, i32)>>,
}
fn f(v: f64) -> Fp {
    Fp::from_data(v)
}
fn n(v: f64) -> String {
    format!("{v:.4}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}
fn after(text: &str, marker: &str) -> Option<f64> {
    text.split_once(marker)?
        .1
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect::<String>()
        .parse()
        .ok()
}
fn clean(text: &str) -> String {
    let mut out = text.replace('％', "%");
    while let Some(start) = out.find("（+") {
        let Some(offset) = out[start..].find('）') else {
            break;
        };
        let end = offset + start;
        out.replace_range(start..end+'）'.len_utf8(), "");
    }
    out
}
fn raw_templates() -> &'static std::collections::BTreeMap<String, Value> {
    static T: std::sync::OnceLock<std::collections::BTreeMap<String, Value>> =
        std::sync::OnceLock::new();
    T.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("equipment_templates.json"))
            .expect("module templates")
    })
}
fn has_node(v: &Value, wanted: &str) -> bool {
    match v {
        Value::Array(a) => a.iter().any(|v| has_node(v, wanted)),
        Value::Object(m) => {
            m.get("$type").and_then(Value::as_str).is_some_and(|s| {
                s.split(',')
                    .next()
                    .unwrap_or("")
                    .ends_with(&format!("+{wanted}"))
            }) || m.values().any(|v| has_node(v, wanted))
        }
        _ => false,
    }
}
fn raw_node(o: &TalentObjs, wanted: &str) -> bool {
    o.comps
        .iter()
        .flat_map(|c| c.buffs.values().flatten())
        .filter_map(|b| raw_templates().get(&b.template))
        .any(|v| has_node(v, wanted))
}
fn raw_event_node(o: &TalentObjs, event: &str, wanted: &str) -> bool {
    o.comps
        .iter()
        .flat_map(|c| c.buffs.values().flatten())
        .filter_map(|b| raw_templates().get(&b.template))
        .any(|v| has_node(&v["eventToActions"][event], wanted))
}
pub fn compile(c: &Value, o: &TalentObjs) -> Option<Plan> {
    if !c["$equipmentResource"].is_string() && c["$equipmentDataOnly"] != true {
        return None;
    }
    compile_inner(c, o)
}
/// [STUB ListenAmmoConsumeAbility/PassiveBuffAbility] Native and equipped
/// callers share the same complete projectile clause and authored operands.
pub fn compile_native_projectile(c: &Value, o: &TalentObjs) -> Option<Plan> {
    compile_inner(c, o).filter(|p| matches!(p.kind, Kind::Projectile(_)))
}
/// The actual shared native class also backs unequipped/base talent callers.
/// Its complete contract is identical; no equipment marker is fabricated.
pub fn compile_native_extra_attack(c: &Value, o: &TalentObjs) -> Option<Plan> {
    if !o
        .comps
        .iter()
        .chain(o.mode_comps.values().flatten())
        .any(|c| c.class == "ProbReplaceNextAtkTalent")
    {
        return None;
    }
    compile_inner(c, o).filter(|p| matches!(p.kind, Kind::ExtraAttack { .. }))
}
/// [STUB AuraAbility/AutoLoadBoxRange] The base form of the same complete
/// nearby-enemy-death clause must keep its authored four-tile range too.
pub fn compile_native_nearby_death(c:&Value,o:&TalentObjs)->Option<Plan>{
    if !o.comps.iter().any(|p|p.class=="AuraAbility")||!o.comps.iter().any(|p|p.class=="AutoLoadBoxRange"){return None;}
    compile_inner(c,o).filter(|p|matches!(p.kind,Kind::NearbyDeathSp{..}))
}
fn compile_inner(c: &Value, o: &TalentObjs) -> Option<Plan> {
    let bb = blackboard(&c["blackboard"]);
    let (text, _, missing) = render(
        c["description"]
            .as_str()
            .filter(|s| !s.is_empty())
            .or_else(|| c["upgradeDescription"].as_str())
            .unwrap_or(""),
        &bb,
    );
    if !missing.is_empty() || bb.values().any(|x| !x.is_finite()) {
        return None;
    }
    let text = clean(&text);
    let mut initial_cost = 0;
    let kind = if let Some(kind) = crate::equipment_projectile_hosts::compile(&text, &bb, o) {
        Kind::Projectile(kind)
    } else if bb.len()==2&&bb.contains_key("hp_ratio")&&bb.contains_key("atk_scale")
        &&raw_node(o,"FilterByTargetHpRatio")&&raw_node(o,"AtkScaleUp")
        &&text==format!("攻击生命值低于{}%的敌人时攻击力提升至{}%",n(bb["hp_ratio"]*100.0),n(bb["atk_scale"]*100.0)){
        // [STUB FilterByTargetHpRatio] The text's percentage is the literal
        // boundary. 40 is exact in FP; converting 0.4 through f32 is not.
        let percent=n(bb["hp_ratio"]*100.0).parse::<f64>().ok()?;
        Kind::TargetHpAttack{below_percent:f(percent),scale:f(bb["atk_scale"])}
    }else if bb.len()==1&&bb.contains_key("sp")&&text==format!("周围四格内有敌人倒下时获得{}点技力",n(bb["sp"]))
        &&o.comps.iter().any(|p|p.class=="AuraAbility")&&o.comps.iter().any(|p|p.class=="AutoLoadBoxRange"){
        Kind::NearbyDeathSp{own:f(bb["sp"]),other:Fp::ZERO}
    }else if bb.len()==1&&bb.contains_key("sp")&&text.starts_with("周围四格内有敌人倒下时获得")
        &&text==format!("周围四格内有敌人倒下时获得{}点技力，场上随机另一名【先锋】职业干员获得1点技力",n(bb["sp"])){
        Kind::NearbyDeathSp{own:f(bb["sp"]),other:Fp::ONE}
    }else if bb.len()==1&&bb.contains_key("sp")&&c["isHideTalent"]==true
        &&raw_event_node(o,"ON_OWNER_KILLED","CreateBuffUseAbilitySelector")
        &&o.comps.iter().any(|v|v.class=="AdvancedSelector"&&v.opt_i64("_professionMask")==512&&v.opt_i64("_postFilter")==14&&v.opt_i64("_excludeOwner")==1){
        Kind::NearbyDeathSpAux{other:f(bb["sp"])}
    }else if bb.len()==2&&bb.contains_key("heal_scale")&&bb.contains_key("healinrange.heal_scale")
        &&text==format!("自身受到的治疗量+{}%，且部署后立即恢复攻击范围内一名友方干员（优先选取正前方）的生命值，恢复量为阿攻击力的{}%",n((bb["heal_scale"]-1.0)*100.0),n(bb["healinrange.heal_scale"]*100.0)) {
        let modes=c["validModeIndices"].as_array().map(|a|a.iter().map(|v|u8::try_from(v.as_u64()?).ok()).collect::<Option<Vec<_>>>()).unwrap_or_else(||Some(vec![]))?;
        Kind::ReceivedDeployHeal{received:f(bb["heal_scale"]),scale:f(bb["healinrange.heal_scale"]),modes}
    } else if text.starts_with("受到攻击时，回复自己和周围一格内随机一名友方角色")
        && text.contains("且有")
        && text.contains("概率自身额外回复")
    {
        let sp = *bb.get("sp")?;
        let prob = after(&text, "且有")? * 0.01;
        let extra = after(&text, "自身额外回复")?;
        if text!=format!("受到攻击时，回复自己和周围一格内随机一名友方角色{}点技力，且有{}%概率自身额外回复{}点技力",n(sp),n(prob*100.0),n(extra)){return None;}
        Kind::TakenSp {
            sp: f(sp),
            extra: f(extra),
            prob,
        }
    } else if bb.len() == 2
        && bb.contains_key("extra_sp")
        && bb.contains_key("prob")
        && o.comps
            .iter()
            .any(|c| c.class == "TriggerWhenTakenDamageAbility")
    {
        Kind::TakenExtra {
            sp: f(bb["extra_sp"]),
            prob: bb["prob"],
        }
    } else if bb.len() == 1
        && bb.contains_key("atk_scale")
        && text
            == format!(
                "攻击使用远程武器或不攻击的敌人时，攻击力提升至{}%",
                n(bb["atk_scale"] * 100.0)
            )
    {
        Kind::RangedOrUnarmed {
            scale: f(bb["atk_scale"]),
        }
    } else if bb.contains_key("prob")
        && bb.contains_key("prob2")
        && bb.contains_key("atk_scale")
        && text
            == format!(
                "攻击时，{}%几率当次攻击的攻击力提升至{}%。当敌人在正前方两格时，该几率提升到{}%",
                n(bb["prob"] * 100.0),
                n(bb["atk_scale"] * 100.0),
                n(bb["prob2"] * 100.0)
            )
    {
        Kind::FrontCritical {
            prob: bb["prob"],
            front_prob: bb["prob2"],
            scale: f(bb["atk_scale"]),
        }
    } else if bb.len() == 2
        && bb.contains_key("atk_scale")
        && bb.contains_key("value")
        && text
            == format!(
                "攻击重量较重（重量等级大于等于{}）的敌人时，攻击力提升至{}%",
                n(bb["value"]),
                n(bb["atk_scale"] * 100.0)
            )
    {
        Kind::HeavyScale {
            mass: bb["value"] as i64,
            scale: f(bb["atk_scale"]),
        }
    } else if bb.contains_key("extra_atk_scale")
        && bb.contains_key("value")
        && text.contains("无视其防御力的")
        && text.contains("并额外造成")
    {
        let penetration = after(&text, "无视其防御力的")? * 0.01;
        if text!=format!("攻击重量较重（重量等级大于等于{}）的敌人时，无视其防御力的{}%，并额外造成{}%攻击力的物理伤害",n(bb["value"]),n(penetration*100.0),n(bb["extra_atk_scale"]*100.0)){return None;}
        Kind::HeavyExtra {
            mass: bb["value"] as i64,
            penetration: f(penetration),
            extra: f(bb["extra_atk_scale"]),
        }
    } else if !text.contains("集成战略")
        && text.starts_with("技能期间对每个敌人前两次造成伤害时")
        && text.contains("攻击力提升至")
        && text.ends_with("秒")
        && bb.contains_key("max_stack_cnt")
        && bb.contains_key("atk_scale")
        && bb.contains_key("sluggish")
    {
        if bb["max_stack_cnt"] != 2.0 {
            return None;
        }
        if text
            != format!(
                "技能期间对每个敌人前两次造成伤害时，攻击力提升至{}%并使目标停顿{}秒",
                n(bb["atk_scale"] * 100.0),
                n(bb["sluggish"])
            )
        {
            return None;
        }
        Kind::SkillTargetHits {
            hits: 2,
            scale: f(bb["atk_scale"]),
            slow: f(bb["sluggish"]),
        }
    } else if text.starts_with("技能期间及技能结束后的")
        && text.contains("秒内攻击力+")
        && text.contains("技能期间攻击力额外+")
    {
        let (extra_key, extra) = bb
            .iter()
            .find_map(|(k, v)| k.ends_with("[atk].atk").then_some((k.clone(), *v)))?;
        let attack = *bb.get("atk")?;
        let tail = *bb.get("duration")?;
        if text
            != format!(
                "技能期间及技能结束后的{}秒内攻击力+{}%，技能期间攻击力额外+{}%",
                n(tail),
                n(attack * 100.0),
                n(extra * 100.0)
            )
        {
            return None;
        }
        Kind::SkillTailAttack {
            attack: f(attack),
            extra: f(extra),
            tail: f(tail),
            extra_key: extra_key.into(),
        }
    } else if text.starts_with("攻击时有")
        && (text.contains("几率额外进行一次无视目标") || text.contains("几率额外攻击一次"))
        && text.contains("每消耗1颗弹药这个几率提升")
        && text.ends_with("技能结束时重置")
    {
        let prob = *bb.get("prob")?;
        let prob_add = *bb.get("prob_add")?;
        let penetration = bb.get("def_penetrate_fixed").copied().unwrap_or(0.0);
        let expected = if bb.contains_key("def_penetrate_fixed") {
            format!("攻击时有{}%几率额外进行一次无视目标{}点防御力的攻击，技能期间每消耗1颗弹药这个几率提升{}%，技能结束时重置",n(prob*100.0),n(penetration),n(prob_add*100.0))
        } else {
            format!(
                "攻击时有{}%几率额外攻击一次，技能期间每消耗1颗弹药这个几率提升{}%，技能结束时重置",
                n(prob * 100.0),
                n(prob_add * 100.0)
            )
        };
        if text != expected {
            return None;
        }
        let attack = o
            .comps
            .iter()
            .chain(o.mode_comps.values().flatten())
            .find(|a| a.class == "MultiMeleeAttack" && a.opt_i64("_additionalTimes") == 1)?;
        let delay = attack.opt_f64("_triggerDelta");
        if delay <= 0.0 {
            return None;
        }
        Kind::ExtraAttack {
            prob,
            prob_add,
            penetration: f(penetration),
            delay: f(delay),
        }
    } else if text.starts_with("每有一个【拉特兰】干员在场")
        && text.contains("自身的弹药类技能期间攻击力+")
        && text.contains("弹药数量不少于一半时获得")
    {
        let per = *bb.get("add_count")?;
        let cap = *bb.get("add_count_max_stack")?;
        let attack = *bb.get("atk")?;
        let evade = *bb.get("prob")?;
        let ratio = *bb.get("ratio")?;
        if ratio != 0.5 || per < 0.0 || cap < 1.0 || per.fract() != 0.0 || cap.fract() != 0.0 {
            return None;
        }
        if text!=format!("每有一个【拉特兰】干员在场，自身的弹药类技能弹药上限+{}（最多{}层）；自身的弹药类技能期间攻击力+{}%，且弹药数量不少于一半时获得{}%的物理与法术闪避",n(per),n(cap),n(attack*100.0),n(evade*100.0)){return None;}
        Kind::AmmoStats {
            per: per as u32,
            cap: cap as u32,
            attack: f(attack),
            evade,
            ratio: f(ratio),
        }
    } else if bb.contains_key("attack_speed")
        && bb.contains_key("trigger_cnt[equip]")
        && raw_node(o, "FilterByBlackboardValue")
        && raw_node(o, "AssignAmmoSkillMaxCountToBB") == false
        && text.contains("攻击范围内")
        && text.contains("敌人")
    {
        if text
            != format!(
                "攻击范围内存在{}名及以上敌人时攻击速度+{}",
                n(bb["trigger_cnt[equip]"]),
                n(bb["attack_speed"])
            )
        {
            return None;
        }
        Kind::RangeEnemySpeed {
            count: bb["trigger_cnt[equip]"] as u32,
            speed: f(bb["attack_speed"]),
        }
    } else if text.starts_with("攻击额外造成攻击力")
        && text.contains("次法术伤害后获得")
        && text.contains("术法充盈")
        && text.ends_with("首次撤退再部署时间为0")
    {
        let append = *bb.get("attack@atk_scale_1")?;
        let max = after(&text, "最高在造成")?;
        let cap = after(&text, "次法术伤害后获得")? * 0.01;
        if max < 1.0 || max.fract() != 0.0 || cap < 0.0 {
            return None;
        }
        if text!=format!("攻击额外造成攻击力{}%的法术伤害，根据造成的法术伤害次数获得不断提高的术法充盈（最高在造成{}次法术伤害后获得{}%的术法充盈），首次撤退再部署时间为0",n(append*100.0),n(max),n(cap*100.0)){return None;}
        Kind::ArtsGrowth {
            append: f(append),
            step: f(cap / max),
            max: max as u32,
            respawn: Fp::ZERO,
        }
    } else if bb.len() == 3
        && bb.contains_key("damage_up")
        && bb.contains_key("max_stack_cnt")
        && bb.contains_key("respawn_time")
        && raw_node(o, "FilterByCharacterSharedBlackboard")
    {
        Kind::ArtsGrowthAux {
            step: f(bb["damage_up"]),
            max: bb["max_stack_cnt"] as u32,
            respawn: f(bb["respawn_time"]),
        }
    } else if text.starts_with("编入队伍后，额外获得")
        && text.contains("点初始部署费用。技能造成的伤害提高")
        && bb.contains_key("damage_scale")
    {
        initial_cost = after(&text, "额外获得")? as i64;
        if text
            != format!(
                "编入队伍后，额外获得{initial_cost}点初始部署费用。技能造成的伤害提高{}%",
                n((bb["damage_scale"] - 1.0) * 100.0)
            )
        {
            return None;
        }
        Kind::SkillDamage {
            scale: f(bb["damage_scale"]),
        }
    } else if bb.len() == 1
        && bb.contains_key("runtime_cost")
        && text == format!("首次部署时部署费用{}", n(bb["runtime_cost"]))
        && o.comps
            .iter()
            .any(|c| c.class == "DecklikeRuntimeCostTalent")
    {
        Kind::FirstDeployCost {
            delta: bb["runtime_cost"] as i64,
        }
    } else {
        return None;
    };
    Some(Plan {
        source_talent: None,
        kind,
        initial_cost,
        members: BTreeSet::new(),
        range_id: c["rangeId"].as_str().map(str::to_string),
        grids: None,
    })
}

pub fn bind(p: &mut Plan, data: &GameData) -> Result<(), String> {
    if matches!(
        p.kind,
        Kind::NearbyDeathSp { .. } | Kind::NearbyDeathSpAux { .. }
    ) {
        let id = p
            .range_id
            .as_deref()
            .ok_or("nearby enemy death SP range identity missing")?;
        p.grids = Some(
            data.range_grids(id)
                .ok_or("nearby enemy death SP range source missing")?,
        );
    }

    if matches!(p.kind, Kind::AmmoStats { .. }) {
        let table = data
            .character_table
            .as_object()
            .ok_or("ammo talent character table missing")?;
        p.members = table
            .iter()
            .filter(|(_, c)| {
                ["nationId", "groupId", "teamId"]
                    .iter()
                    .any(|k| c[*k] == "laterano")
            })
            .map(|(id, _)| id.clone())
            .collect();
    }
    Ok(())
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use serde_json::json;

    // TEXT AtkScaleUp: only the complete equipped ranged/unarmed clause is
    // owned here; an unequipped candidate or a trailing unimplemented effect
    // must continue through the ordinary native compiler/rejection path.
    #[test]
    fn complete_clause_and_equipment_ownership_are_required() {
        let objects = TalentObjs::default();
        let mut candidate = json!({
            "description":"攻击使用远程武器或不攻击的敌人时，攻击力提升至150%",
            "blackboard":[{"key":"atk_scale","value":1.5}]
        });
        assert!(compile(&candidate, &objects).is_none());
        candidate["$equipmentDataOnly"] = json!(true);
        assert!(
            matches!(compile(&candidate, &objects).unwrap().kind, Kind::RangedOrUnarmed { scale } if scale == Fp::from_data(1.5))
        );
        candidate["description"] =
            json!("攻击使用远程武器或不攻击的敌人时，攻击力提升至150%，并使目标眩晕3秒");
        assert!(compile(&candidate, &objects).is_none());
        candidate["description"] = json!("攻击使用近战武器的敌人时，攻击力提升至150%");
        assert!(compile(&candidate, &objects).is_none());
        assert!(compile_native_extra_attack(&candidate, &objects).is_none());
    }
}

#[derive(Clone, Debug)]
pub enum ControlledSelector {
    Native(std::sync::Arc<crate::selector_runtime::SelectorSpec>),
    /// [STUB FilterUtil27] The complete ArrowRain text asks for one mark in
    /// attack range and leaves tie priority unstated. Retain the authored
    /// post-filter identity, use the ordinary attack's valid target choice.
    AttackRangeChoice {
        source_post: i64,
    },
}
#[derive(Clone, Debug)]
pub struct ControlledMark {
    pub path: String,
    pub alias: String,
    pub projectile: String,
    pub selector: ControlledSelector,
    pub buffs: Vec<crate::component::CBuff>,
    pub mode: u8,
}

/// [STUB RangedAttackWithControllProjectile] The authored zero-attack
/// controllable projectile is a target mark; its selected target feeds the
/// ordinary ArrowRain producer. Damage-bearing profiles remain unsupported.
pub fn compile_controlled_mark(
    a: &crate::prefab::Comp,
    all: &[crate::prefab::Comp],
) -> Option<Result<ControlledMark, String>> {
    if a.class != "RangedAttackWithControllProjectile" {
        return None;
    }
    Some((|| {
        if a.opt_f64("_atkScale") != 0.0
            || a.opt_i64("_damageType") != 1
            || a.opt_i64("_attackType") != 1
            || a.opt_i64("_timeMode") != 1
            || a.opt_i64("_allowNoTarget") != 1
            || a.opt_i64("_alwaysIncludeTarget") != 1
            || !a.nodes.is_empty()
            || a.actions.is_some()
        {
            return Err("controlled projectile non-marker profile Host pending".into());
        }
        for k in [
            "_waitForAttackEvent",
            "_waitForProjectileInvalid",
            "_notClearProjectileWhenCastEnd",
            "_fireAttackFinishWhenProjectileInvalid",
            "_waitForAnimEndWhenProjectileInvalid",
            "_useDynamicAttackType",
            "_useCachedAtkOnly",
            "_transferSource",
            "_fireCreateProjectileEvent",
        ] {
            if a.opt_i64(k) != 0 {
                return Err(format!("controlled marker {k} Host pending"));
            }
        }
        if a.opts
            .get("_extraProjectileKeys")
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty())
        {
            return Err("controlled extra projectiles Host pending".into());
        }
        let projectile = a.opt_str("_projectileKey").to_string();
        if projectile.is_empty() {
            return Err("controlled marker projectile identity missing".into());
        }
        let prefab = crate::prefab::EnemyPrefab {
            comps: all.to_vec(),
            ..Default::default()
        };
        let selector_ref = a
            .opts
            .get("_selector")
            .and_then(|v| v["$ref"].as_str())
            .ok_or("controlled marker selector source missing")?;
        let (path, class) = selector_ref
            .rsplit_once('#')
            .ok_or("controlled marker selector reference invalid")?;
        let source = all
            .iter()
            .find(|c| c.path == path && c.class == class)
            .ok_or("controlled marker selector receiver missing")?;
        let selector = if source.opt_i64("_postFilter") == 27 && source.class == "AdvancedSelector"
        {
            for (key, value) in [
                ("_targetSide", 2),
                ("_targetMotion", 3),
                ("_targetCategory", 1),
                ("_limitTargetNum", 1),
                ("_maxNum", 1),
                ("_needProfessionMask", 0),
                ("_excludeOwner", 0),
            ] {
                if source.opt_i64(key) != value {
                    return Err(format!(
                        "controlled literal mark selector {key} Host pending"
                    ));
                }
            }
            ControlledSelector::AttackRangeChoice { source_post: 27 }
        } else {
            ControlledSelector::Native(std::sync::Arc::new(
                crate::selector_runtime::compile_selector(&prefab, a, &|_| None)?,
            ))
        };
        let mut buffs = Vec::new();
        for b in a.buffs.values().flatten() {
            if b.template != "empty" || !b.mods.is_empty() || !b.abnormal_flags.is_empty() {
                return Err("controlled marker active Buff effect Host pending".into());
            }
            if let Some(b) = crate::component::bind_buff(b, &|_| None, false, true)? {
                buffs.push(b);
            }
        }
        Ok(ControlledMark {
            alias: a.alias.clone().unwrap_or_default(),
            selector,
            path: a.path.clone(),
            projectile,
            buffs,
            mode: 0,
        })
    })())
}
