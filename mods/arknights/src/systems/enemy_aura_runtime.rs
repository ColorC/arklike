//! [STUB AuraAbility] Ordinary aura attachment, contact and disposal hosts.
use crate::{
    battle::Battle,
    component::{CKind, CRange},
    enemy_aura_runtime::{Condition, Physics, Validator},
    event::Sink,
    fp::Fp,
    world::Uid,
};
impl<S: Sink> Battle<S> {
    pub(crate) fn aura_validator_matches(&self, owner: Uid, target: Uid, v: &Validator) -> bool {
        if !self.passes(owner, target, v.filter)
            || !self.passes_masks(target, (v.profession, v.rarity))
        {
            return false;
        }
        // Attributes.GetAbnormalFlag, read as Nodes.CheckAbnormalFlag reads it (Op::CheckAbnormal); empty
        // outside attachment validators.
        if v.abnormal.iter().any(|&(bit, carry)| (self.world.abnormal[target as usize] & bit != 0) != carry) {
            return false;
        }
        match &v.condition {
            Condition::Any => true,
            Condition::TokenOrHost { same_host } => {
                // [STUB TokenOrHostTargetValidator] Description's own summon
                // never includes an unrelated operator's identical token.
                // 假设：same-host means token siblings; the default relation
                // is the direct host/token link in either direction.
                let host = |u: Uid| self.world.host[u as usize]
                    .or(self.world.unit_meta[u as usize].token_host);
                if *same_host { host(owner).is_some() && host(owner) == host(target) }
                else { host(target) == Some(owner) || host(owner) == Some(target) }
            }
            Condition::RootTile => {
                crate::world::World::cell_of(self.world.pos[owner as usize])
                    == crate::world::World::cell_of(self.world.pos[target as usize])
            }
            Condition::Id { value, reverse } => {
                (self.world.unit_meta[target as usize].id == *value) != *reverse
            }
            Condition::Tags { values, and, unset } => {
                let has = |k: &String| {
                    self.world.unit_meta[target as usize]
                        .filter_tags
                        .contains(k)
                };
                (if *and {
                    values.iter().all(has)
                } else {
                    values.iter().any(has)
                }) != *unset
            }
            Condition::Buffs {
                keys,
                exclude,
                source,
                host,
            } => {
                let target = if *host {
                    self.world.host[target as usize]
                        .or(self.world.unit_meta[target as usize].token_host)
                        .unwrap_or(target)
                } else {
                    target
                };
                let has = self.buffs.by_owner.get(target as usize).is_some_and(|ids| {
                    ids.iter().any(|&b| {
                        let b = &self.buffs.insts[b as usize];
                        !b.finished
                            && (!*source || b.source == Some(owner))
                            && keys.contains(&self.buffs.specs[b.spec as usize].key)
                    })
                });
                has != *exclude
            }
            Condition::Enemy {
                levels,
                motion,
                allow_none,
                way,
                blocked,
            } => {
                self.enemy_selector_options(target, *levels, *motion, *allow_none, *way)
                    && (!*blocked || self.world.blocked_by[target as usize] == Some(owner))
            }
            Condition::Multi {
                and,
                children,
                inverted,
            } => {
                // [STUB MultiTargetValidator] Treat inverted members as negated
                // predicates in the same AND/OR group (text does not specify order).
                if *and {
                    children
                        .iter()
                        .all(|c| self.aura_validator_matches(owner, target, c))
                        && inverted
                            .iter()
                            .all(|c| !self.aura_validator_matches(owner, target, c))
                } else {
                    children
                        .iter()
                        .any(|c| self.aura_validator_matches(owner, target, c))
                        || inverted
                            .iter()
                            .any(|c| !self.aura_validator_matches(owner, target, c))
                }
            }
        }
    }
    fn aura_inside(&self, owner: Uid, target: Uid, range: CRange, p: &Physics) -> bool {
        let me = self.world.pos[owner as usize];
        let pos = self.world.pos[target as usize];
        if let Some(grids)=&p.fixed_grid {
            let me=crate::world::World::cell_of(me);let target=crate::world::World::cell_of(pos);
            // [STUB ConstBoxRange] Grid assets use the placed unit's facing.
            let dir=self.world.op[owner as usize].as_ref().map(|o|o.range_dir).unwrap_or(crate::snapshot::Direction::Right);
            return grids.iter().any(|&(r,c)|{let(r,c)=crate::systems::deploy::rotate(r,c,dir);target.row==me.row+r&&target.col==me.col+c});
        }
        if let Some(shapes) = &p.geometry {
            return shapes
                .iter()
                .any(|s| s.contains((pos.0 - me.0, pos.1 - me.1)));
        }
        match range {
            CRange::Global => true,
            CRange::Circle(r) => crate::route::distance(me, pos) <= r,
            CRange::Box { half_w, half_h } => {
                (me.0 - pos.0).abs() <= half_w && (me.1 - pos.1).abs() <= half_h
            }
            // A7: AutoLoadBoxRange contains an enemy whose Collider2D overlaps
            // a range cell, as the attack search (combat.rs
            // op_ordinary_range_contains). P3 c10-ifrit (20261118-075711).
            CRange::OwnerRange if self.world.enemy[target as usize].is_some() => self.op_ordinary_range_contains(owner, target),
            CRange::OwnerRange => {
                let c = crate::world::World::cell_of(pos);
                if c.row < 0 || c.col < 0 || c.row >= self.level.height || c.col >= self.level.width
                {
                    return false;
                }
                let idx = (c.row * self.level.width + c.col) as usize;
                self.world.op[owner as usize].as_ref().is_some_and(|o| {
                    o.range_bits
                        .get(idx / 64)
                        .is_some_and(|v| v & (1u64 << (idx % 64)) != 0)
                })
            }
        }
    }
    pub(crate) fn physics_aura_contact(
        &mut self,
        owner: Uid,
        t: usize,
        i: usize,
        range: CRange,
        exclude_self: bool,
        p: &Physics,
    ) {
        // [STUB AuraAbility] Contact identity outlives timed/instant Buffs:
        // staying inside must never restart an expired effect every frame.
        let selector=self.comp_ability(t,i).selector.clone().filter(|s|s.class!="EmptyRangeSelector");
        let selected=if let Some(selector)=selector {
            match self.find_selector_targets(owner,owner,&selector,&[]) {
                Ok(targets)=>Some(targets),
                Err(reason)=>{self.refuse(crate::backend::Mech::Component,reason);return;}
            }
        }else{None};
        let cands: Vec<_> = self
            .world
            .registered_units
            .iter()
            .copied()
            .filter(|&e| {
                self.world.alive[e as usize]
                    && !self.reborning(e)
                    && !(exclude_self && e == owner)
                    && selected.as_ref().is_none_or(|targets|targets.contains(&e))
                    && self.aura_inside(owner, e, range, p)
                    && self.aura_validator_matches(owner, e, &p.validator)
            })
            .collect();
        let Some(st) = self.world.comp[owner as usize].as_mut() else {
            return;
        };
        let old = st.aura_targets.clone();
        let seen = st.aura_seen.clone();
        st.aura_targets
            .retain(|&(a, e)| a as usize != i || cands.contains(&e));
        let all = std::mem::take(&mut st.aura);
        let mut retained = Vec::new();
        for (a, e, b) in all {
            if a as usize != i || cands.contains(&e) {
                retained.push((a, e, b));
            } else if p.remove_leave {
                self.remove_buff(b, "aura_leave");
            }
            // When remove_leave=false the Buff survives unmanaged until its
            // own duration, matching the passing-enemy timed blessing text.
        }
        let specs = self.comp_specs[t][i].main.clone();
        if let Some(st) = self.world.comp[owner as usize].as_mut() {
            st.aura.extend(retained);
        }
        for e in cands {
            if old.contains(&(i as u16, e)) {
                continue;
            }
            // Publish the contact before ON_BUFF_START: that callback can
            // switch mode, kill the source or reenter the ability dispatcher.
            if let Some(st) = self.world.comp[owner as usize].as_mut() {
                st.aura_targets.push((i as u16, e));
                if !st.aura_seen.contains(&(i as u16, e)) {
                    st.aura_seen.push((i as u16, e));
                }
            }
            if !p.once || !seen.contains(&(i as u16, e)) {
                for &spec in &specs {
                    if let Some(b) = self.add_independent_buff(spec, e, Some(owner)) {
                        let attached = self.world.comp[owner as usize]
                            .as_ref()
                            .is_some_and(|st| st.physics_attached.get(i) == Some(&true));
                        if attached {
                            if let Some(st) = self.world.comp[owner as usize].as_mut() {
                                st.aura.push((i as u16, e, b));
                            }
                        } else {
                            if p.remove_detach {
                                self.remove_buff(b, "aura_detached_during_start");
                            }
                            return;
                        }
                    }
                }
            }
        }
    }
    pub(crate) fn physics_aura_fake_death(&mut self, owner: Uid) {
        let Some(t) = self.comp_tpl(owner) else {
            return;
        };
        for i in 0..self.comp_n(t) {
            if matches!(&self.comp_ability(t,i).kind,CKind::Aura{physics:Some(p),..}if !p.ignore_fake_death)
            {
                self.comp_detach(owner, i);
            }
        }
    }
    pub(crate) fn physics_aura_reborn(&mut self, owner: Uid) {
        let Some(t) = self.comp_tpl(owner) else {
            return;
        };
        for i in 0..self.comp_n(t) {
            if matches!(
                &self.comp_ability(t, i).kind,
                CKind::Aura {
                    physics: Some(_),
                    ..
                }
            ) && self.comp_active(owner, t, i)
            {
                self.comp_attach(owner, t, i);
            }
        }
    }
    pub(crate) fn physics_aura_reborning_tick(&mut self, owner: Uid) {
        let Some(t) = self.comp_tpl(owner) else {
            return;
        };
        for i in 0..self.comp_n(t) {
            if let CKind::Aura {
                physics: Some(p),
                range,
                exclude_self,
                ..
            } = self.comp_ability(t, i).kind.clone()
            {
                if p.ignore_fake_death
                    && self.world.comp[owner as usize]
                        .as_ref()
                        .is_some_and(|s| s.physics_attached.get(i) == Some(&true))
                {
                    self.physics_aura_contact(owner, t, i, range, exclude_self, &p);
                }
            }
        }
    }
    /// AuraAbility.OnTriggerEnter2D / OnTriggerExit2D are Unity
    /// physics callbacks, not the owner's update slot: BattleController.OnTick
    ///  runs Physics2D.Simulate (L414, auto simulation off) after
    /// ObjectManager.OnFixedUpdate (L272, every unit's tick), Map.OnFixedUpdate
    /// and PlayerOperationQueue.Drain, so a contact sees this frame's position
    /// of every unit whatever the unit order. The enter goes through
    /// TrigOrQueueFixedEntityEvent (owner alive, or
    /// `_ignoreOwnerFakeDeath`). P3 c10-ifrit (20261118-075711): ifrit_t_1
    /// lands on the first frame whose own enemy position overlaps the range,
    /// also for the enemies that tick after Ifrit (gopro #3 at 953, not 954).
    pub(crate) fn tick_physics_aura_contacts(&mut self) {
        for owner in 0..self.world.len() as Uid {
            if !self.world.alive[owner as usize] {
                continue;
            }
            let Some(t) = self.comp_tpl(owner) else {
                continue;
            };
            for i in 0..self.comp_n(t) {
                // Borrow the kind; only the physics plan (an Arc) is cloned
                // (cloning the whole CKind -- its buff graphs -- for every
                // component of every unit each frame was the hot spot).
                let (p, range, exclude_self) = match &self.comp_ability(t, i).kind {
                    CKind::Aura { physics: Some(p), range, exclude_self, .. } => (p.clone(), *range, *exclude_self),
                    _ => continue,
                };
                if !self.world.comp[owner as usize]
                    .as_ref()
                    .is_some_and(|s| s.physics_attached.get(i) == Some(&true))
                {
                    continue;
                }
                let live = if self.reborning(owner) {
                    p.ignore_fake_death
                } else {
                    self.comp_active(owner, t, i)
                };
                if live {
                    self.physics_aura_contact(owner, t, i, range, exclude_self, &p);
                }
            }
        }
    }
}
impl<S: Sink> Battle<S> {
    pub(crate) fn aura_push_node(
        &mut self,
        cx: &crate::systems::nodes::Ctx,
        p: &crate::enemy_aura_runtime::PushPlan,
    ) -> bool {
        use crate::enemy_aura_runtime::PushPlan;
        let Some(target) = cx
            .buff
            .map(|b| self.buffs.insts[b as usize].owner)
            .or(cx.target)
        else {
            return false;
        };
        match p {
            PushPlan::Record { source } => {
                let Some(source) = self.node_role(cx, *source) else {
                    return false;
                };
                let from = self.world.pos[source as usize];
                let to = self.world.pos[target as usize];
                let (dx, dy) = (to.0 - from.0, to.1 - from.1);
                // [STUB RistarRecordDirection] The text gives four-way pushing.
                // Assume dominant source-to-orb axis; a tie prefers horizontal.
                let dir = if dx.abs() >= dy.abs() {
                    (if dx >= Fp::ZERO { 1 } else { -1 }, 0)
                } else {
                    (0, if dy >= Fp::ZERO { 1 } else { -1 })
                };
                self.world.comp[target as usize]
                    .get_or_insert_with(Default::default)
                    .aura_push = Some(dir);
                // This class's directional donor feeds the template's ordinary
                // AssignBuffBlackboardFromOthers node, rather than a fake success.
                let id = self.buffs.by_owner[target as usize]
                    .iter()
                    .copied()
                    .find(|&b| {
                        !self.buffs.insts[b as usize].finished
                            && self.buffs.spec_of(b).key == "ally_source_direction"
                    });
                let id = if let Some(id) = id {
                    Some(id)
                } else {
                    let spec = self.buffs.register(crate::buff::BuffSpec::simple(
                        "ally_source_direction",
                        crate::buff::SourceKind::EnemyTalent,
                        None,
                        vec![],
                    ));
                    self.add_buff(spec, target, Some(source))
                };
                let Some(id) = id else {
                    return false;
                };
                let direction = match dir {
                    (1, 0) => 0.,
                    (0, 1) => 1.,
                    (-1, 0) => 2.,
                    _ => 3.,
                };
                self.rt_numbers
                    .entry(id)
                    .or_default()
                    .insert("ally_source_direction".into(), direction);
                true
            }
            PushPlan::HasTile { keys } | PushPlan::Move { keys } => {
                let Some((dx, dy)) = self.world.comp[target as usize]
                    .as_ref()
                    .and_then(|s| s.aura_push)
                else {
                    return false;
                };
                let old = crate::world::World::cell_of(self.world.pos[target as usize]);
                let next = crate::data::Cell {
                    row: old.row + dy,
                    col: old.col + dx,
                };
                if self
                    .level
                    .tile(next)
                    .is_none_or(|tile| !keys.contains(&tile.key))
                {
                    return false;
                }
                if matches!(p, PushPlan::Move { .. }) {
                    self.release_block(target);
                    let pos = crate::route::centre(next);
                    self.world.pos[target as usize] = pos;
                    if let Some(steer) = self.world.steer[target as usize].as_mut() {
                        steer.pos = crate::steering::V2 {
                            x: pos.0.as_f32(),
                            y: pos.1.as_f32(),
                        };
                        steer.velocity = crate::steering::V2::ZERO;
                    }
                    self.node_tile = Some(old);
                }
                true
            }
        }
    }
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        battle::Battle,
        event::{NullSink, Side},
        fp::Fp,
    };
    fn p014_field() -> Battle<NullSink> {
        let snap=crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_4-2","rogue_3");
        Battle::new(crate::c10e_tests::data().unwrap(),&snap,NullSink,false).unwrap()
    }
    #[test]
    // TEXT 研究成功 "吸收范围内的实验产物回复技力，技力满时启动": child selector retains the real range and driver validator.
    fn p014_power_armor_absorbs_marked_driver_in_range() {
        let mut b=p014_field();
        assert!(!b.refused.iter().any(|(_,k)|k.contains("rmtarmn")),"{:?}",b.refused);
        let mut inst=b.level.predefined.iter().find(|p|p.key=="trap_077_rmtarmn").unwrap().clone();
        for key in ["trap_075_bgarmn","trap_076_bgarms","trap_077_rmtarmn"] {
            inst.key=key.into();
            let t=crate::predefined::source_template(crate::c10e_tests::data().unwrap(),&inst,crate::predefined_assets::entity(key).unwrap(),&[],None).unwrap();
            assert!(t.refusals.is_empty(),"{key}: {:?}",t.refusals);
        }
        for key in ["trap_075_bgarmn","trap_077_rmtarmn"] {
            let op=b.ops.iter().find(|o|o.char_id==key).unwrap_or_else(||panic!("{key}: {:?}",b.refused));
            assert!(op.refusals.is_empty(),"{key}: {:?}",op.refusals);
        }
        let owner=b.live_ops.iter().copied().find(|&u|b.world.unit_meta[u as usize].id=="trap_077_rmtarmn").unwrap();
        let driver=p014_driver(&mut b,owner,0.5);
        b.comp_update(owner);
        assert!(!b.world.alive[driver as usize],"marked experimental product is absorbed: {:?}",b.refused);
        assert!(b.skill_state(owner).unwrap().sp>Fp::ZERO,"absorption grants SP: {:?}",b.refused);
        b.world.hp[owner as usize]=b.world.stats[owner as usize].max_hp.div(Fp::from_int(2));
        let mut skill=b.skill_state(owner).unwrap();skill.sp=Fp::from_int(100);b.set_skill_state(owner,skill);
        let plan=b.ops[skill.def as usize].skill.as_ref().unwrap().prefab.as_ref().unwrap();
        assert_eq!(plan.during.len(),1);assert_eq!(plan.during[0].buffs.len(),2);
        let spawned=b.spawned;
        assert!(b.cast_skill(owner,"auto"),"{:?}",b.refused);
        b.flush_finished_buffs_native(owner);
        assert!(!b.world.alive[owner as usize],"activation withdraws the shell: {:?}",b.refused);
        assert_eq!(b.spawned,spawned+1,"authored branch summons exactly one armor");
        let active=*b.live_enemies.last().unwrap();
        assert_eq!(b.world.hp[active as usize],b.world.stats[active as usize].max_hp.div(Fp::from_int(2)));
        assert!(b.refused.is_empty(),"{:?}",b.refused);
    }
    fn p014_driver(b:&mut Battle<NullSink>,owner:u32,distance:f64)->u32 {
        let template=b.level.enemies.iter().position(|e|e.prefab=="enemy_1251_lysyta").unwrap();
        let route=b.plans.iter().position(Option::is_some).unwrap();
        b.spawn_enemy(template,route,Fp::ZERO,Fp::ZERO,(0,0,0));
        let driver=*b.live_enemies.last().unwrap();
        b.world.pos[driver as usize]=b.world.pos[owner as usize];b.world.pos[driver as usize].0+=Fp::from_data(distance);
        driver
    }
    #[test]
    // TEXT 研究成功 "吸收范围内的实验产物回复技力，技力满时启动": out-of-range, unmarked, opposing-side products and a full shell are never absorbed.
    fn p014_power_armor_rejects_outside_unmarked_opposing_and_full_sp() {
        let mut b=p014_field();
        let owner=b.live_ops.iter().copied().find(|&u|b.world.unit_meta[u as usize].id=="trap_077_rmtarmn").unwrap();
        let far=p014_driver(&mut b,owner,1.1);
        let opposing=p014_driver(&mut b,owner,0.5);b.world.side[opposing as usize]=Side::Ally;
        let unmarked=unit(&mut b,Side::Enemy,0);b.world.pos[unmarked as usize]=b.world.pos[owner as usize];
        b.comp_update(owner);
        assert!([far,opposing,unmarked].iter().all(|&u|b.world.alive[u as usize]));
        assert_eq!(b.skill_state(owner).unwrap().sp,Fp::ZERO);
        assert!(b.world.alive[owner as usize],"below full SP shell stays inactive");
        let mut skill=b.skill_state(owner).unwrap();skill.sp=Fp::from_int(100);b.set_skill_state(owner,skill);
        let driver=p014_driver(&mut b,owner,0.5);b.comp_update(owner);
        assert!(b.world.alive[driver as usize],"a full shell stops absorbing products");
        assert_eq!(b.skill_state(owner).unwrap().sp,Fp::from_int(100));
        assert!(b.refused.is_empty(),"{:?}",b.refused);
    }
    #[test]
    // TEXT AuraAbility _passiveBuffs "光环": own passives attach once and leave with their ability; recipient Buffs use the same ordinary store.
    fn passive_attach_consumes_specs_and_detach_cleans() {
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            NullSink,
            false,
        )
        .unwrap();
        let path = "enemy_10054_cjhot/Talents/aoe";
        let p = crate::prefab::get().enemy("enemy_10054_cjhot").unwrap();
        let mut t = b.level.enemies[0].clone();
        t.prefab = "enemy_10054_cjhot".into();
        t.comp = crate::component::compile(&t, &|_| false);
        let i = t
            .comp
            .abilities
            .iter()
            .position(|a| a.path == path)
            .expect("cjhot aura");
        b.level.enemies[0] = t;
        b.register_comp_specs();
        let mut attrs = [Fp::ZERO; N_ATTR];
        attrs[Attr::MaxHp.idx()] = Fp::from_int(10000);
        let u = b
            .world
            .spawn(Side::Enemy, 1, (Fp::ONE, Fp::ONE), AttrSet::new(attrs));
        b.buffs.ensure_owner(u);
        b.world.enemy[u as usize] = Some(crate::world::EnemyComp {
            template: 0,
            block_cost: 1,
            apply_way: 0,
            range_radius: Fp::ONE,
            life_point_reduce: 1,
            flying: false,
            unblockable: false,
            unharmful: false,
            always_count_as_killed: false,
        });
        b.world.comp[u as usize] = Some(crate::systems::components::CompState {
            on: vec![false; b.comp_n(0)],
            latched: vec![false; b.comp_n(0)],
            ..Default::default()
        });
        b.comp_attach(u, 0, i);
        let held = b.world.comp[u as usize].as_ref().unwrap().held.clone();
        assert_eq!(held.len(), 1);
        let bid = held[0].1;
        assert_eq!(b.buffs.insts[bid as usize].owner, u);
        assert!(!b.buffs.insts[bid as usize].finished);
        b.comp_detach(u, i);
        assert!(b.buffs.insts[bid as usize].finished);
    }
    fn field() -> Battle<NullSink> {
        Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            NullSink,
            false,
        )
        .unwrap()
    }
    #[test]
    fn const_box_check_alive_tracks_only_the_attached_host_tile() {
        let mut snap = crate::c13_tests::basic();
        snap.level_id = "Obt/Roguelike/RO5/level_rogue5_b-1".into();
        snap.deploy_script.clear();
        let mut b = Battle::new(crate::c10e_tests::data().unwrap(), &snap, NullSink, false).unwrap();
        b.sched.done = true;
        let t = b.level.enemies.iter().position(|e| e.prefab == "enemy_2121_dyspl2").unwrap();
        let i = b.level.enemies[t].comp.abilities.iter()
            .position(|a| a.path.ends_with("/CheckAlive"))
            .unwrap_or_else(|| panic!("{:?}", b.level.enemies[t].comp.refused));
        let host = unit(&mut b, Side::Ally, 2);
        b.world.unit_meta[host as usize].actual_character = true;
        let route = b.plans.iter().position(Option::is_some).unwrap();
        b.spawn_enemy(t, route, Fp::ZERO, Fp::ZERO, (0, 0, 0));
        let owner = *b.live_enemies.last().unwrap();
        b.world.pos[owner as usize] = b.world.pos[host as usize];
        b.comp_update(owner);
        // TEXT enemy_2101_dyspll "附着到目标身上时": the authored self-tile range marks the living host and keeps the attachment alive.
        assert!(b.world.alive[owner as usize] && b.world.comp[owner as usize].as_ref().unwrap()
            .aura.iter().any(|&(a, e, id)| a as usize == i && e == host && !b.buffs.insts[id as usize].finished));
        b.world.pos[host as usize].0 += Fp::ONE;
        b.comp_update(owner);
        b.flush_finished_buffs_native(host);
        // TEXT enemy_2101_dyspll "附着到目标身上时": a neighbouring unit cannot keep an attachment alive after it leaves its host's tile.
        assert!(!b.world.alive[owner as usize]);
    }
    fn unit(b: &mut Battle<NullSink>, side: Side, x: i64) -> u32 {
        let mut attrs = [Fp::ZERO; N_ATTR];
        attrs[Attr::MaxHp.idx()] = Fp::from_int(10000);
        attrs[Attr::Atk.idx()] = Fp::from_int(100);
        let u = b
            .world
            .spawn(side, 1, (Fp::from_int(x), Fp::ZERO), AttrSet::new(attrs));
        b.buffs.ensure_owner(u);
        u
    }
    fn validator(key: &str, path: &str) -> crate::enemy_aura_runtime::Validator {
        let p = crate::prefab::get().enemy(key).unwrap();
        let a = p.at(path).find(|c| c.class == "AuraAbility").unwrap();
        crate::enemy_aura_runtime::physics(p, a).unwrap().validator
    }
    fn enemy(b: &mut Battle<NullSink>, u: u32) {
        b.world.unit_meta[u as usize].native_kind="Enemy";
        b.world.enemy[u as usize] = Some(crate::world::EnemyComp {
            template: 0,
            block_cost: 1,
            apply_way: 0,
            range_radius: Fp::ONE,
            life_point_reduce: 1,
            flying: false,
            unblockable: false,
            unharmful: false,
            always_count_as_killed: false,
        });
    }
    #[test]
    // TEXT enemy_1331_cbsisy AntiRistar "会不断尝试推动身边的行星碎屑": exact ID and side exclude other enemies and allies.
    fn id_validator_rejects_wrong_id_and_side() {
        let mut b = field();
        let o = unit(&mut b, Side::Enemy, 0);
        let e = unit(&mut b, Side::Enemy, 1);
        let a = unit(&mut b, Side::Ally, 1);
        let v = validator("enemy_1331_cbsisy", "enemy_1331_cbsisy/Talents/AntiRistar");
        b.world.unit_meta[e as usize].id = "enemy_1334_ristar".into();
        b.world.unit_meta[a as usize].id = "enemy_1334_ristar".into();
        assert!(b.aura_validator_matches(o, e, &v));
        assert!(!b.aura_validator_matches(o, a, &v));
        b.world.unit_meta[e as usize].id = "unrelated".into();
        assert!(!b.aura_validator_matches(o, e, &v));
    }
    #[test]
    // TEXT enemy_1396_dhdts AuraHit "经过阻流阀时对其造成高额伤害": only opposite-side trap category with the authored tag passes.
    fn tag_validator_keeps_category_side_and_tag() {
        let mut b = field();
        let o = unit(&mut b, Side::Enemy, 0);
        let e = unit(&mut b, Side::Ally, 1);
        let v = validator("enemy_1396_dhdts", "enemy_1396_dhdts/Talents/AuraHit");
        b.world.unit_meta[e as usize].predefined = true;
        b.world.unit_meta[e as usize].category = 4;
        b.world.unit_meta[e as usize].filter_tags = vec!["trap_dhtl".into()];
        assert!(b.aura_validator_matches(o, e, &v));
        b.world.unit_meta[e as usize].filter_tags.clear();
        assert!(!b.aura_validator_matches(o, e, &v));
        b.world.unit_meta[e as usize].filter_tags = vec!["trap_dhtl".into()];
        b.world.unit_meta[e as usize].category = 1;
        assert!(!b.aura_validator_matches(o, e, &v));
    }
    #[test]
    // TEXT enemy_10007_trspsb Aura "其他地面非领袖敌人": elite/common pass; leaders, flying and allies fail.
    fn enemy_rank_and_motion_filter_is_shared_with_selector() {
        let mut b = field();
        let o = unit(&mut b, Side::Enemy, 0);
        let e = unit(&mut b, Side::Enemy, 1);
        enemy(&mut b, e);
        let v = validator(
            "enemy_10007_trspsb",
            "enemy_10007_trspsb/Modes/Default/Body/Talents/Aura",
        );
        b.level.enemies[0].level_type = 0;
        assert!(b.aura_validator_matches(o, e, &v));
        b.level.enemies[0].level_type = 1;
        assert!(b.aura_validator_matches(o, e, &v));
        b.level.enemies[0].level_type = 2;
        assert!(!b.aura_validator_matches(o, e, &v));
        b.level.enemies[0].level_type = 0;
        b.world.enemy[e as usize].as_mut().unwrap().flying = true;
        b.world.unit_meta[e as usize].native_kind = "Enemy";
        b.world.motion[e as usize].mode = 1;
        assert!(!b.aura_validator_matches(o, e, &v));
    }
    fn contact_field(once: bool, remove_leave: bool) -> (Battle<NullSink>, u32, u32) {
        use crate::{
            component::{CAbility, CKind, CRange, TargetFilter},
            enemy_aura_runtime::{Condition, Physics, Validator},
        };
        let mut b = field();
        let owner = unit(&mut b, Side::Enemy, 0);
        enemy(&mut b, owner);
        let target = unit(&mut b, Side::Ally, 1);
        let pb:crate::prefab::PrefabBuff=serde_json::from_value(serde_json::json!({"key":"text_aura_attack","template":"empty","life_type":1,"life":2.,"mods":[[1,0,50.,false]],"on_event_priority":0,"override_on_event_priority":false})).unwrap();
        let cb = crate::component::bind_buff(&pb, &|_| None, true, true)
            .unwrap()
            .unwrap();
        let filter = TargetFilter {
            same_side: false,
            side_any: false,
            motion: 3,
            category: 1,
            tf: false,
            atf: false,
         selective: None, };
        let cfg = Physics {
            fixed_grid: None,
            validator: Validator {
                filter,
                profession: 0,
                rarity: 0,
                condition: Condition::Any,
                abnormal: Vec::new(),
            },
            once,
            ignore_fake_death: false,
            remove_leave,
            remove_detach: true,
            geometry: None,
        };
        let a = CAbility {
            skill_inactive: false,
            toggle_group: None,
            alias: String::new(),
            selector: None,
            path: "text_aura".into(),
            class: "AuraAbility".into(),
            kind: CKind::Aura {
                buffs: vec![cb],
                passive: vec![],
                physics: Some(std::sync::Arc::new(cfg)),
                lifecycle: None, validator: None,
                range: CRange::Circle(Fp::from_int(2)),
                filter,
                exclude_self: true,
                filter_buffs: vec![],
                filter_exclude: false,
                prof_mask: 0,
                rarity_mask: 0,
            },
            talent: true,
            mode: None,
        };
        b.level.enemies[0].comp.abilities = vec![a];
        b.register_comp_specs();
        b.world.comp[owner as usize] = Some(crate::systems::components::CompState {
            on: vec![false],
            latched: vec![false],
            ..Default::default()
        });
        b.comp_attach(owner, 0, 0);
        (b, owner, target)
    }
    fn update(b: &mut Battle<NullSink>, o: u32) {
        b.comp_update(o);
    }
    fn recipients(b: &Battle<NullSink>, o: u32) -> Vec<u32> {
        b.world.comp[o as usize]
            .as_ref()
            .unwrap()
            .aura
            .iter()
            .map(|x| x.2)
            .collect()
    }
    #[test]
    // TEXT AuraAbility duration "周围持续生效": expiry while staying does not retrigger; leave/reenter grants again unless once-per-target is set.
    fn contact_identity_expiry_leave_reentry_and_once() {
        for once in [false, true] {
            let (mut b, o, t) = contact_field(once, true);
            update(&mut b, o);
            let ids = recipients(&b, o);
            assert_eq!(ids.len(), 1);
            assert_eq!(b.world.attrs[t as usize].get(Attr::Atk), Fp::from_int(150));
            update(&mut b, o);
            assert_eq!(recipients(&b, o), ids);
            b.dt = Fp::from_int(3);
            b.tick_buffs(t);
            b.flush_finished_buffs_native(t);
            update(&mut b, o);
            assert!(b.buffs.insts[ids[0] as usize].finished);
            assert_eq!(recipients(&b, o), ids);
            assert_eq!(b.world.attrs[t as usize].get(Attr::Atk), Fp::from_int(100));
            b.world.pos[t as usize].0 = Fp::from_int(3);
            update(&mut b, o);
            assert!(recipients(&b, o).is_empty());
            b.world.pos[t as usize].0 = Fp::ONE;
            update(&mut b, o);
            assert_eq!(recipients(&b, o).len(), usize::from(!once));
            b.comp_detach(o, 0);
            for id in recipients(&b, o) {
                assert!(b.buffs.insts[id as usize].finished);
            }
        }
    }
    #[test]
    // TEXT enemy_10007_trspsb Aura.duration "使经过自身周围的其他地面非领袖敌人攻击速度、移动速度增加": timed blessing survives leaving and expires normally.
    fn no_remove_on_leave_retains_timed_effect() {
        let (mut b, o, t) = contact_field(false, false);
        update(&mut b, o);
        let id = recipients(&b, o)[0];
        b.world.pos[t as usize].0 = Fp::from_int(3);
        update(&mut b, o);
        assert!(!b.buffs.insts[id as usize].finished);
        b.dt = Fp::from_int(3);
        b.tick_buffs(t);
        assert!(b.buffs.insts[id as usize].finished);
    }
    #[test]
    // TEXT enemy_2037_sygirl SlowDown "攻击范围内的我方单位攻击速度大幅降低": ignored fake death retains contact; ordinary fake death clears then rebirth attaches; death/detach cleans both.
    fn fake_death_reborn_and_disposal_follow_options() {
        use crate::component::CKind;
        for ignore in [false, true] {
            let (mut b, o, t) = contact_field(false, true);
            if let CKind::Aura {
                physics: Some(p), ..
            } = &mut b.level.enemies[0].comp.abilities[0].kind
            {
                std::sync::Arc::make_mut(p).ignore_fake_death = ignore;
            }
            update(&mut b, o);
            let id = recipients(&b, o)[0];
            b.physics_aura_fake_death(o);
            assert_eq!(b.buffs.insts[id as usize].finished, !ignore);
            b.physics_aura_reborn(o);
            update(&mut b, o);
            assert_eq!(recipients(&b, o).len(), 1);
            let live = recipients(&b, o)[0];
            assert!(!b.buffs.insts[live as usize].finished);
            b.comp_on_death(o);
            assert!(b.buffs.insts[live as usize].finished);
            assert_eq!(b.world.attrs[t as usize].get(Attr::Atk), Fp::from_int(100));
        }
    }

    fn operator(b: &mut Battle<NullSink>, u: u32, profession: &str) {
        b.ops[0].profession = profession.into();
        b.world.unit_meta[u as usize].actual_character = true;
        b.world.op[u as usize] = Some(crate::world::OperatorComp {
            template: 0,
            tile: crate::world::World::cell_of(b.world.pos[u as usize]),
            melee: true,
            deploy_seq: u,
            range_bits: Default::default(),
            range_dir: crate::snapshot::Direction::Right,
            range_extend: 0,
            skill: None,
            fly_first: false,
            selector: crate::world::Selector::Advanced,
            deployed_at: Fp::ZERO,
            cond: vec![],
            skill_buffs: vec![],
        });
    }
    #[test]
    // TEXT enemy_2090_skzjbc swallowOperators "碰触到我方干员时，装载该干员": professions 639/767/256 keep operator, token and trap distinctions.
    fn profession_masks_have_token_and_trap_counterexamples() {
        let mut b = field();
        let o = unit(&mut b, Side::Enemy, 0);
        let t = unit(&mut b, Side::Ally, 1);
        let mut v = validator(
            "enemy_2090_skzjbc",
            "enemy_2090_skzjbc/Talents/swallowOperators",
        );
        assert_eq!(v.profession, 639);
        for (prof, pass) in [
            ("PIONEER", true),
            ("MEDIC", true),
            ("TOKEN", false),
            ("TRAP", false),
        ] {
            operator(&mut b, t, prof);
            assert_eq!(b.aura_validator_matches(o, t, &v), pass, "{prof}");
        }
        v.profession = 767;
        operator(&mut b, t, "TOKEN");
        assert!(b.aura_validator_matches(o, t, &v));
        operator(&mut b, t, "TRAP");
        assert!(!b.aura_validator_matches(o, t, &v));
        v.profession = 256;
        assert!(b.aura_validator_matches(o, t, &v));
        operator(&mut b, t, "WARRIOR");
        assert!(!b.aura_validator_matches(o, t, &v));
    }
    #[test]
    // TEXT enemy_10164_tjgxb Talent1 "靠近敌方单位后，自身消失并使其获得自身部分攻击力、防御力与法术抗性": composite validators preserve both the enemy rank gate and excluded friendly marks.
    fn composite_validator_preserves_every_child() {
        let mut b = field();
        let o = unit(&mut b, Side::Enemy, 0);
        let t = unit(&mut b, Side::Enemy, 1);
        enemy(&mut b, t);
        b.level.enemies[0].level_type = 0;
        let v = validator("enemy_10164_tjgxb", "enemy_10164_tjgxb/Talents/1");
        assert!(b.aura_validator_matches(o, t, &v));
        let spec = b.buffs.register(crate::buff::BuffSpec::simple(
            "enemy_tjgxb_mark",
            crate::buff::SourceKind::EnemyTalent,
            None,
            vec![],
        ));
        let id = b.add_buff(spec, t, Some(o)).unwrap();
        assert!(!b.aura_validator_matches(o, t, &v));
        b.remove_buff(id, "test");
        assert!(b.aura_validator_matches(o, t, &v));
        b.level.enemies[0].level_type = 2;
        assert!(!b.aura_validator_matches(o, t, &v));
    }
    #[test]
    // TEXT enemy_10035_cnvdnc_2 aura.ep_damage_ratio "持续对周围造成法术伤害和灼燃损伤": elemental ratio consumes live enemy-host ATK, with the summoned source kept for ownership.
    fn elemental_damage_consumes_real_enemy_host_attack() {
        use crate::{
            nodes::{BbRef, Op, Role},
            systems::nodes::Ctx,
        };
        let mut b = field();
        let host = unit(&mut b, Side::Enemy, 0);
        let source = unit(&mut b, Side::Enemy, 0);
        let target = unit(&mut b, Side::Ally, 1);
        enemy(&mut b, source);
        enemy(&mut b, host);
        b.world.host[source as usize] = Some(host);
        b.world.stats[host as usize].atk = Fp::from_int(400);
        let op = Op::EnemyHostElementDamage {
            src: Role::Source,
            at: Role::Target,
            element: 3,
            fixed: None,
            ratio: BbRef::Lit(Some(0.4)),
            stack: None,
        };
        assert!(b.run_list(
            &Ctx {
                source: Some(source),
                target: Some(target),
                ..Default::default()
            },
            &[op]
        ));
        assert!((b.world.element[target as usize].bar[3].to_f64() - 160.).abs() < 0.001);
    }
    #[test]
    // TEXT enemy_2123_dyjsww ReturnToDust.life_value "使其退场并扣除1点目标生命": reach-exit life modification uses the ordinary life/shield ledger once.
    fn reach_exit_life_modifier_consumes_shield_before_life() {
        use crate::{
            nodes::{Op, Role},
            systems::nodes::Ctx,
        };
        let mut b = field();
        let pre = b.life;
        b.relic_buff_event_runtime.shield = 1;
        let op = Op::ReachExitLifePoint {
            src: Role::Source,
            delta: -1,
        };
        assert!(b.run_list(&Ctx::default(), &[op.clone()]));
        assert_eq!(b.life, pre);
        assert_eq!(b.relic_buff_event_runtime.shield, 0);
        assert!(b.run_list(&Ctx::default(), &[op]));
        assert_eq!(b.life, pre - 1);
    }
    #[test]
    // TEXT enemy_1430_lrrook takeDmg.damage_scale "分摊自身周围敌方非空中单位受到的部分伤害": a 100 physical packet leaves 5 damage on the protected unit and transfers 95 to the aura owner.
    fn sharing_graph_changes_actual_packet_and_owner_hp() {
        let mut b = field();
        let source = unit(&mut b, Side::Enemy, 0);
        let protected = unit(&mut b, Side::Enemy, 1);
        let attacker = unit(&mut b, Side::Ally, 2);
        enemy(&mut b, source);
        enemy(&mut b, protected);
        let p = crate::prefab::get().enemy("enemy_1430_lrrook").unwrap();
        let a = p
            .at("enemy_1430_lrrook/Talents/takeDmg")
            .find(|c| c.class == "AuraAbility")
            .unwrap();
        let cb = crate::component::bind_buff(
            &a.buffs["_buffs"][0],
            &|k| match k {
                "damage_scale" => Some(0.05),
                "range_radius" => Some(1.7),
                _ => None,
            },
            true,
            true,
        )
        .unwrap()
        .unwrap();
        let spec = crate::systems::components::spec_of(
            &cb,
            crate::buff::SourceKind::EnemyTalent,
            &mut b.programs,
        );
        let spec = b.buffs.register(spec);
        b.add_buff(spec, protected, Some(source)).unwrap();
        let epoch = b.node_refusal_epoch;
        b.node_damage(crate::systems::damage::NodePacket {
            src: Some(attacker),
            at: protected,
            dst: protected,
            atk: Fp::from_int(100),
            dtype: crate::data::DamageType::Physical,
            attack_type: None,
            calc: false,
            skip: false,
            unhurtable: false,
            ignore_for_sp: true,
        });
        assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
        assert!((b.world.hp[protected as usize].to_f64() - 9995.).abs() < 0.001);
        assert!((b.world.hp[source as usize].to_f64() - 9905.).abs() < 0.001);
    }

    #[test]
    // TEXT enemy_10054_cjhot aoe.ep_damage_ratio "持续对周围造成法术伤害和灼燃损伤": periodic authored BuffData triggers only after its interval and stops on contact loss.
    fn periodic_damage_runs_from_actual_buff_timer_and_cleans_on_leave() {
        let mut b = field();
        let source = unit(&mut b, Side::Enemy, 0);
        let target = unit(&mut b, Side::Ally, 1);
        enemy(&mut b, source);
        let p = crate::prefab::get().enemy("enemy_10054_cjhot").unwrap();
        let a = p
            .at("enemy_10054_cjhot/Talents/aoe")
            .find(|c| c.class == "AuraAbility")
            .unwrap();
        let cb = crate::component::bind_buff(
            &a.buffs["_buffs"][0],
            &|k| match k {
                "atk_scale" => Some(1.),
                "ep_damage_ratio" => Some(0.4),
                _ => None,
            },
            true,
            true,
        )
        .unwrap()
        .unwrap();
        let spec = crate::systems::components::spec_of(
            &cb,
            crate::buff::SourceKind::EnemyTalent,
            &mut b.programs,
        );
        let spec = b.buffs.register(spec);
        let id = b.add_buff(spec, target, Some(source)).unwrap();
        let epoch = b.node_refusal_epoch;
        b.dt = Fp::from_data(0.25);
        b.tick_buffs(target);
        assert_eq!(b.world.hp[target as usize], Fp::from_int(10000));
        for _ in 0..4 {
            b.tick_buffs(target);
        }
        assert!(b.world.hp[target as usize] < Fp::from_int(10000));
        assert!(b.world.element[target as usize].bar[3] > Fp::ZERO);
        assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
        b.remove_buff(id, "aura_leave");
        let hp = b.world.hp[target as usize];
        let ep = b.world.element[target as usize].bar[3];
        for _ in 0..8 {
            b.tick_buffs(target);
        }
        assert_eq!(b.world.hp[target as usize], hp);
        assert_eq!(b.world.element[target as usize].bar[3], ep);
    }
    #[test]
    // TEXT enemy_2120_dywqgs ActiveChessDamage.one_minus_status_resistance "受到的控制效果时间减少": named template attributes modify the real status countdown and detach restores it.
    fn named_control_resistance_shortens_the_actual_stun() {
        use crate::buff::{BuffSpec, SourceKind};
        let mut b = field();
        let u = unit(&mut b, Side::Enemy, 0);
        let raw=crate::nodes::prefab_buff_of_template_json(&serde_json::json!({"buffKey":"text_chess_resist","templateKey":"empty","lifeTimeType":"INFINITY","onEventPriority":"DEFAULT","overrideOnEventPriority":false,"attributes":{"attributeModifiers":[{"attributeType":"ONE_MINUS_STATUS_RESISTANCE","formulaItem":"ADDITION","value":-0.5,"loadFromBlackboard":false,"fetchBaseValueFromSourceEntity":false}]}})).unwrap();
        let cb = crate::component::bind_buff(&raw, &|_| None, true, true)
            .unwrap()
            .unwrap();
        let spec =
            crate::systems::components::spec_of(&cb, SourceKind::EnemyTalent, &mut b.programs);
        let spec = b.buffs.register(spec);
        let resistance = b.add_buff(spec, u, Some(u)).unwrap();
        assert_eq!(
            b.world.attrs[u as usize].get(Attr::OneMinusStatusResistance),
            Fp::from_data(0.5)
        );
        let mut stun = BuffSpec::simple(
            "text_chess_stun",
            SourceKind::EnemyTalent,
            Some(Fp::from_int(4)),
            vec![],
        );
        stun.abnormal = crate::buff::ABN_STUNNED;
        stun.status_resistable = true;
        let stun = b.buffs.register(stun);
        let id = b.add_buff(stun, u, None).unwrap();
        b.dt = Fp::ONE;
        b.tick_buffs(u);
        assert_eq!(b.buffs.insts[id as usize].remaining, Some(Fp::from_int(2)));
        b.remove_buff(resistance, "aura_leave");
        assert_eq!(
            b.world.attrs[u as usize].get(Attr::OneMinusStatusResistance),
            Fp::ONE
        );
    }
    #[test]
    // TEXT enemy_2090_skzjbc skzjbc_kill_target "装载该干员": the actual BORN state defers the operator branch, then the ordinary state allows it.
    fn born_predicate_reads_character_fsm() {
        use crate::{
            nodes::{Op, Role},
            systems::nodes::Ctx,
        };
        let mut b = field();
        let u = unit(&mut b, Side::Ally, 0);
        operator(&mut b, u, "WARRIOR");
        let cx = Ctx {
            target: Some(u),
            ..Default::default()
        };
        let op = Op::CharacterInBornState { at: Role::Target };
        b.world.op_state[u as usize] = crate::systems::combat::OP_BORN;
        assert!(b.run_list(&cx, &[op.clone()]));
        b.world.op_state[u as usize] = 0;
        assert!(!b.run_list(&cx, &[op]));
    }
    #[test]
    // TEXT enemy_lrcmra OrigAura.damage "持续生成源石污染区": environmental fixed damage keeps the real damage flag consumed by ordinary callbacks.
    fn environment_fixed_damage_sets_the_consumed_shared_flag() {
        use crate::{
            buff::{BuffSpec, SourceKind},
            nodes::{BbRef, Ev, Graph, Op, Role},
            systems::nodes::Ctx,
        };
        let mut b = field();
        let u = unit(&mut b, Side::Ally, 0);
        let cost = b.cost;
        let mut listener =
            BuffSpec::simple("text_env_listener", SourceKind::EnemyTalent, None, vec![]);
        listener.graph = Some(std::sync::Arc::new(Graph {
            events: vec![(
                Ev::TakeDamage,
                vec![
                    Op::CheckDamageShared {
                        mask: crate::trap_runtime::ENVIRONMENT_DAMAGE,
                        unset: false,
                    },
                    Op::ModifyCost {
                        src: Role::Source,
                        delta: 1,
                    },
                ],
            )],
            ..Default::default()
        }));
        let listener = b.buffs.register(listener);
        b.add_buff(listener, u, None);
        let op = Op::EnvironmentFixedDamage {
            attack_type: None,
            at: Role::Target,
            dst: Role::Target,
            src: None,
            value: BbRef::Lit(Some(20.)),
            mult: None,
            scale: BbRef::Lit(None),
            dtype: crate::data::DamageType::True,
            calc: false,
            skip: false,
            unhurtable: true,
            ignore_for_sp: true,
        };
        assert!(b.run_list(
            &Ctx {
                target: Some(u),
                ..Default::default()
            },
            &[op]
        ));
        assert_eq!(b.world.hp[u as usize], Fp::from_int(9980));
        assert_eq!(b.cost, cost + 1);
    }
    #[test]
    // TEXT enemy_2090_skzjbc PassengerStorage "装载的我方单位将无法上场": persistent locks use the actual deck card, and clearing one source's stored passengers restores its original readiness.
    fn remembered_passenger_lock_blocks_the_real_card_then_releases_it() {
        use crate::{enemy_casting_card::Plan, nodes::Role, systems::nodes::Ctx};
        let mut b = field();
        let owner = unit(&mut b, Side::Enemy, 0);
        let passenger = unit(&mut b, Side::Ally, 1);
        operator(&mut b, passenger, "WARRIOR");
        let ordinary = b.cards[0].ready_frame;
        let cx = Ctx {
            source: Some(owner),
            target: Some(passenger),
            ..Default::default()
        };
        assert!(b.run_casting_card_op(
            &cx,
            &Plan::RememberCard {
                owner: Role::Source,
                target: Role::Target,
                ability: "PassengerStorage".into(),
                value: 1.
            }
        ));
        assert!(b.run_casting_card_op(
            &cx,
            &Plan::PersistentLock {
                target: Role::Target,
                key: "PassengerStorage".into()
            }
        ));
        assert_eq!(b.cards[0].ready_frame, u32::MAX);
        b.frame += 300;
        b.casting_card_tick();
        assert_eq!(b.cards[0].ready_frame, u32::MAX);
        let inheritor = unit(&mut b, Side::Enemy, 2);
        let copied = Ctx {
            source: Some(owner),
            target: Some(inheritor),
            ..Default::default()
        };
        assert!(b.run_casting_card_op(
            &copied,
            &Plan::CopyRemembered {
                source: Role::Source,
                source_ability: "PassengerStorage".into(),
                target: Role::Target,
                target_ability: "PassengerStorage".into(),
                host: false
            }
        ));
        let cx = Ctx {
            source: Some(inheritor),
            target: Some(passenger),
            ..Default::default()
        };
        assert!(b.run_casting_card_op(
            &cx,
            &Plan::ReleaseRemembered {
                owner: Role::Source,
                ability: "PassengerStorage".into(),
                key: "PassengerStorage".into()
            }
        ));
        assert_eq!(b.cards[0].ready_frame, ordinary);
    }
    #[test]
    // TEXT enemy_2090_skzjbc swallowOperators.max_passenger_count "碰触到我方干员时，装载该干员（最多可装载3人），移动速度下降": real aura Buff graphs store/lock the first three operators; the full-capacity direct-hit branch defeats the fourth without storing or locking it.
    fn actual_swallow_graph_limits_three_and_writes_card_locks() {
        let mut b = field();
        let owner = unit(&mut b, Side::Enemy, 0);
        enemy(&mut b, owner);
        let p = crate::prefab::get().enemy("enemy_2090_skzjbc").unwrap();
        let aura = p
            .at("enemy_2090_skzjbc/Talents/swallowOperators")
            .find(|c| c.class == "AuraAbility")
            .unwrap();
        let cb = crate::component::bind_buff(
            &aura.buffs["_buffs"][0],
            &|k| match k {
                "max_passenger_count" => Some(3.),
                "range_radius" => Some(0.3),
                "move_speed" => Some(0.5),
                _ => None,
            },
            true,
            true,
        )
        .unwrap()
        .unwrap();
        let spec = crate::systems::components::spec_of(
            &cb,
            crate::buff::SourceKind::EnemyTalent,
            &mut b.programs,
        );
        let spec = b.buffs.register(spec);
        let epoch = b.node_refusal_epoch;
        for ti in 0..4usize {
            let counters = b.buffs.by_owner[owner as usize]
                .iter()
                .copied()
                .filter(|&id| {
                    !b.buffs.insts[id as usize].finished
                        && b.buffs.spec_of(id).key == "skzjbc_target_count"
                })
                .map(|id| {
                    (
                        id,
                        b.buffs.insts[id as usize].stack,
                        b.buffs.insts[id as usize].max_stack,
                        b.buffs.spec_of(id).override_type,
                    )
                })
                .collect::<Vec<_>>();
            let count = counters.first().map_or(0, |v| v.1);
            assert_eq!(
                count, ti as i32,
                "before passenger {ti}: counters={counters:?}"
            );

            let passenger = unit(&mut b, Side::Ally, 0);
            operator(&mut b, passenger, "WARRIOR");
            b.world.op[passenger as usize].as_mut().unwrap().template = ti as u16;
            b.live_ops.push(passenger);
            b.cards[ti].on_field = Some(passenger);
            b.deployed += 1;
            b.add_buff(spec, passenger, Some(owner));
            b.dt = Fp::ONE;
            for _ in 0..3 {
                if b.world.alive[passenger as usize] {
                    b.tick_buffs(passenger);
                }
            }
            b.casting_card_tick();
            assert_eq!(
                b.world.alive[passenger as usize], false,
                "passenger {ti}: {:?}",
                b.refused
            );
            assert_eq!(
                b.node_refusal_epoch, epoch,
                "passenger {ti}: {:?}",
                b.refused
            );
            if ti < 3 {
                assert_eq!(
                    b.cards[ti].ready_frame,
                    u32::MAX,
                    "passenger {ti}: stored={:?}; locks={:?}; Buffs={:?}",
                    b.enemy_casting_cards.remembered,
                    b.enemy_casting_cards.locks,
                    b.buffs.by_owner[owner as usize]
                        .iter()
                        .map(|&id| (
                            &b.buffs.spec_of(id).key,
                            b.buffs.insts[id as usize].finished
                        ))
                        .collect::<Vec<_>>()
                );
            }
        }
        assert_eq!(
            b.enemy_casting_cards
                .remembered
                .get(&(owner, "PassengerStorage".into()))
                .unwrap()
                .len(),
            3
        );
        assert_ne!(
            b.cards[3].ready_frame,
            u32::MAX,
            "full-capacity direct hit must not create another passenger lock"
        );
        assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
    }
    #[test]
    // TEXT enemy_1331_cbsisy AntiRistar "会不断尝试推动身边的行星碎屑": record direction from the actual source and move one allowed road tile; forbidden destinations leave position unchanged.
    fn ristar_nodes_consume_direction_and_move_only_on_authored_roads() {
        use crate::{enemy_aura_runtime::PushPlan, nodes::Role, systems::nodes::Ctx};
        let mut b = field();
        let source = unit(&mut b, Side::Enemy, 0);
        let target = unit(&mut b, Side::Enemy, 1);
        b.world.pos[source as usize] = crate::route::centre(crate::data::Cell { row: 1, col: 1 });
        b.world.pos[target as usize] = crate::route::centre(crate::data::Cell { row: 1, col: 2 });
        let cell = crate::data::Cell { row: 1, col: 3 };
        let index = (cell.row * b.level.width + cell.col) as usize;
        b.level.tiles[index].key = "tile_ristar_road".into();
        let cx = Ctx {
            source: Some(source),
            target: Some(target),
            ..Default::default()
        };
        assert!(b.aura_push_node(
            &cx,
            &PushPlan::Record {
                source: Role::Source
            }
        ));
        let keys = vec![
            "tile_ristar_road".into(),
            "tile_ristar_road_forbidden".into(),
        ];
        assert!(b.aura_push_node(&cx, &PushPlan::HasTile { keys: keys.clone() }));
        assert!(b.aura_push_node(&cx, &PushPlan::Move { keys: keys.clone() }));
        assert_eq!(
            crate::world::World::cell_of(b.world.pos[target as usize]),
            cell
        );
        assert!(!b.aura_push_node(&cx, &PushPlan::Move { keys }));
        assert_eq!(
            crate::world::World::cell_of(b.world.pos[target as usize]),
            cell
        );
        assert!(b
            .buffs
            .contains_enabled(target, "ally_source_direction", None));
    }
    #[test]
    // TEXT enemy_10163_mnctur_2 CollideChar "击中我方单位时造成大量物理伤害": the ordinary Buff checker attaches/detaches its child aura and clears actual recipient Buffs.
    fn buff_toggle_checker_controls_the_real_aura_child() {
        use crate::{
            buff::{BuffSpec, SourceKind},
            component::{CAbility, CKind, Checker},
            toggle_group::{Binding, Config},
        };
        let (mut b, owner, target) = contact_field(false, true);
        b.comp_detach(owner, 0);
        let mut child = b.level.enemies[0].comp.abilities[0].clone();
        child.toggle_group = Some(Binding::Child {
            parent: "text_group".into(),
        });
        let group = CAbility {
            skill_inactive: false,
            toggle_group: Some(Binding::Group(Config {
                children: vec![(child.path.clone(), child.class.clone())],
                detach_false: true,
                wrapper: false,
                buff_filter: Some(("text_gate".into(), true)),
            })),
            alias: "text_group".into(),
            selector: None,
            path: "text_group".into(),
            class: "ToggleablePassiveAbilityGroup".into(),
            kind: CKind::Toggle {
                buffs: vec![],
                unmanaged: vec![],
                checker: Checker::BuffPresence,
                buff_filter: Some(crate::filter_buff_checker::Config { key:"text_gate".into(), exclude:true }),
                blockee: vec![],
            },
            talent: true,
            mode: None,
        };
        b.level.enemies[0].comp.abilities = vec![group, child];
        b.register_comp_specs();
        b.world.comp[owner as usize] = Some(crate::systems::components::CompState {
            on: vec![false; 2],
            latched: vec![false; 2],
            ..Default::default()
        });
        b.comp_attach(owner, 0, 0);
        b.comp_update(owner);
        assert_eq!(
            b.world.attrs[target as usize].get(Attr::Atk),
            Fp::from_int(150)
        );
        let spec = b.buffs.register(BuffSpec::simple(
            "text_gate",
            SourceKind::EnemyTalent,
            None,
            vec![],
        ));
        let gate = b.add_buff(spec, owner, Some(owner)).unwrap();
        for _ in 0..9 { b.comp_update(owner); }
        assert_eq!(b.world.attrs[target as usize].get(Attr::Atk), Fp::from_int(150));
        b.comp_update(owner);
        assert_eq!(
            b.world.attrs[target as usize].get(Attr::Atk),
            Fp::from_int(100)
        );
        b.remove_buff(gate, "test");
        for _ in 0..10 { b.comp_update(owner); }
        b.comp_update(owner);
        assert_eq!(
            b.world.attrs[target as usize].get(Attr::Atk),
            Fp::from_int(150)
        );
    }
    #[test]
    fn standalone_buff_checker_owns_its_condition_without_group_metadata() {
        use crate::{buff::{BuffSpec, SourceKind}, component::{CAbility, CKind, Checker}};
        let (mut b, owner, _) = contact_field(false, true);
        b.comp_detach(owner,0);
        let buffs=b.level.enemies[0].comp.abilities[0].kind.buffs().to_vec();
        let raw=crate::toggle_group::prepare(crate::prefab::get().enemy("enemy_2156_shsmok").unwrap());
        let input=raw.comps.iter().find(|c|c.class=="FilterBuffToggleChecker").unwrap();
        let config=crate::filter_buff_checker::load(input).unwrap();
        b.level.enemies[0].comp.abilities=vec![CAbility {
            skill_inactive:false,toggle_group:None,alias:"standalone".into(),selector:None,
            path:"standalone".into(),class:"ToggleablePassiveBuffAbility".into(),talent:true,mode:None,
            kind:CKind::Toggle{buffs,unmanaged:vec![],checker:Checker::BuffPresence,blockee:vec![],buff_filter:Some(config.clone())},
        }];
        b.register_comp_specs();
        b.world.comp[owner as usize]=Some(crate::systems::components::CompState {
            on:vec![false],latched:vec![false],..Default::default()
        });
        b.comp_attach(owner,0,0);
        assert_eq!(b.world.attrs[owner as usize].get(Attr::Atk),Fp::from_int(150));
        b.comp_update(owner); // first attached Tick is ready, then ten calls
        let spec=b.buffs.register(BuffSpec::simple(config.key,SourceKind::EnemyTalent,None,vec![]));
        let gate=b.add_buff(spec,owner,Some(owner)).unwrap();
        for _ in 0..9 {b.comp_update(owner);}
        assert_eq!(b.world.attrs[owner as usize].get(Attr::Atk),Fp::from_int(150));
        b.comp_update(owner);
        assert_eq!(b.world.attrs[owner as usize].get(Attr::Atk),Fp::from_int(100));
        b.remove_buff(gate,"test");
        for _ in 0..10 {b.comp_update(owner);}
        assert_eq!(b.world.attrs[owner as usize].get(Attr::Atk),Fp::from_int(150));
        assert!(b.refused.is_empty(),"{:?}",b.refused);
    }
    #[test]
    fn token_or_host_relations_exclude_other_owners_and_restore_host_direction() {
        use crate::enemy_aura_runtime::{Validator,Condition};
        let mut b=field();let o=unit(&mut b,Side::Ally,0);let t=unit(&mut b,Side::Ally,0);let other=unit(&mut b,Side::Ally,0);
        b.world.unit_meta[t as usize].token_host=Some(o);
        let v=Validator{filter:crate::component::TargetFilter{same_side:true,side_any:false,motion:3,category:1,tf:false,atf:false, selective: None },profession:0,rarity:0,condition:Condition::TokenOrHost{same_host:false},abnormal:Vec::new()};
        assert!(b.aura_validator_matches(o,t,&v));assert!(b.aura_validator_matches(t,o,&v));assert!(!b.aura_validator_matches(other,t,&v));assert!(!b.aura_validator_matches(o,other,&v));
        b.world.unit_meta[other as usize].token_host=Some(o);
        let siblings=Validator{condition:Condition::TokenOrHost{same_host:true},..v};
        assert!(b.aura_validator_matches(t,other,&siblings));assert!(!b.aura_validator_matches(o,t,&siblings));
    }
    #[test]
    fn global_buff_filter_resolves_recipient_host_and_preserves_source() {
        use crate::{enemy_aura_runtime::{Validator,Condition},buff::{BuffSpec,SourceKind}};
        let mut b=field();let o=unit(&mut b,Side::Ally,0);let t=unit(&mut b,Side::Ally,0);let host=unit(&mut b,Side::Ally,0);let other=unit(&mut b,Side::Ally,0);
        b.world.host[t as usize]=Some(host);
        let v=Validator{filter:crate::component::TargetFilter{same_side:true,side_any:false,motion:3,category:1,tf:false,atf:false, selective: None },profession:0,rarity:0,condition:Condition::Buffs{keys:vec!["text_source_mark".into()],exclude:false,source:true,host:true},abnormal:Vec::new()};
        let spec=b.buffs.register(BuffSpec::simple("text_source_mark",SourceKind::Skill,None,vec![]));
        let wrong=b.add_buff(spec,host,Some(other)).unwrap();assert!(!b.aura_validator_matches(o,t,&v));b.remove_buff(wrong,"text_wrong_source");
        let right=b.add_buff(spec,host,Some(o)).unwrap();assert!(b.aura_validator_matches(o,t,&v));b.remove_buff(right,"text_removed");assert!(!b.aura_validator_matches(o,t,&v));
    }

    #[test]
    fn p015_selected_aura_absorbs_only_nearby_experimental_products() {
        let data=crate::c10e_tests::data().expect("gamedata required");
        let snap=crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_4-2","rogue_3");
        let mut b=Battle::new(data,&snap,NullSink,false).unwrap();
        b.sched.done=true;
        // The third prefab uses the same selector/during-cast classes.
        let mut inst=b.level.predefined.iter().find(|p|p.key=="trap_075_bgarmn").unwrap().clone();
        inst.key="trap_076_bgarms".into();
        let raw=crate::predefined_assets::entity(&inst.key).unwrap();
        let template=crate::predefined::source_template(data,&inst,raw,&b.level.character_runes,b.level.rune_map_data.as_ref()).unwrap();
        assert!(template.refusals.is_empty(),"{:?}",template.refusals);
        let owners:Vec<_>=b.live_ops.iter().copied().filter(|&u|b.world.unit_meta[u as usize].id.ends_with("_bgarmn")||b.world.unit_meta[u as usize].id.ends_with("_rmtarmn")).collect();
        assert_eq!(owners.len(),4,"{:?}",b.refused);
        for owner in owners {
            let t=b.world.op[owner as usize].as_ref().unwrap().template as usize;
            assert!(b.ops[t].refusals.is_empty(),"{:?}",b.ops[t].refusals);
            let driver=b.level.enemies.iter().position(|e|e.key=="enemy_1251_lysyta").unwrap();
            let route=b.plans.iter().position(Option::is_some).unwrap();
            b.spawn_enemy(driver,route,Fp::ZERO,Fp::ZERO,(0,0,0));
            let target=*b.live_enemies.last().unwrap();
            let pos=b.world.pos[owner as usize];
            b.world.pos[target as usize]=(pos.0+Fp::from_int(3),pos.1);
            b.comp_update(owner);
            // TEXT 研究成功「吸收范围内的实验产物回复技力」：范围外的产物不被吸收，不增加技力。
            assert!(b.world.alive[target as usize]);
            assert_eq!(b.skill_state(owner).unwrap().sp,Fp::ZERO);
            b.world.pos[target as usize]=pos;
            b.comp_update(owner);
            // TEXT 研究成功「吸收范围内的实验产物回复技力」：范围内有驾驶员标记的产物死亡，原死亡图给装甲充能。
            assert!(!b.world.alive[target as usize],"{:?}",b.refused);
            assert!(b.skill_state(owner).unwrap().sp>Fp::ZERO,"{:?}",b.refused);
            b.skill_auto(owner);
            assert!(b.world.alive[owner as usize],"partial SP must not activate");
            let pre=b.skill_state(owner).unwrap().sp;
            b.spawn_enemy(driver,route,Fp::ZERO,Fp::ZERO,(0,0,0));
            let sourceless=*b.live_enemies.last().unwrap();
            let cx=crate::systems::nodes::Ctx{source:Some(owner),target:Some(sourceless),..Default::default()};
            b.run_list(&cx,&[crate::nodes::Op::InstantKill{at:crate::nodes::Role::Target,no_source:true,skip_reborn:false}]);
            assert_eq!(b.skill_state(owner).unwrap().sp,pre,"explicit noSource must not credit SP");
            let mut state=b.skill_state(owner).unwrap();
            state.sp=Fp::from_int(100);b.set_skill_state(owner,state);
            let before=b.world.len();
            b.world.hp[owner as usize]=b.world.stats[owner as usize].max_hp.div(Fp::from_int(4));
            b.skill_auto(owner);
            b.flush_finished_buffs_native(owner);
            assert!(!b.world.alive[owner as usize]&&b.world.len()>before,"full SP must activate the authored branch: {:?}; alive={}, len={before}->{}, skill={:?}, held={:?}",b.refused,b.world.alive[owner as usize],b.world.len(),b.skill_state(owner),b.during_held);
            let spawned=before;
            assert_eq!(b.world.hp[spawned],b.world.stats[spawned].max_hp.div(Fp::from_int(4)),"activation must preserve the device HP ratio");
        }
    }

    #[test]
    fn p015_allied_channel_keeps_its_hp_filtered_target() {
        let data=crate::c10e_tests::data().unwrap();
        let snap=crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_4-2","rogue_3");
        let mut b=Battle::new(data,&snap,NullSink,false).unwrap();b.sched.done=true;
        let target=b.live_ops[0];
        let ti=b.level.enemies.iter().position(|e|e.key=="enemy_1250_lyengs").unwrap();
        let route=b.plans.iter().position(Option::is_some).unwrap();
        b.spawn_enemy(ti,route,Fp::ZERO,Fp::ZERO,(0,0,0));
        let owner=*b.live_enemies.last().unwrap();b.world.pos[owner as usize]=b.world.pos[target as usize];
        let (skill,plan)=b.level.enemies[ti].skills.iter().enumerate().find_map(|(i,s)|match s{crate::enemy_skill::EnemySkillImpl::CastingBuff{plan}if plan.path.ends_with("/Charge")=>Some((i,plan.clone())),_=>None}).unwrap();
        let extra=plan.extra.as_ref().unwrap();
        // TEXT 工程师「修复动力装甲」：满血装甲不触发修复，不能改选无关的我方单位。
        assert!(b.enemy_casting_extra_targets(owner,extra).is_empty());
        b.world.hp[target as usize]=b.world.stats[target as usize].max_hp.div(Fp::from_int(2));
        // TEXT 工程师「修复动力装甲」：把命中的友方装甲传给实际链接载体。
        assert_eq!(b.enemy_casting_extra_targets(owner,extra),vec![target]);
        assert!(b.casting_start(owner,skill,None));
        assert_eq!(b.enemy_casting_extras.casts[&(owner,plan.path.clone())].primary,Some(target));
        assert!(b.refused.is_empty(),"{:?}",b.refused);
    }

}
