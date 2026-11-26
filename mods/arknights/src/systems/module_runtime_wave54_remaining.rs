//! [STUB FirstBuild/TagDamage/OnSpell/ConstBoxRange] Shared ordinary card,
//! attack and token-aura paths; each selected operand retains its real scope.
use crate::{
    attributes::{Attr, FormulaItem as F},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    data::GameData,
    equipment_talent_hosts::Kind as H,
    equipment_token_hosts::Effect as E,
    event::Sink,
    fp::Fp,
    module_runtime_wave54_remaining::Kind as K,
    world::{Uid, World},
};
use std::collections::{BTreeMap, BTreeSet};
#[derive(Default)]
pub(super) struct Runtime {
    first: BTreeSet<usize>,
    camouflage: BTreeMap<Uid, u32>,
    stacks: BTreeMap<Uid, (Uid, u32)>,
    held: BTreeMap<(Uid, Uid, u8), u32>,
}
impl<S: Sink> Battle<S> {
    fn remaining54_plans(&self, o: Uid) -> Vec<K> {
        self.world.op[o as usize]
            .as_ref()
            .map(|o| {
                self.ops[o.template as usize]
                    .equipment_talent_hosts
                    .iter()
                    .filter_map(|p| {
                        if let H::Wave54Remaining(k) = &p.kind {
                            Some(k.clone())
                        } else {
                            None
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
    pub(crate) fn init_remaining54(&mut self, data: &GameData) {
        let ids = self
            .ops
            .iter()
            .flat_map(|t| t.equipment_tokens.values())
            .flat_map(|p| p.token_hosts.iter())
            .filter_map(|e| {
                if let E::Wave54Remaining(t) = e {
                    Some(t.range_id.clone())
                } else {
                    None
                }
            })
            .collect::<BTreeSet<_>>();
        for id in ids {
            if let Some(grid) = data.range_grids(&id) {
                self.range_grids.insert(id, grid);
            } else {
                self.refuse(
                    crate::backend::Mech::OperatorTalent,
                    format!("module device range {id} missing"),
                );
            }
        }
    }
    pub(crate) fn remaining54_card_cost_delta(&self,ti:usize)->i64{
        if self.equipment_talent_hosts_runtime.remaining54.first.contains(&ti){return 0;}
        self.ops[ti].equipment_talent_hosts.iter().filter_map(|p|if let H::Wave54Remaining(K::FirstCost{delta})=p.kind{Some(delta)}else{None}).sum()
    }
    pub(crate) fn remaining54_deploy(&mut self, o: Uid) {
        let Some(op) = self.world.op[o as usize].as_ref() else {
            return;
        };
        let ti = op.template as usize;
        let first = self
            .equipment_talent_hosts_runtime
            .remaining54
            .first
            .insert(ti);
        if !first {
            return;
        }
        for k in self.remaining54_plans(o) {
            if matches!(k, K::FirstCamouflage) {
                let mut s =
                    BuffSpec::simple("module_first_camouflage", SourceKind::Talent, None, vec![]);
                s.abnormal = crate::buff::ABN_CAMOUFLAGE;
                s.native_abnormal_flags = Ok(1i64 << 17);
                let id = self.buffs.register(s);
                if let Some(b) = self.add_buff(id, o, Some(o)) {
                    self.equipment_talent_hosts_runtime
                        .remaining54
                        .camouflage
                        .insert(o, b);
                }
            }
        }
    }
    pub(crate) fn remaining54_skill_started(&mut self, o: Uid) {
        if let Some(b) = self
            .equipment_talent_hosts_runtime
            .remaining54
            .camouflage
            .remove(&o)
        {
            self.remove_buff(b, "module_first_skill");
        }
    }
    fn remaining54_mod(
        &mut self,
        key: (Uid, Uid, u8),
        mods: Vec<(Attr, F, Fp)>,
        wanted: &mut BTreeSet<(Uid, Uid, u8)>,
    ) {
        wanted.insert(key);
        if let Some(&b) = self
            .equipment_talent_hosts_runtime
            .remaining54
            .held
            .get(&key)
        {
            if !self.buffs.insts[b as usize].finished && self.buffs.spec_of(b).mods == mods {
                return;
            }
            self.remove_buff(b, "module_remaining_refresh");
        }
        let id = self.buffs.register(BuffSpec::simple(
            format!("module_remaining:{}", key.2),
            SourceKind::Talent,
            None,
            mods,
        ));
        if let Some(b) = self.add_buff(id, key.1, Some(key.0)) {
            self.equipment_talent_hosts_runtime
                .remaining54
                .held
                .insert(key, b);
        }
    }
    pub(crate) fn remaining54_spell(&mut self, o: Uid, targets: &[Uid]) {
        let Some(&target) = targets.first() else {
            return;
        };
        for k in self.remaining54_plans(o) {
            if let K::TargetStacks { each, cap } = k {
                let (old, count) = self
                    .equipment_talent_hosts_runtime
                    .remaining54
                    .stacks
                    .get(&o)
                    .copied()
                    .unwrap_or((target, 0));
                let n = if old == target { count + 1 } else { 1 }.min(cap);
                self.equipment_talent_hosts_runtime
                    .remaining54
                    .stacks
                    .insert(o, (target, n));
                let mut wanted = BTreeSet::new();
                self.remaining54_mod(
                    (o, o, 0),
                    vec![(Attr::Atk, F::Multiplier, each.mul(Fp::from_int(n as i64)))],
                    &mut wanted,
                );
            }
        }
    }
    pub(crate) fn remaining54_scale(&self, src: Option<Uid>, dst: Uid) -> Fp {
        let mut scale = Fp::ONE;
        let tagged = |t: Uid| {
            self.world.unit_meta[t as usize]
                .filter_tags
                .iter()
                .any(|s| s.eq_ignore_ascii_case("sarkaz"))
        };
        if self.world.enemy[dst as usize].is_some() && !tagged(dst) {
            if let Some(s) = src {
                for k in self.remaining54_plans(s) {
                    if let K::TagDamage { output, .. } = k {
                        scale = scale.mul(output);
                    }
                }
            }
        }
        if let Some(s) = src.filter(|&s| self.world.enemy[s as usize].is_some() && tagged(s)) {
            let _ = s;
            for k in self.remaining54_plans(dst) {
                if let K::TagDamage { reduction, .. } = k {
                    scale = scale.mul(Fp::ONE - reduction);
                }
            }
        }
        scale
    }
    pub(crate) fn remaining54_tick(&mut self) {
        let mut wanted = BTreeSet::new();
        for (o, (_, n)) in self
            .equipment_talent_hosts_runtime
            .remaining54
            .stacks
            .clone()
        {
            if self.world.alive[o as usize] && !self.world.disappeared[o as usize] {
                for k in self.remaining54_plans(o) {
                    if let K::TargetStacks { each, .. } = k {
                        self.remaining54_mod(
                            (o, o, 0),
                            vec![(Attr::Atk, F::Multiplier, each.mul(Fp::from_int(n as i64)))],
                            &mut wanted,
                        );
                    }
                }
            }
        }
        for token in self.live_ops.clone() {
            if !self.world.alive[token as usize]
                || self.world.disappeared[token as usize]
                || self.world.unit_meta[token as usize].token_host.is_none()
            {
                continue;
            }
            for e in self.module_token_effects(token) {
                let E::Wave54Remaining(p) = e else {
                    continue;
                };
                let Some(grid) = self.range_grids.get(&p.range_id).cloned() else {
                    self.refuse(
                        crate::backend::Mech::OperatorTalent,
                        format!("module device range {} not initialized", p.range_id),
                    );
                    continue;
                };
                let op = self.world.op[token as usize].as_ref().unwrap();
                let origin = op.tile;
                let direction = op.range_dir;
                let cells = grid
                    .into_iter()
                    .map(|(r, c)| {
                        let (r, c) = super::deploy::rotate(r, c, direction);
                        (origin.row + r, origin.col + c)
                    })
                    .collect::<BTreeSet<_>>();
                for a in self.live_ops.clone() {
                    let c = World::cell_of(self.world.pos[a as usize]);
                    if a != token
                        && self.world.alive[a as usize]
                        && !self.world.disappeared[a as usize]
                        && self.world.unit_meta[a as usize].actual_character
                        && self.world.unit_meta[a as usize].token_host.is_none()
                        && cells.contains(&(c.row, c.col))
                    {
                        self.remaining54_mod(
                            (token, a, 1),
                            vec![(Attr::AttackSpeed, F::Addition, p.speed)],
                            &mut wanted,
                        );
                    }
                }
            }
        }
        let stale = self
            .equipment_talent_hosts_runtime
            .remaining54
            .held
            .keys()
            .filter(|k| !wanted.contains(k))
            .copied()
            .collect::<Vec<_>>();
        for k in stale {
            if let Some(b) = self
                .equipment_talent_hosts_runtime
                .remaining54
                .held
                .remove(&k)
            {
                self.remove_buff(b, "module_remaining_end");
            }
        }
        let world=&self.world;
        self.equipment_talent_hosts_runtime.remaining54.stacks.retain(|&o,_|world.alive[o as usize]&&!world.disappeared[o as usize]);
        self.equipment_talent_hosts_runtime.remaining54.camouflage.retain(|&o,_|world.alive[o as usize]&&!world.disappeared[o as usize]);
    }
}
