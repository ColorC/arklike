//! [STUB ModifierScaleUp/DamageScale] Ordinary heal and incoming damage paths.
use crate::{battle::Battle, equipment_runtime::Effect, event::Sink, fp::Fp, world::Uid};

#[derive(Default)]
pub(crate) struct Runtime {
    guard_discounts:std::collections::BTreeMap<usize,i64>,
    pub(crate) native_attack:crate::equipment_native_attack_remaining::Runtime,
    revived:std::collections::BTreeSet<Uid>,
}

impl<S: Sink> Battle<S> {
    pub(crate) fn equipment_birth_discounts(&mut self,o:Uid){
        let Some(ti)=self.world.op[o as usize].as_ref().map(|x|x.template as usize)else{return;};
        self.equipment_trait_runtime.guard_discounts.remove(&ti);
        let effects=self.ops[ti].equipment_effects.clone();
        for e in effects{if let Effect::GuardBirthDiscount{amount,cap}=e{for a in 0..self.n_squad{if self.cards[a].on_field.is_none()&&self.ops[a].profession=="WARRIOR"{let n=self.equipment_trait_runtime.guard_discounts.entry(a).or_default();*n=(*n+amount).min(cap);}}}}
    }
    pub(crate) fn equipment_guard_card_cost_delta(&self,ti:usize)->i64{-self.equipment_trait_runtime.guard_discounts.get(&ti).copied().unwrap_or(0)}

