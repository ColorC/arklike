//! [STUB RangeSelector] Literal range and target contracts shared by ordinary
//! skill, trigger and attached-ability consumers. Asset values stay on plans.

pub(crate) fn owns(p:&crate::prefab::EnemyPrefab,path:&str)->bool {
    p.comps.iter().any(|c| (c.path==path || c.path.starts_with(&format!("{path}/")))
        && (matches!(c.class.as_str(),"PhysicsRange"|"GlobalRange"|"RandomSelector"|"AdvancedSelectorWithNoVisionBehind"|"AdvancedSelectorWithExCludeWhenSucceeded")
            || c.opt_i64("_sortByTauntAtLast")!=0))
}

#[derive(Clone,Debug,Default,PartialEq)]
pub struct TargetRules {
    pub buildable:Option<i64>,
    pub shelter:Option<(String,String,bool,[crate::fp::Fp;4])>,
    pub no_vision_behind:bool,
    pub taunt_last:bool,
    pub append_owner:bool,
    pub range:Option<RangeRule>,
    pub stack:Option<StackRule>,
}

#[derive(Clone,Debug,PartialEq)]
pub enum RangeRule {
    Circle {collider:crate::fp::Fp,scale:Option<crate::fp::Fp>,scale_from_owner:bool},
    ModeAttackCircle { prefab_radius: crate::fp::Fp },
    ShelterCross {condition:String,skip:bool},
    ScaledCircle {collider:crate::fp::Fp,factor:crate::fp::Fp},
    Cross {max_dist:crate::fp::Fp,direct:bool,direction:bool},
    Infinite {horizontal:bool,size:crate::fp::Fp,offset:crate::fp::Fp},
}
#[derive(Clone,Debug,PartialEq)]
pub struct StackRule {pub key:String,pub count:i64,pub compare:i64,pub source:bool,pub allow_missing:bool,pub minimum:bool}

pub(crate) fn rules(c:&crate::prefab::Comp)->TargetRules {
    TargetRules {no_vision_behind:c.class=="AdvancedSelectorWithNoVisionBehind",
        taunt_last:c.opt_i64("_sortByTauntAtLast")!=0,
        append_owner:c.class=="RandomSelector"&&c.opt_i64("_alwaysAppendSelf")!=0,..Default::default()}
}

