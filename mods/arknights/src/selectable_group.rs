//! Ordinary AbilitySelectableGroup CastToTarget control flow. Each dependency
//! is a real child/trigger Host; an unavailable dependency stops the cast.

#[derive(Clone, Debug)]
pub enum Trigger { Always, Buff { keys: Vec<String>, check_type: i64 } }

impl Trigger {
    /// BuffTrigger.Search L45-55 -> get_isReadyToTrig1263c ->
    /// CheckBuffs1263e L49-132. The three empty-array cases are distinct.
    /// AlwaysTrigger.Search L31-48 returns true in the ordinary body.
    pub fn search(&self, mut contains: impl FnMut(&str)->Result<bool,String>) -> Result<bool,String> {
        match self {
            Self::Always => Ok(true),
            Self::Buff { keys, check_type } => {
                match check_type {
                    0 => { for key in keys { if contains(key)? { return Ok(false); } } Ok(true) }
                    1 => { for key in keys { if contains(key)? { return Ok(true); } } Ok(false) }
                    2 => { for key in keys { if !contains(key)? { return Ok(false); } } Ok(true) }
                    _ => Ok(false), // Original explicit unknown-enum return.
                }
            }
        }
    }
}

pub trait ConfigHost {
    fn ready(&mut self,index:usize)->Result<bool,String>;
    fn search(&mut self,index:usize,force:bool)->Result<bool,String>;
    fn target(&mut self,index:usize)->Result<Option<crate::world::Uid>,String>;
    fn cast(&mut self,index:usize,target:Option<crate::world::Uid>)->Result<bool,String>;
}

/// _DoCastInternal L108-140 / TryCastToTarget ARM L19-57:
/// first successful actual child in authored order. A false child cast
/// continues; an unavailable Host does not become a false trigger/fallback.
/// Sequential configs and non-target casts remain separate source branches.
pub fn cast_to_target(count:usize,h:&mut impl ConfigHost)->Result<Option<usize>,String> {
    for i in 0..count {
        if !h.ready(i)? || !h.search(i,true)? { continue; }
        let target=h.target(i)?;
        if h.cast(i,target)? { return Ok(Some(i)); }
    }
    Ok(None)
}

impl<S:crate::event::Sink> crate::battle::Battle<S> {
    /// [STUB AbilitySelectableGroup/SelectorTrigger] Ordinary operator
    /// configs are searched in authored order. This adapter accepts shared
    /// melee payloads and self-tile stack selectors; other sources refuse.
    pub(crate) fn operator_selectable_child(&self,o:crate::world::Uid,g:&crate::attack_timing::GroupRec)->Result<Option<usize>,String>{
        use serde_json::Value;
        use std::sync::OnceLock;
        static DATA:OnceLock<Value>=OnceLock::new();
        let data=DATA.get_or_init(||serde_json::from_str(crate::rule_data_str!("operator_selectable_groups.json")).expect("operator selectable inputs"));
        let path=g.references.first().and_then(|r|r.as_deref()).and_then(|r|r.rsplit_once('/')).map(|p|p.0).ok_or("operator selectable group reference missing")?;
        let group=data["groups"].get(path).ok_or("operator selectable config source missing")?;
        let f=&group["fields"];
        for key in ["_selectAbilitySequentially","_updateCooldownBySubAbilityCooldownDuringCasting","_updateSubAbilitiesWhenExtendUpdated","_useCurAbCheckAtPreCastPhase","_resetSubAbilities","_resetSubAbilityCooldown"]{
            if f[key].as_i64()!=Some(0){return Err(format!("operator selectable {key} lifecycle Host pending"));}
        }
        let configs=group["configs"].as_array().ok_or("operator selectable configs missing")?;
        if configs.len()!=g.children || g.recs.len()!=g.children || !g.shared_cast_data {return Err("operator selectable child payload/identity Host missing".into());}
        for(i,c)in configs.iter().enumerate(){
            if c["ability"].as_str()!=g.references[i].as_deref(){return Err("operator selectable child identity differs".into());}
            let cfg=&c["config"];
            if ["_alwaysUseTrigger","_useInputTarget","_checkInputTargetInTrigger"].iter().any(|k|cfg[*k].as_i64()!=Some(0)){return Err("operator selectable input-target branch Host pending".into());}
            if c["ability_fields"]["_cooldown"].as_f64()!=Some(0.0) || g.recs[i].class!="MeleeAttack" {return Err("operator selectable child readiness/payload Host pending".into());}
            // Parent normal_attack_ready already checked the actual cooldown;
            // these native children have zero additional cooldown and share
            // the ordinary selected-enemy CastToTarget payload below.
            match c["trigger_class"].as_str(){
                Some("AlwaysTrigger")=>return Ok(Some(i)),
                // A7 (char_157_dagda dagda_s_trigger[take_damage],
                // char_420_flamtl flamtl_t_1[evade]): a self-tile ("0-1")
                // ally selector keyed on a buff -- the trigger finds the
                // owner while it holds that buff. 假设：its _abnormalFlag /
                // _excludeAbnormalFlag filters do not exclude the owner.
                Some("SelectorTrigger") if c["selector_class"]=="AdvancedSelectorWithTagAndBuffKey" => {
                    let s=&c["selector_fields"];
                    if c["range_fields"]["_rangeId"]!="0-1" || s["_targetSide"].as_i64()!=Some(1) || s["_excludeOwner"].as_i64().unwrap_or(0)!=0
                        || c["trigger_fields"]["_minTargetNum"].as_i64()!=Some(1)
                    {return Err("operator selectable tag/buff selector Host pending".into());}
                    let key=s["_buffKey"].as_str().filter(|k|!k.is_empty()).ok_or("operator selectable tag/buff key missing")?;
                    if self.buffs.contains_enabled(o,key,None){return Ok(Some(i));}
                }
                Some("SelectorTrigger")=>{
                    let s=&c["selector_fields"];
                    if c["selector_class"]!="AdvancedSelectorWithBuffStackcount" || c["range_fields"]["_rangeId"]!="0-1"
                        || s["_targetSide"].as_i64()!=Some(1) || s["_excludeOwner"].as_i64()!=Some(0)
                        || s["_targetMotion"].as_i64()!=Some(1) || s["_targetCategory"].as_i64()!=Some(1)
                        || s["notCheckContainsBuff"].as_i64()!=Some(0) || s["_keepMinistAsCnt"].as_i64()!=Some(0)
                        || s["_checkBuffSource"].as_i64()!=Some(0) || s["_compareType"].as_i64()!=Some(4)
                        || c["trigger_fields"]["_minTargetNum"].as_i64()!=Some(1)
                    {return Err("operator selectable concrete selector Host pending".into());}
                    let key=s["_buffKey"].as_str().ok_or("operator selectable stack key missing")?;
                    let count=self.buffs.by_owner[o as usize].iter().copied().filter_map(|id|{let b=self.buffs.insts[id as usize];(!b.finished&&b.enabled&&self.buffs.spec_of(id).key==key).then_some(i64::from(b.stack))}).sum::<i64>();
                    let limit=s["_buffStackcount"].as_i64().ok_or("operator selectable stack threshold missing")?;
                    if count>=limit{return Ok(Some(i));}
                }
                _=>return Err("operator selectable concrete trigger Host pending".into()),
            }
        }
        Ok(None)
    }
}

