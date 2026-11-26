//! [STUB EquipmentData] Selected resKey objects use the ordinary talent host.
//! The compact bindings contain only this lane's module logic; an absent
//! resource is a refusal, never permission to execute the base talent prefab.
use crate::{opcomp::TalentObjs, prefab::Comp};
use serde_json::{json, Value};
use std::{collections::BTreeMap, sync::OnceLock};

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// [STUB DeckTalentToAddCardCost] The selected full text retains the born discount.
    GuardBirthDiscount { amount:i64, cap:i64 },
    /// [STUB free_summon] One slot is shared across all live owner summons.
    FirstSummonFree,
    /// [STUB FilterAbilityFamily] Skill emitters retain their own provenance.
    SkillDamage { scale: crate::fp::Fp },
    /// [STUB ConsumeTrySetHpZeroModifier] One lethal recovery per deployed UID.
    ReviveOnce { hp_ratio: crate::fp::Fp, max_hp_scale: crate::fp::Fp, speed: crate::fp::Fp },
    /// [STUB Evade] Only physical damage uses this battle RNG probability.
    PhysicalEvade { prob: f64 },
    /// [STUB ElementDamageScale] Elite targets or a blocking owner.
    ElementScale { elite: bool, scale: crate::fp::Fp },
    /// [STUB DamageToElementDamage] Settled arts damage supplies burning injury.
    BurnFromArts { ratio: crate::fp::Fp },
    /// [STUB DeckMaxStackModifier] Extra held cards, without adding initial stock.
    TokenCapacity { extra: u32 },
    /// [STUB ModifySp] Ordinary attacks grant SP under the text's target gate.
    NormalHitSp { sp: crate::fp::Fp, elite: bool },
    /// [STUB AppendDamage] A separate arts packet, without another normal hit.
    NormalArts { scale: crate::fp::Fp },
    /// [STUB DamageScaleByDistance] Endpoints are authored in the blackboard.
    DistanceDamage { min: crate::fp::Fp, max: crate::fp::Fp, bonus: crate::fp::Fp },
    /// [STUB IsTargetInEPBreakRecovery] Any active elemental burst window.
    BurstDamage { scale: crate::fp::Fp },
    /// [STUB SetWithdrawCostRecoverRatio] Literal “该次部署费用”.
    WithdrawPaidRatio { ratio: f64 },
    HealBelow {
        ratio: crate::fp::Fp,
        scale: crate::fp::Fp,
    },
    HealGround {
        scale: crate::fp::Fp,
    },
    TakenScale {
        scale: crate::fp::Fp,
    },
    TakenFromBlocked {
        scale: crate::fp::Fp,
    },
    PhysicalTakenAbove {
        ratio: crate::fp::Fp,
        scale: crate::fp::Fp,
    },
}

