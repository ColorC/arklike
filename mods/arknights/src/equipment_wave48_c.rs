//! [STUB EquipmentData/PassiveBuffAbility/GlobalAuraAbility]
//! Selected module prose and blackboards reuse ordinary consumers. Resource
//! replacement never restores the old operands: the selected candidate is
//! passed intact to the literal family compiler.
use crate::{equipment_talent_hosts::{Kind as Host,Plan},fp::Fp,opcomp::Route,skill::{blackboard,render}};
use serde_json::Value;

#[derive(Clone,Debug)]
pub enum Trait{CrowdSpeed{count:usize,speed:Fp}}
pub fn trait_plan(c:&Value)->Option<crate::equipment_trait_hosts::Plan>{
    let b=blackboard(&c["blackboard"]);if b.values().any(|v|!v.is_finite()){return None;}
    if b.len()==1&&b.contains_key("atk_scale") {
        let full=render(c["overrideDescripton"].as_str().unwrap_or(""),&b).0;
        let ch=serde_json::json!({"description":full,"trait":{"candidates":[c]}});
        if crate::trait_summon::compile(&ch,2,i64::MAX,i64::MAX).is_some_and(|p|p.kind==crate::trait_summon::Kind::Soul&&p.reinforcement_scale==Fp::from_data(b["atk_scale"])){
            // [STUB NecromancerTrait] The ordinary Soul selector and ATK
            // consumer own this complete carrier, including its selected BB.
            return Some(crate::equipment_trait_hosts::Plan::default());
        }
    }
    let text=render(c["additionalDescription"].as_str()?,&b).0;
    let tail=text.strip_prefix("攻击范围内存在")?;
    let(count,tail)=tail.split_once("名及以上敌人时攻击速度+")?;let count=count.parse::<usize>().ok()?;
    let speed=tail.parse::<f64>().ok()?;
    if count==0||b.get("attack_speed")!=Some(&speed)||!b.keys().all(|k|matches!(k.as_str(),"atk_scale"|"attack_speed")){return None;}
    Some(crate::equipment_trait_hosts::Plan{effects:vec![crate::equipment_trait_hosts::Effect::Wave48C(Trait::CrowdSpeed{count,speed:Fp::from_data(speed)})],..Default::default()})
}

#[derive(Clone,Debug,PartialEq,Eq)]
pub enum Token {
    SharedNearbyDeath { attack:Fp,duration:Fp },
    UnlimitedLifetime,
    QuietBarrier { interval:Fp,cooldown:Fp,each:Fp,cap:Fp },
}
pub fn token(c:&Value,prose:&str,is_token:bool,target:&str)->Option<Vec<crate::equipment_token_hosts::Effect>>{
    if !is_token||!prose.contains("结构性原理"){return None;}
    let b=blackboard(&c["blackboard"]);
    if b.values().any(|v|!v.is_finite()){return None;}
    let k=if target=="TALENT_DATA_ONLY"&&b.len()==1&&b.get("skill@duration")==Some(&-1.0)&&prose.contains("持续时间无限"){
        Token::UnlimitedLifetime
    }else if target=="TALENT"&&b.len()==4&&["interval","cooldown","hp_ratio","hp_ratio_max"].iter().all(|k|b.contains_key(*k))&&prose.contains("未受到伤害后每秒获得")&&prose.contains("屏障"){
        if b["interval"]<=0.0||b["cooldown"]<0.0||b["hp_ratio"]<=0.0||b["hp_ratio_max"]<b["hp_ratio"]{return None;}
        Token::QuietBarrier{interval:Fp::from_data(b["interval"]),cooldown:Fp::from_data(b["cooldown"]),each:Fp::from_data(b["hp_ratio"]),cap:Fp::from_data(b["hp_ratio_max"])}
    }else{return None;};
    Some(vec![crate::equipment_token_hosts::Effect::Wave48C(k)])
}

