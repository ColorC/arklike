//! [STUB ActiveBuffAbility] Literal, composable duration attack clauses.
//! Selected-level attributes come from the authored Buff modifiers; attack
//! counts, scales and target restrictions come from the description/blackboard.
use crate::{
    attributes::{Attr, FormulaItem},
    buff::AttackMod,
    fp::Fp,
    prefab::Comp,
    skill::{blackboard, render},
};
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct Plan {
    pub wz: Option<crate::prefab_active_wz::Plan>,

    pub hunter: Option<crate::prefab_active_hunter::Plan>,
    pub brand: Option<crate::prefab_active_brand::Plan>,
    pub terrain: Option<crate::prefab_active_terrain::Plan>,
    pub recovery: Option<crate::prefab_active_recovery::Plan>,
    pub cooperation: Option<crate::prefab_active_cooperation::Plan>,
    pub duration: Option<crate::prefab_active_duration::Plan>,
    pub lp_support: Option<crate::prefab_active_lp_support::Plan>,
    pub lp_attack: Option<crate::prefab_active_lp_attack::Plan>,
    pub lp_special: Option<crate::prefab_active_lp_special::Plan>,
    pub lp_core: Option<crate::prefab_active_lp_core::Plan>,
    pub clauses: Option<crate::prefab_active_clauses::Plan>,
    pub on_attack: Option<crate::prefab_active_attack::Plan>,
    pub support: Option<crate::prefab_active_support::Plan>,
    pub talent: Option<crate::prefab_active_talent::Plan>,
    pub field: Option<crate::prefab_active_field::Plan>,
    pub extra: Option<crate::prefab_active_extra::Plan>,
    pub mods: Vec<(Attr, FormulaItem, Fp)>,
    pub attack: AttackMod,
    pub blocked: bool,
    pub lowest_hp: bool,
    pub below_half: bool,
    pub splash: bool,
    pub stun_after: Fp,
    /// [STUB AdvancedSelector] Prose priority: -1 lowest DEF, 1 highest DEF.
    pub defense_priority: i8,
    pub all_targets: bool,
    pub silence: Fp,
}

impl Plan {
    /// An ActiveBuffAbility whose plan only carries attribute Buffs: the
    /// skill adds them and the Character keeps casting its ordinary normal
    /// attack (its RangedAttack / MeleeAttack with projectile and timing).
    /// P3 trace 20261117-114931 (Orchid skcom_quickattack, attack speed
    /// 100 -> 125 at 1441): the cast started at 1425 still creates its
    /// projectile at 1443, and the skill's attacks keep creating
    /// `projectile_orchid` every 47 frames (1511, 1558, 1605, 1652, 1699).
    pub fn keeps_normal_attack(&self) -> bool {
        self.wz.is_none() && self.hunter.is_none() && self.brand.is_none() && self.terrain.is_none()
            && self.recovery.is_none() && self.cooperation.is_none() && self.duration.is_none()
            && self.lp_support.is_none() && self.lp_attack.is_none() && self.lp_special.is_none()
            && self.lp_core.is_none() && self.clauses.is_none() && self.on_attack.is_none()
            && self.support.is_none() && self.talent.is_none() && self.field.is_none() && self.extra.is_none()
            && self.attack == AttackMod::NORMAL && !self.blocked && !self.lowest_hp && !self.below_half
            && !self.splash && self.stun_after == Fp::ZERO && self.defense_priority == 0
            && !self.all_targets && self.silence == Fp::ZERO
    }
}

