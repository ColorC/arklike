//! [STUB AuraAbility] Recipient Buffs leave immediately on range/side/filter
//! changes and are released with their owning skill. Healing uses normal HP
//! and elemental recovery; shields use the ordinary damage absorber.
use crate::{attributes::{Attr,FormulaItem},battle::Battle,buff::{self,BuffSpec,SourceKind},data::DamageType,event::Sink,fp::Fp,prefab_other_ak_support::{Kind,Plan},world::{Uid,World}};
use std::collections::BTreeMap;
#[derive(Default)]pub(crate) struct Runtime {states:BTreeMap<Uid,State>}
struct State {held:BTreeMap<(Uid,&'static str),u32>,next:Fp}
impl<S:Sink> Battle<S> {
    pub(super) fn other_support_cast(&mut self,o:Uid,p:&Plan){
        let mut s=State{held:BTreeMap::new(),next:self.play_time+Fp::ONE};
        if !p.mods.is_empty(){if let Some(b)=self.literal_cc_modifier(o,o,"literal_other_support_self",None,p.mods.clone()){s.held.insert((o,"self"),b);}}
        self.other_ak_support_runtime.states.insert(o,s);self.other_support_sync(o,p);self.rebuild_range(o);
    }
    pub(super) fn other_support_finish(&mut self,o:Uid){if let Some(s)=self.other_ak_support_runtime.states.remove(&o){for b in s.held.into_values(){if !self.buffs.insts[b as usize].finished{self.remove_buff(b,"literal_other_support_end");}}}}
    fn other_support_friends(&self,o:Uid)->Vec<Uid>{self.live_ops.iter().copied().filter(|&t|self.world.alive[t as usize]&&self.target_side_matches(o,t,1)&&self.world.abnormal[t as usize]&buff::ABN_ALLY_TARGET_FREE==0).collect()}
    fn other_support_sync(&mut self,o:Uid,p:&Plan){
        let mut desired:Vec<((Uid,&'static str),Vec<(Attr,FormulaItem,Fp)>)>=vec![];
        for t in self.other_support_friends(o){
            let op=self.world.op[t as usize].as_ref();let actual=self.world.unit_meta[t as usize].actual_character&&self.world.unit_meta[t as usize].token_host.is_none();
            let in_range=self.multi_target_in_range(o,t);
            match p.kind {
                Kind::Caster|Kind::Medic=>{let profession=if p.kind==Kind::Caster{"CASTER"}else{"MEDIC"};if actual&&op.is_some_and(|a|self.ops[a.template as usize].profession==profession){desired.push(((t,"profession"),vec![(Attr::Atk,FormulaItem::Multiplier,p.v("atk"))]));}}
                Kind::Defense=>{let a=World::cell_of(self.world.pos[o as usize]);let b=World::cell_of(self.world.pos[t as usize]);if t!=o&&(a.row-b.row).abs()+(a.col-b.col).abs()==1{desired.push(((t,"defense"),vec![(Attr::Def,FormulaItem::Multiplier,p.v("bison_s_2[ally].def"))]));}}
                Kind::Resistance=>if in_range {desired.push(((t,"resistance"),vec![(Attr::OneMinusStatusResistance,FormulaItem::FinalScaler,Fp::ONE+p.v("one_minus_status_resistance"))]));},
                Kind::InspireAtk|Kind::InspireDef=>if in_range {
                    desired.push(((t,"block"),vec![(Attr::BlockCnt,FormulaItem::Addition,p.v("block_cnt"))]));
                    // Native FilterBuffTargetValidator excludes the bard's
                    // inspiration exclusion marker. Other bards keep block
                    // changes but cannot receive inspiration.
                    if t!=o&&op.is_none_or(|a|self.ops[a.template as usize].sub_profession!="bard"){
                        if p.kind==Kind::InspireAtk{desired.push(((t,"inspire_atk"),vec![(Attr::Atk,FormulaItem::FinalAddition,self.world.stats[o as usize].atk.mul(p.v("atk")))]));}
                        else{desired.push(((t,"inspire_def"),vec![(Attr::Def,FormulaItem::FinalAddition,self.world.stats[o as usize].def.mul(p.v("def")))]));desired.push(((t,"inspire_hp"),vec![(Attr::MaxHp,FormulaItem::FinalAddition,self.world.stats[o as usize].max_hp.mul(p.v("max_hp")))]));}
                    }
                },_=>{}
            }
        }
        let mut s=self.other_ak_support_runtime.states.remove(&o).unwrap();
        let stale:Vec<_>=s.held.keys().copied().filter(|k|k.1!="self"&&!desired.iter().any(|(d,_)|d==k)).collect();
        for k in stale{self.remove_buff(s.held.remove(&k).unwrap(),"literal_other_support_leave");}
        for (key,mods) in desired{
            if s.held.get(&key).is_some_and(|&b|!self.buffs.insts[b as usize].finished&&self.buffs.spec_of(b).mods==mods){continue;}
            if let Some(b)=s.held.remove(&key){self.remove_buff(b,"literal_other_support_refresh");}
            let name=match key.1{"inspire_atk"=>"inspire_atk","inspire_def"=>"inspire_def","inspire_hp"=>"inspire_hp",_=>key.1};
            let name=if key.1.starts_with("inspire_"){name.to_string()}else{format!("{}:{name}",p.key)};
            let mut spec=BuffSpec::simple(name,SourceKind::Skill,None,mods.clone());
            if key.1.starts_with("inspire_"){spec.priority=mods[0].2.mul(Fp::from_int(1000)).floor_int();}
            let spec=self.buffs.register(spec);if let Some(b)=self.add_buff(spec,key.0,Some(o)){s.held.insert(key,b);}
        }
        self.other_ak_support_runtime.states.insert(o,s);
    }
    pub(super) fn other_support_tick(&mut self,o:Uid,p:&Plan){
        self.other_support_sync(o,p);
        if !self.support_kind(o,crate::trait_support::Kind::Bard)&&matches!(p.kind,Kind::InspireAtk|Kind::InspireDef)&&self.play_time>=self.other_ak_support_runtime.states[&o].next{
            self.other_ak_support_runtime.states.get_mut(&o).unwrap().next+=Fp::ONE;
            for t in self.other_support_friends(o){if self.multi_target_in_range(o,t)&&self.world.abnormal[t as usize]&buff::ABN_HEAL_FREE==0{self.heal(o,t,self.world.stats[o as usize].atk.mul(p.v("attack@atk_to_hp_recovery_ratio")));}}
        }
    }
    pub(super) fn other_support_attack(&mut self,o:Uid,p:&Plan)->bool{
        if p.kind==Kind::Caster{return false;}
        if matches!(p.kind,Kind::Defense|Kind::InspireAtk|Kind::InspireDef){return true;}
        if !self.normal_attack_ready(o,false,false){return true;}
        let mut ts:Vec<_>=self.other_support_friends(o).into_iter().filter(|&t|self.multi_target_in_range(o,t)&&self.world.abnormal[t as usize]&buff::ABN_HEAL_FREE==0&&(self.world.hp[t as usize]<self.world.stats[t as usize].max_hp||p.kind==Kind::ElementHeal&&self.world.element[t as usize].bar[1..].iter().any(|&b|b>Fp::ZERO))).collect();
        ts.sort_by_key(|&t|(if p.kind==Kind::ElementHeal{-self.world.element[t as usize].bar[1..].iter().copied().fold(Fp::ZERO,|a,b|a+b)}else{Fp::ZERO},self.world.hp[t as usize].div(self.world.stats[t as usize].max_hp),t));
        ts.truncate(p.targets);if ts.is_empty(){return true;}
        let atk=self.world.stats[o as usize].atk;
        for &t in &ts{
            self.heal(o,t,atk);
            if p.kind==Kind::ElementHeal{self.healing_element(o,t,atk.mul(p.element.expect("bound element recovery")));}
            if p.kind==Kind::BarrierHeal{let amount=atk.mul(p.v("attack@scale"));self.grant_healing_shield(o,t,amount,amount,Fp::from_raw(i64::MAX)-self.play_time,Some(DamageType::Magical));}
            if p.kind==Kind::SplashHeal{let centre=self.world.pos[t as usize];for a in self.other_support_friends(o){let pos=self.world.pos[a as usize];if a!=t&&(pos.0-centre.0).abs()<=Fp::ONE&&(pos.1-centre.1).abs()<=Fp::ONE&&self.world.abnormal[a as usize]&buff::ABN_HEAL_FREE==0{self.heal(o,a,atk.mul(p.v("attack@scale")));}}}
        }
        self.world.op_cast[o as usize]=None;self.world.op_state[o as usize]=crate::systems::combat::OP_IDLE;self.world.attack[o as usize].as_mut().unwrap().timer.next();self.gain_sp(o,2);true
    }
}
