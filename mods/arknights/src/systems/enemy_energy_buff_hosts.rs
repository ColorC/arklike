//! [STUB EnergyBuffAbility] All producers use the named ability board; only
//! this resource Host clamps it, updates the actual stack Buff and crosses cap.
use crate::{battle::Battle, component::CKind, event::Sink, world::Uid};

impl<S: Sink> Battle<S> {
    pub(crate) fn enemy_energy_attach(
        &mut self,
        owner: Uid,
        t: usize,
        i: usize,
    ) -> Result<(), String> {
        let CKind::Energy { plan } = self.comp_ability(t, i).kind.clone() else {
            return Ok(());
        };
        let key = (owner, plan.name.clone());
        if self.enemy_energy.resources.contains_key(&key) {
            return Ok(());
        }
        self.enemy_energy.resources.insert(
            key,
            crate::enemy_energy_buff_hosts::Resource {
                component: i,
                buff: None,
                overloaded: false,
            },
        );
        self.enemy_casting_bridge.ability.insert(
            (owner, plan.name.clone(), plan.name.to_ascii_lowercase()),
            plan.initial as f64,
        );
        self.enemy_energy_refresh(owner, &plan.name)?;
        Ok(())
    }

    pub(crate) fn enemy_energy_refresh(&mut self, owner: Uid, name: &str) -> Result<bool, String> {
        let key = (owner, name.to_string());
        let Some(state) = self.enemy_energy.resources.get(&key).cloned() else {
            return Ok(false);
        };
        let t = self
            .comp_tpl(owner)
            .ok_or("energy owner template missing")?;
        let CKind::Energy { plan } = self.comp_ability(t, state.component).kind.clone() else {
            return Err("energy component missing".into());
        };
        if !self.world.alive[owner as usize] || !self.comp_active(owner, t, state.component) {
            self.enemy_energy_detach(owner, Some(state.component));
            return Ok(true);
        }
        let board = (owner, plan.name.clone(), plan.name.to_ascii_lowercase());
        let raw = *self
            .enemy_casting_bridge
            .ability
            .get(&board)
            .ok_or("energy resource input missing")?;
        if !raw.is_finite() || raw.fract() != 0. {
            return Err("energy count must be finite integral".into());
        }
        let count = raw.max(0.).min(plan.cap as f64) as i32;
        self.enemy_casting_bridge
            .ability
            .insert(board, count as f64);
        if count == 0 {
            if let Some(buff) = state.buff {
                self.remove_buff(buff, "energy_depleted");
            }
            if let Some(s) = self.enemy_energy.resources.get_mut(&key) {
                s.buff = None;
            }
        } else {
            let spec = self.comp_specs[t][state.component]
                .main
                .first()
                .copied()
                .ok_or("energy Buff spec missing")?;
            let buff = if let Some(id) = state
                .buff
                .filter(|&id| !self.buffs.insts[id as usize].finished)
            {
                id
            } else {
                self.add_buff(spec, owner, Some(owner))
                    .ok_or("energy Buff rejected")?
            };
            let old = self.buffs.insts[buff as usize].stack;
            if old > count {
                self.dec_stack_or_finish(buff, i64::from(old - count), "energy_consumed");
            } else {
                for _ in old..count {
                    let id = self
                        .add_buff(spec, owner, Some(owner))
                        .ok_or("energy stack rejected")?;
                    if id != buff {
                        return Err("energy Buff did not use its ordinary stack group".into());
                    }
                }
            }
            if self.buffs.insts[buff as usize].stack != count {
                return Err("energy Buff stack change failed".into());
            }
            self.enemy_energy
                .resources
                .get_mut(&key)
                .ok_or("energy detached during attribute update")?
                .buff = Some(buff);
        }
        // Latch before casting: producer callbacks and repeated triggers in the
        // same frame cannot restart or extend this overload.
        if count == plan.cap && !state.overloaded {
            self.enemy_energy
                .resources
                .get_mut(&key)
                .unwrap()
                .overloaded = true;
            if !self.casting_start_attached(
                owner,
                usize::MAX - state.component,
                Some(owner),
                plan.overload.clone(),
            ) {
                self.enemy_energy
                    .resources
                    .get_mut(&key)
                    .unwrap()
                    .overloaded = false;
                return Err("energy overload ordinary cast failed".into());
            }
        }
        Ok(true)
    }

    pub(crate) fn enemy_energy_finished(&mut self, owner: Uid, path: &str) {
        let Some(t) = self.comp_tpl(owner) else {
            return;
        };
        let keys: Vec<_> = self
            .enemy_energy
            .resources
            .iter()
            .filter_map(|(key, state)| {
                if key.0 != owner {
                    return None;
                }
                match &self.comp_ability(t, state.component).kind {
                    CKind::Energy { plan } if plan.overload.path == path => Some(key.clone()),
                    _ => None,
                }
            })
            .collect();
        for key in keys {
            if let Some(state) = self.enemy_energy.resources.get_mut(&key) {
                state.overloaded = false;
            }
        }
    }