/// [STUB OnUnitDied/TokenHost] The paired token resource relays deaths
/// into the same ordinary owner listener. Its exact selected operands must
/// agree with that listener; no native binding is silently ignored.
pub fn shared_death_token(part:&Value,c:&Value,phase:&Value,sc:&crate::snapshot::SquadChar)->Option<Result<Vec<crate::equipment_token_hosts::Effect>,String>>{
    if part["isToken"]!=true||part["target"]!="TALENT"{return None;}
    let b=blackboard(&c["blackboard"]);
    let prose=crate::equipment_token_hosts::phase_text(phase,sc);
    if b.len()!=2||!b.contains_key("atk")||!b.contains_key("atk_duration")||!prose.contains("自身和召唤物攻击范围内敌人被击倒时"){return None;}
    Some((||{
        if b.values().any(|v|!v.is_finite())||b["atk"]<0.0||b["atk_duration"]<=0.0{return Err("shared death listener operand invalid".into());}
        let attack=Fp::from_data(b["atk"]);let duration=Fp::from_data(b["atk_duration"]);
        let mut owners=Vec::new();
        for p in phase["parts"].as_array().ok_or("shared death listener phase parts missing")? {
            if p["isToken"]!=false||p["target"]!="TALENT"{continue;}
            let Some(raw)=crate::optalent::active_candidate(&p["addOrOverrideTalentDataBundle"],sc.evolve_phase as i64,sc.level,sc.potential_rank)else{continue;};
            let mut raw=raw.clone();raw["$equipmentPhaseText"]=serde_json::json!(prose);
            if let Some(Plan{kind:Host::Wave48C(Kind::NearbyDeathAttack{attack:a,duration:d}),..})=talent(&raw){owners.push((a,d));}
        }
        if owners!=vec![(attack,duration)]{return Err("shared token death listener has no unique matching ordinary owner consumer".into());}
        Ok(vec![crate::equipment_token_hosts::Effect::Wave48C(Token::SharedNearbyDeath{attack,duration})])
    })())
}