pub(crate) fn extend_rules(p:&crate::prefab::EnemyPrefab,c:&crate::prefab::Comp,bb:&dyn Fn(&str)->Option<f64>,rules:&mut TargetRules)->Result<(),String> {
    use crate::fp::Fp;
    if c.class=="AdvancedSelectorWithBuildableType" {
        // [STUB ] The actual root Tile.buildableType must equal
        // the asset enum. Character profession/deploy preference is unrelated.
        rules.buildable=Some(c.opts.get("_buildableType").and_then(|v|v.as_i64()).filter(|v|(0..=3).contains(v)).ok_or("selector buildable type missing/invalid")?);
    }
    // [STUB CircleRange] A supplied range_radius scales even a non-extendable
    // collider. Without that optional board, its authored collider stays complete.
    if let Some(r)=p.circle_ranges.get(&c.path).filter(|r|r.extendable||r.scaleble&&bb("range_radius").is_some()) {
        if r.bb_range_id{return Err("dynamic circle rangeId source unsupported".into());}
        rules.range=Some(RangeRule::Circle {collider:Fp::from_data(r.radius.ok_or("dynamic circle collider radius missing")?),
            scale:bb("range_radius").map(Fp::from_data),scale_from_owner:r.scaleble});
    }
    if let Some(r)=p.circle_ranges.get(&c.path).filter(|r|r.scaleble) {
        if let Some(scale)=bb("range_scale") {
            if !scale.is_finite() || scale<0. {return Err("circle range_scale invalid".into());}
            rules.range=Some(RangeRule::ScaledCircle{collider:Fp::from_data(r.radius.ok_or("scaled circle radius missing")?),factor:Fp::from_data(scale)});
        }
    }
    let number=|c:&crate::prefab::Comp,key:&str|c.opts.get(key).and_then(|v|v.as_f64()).filter(|n|n.is_finite()).ok_or_else(||format!("{} {key} missing",c.class));
    if let Some(r)=p.at(&c.path).find(|r|r.class=="InfiniteLineRange") {
        if r.opt_i64("_extendable")!=0||r.opt_i64("_useBlackboardRangeId")!=0{return Err("InfiniteLineRange dynamic options unsupported".into());}
        let horizontal=r.opt_i64("_isHorizontalInfinite")!=0;
        if !horizontal&&r.opt_i64("_isVerticalInfinite")==0{return Err("InfiniteLineRange neither infinite axis supported".into());}
        let size=number(r,if horizontal{"_horizonSize"}else{"_verticalSize"})?;
        if size<0.{return Err("InfiniteLineRange negative width".into());}
        rules.range=Some(RangeRule::Infinite {horizontal,size:Fp::from_data(size),offset:Fp::from_data(number(r,if horizontal{"_horizonOffsetFront"}else{"_verticalOffsetFront"})?)});
    }
    if let Some(r)=p.at(&c.path).find(|r|r.class=="CrossTileRange") {
        rules.range=Some(RangeRule::ShelterCross{condition:r.opt_str("_conditionBuffKey").into(),skip:r.opt_i64("_skipAdvancedValidateWithCondition")!=0});
    }
    if c.class=="AdvancedSelectorWithTrapSheltr" {
        let mut offsets=[Fp::ZERO;4];
        for (i,key) in ["_offsetMinX","_offsetMaxX","_offsetMinY","_offsetMaxY"].iter().enumerate(){
            offsets[i]=Fp::from_raw(c.opts.get(*key).and_then(|v|v["_serializedValue"].as_i64()).ok_or_else(||format!("shelter selector {key} missing"))?);
        }
        rules.shelter=Some((c.opt_str("_sheltrBuffKey").into(),c.opt_str("_exposedBuffKey").into(),c.opt_i64("_checkOnTheSameLine")!=0,offsets));
    }
    if let Some(r)=p.at(&c.path).find(|r|r.class=="CrossTileRangeWithDist") {
        if r.opt_i64("_useBlackboardRangeId")!=0||!r.opt_str("_conditionBuffKey").is_empty(){return Err("CrossTileRangeWithDist conditional/rangeId branch unsupported".into());}
        rules.range=Some(RangeRule::Cross {max_dist:Fp::from_data(number(r,"_maxDist")?),direct:r.opt_i64("_checkDirectDist")!=0,direction:r.opt_i64("_checkDirection")!=0});
    }
    if c.class=="AdvancedSelectorWithBuffStackcount" {
        let compare=c.opts.get("_compareType").and_then(|v|v.as_i64()).filter(|v|(0..=5).contains(v)).ok_or("stack selector comparison missing/unsupported")?;
        rules.stack=Some(StackRule {key:c.opts.get("_buffKey").and_then(|v|v.as_str()).ok_or("stack selector Buff key missing")?.into(),
            count:c.opts.get("_buffStackcount").and_then(|v|v.as_i64()).ok_or("stack selector count missing")?,compare,
            source:c.opt_i64("_checkBuffSource")!=0,allow_missing:c.opt_i64("notCheckContainsBuff")!=0,minimum:c.opt_i64("_keepMinistAsCnt")!=0});
    }
    Ok(())
}

pub(crate) fn target_rules(pc:Option<&crate::selector_runtime::PostClass>)->Option<&TargetRules> {
    match pc? {
        crate::selector_runtime::PostClass::TargetRules{rules,..}=>Some(rules),
        crate::selector_runtime::PostClass::WithProfession{base,..}=>target_rules(base.as_deref()),
        _=>None,
    }
}

/// [STUB RandomSelector] "远程攻击" selects from the real eligible pool.
/// The unspecified random order uses the snapshot's battle RNG, without replacement.
pub(crate) fn normalize(c:&crate::prefab::Comp)->Result<crate::prefab::Comp,String> {
    let mut c=c.clone();
    if c.class=="RandomSelector" {
        let count=c.opts.get("_selectNum").and_then(|v|v.as_i64()).filter(|&n|n>=0).ok_or("RandomSelector _selectNum missing/invalid")?;
        c.opts.insert("_postFilter".into(),14.into());
        c.opts.insert("_limitTargetNum".into(),1.into());
        c.opts.insert("_maxNum".into(),count.into());
        c.opts.insert("_excludeOwner".into(),c.opt_i64("_excludeSelf").into());
    }
    Ok(c)
}

