//! [STUB AuraAbility/Summon] Real token cards, range Buffs and shared barriers.
use crate::{
    attributes::{Attr, FormulaItem as F},
    battle::Battle,
    buff,
    event::Sink,
    fp::Fp,
    skill_other_dependencies::{Kind, Plan},
    world::Uid,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
#[derive(Default)]
pub(crate) struct Runtime {
    active: BTreeMap<Uid, u32>,
    held: BTreeMap<(Uid, Uid), u32>,
    tokens: BTreeMap<Uid, Fp>,
    barriers: BTreeMap<Uid, Barrier>,
}
struct Barrier {
    end: Fp,
    left: Fp,
}
impl<S: Sink> Battle<S> {
    fn dependency_plan(&self, o: Uid) -> Option<Arc<Plan>> {
        let op = self.world.op.get(o as usize)?.as_ref()?;
        self.ops[op.template as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .other_dependencies
            .clone()
    }
    pub(crate) fn dependency_token_link(&self, ti: usize) -> Option<&str> {
        self.ops[ti]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .other_dependencies
            .as_ref()
            .map(|p| p.token.as_str())
            .filter(|s| !s.is_empty())
    }
    pub(crate) fn dependency_deploy(&mut self, o: Uid) {
        if let Some(p) = self
            .dependency_plan(o)
            .filter(|p| p.kind != Kind::ElementBarrier)
        {
            self.literal_summon_stock_config(
                o,
                p.stock,
                p.stock.max(1),
                if p.kind == Kind::Camera { 5 } else { 1 },
            );
        }
    }
    pub(crate) fn dependency_can_deploy(&self, o: Uid, c: crate::data::Cell) -> bool {
        self.dependency_plan(o).is_none_or(|p| {
            p.kind != Kind::Shield || {
                let origin = self.world.op[o as usize].as_ref().unwrap().tile;
                (origin.row - c.row).abs() + (origin.col - c.col).abs() == 1
            }
        })
    }
    pub(crate) fn dependency_spawned(&mut self, o: Uid, t: Uid) {
        let Some(p) = self.dependency_plan(o) else {
            return;
        };
        if p.kind == Kind::Shield {
            let life = p.life
                + if self.dependency_runtime.active.contains_key(&o) {
                    p.v("duration")
                } else {
                    Fp::ZERO
                };
            self.dependency_runtime
                .tokens
                .insert(t, self.play_time + life);
            self.world.attack[t as usize] = None;
            let op = self.world.op[o as usize].as_ref().unwrap();
            let target = self.world.op[t as usize].as_ref().unwrap().tile;
            let origin = op.tile;
            self.world.op[o as usize].as_mut().unwrap().range_dir = if target.col > origin.col {
                crate::snapshot::Direction::Right
            } else if target.col < origin.col {
                crate::snapshot::Direction::Left
            } else if target.row > origin.row {
                crate::snapshot::Direction::Down
            } else {
                crate::snapshot::Direction::Up
            };
            self.rebuild_range(o);
        } else if p.kind == Kind::Doll {
            self.dependency_runtime
                .tokens
                .insert(t, self.play_time + p.life);
            self.world.attack[t as usize] = None;
        }
    }
    pub(crate) fn cast_dependency(&mut self, o: Uid, spec: u32) -> bool {
        let Some(p) = self.dependency_plan(o) else {
            return false;
        };
        let Some(b) = self.add_buff(spec, o, Some(o)) else {
            return true;
        };
        let mut s = self.skill_state(o).unwrap();
        s.active = Some(b);
        self.set_skill_state(o, s);
        self.skill_active_since.insert(o, self.frame);
        match p.kind {
            Kind::ElementBarrier => {
                let atk = self.world.stats[o as usize].atk;
                for t in self.live_ops.clone() {
                    if self.world.alive[t as usize]
                        && self.target_side_matches(o, t, 1)
                        && self.multi_target_in_range(o, t)
                        && self.world.abnormal[t as usize] & buff::ABN_HEAL_FREE == 0
                    {
                        self.heal(o, t, atk);
                        self.healing_element(o, t, atk.mul(p.element));
                    }
                }
                self.dependency_runtime.barriers.insert(
                    o,
                    Barrier {
                        end: self.play_time + p.v("duration"),
                        left: atk.mul(p.v("agoat2_s_2[shield].atk_scale")),
                    },
                );
                self.remove_buff(b, "barrier_created");
            }
            Kind::Doll => {
                self.summon_gain(o, 1);
                self.remove_buff(b, "stock_granted");
            }
            Kind::Camera | Kind::Shield => {
                self.dependency_runtime.active.insert(o, b);
                if p.kind == Kind::Shield {
                    for (&t, end) in &mut self.dependency_runtime.tokens {
                        if self.world.unit_meta[t as usize].token_host == Some(o) {
                            *end += p.v("duration");
                        }
                    }
                }
            }
        }
        self.tick_dependencies();
        true
    }
    pub(crate) fn finish_dependency(&mut self, o: Uid) {
        self.dependency_runtime.active.remove(&o);
        let keys: Vec<_> = self
            .dependency_runtime
            .held
            .keys()
            .copied()
            .filter(|(a, _)| *a == o)
            .collect();
        for k in keys {
            let b = self.dependency_runtime.held.remove(&k).unwrap();
            if !self.buffs.insts[b as usize].finished {
                self.remove_buff(b, "literal_dependency_end");
            }
        }
    }
    pub(crate) fn dependency_element(&mut self, t: Uid, mut amount: Fp) -> Fp {
        let owners: Vec<_> = self.dependency_runtime.barriers.keys().copied().collect();
        for o in owners {
            if !self.world.alive[o as usize]
                || !self.target_side_matches(o, t, 1)
                || !self.multi_target_in_range(o, t)
            {
                continue;
            }
            let b = self.dependency_runtime.barriers.get_mut(&o).unwrap();
            if b.end <= self.play_time {
                continue;
            }
            let absorbed = b.left.min(amount);
            b.left -= absorbed;
            amount -= absorbed;
        }
        amount
    }
    pub(crate) fn dependency_attack(&mut self, t: Uid) -> bool {
        let Some(o) = self.world.unit_meta[t as usize].token_host else {
            return false;
        };
        let Some(p) = self.dependency_plan(o) else {
            return false;
        };
        if p.kind != Kind::Camera {
            return true;
        }
        if !self.normal_attack_ready(t, false, false) {
            return true;
        }
        if let Some(e) = self.select_operator_targets(t, 1).first().copied() {
            self.active_attack_deliver(t, e, 1, Fp::ONE, crate::data::DamageType::Physical, true);
            self.world.attack[t as usize].as_mut().unwrap().timer.next();
        }
        true
    }
    pub(crate) fn tick_dependencies(&mut self) {
        self.dependency_runtime.barriers.retain(|&o, b| {
            self.world.alive[o as usize] && b.end > self.play_time && b.left > Fp::ZERO
        });
        let expired: Vec<_> = self
            .dependency_runtime
            .tokens
            .iter()
            .filter_map(|(&t, &end)| {
                (end <= self.play_time
                    || self.world.unit_meta[t as usize]
                        .token_host
                        .is_some_and(|o| !self.world.alive[o as usize]))
                .then_some(t)
            })
            .collect();
        for t in expired {
            self.dependency_runtime.tokens.remove(&t);
            if self.world.alive[t as usize] {
                self.recycle_crowd_token(t);
            }
        }
        let mut desired = BTreeSet::new();
        let owners = self.live_ops.clone();
        for o in owners {
            let Some(p) = self.dependency_plan(o) else {
                continue;
            };
            if !self.world.alive[o as usize] {
                continue;
            }
            let active = self
                .dependency_runtime
                .active
                .get(&o)
                .is_some_and(|&b| !self.buffs.insts[b as usize].finished);
            let tokens: Vec<_> = self
                .live_ops
                .iter()
                .copied()
                .filter(|&t| {
                    self.world.alive[t as usize]
                        && self.world.unit_meta[t as usize].token_host == Some(o)
                })
                .collect();
            let mut targets = vec![];
            if active {
                if p.kind == Kind::Shield {
                    targets.push(o);
                }
                targets.extend(tokens.iter().copied());
            }
            if p.kind == Kind::Doll {
                targets = self.live_hostiles().iter()
                    .copied()
                    .filter(|&t| {
                        self.world.alive[t as usize]
                            && self.target_side_matches(o, t, 2)
                            && tokens.iter().any(|&q| {
                                crate::route::distance(
                                    self.world.pos[q as usize],
                                    self.world.pos[t as usize],
                                ) <= Fp::from_data(1.5)
                            })
                    })
                    .collect();
            }
            for t in targets {
                let k = (o, t);
                desired.insert(k);
                if self.dependency_runtime.held.contains_key(&k) {
                    continue;
                }
                let mods = match p.kind {
                    Kind::Camera => vec![(Attr::Atk, F::Multiplier, p.v("atk"))],
                    Kind::Shield => {
                        if t == o {
                            vec![
                                (Attr::Atk, F::Multiplier, p.v("atk")),
                                (Attr::Def, F::Multiplier, p.v("def")),
                            ]
                        } else {
                            vec![(Attr::Def, F::Multiplier, p.v("def"))]
                        }
                    }
                    Kind::Doll => vec![
                        (Attr::Atk, F::Multiplier, p.v("atk")),
                        (Attr::Def, F::Multiplier, p.v("def")),
                    ],
                    _ => vec![],
                };
                let mut spec = buff::BuffSpec::simple(
                    "literal_dependency_aura",
                    buff::SourceKind::Skill,
                    None,
                    mods,
                );
                spec.independent_source = true;
                if p.kind == Kind::Camera {
                    spec.abnormal = buff::ABN_CAMOUFLAGE;
                    spec.native_abnormal_flags = Ok(1i64 << 17); // [STUB CAMOUFLAGE] 摄影车迷彩。
                }
                let id = self.buffs.register(spec);
                if let Some(b) = self.add_buff(id, t, Some(o)) {
                    self.dependency_runtime.held.insert(k, b);
                }
            }
        }
        let stale: Vec<_> = self
            .dependency_runtime
            .held
            .keys()
            .copied()
            .filter(|k| !desired.contains(k))
            .collect();
        for k in stale {
            let b = self.dependency_runtime.held.remove(&k).unwrap();
            if !self.buffs.insts[b as usize].finished {
                self.remove_buff(b, "literal_dependency_leave");
            }
        }
    }
}
