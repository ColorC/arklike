//! [STUB AuraAbility] Literal handbook clauses and their talent blackboards.
//! No character identity participates in effect selection.
use crate::{fp::Fp, opcomp::TalentObjs, skill::{blackboard,render}};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Kind {
    ShieldSp, Alchemy, Weight, AbnormalHeal, Typewriter, Recycle, Sentinel, DeathSummon, Composed, Wanted, Servant, Banner,
    AirTaunt, FlatGuard, DeployElement, AllyAttack, InvisibleAttack, DeathHeal,
    HealReceived, DirectionHp, AirGuard, MeleeAttack, BlockDefense, AllySpeed,
    AirMagicWeak, EnemyCount, IdleDefense, BurstAttack, BurstDamage, PalsyDamage,
    ResistRegen, RangedHp, ElementGuardHalf, FlyingGuard, Evade, BehindDefense,
    PhysicalEvade, LowWeak, NormalWeak, SkillStats, TagAttack, LowGuard, HighGuard,
    RelativeGuard, BurstSpeed, AllyCount, StunWeak, HitRate, DeathSp, CasterAttack,
    ColdWeak, SlowWeak, AdjacentSpeed, TimedWeak, SeaAttack, HpGuard, LowRegen,
    ElementWeak, GlobalNeural, Reveal, MaxHpElement, EntryRegen, BehindGuard,
    EliteDouble, PhysicalGuardCount,
}
#[derive(Clone,Debug)]
pub struct Plan {
    pub kind: Kind,
    pub bb: BTreeMap<String,Fp>,
    pub range_id: Option<String>,
    pub grids: Option<Vec<(i32,i32)>>,
    pub tag: String,
    pub skill_index: usize,
    pub text: String,
    pub groups: BTreeMap<String,std::collections::BTreeSet<String>>,
    pub fever: Option<(Fp,Fp)>,
    pub source: String,
    pub candidate: Value,
    pub token_id: Option<String>,
    pub token_bb: BTreeMap<String,Fp>,
    pub summon: Option<std::sync::Arc<crate::crowd_summons::Plan>>,
}
impl Plan { pub fn v(&self,k:&str)->Fp { self.bb[k] } }
pub fn compile(c:&Value,o:&TalentObjs)->Option<Plan>{
    if !o.comps.iter().any(|x|x.class=="AuraAbility"){return None;}
    let bb=blackboard(&c["blackboard"]);
    let (text,_,missing)=render(c["description"].as_str()?,&bb);
    if !missing.is_empty()||bb.values().any(|v|!v.is_finite()){return None;}
    let (kind,keys):(Kind,&[&str])=
    if text.contains("机动盾牌受到伤害时"){(Kind::ShieldSp,&["sp","prob"])}
    else if text.contains("炼金单元持续时间延长"){(Kind::Alchemy,&["atk","projectile_extend","projectile_extend_max"])}
    else if text.contains("生命值高于")&&text.contains("失重"){(Kind::Weight,&["hp_ratio"])}
    else if text.contains("友方受到异常状态时"){(Kind::AbnormalHeal,&["heal_scale","duration"])}
    else if text.contains("打字机")&&text.contains("防御力下降"){(Kind::Typewriter,&[])}
    else if text.contains("自身装置损毁时"){(Kind::Recycle,&["prob","cnt"])}
    else if text.contains("影哨使该效果持续生效"){(Kind::Sentinel,&["move_speed"])}
    else if (text.contains("原地生成一个木偶舞者")||text.contains("原地生成一个属性更强的木偶舞者")){(Kind::DeathSummon,&["max_token_cnt"])}
    else if text.contains("对敌人造成伤害时使Fever+"){(Kind::Composed,&["cnt","attack_speed","enable"])}
    else if text.contains("后被通缉"){(Kind::Wanted,&["interval","damage_scale"])}
    else if text.contains("生成一个悲叹的仆役"){(Kind::Servant,&["max_token_cnt","max_hp","atk","def"])}
    else if text.contains("部署时自身持有军旗"){(Kind::Banner,&["sleach_t_1[ally].attack_speed","sleach_t_1[enemy].attack_speed"])}
    else if text.contains("友方远程位单位更不容易被攻击"){(Kind::AirTaunt,&["duration","damage_scale","jnight_t.taunt_level"])}
    else if text.contains("点伤害减免"){(Kind::FlatGuard,&["duration","damage_resistance"])}
    else if text.contains("攻击附带")&&text.contains("元素脆弱"){(Kind::DeployElement,&["duration","attack@dark_damage_value","damage_scale"])}
    else if text.contains("至少有1名其他友方干员"){(Kind::AllyAttack,&["atk"])}
    else if text.contains("可以攻击隐匿敌人"){(Kind::InvisibleAttack,&["atk"])}
    else if text.contains("有敌人倒下时")&&text.contains("恢复自身最大生命值"){(Kind::DeathHeal,&["hp_ratio"])}
    else if text.contains("受到的治疗效果提升"){(Kind::HealReceived,&["atk","heal_scale"])}
    else if text.contains("部署方向")&&text.contains("最大生命值"){(Kind::DirectionHp,&["wanqin_t_1[hp_common].max_hp","wanqin_t_1[hp_common].wanqin_t_1[hp_extra].max_hp"])}
    else if text.contains("对空庇护"){(Kind::AirGuard,&["damage_resistance"])}
    else if text.contains("近战友方单位攻击力"){(Kind::MeleeAttack,&["atk"])}
    else if text.contains("未阻挡敌人时使"){(Kind::BlockDefense,&["bryota_t_ally.def","bryota_t_self.def"])}
    else if text.contains("自身与周围8格友方干员攻速"){(Kind::AllySpeed,&["attack_speed"])}
    else if text.contains("所有空中单位")&&text.contains("法术脆弱"){(Kind::AirMagicWeak,&["damage_scale"])}
    else if text.contains("每有一个敌人"){(Kind::EnemyCount,&["atk","max_valid_stack_cnt"])}
    else if text.contains("技能未开启时，周围四格"){(Kind::IdleDefense,&["def","taunt_level"])}
    else if text.contains("存在处于凋亡损伤爆发期间"){(Kind::BurstAttack,&["atk"])}
    else if text.contains("灼燃损伤爆发开始时"){(Kind::BurstDamage,&["ep_damage_scale"])}
    else if text.contains("触发麻痹时立即"){(Kind::PalsyDamage,&["atk_scale"])}
    else if text.contains("拥有抵抗的友方单位每秒"){(Kind::ResistRegen,&["atk_to_hp_recovery_ratio"])}
    else if text.contains("远程干员最大生命值"){(Kind::RangedHp,&["max_hp"])}
    else if text.contains("元素损伤累计超过一半"){(Kind::ElementGuardHalf,&["ep_damage_resistance"])}
    else if text.contains("飞行的友方单位"){(Kind::FlyingGuard,&["damage_resistance","block_cnt"])}
    else if text.contains("几率抵挡物理和法术伤害"){(Kind::Evade,&["moeshd_t_1[self].prob","moeshd_t_1[aura].prob"])}
    else if text.contains("自己身后的如果是"){(Kind::BehindDefense,&["def"])}
    else if text.contains("高台干员获得")&&text.contains("物理闪避"){(Kind::PhysicalEvade,&["prob"])}
    else if text.contains("敌人生命少于")&&text.contains("脆弱"){(Kind::LowWeak,&["hp_ratio","damage_scale"])}
    else if text.contains("非精英和领袖敌人"){(Kind::NormalWeak,&["damage_scale"])}
    else if text.contains("装备技能1时"){(Kind::SkillStats,&["atk","def"])}
    else if text.contains("治疗")&&text.contains("成员时使Fever+"){(Kind::TagAttack,&["normal_cnt","atk_scale"])}
    else if text.contains("友军生命少于"){(Kind::LowGuard,&["hp_ratio","damage_resistance"])}
    else if text.contains("友军生命大于"){(Kind::HighGuard,&["hp_ratio","damage_resistance"])}
    else if text.contains("当前生命比例小于等于自身"){(Kind::RelativeGuard,&["damage_resistance"])}
    else if text.contains("侵蚀损伤爆发时攻击速度"){(Kind::BurstSpeed,&["attack_speed","max_stack_cnt"])}
    else if text.contains("至少有2名其他干员"){(Kind::AllyCount,&["cnt","atk"])}
    else if text.contains("被晕眩时受到的物理伤害"){(Kind::StunWeak,&["damage_scale"])}
    else if text.contains("命中率")&&bb.contains_key("damage_hitrate_physical"){(Kind::HitRate,&["damage_hitrate_physical","damage_hitrate_magical"])}
    else if text.contains("倒下时获得")||text.contains("友方干员被击倒时获得"){(Kind::DeathSp,&["sp"])}
    else if text.contains("相邻四格的【术师】"){(Kind::CasterAttack,&["atk"])}
    else if text.contains("每当自身攻击范围内敌人凋亡损伤爆发"){(Kind::BurstAttack,&["atk","max_stack_cnt"])}
    else if text.contains("范围内寒冷的敌人"){(Kind::ColdWeak,&["cold","damage_scale_cold","damage_scale_freeze"])}
    else if text.contains("被停顿的敌人"){(Kind::SlowWeak,&["damage_scale"])}
    else if text.contains("相邻的干员攻击速度"){(Kind::AdjacentSpeed,&["attack_speed","acsupo_t_1[ally].attack_speed"])}
    else if text.contains("脆弱效果提升至")&&bb.contains_key("halo2_t_1[weak].interval"){(Kind::TimedWeak,&["halo2_t_1[weak].damage_scale","halo2_t_1[weak].interval","halo2_t_1[weak].damage_scale_max"])}
    else if text.contains("自身或海嗣攻击范围内"){(Kind::SeaAttack,&["skadi2_t_2[atk][1].atk","skadi2_t_2[atk][2].atk"])}
    else if text.contains("生命越低该效果越强"){(Kind::HpGuard,&["damage_resistance_base","resistance_scale","hp_ratio","min_hp_ratio"])}
    else if text.contains("生命低于")&&text.contains("每秒恢复相当于"){(Kind::LowRegen,&["hp_ratio","atk_to_hp_recovery_ratio"])}
    else if text.contains("受到的凋亡损伤提高"){(Kind::ElementWeak,&["ep_damage_scale"])}
    else if text.contains("全场处于神经损伤爆发"){(Kind::GlobalNeural,&["attack_speed","value"])}
    else if text.contains("隐匿效果失效")&&!text.contains("影哨"){(Kind::Reveal,&[])}
    else if text.contains("生命上限+")&&text.contains("元素损伤降低"){(Kind::MaxHpElement,&["max_hp","ep_damage_resistance"])}
    else if text.contains("进入自身攻击范围时立刻获得1层护盾"){(Kind::EntryRegen,&["buff_duration","hp_recovery_per_sec","rhodes_bonus"])}
    else if text.contains("自身与身后一格的友军"){(Kind::BehindGuard,&["damage_resistance"])}
    else if text.contains("该效果提升至2倍"){(Kind::EliteDouble,&["damage_resistance_pm","damage_scale_m","super_scale"])}
    else if text.contains("每个友方单位使")&&text.contains("物理伤害减少"){(Kind::PhysicalGuardCount,&["damage_resistance","atk"])}
    else{return None;};
    if keys.iter().any(|k|!bb.contains_key(*k)){return None;}
    if kind==Kind::Servant&&text.contains("阻挡数")&&!bb.contains_key("block_cnt"){return None;}
    let range_id=c["rangeId"].as_str().filter(|s|!s.is_empty()).map(str::to_owned)
        .or_else(||o.comps.iter().find(|x|x.class=="ConstBoxRange").and_then(|x|x.opts.get("_rangeId")).and_then(Value::as_str).map(str::to_owned));
    let tag=o.comps.iter().flat_map(|x|x.buffs.values().flatten()).flat_map(|b|b.bb.iter()).find_map(|(k,_,s)|(k=="tag").then(||s.clone()).flatten())
        .or_else(||o.comps.iter().flat_map(|x|x.opts.get("_tags").and_then(Value::as_array).into_iter().flatten()).find_map(|x|x.as_str().map(str::to_owned))).unwrap_or_default();
    Some(Plan{kind,bb:bb.into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect(),range_id,grids:None,tag,skill_index:0,text,groups:BTreeMap::new(),fever:None,source:o.comps.first()?.path.split('/').next()?.into(),candidate:c.clone(),token_id:None,token_bb:BTreeMap::new(),summon:None})
}
pub fn bind(p:&mut Plan,data:&crate::data::GameData,skill_index:usize)->Result<(),String>{
    p.skill_index=skill_index;
    crate::equipment_native_helpers::validate_aura(p)?;
    if matches!(p.kind,Kind::TagAttack|Kind::Composed){
        let raw=data.read_table("excel/gamedata_const.json")?;
        let f=&raw["feverGameData"];p.fever=Some((Fp::from_data(f["feverNeed"].as_f64().ok_or("Fever threshold missing")?),Fp::from_data(f["feverDuration"].as_f64().ok_or("Fever duration missing")?)));
    }
    let tags:&[&str]=match p.kind{Kind::SeaAttack=>&["abyssal"],Kind::TagAttack|Kind::Composed=>&["mujica"],Kind::Wanted=>&["laterano"],Kind::LowRegen=>&["rhine"],Kind::EntryRegen=>&["rhodes"],_=>&[]};
    for (id,c) in data.character_table.as_object().into_iter().flatten(){
        for key in ["groupId","teamId","nationId"]{if let Some(tag)=c[key].as_str().filter(|t|tags.contains(t)){p.groups.entry(tag.into()).or_default().insert(id.clone());}}
    }
    if let Some(id)=&p.range_id {p.grids=Some(data.range_grids(id).ok_or_else(||format!("AuraAbility range {id} missing"))?);}
    if matches!(p.kind,Kind::ShieldSp|Kind::Typewriter|Kind::Recycle|Kind::DeathSummon|Kind::Servant){
        // IDs here only resolve the authored companion asset; behaviour is selected above by prose.
        let ch=&data.character_table[&p.source];
        p.token_id=ch["skills"][skill_index]["overrideTokenKey"].as_str().filter(|s|!s.is_empty()).map(str::to_owned)
            .or_else(||p.candidate["tokenKey"].as_str().map(str::to_owned))
            .or_else(||ch["displayTokenDict"].as_object().filter(|d|d.len()==1).and_then(|d|d.keys().next()).cloned());
        let token=p.token_id.as_deref().ok_or("AuraAbility companion data link missing")?;
        if data.character_table[token].is_null(){return Err(format!("AuraAbility companion {token} missing"));}
        if p.kind==Kind::Typewriter{
            let phase=p.candidate["unlockCondition"]["phase"].as_i64().ok_or("talent phase missing")?;
            let pot=p.candidate["requiredPotentialRank"].as_i64().ok_or("talent potential missing")?;
            let c=crate::optalent::active_candidate(&data.character_table[token]["talents"][1],phase,1,pot).ok_or("typewriter talent operands missing")?;
            p.token_bb=blackboard(&c["blackboard"]).into_iter().map(|(k,v)|(k,Fp::from_data(v))).collect();
            for k in ["duration","bgsnow_token[def_down]_1.def","bgsnow_token[def_down]_2.def"]{if !p.token_bb.contains_key(k){return Err(format!("typewriter {k} missing"));}}
        }
        let mut s=crate::crowd_summons::Plan{kind:if p.kind==Kind::Recycle{crate::crowd_summons::Kind::Equipment}else{crate::crowd_summons::Kind::Basic},dtype:if matches!(p.kind,Kind::DeathSummon|Kind::Servant){crate::data::DamageType::Magical}else{crate::data::DamageType::Physical},..Default::default()};
        if p.kind==Kind::Servant{
            s.kind=crate::crowd_summons::Kind::Necras;
            // Handbook specifies these four upgraded stats; no RES, healing or range upgrade.
            s.necras_basic=Some(crate::crowd_summons::NecrasUpgrade{atk:p.v("atk"),def:p.v("def"),max_hp:p.v("max_hp"),block:if p.text.contains("阻挡数"){p.v("block_cnt")}else{Fp::ZERO},res:Fp::ZERO,range:Fp::ZERO,heal:Fp::ZERO,max:1,repeat:1,max_tokens:p.v("max_token_cnt").floor_int() as u32});
        }
        p.summon=Some(std::sync::Arc::new(s));
    }
    Ok(())
}

#[cfg(all(test, feature = "repo-tests"))] mod tests {
    #[test] fn incomplete_clause_is_not_accepted(){
        let o=crate::opcomp::TalentObjs{comps:vec![crate::prefab::Comp{class:"AuraAbility".into(),..Default::default()}],..Default::default()};
        assert!(super::compile(&serde_json::json!({"description":"攻击范围内的友军生命少于40%时，使其获得20%的庇护","blackboard":[{"key":"hp_ratio","value":0.4}]}),&o).is_none());
        assert!(super::compile(&serde_json::json!({"description":"未知机制","blackboard":[]}),&o).is_none());
    }
}
