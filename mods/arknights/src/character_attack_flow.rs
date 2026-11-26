//! M1 Character/AttackState inputs. These are authored references and Rust
//! runtime state, not simulated runtime classes, metadata or native pointers.
//! 假设： Ordinary M1 installed-object domain; unsupported live
//! overrides/behaviours remain separately refused, not a whole native Host.
//! 假设： SelectorTrigger uses the existing M1 selector host;
//! other trigger classes reject rather than borrow it.
use crate::fp::Fp;
use serde::Deserialize;
use std::{collections::BTreeMap,sync::OnceLock};

/// Rust-native counterpart of the ordinary event26 subscriber domain.
/// R5: no delegate/List/CLR or Observer-manager construction simulation.
pub(crate) type AttackObserver<S:crate::event::Sink>=(crate::world::Uid,fn(&mut crate::battle::Battle<S>,crate::world::Uid,crate::world::Uid)->Result<(),String>);

#[derive(Debug,Deserialize)]
pub(crate) struct Slot {pub path:String,pub class:String,pub resolved:bool}
#[derive(Debug,Deserialize)]
pub(crate) struct Mode {pub name:String,pub slots:BTreeMap<String,Option<Slot>>}
#[derive(Deserialize)]
struct Inputs {schema:String,units:BTreeMap<String,Vec<Mode>>}
fn inputs()->&'static Inputs {
    static I:OnceLock<Inputs>=OnceLock::new();
    I.get_or_init(||{let i:Inputs=serde_json::from_str(crate::rule_data_str!("character_attack_inputs.json")).expect("Character attack inputs");assert_eq!(i.schema,"ak_game.character-attack-inputs.v1");i})
}

pub(crate) fn custom_mode(attack_class: &str) -> &'static Mode {
    fn make(class: &str) -> Mode {
        let mut slots = BTreeMap::new();
        slots.insert(
            "_attack".into(),
            Some(Slot {
                path: format!("custom/Default/Body/Attack#{class}"),
                class: class.into(),
                resolved: true,
            }),
        );
        slots.insert("_combat".into(), None);
        slots.insert(
            "_attackTrigger".into(),
            Some(Slot {
                path: "custom/Default/Body/Attack/Trigger".into(),
                class: "SelectorTrigger".into(),
                resolved: true,
            }),
        );
        Mode {
            name: "Default".into(),
            slots,
        }
    }
    match attack_class {
        "RangedAttack" => {
            static R: OnceLock<Mode> = OnceLock::new();
            R.get_or_init(|| make("RangedAttack"))
        }
        "RangedHeal" => {
            static H: OnceLock<Mode> = OnceLock::new();
            H.get_or_init(|| make("RangedHeal"))
        }
        _ => {
            static M: OnceLock<Mode> = OnceLock::new();
            M.get_or_init(|| make("MeleeAttack"))
        }
    }
}

//  L45-56 / Unit.get_attack: exact current mode only.
// The provider path is selected separately by the installed replacement.
pub(crate) fn mode(unit:&str,index:Option<usize>)->Result<&'static Mode,String>{
    let index=index.ok_or_else(||format!("{unit}: Character current mode unproduced; no Default substitution"))?;
    inputs().units.get(unit).and_then(|m|m.get(index)).ok_or_else(||format!("{unit}: Character mode {index} input missing"))
}
impl Mode {
    pub fn slot(&self,key:&str)->Result<Option<&Slot>,String>{
        let s=self.slots.get(key).ok_or_else(||format!("Character mode {} missing {key}",self.name))?;
        if let Some(s)=s {if !s.resolved{return Err(format!("Character {} ambiguous authored reference {}",key,s.path));}}
        Ok(s.as_ref())
    }
    //  L47-61 / L47-120. This branch consumes the
    // actual mode trigger; replacement triggers are independent inputs.
    pub fn allows_selector_search(&self,replacement:bool)->Result<bool,String>{
        if self.slot("_attack")?.is_none(){return Ok(false);}
        let t=self.slot("_attackTrigger")?.ok_or("Character._SearchAttackTarget null attack trigger")?;
        match t.class.as_str(){
            "NeverTrigger" if !replacement=>Ok(false),
            "SelectorTrigger"=>Ok(true),
            // [STUB RangedSelectorTrigger] The concrete target pool and sleep
            // priority are supplied by the normal operator selector path.
            "RangedSelectorTrigger"=>Ok(true),
            // [STUB SelectorOrAlwaysTrigger] Ordinary attacks still need an
            // input target. Search the authored selector; an empty search is
            // handled by the existing attack-state idle/cooldown path.
            "SelectorOrAlwaysTrigger"=>Ok(true),
            // [STUB BoomberangAttackTrigger] The boomerang cast uses the ordinary target selector.
            "BoomberangAttackTrigger"=>Ok(true),
            "NeverTrigger"=>Err("Character replacement trigger for NeverTrigger mode not implemented".into()),
            class=>Err(format!("Character trigger {class} {}: concrete Search/target Host pending",t.path)),
        }
    }
}