fn extra_assets()->&'static serde_json::Value {
    static ASSETS:std::sync::OnceLock<serde_json::Value>=std::sync::OnceLock::new();
    ASSETS.get_or_init(||serde_json::from_str(crate::rule_data_str!("enemy_target_range_selector_hosts_fields.json")).expect("target range assets"))
}

pub(crate) fn spawn_tokens()->&'static serde_json::Value {&extra_assets()["spawn_tokens"]}
pub(crate) fn spawn_ranges()->&'static serde_json::Value {&extra_assets()["spawn_ranges"]}
pub(crate) fn is_fixed_empty(path:&str)->bool {extra_assets()["fixed_empty_abilities"].get(path).is_some()}
pub(crate) fn fixed_empty_assets()->serde_json::Value {
    // The existing common-ability schema uses `class`, while the local
    // dependency records use the Python-safe class_ key.
    let mut value=extra_assets()["fixed_empty_abilities"].clone();
    fn rename(v:&mut serde_json::Value){match v{
        serde_json::Value::Object(m)=>{if let Some(class)=m.remove("class_"){m.insert("class".into(),class);}for v in m.values_mut(){rename(v);}},
        serde_json::Value::Array(a)=>for v in a{rename(v);},_=>{}
    }}
    rename(&mut value);value
}

/// [STUB EmptyAnimatedAbility] Literal no-target FIXED_TIME casts share the
/// ordinary CommonAnimated timer and during/end Buff callbacks. Empty main
/// animation means no logical attack signal; the three-part clips are visual.
pub(crate) fn fixed_empty_plan(path:&str,bb:&dyn Fn(&str)->Option<f64>)->Result<Option<crate::common_ability::Plan>,String>{
    let asset=&extra_assets()["fixed_empty_abilities"][path];if asset.is_null(){return Ok(None);}
    let f=&asset["fields"];
    for (key,value) in [("_timeMode",2),("_allowNoTarget",1),("_selectTargetSource",2),("_selectTargetTiming",0),("_waitForAttackEvent",0)] {
        if f[key].as_i64()!=Some(value){return Err(format!("fixed empty ability {key} unsupported/missing"));}
    }
    for key in ["_interuptIfTargetDead","_ignoreIfOwnerDead","_forceAsDmgOrHealAbility","_alwaysIncludeTarget","_onlyPlayEndAnimWhenIsLastAbility","_faceToDefault","_faceToFront","_faceToFirstCastTarget","_checkFaceToFirstCastTargetDownAttack","_forceFaceToDirection"] {
        if f[key].as_i64()!=Some(0){return Err(format!("fixed empty ability {key} unsupported/missing"));}
    }
    if !f["_selector"].is_null()||f["_activeBuffs"].as_array().is_none_or(|v|!v.is_empty())||f["_metadata"]["blackboardPrefix"]!="" {
        return Err("fixed empty selector/active payload/metadata branch unsupported".into());
    }
    for key in ["_animKey","_endAnimKey","_downAnimKey","_downEndAnimKey","_upAnimKey","_upEndAnimKey"] {
        if f[key]!=""{return Err(format!("fixed empty ability {key} unsupported/missing"));}
    }
    let number=|key:&str|f[key].as_f64().filter(|v|v.is_finite()).ok_or_else(||format!("fixed empty ability {key} missing"));
    let key=f["_cooldownKey"].as_str().ok_or("fixed empty duration key missing")?;
    let mut plan=crate::common_ability::Plan{buffs:vec![],behaviours:vec![],cooldown:bb(key).unwrap_or(number("_cooldown")?)as f32,
        max_scale:number("_maxAnimScale")?as f32,pre_delay:number("_preDelay")?as f32,clip:None,time_mode:2,
        affected_by_slow_down:f["_affectedBySlowDown"]==1,force_as_damage_or_heal:f["_forceAsDmgOrHealAbility"]==1,
        interrupt_on_detach:f["_interruptAbilityOnDetach"]==1,ignore_palsy_interrupt:true,
        reset_cd_strategy:Some(i32::try_from(f["_resetCdStrategy"].as_i64().ok_or("fixed empty reset strategy missing")?).map_err(|_|"fixed empty reset strategy invalid")?)};
    for c in asset["components"].as_array().ok_or("fixed empty components missing")? {
        let fields=&c["fields"];let class=c["class_"].as_str().ok_or("fixed empty component class missing")?;
        match class {
            "EmptyAnimatedAbility"=>{},
            "ThreePartOneshotAnimation" if fields["_oneshotAnim"]==""=>{},
            "BuffDuringCastingFixed"|"BuffToOwner"=>{
                let first=plan.buffs.len();
                for raw in fields["_buffs"].as_array().ok_or("fixed empty Buff list missing")? {
                    if let Some(buff)=crate::enemy_casting_buff::bind_literal(&crate::prefab::buff_of(raw),bb,false,true)?{plan.buffs.push(buff);}
                }
                let len=plan.buffs.len()-first;
                plan.behaviours.push(if class=="BuffDuringCastingFixed"{crate::common_ability::Behaviour::During{first,len}}else{
                    if fields["_extraCondition"]!=0||fields["_runActionOnEvent"]!=3{return Err("fixed empty owner callback unsupported".into());}
                    crate::common_ability::Behaviour::ToOwner{first,len,event:3,once:fields["_onlyRunOnce"]==1}
                });
            },
            other if crate::component::is_presentation(other)=>{},
            other=>return Err(format!("fixed empty behaviour {other} unsupported")),
        }
    }
    Ok(Some(plan))
}
pub(crate) fn enrich(c:&mut crate::prefab::Comp) {
    if c.class!="AuraAbilityRealCheck"{return;}
    if let Some(row)=extra_assets()["enemies"][c.path.split('/').next().unwrap_or("")].as_array().into_iter().flatten().find(|r|r["path"]==c.path&&r["class"]==c.class) {
        if let Some(fields)=row["opts"].as_object(){for (key,value) in fields {c.opts.entry(key.clone()).or_insert_with(||value.clone());}}
        let restored=crate::prefab::comp_of(&serde_json::json!({"go_path":c.path,"class":c.class,"fields":row["opts"]}));
        c.buffs.extend(restored.buffs);
    }
}