/// [STUB ModifierScaleUp/DamageScale] Complete text clauses supply the
/// recipient, condition and percentage from the selected part's blackboard.
pub fn literal_effect(c: &Value) -> Option<Effect> {
    if let Some(e)=crate::equipment_wave46::literal(c){return Some(e);}
    let bb = crate::skill::blackboard(&c["blackboard"]);
    let text = crate::skill::render(
        c["additionalDescription"]
            .as_str()
            .or_else(|| c["overrideDescripton"].as_str())
            .or_else(|| c["description"].as_str())?,
        &bb,
    )
    .0;
    let num = |v: f64| {
        format!("{v:.4}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    };
    if bb.len()==1 && bb.get("cnt")==Some(&1.0) && text=="首个召唤物部署时不消耗部署位（场上最后一个召唤物撤退或被击倒时不返还部署位）" {
        return Some(Effect::FirstSummonFree);
    }
    if bb.len()==2 && bb.contains_key("damage_scale") && bb.contains_key("value")
        && (bb["damage_scale"]-1.0-bb["value"]).abs()<0.00001
        && text==format!("技能造成的伤害提升{}%",num(bb["value"]*100.0)) {
        return Some(Effect::SkillDamage{scale:crate::fp::Fp::from_data(bb["damage_scale"])});
    }
    if bb.len()==4&&["hp_ratio","max_hp","value","attack_speed"].iter().all(|k|bb.contains_key(*k))
        &&bb["hp_ratio"]==1.0&&bb["max_hp"]>0.0&&(bb["max_hp"]+bb["value"]-1.0).abs()<0.000001
        &&text==format!("被击倒时不撤退且回复所有生命但生命上限-{}%，攻击速度+{}（单次部署只触发1次）",num(bb["value"]*100.0),num(bb["attack_speed"])) {
        return Some(Effect::ReviveOnce{hp_ratio:crate::fp::Fp::ONE,max_hp_scale:crate::fp::Fp::from_data(bb["max_hp"]),speed:crate::fp::Fp::from_data(bb["attack_speed"])});
    }
    if bb.len()==2&&bb.contains_key("hp_ratio")&&bb.contains_key("value")&&bb["hp_ratio"]>0.0&&bb["hp_ratio"]<=1.0
        &&text==format!("被击倒时不撤退且回复{}%生命（单次部署只触发1次）",num(bb["hp_ratio"]*100.0)) {
        return Some(Effect::ReviveOnce{hp_ratio:crate::fp::Fp::from_data(bb["hp_ratio"]),max_hp_scale:crate::fp::Fp::ONE,speed:crate::fp::Fp::ZERO});
    }
    if bb.len()==1&&bb.contains_key("prob")&&(0.0..=1.0).contains(&bb["prob"])
        &&text==format!("能够阻挡一个敌人，拥有{}%的物理闪避",num(bb["prob"]*100.0)) {
        return Some(Effect::PhysicalEvade{prob:bb["prob"]});
    }
    if bb.len()==1&&bb.contains_key("ep_damage_scale") {
        let scale=bb["ep_damage_scale"];let n=num((scale-1.0)*100.0);
        if text==format!("对精英和领袖敌人造成的元素损伤提升{n}%") {return Some(Effect::ElementScale{elite:true,scale:crate::fp::Fp::from_data(scale)});}
        if text==format!("阻挡敌人时，自身造成的元素损伤提升{n}%") {return Some(Effect::ElementScale{elite:false,scale:crate::fp::Fp::from_data(scale)});}
    }
    if bb.len()==1&&bb.contains_key("ep_damage_ratio")
        &&text==format!("造成法术伤害时附带相当于{}%伤害的灼燃损伤",num(bb["ep_damage_ratio"]*100.0)) {
        return Some(Effect::BurnFromArts{ratio:crate::fp::Fp::from_data(bb["ep_damage_ratio"])});
    }
    if bb.len()==1&&bb.contains_key("cnt")&&bb["cnt"]>=0.0&&bb["cnt"].fract()==0.0
        && text==format!("召唤物持有上限+{}，召唤物部署费用减少",num(bb["cnt"])) {
        return Some(Effect::TokenCapacity{extra:bb["cnt"] as u32});
    }
    if bb.len()==1 && bb.contains_key("sp") {
        if text==format!("普通攻击命中精英或领袖敌人时获得{}点技力",num(bb["sp"])) {
            return Some(Effect::NormalHitSp{sp:crate::fp::Fp::from_data(bb["sp"]),elite:true});
        }
        if text==format!("攻击的敌人未被击倒时自身额外获得{}点技力",num(bb["sp"])) {
            return Some(Effect::NormalHitSp{sp:crate::fp::Fp::from_data(bb["sp"]),elite:false});
        }
    }
    if bb.len()==2 && bb.contains_key("atk_scale") && bb.contains_key("atk_scale_m")
        && text==format!("攻击附带{}%攻击力的法术伤害",num(bb["atk_scale_m"]*100.0)) {
        return Some(Effect::NormalArts{scale:crate::fp::Fp::from_data(bb["atk_scale_m"])});
    }
    if bb.len()==3 && bb.contains_key("min_dist") && bb.contains_key("max_dist") && bb.contains_key("damage_scale")
        && bb["max_dist"]>bb["min_dist"]
        && (text==format!("攻击越远的敌人造成的伤害越高（最高提升{}%）",num(bb["damage_scale"]*100.0))
            || text==format!("攻击造成超远距离的群体法术伤害，距离越远伤害越高，最高达到{}%",num((1.0+bb["damage_scale"])*100.0))) {
        return Some(Effect::DistanceDamage{min:crate::fp::Fp::from_data(bb["min_dist"]),max:crate::fp::Fp::from_data(bb["max_dist"]),bonus:crate::fp::Fp::from_data(bb["damage_scale"])});
    }
    if bb.len()==1 && bb.contains_key("damage_scale")
        && text==format!("对处于元素爆发期间的敌人造成的伤害提升至{}%",num(bb["damage_scale"]*100.0)) {
        return Some(Effect::BurstDamage{scale:crate::fp::Fp::from_data(bb["damage_scale"])});
    }
    if bb.len()==1 && text=="撤退时返还大量该次部署费用" {
        let ratio=*bb.get("withdraw_cost_recover_ratio")?;
        if (0.0..=1.0).contains(&ratio) {
            return Some(Effect::WithdrawPaidRatio{ratio});
        }
        return None;
    }
    if let Some(&scale) = bb.get("heal_scale") {
        let percent = num((scale - 1.0) * 100.0);
        return if bb.len() == 1 && text == format!("治疗地面单位时治疗量提升{percent}%")
        {
            Some(Effect::HealGround {
                scale: crate::fp::Fp::from_data(scale),
            })
        } else if bb.len() == 2
            && text
                == format!(
                    "治疗生命值低于{}%的友方单位时治疗量提升{percent}%",
                    num(bb.get("hp_ratio")? * 100.0)
                )
        {
            Some(Effect::HealBelow {
                ratio: crate::fp::Fp::from_data(bb["hp_ratio"]),
                scale: crate::fp::Fp::from_data(scale),
            })
        } else {
            None
        };
    }
    // [STUB DamageScale] damage_resistance[physics] uses PHYSICAL;
    // damage_resistance[IncludePure] uses ANY_ATTACK, including pure damage.
    // hpsts_e_002_tr checks MODIFIER_SOURCE blocked by BUFF_OWNER.
    // Damage reductions use the incoming packet's
    // recipient, pre-hit HP and source identity. No attacker ID is special.
    if let Some(&reduction) = bb.get("damage_resistance") {
        let scale = crate::fp::Fp::ONE - crate::fp::Fp::from_data(reduction);
        let percent = num(reduction * 100.0);
        if bb.len() == 1 && text == format!("受到的伤害减少{percent}%") {
            return Some(Effect::TakenScale { scale });
        }
        if let Some(&ratio) = bb.get("hp_ratio") {
            if bb.len() == 2
                && text
                    == format!(
                        "生命值高于{}%时受到的物理伤害降低{percent}%",
                        num(ratio * 100.0)
                    )
            {
                return Some(Effect::PhysicalTakenAbove {
                    ratio: crate::fp::Fp::from_data(ratio),
                    scale,
                });
            }
        }
    }
    if let Some(&scale) = bb.get("damage_scale") {
        if bb.len() == 1
            && text
                == format!(
                    "受到来自自身阻挡单位的伤害降低{}%",
                    num((1.0 - scale) * 100.0)
                )
        {
            return Some(Effect::TakenFromBlocked {
                scale: crate::fp::Fp::from_data(scale),
            });
        }
    }
    None
}


/// [STUB EquipmentData/CheckBlocked/HpRatioToggleChecker] Literal clauses
/// use the same conditional Buff and normal-attack hosts as other producers.
/// Values and target/owner conditions come from the selected part's text/board.
pub fn literal_parts(c: &Value) -> Option<Vec<crate::cond::CondPart>> {
    if let Some(p)=crate::equipment_wave48_b::parts(c){return Some(p);}
    if let Some(p)=crate::equipment_wave47::parts(c){return Some(p);}
    use crate::{attributes::{Attr,FormulaItem},cond::{Cond,CondPart},fp::Fp};
    let bb=crate::skill::blackboard(&c["blackboard"]);
    let raw=c["additionalDescription"].as_str()
        .or_else(||c["overrideDescripton"].as_str())
        .or_else(||c["description"].as_str())?;
    let (text,_,missing)=crate::skill::render(raw,&bb);
    if !missing.is_empty() || bb.values().any(|n|!n.is_finite()) {return None;}
    if bb.len()==1 && bb.get("sp_recover_ratio")==Some(&-0.8) && text=="缓慢回复技力，只有阻挡敌人时恢复技力回复速度" {
        return Some(vec![CondPart::AttrWhile{cond:Some(Cond::SelfNotBlocking),mods:vec![(Attr::SpRecoverRatio,FormulaItem::Multiplier,Fp::from_data(-0.8))]}]);
    }
    if bb.len()==3 && text=="自身获得抵抗且更不容易受到敌人的攻击" && bb.get("heal_scale")==Some(&0.8)&&bb.get("taunt_level")==Some(&-1.0)&&bb.get("one_minus_status_resistance")==Some(&-0.5) {
        return Some(vec![CondPart::AttrWhile{cond:None,mods:vec![(Attr::TauntLevel,FormulaItem::Addition,Fp::from_int(-1)),(Attr::OneMinusStatusResistance,FormulaItem::FinalScaler,Fp::from_data(0.5))]}]);
    }
    let num=|n:f64|format!("{n:.4}").trim_end_matches('0').trim_end_matches('.').to_string();
    if bb.len()==1&&bb.contains_key("block_cnt")&&bb["block_cnt"]>0.0
        &&text==format!("技能发动期间阻挡数变为0，但使身前一名干员阻挡数+{}",num(bb["block_cnt"])) {
        return Some(vec![CondPart::FrontBlockDuringSkill{count:Fp::from_data(bb["block_cnt"])}]);
    }
    if let Some(&speed)=bb.get("attack_speed") {
        let cond=if bb.len()==2&&bb.get("cnt")==Some(&1.0)&&text==format!("范围内存在地面敌人时攻击速度+{}",num(speed)) {
            Some(Cond::SelfGroundEnemyInRange)
        }else if bb.len()==2&&bb.contains_key("ep_heal_ratio")&&text==format!("攻击范围内存在受到元素损伤的友方单位时，攻击速度+{}",num(speed)) {
            Some(Cond::SelfElementInjuryInRange)
        }else{None};
        if let Some(cond)=cond{return Some(vec![CondPart::AttrWhile{cond:Some(cond),mods:vec![(Attr::AttackSpeed,FormulaItem::Addition,Fp::from_data(speed))]}]);}
    }
    let short=text.strip_prefix("同时攻击阻挡的所有敌人，").unwrap_or(&text);
    if let Some(parts)=crate::cond::classify_operator(short,&bb) {return Some(parts);}
    if bb.len()==2 && bb.contains_key("atk") && bb.contains_key("def")
        && bb["atk"]==bb["def"]
        && text==format!("能够阻挡两个敌人，阻挡敌人时攻击力和防御力各+{}％",num(bb["atk"]*100.0)) {
        return Some(vec![CondPart::AttrWhile{cond:Some(Cond::SelfBlockingAtLeast(1)),mods:vec![
            (Attr::Atk,FormulaItem::Multiplier,Fp::from_data(bb["atk"])),
            (Attr::Def,FormulaItem::Multiplier,Fp::from_data(bb["def"])),
        ]}]);
    }
    if let Some(&speed)=bb.get("attack_speed") {
        let ratio=bb.get("hp_ratio").copied().unwrap_or(0.5);
        if bb.keys().all(|k|k=="attack_speed"||k=="hp_ratio")
            && text==format!("能够阻挡一个敌人，生命值高于{}%时攻击速度+{}",num(ratio*100.0),num(speed)) {
            return Some(vec![CondPart::AttrWhile{cond:Some(Cond::SelfHpAbove(Fp::from_data(ratio))),mods:vec![
                (Attr::AttackSpeed,FormulaItem::Addition,Fp::from_data(speed))
            ]}]);
        }
    }
    if bb.len()==1 && bb.contains_key("atk")
        && text==format!("周围四格没有友方干员时攻击力+{}%",num(bb["atk"]*100.0)) {
        return Some(vec![CondPart::AttrWhile{cond:Some(Cond::SelfNoAdjacentAllies),mods:vec![
            (Attr::Atk,FormulaItem::Multiplier,Fp::from_data(bb["atk"]))
        ]}]);
    }
    // [STUB TargetHpValidator] The fully matched text renders percentage operands
    // to four decimal places. Keep that literal decimal threshold as a rational;
    // an f32 round-trip would incorrectly include exactly 40% in "below 40%".
    if bb.len()==2 && bb.contains_key("atk_scale") && bb.contains_key("hp_ratio")
        && text==format!("攻击生命值低于{}%的敌人时攻击力提升至{}%",num(bb["hp_ratio"]*100.0),num(bb["atk_scale"]*100.0)) {
        return Some(vec![CondPart::AtkScaleVs{cond:Cond::TargetHpBelow(Fp::from_ratio((bb["hp_ratio"]*1_000_000.0).round() as i64,1_000_000)),scale:Fp::from_data(bb["atk_scale"])}]);
    }
    None
}

/// The underlying attack/block trait remains in the ordinary trait host;
/// only complete extra clauses accepted above are split into conditional parts.
/// This does not select a base talent resource or discard an unknown clause.
pub fn literal_trait_base(c:&Value)->Option<String> {
    let raw=c["overrideDescripton"].as_str()?;
    if matches!(literal_effect(c),Some(Effect::PhysicalEvade{..})){return Some("能够阻挡一个敌人".into());}
    if matches!(literal_effect(c),Some(Effect::DistanceDamage{..})) {
        return Some("攻击造成超远距离的群体法术伤害".into());
    }
    if let Some(p)=crate::equipment_wave46::trait_plan(c){if p.ordinary_description.is_some(){return p.ordinary_description;}}
    literal_parts(c)?;
    let text=crate::skill::render(raw,&crate::skill::blackboard(&c["blackboard"])).0;
    ["同时攻击阻挡的所有敌人","能够阻挡两个敌人","能够阻挡一个敌人","技能发动期间阻挡数变为0"]
        .into_iter().find(|base|text.starts_with(&format!("{base}，"))).map(str::to_string)
}

pub fn objects(candidate: &Value) -> Option<&'static TalentObjs> {
    let key = candidate["$equipmentResource"].as_str()?;
    static OBJECTS: OnceLock<BTreeMap<String, TalentObjs>> = OnceLock::new();
    OBJECTS
        .get_or_init(|| {
            let mut raw: BTreeMap<String, Vec<Value>> =
                serde_json::from_str(crate::rule_data_str!("equipment_bindings.json"))
                    .expect("module bindings");
            raw.extend(serde_json::from_str::<BTreeMap<String,Vec<Value>>>(crate::rule_data_str!("operator_mode_aura_equipment.json")).expect("mode aura equipment dependencies"));
            raw.into_iter()
                .map(|(key, entries)| {
                    let root = format!("equipment/Talents/{key}");
                    let has_root = entries
                        .iter()
                        .any(|e| e["go_path"] == key && e["kind"] == "talent");
                    let mut comps = if has_root {
                        vec![]
                    } else {
                        vec![Comp {
                            path: root.clone(),
                            class: "Talent".into(),
                            kind: "talent".into(),
                            opts: [("_attackBlackboardModeIndex".into(), json!(-1))]
                                .into_iter()
                                .collect(),
                            ..Default::default()
                        }]
                    };
                    for entry in entries {
                        let class = entry["class"].as_str().unwrap_or("");
                        if crate::component::is_presentation(class)
                            || !crate::component::is_logic_kind(
                                entry["kind"].as_str().unwrap_or(""),
                                class,
                            )
                        {
                            continue;
                        }
                        // References and paths remain relative to the selected module
                        // object; the Talent carrier supplies this part's blackboard.
                        let mut rewritten = entry;
                        rewrite_paths(&mut rewritten, &key, &root);
                        let mut compiled=crate::prefab::comp_of(&rewritten);
                        if compiled.class=="TokenOrHostTargetValidator" {
                            for key in ["_isTargetEnemy","_isOwnerEnemy","_checkIsSameHost"] {
                                if let Some(value)=rewritten["fields"].get(key){compiled.opts.insert(key.into(),value.clone());}
                            }
                        }
                        comps.push(compiled);
                    }
                    (
                        key,
                        TalentObjs {
                            comps,
                            ..Default::default()
                        },
                    )
                })
                .collect()
        })
        .get(key)
}

fn rewrite_paths(v: &mut Value, from: &str, to: &str) {
    match v {
        Value::Object(m) => {
            for (k, v) in m {
                if matches!(k.as_str(), "go_path" | "$ref") {
                    if let Some(s) = v.as_str() {
                        if let Some(suffix) = s.strip_prefix(from) {
                            *v = json!(format!("{to}{suffix}"));
                        }
                    }
                } else {
                    rewrite_paths(v, from, to);
                }
            }
        }
        Value::Array(a) => {
            for v in a {
                rewrite_paths(v, from, to);
            }
        }
        _ => {}
    }
}

pub fn candidate(raw: &Value, resource: &str) -> Value {
    let mut c = raw.clone();
    c["$equipmentResource"] = json!(resource);
    c
}

/// [STUB SetWithdrawCostRecoverRatio] A hidden native carrier explicitly
/// removes the old initial-cost cap; the existing paid ledger supplies the
/// amount for each separate deployment, including discounts and multipliers.
/// [STUB DeckTalentToAddCardCost] Native replacement resources may carry
/// only their redeploy delta; retain the full stated waiting-guard card effect.
pub fn guard_birth_discount(c:&Value)->Option<Effect>{
    let bb=crate::skill::blackboard(&c["blackboard"]);
    let raw=c["description"].as_str().filter(|s|!s.is_empty()).or_else(||c["upgradeDescription"].as_str())?;
    let text=crate::skill::render(raw,&bb).0;
    let time=*bb.get("respawn_time")?;
    let seconds=format!("{:.4}",-time).trim_end_matches('0').trim_end_matches('.').to_string();
    (bb.len()==1&&time<0.0&&text==format!("自身再部署时间减少{seconds}秒；部署后，所有未部署的【近卫】干员的部署费用-1（每个干员每次被部署前，最多可被减少5费）")).then_some(Effect::GuardBirthDiscount{amount:1,cap:5})
}
pub fn withdraw_paid_effect(c:&Value)->Option<Effect>{
    let bb=crate::skill::blackboard(&c["blackboard"]);
    if bb.len()!=1{return None;}
    let ratio=*bb.get("withdraw_cost_recover_ratio")?;
    if !ratio.is_finite()||!(0.0..=1.0).contains(&ratio){return None;}
    let o=objects(c)?;
    let exact=o.comps.iter().flat_map(|p|p.buffs.values().flatten()).filter_map(|b|raw_templates().get(&b.template)).any(|v|{
        let Some(events)=v["eventToActions"].as_object()else{return false;};
        let Some(nodes)=events.get("ON_BUFF_START").and_then(Value::as_array)else{return false;};
        events.len()==1&&nodes.len()==1&&nodes[0]["$type"].as_str().is_some_and(|t|t.split(',').next().unwrap_or("").ends_with("+SetWithdrawCostRecoverRatio"))
            &&nodes[0]["_targetType"]=="BUFF_OWNER"&&nodes[0]["_isReset"]==false&&nodes[0]["_dontLimitMaxWithdrawCost"]==true
    });
    exact.then_some(Effect::WithdrawPaidRatio{ratio})
}

fn raw_templates() -> &'static BTreeMap<String, Value> {
    static RAW: OnceLock<BTreeMap<String, Value>> = OnceLock::new();
    RAW.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("equipment_templates.json"))
            .expect("module templates")
    })
}

