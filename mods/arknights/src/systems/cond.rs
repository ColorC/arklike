//! Runtime of conditional trigger parts (`crate::cond`, C4): owner
//! conditions are re-checked in the operator's update slot (buff toggled on
//! change), stacks are fed by kills / field time, target conditions are
//! read when a packet is built (atk scale) or settled (damage scale).

use crate::battle::Battle;
use crate::buff::{BuffSpec, OverrideType, SourceKind, SpecId};
use crate::cond::{Cond, CondPart};
use crate::data::DamageType;
use crate::event::Sink;
use crate::fp::Fp;
use crate::world::Uid;

/// Per-operator state of one part.
#[derive(Clone, Copy, Debug, Default)]
pub struct CondRt {
    pub buff: Option<u32>,
    pub stacks: i32,
    /// Next field time a `StackEvery` stack is due.
    pub next: Fp,
}

impl<S: Sink> Battle<S> {
    /// One spec per buff-carrying part, per operator template (registered
    /// after every other spec, so C1-C3 spec ids are unchanged).
    pub(crate) fn register_cond_specs(&mut self) {
        let mut all = Vec::new();
        for t in &self.ops {
            let mut v = Vec::new();
            for (key, p) in &t.cond_parts {
                let spec = match p {
                    CondPart::FrontBlockDuringSkill{count}=>Some(BuffSpec::simple(key.clone(),SourceKind::Talent,None,vec![(crate::attributes::Attr::BlockCnt,crate::attributes::FormulaItem::Addition,*count)])),
                    CondPart::TrembleOnFirstEntry { duration, .. } => {
                        let raw=crate::prefab::PrefabBuff{key:"disarmed_combat".into(),load_from_db:true,..Default::default()};
                        let bound=crate::component::bind_buff(&raw,&|k|(k=="not_combat").then_some(duration.to_f64()),true,true).expect("validated first-entry Buff").expect("status Buff");
                        Some(crate::systems::components::spec_of(&bound,SourceKind::Talent,&mut self.programs))
                    }
                    CondPart::AttrWhile { mods, .. } => {
                        let mut s = BuffSpec::simple(key.clone(), SourceKind::Talent, None, mods.clone());
                        s.override_key = String::new();
                        Some(s)
                    }
                    CondPart::StackOnKill { mods, max } | CondPart::StackEvery { mods, max, .. } => {
                        let mut s = BuffSpec::simple(key.clone(), SourceKind::Talent, None, mods.clone());
                        s.override_type = OverrideType::Stack;
                        s.max_stack = *max;
                        Some(s)
                    }
                    _ => None,
                };
                v.push(spec);
            }
            all.push(v);
        }
        self.cond_specs = all.into_iter().map(|v| v.into_iter().map(|s| s.map(|s| {if let Some(g)=&s.graph{self.graph_ev_mask|=g.ev_mask();}self.buffs.register(s)})).collect::<Vec<Option<SpecId>>>()).collect();
    }

    fn op_template(&self, uid: Uid) -> Option<usize> {
        self.world.op[uid as usize].as_ref().map(|o| o.template as usize)
    }

    /// Deploy: state slots, permanent parts.
    pub(crate) fn cond_on_deploy(&mut self, uid: Uid) {
        let Some(t) = self.op_template(uid) else { return };
        if self.ops[t].cond_parts.is_empty() {
            return;
        }
        let rt: Vec<CondRt> = self.ops[t].cond_parts.iter().map(|(_, p)| CondRt { next: if let CondPart::StackEvery { interval, .. } = p { *interval } else { Fp::ZERO }, ..Default::default() }).collect();
        if let Some(op) = self.world.op[uid as usize].as_mut() {
            op.cond = rt;
        }
        for i in 0..self.ops[t].cond_parts.len() {
            if let CondPart::AttrWhile { cond: None, .. } = self.ops[t].cond_parts[i].1 {
                if let Some(spec) = self.cond_specs[t][i] {
                    self.add_buff(spec, uid, Some(uid));
                }
            }
        }
        self.cond_update(uid);
    }

