//! [STUB ActiveBuffAbility] Literal duration clauses. Identity is only used
//! when binding authored character data; prose and operands select behaviour.
use crate::{fp::Fp, skill::{blackboard,render}};
use serde_json::Value;
use std::collections::BTreeMap;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Kind {AirPriority,ChanceStun,Silence,Plain,Cost,HalfExtra,OneTarget,RampLoss,Aftershocks,Grenade,Meteor}
#[derive(Clone,Debug)]
pub struct Plan {pub kind:Kind,pub values:BTreeMap<String,Fp>,pub duration:Fp}
impl Plan {pub fn v(&self,k:&str)->Fp{self.values.get(k).copied().unwrap_or(Fp::ZERO)}}
pub fn compile(lv:&Value)->Option<Plan>{
    let b=blackboard(&lv["blackboard"]);let(t,_,missing)=render(lv["description"].as_str()?,&b);
    if !missing.is_empty()||b.values().any(|v|!v.is_finite()){return None;}
    let(kind,keys):(Kind,&[&str])=
    if t.contains("优先攻击空中单位"){(Kind::AirPriority,&["attack_speed"])}
    else if t.contains("自身受到的伤害提升"){(Kind::ChanceStun,&["damage_scale","attack@s2_atk_scale","attack@s2_buff_prob","attack@s2_stun"])}
    else if t.contains("并且有")&&t.contains("概率晕眩目标"){(Kind::ChanceStun,&["attack@atk_scale","attack@buff_prob","attack@stun"])}
    else if t.contains("攻击后使目标失去特殊能力")||t.contains("攻击目标失去特殊能力"){(Kind::Silence,&["atk","attack@silence"])}
    else if t.contains("目标生命值低于一半时额外追加一次攻击"){(Kind::HalfExtra,&["atk","value","interval","cost","attack@hp_ratio"])}
    else if t.contains("仅攻击到一个敌人时"){(Kind::OneTarget,&["atk","attack@max_target","attack@surtr_s_2[critical].atk_scale"])}
    else if t.contains("逐渐流失生命")&&(t.contains("持续时间无限")){(Kind::RampLoss,&["atk","max_hp","hp_ratio","duration","interval","attack@max_target"])}
    else if t.contains("每次攻击额外造成2次余震"){(Kind::Aftershocks,&["atk","add_times","attack@prob","attack@stun"])}
    else if t.contains("延迟引爆的榴弹"){(Kind::Grenade,&["attack@atk_scale","attack@attack_speed","attack@duration"])}
    else if t.contains("陨石需要时间降落"){(Kind::Meteor,&["attack@atk_scale","attack@stun"])}
    else if t.starts_with("立即获得")&&t.contains("部署费用")&&t.contains("攻击力+"){(Kind::Cost,&["atk","cost"])}
    else if (t.contains("技能结束后")&&t.contains("晕眩"))||t.ends_with("远程攻击不再降低攻击力")
        ||t.ends_with("额外攻击一名目标")||t.contains("攻击力、防御力和生命上限各+")
        ||t.starts_with("攻击距离缩短，攻击力+")&&t.contains("每秒恢复最大生命的")||t.contains("同一次作战中最多使用2次")||t.contains("视为近距离攻击"){(Kind::Plain,&[])}
    else{return None;};
    if kind==Kind::Plain && !t.replace("\\n","，").split(['，','；','\n']).all(|c|{
        c.starts_with("攻击力+")||c.starts_with("防御力-")||c.starts_with("攻击速度+")||c.starts_with("攻击范围")||c.starts_with("攻击间隔")||c.starts_with("攻击距离")||c.starts_with("攻击造成相当于攻击力")||c.starts_with("攻击力、防御力和生命上限各+")||c.starts_with("每秒恢复最大生命的")||c.starts_with("同时攻击")||c=="远程攻击不再降低攻击力"||c=="额外攻击一名目标"||c.starts_with("技能结束后")&&c.contains("晕眩")||c=="同一次作战中最多使用2次"
    }){return None;}
    if keys.iter().any(|k|!b.contains_key(*k)){return None;}
    Some(Plan{kind,values:b.into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect(),duration:Fp::from_data(lv["duration"].as_f64()?)})
}
#[cfg(all(test, feature = "repo-tests"))]mod tests{
    #[test]fn missing_literal_operands_refuse(){
        assert!(super::compile(&serde_json::json!({"description":"攻击变为延迟引爆的榴弹","blackboard":[],"duration":10})).is_none());
        assert!(super::compile(&serde_json::json!({"description":"一种未知效果","blackboard":[],"duration":10})).is_none());
    }
}