fn tremble_flag(key: &str) -> bool {
    let Some(events) = raw_templates()
        .get(key)
        .and_then(|v| v["eventToActions"].as_object())
    else {
        return false;
    };
    let Some(nodes) = events.get("ON_BUFF_START").and_then(Value::as_array) else {
        return false;
    };
    events.len() == 1
        && nodes.len() == 1
        && nodes[0]["$type"].as_str().is_some_and(|t| {
            t.split(',')
                .next()
                .unwrap_or("")
                .ends_with("+CreateBuffById")
        })
        && nodes[0]["_buffKey"] == "disarmed_combat"
        && nodes[0]["_buffOwner"] == "BUFF_OWNER"
}

fn block_proxy(key: &str) -> bool {
    let Some(events) = raw_templates()
        .get(key)
        .and_then(|v| v["eventToActions"].as_object())
    else {
        return false;
    };
    let Some(nodes) = events
        .get("ON_OWNER_BLOCKEE_CHANGED")
        .and_then(Value::as_array)
    else {
        return false;
    };
    events.len() == 1
        && nodes.len() == 2
        && nodes[0]["$type"]
            .as_str()
            .is_some_and(|t| t.split(',').next().unwrap_or("").ends_with("+CheckBlocked"))
        && nodes[1]["$type"].as_str().is_some_and(|t| {
            t.split(',')
                .next()
                .unwrap_or("")
                .ends_with("+CreateBuffToBlockee")
        })
        && nodes[1]["_buff"]["templateKey"]
            .as_str()
            .is_some_and(tremble_flag)
}