#[derive(Clone,Debug)]
pub enum Kind {
    DeviceNetwork,
    SubstituteHp { value:Fp },
    ReconstructChain { extra:usize },
    FirstTokenDiscount { amount:i64 },
    InitialLiberator { attack:Fp },
    NearbySpeciesPen { ratio:Fp },
    DelayedAmmo { delay:Fp,attack:Fp,own:u32,other:u32 },
    ElementStacks { attack:Fp,cap:u32,threshold:u32,speed:Fp },
    Steal { attack:Fp,attack_cap:Fp,defense:Fp,defense_cap:Fp },
    NearbyDeathAttack { attack:Fp,duration:Fp },
    TokenBlockedAttack { scale:Fp },
}
pub fn talent(c:&Value)->Option<Plan>{
    if !c["$equipmentPhaseText"].is_string(){return None;}
    let b=blackboard(&c["blackboard"]);
    if b.values().any(|v|!v.is_finite()){return None;}
    let text=render(c["description"].as_str().unwrap_or(""),&b).0;
    let phase=c["$equipmentPhaseText"].as_str().unwrap_or("");
    let v=|k:&str|b.get(k).copied().map(Fp::from_data);
    let (kind,tag)=if b.is_empty()&&c["$equipmentResource"].is_string()&&phase.contains("装置可与攻击范围内其他装置共同提供效果"){
        (Kind::DeviceNetwork,"")
    }else if c["$equipmentSupplement"]=="substitute_hp" {
        (Kind::SubstituteHp{value:v("max_hp")?},"")
    }else if c["$equipmentSupplement"]=="reconstruct_chain" {
        (Kind::ReconstructChain{extra:b.get("extra")?.round() as usize},"")
    }else if b.len()==1&&b.contains_key("value")&&phase.contains("首个装置部署费用减少")&&b["value"]<0.0&&b["value"].fract()==0.0{
        (Kind::FirstTokenDiscount{amount:b["value"] as i64},"")
    }else if b.len()==1&&b.contains_key("init_atk")&&text.contains("部署后获得")&&text.contains("加成"){
        // [STUB ModifyBlackboardFromTrait] Keep a proven existing family at
        // its ordinary deployment hook; this fallback only adds absent hosts.
        if crate::equipment_runtime::objects(c).is_some_and(|o|matches!(crate::equipment_family_hosts::compile(c,o),Some(Ok(crate::equipment_family_hosts::Plan{kind:crate::equipment_family_hosts::Kind::InitialLiberator{..},..})))){return None;}
        (Kind::InitialLiberator{attack:v("init_atk")?},"")
    }else if text.contains("周围四格有敌人倒下后")&&text.contains("所有同名敌人")&&b.keys().all(|k|k=="def_penetrate"){
        // [STUB laios_e_t_10] The separate listener's board is empty; its
        // literal 50% remains in the authored selected prose.
        let ratio=v("def_penetrate").or_else(||text.split_once("无视其")?.1.split_once('%')?.0.parse::<f64>().ok().map(|n|Fp::from_data(n/100.0)))?;
        (Kind::NearbySpeciesPen{ratio},"")
    }else if text.contains("在场")&&text.contains("秒后")&&text.contains("其他拉特兰干员弹药类技能弹药上限"){
        (Kind::DelayedAmmo{delay:v("interval")?,attack:v("atk")?,own:b.get("add_count")?.round() as u32,other:b.get("ex_add_count")?.round() as u32},"laterano")
    }else if text.starts_with("全场有敌人")&&text.contains("凋亡损伤")&&text.contains("叠至")&&b.contains_key("stack_cnt_check"){
        (Kind::ElementStacks{attack:v("atk")?,cap:b.get("max_stack_cnt")?.round() as u32,threshold:b.get("stack_cnt_check")?.round() as u32,speed:v("attack_speed")?},"")
    }else if text.contains("偷取")&&text.contains("周围8格")&&text.contains("触发2次"){
        (Kind::Steal{attack:v("attack@steal_atk")?,attack_cap:v("attack@steal_atk_max")?,defense:v("attack@steal_def")?,defense_cap:v("attack@steal_def_max")?},"")
    }else if b.len()==2&&b.contains_key("atk_duration")&&b.contains_key("atk")&&phase.contains("攻击范围内敌人被击倒时在"){
        (Kind::NearbyDeathAttack{attack:v("atk")?,duration:v("atk_duration")?},"")
    }else if b.len()==1&&b.contains_key("atk_scale")&&phase.contains("攻击被自身或召唤物阻挡的敌人时攻击力提升至"){
        (Kind::TokenBlockedAttack{scale:v("atk_scale")?},"")
    }else{return None;};
    Some(Plan{kind:Host::Wave48C(kind),profession:String::new(),tag:tag.into(),members:Default::default(),skill_index:0,heal_received:Fp::ONE,range_override:None})
}

/// [STUB TalentData] A data-only upgrade keeps the authored native family;
/// a replacement with the same complete literal clause can reuse that family
/// with the selected operands. No resource objects or old blackboards execute.
pub fn route(c:&Value,id:&str)->Option<Route>{
    if !c["$equipmentPhaseText"].is_string(){return None;}
    let text=render(c["description"].as_str()?,&blackboard(&c["blackboard"])).0;
    let literal=text.contains("每击倒过一种敌人")||text.contains("治疗处于异常状态")
        ||text.contains("攻击敌人时攻击力提升至")&&text.contains("受到的伤害减少")
        ||text.contains("累计造成")&&text.contains("次物理伤害后")
        ||text.contains("转化为一半的")&&text.contains("凋亡损伤")
        ||text.contains("治疗会为目标干员附加")&&text.contains("屏障")
        ||text.contains("受到的元素损伤-")
        ||text.contains("每次受到法术攻击时对目标造成")
        ||text.contains("场上存在")&&text.contains("另外至少一名")
        ||text.contains("技能期间每击倒1名敌人")&&text.contains("技能结束时获得");
    if !literal{return None;}
    let key=c["prefabKey"].as_str()?;
    let objects=crate::opcomp::data().ops.get(id)?.get(key)?;
    if let Some(p)=crate::talent_small_c::compile(c,Some(objects)){return Some(Route::SmallCText(p));}
    if let Some(p)=crate::talent_small_a::compile(c,Some(objects)){return Some(Route::SmallAText(p));}
    if let Some(p)=crate::talent_small_b::compile(c,objects){return Some(Route::SmallBText(p));}
    if let Some(p)=crate::talent_passive_buff::compile(c,objects){return Some(Route::PassiveText(p));}
    None
}