    /// [STUB chen_e_trait[dmgup_holder]/FilterAbilityFamily] Called by the
    /// real skill emitter, or its real active combat mode, never BUFF damage.
    pub(crate) fn equipment_skill_damage_scale(&self,uid:Uid)->Fp {
        self.world.op[uid as usize].as_ref().map_or(Fp::ONE,|op|{
            self.ops[op.template as usize].equipment_effects.iter().fold(Fp::ONE,|out,e|match e{
                Effect::SkillDamage{scale}=>out.mul(*scale),_=>out,
            })
        })
    }
    /// [STUB ConsumeTrySetHpZeroModifier/CreateBuff] The table's max_hp is a
    /// FINAL_SCALER and attack_speed an ADDITION. A real withdrawal bypasses
    /// this lethal callback; a later deployment has a new UID and fresh use.
    pub(crate) fn equipment_revive_once(&mut self,uid:Uid)->bool {
        if self.phoenix54_revive(uid){return true;}
        if self.wave53_revive(uid){return true;}
        let u=uid as usize;
        if !self.world.alive[u]||self.world.hp[u]>Fp::ZERO||self.equipment_trait_runtime.revived.contains(&uid){return false;}
        let Some(op)=self.world.op[u].as_ref() else{return false;};
        let effect=self.ops[op.template as usize].equipment_effects.iter().find_map(|e|match *e{Effect::ReviveOnce{hp_ratio,max_hp_scale,speed}=>Some((hp_ratio,max_hp_scale,speed)),_=>None});
        let Some((ratio,max_scale,speed))=effect else{return false;};
        self.equipment_trait_runtime.revived.insert(uid);
        let mut mods=vec![];
        if max_scale!=Fp::ONE{mods.push((crate::attributes::Attr::MaxHp,crate::attributes::FormulaItem::FinalScaler,max_scale));}
        if speed!=Fp::ZERO{mods.push((crate::attributes::Attr::AttackSpeed,crate::attributes::FormulaItem::Addition,speed));}
        if !mods.is_empty(){
            let spec=self.buffs.register(crate::buff::BuffSpec::simple("module_once_revive_attributes",crate::buff::SourceKind::Talent,None,mods));
            self.add_buff(spec,uid,Some(uid));
        }
        let post=self.world.stats[u].max_hp.mul(ratio);self.world.hp[u]=post;
        self.equipment_stage_revived(uid);
        let actor=self.world.uref(uid);
        self.emit(crate::event::Kind::StateChange,Some(actor),Some(actor),||crate::event::Payload::Raw{
            logic:serde_json::json!({"reason":"module_once_revive"}).as_object().unwrap().clone(),
            pre:serde_json::json!({"hp":0.0}).as_object().unwrap().clone(),
            post:serde_json::json!({"hp":post.to_f64()}).as_object().unwrap().clone(),
        });
        true
    }
    pub(crate) fn equipment_evade(&mut self,dst:Uid,dtype:crate::data::DamageType)->bool {
        if dtype!=crate::data::DamageType::Physical{return false;}
        if self.equipment_wave47_token_evade(dst){return true;}
        let Some(op)=self.world.op[dst as usize].as_ref() else{return false;};
        let effects=self.ops[op.template as usize].equipment_effects.clone();
        for effect in effects {
            if let Effect::PhysicalEvade{prob}=effect {
                self.rng_rolls+=1;
                if self.rng.next_f64()<prob{return true;}
            }
        }
        false
    }
    pub(crate) fn equipment_element_scale(&self,src:Option<Uid>,dst:Uid)->Fp {
        let Some(src)=src else{return Fp::ONE;};
        let Some(op)=self.world.op[src as usize].as_ref() else{return Fp::ONE;};
        self.ops[op.template as usize].equipment_effects.iter().fold(Fp::ONE,|out,e|match *e {
            Effect::ElementScale{elite,scale} if if elite {
                self.world.enemy[dst as usize].is_some_and(|e|self.level.enemies.get(e.template as usize).is_some_and(|e|e.level_type>0))
            }else{self.world.blocker[src as usize].is_some_and(|b|b.used>0)}=>out.mul(scale),
            _=>out,
        })
    }
    /// [STUB DamageToElementDamage] Use HP damage actually settled by the
    /// arts packet. Absorbed/cancelled damage does not create extra injury.
    pub(crate) fn equipment_damage_done(&mut self,src:Option<Uid>,dst:Uid,dtype:crate::data::DamageType,damage:Fp) {
        let Some(src)=src.filter(|_|dtype==crate::data::DamageType::Magical&&damage>Fp::ZERO) else{return;};
        let Some(op)=self.world.op[src as usize].as_ref() else{return;};
        let effects=self.ops[op.template as usize].equipment_effects.clone();
        self.equipment_wave47_damage_done(src,dst,damage);
        for effect in effects {
            if let Effect::BurnFromArts{ratio}=effect{self.element_add(src,dst,3,damage.mul(ratio),ratio);}
        }
    }
    pub(crate) fn equipment_token_capacity(&self,template:usize,base:u32)->u32 {
        self.ops[template].equipment_effects.iter().fold(base,|n,e|match e{
            Effect::TokenCapacity{extra}=>n.saturating_add(*extra),_=>n,
        })
    }
    /// [STUB DamageScaleByDistance/IsTargetInEPBreakRecovery] Assume linear
    /// interpolation between the board endpoints; text specifies only the cap.
    pub(crate) fn equipment_output_scale(&self,src:Option<Uid>,dst:Uid)->Fp {
        let Some(src)=src else{return Fp::ONE;};
        let Some(op)=self.world.op[src as usize].as_ref() else{return Fp::ONE;};
        self.ops[op.template as usize].equipment_effects.iter().fold(self.equipment_token_host_output_scale(src,dst).mul(self.equipment_wave47_damage_scale(Some(src),dst)),|out,e|out.mul(match *e {
            Effect::DistanceDamage{min,max,bonus}=>{
                let a=self.world.pos[src as usize];let b=self.world.pos[dst as usize];
                let dx=a.0-b.0;let dy=a.1-b.1;
                Fp::ONE+bonus.mul(((dx.mul(dx)+dy.mul(dy)).sqrt()-min).div(max-min).clamp(Fp::ZERO,Fp::ONE))
            },
            Effect::BurstDamage{scale} if self.world.element[dst as usize].until.iter().any(|&end|end>self.play_time)=>scale,
            _=>Fp::ONE,
        }))
    }
    /// [STUB ModifySp/AppendDamage] Successful ordinary hit settlement feeds
    /// the shared SP controller and a non-normal arts packet (no recursion).
    pub(crate) fn equipment_normal_hit(&mut self,src:Option<Uid>,dst:Uid,normal:bool) {
        let Some(src)=src.filter(|&s|normal&&self.world.alive[s as usize]&&self.world.side[s as usize]!=self.world.side[dst as usize]) else{return;};
        let Some(op)=self.world.op[src as usize].as_ref() else{return;};
        let effects=self.ops[op.template as usize].equipment_effects.clone();
        for effect in effects {
            match effect {
                Effect::NormalHitSp{sp,elite} if if elite {self.world.enemy[dst as usize].is_some_and(|e|self.level.enemies.get(e.template as usize).is_some_and(|t|t.level_type>0))}else{self.world.hp[dst as usize]>Fp::ZERO}=>{self.modify_entity_sp(src,sp,false,"module_normal_hit_sp");},
                Effect::NormalArts{scale} if self.world.hp[dst as usize]>Fp::ZERO=>{
                    self.deal_damage(src,dst,self.world.stats[src as usize].atk.mul(scale),crate::data::DamageType::Magical,Fp::ZERO,Fp::ZERO);
                },
                _=>{},
            }
        }
    }
    /// [STUB SetWithdrawCostRecoverRatio] The prose names the deployment's
    /// paid price, including redeploy/cost modifiers. Assume integer refunds
    /// truncate downward, as the existing manual withdrawal path does.
    pub(crate) fn equipment_paid_refund(&self,template:usize)->Option<i64> {
        self.ops[template].equipment_effects.iter().find_map(|effect|match effect {
            Effect::WithdrawPaidRatio{ratio}=>Some(((self.cards[template].paid as f64 * *ratio).floor() as i64).max(0)),
            _=>None,
        })
    }
    pub(crate) fn equipment_taken_scale(
        &self,
        src: Option<Uid>,
        dst: Uid,
        dtype: crate::data::DamageType,
    ) -> Fp {
        let module_scale=self.wave53_scale(src,dst,dtype);
        // 假设：文字条件在结算该包时检查；使用受击前 HP 和当前阻挡关系。
        let Some(op) = self.world.op[dst as usize].as_ref() else {
            return module_scale;
        };
        let mut result = module_scale.mul(self.equipment_next_taken(src,dst,dtype)).mul(self.equipment_wave47_token_taken(src,dst));
        for effect in &self.ops[op.template as usize].equipment_effects {
            let scale = match *effect {
                Effect::TakenScale { scale } => scale,
                Effect::TakenFromBlocked { scale }
                    if src.is_some_and(|s| self.world.blocked_by[s as usize] == Some(dst)) =>
                {
                    scale
                }
                Effect::PhysicalTakenAbove { ratio, scale }
                    if dtype == crate::data::DamageType::Physical
                        && self.world.hp[dst as usize]
                            > self.world.stats[dst as usize].max_hp.mul(ratio) =>
                {
                    scale
                }
                _ => Fp::ONE,
            };
            result = result.mul(scale);
        }
        result
    }
    pub(crate) fn equipment_heal_scale(&self, src: Option<Uid>, dst: Uid) -> Fp {
        let Some(src) = src.filter(|&s| self.world.alive[s as usize]) else {
            return Fp::ONE;
        };
        let Some(op) = self.world.op[src as usize].as_ref() else {
            return Fp::ONE;
        };
        let mut scale = Fp::ONE;
        for effect in &self.ops[op.template as usize].equipment_effects {
            match *effect {
                Effect::HealBelow { ratio, scale: s }
                    if self.world.hp[dst as usize]
                        < self.world.stats[dst as usize].max_hp.mul(ratio) =>
                {
                    scale = scale.mul(s)
                }
                Effect::HealGround { scale: s }
                    if self.world.op[dst as usize]
                        .as_ref()
                        .and_then(|o| self.level.tile(o.tile))
                        .is_some_and(|t| t.height_type == 0) =>
                {
                    scale = scale.mul(s)
                }
                _ => {}
            }
        }
        scale
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    // TEXT uniequip_002_deepcl cnt "召唤物持有上限+3"
    // TEXT uniequip_002_ling cnt "召唤物持有上限+3"
    #[test]
    fn equipment_capacity_changes_shared_recharge_cap_but_not_initial_cards() {
        use crate::{data::GameData,event::JsonlSink,snapshot::Snapshot};
        let d=GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap();
        for (id,key,initial) in [("char_110_deepcl","uniequip_002_deepcl",4),("char_2023_ling","uniequip_002_ling",5)] {
            let mut snap:Snapshot=serde_json::from_str(include_str!("../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json")).unwrap();
            snap.squad=vec![serde_json::from_value(serde_json::json!({"charId":id,"evolvePhase":2,"level":d.character_table[id]["phases"][2]["maxLevel"],"currentEquip":serde_json::json!({"key":key,"level":3}).to_string()})).unwrap()];
            let mut order=snap.deploy_script[0].clone();order.char_id=id.into();order.tick=0;order.col=6;snap.deploy_script=vec![order];snap.skill_script.clear();
            let mut b=Battle::new(&d,&snap,JsonlSink::new(vec![]),false).unwrap();b.cost=999;b.sched.done=true;
            for _ in 0..90 {b.tick();if !b.live_ops.is_empty(){break;}}
            let o=b.live_ops[0];assert_eq!(b.crowd_summon_stock(o),initial);
            b.summon_gain(o,100);assert_eq!(b.crowd_summon_stock(o),initial+3);
            b.summon_gain(o,1);assert_eq!(b.crowd_summon_stock(o),initial+3);
            b.literal_summon_stock_config(o,initial,initial,4);
            b.summon_gain(o,100);assert_eq!(b.crowd_summon_stock(o),initial+3);
        }
    }
}
