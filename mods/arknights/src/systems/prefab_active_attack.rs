//! [STUB AbstractBasicAttack/ActiveBuffAbility] Shared attack, Buff, HP and
//! element settlement; delayed slashes and DoTs retain their actual targets.
use crate::{attributes::{Attr,FormulaItem},battle::Battle,buff::{BuffSpec,SourceKind},
    data::DamageType,event::Sink,fp::Fp,prefab_active_attack::{Kind,Plan},world::{Uid,OpHit,World}};
use std::collections::BTreeMap;
#[derive(Default)] pub(crate) struct Runtime {
    dots:BTreeMap<(Uid,Uid),(u32,Fp)>, cuts:Vec<Cut>, silence:BTreeMap<(Uid,Uid),u32>,
    slows:BTreeMap<(Uid,Uid),u32>,
}
struct Cut {owner:Uid,target:Uid,next:Fp,left:u32,interval:Fp,scale:Fp}
impl<S:Sink> Battle<S> {
    fn active_attack_plan(&self,owner:Uid)->Option<Plan> {self.active_buff_text_plan(owner)?.on_attack.clone()}
    pub(crate) fn active_attack_airborne(&self,owner:Uid)->bool {
        self.active_tv_attack_airborne(owner) || self.skill_state(owner).is_some_and(|s|s.active.is_some()) && self.active_attack_plan(owner).is_some_and(|p|p.kind==Kind::Air)
    }
    pub(crate) fn active_attack_sleep(&self,src:Option<Uid>,target:Uid)->bool {
        src.is_some_and(|o|self.small_b_can_sleep(o)) && self.world.abnormal[target as usize]&crate::buff::ABN_SLEEP!=0 || self.ability_group_can_hit_sleep(src,target) || self.active_tv_attack_can_hit_sleep(src,target) || self.world.abnormal[target as usize]&crate::buff::ABN_SLEEP!=0 && src.is_some_and(|s|
            self.skill_state(s).is_some_and(|x|x.active.is_some()) && self.active_attack_plan(s).is_some_and(|p|p.kind==Kind::Sleep))
    }
    pub(super) fn active_attack_cast(&mut self,owner:Uid,p:&Plan) {
        if p.kind==Kind::Air {
            self.change_motion_mode(owner,1,false);
            let delta=Fp::from_int(2)-self.world.attrs[owner as usize].get(Attr::BlockCnt);
            let spec=self.buffs.register(BuffSpec::simple("literal_air_block_capacity",SourceKind::Skill,None,vec![(Attr::BlockCnt,FormulaItem::Addition,delta)]));
            if let Some(id)=self.add_buff(spec,owner,Some(owner)) {self.world.op[owner as usize].as_mut().unwrap().skill_buffs.push(id);}
        }
        if p.kind==Kind::Line {
            let width=self.level.width.max(self.level.height);
            let grid:Vec<_>=(0..width).map(|c|(0,c)).collect();
            self.set_range_grid(owner,&grid);
        }
    }
    fn active_attack_original_range(&self,owner:Uid,t:Uid)->bool {
        let op=self.world.op[owner as usize].as_ref().unwrap();
        let cell=World::cell_of(self.world.pos[t as usize]);
        self.ops[op.template as usize].range.iter().any(|&(r,c)| {
            let (r,c)=crate::systems::deploy::rotate(r,c,op.range_dir);
            cell.row==op.tile.row+r && cell.col==op.tile.col+c
        })
    }
    pub(super) fn active_attack_hp_loss(&mut self,owner:Uid,amount:Fp) {
        let u=owner as usize; let pre=self.world.hp[u];
        let (post,consumer)=self.try_set_hp_zero(owner,pre,pre-amount);
        self.world.hp[u]=post; self.post_hp_zero(owner,consumer);
        if post<=Fp::ZERO {self.kill(owner,None);}
    }
    pub(crate) fn active_attack_after_damage(&mut self,src:Option<Uid>,target:Uid,dtype:DamageType,amount:Fp) {
        let Some(owner)=src else{return;};
        if self.skill_state(owner).is_none_or(|s|s.active.is_none()) {return;}
        let Some(p)=self.active_attack_plan(owner) else{return;};
        if p.kind==Kind::Neural && dtype==DamageType::Magical {
            self.element_add(owner,target,1,amount.mul(p.v("attack@ep_damage_ratio")),p.v("attack@ep_damage_ratio"));
        }
    }
    pub(super) fn active_attack_deliver(&mut self,owner:Uid,target:Uid,times:u32,scale:Fp,dtype:DamageType,recover:bool) {
        if self.global_note_deliver(owner,target,times,scale,dtype){if recover{self.gain_sp(owner,2);}return;}
        self.op_deliver(owner,OpHit{recover_sp:recover,selector:None,replacement_targets:None,input_target:target,
            targets:vec![target],times,scale,dtype,healer:false,cc:vec![],proj:None,reselect:None,area:None});
    }
    pub(super) fn active_attack_run(&mut self,owner:Uid,p:&Plan)->bool {
        let u=owner as usize; let base=self.active_buff_text_plan(owner).unwrap();
        let mut targets=self.select_operator_targets(owner,usize::MAX);
        if matches!(p.kind,Kind::BlockedRange|Kind::Sleep) {
            for &e in &self.live_hostiles() {
                let valid=self.world.alive[e as usize] && self.target_side_matches(owner,e,2)
                    && (p.kind==Kind::Sleep || self.world.abnormal[e as usize]&crate::buff::ABN_TARGET_FREE_SET==0);
                let extra=if p.kind==Kind::BlockedRange {self.world.blocked_by[e as usize].is_some()}
                    else {self.world.abnormal[e as usize]&crate::buff::ABN_SLEEP!=0 && self.active_extra_scope(owner,e)};
                if valid && extra && !targets.contains(&e) {targets.push(e);}
            }
        }
        if matches!(p.kind,Kind::StackDot|Kind::Slow) {
            targets.retain(|&t|self.world.hp[t as usize].mul(Fp::from_int(2))>=self.world.stats[t as usize].max_hp);
        }
        if p.kind==Kind::Sleep {targets.sort_by_key(|&t|self.world.abnormal[t as usize]&crate::buff::ABN_SLEEP==0);}
        if p.kind==Kind::Air {
            // Two ordinary slots plus one slot exclusively for another flyer.
            let mut selected:Vec<_>=targets.iter().copied().take(p.v("attack@max_walk_target").floor_int() as usize).collect();
            if let Some(extra)=targets.iter().copied().find(|t|!selected.contains(t)&&self.world.enemy[*t as usize].is_some_and(|e|e.flying)) {selected.push(extra);}
            targets=selected;
        } else if p.kind==Kind::MainExtra {targets.truncate(3);}
        else if p.kind!=Kind::AllTrait {
            let ti=self.world.op[u].as_ref().unwrap().template as usize;
            let cap=if base.attack.max_target==1&&self.ops[ti].all_blocked {self.world.attrs[u].get(Attr::BlockCnt).floor_int().max(1) as usize}else{base.attack.max_target as usize};
            targets.truncate(cap);
        }
        let Some(&first)=targets.first() else{return true;};
        if p.kind==Kind::SplashRadius {
            let ti=self.world.op[u].as_ref().unwrap().template as usize;
            let radius=crate::prefab::get().op_projectile.get(&self.ops[ti].char_id)
                .and_then(|k|crate::prefab::get().projectiles.get(k)).and_then(|v|v.radius).expect("explosion projectile radius");
            let radius=Fp::from_data(radius).mul(p.v("attack@range_scale"));
            targets=self.live_hostiles().iter().copied().filter(|&t|self.world.alive[t as usize] && self.target_side_matches(owner,t,2)
                && crate::route::distance(self.world.pos[first as usize],self.world.pos[t as usize])<=radius).collect();
        }
        self.world.op_cast[u]=None; self.world.op_state[u]=crate::systems::combat::OP_IDLE;
        self.world.attack[u].as_mut().unwrap().timer.next();
        let dtype=base.attack.dtype.unwrap_or(self.world.attack[u].unwrap().damage_type);
        let attack_times=base.attack.times;
        for (index,t) in targets.into_iter().enumerate() {
            let scale=if p.kind==Kind::Execute && self.world.hp[t as usize]<self.world.stats[t as usize].max_hp.mul(p.v("hp_ratio")) {
                // Text adds ATK to this damage packet, in the ordinary multiplier layer.
                let raw=self.world.attrs[u].raw[Attr::Atk.idx()];
                base.attack.scale.mul((self.world.stats[u].atk+raw.mul(p.v("crow_s_2[atk].atk"))).div(self.world.stats[u].atk))
            } else if p.kind==Kind::AllTrait {base.attack.scale.mul(p.trait_scale)} else {base.attack.scale};
            let times=if p.kind==Kind::MainExtra {if index==0 {p.v("attack@times").floor_int() as u32}else{1}}
                else if p.kind==Kind::ExtraProjectile {p.v("cnt").floor_int() as u32}else{attack_times};
            let dtype=if p.kind==Kind::Neural {DamageType::Magical}else{dtype};
            // Extra targets belong to this spell, so recovery and after-spell
            // callbacks run once while every packet still uses damage hosts.
            self.active_attack_deliver(owner,t,times,scale,dtype,index==0);
            if p.kind==Kind::LifeLoss {for _ in 0..times {if self.world.alive[u] {self.active_attack_hp_loss(owner,self.world.stats[u].max_hp.mul(p.v("hp_ratio")));}}}
            if p.kind==Kind::StackDot {
                let entry=self.active_attack_runtime.dots.entry((owner,t)).or_insert((0,self.play_time+Fp::ONE));
                entry.0=(entry.0+1).min(4);
            }
            if p.kind==Kind::Slow {
                if let Some(old)=self.active_attack_runtime.slows.remove(&(owner,t)) {self.remove_buff(old,"literal_hit_slow_refresh");}
                let spec=self.buffs.register(BuffSpec::simple("literal_hit_slow",SourceKind::Skill,Some(p.v("attack@duration")),
                    vec![(Attr::MoveSpeed,FormulaItem::Multiplier,p.v("attack@move_speed"))]));
                if let Some(id)=self.add_buff(spec,t,Some(owner)) {self.active_attack_runtime.slows.insert((owner,t),id);}
            }
            if p.kind==Kind::Silence && !self.active_attack_runtime.silence.contains_key(&(owner,t)) {
                let life=self.skill_state(owner).and_then(|s|s.active).and_then(|b|self.buffs.insts[b as usize].remaining).unwrap();
                if let Some(id)=self.literal_cc_status(owner,t,"silence",life) {self.active_attack_runtime.silence.insert((owner,t),id);}
            }
            if p.kind==Kind::Air && self.world.enemy[t as usize].is_some_and(|e|e.flying) {self.literal_cc_status(owner,t,"sluggish",p.v("attack@sluggish"));}
            if p.kind==Kind::Sticky {
                self.literal_cc_status(owner,t,"sluggish",p.v("attack@sluggish"));
                self.active_attack_runtime.cuts.push(Cut{owner,target:t,next:self.play_time+p.v("attack@interval"),left:4,interval:p.v("attack@interval"),scale:p.v("attack@cut_scale")});
            }
            if matches!(p.kind,Kind::ExtraProjectile|Kind::Sticky) {
                // Assumption: recovery uses round-trip travel at the authored
                // projectile speed; sticky slashes add their stated hold time.
                let travel=crate::route::distance(self.world.pos[u],self.world.pos[t as usize]).mul(Fp::from_int(2)).div(p.v("projectile_speed"));
                let recovery=travel+if p.kind==Kind::Sticky {p.v("attack@cut_duration")}else{Fp::ZERO};
                let timer=&mut self.world.attack[u].as_mut().unwrap().timer;
                timer.remaining=timer.remaining.max(recovery);
            }
        }
        true
    }
    pub(crate) fn active_attack_damage_scale(&self,src:Option<Uid>,t:Uid)->Fp {
        let Some(owner)=src else{return Fp::ONE;};
        if self.skill_state(owner).is_none_or(|s|s.active.is_none()) {return Fp::ONE;}
        self.active_attack_plan(owner).filter(|p|p.kind==Kind::Line&&!self.active_attack_original_range(owner,t)).map_or(Fp::ONE,|p|p.v("damage_scale"))
    }
    pub(crate) fn tick_active_attack(&mut self) {
        let mut dots=std::mem::take(&mut self.active_attack_runtime.dots);
        dots.retain(|&(o,t),_|self.world.alive[o as usize]&&self.world.alive[t as usize]&&self.skill_state(o).is_some_and(|s|s.active.is_some()));
        for (&(o,t),entry) in &mut dots {if self.play_time>=entry.1 {
            entry.1+=Fp::ONE; let p=self.active_attack_plan(o).unwrap();
            self.deal_damage(o,t,self.world.stats[o as usize].atk.mul(p.v("damage_addition")).mul(Fp::from_int(entry.0 as i64)),DamageType::Magical,Fp::ZERO,Fp::ZERO);
        }}
        self.active_attack_runtime.dots=dots;
        let mut cuts=std::mem::take(&mut self.active_attack_runtime.cuts);
        for cut in &mut cuts {while cut.left>0 && self.play_time>=cut.next && self.world.alive[cut.target as usize] {
            cut.left-=1;cut.next+=cut.interval;
            self.active_attack_deliver(cut.owner,cut.target,1,cut.scale,DamageType::Physical,false);
        }}
        cuts.retain(|c|c.left>0&&self.world.alive[c.target as usize]);self.active_attack_runtime.cuts=cuts;
    }
    pub(super) fn finish_active_attack(&mut self,owner:Uid) {
        if self.active_attack_airborne(owner) {self.change_motion_mode(owner,0,true);}
        self.active_attack_runtime.dots.retain(|&(o,_),_|o!=owner);
        let ids:Vec<_>=self.active_attack_runtime.silence.iter().filter(|((o,_),_)|*o==owner).map(|(_,b)|*b).collect();
        for b in ids {self.remove_buff(b,"literal_skill_silence_end");}
        self.active_attack_runtime.silence.retain(|&(o,_),_|o!=owner);
    }
}