    fn owner_cond(&self, uid: Uid, c: Cond) -> bool {
        let u = uid as usize;
        match c {
            Cond::SelfGroundEnemyInRange | Cond::SelfElementInjuryInRange => {
                let candidates=if matches!(c,Cond::SelfGroundEnemyInRange){&self.live_enemies}else{&self.live_ops};
                candidates.iter().any(|&t|{
                    let n=t as usize;let cell=crate::world::World::cell_of(self.world.pos[n]);
                    if !self.world.alive[n]||cell.row<0||cell.col<0||cell.row>=self.level.height||cell.col>=self.level.width{return false;}
                    let eligible=if matches!(c,Cond::SelfGroundEnemyInRange){self.world.enemy[n].is_some_and(|e|!e.flying)}
                        else{self.world.side[n]==self.world.side[u]&&self.world.op[n].is_some()&&self.world.element[n].bar.iter().any(|&v|v>Fp::ZERO)};
                    let bit=(cell.row*self.level.width+cell.col) as usize;
                    eligible&&self.world.op[u].as_ref().is_some_and(|o|o.range_bits.get(bit/64).is_some_and(|v|v&(1u64<<(bit%64))!=0))
                })
            },
            Cond::SelfAttackSpAllyCount(count)=>self.live_ops.iter().filter(|&&t|self.world.alive[t as usize]&&!self.world.disappeared[t as usize]&&self.world.side[t as usize]==self.world.side[u]&&self.world.unit_meta[t as usize].actual_character&&self.world.op[t as usize].as_ref().is_some_and(|op|self.ops[op.template as usize].skill.as_ref().is_some_and(|s|s.sp_type&2!=0))).count()>=count as usize,
            Cond::SelfHpAbove(r) => self.world.hp[u] > self.world.stats[u].max_hp.mul(r),
            Cond::SelfNoNearbyAllies | Cond::SelfNoAdjacentAllies => {
                let a=crate::world::World::cell_of(self.world.pos[u]);
                !self.live_ops.iter().any(|&t| {
                    let n=t as usize;
                    let p=crate::world::World::cell_of(self.world.pos[n]);
                    t!=uid && self.world.alive[n] && self.world.side[n]==self.world.side[u]
                        && self.world.unit_meta[n].actual_character
                        && if matches!(c,Cond::SelfNoNearbyAllies){(a.row-p.row).abs()<=1&&(a.col-p.col).abs()<=1}else{(a.row-p.row).abs()+(a.col-p.col).abs()==1}
                })
            }
            Cond::OwnerSkillActive => self.skill_state(uid).is_some_and(|s|s.active.is_some()),
            Cond::SelfNotBlocking => self.world.blocker[u].is_none_or(|b|b.used==0),
            Cond::SelfBlockingAtLeast(n) => self.world.blocker[u].map(|b| b.used >= n).unwrap_or(false),
            Cond::SelfDeployedWithin(d) => self.world.op[u].as_ref().map(|o| self.play_time - o.deployed_at < d).unwrap_or(false),
            _ => false,
        }
    }

    pub(crate) fn target_cond(&self, src: Uid, dst: Uid, c: Cond) -> bool {
        let d = dst as usize;
        match c {
            Cond::OwnerSkillActive => self.skill_state(src).is_some_and(|s|s.active.is_some()),
            Cond::TargetFlying => self.world.enemy[d].map(|e| e.flying).unwrap_or(false),
            Cond::TargetBlocked => self.world.blocked_by[d].is_some(),
            Cond::TargetUnblocked => self.world.blocked_by[d].is_none(),
            Cond::TargetNotBlockedBySelf => self.world.blocked_by[d] != Some(src),
            Cond::TargetHpBelow(r) => self.world.hp[d] < self.world.stats[d].max_hp.mul(r),
            Cond::TargetHpAbove(r) => self.world.hp[d] > self.world.stats[d].max_hp.mul(r),
            Cond::TargetAbnormal(bit) => self.world.abnormal[d] & bit != 0,
            _ => false,
        }
    }

