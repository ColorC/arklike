//! [STUB AuraAbility] Live range, target, packet and lifecycle consumers.
use crate::{attributes::{Attr,FormulaItem},battle::Battle,buff::{self,BuffSpec,SourceKind},data::DamageType,event::Sink,fp::Fp,talent_aura::{Kind,Plan},world::{Uid,World}};
use std::collections::{BTreeMap,BTreeSet};
use crate::evidence::{EffectCondition, AttributeBinding, AttributeOperation};
type HeldKey=(Uid,usize,Uid,u8);
#[derive(Default)]
pub(crate) struct Runtime {
    held:BTreeMap<HeldKey,u32>,
    entered:BTreeMap<(Uid,usize,Uid),Fp>,
    stacks:BTreeMap<(Uid,usize),u32>,
    previous:BTreeMap<(Uid,usize,Uid),u32>,
    cooldown:BTreeMap<(Uid,usize,Uid),Fp>,
    next:BTreeMap<(Uid,usize),Fp>,
    shields:BTreeMap<Uid,(u32,Fp)>,
    slow:BTreeMap<(Uid,usize,Uid),(Fp,Fp)>,
    fever:Fp,
    fever_until:Fp,
    remnants:BTreeMap<usize,Uid>,
    watch:BTreeMap<(Uid,Uid),Fp>,
    wanted:BTreeSet<(Uid,Uid)>,
    banners:BTreeMap<Uid,(Fp,Fp)>,
    fever_units:BTreeSet<Uid>,
    fever_members:BTreeSet<String>,
    reveals:BTreeMap<Uid,u32>,
}
#[cfg(all(test, feature = "repo-tests"))]
impl Runtime {
    /// The talent shield charges `t` holds (tests).
    pub(crate) fn shield(&self,t:Uid)->u32{self.shields.get(&t).map_or(0,|s|s.0)}
}
impl<S:Sink> Battle<S>{
    pub fn aura_plans(&self,o:Uid)->Vec<Plan>{self.world.op.get(o as usize).and_then(Option::as_ref).map_or_else(Vec::new,|c|self.ops[c.template as usize].aura_talents.clone())}
    fn aura_sources(&self)->Vec<(Uid,usize,Plan)>{
        let mut out:Vec<_>=self.live_ops.iter().copied().filter(|o|self.world.alive[*o as usize]).flat_map(|o|self.aura_plans(o).into_iter().enumerate().filter(move |(_,p)|!self.aura_skill_owns(o,p)).map(move |(i,p)|(o,i,p))).collect();
        for &o in self.aura_talent_runtime.remnants.values(){out.extend(self.aura_plans(o).into_iter().enumerate().filter(|(_,p)|p.kind==Kind::Sentinel).map(|(i,p)|(o,i,p)));}out
    }
    // Existing skill hosts already install their scaled talent while active.
    // Keep a single owner for those clauses rather than adding a second Buff.
    fn aura_skill_owns(&self,o:Uid,p:&Plan)->bool{
        let Some(s)=self.world.op[o as usize].as_ref().and_then(|c|self.ops[c.template as usize].skill.as_ref()).and_then(|s|s.prefab.as_ref())else{return false;};
        if self.aura_active(o)&&matches!(p.kind,Kind::AdjacentSpeed|Kind::HitRate)&&s.talent_probability_cost.as_ref().is_some_and(|p|p.kind==crate::talent_probability_cost::Kind::TalentAuraHitrate){return true;}
        let Some(s)=s.active_buff_text.as_ref()else{return false;};
        p.kind==Kind::HpGuard&&s.recovery.as_ref().is_some_and(|p|p.kind==crate::prefab_active_recovery::Kind::Drone)
            ||p.kind==Kind::MaxHpElement&&self.aura_active(o)&&s.extra.as_ref().is_some_and(|p|p.kind==crate::prefab_active_extra::Kind::ElementVolley)
    }
    pub fn aura_contains(&self,o:Uid,t:Uid,p:&Plan)->bool{
        let Some(op)=self.world.op[o as usize].as_ref() else{return false;};
        let cell=World::cell_of(self.world.pos[t as usize]);
        if p.kind==Kind::Composed&&self.aura_extended_range(o,t){return true;}
        if p.kind==Kind::Banner{if let Some(&pos)=self.aura_talent_runtime.banners.get(&o){let origin=World::cell_of(pos);return p.grids.as_ref().is_some_and(|g|g.iter().any(|&(r,c)|cell.row==origin.row+r&&cell.col==origin.col+c));}}
        if let Some(g)=&p.grids {
            let origin=World::cell_of(self.world.pos[o as usize]);
            return g.iter().any(|&(r,c)|{let (r,c)=super::deploy::rotate(r,c,op.range_dir);cell.row==origin.row+r&&cell.col==origin.col+c});
        }
        if p.kind==Kind::SeaAttack && self.passive_token_range(o,t){return true;}
        if cell.row<0||cell.col<0||cell.row>=self.level.height||cell.col>=self.level.width{return false;}
        let bit=(cell.row*self.level.width+cell.col) as usize;
        op.range_bits.get(bit/64).is_some_and(|b|b&(1u64<<(bit%64))!=0)
    }
    fn aura_live(&self,o:Uid,p:&Plan)->bool{
        (self.world.alive[o as usize]||self.aura_talent_runtime.remnants.values().any(|&a|a==o))&&(!matches!(p.kind,Kind::AirTaunt|Kind::FlatGuard|Kind::DeployElement)||self.world.op[o as usize].as_ref().is_some_and(|c|self.play_time-c.deployed_at<p.v("duration")))
    }
    fn aura_hp(&self,t:Uid)->Fp{self.world.hp[t as usize].div(self.world.stats[t as usize].max_hp.max(Fp::ONE))}
    fn aura_ally(&self,o:Uid,t:Uid)->bool{self.world.alive[t as usize]&&self.world.side[t as usize]==self.world.side[o as usize]}
    fn aura_enemy(&self,o:Uid,t:Uid)->bool{self.world.alive[t as usize]&&self.world.side[t as usize]!=self.world.side[o as usize]&&self.world.enemy[t as usize].is_some()}
    fn aura_char(&self,t:Uid)->bool{self.world.unit_meta[t as usize].actual_character&&!self.world.unit_meta[t as usize].predefined}
    fn aura_melee(&self,t:Uid)->bool{self.world.op[t as usize].as_ref().is_some_and(|c|self.ops[c.template as usize].melee)}
    fn aura_prof(&self,t:Uid,p:&[&str])->bool{self.world.op[t as usize].as_ref().is_some_and(|c|p.contains(&self.ops[c.template as usize].profession.as_str()))}
    fn aura_flying(&self,t:Uid)->bool{self.world.enemy[t as usize].is_some_and(|e|e.flying)||self.world.motion[t as usize].mode==1}
    fn aura_elite(&self,t:Uid)->bool{self.world.enemy[t as usize].is_some_and(|e|self.level.enemies[e.template as usize].level_type>0)}
    fn aura_active(&self,o:Uid)->bool{self.skill_state(o).is_some_and(|s|s.active.is_some())}
    fn aura_tag(&self,t:Uid,tag:&str,p:&Plan)->bool{self.world.unit_meta[t as usize].filter_tags.iter().any(|x|x==tag)||p.groups.get(tag).is_some_and(|ids|ids.contains(&self.world.unit_meta[t as usize].id))}
    pub(crate) fn aura_mod(&mut self,key:HeldKey,mods:Vec<(Attr,FormulaItem,Fp)>,immune:u32,wanted:&mut BTreeSet<HeldKey>){
        if mods.is_empty()&&immune==0{return;} wanted.insert(key);
        if let Some(&id)=self.aura_talent_runtime.held.get(&key){
            let spec=self.buffs.spec_of(id);
            if !self.buffs.insts[id as usize].finished&&spec.mods==mods&&spec.abnormal_immune==immune{return;}
            self.remove_buff(id,"aura_text_change");
        }
        let mut spec=BuffSpec::simple(&format!("aura_text:{}:{}:{}",key.0,key.1,key.3),SourceKind::Talent,None,mods);
        if self.evidence.is_some() { if let Some(p) = self.aura_plans(key.0).get(key.1).filter(|p| p.kind == Kind::BurstAttack && !p.bb.contains_key("max_stack_cnt")) {
            spec.evidence = self.talent_effect_binding(key.0, &p.candidate, "FilterEPBreakRecoveryType").map(|mut b| {
                let active = self.world.registered_units.iter().copied().any(|t| self.aura_enemy(key.0, t)
                    && self.aura_contains(key.0, t, p) && self.world.element[t as usize].until[4] > self.play_time);
                b.condition = Some(EffectCondition::flag("live_enemy_in_range_apoptosis_burst", active));
                b.attributes.push(AttributeBinding { attribute: Attr::Atk, formula: FormulaItem::Multiplier,
                    keys: vec!["atk".into()], operation: AttributeOperation::Gate });
                b
            });
        } }
        spec.independent_source=true;spec.abnormal_immune=immune;
        // [STUB AuraAbility] Reveal/Sentinel grant native INVISIBLE immunity
        // (flag 9), so ordinary CheckAbnormalFlag queries keep its real source.
        spec.native_abnormal_immune=match immune {0=>Ok(0),buff::ABN_INVISIBLE=>Ok(1i64<<9),other=>Err(format!("text aura native immunity source {other:#x} unhandled"))};
        // The scout and its owner carry the same slow; overlapping coverage
        // preserves one copy instead of doubling its stated percentage.
        if self.aura_plans(key.0).get(key.1).is_some_and(|p|p.kind==Kind::Sentinel){spec.override_key="aura_sentinel_slow".into();spec.independent_source=false;}
        let spec=self.buffs.register(spec);
        if let Some(id)=self.add_independent_buff(spec,key.2,Some(key.0)){self.aura_talent_runtime.held.insert(key,id);}
    }
    pub fn tick_aura_talents(&mut self){
        let sources=self.aura_sources(); let mut wanted=BTreeSet::new();let mut entered=BTreeSet::new();
        let units:Vec<_>=self.world.registered_units.iter().copied().filter(|t|self.world.alive[*t as usize]).collect();
        for (o,i,p) in sources {
            if !self.aura_live(o,&p){continue;}
            self.aura_prepare(o,&p);
            let ally:Vec<_>=units.iter().copied().filter(|&t|self.aura_ally(o,t)&&self.aura_contains(o,t,&p)).collect();
            let enemies:Vec<_>=units.iter().copied().filter(|&t|self.aura_enemy(o,t)&&self.aura_contains(o,t,&p)).collect();
            self.aura_extra_tick(o,i,&p,&ally,&enemies,&mut wanted);
            let fresh:BTreeSet<_>=ally.iter().chain(&enemies).copied().filter(|&t|!self.aura_talent_runtime.entered.contains_key(&(o,i,t))).collect();
            for &t in ally.iter().chain(&enemies){entered.insert((o,i,t));self.aura_talent_runtime.entered.entry((o,i,t)).or_insert(self.play_time);}
            let n=ally.iter().filter(|&&t|t!=o&&self.aura_char(t)).count();
            let active=self.aura_active(o);let stacks=self.aura_talent_runtime.stacks.get(&(o,i)).copied().unwrap_or(0);
            let add=FormulaItem::Addition;let mul=FormulaItem::Multiplier;
            let mut own=vec![];
            match p.kind{
                Kind::AllyAttack if n>=1=>own.push((Attr::Atk,mul,p.v("atk"))),
                Kind::AllyCount if n as i64>=p.v("cnt").floor_int()=>own.push((Attr::Atk,mul,p.v("atk"))),
                Kind::EnemyCount=>own.push((Attr::Atk,mul,p.v("atk").mul(Fp::from_int((enemies.len() as i64).min(p.v("max_valid_stack_cnt").floor_int()))))),
                Kind::InvisibleAttack if enemies.iter().any(|&t|self.world.abnormal[t as usize]&buff::ABN_INVISIBLE!=0)=>own.push((Attr::Atk,mul,p.v("atk"))),
                Kind::HealReceived=>own.push((Attr::Atk,mul,p.v("atk"))),
                Kind::BehindDefense=>own.push((Attr::Def,add,p.v("def"))),
                Kind::AdjacentSpeed=>own.push((Attr::AttackSpeed,add,p.v("attack_speed"))),
                Kind::BlockDefense if self.world.blocker[o as usize].as_ref().is_some_and(|b|b.used>0)=>own.push((Attr::Def,mul,p.v("bryota_t_self.def"))),
                Kind::IdleDefense if active=>own.push((Attr::TauntLevel,add,p.v("taunt_level"))),
                Kind::BurstAttack=>{
                    let count=if p.bb.contains_key("max_stack_cnt"){stacks as i64}else{
                        let active=enemies.iter().any(|&t|self.world.element[t as usize].until[4]>self.play_time);
                        // [STUB FilterEPBreakRecoveryType] Observe the actual
                        // ordinary predicate even while the held Buff is unchanged.
                        if let Some(mut binding)=self.talent_effect_binding(o,&p.candidate,"FilterEPBreakRecoveryType") {
                            binding.condition=Some(EffectCondition::flag("live_enemy_in_range_apoptosis_burst",active));
                            binding.attributes.push(AttributeBinding{attribute:Attr::Atk,formula:mul,keys:vec!["atk".into()],operation:AttributeOperation::Gate});
                            self.evidence_effect_state(o,o,&binding,active);
                        }
                        i64::from(active)
                    };
                    own.push((Attr::Atk,mul,p.v("atk").mul(Fp::from_int(count))));
                }
                Kind::BurstSpeed=>own.push((Attr::AttackSpeed,add,p.v("attack_speed").mul(Fp::from_int(stacks as i64)))),
                Kind::PhysicalGuardCount=>own.push((Attr::Atk,mul,p.v("atk").mul(Fp::from_int(ally.len() as i64)))),
                Kind::SeaAttack if n>0=>{let tag=ally.iter().any(|&t|t!=o&&self.aura_tag(t,"abyssal",&p));own.push((Attr::Atk,mul,p.v(if tag{"skadi2_t_2[atk][2].atk"}else{"skadi2_t_2[atk][1].atk"})));}
                _=>{}
            }
            self.aura_mod((o,i,o,0),own,0,&mut wanted);
            for &t in &ally {
                let mut mods=vec![];
                match p.kind{
                    Kind::AirTaunt if !self.aura_melee(t)=>mods.push((Attr::TauntLevel,add,p.v("jnight_t.taunt_level"))),
                    Kind::DirectionHp if self.aura_char(t)=>{let same=self.world.op[t as usize].as_ref().is_some_and(|c|c.range_dir==self.world.op[o as usize].as_ref().unwrap().range_dir);mods.push((Attr::MaxHp,mul,p.v("wanqin_t_1[hp_common].max_hp")+if same{p.v("wanqin_t_1[hp_common].wanqin_t_1[hp_extra].max_hp")}else{Fp::ZERO}));}
                    Kind::MeleeAttack if self.aura_melee(t)=>mods.push((Attr::Atk,mul,p.v("atk"))),
                    Kind::AllySpeed if self.aura_char(t)=>mods.push((Attr::AttackSpeed,add,p.v("attack_speed"))),
                    Kind::BlockDefense if t!=o&&self.aura_char(t)&&self.aura_melee(t)&&self.world.blocker[o as usize].as_ref().is_none_or(|b|b.used==0)=>mods.push((Attr::Def,mul,p.v("bryota_t_ally.def"))),
                    Kind::IdleDefense if !active&&t!=o=>mods.push((Attr::Def,mul,p.v("def"))),
                    Kind::RangedHp if self.aura_char(t)&&!self.aura_melee(t)=>mods.push((Attr::MaxHp,mul,p.v("max_hp"))),
                    Kind::MaxHpElement=>mods.push((Attr::MaxHp,mul,p.v("max_hp"))),
                    Kind::FlyingGuard if self.aura_flying(t)=>mods.push((Attr::BlockCnt,add,p.v("block_cnt"))),
                    Kind::BehindDefense if t!=o&&self.aura_prof(t,&["PIONEER","WARRIOR"])=>mods.push((Attr::Def,add,p.v("def"))),
                    Kind::CasterAttack if t==o||self.aura_prof(t,&["CASTER"])=>mods.push((Attr::Atk,mul,p.v("atk"))),
                    Kind::AdjacentSpeed if t!=o&&self.aura_char(t)=>mods.push((Attr::AttackSpeed,add,p.v("acsupo_t_1[ally].attack_speed"))),
                    Kind::SkillStats if p.skill_index<2=>mods.push((if p.skill_index==0{Attr::Atk}else{Attr::Def},mul,p.v(if p.skill_index==0{"atk"}else{"def"}))),
                    _=>{}
                }
                self.aura_mod((o,i,t,1),mods,0,&mut wanted);
            }
            for &t in &enemies {
                self.aura_mod((o,i,t,2),vec![],if p.kind==Kind::Reveal{buff::ABN_INVISIBLE}else{0},&mut wanted);
                if p.kind==Kind::SlowWeak {
                    let remaining=self.buffs.by_owner[t as usize].iter().filter_map(|&b|{let inst=&self.buffs.insts[b as usize];let spec=self.buffs.spec_of(b);(!inst.finished&&inst.enabled&&spec.key.contains("sluggish")).then_some(inst.remaining).flatten()}).max();
                    if let Some(rem)=remaining {let end=self.play_time+rem+self.dt;self.aura_talent_runtime.slow.entry((o,i,t)).and_modify(|s|s.1=s.1.max(end)).or_insert((self.play_time+self.dt,end));}
                    // [STUB AuraAbility/WeakDamage] Upgraded slow auras may
                    // additionally weaken ATK. Both clauses share this exact
                    // delayed start, refreshed duration, range and cleanup.
                    if self.aura_talent_runtime.slow.get(&(o,i,t)).is_some_and(|(start,end)|self.play_time>=*start&&self.play_time<*end){if let Some(&scale)=p.bb.get("atk"){self.aura_mod((o,i,t,4),vec![(Attr::Atk,FormulaItem::FinalScaler,scale)],0,&mut wanted);}}
                }
            }
            if p.kind==Kind::GlobalNeural {
                for &t in &units {if self.aura_enemy(o,t)&&self.world.element[t as usize].until[1]>self.play_time{self.aura_mod((o,i,t,3),vec![(Attr::AttackSpeed,add,p.v("attack_speed"))],0,&mut wanted);}}
            }
            if matches!(p.kind,Kind::LowRegen|Kind::ResistRegen){
                let next=self.aura_talent_runtime.next.entry((o,i)).or_insert(self.play_time+Fp::ONE);
                if self.play_time>=*next {
                    *next=*next+Fp::ONE;
                    for t in ally.iter().copied().filter(|&t|match p.kind{Kind::LowRegen=>self.aura_hp(t)<p.v("hp_ratio"),_=>self.world.attrs[t as usize].get(Attr::OneMinusStatusResistance)<Fp::ONE}).collect::<Vec<_>>(){
                        let tag=if p.kind==Kind::LowRegen&&self.aura_tag(t,"rhine",&p){Fp::from_int(2)}else{Fp::ONE};
                        self.heal_ex(Some(o),t,self.world.stats[o as usize].atk.mul(p.v("atk_to_hp_recovery_ratio")).mul(tag),true);
                    }
                }
            }
            if p.kind==Kind::EntryRegen {
                for &t in &ally {if t==o||!self.aura_char(t){continue;}
                    if fresh.contains(&t){
                        let life=p.v("buff_duration");self.aura_talent_runtime.shields.insert(t,(1,self.play_time+life));
                        let factor=if self.aura_tag(t,"rhodes",&p){p.v("rhodes_bonus")}else{Fp::ONE};
                        let spec=self.buffs.register(BuffSpec::simple("aura_entry_regen",SourceKind::Talent,Some(life),vec![(Attr::HpRecoveryPerSec,add,p.v("hp_recovery_per_sec").mul(factor))]));self.add_buff(spec,t,Some(o));
                    }
                }
            }
            if matches!(p.kind,Kind::PalsyDamage) {
                for &t in &enemies {let flag=u32::from(self.world.element[t as usize].palsy);let old=self.aura_talent_runtime.previous.insert((o,i,t),flag).unwrap_or(flag);if flag>old{self.deal_damage(o,t,self.world.stats[o as usize].atk.mul(p.v("atk_scale")),DamageType::Elemental,Fp::ZERO,Fp::ZERO);}}
            }
        }
        let stale:Vec<_>=self.aura_talent_runtime.held.keys().copied().filter(|k|!wanted.contains(k)).collect();
        for k in stale {if let Some(id)=self.aura_talent_runtime.held.remove(&k){self.remove_buff(id,"aura_text_leave");}}
        let reveal_targets:BTreeSet<_>=wanted.iter().filter_map(|k|self.aura_talent_runtime.held.get(k).filter(|&&b|self.buffs.spec_of(b).abnormal_immune&buff::ABN_INVISIBLE!=0).map(|_|k.2)).collect();
        let old:Vec<_>=self.aura_talent_runtime.reveals.keys().copied().filter(|t|!reveal_targets.contains(t)).collect();
        for t in old{let flags=self.aura_talent_runtime.reveals.remove(&t).unwrap();self.world.state_abn[t as usize]|=flags;let pre=self.world.attrs[t as usize];self.recompute_attrs(t,&pre);}
        for t in reveal_targets{let original=self.world.state_abn[t as usize]&buff::ABN_INVISIBLE;self.aura_talent_runtime.reveals.entry(t).and_modify(|flags|*flags|=original).or_insert(original);self.world.state_abn[t as usize]&=!buff::ABN_INVISIBLE;let pre=self.world.attrs[t as usize];self.recompute_attrs(t,&pre);}
        self.tick_aura_fever();
        self.aura_talent_runtime.entered.retain(|k,_|entered.contains(k));
        self.aura_talent_runtime.slow.retain(|k,(_,end)|entered.contains(k)&&*end>self.play_time);
    }
    pub fn aura_damage_scale(&self,src:Option<Uid>,dst:Uid,ty:DamageType)->Fp{
        let mut weak=self.equipment_token_host_taken_scale(dst,ty).max(self.equipment_mode_fragile(dst,ty)).max(self.misc_cold_fragile(dst,ty)).max(self.equipment_talent_fragile(dst,ty));let mut guard=self.equipment_family_protect(dst,ty);let mut output=self.equipment_talent_output_scale(src,ty).mul(self.equipment_next_output(src,dst,ty)).mul(self.equipment_talent_lifecycle_scale(src,dst,ty)).mul(self.native_conditions_magic_scale(src,dst,ty)).mul(self.equipment_wave47_flash_scale(src,dst,ty));
        for (o,i,p) in self.aura_sources(){
            if !self.aura_live(o,&p){continue;}
            let inside=self.aura_contains(o,dst,&p);let ally=self.aura_ally(o,dst);let enemy=self.aura_enemy(o,dst);
            let applies=inside&&match p.kind{
                Kind::AirTaunt=>enemy&&self.aura_flying(dst),
                Kind::AirMagicWeak=>enemy&&self.aura_flying(dst)&&ty==DamageType::Magical,
                Kind::DeployElement=>enemy&&matches!(ty,DamageType::Magical|DamageType::Elemental),
                Kind::LowWeak=>enemy&&self.aura_hp(dst)<p.v("hp_ratio"),
                Kind::NormalWeak=>enemy&&!self.aura_elite(dst),
                Kind::StunWeak=>enemy&&ty==DamageType::Physical&&self.world.abnormal[dst as usize]&buff::ABN_STUNNED!=0,
                Kind::TimedWeak=>enemy,
                _=>false,
            };
            if applies {let v=if p.kind==Kind::TimedWeak {p.v(if self.aura_talent_runtime.entered.get(&(o,i,dst)).is_some_and(|at|self.play_time-*at>p.v("halo2_t_1[weak].interval")){"halo2_t_1[weak].damage_scale_max"}else{"halo2_t_1[weak].damage_scale"})}else{p.v("damage_scale")};weak=weak.max(v);}
            if inside&&enemy&&p.kind==Kind::ColdWeak {
                let flags=self.world.abnormal[dst as usize];
                if flags&buff::ABN_FROZEN!=0{weak=weak.max(p.v("damage_scale_freeze"));}else if flags&buff::ABN_COLD!=0{weak=weak.max(p.v("damage_scale_cold"));}
            }
            if inside&&enemy&&p.kind==Kind::SlowWeak&&self.aura_talent_runtime.slow.get(&(o,i,dst)).is_some_and(|(start,end)|self.play_time>=*start&&self.play_time<*end){weak=weak.max(p.v("damage_scale"));}
            if p.kind==Kind::Wanted&&self.aura_talent_runtime.wanted.contains(&(o,dst))&&src.is_some_and(|s|self.aura_tag(s,"laterano",&p)){weak=weak.max(p.v("damage_scale"));}
            let g=if inside&&ally{match p.kind{
                Kind::AirGuard if src.is_some_and(|s|self.aura_flying(s))=>p.v("damage_resistance"),
                Kind::FlyingGuard if self.aura_flying(dst)=>p.v("damage_resistance"),
                Kind::LowGuard if self.aura_hp(dst)<p.v("hp_ratio")=>p.v("damage_resistance"),
                Kind::HighGuard if self.aura_hp(dst)>p.v("hp_ratio")=>p.v("damage_resistance"),
                Kind::RelativeGuard if dst!=o&&self.aura_hp(dst)<=self.aura_hp(o)=>p.v("damage_resistance"),
                Kind::BehindGuard=>p.v("damage_resistance"),
                Kind::PhysicalGuardCount if ty==DamageType::Physical=>p.v("damage_resistance"),
                // Text: +2 percentage points per 10% missing HP, capped at 30% HP.
                Kind::HpGuard=>p.v("damage_resistance_base")+(Fp::ONE-self.aura_hp(dst).max(p.v("min_hp_ratio"))).div(Fp::from_data(0.1)).mul(p.v("resistance_scale")),
                _=>Fp::ZERO,
            }}else{Fp::ZERO};
            if matches!(ty,DamageType::Physical|DamageType::Magical){guard=guard.max(g);}
            if p.kind==Kind::EliteDouble {
                let boosted=self.live_hostiles().iter().any(|&t|self.aura_elite(t)&&self.aura_contains(o,t,&p)&&self.world.alive[t as usize]);
                let f=if boosted{p.v("super_scale")}else{Fp::ONE};
                if dst==o&&matches!(ty,DamageType::Physical|DamageType::Magical){guard=guard.max(p.v("damage_resistance_pm").mul(f));}
                if src==Some(o)&&ty==DamageType::Magical{output=output.mul(Fp::ONE+p.v("damage_scale_m").mul(f));}
            }
        }
        weak.mul(Fp::ONE-guard).mul(output)
    }
    pub fn aura_flat_damage(&self,t:Uid,amount:Fp,ty:DamageType)->Fp{
        let reduction=self.aura_sources().into_iter().filter(|(o,_,p)|p.kind==Kind::FlatGuard&&self.aura_live(*o,p)&&self.aura_ally(*o,t)&&self.aura_contains(*o,t,p)).map(|(_,_,p)|-p.v("damage_resistance")).max().unwrap_or(Fp::ZERO);
        (amount-reduction.max(self.equipment_family_flat_guard(t,ty))).max(Fp::ZERO)
    }
    pub fn aura_shield_damage(&mut self,t:Uid,amount:Fp)->Fp{
        if amount>Fp::ZERO {if let Some((n,end))=self.aura_talent_runtime.shields.get_mut(&t){if *n>0&&*end>self.play_time{*n-=1;return Fp::ZERO;}}}amount
    }
    pub fn aura_heal_scale(&self,t:Uid)->Fp{self.aura_sources().into_iter().filter(|(o,_,p)|p.kind==Kind::HealReceived&&self.aura_ally(*o,t)&&self.aura_char(t)&&self.aura_contains(*o,t,p)).map(|(_,_,p)|p.v("heal_scale")).max().unwrap_or(Fp::ONE)}
    pub fn aura_element_scale(&self,t:Uid,element:u8)->Fp{
        let mut up=Fp::ONE;let mut down=Fp::ZERO;
        for (o,_,p) in self.aura_sources(){if !self.aura_live(o,&p)||!self.aura_contains(o,t,&p){continue;}
            match p.kind{
                Kind::ElementWeak if element==4&&self.aura_enemy(o,t)=>up=up.max(p.v("ep_damage_scale")),
                Kind::MaxHpElement if self.aura_ally(o,t)=>down=down.max(p.v("ep_damage_resistance")),
                Kind::ElementGuardHalf if self.aura_ally(o,t)&&self.world.element[t as usize].bar[element as usize]>Fp::from_int(500)=>down=down.max(p.v("ep_damage_resistance")),
                _=>{}
            }
        }up.mul(Fp::ONE-down)
    }
    pub fn aura_evade(&mut self,src:Uid,t:Uid,ty:DamageType)->bool{
        if !matches!(ty,DamageType::Physical|DamageType::Magical){return false;}
        let mut probs=vec![];
        for (o,_,p) in self.aura_sources(){
            match p.kind{
                Kind::Evade if self.aura_ally(o,t)&&(o==t||self.aura_contains(o,t,&p))=>probs.push(p.v(if o==t{"moeshd_t_1[self].prob"}else{"moeshd_t_1[aura].prob"})),
                Kind::PhysicalEvade if ty==DamageType::Physical&&self.aura_ally(o,t)&&(o==t||self.aura_char(t)&&!self.aura_melee(t)&&self.aura_contains(o,t,&p))=>probs.push(p.v("prob")),
                Kind::HitRate=>{
                    if o==t {if let Some(v)=p.bb.get("prob"){probs.push(*v);}}
                    if self.aura_enemy(o,src)&&self.aura_contains(o,src,&p){probs.push(-p.v(if ty==DamageType::Physical{"damage_hitrate_physical"}else{"damage_hitrate_magical"}));}
                }
                _=>{}
            }
        }probs.into_iter().any(|p|self.roll(p))
    }
    pub fn aura_element_burst(&mut self,t:Uid,e:usize){
        for (o,i,p) in self.aura_sources(){if !self.aura_enemy(o,t)||!self.aura_contains(o,t,&p){continue;}
            if p.kind==Kind::BurstDamage&&e==3{self.deal_damage(o,t,self.world.stats[o as usize].atk.mul(p.v("ep_damage_scale")),DamageType::Elemental,Fp::ZERO,Fp::ZERO);}
            if (p.kind==Kind::BurstSpeed&&e==2)||(p.kind==Kind::BurstAttack&&e==4&&p.bb.contains_key("max_stack_cnt")){
                let n=self.aura_talent_runtime.stacks.entry((o,i)).or_default();*n=(*n+1).min(p.v("max_stack_cnt").floor_int() as u32);
            }
        }
    }
    pub fn aura_death(&mut self,t:Uid,death:bool){
        self.aura_extra_death(t,death);
        if death {for (o,_,p) in self.aura_sources(){if o==t||!self.aura_contains(o,t,&p){continue;}
            if p.kind==Kind::DeathHeal&&self.aura_enemy(o,t){self.heal(o,o,self.world.stats[o as usize].max_hp.mul(p.v("hp_ratio")));}
            if p.kind==Kind::DeathSp&&((p.text.contains("友方")&&self.aura_ally(o,t)&&self.aura_char(t))||(!p.text.contains("友方")&&self.aura_enemy(o,t))){self.node_modify_sp(o,p.v("sp"),false);}
        }}
        let stale:Vec<_>=self.aura_talent_runtime.held.keys().copied().filter(|k|k.0==t).collect();
        for k in stale{if let Some(id)=self.aura_talent_runtime.held.remove(&k){self.remove_buff(id,"aura_text_detached");}}
        self.aura_talent_runtime.stacks.retain(|(o,_),_|*o!=t);
    }
    pub fn aura_after_hit(&mut self,src:Option<Uid>,t:Uid,normal:bool){
        let Some(src)=src else{return;};
        for p in self.aura_plans(src){if p.kind==Kind::Composed&&self.aura_enemy(src,t){let (need,_)=p.fever.expect("bound Fever data");self.aura_talent_runtime.fever=(self.aura_talent_runtime.fever+p.v("cnt")).min(need);}}
        if !normal{return;}
        self.aura_extra_hit(src,t,normal);
        for (o,_,p) in self.aura_sources(){
            if p.kind==Kind::DeployElement&&o==src&&self.aura_live(o,&p){self.element_add(o,t,4,p.v("attack@dark_damage_value"),Fp::ONE);}
            if p.kind==Kind::ColdWeak&&o==src{self.literal_cc_status(o,t,"cold",p.v("cold"));}
            if p.kind==Kind::GlobalNeural&&src==t{continue;}
            if p.kind==Kind::TagAttack&&self.aura_ally(o,src)&&self.aura_contains(o,src,&p)&&self.aura_tag(src,"mujica",&p){self.deal_damage(o,t,self.world.stats[o as usize].atk.mul(p.v("atk_scale")),DamageType::Magical,Fp::ZERO,Fp::ZERO);}
        }
    }
    pub fn aura_enemy_spell(&mut self,t:Uid){for (o,_,p) in self.aura_sources(){if p.kind==Kind::GlobalNeural&&self.aura_enemy(o,t)&&self.aura_contains(o,t,&p){self.element_add(o,t,1,p.v("value"),Fp::ONE);}}}
    pub fn aura_fever_value(&self)->Fp{self.aura_talent_runtime.fever}
    pub fn aura_healed(&mut self,o:Uid,t:Uid){
        for p in self.aura_plans(o){if p.kind==Kind::TagAttack&&self.aura_tag(t,"mujica",&p){let (need,_)=p.fever.expect("bound Fever data");self.aura_talent_runtime.fever=(self.aura_talent_runtime.fever+p.v("normal_cnt")).min(need);}}
    }
}