/// [STUB AuraAbilityRealCheck] Same-object circle contact data. As in the
/// existing centred-circle Host, assume the authored unit transform scale 1.
pub(crate) fn contact_radius(path:&str)->Option<crate::fp::Fp> {
    extra_assets()["contact_circles"][path].as_f64().filter(|v|v.is_finite()&&*v>0.).map(crate::fp::Fp::from_data)
}

/// [STUB AttachToTarget/HitBehaviour] "飞弹造成范围伤害". A delayed attached
/// projectile stays at the selected launch position, then uses the existing
/// ordinary splash dispatcher. Delay, collider and target masks are authored.
pub(crate) fn delayed_area(a:&crate::prefab::Comp,bb:&dyn Fn(&str)->Option<f64>)
    ->Result<Option<std::sync::Arc<crate::enemy_special_ranged_hosts::Delivery>>,String> {
    use crate::{fp::Fp,enemy_special_ranged_hosts::Delivery};
    let asset=&extra_assets()["delayed_area_projectiles"][a.opt_str("_projectileKey")];
    if asset.is_null(){return contact_line(a,bb);}
    let rows=asset["components"].as_array().ok_or("delayed area components missing")?;
    if rows.iter().any(|c|!matches!(c["class_"].as_str(),Some("SimpleProjectile"|"HitBehaviour"|"CircleRange"|"AttachToTarget"|"EffectBehaviour"))){return Err("delayed area adjacent behaviour unsupported".into());}
    let field=|class:&str|rows.iter().find(|c|c["class_"]==class).map(|c|&c["fields"]).ok_or_else(||format!("delayed area {class} missing"));
    let movement=field("AttachToTarget")?;let hit=field("HitBehaviour")?;let simple=field("SimpleProjectile")?;
    let n=|v:&serde_json::Value,k:&str|v[k].as_i64().ok_or_else(||format!("delayed area {k} missing"));
    for k in ["_followTarget","_keepUpdate","_delayAfterReached","_flyToPredefinedLocation","_immediatelyReach"] {
        if n(movement,k)?!=0{return Err(format!("delayed area movement {k} unsupported"));}
    }
    for k in ["_onlyCheckHitWhenStop","_onlyTraceTarget","_exceptTraceTarget","_exceptSource","_exceptFlyCharacter"] {
        if n(hit,k)?!=0{return Err(format!("delayed area hit {k} unsupported"));}
    }
    if n(hit,"_onlyCheckHitWhenReachTarget")?!=1||n(hit,"_ignoreCamouflage")?!=1||n(simple,"_hitNumType")?!=2||n(simple,"_canHitSameTargetMultipleTimes")?!=0{return Err("delayed area contact/hit-count branch unsupported".into());}
    if n(&simple["_actionController"],"_dontAddBuffs")?!=0{return Err("delayed area suppressed payload branch unsupported".into());}
    let delay=movement["_delayToStart"].as_f64().filter(|n|n.is_finite()&&*n>=0.).ok_or("delayed area delay missing")?;
    let colliders=asset["colliders"].as_object().ok_or("delayed area collider data missing")?;
    let collider=colliders.values().find(|c|c["class"]=="CircleCollider2D"&&c["enabled"]==1&&c["offset"]==serde_json::json!([0.,0.])).ok_or("delayed area centred circle missing")?;
    let radius=collider["radius"].as_f64().filter(|n|n.is_finite()&&*n>0.).ok_or("delayed area radius missing")?;
    let radius=Fp::from_data(radius*if n(field("CircleRange")?,"_scaleble")?!=0{bb("projectile_range").unwrap_or(1.)}else{1.});
    let filter=crate::component::target_filter(&crate::prefab::Comp{class:"TargetValidator".into(),opts:std::collections::BTreeMap::from([("_targetOptions".into(),hit["_targetOptions"].clone())]),..Default::default()})?;
    Ok(Some(std::sync::Arc::new(Delivery {payload:None,contact:false,lifetime:None,splash_filter:Some(filter),speed:Fp::ZERO,flight_time:Some(Fp::from_data(delay)),radius:Some(radius),splash:true,grid:None,offset:Fp::ZERO,tile_actions:vec![],cross:false,eight:false,length:Fp::ZERO,charge:None,resistance:vec![],line_filter:None,main_target:false,
        attack_type:crate::damage_context::SourceAttackType::parse(a.opts.get("_attackType").ok_or("delayed attack type missing")?)?,
        attachments:n(&simple["_actionController"],"_excludeAttachments")?==0&&n(&simple["_actionController"],"_dontAddBuffs")?==0})))
}