//  L55-83: exit time is written before OnAfterAttack; only the
// still-active state, a non-INTERRUPT reason and fresh readiness may chain.
pub(crate) fn may_chain(reason:u8,same_state:bool,ready:bool)->bool {
    reason!=1 && same_state && ready
}
//  L53-76: a failed search/start leaves ATTACK only at >= escape.
pub(crate) fn may_exit(now:Fp,escape_end:Fp)->bool {now>=escape_end}

impl<S:crate::event::Sink> crate::battle::Battle<S> {
    pub(crate) fn observe_character_attacks(&mut self,owner:crate::world::Uid,f:fn(&mut Self,crate::world::Uid,crate::world::Uid)->Result<(),String>)->usize {
        self.character_attack_observers.push(Some((owner,f)));self.character_attack_observers.len()-1
    }
    pub(crate) fn unobserve_character_attacks(&mut self,index:usize){
        if let Some(s)=self.character_attack_observers.get_mut(index){*s=None;}
    }
    pub(crate) fn notify_character_attack(&mut self,character:crate::world::Uid)->Result<(),String>{
        // Controller ASM L34-45: actual observer.Emit(26,character).
        // [STUB ] Rust-native registered callbacks, in registration
        // order; snapshot mutation semantics are A-9207, not native proof.
        // All installed callbacks execute; an error propagates, never Ok/no-op.
        let subscribers=self.character_attack_observers.clone();
        for (owner,f) in subscribers.into_iter().flatten(){f(self,owner,character)?;}
        Ok(())
    }
    //  L45-56: use the published current mode, never a guessed
    // Default/S1. CompState and OperatorTemplate are actual M1 producers.
    pub(crate) fn character_attack_mode(&self,uid:crate::world::Uid)->Result<&'static Mode,String>{
        let u=uid as usize;
        let op=self.world.op[u].as_ref().ok_or("Character operator component missing")?;
        let template=&self.ops[op.template as usize];
        if let Some(profile) = self.custom_profiles.operator(&template.char_id) {
            return Ok(custom_mode(&profile.attack_class));
        }
        let index=match self.world.comp[u].as_ref(){
            Some(s) if s.mode_known && s.mode_present=>Some(s.mode as usize),
            Some(_)=>None,
            None=>template.default_mode_index.map(usize::from),
        };
        mode(&template.char_id,index)
    }
    pub(crate) fn require_character_cast_mode(&self,uid:crate::world::Uid)->Result<(),String>{
        //  L45-56 / L77-94: the captured current slot
        // must have an actual cast-data producer, not Default/S1 data.
        // 假设： M1 currently produces cast data for its authored
        // default and selected skill mode only. Other modes remain readable
        // by getters but their full attack body Host is pending.
        let current=self.character_attack_mode(uid)?;
        let u=uid as usize;let op=self.world.op[u].as_ref().ok_or("Character operator component missing")?;
        let template=&self.ops[op.template as usize];
        let index=self.world.comp[u].as_ref().map(|s|s.mode).or(template.default_mode_index);
        if index==template.default_mode_index || index==template.skill_switch.as_ref().map(|s|s.0) {Ok(())}
        else {Err(format!("{} uid {uid}: Character actual mode {} cast-data Host pending; no default/selected-skill substitution",template.char_id,current.name))}
    }
    //  L51-65 /: the original ordinary predicates.
    // The shared source-counter adapter supplies DOZE(43), including its
    // immunity/combo rules; unavailable fields remain Err, never false.
    pub(crate) fn character_can_attack(&self,uid:crate::world::Uid)->Result<bool,String>{
        use crate::buff::{ABN_STUNNED,ABN_FROZEN,ABN_LEVITATE,ABN_PALSY};
        let u=uid as usize;
        if self.world.abnormal[u]&(ABN_STUNNED|ABN_FROZEN|ABN_LEVITATE|ABN_PALSY)!=0{return Ok(false);}
        if self.native_buff_any_flag(uid,&[43])? {return Ok(false);}
        Ok(!self.op_is_disarmed(uid))
    }
    pub(crate) fn character_attack_ready(&self,uid:crate::world::Uid)->Result<bool,String>{
        //  L72-83: fresh selected attack after OnAfterAttack.
        // A known null attack is an error here, unlike hasAttack=false.
        let u=uid as usize;
        let replacement=self.registered_character_replacement(uid)?.is_some();
        if !replacement && self.character_attack_mode(uid)?.slot("_attack")?.is_none(){return Err("Character finish callback current attack is null".into());}
        self.world.attack[u].ok_or("Character attack timer unproduced")?;
        //  L41-53 -> L29-33 -> L40-48:
        // strict MathUtil.IsZero, not the raw <=0 Update clamp.
        // 假设： M1 delta/cast-completion hosts remain partial;
        // this scalar rule does not certify native per-frame cadence.
        // Each Ability owns its cooldown: a COMBAT chain reads the `_combat` one.
        let combat=self.world.op_state[u]==crate::systems::combat::OP_COMBAT;
        Ok(self.world.op_cast[u].is_none() && self.normal_attack_ready(uid, combat, true))
    }
    pub(crate) fn registered_character_replacement(&self,uid:crate::world::Uid)->Result<Option<crate::buff::BuffUid>,String>{
        //  L45-56 / L81-94: read the field written by
        // successful registration, never infer a provider from an armed buff.
        // 假设： The M1 skill binding has logical Rust identity;
        // it is not an original native Buff/Skill pointer or general Host.
        match self.world.character_replacement[uid as usize].read()? {
            None=>Ok(None),
            Some(crate::ability_context::Reference::Buff{instance})=>{
                let b=self.buffs.insts.get(instance as usize).ok_or("registered replacement binding missing")?;
                if b.owner!=uid || b.finished || !matches!(self.buffs.spec_of(instance).effect,crate::buff::Effect::NextAttack(_)) {
                    return Err("registered replacement binding owner/lifetime/type invalid".into());
                }
                Ok(Some(instance))
            }
            Some(_)=>Err("registered replacement concrete provider Host pending".into()),
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]mod tests {
    use super::*;
    #[test]fn current_mode_never_borrows_default_or_a_skill_slot(){
        assert!(mode("char_123_fang",None).is_err());
        assert!(mode("char_123_fang",Some(99)).is_err());
        assert_eq!(mode("char_123_fang",Some(0)).unwrap().name,"Default");
        assert!(!mode("char_4064_mlynar",Some(0)).unwrap().allows_selector_search(false).unwrap());
        assert!(mode("char_4064_mlynar",Some(1)).unwrap().allows_selector_search(false).unwrap());
    }
    #[test]fn unsupported_trigger_is_not_a_successful_empty_or_generic_search(){
        let m=Mode{name:"test".into(),slots:BTreeMap::from([
            ("_attack".into(),Some(Slot{path:"attack".into(),class:"MeleeAttack".into(),resolved:true})),
            ("_attackTrigger".into(),Some(Slot{path:"trigger".into(),class:"Unknown".into(),resolved:true}))])};
        assert!(m.allows_selector_search(false).unwrap_err().contains("concrete Search"));
    }
    #[test]fn callback_interrupt_state_change_and_escape_boundary_are_distinct(){
        assert!(!may_chain(1,true,true));assert!(!may_chain(0,false,true));assert!(!may_chain(0,true,false));
        assert!(may_chain(3,true,true));
        assert!(!may_exit(Fp::from_raw(8),Fp::from_raw(9)));assert!(may_exit(Fp::from_raw(9),Fp::from_raw(9)));
    }
}