impl<S:Sink> Battle<S>{
    fn aura_current_contains(&self,o:Uid,t:Uid)->bool{
        let Some(op)=self.world.op[o as usize].as_ref()else{return false;};let c=World::cell_of(self.world.pos[t as usize]);
        if c.row<0||c.col<0||c.row>=self.level.height||c.col>=self.level.width{return false;}let bit=(c.row*self.level.width+c.col) as usize;
        op.range_bits.get(bit/64).is_some_and(|b|b&(1<<(bit%64))!=0)
    }

    fn aura_ranges_overlap(&self,o:Uid,t:Uid)->bool{
        let Some(op)=self.world.op[t as usize].as_ref()else{return false;};
        let origin=World::cell_of(self.world.pos[o as usize]);let dir=self.world.op[o as usize].as_ref().unwrap().range_dir;
        self.ops[self.world.op[o as usize].as_ref().unwrap().template as usize].range.iter().any(|&(r,c)|{
            let(r,c)=super::deploy::rotate(r,c,dir);let cell=crate::data::Cell{row:origin.row+r,col:origin.col+c};
            if cell.row<0||cell.col<0||cell.row>=self.level.height||cell.col>=self.level.width{return false;}
            let bit=(cell.row*self.level.width+cell.col)as usize;op.range_bits.get(bit/64).is_some_and(|v|v&(1<<(bit%64))!=0)
        })
    }
    pub fn aura_extended_range(&self,o:Uid,t:Uid)->bool{
        self.aura_plans(o).iter().any(|p|match p.kind{
            Kind::Wanted=>self.aura_talent_runtime.wanted.contains(&(o,t)),
            Kind::Composed=>p.v("enable")>Fp::ZERO&&self.live_ops.iter().copied().any(|a|a!=o&&self.world.alive[a as usize]&&self.aura_tag(a,"mujica",p)&&self.aura_ranges_overlap(o,a)&&self.aura_current_contains(a,t)),
            _=>false,
        })
    }
    fn aura_prepare(&mut self,o:Uid,p:&Plan){
        if p.kind!=Kind::Banner{return;}
        if !self.aura_active(o){self.aura_talent_runtime.banners.remove(&o);return;}
        if self.aura_talent_runtime.banners.contains_key(&o){return;}
        let skill=&self.ops[self.world.op[o as usize].as_ref().unwrap().template as usize].skill.as_ref().unwrap().text;
        let target=if skill.contains("生命比例最低"){
            self.live_ops.iter().copied().filter(|&t|self.aura_ally(o,t)&&self.aura_current_contains(o,t)).min_by_key(|&t|(self.aura_hp(t),t))
        }else if skill.contains("将军旗掷向地面敌人"){
            // Text does not specify a tie: choose the closest eligible ground enemy.
            self.live_hostiles().iter().copied().filter(|&t|self.aura_enemy(o,t)&&!self.aura_flying(t)&&self.aura_current_contains(o,t)).min_by_key(|&t|(crate::route::distance(self.world.pos[o as usize],self.world.pos[t as usize]),t))
        }else{None};
        let pos=target.map_or(self.world.pos[o as usize],|t|self.world.pos[t as usize]);self.aura_talent_runtime.banners.insert(o,pos);
    }
    fn aura_extra_tick(&mut self,o:Uid,i:usize,p:&Plan,ally:&[Uid],enemies:&[Uid],wanted:&mut BTreeSet<HeldKey>){
        if p.kind==Kind::Alchemy{self.aura_mod((o,i,o,4),vec![(Attr::Atk,FormulaItem::Multiplier,p.v("atk"))],0,wanted);}
        if p.kind==Kind::Banner{
            for &t in ally{if self.aura_char(t){self.aura_mod((o,i,t,4),vec![(Attr::AttackSpeed,FormulaItem::Addition,p.v("sleach_t_1[ally].attack_speed"))],0,wanted);}}
            for &t in enemies{self.aura_mod((o,i,t,4),vec![(Attr::AttackSpeed,FormulaItem::Addition,p.v("sleach_t_1[enemy].attack_speed"))],0,wanted);}
        }
        if p.kind==Kind::Composed{
            for &t in ally{if self.aura_char(t){self.aura_mod((o,i,t,4),vec![(Attr::AttackSpeed,FormulaItem::Addition,p.v("attack_speed"))],0,wanted);}}
        }
        if p.kind==Kind::Sentinel{
            for &t in enemies{self.aura_mod((o,i,t,4),vec![(Attr::MoveSpeed,FormulaItem::Multiplier,p.v("move_speed"))],buff::ABN_INVISIBLE,wanted);}
        }
        if p.kind==Kind::AbnormalHeal{
            for &t in ally{let mask=self.world.abnormal[t as usize];let old=self.aura_talent_runtime.previous.insert((o,i,t),mask).unwrap_or(mask);if old!=mask{self.aura_flags_changed(t,old,mask);}}
        }
        if p.kind==Kind::Wanted{
            let watched:Vec<_>=self.live_hostiles().iter().copied().filter(|&t|self.aura_enemy(o,t)&&self.aura_elite(t)&&self.live_ops.iter().copied().any(|a|self.world.alive[a as usize]&&self.aura_tag(a,"laterano",p)&&self.aura_current_contains(a,t))).collect();
            self.aura_talent_runtime.watch.retain(|&(s,t),_|s!=o||watched.contains(&t));
            for t in watched{let at=*self.aura_talent_runtime.watch.entry((o,t)).or_insert(self.play_time);if self.play_time-at>p.v("interval"){self.aura_talent_runtime.wanted.insert((o,t));}}
        }
    }
    pub fn aura_alchemy_extend(&self,o:Uid)->Fp{
        self.aura_plans(o).into_iter().find(|p|p.kind==Kind::Alchemy).filter(|p|self.live_ops.iter().any(|&t|t!=o&&self.aura_char(t)&&self.aura_ally(o,t)&&self.aura_contains(o,t,p))).map_or(Fp::ZERO,|p|p.v("projectile_extend").min(p.v("projectile_extend_max")))
    }
    pub fn aura_mass_loss(&self,t:Uid)->bool{self.aura_sources().into_iter().any(|(o,_,p)|p.kind==Kind::Weight&&self.aura_enemy(o,t)&&self.aura_contains(o,t,&p)&&self.aura_hp(t)>p.v("hp_ratio"))}
    pub(crate) fn aura_mass_sources(&self,t:Uid)->Vec<Uid>{self.aura_sources().into_iter().filter(|(o,_,p)|p.kind==Kind::Weight&&self.aura_enemy(*o,t)&&self.aura_contains(*o,t,p)&&self.aura_hp(t)>p.v("hp_ratio")).map(|(o,_,_)|o).collect()}
    pub fn aura_flags_changed(&mut self,t:Uid,pre:u32,post:u32){
        // Only harmful control states are abnormal-state triggers; an aura entering
        // an already controlled target does not synthesize a new state event.
        let harmful=buff::ABN_STUNNED|buff::ABN_FROZEN|buff::ABN_COLD|buff::ABN_SLEEP|buff::ABN_LEVITATE|buff::ABN_PALSY|buff::ABN_UNMOVABLE_ANY|buff::ABN_FEARED;
        if (post&!pre)&harmful==0{return;}
        for (o,i,p) in self.aura_sources(){if p.kind!=Kind::AbnormalHeal||!self.aura_ally(o,t)||!self.aura_contains(o,t,&p){continue;}
            self.aura_talent_runtime.previous.insert((o,i,t),post);
            let next=self.aura_talent_runtime.cooldown.entry((o,i,o)).or_insert(Fp::ZERO);if self.play_time<*next{continue;}
            *next=self.play_time+p.v("duration");self.heal(o,t,self.world.stats[o as usize].atk.mul(p.v("heal_scale")));
        }
    }
    pub fn aura_taken_damage(&mut self,t:Uid){
        for (o,_,p) in self.aura_sources(){if p.kind==Kind::ShieldSp&&self.world.unit_meta[t as usize].token_host==Some(o)&&p.token_id.as_deref()==Some(self.world.unit_meta[t as usize].id.as_str())&&self.roll(p.v("prob")){self.node_modify_sp(o,p.v("sp"),false);self.equipment_native_shield_proc(o,t,&p);}}
    }
    fn aura_extra_hit(&mut self,src:Uid,t:Uid,normal:bool){
        if !normal{return;}
        for (o,_,p) in self.aura_sources(){
            if p.kind==Kind::Typewriter&&self.world.unit_meta[src as usize].token_host==Some(o)&&p.token_id.as_deref()==Some(self.world.unit_meta[src as usize].id.as_str()){
                let near=self.aura_contains(o,src,&p);
                let (far,close,duration)=self.mode_aura_typewriter_board(src).unwrap_or((p.token_bb["bgsnow_token[def_down]_1.def"],p.token_bb["bgsnow_token[def_down]_2.def"],p.token_bb["duration"]));
                let spec=self.buffs.register(BuffSpec::simple("aura_typewriter_def",SourceKind::Talent,Some(duration),vec![(Attr::Def,FormulaItem::Multiplier,if near{close}else{far})]));self.add_buff(spec,t,Some(src));
            }
        }
    }
    fn aura_extra_death(&mut self,t:Uid,death:bool){
        // [STUB ines_t_2] The stationary, untargetable scout retains the
        // departed carrier's grid and source identity; one per squad card.
        if let Some(op)=self.world.op[t as usize].as_ref(){let ti=op.template as usize;if self.aura_plans(t).iter().any(|p|p.kind==Kind::Sentinel){self.aura_talent_runtime.remnants.insert(ti,t);}}
        if !death{return;}
        for (o,_,p) in self.aura_sources(){
            if p.kind==Kind::Recycle&&self.world.unit_meta[t as usize].token_host==Some(o)&&self.aura_contains(o,t,&p)&&self.roll(p.v("prob")){self.summon_gain(o,p.v("cnt").floor_int() as u32);}
            if !matches!(p.kind,Kind::DeathSummon|Kind::Servant)||!self.aura_enemy(o,t)||!self.aura_contains(o,t,&p)||p.kind==Kind::DeathSummon&&self.aura_flying(t){continue;}
            let tokens:Vec<_>=self.live_ops.iter().copied().filter(|&a|self.world.alive[a as usize]&&self.world.unit_meta[a as usize].token_host==Some(o)&&p.token_id.as_deref()==Some(self.world.unit_meta[a as usize].id.as_str())).collect();
            let plan=p.summon.as_ref().expect("bound corpse summon");
            if tokens.len()>=p.v("max_token_cnt").floor_int() as usize{
                if p.kind==Kind::Servant{if let Some(token)=tokens.iter().copied().find(|&a|!self.crowd_summon_is_special(a)&&self.crowd_summon_upgrade_level(a)==0){self.summon_necras_upgrade(token,plan.necras_basic.as_ref().expect("servant upgrade values"));}}
                continue;
            }
            let cell=World::cell_of(self.world.pos[t as usize]);if cell.row<0||cell.col<0||cell.row>=self.level.height||cell.col>=self.level.width{continue;}
            let index=(cell.row*self.level.width+cell.col) as usize;let occupant=self.op_at_cell[index].take();
            let dir=self.world.op[o as usize].as_ref().unwrap().range_dir;
            self.spawn_crowd_token(o,cell,dir,plan,None);if let Some(occupant)=occupant{self.op_at_cell[index]=Some(occupant);}
        }
    }
    // [STUB GlobalAuraAbility] Global contributors share this Fever meter and
    // activation window with the AuraAbility contributors.
    pub(crate) fn aura_gain_fever(&mut self,amount:Fp){
        let need=self.aura_sources().into_iter().find_map(|(_,_,p)|p.fever.map(|f|f.0))
            .or_else(||self.global_fever_config().map(|f|f.0)).or_else(||self.small_b_fever_config().map(|f|f.0));
        if let Some(need)=need{self.aura_talent_runtime.fever=(self.aura_talent_runtime.fever+amount).min(need);}
    }
    pub fn aura_skill_started(&mut self,o:Uid){
        if self.aura_talent_runtime.fever_until>self.play_time{return;}
        let config=self.aura_sources().into_iter().map(|(_,_,p)|p).find(|p|matches!(p.kind,Kind::TagAttack|Kind::Composed)&&self.aura_tag(o,"mujica",p))
            .map(|p|{let (n,d)=p.fever.expect("bound Fever game data");(n,d,p.groups["mujica"].clone())})
            .or_else(||self.global_fever_config().filter(|(_,_,members)|members.contains(&self.world.unit_meta[o as usize].id))).or_else(||self.small_b_fever_config().filter(|(_,_,members)|members.contains(&self.world.unit_meta[o as usize].id)));
        if let Some((need,duration,members))=config{if self.aura_talent_runtime.fever>=need{
            self.aura_talent_runtime.fever=Fp::ZERO;self.aura_talent_runtime.fever_until=self.play_time+duration;
            self.aura_talent_runtime.fever_units=self.live_ops.iter().copied().filter(|&t|members.contains(&self.world.unit_meta[t as usize].id)||self.world.unit_meta[t as usize].filter_tags.iter().any(|tag|tag=="mujica")).collect();
            self.aura_talent_runtime.fever_members=members;
        }}
    }
    pub fn aura_fever_active(&self)->bool{self.play_time<self.aura_talent_runtime.fever_until}
    fn tick_aura_fever(&mut self){
        if !self.aura_fever_active(){return;}
        let left=self.aura_talent_runtime.fever_until-self.play_time;
        for o in self.live_ops.clone(){if !self.world.alive[o as usize]||!(self.aura_talent_runtime.fever_units.contains(&o)||self.aura_talent_runtime.fever_members.contains(&self.world.unit_meta[o as usize].id)){continue;}
            if let Some(s)=self.skill_state(o){if let Some(b)=s.active{if let Some(rem)=&mut self.buffs.insts[b as usize].remaining{*rem=(*rem).max(left);}}else{let cost=self.ops[s.def as usize].skill.as_ref().unwrap().sp_cost;self.node_modify_sp(o,cost,false);self.cast_skill(o,"fever");}}
        }
    }
}