fn first_entry(c: &Value, objs: &TalentObjs) -> Option<(usize, crate::fp::Fp)> {
    c["$equipmentResource"].as_str()?;
    let bb = crate::skill::blackboard(&c["blackboard"]);
    let duration = *bb.get("not_combat")?;
    if !duration.is_finite() || duration <= 0.0 {
        return None;
    }
    let text = crate::skill::render(
        c["description"]
            .as_str()
            .or_else(|| c["upgradeDescription"].as_str())?,
        &bb,
    )
    .0;
    let n = format!("{duration:.4}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string();
    if !text.contains(&format!("地面敌人首次进入自身攻击范围时，使其战栗{n}秒"))
    {
        return None;
    }
    let eligible = objs.comps.iter().enumerate().filter(|(_, a)| {
        a.class == "AuraAbility"
            && a.opt_i64("_onlyAddBuffOnceForEachTarget") == 1
            && a.buffs
                .get("_buffs")
                .is_some_and(|bs| !bs.is_empty() && bs.iter().all(|b| tremble_flag(&b.template)))
    });
    let mut eligible = eligible;
    let (i, _) = eligible.next()?;
    if eligible.next().is_some() {
        return None;
    }
    Some((i, crate::fp::Fp::from_data(duration)))
}

fn validate_first_entry(duration: crate::fp::Fp) -> Result<(), String> {
    let buff = crate::prefab::PrefabBuff {
        key: "disarmed_combat".into(),
        load_from_db: true,
        ..Default::default()
    };
    crate::component::bind_buff(
        &buff,
        &|k| (k == "not_combat").then_some(duration.to_f64()),
        true,
        true,
    )?
    .ok_or("module first-entry status Buff absent")?;
    Ok(())
}

/// [STUB AuraAbility._onlyAddBuffOnceForEachTarget] The prose's first-entry
/// ground-target clause runs through the shared per-enemy condition state.
/// The same selected resource still supplies its permanent attribute/check
/// Buffs; no base talent prefab is substituted.
pub(crate) fn lower_first_entry(
    c: &Value,
    objs: &TalentObjs,
) -> Result<Option<TalentObjs>, String> {
    let Some((i, duration)) = first_entry(c, objs) else {
        return Ok(None);
    };
    validate_first_entry(duration)?;
    let aura = &objs.comps[i];
    let allowed = [
        "_onlyAddBuffOnceForEachTarget",
        "_targetValidator",
        "_createEffectOnDummy",
        "_attachPassiveBuffsOnDummy",
        "_ignoreIfOwnerDead",
        "_interruptAbilityOnDetach",
        "_forceAsDmgOrHealAbility",
    ];
    if aura.opts.keys().any(|k| !allowed.contains(&k.as_str())) {
        return Ok(None);
    }
    let mut passive = aura.clone();
    passive.class = "PassiveBuffAbility".into();
    passive.opts.retain(|k, _| {
        matches!(
            k.as_str(),
            "_attachPassiveBuffsOnDummy"
                | "_ignoreIfOwnerDead"
                | "_interruptAbilityOnDetach"
                | "_forceAsDmgOrHealAbility"
        )
    });
    let mut buffs = aura.buffs.get("_passiveBuffs").cloned().unwrap_or_default();
    // The blockee-change proxy creates the same first-entry flag. The shared
    // condition already sees blocked ground targets, including on the owner tile.
    buffs.retain(|b| !block_proxy(&b.template));
    passive.buffs = [("_buffs".into(), buffs)].into_iter().collect();
    let mut lowered = objs.clone();
    lowered.comps = objs
        .comps
        .iter()
        .enumerate()
        .filter_map(|(n, comp)| {
            if n == i {
                return Some(passive.clone());
            }
            if comp.path == aura.path
                && matches!(comp.class.as_str(), "AutoLoadBoxRange" | "TargetValidator")
            {
                return None;
            }
            Some(comp.clone())
        })
        .collect();
    Ok(Some(lowered))
}

pub(crate) fn first_entry_duration(c: &Value) -> Result<Option<crate::fp::Fp>, String> {
    let Some(objs) = objects(c) else {
        return Ok(None);
    };
    if lower_first_entry(c, objs)?.is_none() {
        return Ok(None);
    }
    Ok(first_entry(c, objs).map(|(_, d)| d))
}

pub(crate) fn template_info(key: &str) -> Option<&'static crate::prefab::TemplateInfo> {
    static TEMPLATES: OnceLock<BTreeMap<String, crate::prefab::TemplateInfo>> = OnceLock::new();
    TEMPLATES
        .get_or_init(|| {
            let mut raw: BTreeMap<String, Value> =
                serde_json::from_str(crate::rule_data_str!("equipment_templates.json"))
                    .expect("module templates");
            raw.extend(serde_json::from_str::<BTreeMap<String,Value>>(crate::rule_data_str!("operator_mode_aura_templates.json")).expect("mode aura equipment templates"));
            raw.into_iter()
                .map(|(k, mut v)| {
                    lower_token_host(&mut v);
                    let mut kinds = vec![];
                    crate::prefab::node_kinds(&v["eventToActions"], &mut kinds);
                    let body = kinds
                        .iter()
                        .all(|n| crate::component::EXECUTABLE_NODES.contains(&n.as_str()))
                        .then(|| json!({"eventToActions":v["eventToActions"]}));
                    (
                        k,
                        crate::prefab::TemplateInfo {
                            kinds,
                            body,
                            on_event_priority: v.get("onEventPriority").cloned(),
                        },
                    )
                })
                .collect()
        })
        .get(key)
}

