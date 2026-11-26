//! [STUB SkillSyncedTalent/AuraAbility/PassiveBuffAbility/MapTagToggleChecker]
//! Literal module carriers share ordinary range, damage and lifecycle inputs.
use crate::{
    data::GameData,
    fp::Fp,
    opcomp::TalentObjs,
    skill::{blackboard, render},
};
use serde_json::Value;
use std::collections::BTreeSet;
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    /// [STUB HpRatioToggleChecker/Protect] Literal strict threshold and
    /// glossary damage mask; the strongest protection family wins.
    ProtectBelow { hp:Fp, reduction:Fp },
    SkillFlatGuard {
        amount: Fp,
    },
    SeaStats {
        normal: Fp,
        abyssal: Fp,
        def: Fp,
        sp: Fp,
    },
    SeaEntryMark,
    BurstSp {
        value: Fp,
    },
    DownExtra {
        scale: Fp,
        element: Fp,
        sp: Fp,
    },
    InitialLiberator {
        value: Fp,
    },
    RangeCountDamage {
        per: Fp,
        cap: u32,
    },
    PaidSkillAttack {
        per: Fp,
        cap: u32,
    },
    WaterStats {
        atk: Fp,
        speed: Fp,
        water_atk: Fp,
        water_speed: Fp,
        skill_water: bool,
    },
}
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub kind: Kind,
    pub abyssal: BTreeSet<String>,
}
fn n(v: f64) -> String {
    format!("{v:.4}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}
fn f(v: f64) -> Fp {
    Fp::from_data(v)
}
fn template(o: &TalentObjs, name: &str) -> bool {
    o.comps
        .iter()
        .flat_map(|c| c.buffs.values().flatten())
        .any(|b| b.template == name)
}
pub fn compile(c: &Value, o: &TalentObjs) -> Option<Result<Plan, String>> {
    if !c["$equipmentResource"].is_string() && c["$equipmentDataOnly"] != true {
        return None;
    }
    let bb = blackboard(&c["blackboard"]);
    if bb.values().any(|x| !x.is_finite()) {
        return Some(Err("module family nonfinite board".into()));
    }
    let raw = c["description"].as_str().unwrap_or("");
    let (text, _, missing) = render(raw, &bb);
    if !missing.is_empty() {
        return None;
    }
    let text = text.replace('％', "%");
    // [STUB EquipmentData.requiredPotentialRank] The selected board already
    // includes the potential increment; its parenthesized annotation is not
    // a second stat or a different conditional clause.
    let mut prose = c["$equipmentPhaseText"].as_str().unwrap_or(&text).to_string();
    while let Some(start)=prose.find("（+") {let Some(end)=prose[start..].find('）')else{break;};prose.replace_range(start..start+end+'）'.len_utf8(),"");}
    let prose=prose.replace("改为攻击力+","攻击力改为+");
    let v = |key: &str| bb.get(key).copied();
    let kind = if bb.len()==2 && v("hp_ratio").is_some() && v("damage_resistance").is_some()
        && prose.contains(&format!("生命值低于{}%时，获得{}%的庇护",n(v("hp_ratio")?*100.0),n(v("damage_resistance")?*100.0))) {
        Kind::ProtectBelow { hp:f(v("hp_ratio")?), reduction:f(v("damage_resistance")?) }
    } else if prose.contains("自身技能期间，攻击范围内的友军获得30点物理与法术伤害减免")
        && v("damage_resistance") == Some(-30.0)
        && o.comps.iter().any(|x| x.class == "SkillSyncedTalent")
    {
        Kind::SkillFlatGuard { amount: f(30.0) }
    } else if template(o, "skadi2_e_003_t_2") && bb.len() == 4 {
        let (normal, abyssal, def, sp) = (
            v("skadi2_e_003_t_2[atk][1].atk")?,
            v("skadi2_e_003_t_2[atk][2].atk")?,
            v("skadi2_e_003_t_2[def].def")?,
            v("sp")?,
        );
        if !prose.contains(&format!("自身攻击力+{}%，防御力+{}%；存在【深海猎人】干员时攻击力改为+{}%，防御力+{}%；我方干员部署于自身或海嗣范围内后，自身立刻获得{}点技力",n(normal*100.0),n(def*100.0),n(abyssal*100.0),n(def*100.0),n(sp))){return Some(Err("sea stats complete text missing".into()));}
        Kind::SeaStats {
            normal: f(normal),
            abyssal: f(abyssal),
            def: f(def),
            sp: f(sp),
        }
    } else if bb.is_empty()
        && o.comps.iter().any(|x| {
            x.class == "InstantActionToOwnerAbility"
                && (serde_json::to_string(&x.opts)
                    .is_ok_and(|s| s.contains("skadi2_e_003_t_2[sp][mark]")) || crate::equipment_native_helpers::sea_entry_mark(c,o))
        })
        && prose.contains("我方干员部署于自身或海嗣范围内后")
    {
        // The shared deployment hook marks pre-existing units by accepting
        // actual deployment receipts only; overlapping root/token auras dedup.
        Kind::SeaEntryMark
    } else if template(o, "blaze2_e_003_tr[check]")
        && bb.len() == 1
        && v("sp_recovery_per_sec") == Some(0.2)
        && text == "攻击范围内存在元素损伤爆发的敌人时，技力自然恢复速度+0.2/秒"
    {
        Kind::BurstSp { value: f(0.2) }
    } else if template(o, "blaze2_e_003_t[inverse]") && bb.len() == 3 {
        let (scale, element, sp) = (v("damage_scale")?, v("ep_damage_ratio")?, v("sp")?);
        if !prose.contains(&format!(
            "每次受到攻击时对目标造成烛煌攻击力{}%的法术伤害和相当于法术伤害{}%的灼燃损伤",
            n(scale * 100.0),
            n(element * 100.0)
        )) || !prose.contains(&format!("自身回复{}点技力", n(sp)))
        {
            return Some(Err("down extra complete text missing".into()));
        }
        Kind::DownExtra {
            scale: f(scale),
            element: f(element),
            sp: f(sp),
        }
    } else if template(o, "leizi2_e_002_tr")
        && bb.len() == 1
        && v("init_atk") == Some(1.0)
        && text == "部署后获得+100%加成"
    {
        Kind::InitialLiberator { value: Fp::ONE }
    } else if template(o, "sbell2_e_002_trait")
        && bb.len() == 2
        && v("damage_scale") == Some(0.03)
        && v("max_valid_stack_cnt") == Some(5.0)
        && text == "范围内敌人越多造成的伤害越高（最高提升15%）"
    {
        Kind::RangeCountDamage {
            per: f(0.03),
            cap: 5,
        }
    } else if template(o, "catap2_equip_002[skill_atk]")
        && bb.len() == 2
        && v("atk") == Some(0.02)
        && v("max_stack_cnt") == Some(10.0)
        && text == "特性消耗费用时，每消耗1点费用使本次技能期间攻击力+2%（上限10层）"
    {
        Kind::PaidSkillAttack {
            per: f(0.02),
            cap: 10,
        }
    } else if text.contains("当场地中存在水地形时改为攻击力+") && bb.len() == 4 {
        let (atk, speed, water_atk, water_speed) = (
            v("chen2_t_2[common].atk")?,
            v("chen2_t_2[common].attack_speed")?,
            v("chen2_t_2[map].atk")?,
            v("chen2_t_2[map].attack_speed")?,
        );
        let base = format!(
            "攻击力+{}%，攻击速度+{}，当场地中存在水地形时改为攻击力+{}%，攻击速度+{}",
            n(atk * 100.0),
            n(speed),
            n(water_atk * 100.0),
            n(water_speed)
        );
        let skill_water = text == format!("{base}，技能开启时，场地视为水地形");
        if text != base && !skill_water {
            return None;
        }
        Kind::WaterStats {
            atk: f(atk),
            speed: f(speed),
            water_atk: f(water_atk),
            water_speed: f(water_speed),
            skill_water,
        }
    } else {
        return None;
    };
    Some(Ok(Plan {
        kind,
        abyssal: BTreeSet::new(),
    }))
}
pub fn bind(p: &mut Plan, d: &GameData) {
    if matches!(p.kind, Kind::SeaStats { .. }) {
        for (id, c) in d.character_table.as_object().into_iter().flatten() {
            if ["nationId", "groupId", "teamId"]
                .iter()
                .any(|k| c[*k] == "abyssal")
            {
                p.abyssal.insert(id.clone());
            }
        }
    }
}