    /// Operator update slot: owner conditions and field-time stacks.
    pub(crate) fn cond_update(&mut self, uid: Uid) {
        let Some(t) = self.op_template(uid) else { return };
        if self.ops[t].cond_parts.is_empty() {
            return;
        }
        let u = uid as usize;
        for i in 0..self.ops[t].cond_parts.len() {
            let Some(spec) = self.cond_specs[t][i] else { continue };
            let rt = self.world.op[u].as_ref().map(|o| o.cond[i]).unwrap_or_default();
            match self.ops[t].cond_parts[i].1.clone() {
                CondPart::FrontBlockDuringSkill{..}=>{
                    let front=if self.skill_state(uid).is_some_and(|s|s.active.is_some()) {
                        let op=self.world.op[u].as_ref().unwrap();
                        let (dr,dc)=super::deploy::rotate(0,1,op.range_dir);
                        let source=crate::world::World::cell_of(self.world.pos[u]);
                        self.live_ops.iter().copied().find(|&a|{
                            let n=a as usize;let cell=crate::world::World::cell_of(self.world.pos[n]);
                            a!=uid&&self.world.alive[n]&&self.world.side[n]==self.world.side[u]
                                &&self.world.unit_meta[n].actual_character&&self.world.unit_meta[n].token_host.is_none()
                                &&cell.row==source.row+dr&&cell.col==source.col+dc
                        })
                    }else{None};
                    let same=front.zip(rt.buff).is_some_and(|(a,b)|self.buffs.insts.get(b as usize).is_some_and(|b|!b.finished&&b.owner==a));
                    if !same {
                        if let Some(b)=rt.buff{self.remove_buff(b,"front_skill_condition_off");}
                        let b=front.and_then(|a|self.add_buff(spec,a,Some(uid)));
                        self.world.op[u].as_mut().unwrap().cond[i].buff=b;
                    }
                },
                CondPart::TrembleOnFirstEntry { modes, .. } => {
                    // [STUB validModeIndices] A first-entry aura shares the
                    // owner's real mode, with the same per-target once state.
                    if !modes.is_empty() && !self.world.comp[u].as_ref().is_some_and(|s|s.mode_present&&s.mode_known&&modes.contains(&s.mode)){continue;}
                    let candidates=self.live_enemies.clone();
                    for target in candidates {
                        let e=target as usize;
                        if !self.world.alive[e]||self.world.enemy[e].is_none_or(|e|e.flying){continue;}
                        let c=crate::world::World::cell_of(self.world.pos[e]);
                        if c.row<0||c.col<0||c.row>=self.level.height||c.col>=self.level.width{continue;}
                        let bit=(c.row*self.level.width+c.col) as usize;
                        let inside=self.world.op[u].as_ref().is_some_and(|op|op.range_bits.get(bit/64).is_some_and(|v|v&(1u64<<(bit%64))!=0));
                        if inside&&self.first_entry_seen.insert((uid,i,target)){self.add_buff(spec,target,Some(uid));}
                    }
                }
                CondPart::AttrWhile { cond: Some(c), .. } => {
                    let on = self.owner_cond(uid, c);
                    if on && rt.buff.is_none() {
                        let b = self.add_buff(spec, uid, Some(uid));
                        self.world.op[u].as_mut().expect("op").cond[i].buff = b;
                    } else if !on {
                        if let Some(b) = rt.buff {
                            self.world.op[u].as_mut().expect("op").cond[i].buff = None;
                            self.remove_buff(b, "condition_off");
                        }
                    }
                }
                CondPart::StackEvery { interval, max, .. } => {
                    let on_field = self.play_time - self.world.op[u].as_ref().expect("op").deployed_at;
                    if rt.stacks < max && on_field >= rt.next {
                        self.add_buff(spec, uid, Some(uid));
                        let st = &mut self.world.op[u].as_mut().expect("op").cond[i];
                        st.stacks += 1;
                        st.next += interval;
                    }
                }
                _ => {}
            }
        }
    }

    /// The operator's packet killed an enemy.
    pub(crate) fn cond_on_finish(&mut self,uid:Uid) {
        let held:Vec<_>=self.world.op[uid as usize].as_mut().into_iter().flat_map(|o|o.cond.iter_mut().filter_map(|c|c.buff.take())).collect();
        for b in held{self.remove_buff(b,"condition_source_finished");}
    }

    /// The operator's packet killed an enemy.
    pub(crate) fn cond_on_kill(&mut self, killer: Uid) {
        let Some(t) = self.op_template(killer) else { return };
        for i in 0..self.ops[t].cond_parts.len() {
            if let CondPart::StackOnKill { .. } = self.ops[t].cond_parts[i].1 {
                if let Some(spec) = self.cond_specs[t][i] {
                    if self.world.alive[killer as usize] {
                        self.add_buff(spec, killer, Some(killer));
                    }
                }
            }
        }
    }

    /// Attack packet: atk multiplier and fixed penetration for this target.
    pub(crate) fn cond_attack(&self, uid: Uid, target: Uid, dtype: DamageType) -> Option<(Fp, Fp)> {
        let t = self.op_template(uid)?;
        let near_scale=self.equipment_wave48_a_atk_scale(uid,target);
        if self.ops[t].cond_parts.is_empty() {
            return (near_scale!=Fp::ONE).then_some((near_scale,Fp::ZERO));
        }
        let (mut scale, mut pen) = (near_scale, Fp::ZERO);
        for (_, p) in &self.ops[t].cond_parts {
            match *p {
                CondPart::AtkScaleVs { cond, scale: s } if self.target_cond(uid, target, cond) => scale = scale.mul(s),
                CondPart::Penetrate { def, res } => {
                    pen += match dtype {
                        DamageType::Physical => def,
                        DamageType::Magical => res,
                        _ => Fp::ZERO,
                    }
                }
                _ => {}
            }
        }
        Some((scale, pen))
    }

    /// Damage stage (after the formula, with the fragile / protect factors).
    pub(crate) fn cond_damage_scale(&self, src: Uid, dst: Uid, v: Fp) -> Fp {
        let Some(t) = self.op_template(src) else { return v };
        let mut v = v;
        for (_, p) in &self.ops[t].cond_parts {
            if let CondPart::DamageScaleVs { cond, scale } = *p {
                if self.target_cond(src, dst, cond) {
                    v = v.mul(scale);
                }
            }
        }
        v
    }
}