/// [STUB CreateBuffToHost] This module profile creates the authored child
/// Buff on the token source's real host. The ordinary Buff runner retains
/// interval, source, blackboard, derived lifetime and owner-death handling.
/// Other source roles/fields remain unsupported instead of being dropped.
fn lower_token_host(v:&mut Value) {
    match v {
        Value::Array(a)=>for v in a{lower_token_host(v);},
        Value::Object(m)=>{
            for v in m.values_mut(){lower_token_host(v);}
            if m.get("$type").and_then(Value::as_str).is_some_and(|s|s.split(',').next().unwrap_or("").ends_with("+CreateBuffToHost"))
                &&m.get("_sourceType").and_then(Value::as_str)==Some("BUFF_SOURCE")
                &&m.keys().all(|s|matches!(s.as_str(),"$type"|"_sourceType"|"_buffData"|"_isDerivedBuff"|"_finishDerivedBuffIfParentFinish")) {
                if let Some(buff)=m.remove("_buffData") {
                    m.remove("_sourceType");m.insert("$type".into(),json!("Torappu.Battle.Action.Nodes+CreateBuff, Assembly-CSharp"));
                    m.insert("_buffOwner".into(),json!("$MODULE_BUFF_SOURCE_HOST"));m.insert("_buff".into(),buff);
                }
            }
        },
        _=>{},
    }
}