/// [STUB ModifyCharacterAbilityBlackboard] A carrier that only upgrades
/// the normal healing trait is consumed by that trait's ordinary heal/jump
/// producer. Validate the projected consumer before reserving the carrier.
pub fn project_traits(ch:&mut Value,phase:&Value,sc:&crate::snapshot::SquadChar)->Result<(),String>{
    let mut supplements=Vec::new();
    let trait_candidate=crate::optalent::active_candidate(&ch["trait"],sc.evolve_phase as i64,sc.level,sc.potential_rank);
    let trait_board=trait_candidate.map(|c|blackboard(&c["blackboard"])).unwrap_or_default();
    for talent in ch["talents"].as_array().into_iter().flatten(){
        let Some(c)=crate::optalent::active_candidate(talent,sc.evolve_phase as i64,sc.level,sc.potential_rank)else{continue;};
        let b=blackboard(&c["blackboard"]);let text=render(c["description"].as_str().unwrap_or(""),&b).0;
        if text.contains("转化为一半的")&&text.contains("替身")&&trait_board.contains_key("max_hp"){
            supplements.push(("substitute_hp",serde_json::json!([{"key":"max_hp","value":trait_board["max_hp"]}])));
        }
        if text.contains("重构体")&&text.contains("下次跳跃也不衰减"){
            let extra=b.get("attack@chain.extra_cnt").copied().filter(|n|n.is_finite()&&*n>=1.0&&n.fract()==0.0).ok_or("module reconstruction extra jump missing")?;
            supplements.push(("reconstruct_chain",serde_json::json!([{"key":"extra","value":extra}])));
        }
    }
    if !supplements.is_empty(){
        let prose=crate::equipment_token_hosts::phase_text(phase,sc);
        let talents=ch["talents"].as_array_mut().ok_or("module supplemental talent array missing")?;
        for(kind,blackboard)in supplements{talents.push(serde_json::json!({"candidates":[{"description":prose,"$equipmentPhaseText":prose,"$equipmentSupplement":kind,"blackboard":blackboard,"unlockCondition":{"phase":sc.evolve_phase,"level":sc.level},"requiredPotentialRank":sc.potential_rank,"prefabKey":"module_literal_supplement"}]}));}
    }
    // [STUB CombatSplit/CheckEnemyCount] This empty carrier changes the
    // ordinary split policy already represented by skill_unscaled; the
    // trait's count clause is independently compiled and consumed below.
    if skill_unscaled(ch,sc)&&phase["parts"].as_array().into_iter().flatten().filter_map(|p|crate::optalent::active_candidate(&p["overrideTraitDataBundle"],sc.evolve_phase as i64,sc.level,sc.potential_rank)).any(|c|trait_plan(c).is_some()){
        for t in ch["talents"].as_array_mut().into_iter().flatten(){for c in t["candidates"].as_array_mut().into_iter().flatten(){if c["$equipmentResource"].is_string()&&blackboard(&c["blackboard"]).is_empty(){c["$equipmentLiteralPartHandled"]=serde_json::json!(true);}}}
    }
    let mut board=None;
    let mut description=None;
    for part in phase["parts"].as_array().into_iter().flatten().filter(|p|p["isToken"]==false){
        if part["target"]=="DISPLAY"||part["target"]=="TRAIT_DATA_ONLY" {
            if let Some(c)=crate::optalent::active_candidate(&part["overrideTraitDataBundle"],sc.evolve_phase as i64,sc.level,sc.potential_rank){
                let b=blackboard(&c["blackboard"]);
                let raw=c["overrideDescripton"].as_str().or_else(||c["additionalDescription"].as_str()).unwrap_or("");
                let text=render(raw,&b).0;
                if text.starts_with("恢复友方单位生命，且会在")&&text.contains("每次跳跃治疗量降低"){
                    description=Some(text);
                }
            }
        }
        if part["target"]!="TALENT"{continue;}
        if let Some(c)=crate::optalent::active_candidate(&part["addOrOverrideTalentDataBundle"],sc.evolve_phase as i64,sc.level,sc.potential_rank){
            let b=blackboard(&c["blackboard"]);
            if b.len()==2&&b.contains_key("attack@chain.max_target")&&b.contains_key("attack@chain.atk_scale")
                ||b.len()==1&&b.contains_key("ep_heal_ratio"){
                if b.values().any(|v|!v.is_finite()){return Err("module healing trait operand invalid".into());}
                board=Some(c["blackboard"].clone());
            }
        }
    }
    let Some(board)=board else{return Ok(());};
    let b=blackboard(&board);
    if b.contains_key("attack@chain.max_target")&&description.is_none(){return Err("module chain healing trait prose missing".into());}
    let mut out=ch.clone();
    if let Some(text)=description {out["description"]=serde_json::json!(text);}
    if b.contains_key("ep_heal_ratio")&&!crate::optalent::trait_text(&out).contains("元素损伤"){return Err("module element-heal carrier lacks its healing trait".into());}
    let mut selected=crate::optalent::active_candidate(&out["trait"],sc.evolve_phase as i64,sc.level,sc.potential_rank).cloned().unwrap_or_else(||serde_json::json!({"unlockCondition":{"phase":0,"level":1},"requiredPotentialRank":0}));
    let mut merged=blackboard(&selected["blackboard"]);merged.extend(b.clone());
    selected["blackboard"]=serde_json::json!(merged.into_iter().map(|(key,value)|serde_json::json!({"key":key,"value":value})).collect::<Vec<_>>());
    out["trait"]=serde_json::json!({"candidates":[selected]});
    let consumer=crate::trait_support::compile(&out,sc.evolve_phase as i64,sc.level,sc.potential_rank).ok_or("module healing trait ordinary consumer refused")?;
    if b.contains_key("ep_heal_ratio") {
        if consumer.kind!=crate::trait_support::Kind::ElementHeal||consumer.value!=Fp::from_data(b["ep_heal_ratio"]){return Err("module element heal projection differs".into());}
    }else if consumer.kind!=crate::trait_support::Kind::Chain||consumer.targets!=b["attack@chain.max_target"] as usize||consumer.value!=Fp::from_data(b["attack@chain.atk_scale"]){return Err("module chain healing projection differs".into());}
    for talent in out["talents"].as_array_mut().into_iter().flatten(){
        for candidate in talent["candidates"].as_array_mut().into_iter().flatten(){
            if candidate["$equipmentResource"].is_string()&&blackboard(&candidate["blackboard"])==b{candidate["$equipmentLiteralPartHandled"]=serde_json::json!(true);}
        }
    }
    *ch=out;Ok(())
}