/// [STUB HitBehaviour] "对命中的首个干员造成法术溅射伤害". Keep the
/// ordinary moving projectile and original one-hit limit; its actual Buff
/// supplies the splash and nearby summon actions on the contacted unit.
fn contact_line(a:&crate::prefab::Comp,bb:&dyn Fn(&str)->Option<f64>)->Result<Option<std::sync::Arc<crate::enemy_special_ranged_hosts::Delivery>>,String> {
    use crate::{fp::Fp,enemy_special_ranged_hosts::Delivery};
    let asset=&extra_assets()["contact_line_projectiles"][a.opt_str("_projectileKey")];if asset.is_null(){return Ok(None);}
    let rows=asset["components"].as_array().ok_or("contact projectile components missing")?;
    if rows.iter().any(|c|!matches!(c["class_"].as_str(),Some("SimpleProjectile"|"HitBehaviour"|"CircleRange"|"AdvancedMovement"|"EffectBehaviour"))){return Err("contact projectile adjacent branch unsupported".into());}
    let get=|class:&str|rows.iter().find(|c|c["class_"]==class).map(|c|&c["fields"]).ok_or_else(||format!("contact projectile {class} missing"));
    let simple=get("SimpleProjectile")?;let movement=get("AdvancedMovement")?;let hit=get("HitBehaviour")?;
    if simple["_hitNumType"]!=1||simple["_maxHitNum"]!=1||simple["_stopAfterMaxHit"]!=1||simple["_getMaxHitNumFromBB"]!=0
        ||hit["_onlyCheckHitWhenReachTarget"]!=0||hit["_onlyCheckHitWhenStop"]!=0||hit["_ignoreCamouflage"]!=1 {
        return Err("contact projectile requires explicit one-hit stop branch".into());
    }
    for key in ["_comeBack","_useDynamicSpeed","_addInertia"]{if movement[key]!=0{return Err(format!("contact projectile {key} unsupported"));}}
    if movement["_delayToStart"].as_f64()!=Some(0.)||movement["_delayAfterReached"].as_f64()!=Some(0.)||simple["_lifeTimeType"]!=1 {
        return Err("contact projectile delay/lifetime branch unsupported".into());
    }
    let controller=&simple["_actionController"];
    for key in ["_dontAddBuffs","_detachBuffsWhenTargetLeave","_detachAllBuffsWhenStopped","_useSelfBlackboard"] {
        if controller[key].as_i64()!=Some(0){return Err(format!("contact projectile controller {key} unsupported/missing"));}
    }
    let attachments=match controller["_excludeAttachments"].as_i64(){Some(0)=>true,Some(1)=>false,_=>return Err("contact projectile attachment policy missing".into())};
    let speed=movement["_speed"].as_f64().filter(|v|v.is_finite()&&*v>0.).ok_or("contact projectile speed missing")?;
    let life=simple["_lifeTime"].as_f64().filter(|v|v.is_finite()&&*v>0.).ok_or("contact projectile lifetime missing")?;
    let collider=asset["colliders"].as_object().into_iter().flat_map(|m|m.values()).find(|c|c["class"]=="CircleCollider2D"&&c["offset"]==serde_json::json!([0.,0.])&&c["enabled"]==1).ok_or("contact projectile circle missing")?;
    let radius=collider["radius"].as_f64().filter(|v|v.is_finite()&&*v>0.).ok_or("contact projectile radius missing")?;
    let radius=radius*if get("CircleRange")?["_scaleble"]==1{bb("projectile_range").unwrap_or(1.)}else{1.};
    let filter=crate::component::target_filter(&crate::prefab::Comp{class:"TargetValidator".into(),opts:std::collections::BTreeMap::from([("_targetOptions".into(),hit["_targetOptions"].clone())]),..Default::default()})?;
    Ok(Some(std::sync::Arc::new(Delivery {payload:None,contact:true,lifetime:Some(Fp::from_data(life)),splash_filter:Some(filter),speed:Fp::from_data(speed),flight_time:None,radius:Some(Fp::from_data(radius)),splash:false,grid:None,offset:Fp::ZERO,tile_actions:vec![],cross:false,eight:false,length:Fp::ZERO,charge:None,resistance:vec![],line_filter:None,main_target:false,
        attack_type:crate::damage_context::SourceAttackType::parse(a.opts.get("_attackType").ok_or("contact attack type missing")?)?,attachments})))
}

