//! [STUB ActiveBuffAbility] Support text runs on normal skill, card, Buff,
//! heal, attack and damage settlement paths. No operator identity dispatch.
use crate::{attributes::{Attr,FormulaItem},battle::Battle,buff::{BuffSpec,SourceKind},
    data::{Cell,DamageType},event::Sink,fp::Fp,prefab_active_lp_support::{Kind,Plan},world::{Uid,World}};
use std::collections::BTreeMap;

#[derive(Default)]pub(crate) struct Runtime {
    states:BTreeMap<Uid,State>,card_hp:BTreeMap<usize,CardHp>,glass:BTreeMap<(Uid,Uid),Fp>,
}
struct State {start:Fp,given:i64,held:BTreeMap<(Uid,&'static str),(Vec<(Attr,FormulaItem,Fp)>,u32)>}
struct CardHp {count:i64,ratio:Fp,buff:Option<u32>}
impl<S:Sink> Battle<S> {
    pub(crate) fn small_a_card_hp_stacks(&self,card:usize)->i64{self.active_lp_support_runtime.card_hp.get(&card).map_or(0,|c|c.count)}

    fn active_lp_support_plan(&self,owner:Uid)->Option<Plan>{
        // Tokens and ordinary non-skill allies do not inherit their host's
        // selected-skill talent controller merely by sharing a template.
        self.world.op.get(owner as usize)?.as_ref()?.skill.as_ref()?;
        self.active_buff_text_plan(owner)?.lp_support.clone()
    }
    fn active_lp_support_running(&self,owner:Uid)->bool{self.skill_state(owner).is_some_and(|s|s.active.is_some())}
    fn active_lp_support_gain(&mut self,owner:Uid,n:i64){
        if n<=0{return;}let pre=self.cost;self.cost=(pre+n).min(self.level.options.max_cost.max(pre));
        self.emit_cost_change(Some(owner),"literal_lp_support",pre,self.cost);
    }
    pub(super) fn cast_active_lp_support(&mut self,owner:Uid,p:&Plan){
        self.active_lp_support_runtime.states.insert(owner,State{start:self.play_time,given:0,held:BTreeMap::new()});
        if p.kind==Kind::DeckRightmost {
            self.active_lp_support_gain(owner,p.v("cost").floor_int());
            // Assumption: the deck is displayed in descending price order. Equal-cost
            // cards retain squad order; its rightmost cards are selected first.
            let mut deck:Vec<_>=(0..self.n_squad).filter(|&i|self.cards[i].on_field.is_none()).collect();
            deck.sort_by_key(|&i|(self.card_cost(i),std::cmp::Reverse(i)));
            for i in deck.into_iter().take(p.v("cnt").floor_int().max(0) as usize){self.ops[i].card_cost_delta+=p.v("value").floor_int();}
        }
        if p.kind==Kind::DeckVigor {
            let deck:Vec<_>=(0..self.n_squad).filter(|&i|self.cards[i].on_field.is_none()&&matches!(self.ops[i].profession.as_str(),"TANK"|"SUPPORT")).collect();
            for i in deck {
                self.ops[i].card_cost_delta+=p.v("cost_decrease").floor_int();
                let c=self.active_lp_support_runtime.card_hp.entry(i).or_insert(CardHp{count:0,ratio:p.v("max_hp"),buff:None});
                c.count=(c.count+1).min(p.v("max_stack_cnt").floor_int());c.ratio=p.v("max_hp");
            }
        }
        self.tick_active_lp_support();
    }
    pub(crate) fn active_lp_support_deploy(&mut self,owner:Uid){
        let Some(i)=self.world.op[owner as usize].as_ref().map(|o|o.template as usize)else{return;};
        let Some(c)=self.active_lp_support_runtime.card_hp.get(&i)else{return;};
        let ratio=c.ratio.mul(Fp::from_int(c.count));
        let spec=self.buffs.register(BuffSpec::simple("literal_deck_vigor",SourceKind::Skill,None,vec![(Attr::MaxHp,FormulaItem::Multiplier,ratio)]));
        let old=self.world.stats[owner as usize].max_hp;
        let buff=self.add_buff(spec,owner,Some(owner));
        self.active_lp_support_runtime.card_hp.get_mut(&i).unwrap().buff=buff;
        // The card receives its maximum HP before entering the battlefield.
        self.world.hp[owner as usize]+=self.world.stats[owner as usize].max_hp-old;
    }
    pub(crate) fn active_lp_support_unit_finish(&mut self,owner:Uid){
        if let Some(i)=self.world.op[owner as usize].as_ref().map(|o|o.template as usize){self.active_lp_support_runtime.card_hp.remove(&i);}
        self.active_lp_support_runtime.glass.retain(|&(o,t),_|o!=owner&&t!=owner);
    }
    fn active_lp_support_targets(&self,owner:Uid,abnormal:bool)->Vec<Uid>{
        let mut targets:Vec<_>=self.live_ops.iter().copied().filter(|&t|self.world.alive[t as usize]
            &&self.world.side[t as usize]==self.world.side[owner as usize]&&self.active_extra_scope(owner,t)
            &&self.world.hp[t as usize]<self.world.stats[t as usize].max_hp
            &&(t==owner||self.world.abnormal[t as usize]&(crate::buff::ABN_HEAL_FREE|crate::buff::ABN_ALLY_TARGET_FREE)==0)).collect();
        let abnormal_mask=crate::buff::ABN_STUNNED|crate::buff::ABN_FROZEN|crate::buff::ABN_COLD|crate::buff::ABN_SLEEP|crate::buff::ABN_UNMOVABLE|crate::buff::ABN_PALSY|crate::buff::ABN_FEARED|crate::buff::ABN_LEVITATE;
        targets.sort_by_key(|&t|(abnormal&&self.world.abnormal[t as usize]&abnormal_mask==0,self.world.hp[t as usize].div(self.world.stats[t as usize].max_hp),t));targets
    }
    pub(super) fn active_lp_support_attack(&mut self,owner:Uid,p:&Plan)->bool{
        if !matches!(p.kind,Kind::ExtraHeal|Kind::DedicatedHeal|Kind::AbnormalHeal|Kind::RangedGuard|Kind::ChainHeal|Kind::ConvertHeal){return false;}
        let mut targets=self.active_lp_support_targets(owner,p.kind==Kind::AbnormalHeal);
        if targets.is_empty(){return true;}
        let atk=self.world.stats[owner as usize].atk;
        if p.kind==Kind::ChainHeal {
            let active=self.active_lp_support_running(owner);
            let count=(p.tr("attack@chain.max_target")+if active{p.v("attack@chain.extra_value")}else{Fp::ZERO}).floor_int().max(1) as usize;
            let mut previous=targets.remove(0);let mut scale=Fp::ONE;
            // Only the first heal requires the operator's attack range.
            // Subsequent hops use the projectile's authored range around
            // the last recipient and can reach beyond the original range.
            targets=self.live_ops.iter().copied().filter(|&t|t!=previous&&self.world.alive[t as usize]
                &&self.world.side[t as usize]==self.world.side[owner as usize]
                &&self.world.hp[t as usize]<self.world.stats[t as usize].max_hp
                &&(t==owner||self.world.abnormal[t as usize]&(crate::buff::ABN_HEAL_FREE|crate::buff::ABN_ALLY_TARGET_FREE)==0)).collect();
            for n in 0..count {
                let low=self.world.hp[previous as usize]<self.world.stats[previous as usize].max_hp.mul(if active{p.v("talent@hp_ratio")}else{p.t("hp_ratio")});
                self.heal(owner,previous,atk.mul(scale)+if low{p.t("value")}else{Fp::ZERO});
                if n+1==count{break;}
                let pos=self.world.pos[previous as usize];
                let cell=World::cell_of(pos);
                let Some((idx,_))=targets.iter().enumerate().filter(|(_,t)|{let c=World::cell_of(self.world.pos[**t as usize]);p.jump_grids.contains(&(c.row-cell.row,c.col-cell.col))}).min_by_key(|(_,t)|(self.world.hp[**t as usize].div(self.world.stats[**t as usize].max_hp),**t))else{break;};
                previous=targets.remove(idx);scale=scale.mul(p.tr("attack@chain.atk_scale"));
            }
        }else{
            targets.truncate(if p.kind==Kind::ExtraHeal{2}else{1});
            for t in targets{self.heal(owner,t,atk.mul(if p.kind==Kind::RangedGuard{self.support_trait(owner).map_or(p.tr("heal_scale"),|t|t.value)}else{Fp::ONE}));}
        }
        let u=owner as usize;self.world.op_cast[u]=None;self.world.op_state[u]=crate::systems::combat::OP_IDLE;
        self.world.attack[u].as_mut().unwrap().timer.next();true
    }
    pub(crate) fn active_lp_support_chain_attack(&mut self,owner:Uid)->bool{
        let Some(p)=self.active_lp_support_plan(owner).filter(|p|p.kind==Kind::ChainHeal)else{return false;};
        if !self.normal_attack_ready(owner,false,false){return true;}
        self.active_lp_support_attack(owner,&p)
    }
    pub(crate) fn active_lp_support_damage_done(&mut self,source:Option<Uid>,target:Uid,amount:Fp){
        let Some(owner)=source.filter(|&s|s!=target&&self.active_lp_support_running(s))else{return;};
        let Some(p)=self.active_lp_support_plan(owner).filter(|p|p.kind==Kind::DamageHeal)else{return;};
        if amount<=Fp::ZERO||self.world.side[owner as usize]==self.world.side[target as usize]{return;}
        let mut targets=self.active_lp_support_targets(owner,false);targets.truncate(p.v("attack@max_target").floor_int().max(0) as usize);
        for t in targets{self.heal(owner,t,amount.mul(p.v("attack@heal_scale")));}
    }
    fn active_lp_support_mod(&mut self,owner:Uid,target:Uid,key:&'static str,mods:Vec<(Attr,FormulaItem,Fp)>){
        let k=(target,key);
        let old=self.active_lp_support_runtime.states.get_mut(&owner).unwrap().held.remove(&k);
        if let Some((values,id))=old{
            if values==mods&&!self.buffs.insts[id as usize].finished{
                self.active_lp_support_runtime.states.get_mut(&owner).unwrap().held.insert(k,(values,id));return;
            }
            self.remove_buff(id,"literal_lp_refresh");
        }
        if mods.is_empty(){return;}
        let spec=self.buffs.register(BuffSpec::simple(key,SourceKind::Skill,None,mods.clone()));
        if let Some(id)=self.add_buff(spec,target,Some(owner)){self.active_lp_support_runtime.states.get_mut(&owner).unwrap().held.insert(k,(mods,id));}
    }
    fn active_lp_support_front(&self,owner:Uid)->Uid{
        let op=self.world.op[owner as usize].as_ref().unwrap();let (r,c)=crate::systems::deploy::rotate(0,1,op.range_dir);
        let cell=Cell{row:op.tile.row+r,col:op.tile.col+c};
        if self.level.tile(cell).is_some_and(|t|t.buildable&1!=0){
            if let Some(t)=self.live_ops.iter().copied().find(|&t|t!=owner&&self.world.alive[t as usize]&&self.world.side[t as usize]==self.world.side[owner as usize]
                &&self.world.unit_meta[t as usize].token_host.is_none()&&self.world.op[t as usize].is_some()&&World::cell_of(self.world.pos[t as usize])==cell){return t;}
        }owner
    }
    pub(crate) fn tick_active_lp_support(&mut self){
        let owners:Vec<_>=self.active_lp_support_runtime.states.keys().copied().collect();
        for owner in owners{
            if !self.active_lp_support_running(owner)||!self.world.alive[owner as usize]{continue;}
            let Some(p)=self.active_lp_support_plan(owner)else{continue;};
            if matches!(p.kind,Kind::DeckVigor|Kind::TokenBuff){
                let total=p.v(if p.kind==Kind::DeckVigor{"value"}else{"fake_cost"}).floor_int();
                let state=self.active_lp_support_runtime.states.get_mut(&owner).unwrap();
                let elapsed=(self.play_time-state.start).max(Fp::ZERO).min(p.duration);
                let amount=Fp::from_int(total).mul(elapsed.div(p.duration)).floor_int();
                let delta=amount-state.given;state.given=amount;self.active_lp_support_gain(owner,delta);
            }
            let mut desired:Vec<(Uid,&'static str,Vec<(Attr,FormulaItem,Fp)>)>=vec![];
            if p.kind==Kind::TokenBuff{
                for t in self.live_ops.clone(){if self.world.alive[t as usize]&&self.world.unit_meta[t as usize].token_host==Some(owner){desired.push((t,"literal_flowing_skill",vec![(Attr::Atk,FormulaItem::Multiplier,p.v("atk")),(Attr::AttackSpeed,FormulaItem::Addition,p.v("attack_speed"))]));}}
            }
            if p.kind==Kind::FrontVigor{
                self.refresh_global_talents();
                let t=self.active_lp_support_front(owner);
                let peak=if self.world.hp[t as usize]>self.world.stats[t as usize].max_hp.mul(p.v("attack@peak_performance.hp_ratio")){p.v("attack@peak_performance.atk")}else{Fp::ZERO};
                // 精力充沛 uses the strongest active grant. Account for an
                // existing native first-talent grant instead of adding it twice.
                let existing=self.buffs.by_owner[t as usize].iter().filter_map(|&b|{
                    let inst=&self.buffs.insts[b as usize];let spec=self.buffs.spec_of(b);
                    (!inst.finished&&inst.enabled&&spec.key.starts_with("peak_performance")).then_some(spec)
                }).flat_map(|s|s.mods.iter()).filter(|(a,f,_)|*a==Attr::Atk&&*f==FormulaItem::Multiplier).fold(Fp::ZERO,|s,(_,_,v)|s+*v);
                let peak=(peak-existing).max(Fp::ZERO);
                desired.push((t,"literal_front_vigor",vec![(Attr::Def,FormulaItem::Multiplier,p.v("attack@def")),(Attr::BlockCnt,FormulaItem::Addition,p.v("attack@block_cnt")),(Attr::Atk,FormulaItem::Multiplier,peak)]));
            }
            let stale:Vec<_>=self.active_lp_support_runtime.states[&owner].held.keys().copied().filter(|k|!desired.iter().any(|(t,key,_)|(*t,*key)==*k)).collect();
            for k in stale{let (_,b)=self.active_lp_support_runtime.states.get_mut(&owner).unwrap().held.remove(&k).unwrap();self.remove_buff(b,"literal_lp_scope_leave");}
            for (t,key,mods) in desired{self.active_lp_support_mod(owner,t,key,mods);}
        }
    }
    pub(crate) fn active_lp_support_damage(&mut self,source:Option<Uid>,target:Uid,dtype:DamageType,mut amount:Fp)->Fp{
        let owners=self.live_ops.clone();
        let mut shelter=Fp::ZERO;
        let mut walls=vec![];
        for owner in owners{
            if !self.world.alive[owner as usize]{continue;}
            let Some(p)=self.active_lp_support_plan(owner)else{continue;};
            let running=self.active_lp_support_running(owner);
            if p.kind==Kind::RangedGuard{
                let threshold=if running{p.v("talent@hp_ratio")}else{p.t("hp_ratio")};
                if self.world.side[target as usize]==self.world.side[owner as usize]&&self.active_extra_scope(owner,target)
                    &&self.world.hp[target as usize]<self.world.stats[target as usize].max_hp.mul(threshold){shelter=shelter.max(p.t("damage_resistance"));}
                let ranged=source.is_some_and(|s|self.world.enemy[s as usize].is_some_and(|e|e.apply_way!=0)
                    ||self.world.op[s as usize].as_ref().is_some_and(|o|!o.melee));
                if target==owner&&running&&dtype==DamageType::Physical&&ranged&&self.active_extra_roll(p.v("prob")){amount=Fp::ZERO;}
            }
            if p.kind==Kind::GlassAura&&self.world.side[target as usize]==self.world.side[owner as usize]
                &&(target==owner||running&&self.active_extra_scope(owner,target))&&!(target==owner&&self.small_c_owns_glass(owner)){walls.push((owner,p));}
        }
        // Mitigation precedes a wall's damage threshold; neither deployment
        // order nor a later resisted packet may accidentally shatter a wall.
        if matches!(dtype,DamageType::Physical|DamageType::Magical){amount=amount.mul(Fp::ONE-shelter);}
        for (owner,p) in walls{
            if amount<=Fp::ZERO{break;}
            let ready=*self.active_lp_support_runtime.glass.entry((owner,target)).or_insert(Fp::ZERO);
            if self.play_time<ready{continue;}
            if amount<=p.t("value"){amount=Fp::ZERO;continue;}
            self.active_lp_support_runtime.glass.insert((owner,target),self.play_time+p.t("interval"));
            let origin=World::cell_of(self.world.pos[target as usize]);
            // The borrowed talent explodes at its bearer and uses the skill
            // owner's attack, matching the talent's authored source.
            for e in self.live_hostiles(){
                let c=World::cell_of(self.world.pos[e as usize]);
                if self.world.alive[e as usize]&&p.talent_grids.contains(&(c.row-origin.row,c.col-origin.col)){
                    self.deal_damage(owner,e,self.world.stats[owner as usize].atk.mul(p.t("atk_scale")),DamageType::Magical,Fp::ZERO,Fp::ZERO);
                    self.literal_cc_status(owner,e,"stun",p.t("stun"));
                }
            }
        }
        amount
    }
    pub(super) fn finish_active_lp_support(&mut self,owner:Uid,why:&str){
        if let Some(s)=self.active_lp_support_runtime.states.remove(&owner){
            if why=="time_up"{if let Some(p)=self.active_lp_support_plan(owner).filter(|p|matches!(p.kind,Kind::DeckVigor|Kind::TokenBuff)){
                self.active_lp_support_gain(owner,p.v(if p.kind==Kind::DeckVigor{"value"}else{"fake_cost"}).floor_int()-s.given);
            }}
            for (_,(_,id))in s.held{self.remove_buff(id,"literal_lp_skill_end");}
        }
        // Shared aura recipients lose the loaned wall when the skill ends;
        // the owner's independent first talent keeps its cooldown.
        self.active_lp_support_runtime.glass.retain(|&(o,t),_|o!=owner||t==owner);
    }
}
