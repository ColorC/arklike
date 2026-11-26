//! [STUB ActiveBuffAbility] Normal attack cooldowns, typed settlement and Buff expiry.
use crate::{attributes::{Attr, FormulaItem}, battle::Battle, buff::{BuffSpec, SourceKind},
    data::DamageType, event::Sink, fp::Fp, prefab_active_tv_attack::{Kind,Plan}, world::Uid};
use std::collections::BTreeMap;

#[derive(Default)] pub(crate) struct Runtime { states: BTreeMap<Uid,State> }
#[derive(Default)] struct State { stolen: Fp, held: Vec<u32> }
impl<S: Sink> Battle<S> {
    fn tv_attack_plan(&self, owner: Uid) -> Option<Plan> { self.active_tv_plan(owner)?.tv_attack.clone() }
    fn tv_attack_running(&self, owner: Uid) -> bool { self.skill_state(owner).is_some_and(|s|s.active.is_some()) }
    pub(crate) fn active_tv_attack_airborne(&self, owner: Uid) -> bool {
        self.tv_attack_running(owner) && self.tv_attack_plan(owner).is_some_and(|p|p.kind==Kind::Takeoff)
    }
    pub(crate) fn active_tv_attack_can_hit_sleep(&self, source: Option<Uid>, target: Uid) -> bool {
        self.world.abnormal[target as usize]&crate::buff::ABN_SLEEP!=0 && source.is_some_and(|o| self.tv_attack_running(o)
            && self.tv_attack_plan(o).is_some_and(|p|p.kind==Kind::Sleep&&p.attacks_sleep))
    }
    pub(super) fn tv_attack_cast(&mut self, owner: Uid, p: &Plan) {
        self.active_tv_attack_runtime.states.insert(owner,State::default());
        if p.kind==Kind::Takeoff { self.change_motion_mode(owner,1,false); }
        if p.kind==Kind::RandomEffects {
            let spec=self.buffs.register(BuffSpec::simple("literal_skill_active_talent_atk",SourceKind::Skill,None,
                vec![(Attr::Atk,FormulaItem::Multiplier,p.talent_atk)]));
            if let Some(b)=self.add_buff(spec,owner,Some(owner)) { self.active_tv_attack_runtime.states.get_mut(&owner).unwrap().held.push(b); }
        }
    }
    pub(crate) fn active_tv_attack_damage_done(&mut self, source: Option<Uid>, target: Uid, dtype: DamageType, amount: Fp) {
        let Some(owner)=source.filter(|&o| o!=target && self.tv_attack_running(o)) else { return; };
        if amount<=Fp::ZERO || !matches!(dtype,DamageType::Physical|DamageType::Magical) { return; }
        let Some(p)=self.tv_attack_plan(owner).filter(|p|p.kind==Kind::Drain) else {return;};
        self.heal(owner,owner,amount.mul(p.v("heal_scale")));
    }
    fn tv_attack_pick(&mut self, n: usize) -> usize {
        self.rng_rolls+=1;
        ((self.rng.next_f64()*n as f64) as usize).min(n-1)
    }
    fn tv_steal_speed(&mut self, owner: Uid, target: Uid, p: &Plan) {
        let state=self.active_tv_attack_runtime.states.get_mut(&owner).unwrap();
        let amount=p.v("attack@steal_atk_speed").min((p.v("attack@steal_atk_speed_max")-state.stolen).max(Fp::ZERO));
        if amount<=Fp::ZERO {return;}
        state.stolen+=amount;
        // The cap is the caster's total stolen speed. Each transferred point
        // has equal negative target and positive caster Buffs until skill end.
        for (t,v) in [(target,-amount),(owner,amount)] {
            let spec=self.buffs.register(BuffSpec::simple("literal_skill_stolen_speed",SourceKind::Skill,None,
                vec![(Attr::AttackSpeed,FormulaItem::Addition,v)]));
            if let Some(b)=self.add_buff(spec,t,Some(owner)) {self.active_tv_attack_runtime.states.get_mut(&owner).unwrap().held.push(b);}
        }
    }
    pub(super) fn tv_attack_run(&mut self, owner: Uid, p: &Plan) -> bool {
        let u=owner as usize;
        let base=self.active_buff_text_plan(owner).unwrap();
        let mut targets=self.select_operator_targets(owner,usize::MAX);
        if p.kind==Kind::RandomEffects {targets.retain(|&t| self.world.motion[t as usize].mode!=1);}
        if p.kind==Kind::Sleep && p.attacks_sleep {
            for t in self.live_hostiles() {
                if !targets.contains(&t) && self.world.alive[t as usize] && self.active_extra_scope(owner,t)
                    && self.target_side_matches(owner,t,2) && self.world.abnormal[t as usize]&crate::buff::ABN_SLEEP!=0
                    && self.world.abnormal[t as usize]&(crate::buff::ABN_TARGET_FREE_SET&!crate::buff::ABN_SLEEP&!crate::buff::ABN_INVINCIBLE)==0 {
                    targets.push(t);
                }
            }
        }
        if p.kind==Kind::Steal {targets.retain(|&t|self.world.blocked_by[t as usize]==Some(owner));}
        if targets.is_empty() {return true;}
        if p.kind==Kind::RandomPower {
            let i=self.tv_attack_pick(targets.len());targets=vec![targets[i]];
        } else if p.kind==Kind::ElementalPair { targets.truncate(2); }
        else if p.kind==Kind::LonePower {targets.truncate(p.v("attack@s2n.max_target").floor_int().max(1) as usize);}
        else if p.kind!=Kind::Steal {targets.truncate(1);}
        let mut scale=base.attack.scale;
        let mut times=1;
        let mut stun=Fp::ZERO;
        if p.kind==Kind::RandomPower && self.active_extra_roll(p.v("prob")) {scale=p.v("atk_scale");}
        if p.kind==Kind::LonePower && targets.len()==1 {scale=p.v("attack@s2c.atk_scale");}
        if p.kind==Kind::RandomEffects && self.active_extra_roll(p.v("attack@tomimi_s_2.prob")) {
            // The text gives no weights: choose the three outcomes uniformly.
            match self.tv_attack_pick(3) {
                0 => stun=p.v("attack@tomimi_s_2.stun"),
                1 => scale=p.v("attack@tomimi_s_2.atk_scale"),
                _ => {
                    // No explosion radius is written: assume one tile, matching
                    // the shared literal splash attack convention.
                    let centre=self.world.pos[targets[0] as usize];
                    targets=self.live_hostiles().iter().copied().filter(|&t|self.world.alive[t as usize]&&self.target_side_matches(owner,t,2)
                        && self.world.motion[t as usize].mode!=1 && crate::route::distance(centre,self.world.pos[t as usize])<=Fp::ONE).collect();
                }
            }
        }
        let empowered=p.kind==Kind::Steal && self.active_extra_roll(p.v("attack@prob_twice"));
        if empowered {times=2;scale=p.v("attack@atk_scale_twice");}
        self.world.op_cast[u]=None;
        self.world.op_state[u]=super::combat::OP_IDLE;
        self.world.attack[u].as_mut().unwrap().timer.next();
        let dtype=base.attack.dtype.unwrap_or(self.world.attack[u].unwrap().damage_type);
        for (i,t) in targets.into_iter().enumerate() {
            if !self.world.alive[u] {break;}
            self.active_attack_deliver(owner,t,times,scale,dtype,i==0);
            if p.kind==Kind::ElementalPair {self.element_add(owner,t,4,self.world.stats[u].atk.mul(p.v("attack@ep_damage_ratio")),p.v("attack@ep_damage_ratio"));}
            if p.kind==Kind::LifeLoss && self.world.alive[u] {self.active_attack_hp_loss(owner,self.world.stats[u].max_hp.mul(p.v("hp_ratio")));}
            if p.kind==Kind::Sleep && self.active_extra_roll(p.v("attack@prob")) {self.literal_cc_status(owner,t,"sleep",p.v("attack@sleep"));}
            if stun>Fp::ZERO {self.literal_cc_status(owner,t,"stun",stun);}
            if empowered && self.world.alive[t as usize] {self.tv_steal_speed(owner,t,p);}
        }
        true
    }
    pub(super) fn tv_attack_finish(&mut self, owner: Uid) {
        if self.tv_attack_plan(owner).is_some_and(|p|p.kind==Kind::Takeoff) {self.change_motion_mode(owner,0,true);}
        if let Some(state)=self.active_tv_attack_runtime.states.remove(&owner) {for id in state.held {self.remove_buff(id,"literal_tv_attack_end");}}
    }
}