/// [STUB CombatSplit] The selected full talent explicitly removes its
/// ordinary ranged penalty during skills; the normal split/trait host owns it.
pub fn skill_unscaled(ch:&Value,sc:&crate::snapshot::SquadChar)->bool{
    ch["talents"].as_array().into_iter().flatten().filter_map(|t|crate::optalent::active_candidate(t,sc.evolve_phase as i64,sc.level,sc.potential_rank)).any(|c|c["$equipmentPhaseText"].is_string()&&c["description"].as_str().is_some_and(|s|s.contains("技能期间远程攻击不再降低攻击力")))
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    // TEXT atk_scale "可攻击到自身召唤物阻挡的敌人且攻击力提升至115%"
    #[test]
    fn soul_trait_carrier_requires_the_complete_ordinary_consumer(){
        let c=serde_json::json!({"overrideDescripton":"攻击造成法术伤害，可以通过击倒敌人生成召唤物，可攻击到自身召唤物阻挡的敌人且攻击力提升至115%","blackboard":[{"key":"atk_scale","value":1.15}],"unlockCondition":{"phase":2,"level":60},"requiredPotentialRank":0});
        assert!(trait_plan(&c).is_some());
        let ch=serde_json::json!({"description":c["overrideDescripton"],"trait":{"candidates":[c.clone()]}});
        let p=crate::trait_summon::compile(&ch,2,90,0).unwrap();assert_eq!(p.kind,crate::trait_summon::Kind::Soul);assert_eq!(p.reinforcement_scale,Fp::from_data(1.15));
        let mut missing=c;missing["blackboard"]=serde_json::json!([]);assert!(trait_plan(&missing).is_none());
    }
    // TEXT existing init_atk carrier retains its proven deployment consumer.
    #[test]
    fn existing_initial_liberator_keeps_its_family_deploy_host(){
        let c=serde_json::json!({"$equipmentPhaseText":"部署后获得+100%加成","$equipmentResource":"leizi2_equip_1_1_p1","description":"部署后获得+100%加成","blackboard":[{"key":"init_atk","value":1.0}]});
        let objects=crate::equipment_runtime::objects(&c).unwrap();
        assert!(matches!(crate::equipment_family_hosts::compile(&c,objects),Some(Ok(crate::equipment_family_hosts::Plan{kind:crate::equipment_family_hosts::Kind::InitialLiberator{..},..}))));
        assert!(talent(&c).is_none());
        let mut fallback=c;fallback.as_object_mut().unwrap().remove("$equipmentResource");
        assert!(matches!(talent(&fallback).unwrap().kind,Host::Wave48C(Kind::InitialLiberator{attack}) if attack==Fp::ONE));
    }
    #[test]
    fn shared_token_death_listener_requires_matching_owner_operands(){
        let raw=serde_json::json!({"description":"自身和召唤物攻击范围内敌人被击倒时在10秒内自身攻击力+25%","blackboard":[{"key":"atk_duration","value":10},{"key":"atk","value":0.25}]});
        let part=serde_json::json!({"isToken":true,"target":"TALENT"});
        let phase=serde_json::json!({"parts":[{"isToken":false,"target":"TALENT","addOrOverrideTalentDataBundle":{"candidates":[raw.clone()]}}]});
        let sc:crate::snapshot::SquadChar=serde_json::from_value(serde_json::json!({"charId":"owner","evolvePhase":2,"level":90,"skillIndex":0,"potentialRank":0})).unwrap();
        assert!(matches!(shared_death_token(&part,&raw,&phase,&sc),Some(Ok(e)) if matches!(&e[0],crate::equipment_token_hosts::Effect::Wave48C(Token::SharedNearbyDeath{attack,duration}) if *attack==Fp::from_ratio(1,4)&&*duration==Fp::from_int(10))));
        let mut wrong=raw;wrong["blackboard"][1]["value"]=serde_json::json!(0.3);
        assert!(matches!(shared_death_token(&part,&wrong,&phase,&sc),Some(Err(_))));
    }
    #[test]
    fn level_two_minimum_legal_config_uses_the_ordinary_loader(){
        let data=crate::data::GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap();
        let sc:crate::snapshot::SquadChar=serde_json::from_value(serde_json::json!({"charId":"char_450_necras","evolvePhase":2,"level":60,"potentialRank":0,"skillIndex":0,"mainSkillLvl":1,"currentEquip":"{\"key\":\"uniequip_002_necras\",\"level\":2}"})).unwrap();
        let t=data.operator_with_equipment_context(&sc,&[],Some(&serde_json::json!({"tags":[]})),Some("roguelike")).unwrap();
        assert!(t.refusals.is_empty(),"{:?}",t.refusals);assert!(t.talent_text_diffs.is_empty(),"{:?}",t.talent_text_diffs);
    }
    #[test]
    fn nearby_death_requires_selected_operands(){
        let c=serde_json::json!({"$equipmentPhaseText":"周围四格有敌人倒下后，攻击所有同名敌人时无视其50%防御力","description":"周围四格有敌人倒下后，攻击所有同名敌人时无视其50%防御力","blackboard":[{"key":"def_penetrate","value":0.5}]});
        assert!(matches!(talent(&c).unwrap().kind,Host::Wave48C(Kind::NearbySpeciesPen{ratio}) if ratio==Fp::from_data(0.5)));
        let mut missing=c;missing["blackboard"]=serde_json::json!([]);missing["description"]=serde_json::json!("周围四格有敌人倒下后，攻击所有同名敌人时无视其防御力");assert!(talent(&missing).is_none());
    }
}