    pub(crate) fn enemy_energy_detach(&mut self, owner: Uid, component: Option<usize>) {
        let keys: Vec<_> = self
            .enemy_energy
            .resources
            .iter()
            .filter(|((u, _), s)| *u == owner && component.is_none_or(|i| s.component == i))
            .map(|(k, _)| k.clone())
            .collect();
        for key in keys {
            if let Some(state) = self.enemy_energy.resources.remove(&key) {
                if let Some(t) = self.comp_tpl(owner) {
                    if let CKind::Energy { plan } = &self.comp_ability(t, state.component).kind {
                        let path = plan.overload.path.clone();
                        self.enemy_casting_interrupt(owner, Some(&path));
                    }
                }
                if let Some(id) = state.buff {
                    self.remove_buff(id, "energy_detach");
                }
                self.enemy_casting_bridge.ability.remove(&(
                    owner,
                    key.1.clone(),
                    key.1.to_ascii_lowercase(),
                ));
            }
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use crate::{battle::Battle, event::NullSink, fp::Fp};
    fn field() -> (Battle<NullSink>, u32) {
        let data = crate::c10e_tests::data().unwrap();
        let mut snapshot = crate::c13_tests::basic();
        let mut b = Battle::new(data, &snapshot, NullSink, false).unwrap();
        snapshot.level_id = "Obt/Roguelike/RO6/level_rogue6_3-4".into();
        let level = crate::data::Level::load(data, &snapshot).unwrap();
        b.level.enemies[0] = level
            .enemies
            .iter()
            .find(|t| t.key == "enemy_1353_esabr")
            .unwrap()
            .clone();
        b.register_comp_specs();
        b.plans[0] = Some(crate::route::RoutePlan {
            start: (Fp::ONE, Fp::ONE),
            steps: vec![crate::route::Step::MoveTo {
                x: Fp::from_int(5),
                y: Fp::ONE,
                remain_after: Fp::ZERO,
                fallback: false,
            }],
            ..Default::default()
        });
        let u = b.world.len() as u32;
        b.spawn_enemy(
            0,
            0,
            Fp::ZERO,
            Fp::ZERO,
            (usize::MAX, usize::MAX, usize::MAX),
        );
        assert!(b.world.alive[u as usize]);
        (b, u)
    }
    #[test]
    // TEXT EnergyBuffAbility detach "过载": detaching its owning component removes resource and pending/active overload.
    fn detach_cleans_resource_cast_and_allows_clean_reattach() {
        let (mut b, u) = field();
        let name = "blacksteel_energy".to_string();
        let key = (u, name.clone(), name.clone());
        let i = b.enemy_energy.resources[&(u, name.clone())].component;
        b.enemy_casting_bridge.ability.insert(key.clone(), 10.);
        b.enemy_energy_refresh(u, &name).unwrap();
        b.enemy_casting_tick(u);
        assert!(b
            .buffs
            .contains_enabled(u, "act28side_over_energy_buff", None));
        b.comp_detach(u, i);
        assert!(!b.enemy_energy.resources.contains_key(&(u, name.clone())));
        assert!(!b.enemy_casting_bridge.ability.contains_key(&key));
        assert!(!b.buffs.contains_enabled(u, "act28side_energy_buff", None));
        assert!(!b
            .buffs
            .contains_enabled(u, "act28side_over_energy_buff", None));
        assert!(!b.enemy_casting_held.affecting.keys().any(|(o, _)| *o == u));
        b.comp_attach(u, 0, i);
        assert_eq!(b.enemy_casting_bridge.ability[&key], 0.);
        b.enemy_casting_bridge.ability.insert(key.clone(), 10.);
        b.enemy_energy_refresh(u, &name).unwrap();
        b.enemy_casting_tick(u);
        assert!(b
            .buffs
            .contains_enabled(u, "act28side_over_energy_buff", None));
    }
    #[test]
    // TEXT AddAbilityBlackboard _fromOwnerBlackBoard "提供1点能量": the input belongs to the live source Buff, even if the selected ability has a same-named parameter.
    fn source_buff_operand_does_not_read_a_same_named_ability_parameter() {
        let (mut b, u) = field();
        let name = "blacksteel_energy".to_string();
        b.enemy_casting_bridge
            .ability
            .insert((u, name.clone(), "add_count".into()), 999.);
        let raw = crate::prefab::PrefabBuff {
            key: "text_energy_source_operand".into(),
            template: "enemy_esabr_add_energy".into(),
            bb: vec![("add_count".into(), 1., None)],
            max_stack: 1,
            max_valid_stack: -1,
            override_on_event_priority: Some(false),
            on_event_priority: Some(serde_json::json!(0)),
            ..Default::default()
        };
        let cb = crate::enemy_passive_blackboard::bind_buff(&raw, &|_| None, true, true)
            .unwrap()
            .unwrap();
        let spec = super::super::components::spec_of(
            &cb,
            crate::buff::SourceKind::EnemyTalent,
            &mut b.programs,
        );
        let sid = b.buffs.register(spec);
        b.add_buff(sid, u, Some(u));
        assert_eq!(b.enemy_casting_bridge.ability[&(u, name.clone(), name)], 1.);
    }
    #[test]
    // TEXT EnergyBuffAbility death "过载": the normal death hook removes owned resource and overload.
    fn death_cleanup_and_invalid_runtime_input() {
        let (mut b, u) = field();
        let name = "blacksteel_energy".to_string();
        let key = (u, name.clone(), name.clone());
        b.enemy_casting_bridge.ability.insert(key.clone(), f64::NAN);
        assert!(b.enemy_energy_refresh(u, &name).is_err());
        b.enemy_casting_bridge.ability.insert(key, 10.);
        b.enemy_energy_refresh(u, &name).unwrap();
        b.enemy_casting_tick(u);
        b.kill(u, None);
        assert!(!b.enemy_energy.resources.keys().any(|(o, _)| *o == u));
        assert!(!b.buffs.contains_enabled(u, "act28side_energy_buff", None));
        assert!(!b
            .buffs
            .contains_enabled(u, "act28side_over_energy_buff", None));
    }
}