/// Translation adapter inputs already produced by the enemy wrapper.
/// No trigger, target, RNG or duration is synthesized by the group.
#[derive(Clone, Copy)]
pub(crate) struct EnemyCast {
    pub selector: &'static str,
    pub candidates: u32,
    pub extra_hits: u32,
    pub split: bool,
    pub combat: bool,
    pub first: bool,
}

struct EnemyConfigs<'a,S:crate::event::Sink> {
    battle:&'a mut crate::battle::Battle<S>,
    owner:crate::world::Uid,
    spec:&'a crate::enemy_sm::GroupSpec,
    combat:bool,
    input:crate::world::Uid,
    cast: EnemyCast,
}
impl<S:crate::event::Sink> ConfigHost for EnemyConfigs<'_,S> {
    fn ready(&mut self,i:usize)->Result<bool,String> {
        //  ARM19-21: the selected child's timer, not parent-ready.
        let cd=self.battle.world.esm[self.owner as usize].groups[usize::from(self.combat)].cooldowns[i];
        Ok(cd<=crate::fp::Fp::ZERO || crate::enemy_sm::is_zero(cd))
    }
    fn search(&mut self,i:usize,force:bool)->Result<bool,String> {
        debug_assert!(force);
        //  L49-132; reuse the installed enabled BuffStore query.
        self.spec.configs[i].trigger.search(|key|Ok(self.battle.buffs.contains_enabled(self.owner,key,None)))
    }
    fn target(&mut self,i:usize)->Result<Option<crate::world::Uid>,String> {
        // _GetTarget ARM16-39: retain a valid supplied input;
        // otherwise Buff/Always get_target1263b/1262e ARM16-25 are known null.
        // 假设： Registered M1 entity identity/life host only.
        if self.spec.configs[i].use_input_target {
            let alive=*self.battle.world.alive.get(self.input as usize).ok_or("selectable input entity unregistered")?;
            if alive {return Ok(Some(self.input));}
        }
        Ok(None)
    }
    fn cast(&mut self,i:usize,target:Option<crate::world::Uid>)->Result<bool,String> {
        //  ARM36-57: actual ordinary child input/spell program.
        // Its authored _allowNoTarget is false, not a successful null cast.
        if target.is_none() || !self.battle.world.alive[self.owner as usize] {return Ok(false);}
        // rule engine ARM L36-57 actually invokes child
        // CastToTarget. Program availability is not a successful child cast.
        self.battle.sm_cast_selectable_child(self.owner, i,
            &self.spec.children[i], target.unwrap(), self.cast)
    }
}

impl<S:crate::event::Sink> crate::battle::Battle<S> {
    /// rule engine C L124-130: accept the config only
    /// after its real TryCastToTarget call has successfully returned.
    pub(crate) fn selectable_enemy_cast(&mut self,owner:crate::world::Uid,spec:&crate::enemy_sm::GroupSpec,input:crate::world::Uid,cast:EnemyCast)->Result<bool,String> {
        let u=owner as usize;
        let mode=self.world.comp[u].as_ref().map(|c|c.mode).ok_or("selectable owner mode Host missing")?;
        if self.world.esm[u].groups[usize::from(cast.combat)].mode!=mode {return Ok(false);}
        let mut host=EnemyConfigs{battle:self,owner,spec,combat:cast.combat,input,cast};
        let Some(i)=cast_to_target(spec.children.len(),&mut host)? else {return Ok(false)};
        // rule engine C L124-130: true before index stores.
        // OnCastEnd L48-100 uses the shared finish/interrupt path.
        // Current is a translated *child receiver* installed by the actual
        // child cast. Do not resurrect it after a synchronous finish. The
        // parent's accepted config/last index publish only after real true.
        let rt=&mut self.world.esm[u].groups[usize::from(cast.combat)];
        rt.last=Some(i as u8);rt.loop_index=i as i32;
        Ok(true)
    }
}