pub fn compile(lv: &Value, comps: &[Comp]) -> Option<Plan> {
    if lv["durationType"].as_i64()? != 0
        || lv["skillType"].as_i64()? == 0
        || !comps.iter().any(|c| c.class == "ActiveBuffAbility")
        || comps.iter().any(|c| {
            !matches!(
                c.class.as_str(),
                "CastSkill" | "CastSkillWithSuspendable" | "ActiveBuffAbility" | "BuffAfterAffecting" | "SelfSelector" | "BuffDuringSkill"
            )
        })
    {
        return None;
    }
    if let Some(p) = crate::prefab_active_wz::compile(lv) { return Some(p); }
    let bb = blackboard(&lv["blackboard"]);
    let (text, _, missing) = render(lv["description"].as_str()?, &bb);
    if !missing.is_empty() {
        return None;
    }
    // Complete supported prose shapes, without operator/skill identity dispatch.
    let text = text.replace("\\n", "\n");
    let simple = text.split(['，', '；', '。', '\n']).all(|c| {
        let c = c.trim().trim_start_matches("\\n").trim_start_matches('且');
        c.is_empty()
            || (c.starts_with("攻击力+") || c.starts_with("攻击力提升至"))
            || c.starts_with("法术抗性+")
            || c.starts_with("最大生命值-")
            || c.starts_with("但攻击力+")
            || c == "攻击速度略微降低"
            || c.starts_with("攻击造成相当于")
            || c.starts_with("每次攻击对最多") && c.ends_with("个敌人造成法术伤害")
            || c.starts_with("普通攻击的伤害类型变为法术")
            || c.starts_with("可以额外攻击一个敌人")
            || c.starts_with("防御力+")
            || c.starts_with("阻挡数+")
            || c.starts_with("生命上限+")
            || c.starts_with("攻击速度+")
            || c.starts_with("生命上限-")
            || c.starts_with("攻击力和防御力+")
            || c.starts_with("攻击距离+")
            || c == "攻击距离加长"
            || c == "攻击距离缩短"
            || c.starts_with("攻击间隔")
            || c.starts_with("攻击范围") && !c.contains("内")
            || c.starts_with("攻击变为")
            || c.starts_with("普通攻击变为二连击")
            || c.starts_with("普通攻击造成法术伤害")
            || c.starts_with("伤害类型变为物理")
            || c.starts_with("无视攻击目标") && c.ends_with("的防御力")
            || c.starts_with("同时攻击攻击范围内所有敌人")
            || c.starts_with("技能时间结束后") && c.contains("停止攻击")
            || c.starts_with("技能结束后晕眩")
            || c.starts_with("每次攻击对目标造成") && c.ends_with("秒停顿")
            || c.starts_with("优先攻击防御力最高的目标")
            || c.starts_with("优先攻击防御力最低的目标")
            || c.starts_with("并令其失去特殊能力")
            || c.starts_with("每次攻击造成相当于攻击力")
            || c.starts_with("每次射击造成相当于攻击力")
            || c.starts_with("每次可以攻击")
            || c.starts_with("可以同时攻击")
            || c.starts_with("最多可以同时攻击")
            || c.starts_with("同时攻击")
            || c.starts_with("攻击会使目标停顿")
            || c.starts_with("每个目标攻击")
            || c.starts_with("每次攻击变为攻击力")
            || c.starts_with("同时攻击阻挡的所有敌人")
            || c.starts_with("同时攻击所有阻挡的敌人")
            || c.starts_with("同时攻击三个目标")
            || c.starts_with("额外攻击一个目标")
            || c.starts_with("每次攻击额外攻击1个目标")
            || c.starts_with("优先攻击当前生命百分比最低的敌人")
            || c.starts_with("但不再选择生命值高于50%的敌人作为目标")
            || c.starts_with("阻挡数变为0")
            || c.starts_with("只进行远程攻击")
            || c.starts_with("防御力降至0")
            || c.starts_with("每次攻击的攻击力提升至")
            || c.starts_with("获得抵抗")
            || c.starts_with("技能结束后自身晕眩")
            || c.starts_with("攻击造成的停顿时间延长至")
            || c == "持续时间无限"
            || c == "技能会自动开启"
            || c == "技能自动开启"
    });
    let tv_core = crate::prefab_active_tv_core::compile(lv);
    let tv_attack = crate::prefab_active_tv_attack::compile(lv);
    let tv_support = crate::prefab_active_tv_support::compile(lv);
    let tv_tokens = crate::prefab_active_tv_tokens::compile(lv);
    let tv = tv_core.is_some() || tv_attack.is_some() || tv_support.is_some() || tv_tokens.is_some();
    let lp_support=crate::prefab_active_lp_support::compile(lv).filter(|_| !tv);
    let lp_attack=crate::prefab_active_lp_attack::compile(lv).filter(|_| !tv);
    let lp_special=crate::prefab_active_lp_special::compile(lv).filter(|_| !tv);
    let lp_core = crate::prefab_active_lp_core::compile(lv).filter(|_| !tv);
    let clauses = if simple { None } else { crate::prefab_active_clauses::compile(lv).filter(|_| !tv) };
    let on_attack = crate::prefab_active_attack::compile(lv).filter(|_| !tv);
    let support = crate::prefab_active_support::compile(lv).filter(|_| !tv);
    let talent = crate::prefab_active_talent::compile(lv).filter(|_| !tv);
    let field = crate::prefab_active_field::compile(lv).filter(|_| !tv);
    let terrain = crate::prefab_active_terrain::compile(lv).filter(|_| !tv);
    let hunter = crate::prefab_active_hunter::compile(lv).filter(|_| !tv);
    let brand = crate::prefab_active_brand::compile(lv).filter(|_| !tv);
    let recovery = crate::prefab_active_recovery::compile(lv).filter(|_| !tv);
    let cooperation = crate::prefab_active_cooperation::compile(lv).filter(|_| !tv);
    let duration = crate::prefab_active_duration::compile(lv).filter(|_| !tv).filter(|p|p.kind!=crate::prefab_active_duration::Kind::Plain || !(lp_special.is_some() || lp_attack.is_some() || lp_support.is_some() || lp_core.is_some() || cooperation.is_some()));
    let extra = if tv || hunter.is_some() || brand.is_some() || terrain.is_some() || recovery.is_some() || lp_special.is_some() || lp_attack.is_some() || lp_support.is_some() || lp_core.is_some() || cooperation.is_some() || duration.is_some() || simple || clauses.is_some() || on_attack.is_some() || support.is_some() || talent.is_some() || field.is_some() {
        None
    } else {
        Some(crate::prefab_active_extra::compile(lv).filter(|_| !tv)?)
    };
    let mut mods = vec![];
    for c in comps.iter().filter(|c| matches!(c.class.as_str(), "ActiveBuffAbility" | "BuffDuringSkill")) {
        for b in c.buffs.get("_buffs").into_iter().flatten() {
            for &(a, f, v, load) in &b.mods {
                let a = match Attr::from_native(a) {
                    Some(a) => a,
                    // Native fixed RES penetration is consumed by the attack
                    // formula Host, rather than an Attr modifier accumulator.
                    // Deck respawn modifiers belong to the authored scout card.
                    None if a==21 && hunter.as_ref().is_some_and(|p|p.kind==crate::prefab_active_hunter::Kind::Scout)=>{continue}
                    None if a==27 && terrain.as_ref().is_some_and(|p|p.kind==crate::prefab_active_terrain::Kind::SnowAttract)=>{continue}
                    None if a == 25
                        && extra.as_ref().is_some_and(|p| {
                            p.kind == crate::prefab_active_extra::Kind::FixedPen
                        }) =>
                    {
                        continue
                    }
                    None => return None,
                };
                let f = FormulaItem::from_native(f);
                // These two complete prose shapes carry a neutral generic
                // ATK slot in their prefab, but specify no ATK increase.
                if load && a==Attr::Atk && f==FormulaItem::Multiplier && !bb.contains_key(a.bb_key())
                    && field.as_ref().is_some_and(|p|matches!(p.kind,crate::prefab_active_field::Kind::Erosion|crate::prefab_active_field::Kind::Union)){continue;}
                let v = if load { bb.get(a.bb_key()).copied().or_else(||bb.get(&format!("{}.{}",b.key.to_ascii_lowercase(),a.bb_key())).copied()).or_else(||lp_support.as_ref()?.values.get(a.bb_key()).map(|v|v.to_f64()))? } else { v };
                // Explicit scaling templates retain ProcessFinalScaler.
                let v = if f==FormulaItem::FinalScaler && v<0.0 {1.0+v}else{v};
                if !mods.iter().any(|(aa, ff, _)| *aa == a && *ff == f) {
                    mods.push((a, f, Fp::from_data(v)));
                }
            }
        }
    }
    if terrain.as_ref().is_some_and(|p|p.kind==crate::prefab_active_terrain::Kind::SnowAttract){for (a,f,k) in [(Attr::Atk,FormulaItem::Multiplier,"atk"),(Attr::AttackSpeed,FormulaItem::Addition,"attack_speed")]{if !mods.iter().any(|(aa,_,_)|*aa==a){mods.push((a,f,Fp::from_data(*bb.get(k)?)));}}}
    if text.contains("获得抵抗") {
        mods.push((
            Attr::OneMinusStatusResistance,
            FormulaItem::Addition,
            Fp::from_data(*bb.get("one_minus_status_resistance")?),
        ));
    }
    if text.contains("阻挡数变为0") {
        mods.push((Attr::BlockCnt, FormulaItem::FinalScaler, Fp::ZERO));
    }
    if let Some(e) = extra.as_ref() {
        if matches!(
            e.kind,
            crate::prefab_active_extra::Kind::MedicAura
                | crate::prefab_active_extra::Kind::ChainHeal
        ) && lv["rangeId"].is_null()
        {
            mods.push((
                Attr::AbilityRangeForwardExtend,
                FormulaItem::Addition,
                Fp::from_int(if e.kind == crate::prefab_active_extra::Kind::MedicAura {
                    1
                } else {
                    2
                }),
            ));
        }
    }
    let mut attack = AttackMod::NORMAL;
    attack.scale = Fp::from_data(bb.get("attack@atk_scale").copied().unwrap_or(1.0));
    attack.times = bb.get("attack@times").copied().unwrap_or(
        if text.contains("三连击") {
            3.0
        } else if text.contains("二连击") || text.contains("2连射") {
            2.0
        } else {
            1.0
        },
    ) as u32;
    attack.max_target = bb.get("attack@max_target").copied().unwrap_or(
        if text.contains("额外攻击一个目标") || text.contains("额外攻击1个目标") {
            2.0
        } else {
            1.0
        },
    ) as u32;
    if text.contains("伤害类型变为法术") || text.contains("造成法术伤害") { attack.dtype=Some(crate::data::DamageType::Magical); }
    Some(Plan {
        wz: None,
        hunter,
        brand,
        terrain,
        lp_special,
        recovery,
        lp_attack,
        lp_support,
        cooperation,
        duration,
        lp_core,
        clauses,
        on_attack,
        support,
        talent,
        field,
        extra,
        mods,
        attack,
        blocked: text.contains("阻挡的") && (text.contains("同时攻击") || text.contains("攻击所有阻挡")),
        lowest_hp: text.contains("优先攻击当前生命百分比最低"),
        below_half: text.contains("不再选择生命值高于50%"),
        splash: text.contains("群体攻击"),
        defense_priority: if text.contains("优先攻击防御力最高") { 1 } else if text.contains("优先攻击防御力最低") { -1 } else { 0 },
        all_targets: text.contains("同时攻击攻击范围内所有敌人"),
        silence: if text.contains("失去特殊能力") { Fp::from_data(*bb.get("attack@silence")?) } else { Fp::ZERO },
        stun_after: if text.split(['，','；','\n']).any(|c|c.contains("技能结束后")&&c.contains("晕眩")) {
            Fp::from_data(*bb.get("stun")?)
        } else if text.contains("技能时间结束后") && text.contains("停止攻击") {
            Fp::from_data(*bb.get("time")?)
        } else if text.contains("持续时间结束后") && text.contains("晕眩") {
            Fp::from_data(*bb.get("stun")?)
        } else {
            Fp::ZERO
        },
    })
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    #[test]
    fn unrelated_compounds_stay_unhandled() {
        let lv = serde_json::json!({"durationType":0,"skillType":1,"description":"攻击力+20%，生成一个未知装置","blackboard":[]});
        let c = crate::prefab::Comp {
            class: "ActiveBuffAbility".into(),
            ..Default::default()
        };
        assert!(super::compile(&lv, &[c]).is_none());
    }
}
