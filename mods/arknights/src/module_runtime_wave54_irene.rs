//! [STUB irene_e_004/SpawnCharacterByUid] The module's own authored area
//! family uses selected text and blackboard, with no character-ID dispatch.
use crate::{equipment_talent_hosts::{Kind as Host, Plan}, fp::Fp, skill::{blackboard,render}};
use serde_json::Value;

#[derive(Clone, Debug)]
pub enum Kind {
    Deploy { respawn:Fp, sp:Fp, enabled:bool },
    Area { scale:Fp, levitate:Fp, return_on_land:bool, enabled:bool },
}

fn plan(kind:Kind)->Plan {
    Plan { kind:Host::Wave54Irene(kind), profession:String::new(), tag:String::new(), members:Default::default(), skill_index:0, heal_received:Fp::ONE, range_override:None }
}

pub fn talent(c:&Value)->Option<Plan> {
    let b=blackboard(&c["blackboard"]);
    if b.values().any(|v|!v.is_finite()) {return None;}
    let (text,_,missing)=render(c["description"].as_str().unwrap_or(""),&b);
    if !missing.is_empty(){return None;}
    let phase=c["$equipmentPhaseText"].as_str().unwrap_or(&text);
    let enabled=c["$equipmentGameTag"].as_str()?=="roguelike";
    if !phase.contains("再部署时间-60%") || !phase.contains("部署后立即获得8点技力") {return None;}
    if b.len()==3 && b.get("skill@talent_range_flag")==Some(&1.) {
        if b.contains_key("respawn_time") && b.contains_key("sp") {
            if !(0.0..=1.0).contains(&b["respawn_time"]) || b["sp"]<0. {return None;}
            return Some(plan(Kind::Deploy {respawn:Fp::from_data(b["respawn_time"]),sp:Fp::from_data(b["sp"]),enabled}));
        }
        if b.contains_key("damage_scale") && b.contains_key("levitate_duration")
            && phase.contains("技能范围内空中敌人受到的物理伤害提升")
            && phase.contains("此范围内部署其他干员时") && phase.contains("地面敌人浮空3秒")
            && phase.contains("范围内效果持续生效") {
            if b["damage_scale"]<1. || b["levitate_duration"]<=0. {return None;}
            return Some(plan(Kind::Area {scale:Fp::from_data(b["damage_scale"]),levitate:Fp::from_data(b["levitate_duration"]),return_on_land:phase.contains("待部署区的艾丽妮立即部署至原位置开启技能（不消耗费用）"),enabled}));
        }
    }
    None
}