/// Ordinary compilation coverage over every authored battle equipment key.
pub fn census(data: &crate::data::GameData) -> Result<Value, String> {
    crate::equipment_census::census(data)
}

/// Directed supplied-key compilation, using the same legal branches as reporting.
pub fn census_ids(data: &crate::data::GameData, ids: &[String]) -> Result<Value, String> {
    crate::equipment_census::census_ids(data, ids)
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn candidate_modes_use_separate_ordinary_component_lifetimes() {
        let c=json!({"$equipmentResource":"haak_equip_1_1_p1","prefabKey":"10","validModeIndices":[0,2],"blackboard":[{"key":"sp_recovery_per_sec","value":0.25}]});
        let plan=crate::opcomp::compile_talent(&c,"char_225_haak",2,None).unwrap().unwrap();
        assert!(!plan.abilities.is_empty());
        assert!(plan.abilities.iter().all(|a|matches!(a.mode,Some(0)|Some(2))));
        assert_eq!(plan.abilities.iter().filter(|a|a.mode==Some(0)).count(),plan.abilities.iter().filter(|a|a.mode==Some(2)).count());
        let mut bad=c;bad["validModeIndices"]=json!([-1]);
        assert!(crate::opcomp::compile_talent(&bad,"char_225_haak",2,None).unwrap().is_err());
    }
    #[test]
    fn compound_trait_is_split_only_when_every_named_modifier_agrees() {
        let c=json!({"overrideDescripton":"能够阻挡两个敌人，阻挡敌人时攻击力和防御力各+8％","blackboard":[{"key":"atk","value":0.08},{"key":"def","value":0.08}]});
        assert_eq!(literal_trait_base(&c).as_deref(),Some("能够阻挡两个敌人"));
        let mut bad=c.clone();bad["blackboard"][1]["value"]=json!(0.1);
        assert!(literal_parts(&bad).is_none());
        assert!(literal_trait_base(&bad).is_none());
        let mut extra=c;extra["overrideDescripton"]=json!("能够阻挡两个敌人，阻挡敌人时攻击力和防御力各+8％，且使目标晕眩");
        assert!(literal_trait_base(&extra).is_none());
    }

    #[test]
    fn hp_trait_keeps_the_blackboard_threshold_and_additive_speed() {
        let c=json!({"overrideDescripton":"能够阻挡一个敌人，生命值高于50%时攻击速度+10","blackboard":[{"key":"attack_speed","value":10},{"key":"hp_ratio","value":0.5}]});
        assert!(matches!(&literal_parts(&c).unwrap()[0],crate::cond::CondPart::AttrWhile{cond:Some(crate::cond::Cond::SelfHpAbove(r)),mods} if *r==crate::fp::Fp::from_data(0.5)&&mods==&vec![(crate::attributes::Attr::AttackSpeed,crate::attributes::FormulaItem::Addition,crate::fp::Fp::from_int(10))]));
    }
    #[test]
    fn literal_target_hp_threshold_keeps_the_written_decimal() {
        let c=json!({"additionalDescription":"攻击生命值低于40%的敌人时攻击力提升至115%","blackboard":[{"key":"hp_ratio","value":0.4},{"key":"atk_scale","value":1.15}]});
        let p=literal_parts(&c).unwrap();
        assert!(matches!(&p[0],crate::cond::CondPart::AtkScaleVs{cond:crate::cond::Cond::TargetHpBelow(r),..} if *r==crate::fp::Fp::from_ratio(2,5)));
    }

    #[test]
    fn resource_references_move_but_buff_keys_keep_their_identity() {
        let mut v = json!({"go_path":"module/child","_buff":{"buffKey":"module","templateKey":"module"},"_selector":{"$ref":"module/child#Selector"}});
        rewrite_paths(&mut v, "module", "equipment/Talents/module");
        assert_eq!(v["go_path"], "equipment/Talents/module/child");
        assert_eq!(
            v["_selector"]["$ref"],
            "equipment/Talents/module/child#Selector"
        );
        assert_eq!(v["_buff"]["buffKey"], "module");
        assert_eq!(v["_buff"]["templateKey"], "module");
    }

    #[test]
    fn literal_healing_requires_the_whole_recipient_clause_and_its_values() {
        let c = json!({"additionalDescription":"治疗生命值低于50%的友方单位时治疗量提升15%","blackboard":[{"key":"hp_ratio","value":0.5},{"key":"heal_scale","value":1.15}]});
        assert!(
            matches!(literal_effect(&c),Some(Effect::HealBelow{ratio,scale}) if ratio==crate::fp::Fp::from_data(0.5)&&scale==crate::fp::Fp::from_data(1.15))
        );
        let mut wrong = c;
        wrong["additionalDescription"] = json!("治疗生命值低于50%的友方单位时治疗量提升20%");
        assert!(literal_effect(&wrong).is_none());
    }

    #[test]
    fn reduction_clause_keeps_the_blocker_identity_instead_of_any_blocker() {
        let c = json!({"additionalDescription":"受到来自自身阻挡单位的伤害降低15%","blackboard":[{"key":"damage_scale","value":0.85}]});
        assert!(
            matches!(literal_effect(&c),Some(Effect::TakenFromBlocked{scale}) if scale==crate::fp::Fp::from_data(0.85))
        );
        let mut other = c;
        other["additionalDescription"] = json!("受到来自其他干员阻挡单位的伤害降低15%");
        assert!(literal_effect(&other).is_none());
    }

    #[test]
    fn first_entry_lowering_preserves_the_selected_resource_passive_buffs() {
        let c = candidate(
            &json!({"description":"攻击力+5%，攻击被战栗的目标时，无视目标30%的防御力，地面敌人首次进入自身攻击范围时，使其战栗6秒","blackboard":[{"key":"atk","value":0.05},{"key":"def_penetrate","value":0.3},{"key":"not_combat","value":6.0}]}),
            "blkkgt_equip_2_2_p2",
        );
        let original = objects(&c).unwrap();
        let lowered = lower_first_entry(&c, original).unwrap().unwrap();
        assert!(lowered.comps.iter().all(|c| c.class != "AuraAbility"));
        let buffs = &lowered
            .comps
            .iter()
            .find(|c| c.class == "PassiveBuffAbility")
            .unwrap()
            .buffs["_buffs"];
        assert!(buffs.iter().any(|b| b.key == "blkkgt_t_2[check]"));
        assert!(buffs.iter().any(|b| !b.mods.is_empty()));
        assert_eq!(
            first_entry_duration(&c).unwrap(),
            Some(crate::fp::Fp::from_int(6))
        );
    }
}
