//! [STUB ReplacementSkill] Shared literal target, projectile and support host.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    data::DamageType,
    event::{Kind as EventKind, Payload, Sink},
    fp::Fp,
    replacement_remaining::{Kind, Plan},
    world::{Uid, World},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
#[derive(Default)]
pub(crate) struct Runtime {
    charged: BTreeSet<Uid>,
    zones: Vec<Zone>,
}
struct Zone {
    source: Uid,
    centre: (Fp, Fp),
    end: Fp,
    heal: Fp,
    defense: Fp,
    held: BTreeMap<Uid, u32>,
}
impl<S: Sink> Battle<S> {
    /// [STUB ProjectileAuraAbility] S1 carriers share their actual expiry.
    pub(crate) fn replacement_has_friendly_alchemy(&self,o:Uid)->bool{
        self.replacement_remaining_runtime.zones.iter().any(|z|self.world.side[z.source as usize]==self.world.side[o as usize]&&self.play_time<z.end)
    }

    fn replacement_remaining_plan(&self, owner: Uid) -> Option<Arc<Plan>> {
        self.ops[self.skill_state(owner)?.def as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .replacement_remaining
            .clone()
    }
    fn replacement_remaining_in_range(&self, owner: Uid, target: Uid) -> bool {
        let op = self.world.op[owner as usize].as_ref().unwrap();
        let tpl = &self.ops[op.template as usize];
        let grid = tpl.skill_range.as_ref().unwrap_or(&tpl.range);
        let c = World::cell_of(self.world.pos[target as usize]);
        grid.iter().any(|&(r, c2)| {
            let (r, c2) = super::deploy::rotate(r, c2, op.range_dir);
            c.row == op.tile.row + r && c.col == op.tile.col + c2
        })
    }
    fn replacement_remaining_targets(&self, owner: Uid, p: &Plan) -> Vec<Uid> {
        let friendly = p.kind == Kind::Alchemy;
        let source = if friendly {
            &self.live_ops
        } else {
            &self.live_enemies
        };
        let mut v: Vec<_> = source
            .iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize]
                    && self.target_side_matches(owner, t, if friendly { 1 } else { 2 })
                    && self.world.abnormal[t as usize]
                        & if friendly {
                            crate::buff::ABN_ALLY_TARGET_FREE
                        } else {
                            crate::buff::ABN_TARGET_FREE_SET
                        }
                        == 0
                    && self.replacement_remaining_in_range(owner, t)
                    && (p.kind != Kind::Battery || self.changeable_motion_mode(t) == 0)
                    && (p.kind != Kind::LowHp
                        || self.world.hp[t as usize].mul(Fp::from_int(2))
                            <= self.world.stats[t as usize].max_hp)
            })
            .collect();
        // Assumption: prose leaves tie order unspecified; keep the usual
        // path priority for enemies and lowest HP ratio for friendly landing.
        v.sort_by_key(|&t| {
            if friendly {
                (
                    self.world.hp[t as usize].div(self.world.stats[t as usize].max_hp),
                    t,
                )
            } else {
                (self.remaining_distance(t), t)
            }
        });
        if !matches!(p.kind, Kind::SurroundCost | Kind::Battery) {
            v.truncate(1);
        }
        v
    }
    pub(crate) fn replacement_remaining_ready(&self, owner: Uid) -> bool {
        let Some(p) = self.replacement_remaining_plan(owner) else {
            return true;
        };
        self.world.alive[owner as usize]
            && self.world.abnormal[owner as usize]
                & (crate::buff::ABN_STUNNED
                    | crate::buff::ABN_FROZEN
                    | crate::buff::ABN_SLEEP
                    | crate::buff::ABN_DISARMED_ANY)
                == 0
            && self.world.op_cast[owner as usize].is_none()
            && self.normal_attack_ready(owner, false, false)
            && !self.replacement_remaining_targets(owner, &p).is_empty()
    }
    pub(crate) fn prepare_replacement_remaining(&mut self, owner: Uid) -> bool {
        let charged = self
            .replacement_remaining_plan(owner)
            .is_some_and(|p| p.kind == Kind::ChargedMagic)
            && self.skill_state(owner).is_some_and(|s| s.charges > 0);
        if charged {
            self.replacement_remaining_runtime.charged.insert(owner);
        }
        charged
    }
    pub(crate) fn cast_replacement_remaining(&mut self, owner: Uid) -> bool {
        let Some(p) = self.replacement_remaining_plan(owner) else {
            return false;
        };
        let targets = self.replacement_remaining_targets(owner, &p);
        let charged = self.replacement_remaining_runtime.charged.remove(&owner);
        let count = match p.kind {
            Kind::DoubleArts => 2,
            Kind::TripleRefill => 3,
            _ => 1,
        };
        for target in targets {
            for _ in 0..count {
                if let Some((key, speed)) = &p.projectile {
                    let area = p.radius.map(|r| {
                        (
                            r,
                            crate::component::TargetFilter {
                                same_side: false,
                                side_any: false,
                                motion: 3,
                                category: 1,
                                tf: true,
                                atf: false,
                             selective: None, },
                        )
                    });
                    let spec = Arc::new(crate::nodes::ProjSpec {
                        key: key.clone(),
                        speed: *speed,
                        area,
                        actions: vec![],
                        reached_actions: vec![],
                        hits: None,
                    });
                    self.spawn_projectile(
                        spec,
                        Some(owner),
                        target,
                        self.world.pos[owner as usize],
                        super::projectile::Payload::ReplacementRemaining(p.clone(), charged),
                    );
                } else {
                    self.replacement_remaining_hit(owner, target, &p, charged);
                }
            }
        }
        if p.kind == Kind::TripleRefill {
            let mut allies: Vec<_> = self
                .live_ops
                .iter()
                .copied()
                .filter(|&t| {
                    t != owner
                        && self.world.alive[t as usize]
                        && p.laterano.contains(&self.world.unit_meta[t as usize].id)
                        && self.ammo_active(t)
                        && Self::replacement_neighbour(
                            self.world.pos[owner as usize],
                            self.world.pos[t as usize],
                        )
                })
                .collect();
            // Assumption: unspecified friendly tie -> oldest uid, one operator.
            allies.sort_unstable();
            if let Some(t) = allies.first() {
                self.refill_active_ammo(*t, p.v("charge").floor_int() as u32);
            }
        }
        if p.kind == Kind::SurroundCost {
            let pre = self.cost;
            self.cost = (pre + p.v("cost").floor_int()).min(self.level.options.max_cost.max(pre));
            if pre != self.cost {
                self.emit_cost_change(Some(owner), "replacement_skill", pre, self.cost);
            }
        }
        if p.kind == Kind::Battery {
            for target in self.live_ops.clone() {
                let equipped = self.buffs.by_owner[target as usize].iter().any(|&b| {
                    let i = self.buffs.insts[b as usize];
                    !i.finished
                        && i.enabled
                        && self.buffs.spec_of(b).key == "talent_probability_cost_battery"
                });
                if equipped {
                    self.modify_entity_sp(target, p.v("attack@sp"), false, "reliable_battery");
                }
            }
        }
        self.world.attack[owner as usize]
            .as_mut()
            .unwrap()
            .timer
            .next();
        self.gain_sp(owner, 2);
        let id = self.ops[self.skill_state(owner).unwrap().def as usize]
            .skill
            .as_ref()
            .unwrap()
            .skill_id
            .clone();
        let src = self.world.uref(owner);
        self.emit(EventKind::SkillEnd, Some(src), None, || Payload::SkillEnd {
            skill_id: id,
            reason: "replacement_complete",
        });
        self.env_skill_event(owner, false);
        true
    }
    pub(crate) fn replacement_remaining_hit(
        &mut self,
        owner: Uid,
        target: Uid,
        p: &Plan,
        charged: bool,
    ) {
        if p.kind == Kind::Alchemy {
            if !self.world.alive[owner as usize] {
                return;
            }
            self.replacement_remaining_runtime.zones.push(Zone {
                source: owner,
                centre: self.world.pos[target as usize],
                end: self.play_time + p.v("projectile_delay_time") + self.aura_alchemy_extend(owner),
                heal: self.world.stats[owner as usize]
                    .atk
                    .mul(p.v("hp_recovery_per_sec_ratio")),
                defense: p.v("def"),
                held: Default::default(),
            });
            return;
        }
        let scale = match p.kind {
            Kind::LowHp => p.v("atk_scale_s1"),
            Kind::ChargedMagic => {
                if charged {
                    p.v("judge_s_1_enhance_checker.atk_scale")
                } else {
                    Fp::ONE
                }
            }
            _ => p.v("atk_scale"),
        };
        let atk = self.world.stats[owner as usize].atk.mul(scale);
        let dtype = if p.kind == Kind::DoubleArts {
            DamageType::Magical
        } else {
            DamageType::Physical
        };
        self.deal_normal_damage_ex(owner, target, atk, dtype, Fp::ZERO, Fp::ZERO, false);
        if p.kind == Kind::ChargedMagic {
            if self.world.alive[target as usize] {
                self.deal_damage(
                    owner,
                    target,
                    atk.mul(p.v("atk_scale_2")),
                    DamageType::Magical,
                    Fp::ZERO,
                    Fp::ZERO,
                );
            }
            if charged && self.world.alive[target as usize] {
                self.literal_cc_status(owner, target, "stun", p.v("stun"));
            }
        }
    }
    fn replacement_neighbour(a: (Fp, Fp), b: (Fp, Fp)) -> bool {
        let a = World::cell_of(a);
        let b = World::cell_of(b);
        (a.row - b.row).abs() <= 1 && (a.col - b.col).abs() <= 1
    }
    pub(crate) fn tick_replacement_remaining(&mut self) {
        let mut zones = std::mem::take(&mut self.replacement_remaining_runtime.zones);
        for z in &mut zones {
            let active = self.world.alive[z.source as usize] && self.play_time < z.end;
            let targets: BTreeSet<_> = self
                .live_ops
                .iter()
                .copied()
                .filter(|&t| {
                    active
                        && self.world.alive[t as usize]
                        && self.target_side_matches(z.source, t, 1)
                        && Self::replacement_neighbour(z.centre, self.world.pos[t as usize])
                })
                .collect();
            let stale: Vec<_> = z
                .held
                .keys()
                .copied()
                .filter(|t| !targets.contains(t))
                .collect();
            for t in stale {
                let b = z.held.remove(&t).unwrap();
                self.remove_buff(b, "alchemy_zone_exit");
            }
            for t in targets {
                if !z.held.contains_key(&t) {
                    let spec = self.buffs.register(BuffSpec::simple(
                        "replacement_alchemy_defense",
                        SourceKind::Skill,
                        None,
                        vec![(Attr::Def, FormulaItem::Addition, z.defense)],
                    ));
                    if let Some(b) = self.add_buff(spec, t, Some(z.source)) {
                        z.held.insert(t, b);
                    }
                }
                // Continuous HP/s, no unmentioned initial burst. Capture ATK at landing.
                self.heal(z.source, t, z.heal.mul(self.dt.min(z.end - self.play_time)));
            }
        }
        zones.retain(|z| self.world.alive[z.source as usize] && self.play_time < z.end);
        self.replacement_remaining_runtime.zones = zones;
    }
}
