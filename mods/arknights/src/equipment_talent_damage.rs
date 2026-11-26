//! [STUB PassiveAttachmentAbility/BlockedToggleChecker/OutputDamage]
//! Complete damage-related talent clauses, shared by ordinary packet hosts.
use crate::{fp::Fp,opcomp::TalentObjs};
use std::collections::BTreeMap;
#[derive(Clone,Debug)]
pub enum Kind{
    GroupOutput { scale:Fp },
    ColdTargets { count:usize, chance:f64, duration:Fp },
    Scorch { chance:f64, attack:Fp, fragile:Fp, duration:Fp },
    InjuredAllyOutput { scale:Fp },
    BlockedFragile { scale:Fp, healing:Option<(Fp,Fp,Fp)> },
}
fn after(text:&str,word:&str)->Option<f64>{text.split_once(word)?.1.chars().take_while(|c|c.is_ascii_digit()||*c=='.').collect::<String>().parse().ok()}
pub(crate) fn compile(text:&str,bb:&BTreeMap<String,f64>,o:&TalentObjs)->Option<Kind>{
    if text.starts_with("攻击时同时攻击两个目标，攻击有")&&text.ends_with("秒寒冷")&&bb.len()==3
        &&o.comps.iter().any(|c|c.class=="PassiveAttachmentAbility"){
        let count=*bb.get("attack@max_target")?;
        if count!=2.0{return None;}
        return Some(Kind::ColdTargets{count:count as usize,chance:*bb.get("prob")?,duration:Fp::from_data(*bb.get("cold")?)});
    }
    if text.starts_with("造成伤害时有")&&text.contains("概率对敌人施加灼痕效果：攻击力-")&&text.contains("的【法术脆弱】，不可叠加持续")&&text.ends_with('秒')
        &&bb.keys().all(|k|["prob","atk","damage_scale","duration","talent@atk","talent@damage_scale"].contains(&k.as_str())){
        return Some(Kind::Scorch{chance:*bb.get("prob")?,attack:Fp::from_data(*bb.get("atk")?),fragile:Fp::from_data(*bb.get("damage_scale")?),duration:Fp::from_data(*bb.get("duration")?)});
    }
    if text.starts_with("攻击范围内存在已受伤的友方干员时，自身造成的伤害提升至")&&text.ends_with('%')&&bb.len()==1&&o.comps.iter().any(|c|c.class=="AuraAbility"){
        return Some(Kind::InjuredAllyOutput{scale:Fp::from_data(*bb.get("damage_scale")?)});
    }
    if text.starts_with("被自身阻挡的敌人受到")&&text.contains("的【物理脆弱】，自身受到的治疗效果提升")&&text.contains("，生命值低于一半时提升至")&&text.ends_with('%')&&bb.len()==3{
        return Some(Kind::BlockedFragile{scale:Fp::ONE+Fp::from_data(after(text,"被自身阻挡的敌人受到")?*0.01),healing:Some((Fp::from_data(*bb.get("heal_scale_1")?),Fp::from_data(*bb.get("heal_scale_2")?),Fp::from_data(*bb.get("hp_ratio")?)))});
    }
    if text.is_empty()&&bb.len()==1&&o.comps.iter().any(|c|c.class=="BlockedToggleChecker"){
        return Some(Kind::BlockedFragile{scale:Fp::from_data(*bb.get("damage_scale")?),healing:None});
    }
    None
}
