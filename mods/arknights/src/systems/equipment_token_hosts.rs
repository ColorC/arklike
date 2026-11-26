//! [STUB Token/EquipmentData] Shared module token lifetime, range and combat.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    data::DamageType,
    equipment_token_hosts::Effect,
    event::Sink,
    fp::Fp,
    world::{Uid, World},
};
use std::collections::{BTreeMap, BTreeSet};
type HeldKey = (Uid, Uid, &'static str);
#[derive(Default)]
pub struct Runtime {
    pub(super) wave47:super::equipment_wave47::TokenRuntime,
    pub(crate) occupied:BTreeMap<Uid,i64>,
    threshold_fired: BTreeSet<Uid>,
    death_fired: BTreeSet<Uid>,
    held: BTreeMap<HeldKey, u32>,
}

impl<S: Sink> Battle<S> {
    pub(crate) fn mode_aura_typewriter_board(&self,t:Uid)->Option<(Fp,Fp,Fp)>{
        self.module_token_effects(t).into_iter().find_map(|e|match e {Effect::TypewriterArmor{far,near,duration}=>Some((far,near,duration)),_=>None})
    }
    pub(crate) fn equipment_token_host_occupied_for(&self,host:Uid,token:&str)->Result<i64,String>{
        let native=crate::equipment_token_hosts::occupied_character_count(token)?;
        let op=self.world.op[host as usize].as_ref().ok_or("token host operator missing")?;
        let t=&self.ops[op.template as usize];
        let slotless=self.shadow54_slotless(host,token)||t.equipment_token_hosts.iter().any(|e|matches!(e,Effect::RogueStats{..}))
            ||t.equipment_tokens.get(token).is_some_and(|p|p.token_hosts.iter().any(|e|matches!(e,Effect::RogueStats{..})));
        let first_free=t.equipment_effects.iter().any(|e|matches!(e,crate::equipment_runtime::Effect::FirstSummonFree));
        let has_token=self.equipment_token_host_runtime.occupied.keys().any(|&uid|self.world.alive[uid as usize]&&self.world.unit_meta[uid as usize].token_host==Some(host));
        Ok(self.dynamic_occupied(token,if slotless || first_free&&!has_token {0}else{native}))
    }
    pub(super) fn module_token_effects(&self, uid: Uid) -> Vec<Effect> {
        let op = self.world.op[uid as usize].as_ref();
        let mut effects = if self.world.unit_meta[uid as usize].token_host.is_none()
            || op.is_some_and(|op| {
                self.ops[op.template as usize].char_id == self.world.unit_meta[uid as usize].id
            }) {
            op.map(|op| self.ops[op.template as usize].equipment_token_hosts.clone())
                .unwrap_or_default()
        } else {
            vec![]
        };
        if let Some(host) = self.world.unit_meta[uid as usize].token_host {
            if let Some(op) = self.world.op[host as usize].as_ref() {
                if let Some(plan) = self.ops[op.template as usize]
                    .equipment_tokens
                    .get(&self.world.unit_meta[uid as usize].id)
                {
                    for e in &plan.token_hosts {
                        if !effects.contains(e) {
                            effects.push(e.clone());
                        }
                    }
                }
                for e in &self.ops[op.template as usize].equipment_token_hosts {
                    if e.inherited_by_token() && !effects.contains(e) {
                        effects.push(e.clone());
                    }
                }
            }
        }
        let mut unique = Vec::new();
        for e in effects {
            if !unique.contains(&e) {
                unique.push(e);
            }
        }
        unique
    }
    pub(crate) fn equipment_token_host_spawn(&mut self, uid: Uid) {
        self.equipment_wave46_spawn(uid);
        if self.world.unit_meta[uid as usize].token_host.is_none() {
            return;
        }
        let host=self.world.unit_meta[uid as usize].token_host.unwrap();
        match self.equipment_token_host_occupied_for(host,&self.world.unit_meta[uid as usize].id){
            Ok(count)=>{if self.equipment_token_host_runtime.occupied.insert(uid,count).is_none(){self.deployed+=count;}},
            Err(e)=>self.refuse(crate::backend::Mech::CharPotentialTrustModule,e),
        }
        for e in self.module_token_effects(uid) {
            if matches!(e,Effect::Wave54Shadow){self.shadow54_validate_token(uid); }
            if let Effect::WolfPen{fixed}=e {
                let ti=self.world.op[host as usize].as_ref().unwrap().template as usize;
                if !self.ops[ti].small_b_talents.iter().any(|p|p.kind==crate::talent_small_b::Kind::WolfPen&&p.bb.get("def_penetrate_fixed")==Some(&fixed)) {
                    self.refuse(crate::backend::Mech::CharPotentialTrustModule,"wolf selected penetration has no matching owner consumer".into());
                }
            }
            if let Effect::Wave48C(k)=&e{self.equipment_wave48_c_token_spawn(uid,k);}
            if let Effect::Wave47(k)=&e{self.equipment_wave47_token_spawn(uid,host,k);}
            if let Effect::ExistingDecoy { prob, hp_loss, res } = e {
                let host = self.world.unit_meta[uid as usize].token_host.unwrap();
                let valid = self.passive_token_profile(host).is_some_and(|p| {
                    p.role == crate::talent_passive_tokens::Role::Decoy
                        && p.board.get("prob") == Some(&prob)
                        && p.board.get("hp_ratio") == Some(&hp_loss)
                }) && self.world.attrs[uid as usize].raw[Attr::MagicResistance.idx()]
                    == res;
                if !valid {
                    self.refuse(
                        crate::backend::Mech::CharPotentialTrustModule,
                        "module decoy token's ordinary role/data host is absent or inconsistent"
                            .into(),
                    );
                }
            }
            if let Effect::ExistingOtter{speed}=e {
                if !self.passive_token_profile(host).is_some_and(|p|p.role==crate::talent_passive_tokens::Role::Otter&&p.board.get("attack_speed")==Some(&speed)){self.refuse(crate::backend::Mech::CharPotentialTrustModule,"ordinary otter selected speed missing".into());}
            }
            if let Effect::ExistingRespawn{delta}=e {
                if !self.passive_token_profile(host).is_some_and(|p|p.board.get("respawn_time")==Some(&delta)){self.refuse(crate::backend::Mech::CharPotentialTrustModule,"ordinary shadow selected respawn data missing".into());}
            }
            if let Effect::Lifetime { seconds } = e {
                self.set_crowd_token_end(uid, Some(self.play_time + seconds));
            }
        }
        self.equipment_token_host_tick();
    }
    pub(super) fn module_token_hold(
        &mut self,
        key: HeldKey,
        mods: Vec<(Attr, FormulaItem, Fp)>,
        wanted: &mut BTreeSet<HeldKey>,
    ) {
        wanted.insert(key);
        if let Some(&b) = self.equipment_token_host_runtime.held.get(&key) {
            if !self.buffs.insts[b as usize].finished && self.buffs.spec_of(b).mods == mods {
                return;
            }
            self.remove_buff(b, "module_token_host_refresh");
        }
        let mut spec=BuffSpec::simple(key.2,SourceKind::Talent,None,mods);
        if key.2=="module_token_hidden" {spec.independent_source=true;spec.abnormal=crate::buff::ABN_INVISIBLE;spec.native_abnormal_flags=Ok(1<<9);}
        if key.2=="module_camera_reveal" {spec.abnormal_immune=crate::buff::ABN_INVISIBLE;spec.native_abnormal_immune=Ok(1<<9);}
        let spec=self.buffs.register(spec);
        if let Some(b) = self.add_buff(spec, key.1, Some(key.0)) {
            self.equipment_token_host_runtime.held.insert(key, b);
        }
    }
    pub(crate) fn equipment_token_host_union_range(&self, host: Uid, target: Uid) -> bool {
        self.multi_target_in_range(host, target)
            || self.live_ops.iter().copied().any(|t| {
                self.world.alive[t as usize]
                    && self.world.unit_meta[t as usize].token_host == Some(host)
                    && self.multi_target_in_range(t, target)
            })
    }
    pub(crate) fn equipment_token_host_tick(&mut self) {
        let mut wanted = BTreeSet::new();
        for uid in self.live_ops.clone() {
            let n = uid as usize;
            if !self.world.alive[n] {
                continue;
            }
            let host = self.world.unit_meta[n].token_host;
            self.equipment_wave46_same_skill_tick(uid,host,&mut wanted);
            for e in self.module_token_effects(uid) {
                match e {
                    Effect::WolfSteal{..}=>self.wave54_wolf_token_tick(uid,&mut wanted),
                    Effect::Wave48C(k)=>self.equipment_wave48_c_token_tick(uid,&k),
                    Effect::Wave47(k)=>self.equipment_wave47_token_tick(uid,&k,&mut wanted),
                    Effect::Wave46(k)=>self.equipment_wave46_token_tick(uid,host,&k,&mut wanted),
                    Effect::Hidden{duration,share} if host.is_some() => {
                        let h=host.unwrap();let age=self.play_time-self.world.op[n].as_ref().unwrap().deployed_at;
                        if age<duration {
                            self.module_token_hold((uid,uid,"module_token_hidden"),vec![],&mut wanted);
                            if share&&self.world.alive[h as usize] {let a=World::cell_of(self.world.pos[n]);let b=World::cell_of(self.world.pos[h as usize]);if (a.row-b.row).abs()+(a.col-b.col).abs()<=1{self.module_token_hold((uid,h,"module_token_hidden"),vec![],&mut wanted);}}
                        }
                    }
                    Effect::RevealSlow{speed} if host.is_some()=>{
                        let a=World::cell_of(self.world.pos[n]);for enemy in self.live_hostiles(){let b=World::cell_of(self.world.pos[enemy as usize]);if self.world.alive[enemy as usize]&&(a.row-b.row).abs()<=1&&(a.col-b.col).abs()<=1{self.module_token_hold((uid,enemy,"module_camera_reveal"),vec![(Attr::MoveSpeed,FormulaItem::Multiplier,speed)],&mut wanted);}}
                    }
                    Effect::Mechanical{speed,..} if host.is_some()=>{self.module_token_hold((uid,uid,"module_mechanical_speed"),vec![(Attr::AttackSpeed,FormulaItem::Addition,speed)],&mut wanted);}

                    Effect::HostRangeStats { def, speed }
                        if host.is_some_and(|h| {
                            self.world.alive[h as usize] && self.multi_target_in_range(h, uid)
                        }) =>
                    {
                        self.module_token_hold(
                            (uid, uid, "module_token_range_stats"),
                            vec![
                                (Attr::Def, FormulaItem::Multiplier, def),
                                (Attr::AttackSpeed, FormulaItem::Addition, speed),
                            ],
                            &mut wanted,
                        );
                    }
                    Effect::RogueStats { hp, atk, .. } if host.is_some() => {
                        self.module_token_hold(
                            (uid, uid, "module_token_rogue_stats"),
                            vec![
                                (Attr::MaxHp, FormulaItem::Multiplier, hp),
                                (Attr::Atk, FormulaItem::Multiplier, atk),
                            ],
                            &mut wanted,
                        );
                    }
                    Effect::SeaOperatorCount { count, atk } => {
                        let owner = host.unwrap_or(uid);
                        if !self.world.alive[owner as usize] {
                            continue;
                        }
                        // The same operator in host and sea-creature ranges
                        // counts once; the owner and summons are not “其他干员”.
                        let total = self
                            .live_ops
                            .iter()
                            .copied()
                            .filter(|&t| {
                                t != owner
                                    && self.world.alive[t as usize]
                                    && self.world.side[t as usize]
                                        == self.world.side[owner as usize]
                                    && self.world.unit_meta[t as usize].actual_character
                                    && self.world.unit_meta[t as usize].token_host.is_none()
                                    && self.equipment_token_host_union_range(owner, t)
                            })
                            .count();
                        if total >= count as usize {
                            self.module_token_hold(
                                (owner, owner, "module_sea_operator_count"),
                                vec![(Attr::Atk, FormulaItem::Multiplier, atk)],
                                &mut wanted,
                            );
                        }
                    }
                    _ => {}
                }
            }
            self.equipment_token_host_after_damage(uid);
        }
        let stale: Vec<_> = self
            .equipment_token_host_runtime
            .held
            .keys()
            .filter(|k| !wanted.contains(k))
            .copied()
            .collect();
        for key in stale {
            if let Some(b) = self.equipment_token_host_runtime.held.remove(&key) {
                self.remove_buff(b, "module_token_host_condition_off");
            }
        }
    }
    fn module_token_burst(&mut self, uid: Uid, value: Fp, stun: Fp) {
        let centre = World::cell_of(self.world.pos[uid as usize]);
        // Authored x-4 is the centre plus eight neighboring cells. No fitted
        // metric radius replaces this grid range.
        let targets: Vec<_> = self.live_hostiles().iter()
            .copied()
            .filter(|&t| {
                let p = World::cell_of(self.world.pos[t as usize]);
                self.world.alive[t as usize]
                    && self.world.side[t as usize] != self.world.side[uid as usize]
                    && (p.row - centre.row).abs() <= 1
                    && (p.col - centre.col).abs() <= 1
            })
            .collect();
        for t in targets {
            self.literal_cc_status(uid, t, "stun", stun);
            self.deal_damage(uid, t, value, DamageType::True, Fp::ZERO, Fp::ZERO);
        }
    }
    /// Ordinary settlement checks the strict threshold immediately; the tick
    /// also catches authored HP loss that is not a damage packet.
    pub(crate) fn equipment_token_host_after_damage(&mut self, uid: Uid) {
        if !self.world.alive[uid as usize]
            || self.world.unit_meta[uid as usize].token_host.is_none()
            || self
                .equipment_token_host_runtime
                .threshold_fired
                .contains(&uid)
        {
            return;
        }
        for e in self.module_token_effects(uid) {
            if let Effect::Burst {
                threshold: Some(r),
                value,
                stun,
            } = e
            {
                if self.world.hp[uid as usize] < self.world.stats[uid as usize].max_hp.mul(r) {
                    self.equipment_token_host_runtime
                        .threshold_fired
                        .insert(uid);
                    self.module_token_burst(uid, value, stun);
                    break;
                }
            }
        }
    }
    pub(crate) fn equipment_token_host_finish(&mut self, uid: Uid, by: Option<Uid>, code: u8) {
        self.runtime_module_token_finished(uid);
        if let Some(count)=self.equipment_token_host_runtime.occupied.remove(&uid){
            self.deployed-=count;
            // [STUB free_summon[token]] Keep exactly N-1 occupied slots while
            // any of this host's tokens survive, regardless of which UID leaves.
            if count==0 {
                if let Some(host)=self.world.unit_meta[uid as usize].token_host {
                    let first_free=self.world.op[host as usize].as_ref().is_some_and(|op|self.ops[op.template as usize].equipment_effects.iter().any(|e|matches!(e,crate::equipment_runtime::Effect::FirstSummonFree)));
                    if first_free {
                        if let Some((&survivor,&paid))=self.equipment_token_host_runtime.occupied.iter().find(|(&u,&n)|n>0&&self.world.alive[u as usize]&&self.world.unit_meta[u as usize].token_host==Some(host)) {
                            self.equipment_token_host_runtime.occupied.insert(survivor,0);self.deployed-=paid;
                        }
                    }
                }
            }
        }
        if crate::world::finish::is_death(code) {
            if self.world.unit_meta[uid as usize].token_host.is_some()
                && self.equipment_token_host_runtime.death_fired.insert(uid)
            {
                for e in self.module_token_effects(uid) {
                    if let Effect::Burst { value, stun, .. } = e {
                        self.module_token_burst(uid, value, stun);
                        break;
                    }
                }
            }
            if let Some(killer) = by.filter(|&s| {
                self.world.enemy[uid as usize].is_some()
                    && self.world.side[s as usize] != self.world.side[uid as usize]
            }) {
                if let Some(host) = self.world.unit_meta[killer as usize].token_host {
                    for e in self.module_token_effects(killer) {
                        if let Effect::KillHostSp { sp } = e {
                            self.modify_entity_sp(host, sp, true, "module_token_kill_sp");
                        }
                    }
                }
            }
        }
        let stale: Vec<_> = self
            .equipment_token_host_runtime
            .held
            .keys()
            .filter(|(s, t, _)| *s == uid || *t == uid)
            .copied()
            .collect();
        for key in stale {
            if let Some(b) = self.equipment_token_host_runtime.held.remove(&key) {
                self.remove_buff(b, "module_token_host_finished");
            }
        }
    }
    pub(crate) fn equipment_token_host_output_scale(&self, src:Uid,dst:Uid)->Fp{
        self.module_token_effects(src).iter().filter_map(|e|match e{Effect::Mechanical{scale,..}if self.world.unit_meta[dst as usize].filter_tags.iter().any(|s|s=="machine"||s=="mechanical")=>Some(*scale),_=>None}).fold(Fp::ONE,|a,b|a.mul(b))
    }
    pub(crate) fn equipment_token_host_attack_scale(&self, src: Uid, dst: Uid) -> Fp {
        self.module_token_effects(src)
            .iter()
            .fold(Fp::ONE, |scale, e| match *e {
                Effect::BlockedAtk { scale: s }
                    if self.world.blocked_by[dst as usize].is_some() =>
                {
                    scale.mul(s)
                }
                _ => scale,
            })
    }
    pub(crate) fn equipment_token_host_taken_scale(&self, dst: Uid, dtype: DamageType) -> Fp {
        if !matches!(dtype, DamageType::Physical | DamageType::Magical) {
            return Fp::ONE;
        }
        let Some(blocker) = self.world.blocked_by[dst as usize] else {
            return Fp::ONE;
        };
        self.module_token_effects(blocker)
            .iter()
            .filter_map(|e| {
                if let Effect::BlockedFragile { scale } = e {
                    Some(*scale)
                } else {
                    None
                }
            })
            .max()
            .unwrap_or(Fp::ONE)
    }
    pub(crate) fn equipment_token_host_heal_scale(&self, dst: Uid) -> Fp {
        if self.world.unit_meta[dst as usize].token_host.is_none() {
            return Fp::ONE;
        }
        self.module_token_effects(dst)
            .iter()
            .filter_map(|e| {
                if let Effect::RogueStats { heal, .. } = e {
                    Some(*heal)
                } else {
                    None
                }
            })
            .max()
            .unwrap_or(Fp::ONE)
    }
    pub(crate) fn equipment_token_host_slotless(&self, uid: Uid) -> bool {
        self.world.unit_meta[uid as usize].token_host.is_some()
            && self
                .module_token_effects(uid)
                .iter()
                .any(|e| matches!(e, Effect::RogueStats { .. }))
    }
}