/// [STUB MeleeAttack/BuffDuringCasting] Ice-ring text describes one impact.
/// Read that impact from the actual authored attack event, as other animated
/// skill objects do. Serialized preDelay=0 does not replace OnAttack.
pub(crate) fn animated_timing(prefab:&str,p:&crate::prefab::EnemyPrefab,a:&crate::prefab::Comp,period:crate::fp::Fp)
    ->Result<Option<(crate::fp::Fp,crate::fp::Fp)>,String> {
    use crate::fp::Fp;
    if a.class!="MeleeAttack" || a.opt_i64("_timeMode")==3 || a.opt_i64("_waitForAttackEvent")==0
        || !p.at(&a.path).any(|c|c.class=="BuffDuringCasting") {return Ok(None);}
    let (clip,hit)=crate::enemy_casting_buff::animation(prefab,a.opt_str("_animKey")).ok_or("melee skill animation missing")?;
    let timing=crate::attack_timing::Timing {clip:Some(clip),hit:Some(hit.ok_or("melee skill attack event missing")?),
        wait_event:false,max_anim_scale:Fp::from_data(a.opt_f64("_maxAnimScale")),escape:Fp::ZERO,reselect:false,
        three:None,nopre:None,spells:[Fp::ZERO;crate::attack_timing::MAX_SPELLS],n_spells:0};
    Ok(Some(timing.times(if period>Fp::ZERO{period}else{clip})))
}

