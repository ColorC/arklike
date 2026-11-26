//! C10-O skill hit crowd control at run time (backend `OperatorSkillHitCc`,
//! skill.rs `HitCc`, opskillcc.rs).
//!
//! The skill attack (a consumed next attack, or any attack while a duration
//! skill runs) adds each `HitCc::on_hit` buff to every target its damage
//! packet reaches 假设：
//!; buff_table
//! `stun` / `sluggish` with the blackboard life, source the operator. A
//! duration skill's `self_stun_end` stuns the owner when the skill ends while
//! the owner is alive -- C12-O: the prefab BuffAfterAffecting, opskill.rs).

use crate::battle::Battle;
use crate::buff::{SourceKind, SpecId};
use crate::event::Sink;
use crate::fp::Fp;
use crate::world::Uid;

impl<S: Sink> Battle<S> {
    pub(super) fn cc_spec(&mut self, key: &str, life: Fp) -> SpecId {
        if key == "stun" {
            return self.stun_spec(life);
        }
        if let Some(&(_, id)) = self.sluggish_specs.iter().find(|(d, _)| *d == life) {
            return id;
        }
        let spec = crate::buff::spec_from_buff_table(&self.buff_table_sluggish, Some(life), SourceKind::Abnormal).expect("buff_table sluggish");
        let id = self.buffs.register(spec);
        self.sluggish_specs.push((life, id));
        id
    }

    /// The buffs this attack of `uid` carries (`next`: a consumed next
    /// attack; `skill_on`: a duration skill runs).
    pub(crate) fn attack_hit_cc(&mut self, uid: Uid, next: bool, skill_on: bool) -> Vec<SpecId> {
        let Some(t) = self.world.op[uid as usize].as_ref().map(|o| o.template as usize) else { return Vec::new() };
        let Some(sk) = self.ops[t].skill.as_ref() else { return Vec::new() };
        let on = match sk.family {
            crate::skill::Family::NextAttack(_) => next,
            crate::skill::Family::Prefab { .. } => skill_on,
            crate::skill::Family::Unsupported(_) => false,
        };
        let tpl = sk.prefab.as_ref().filter(|p| matches!(sk.family, crate::skill::Family::Prefab { .. }) && !p.hit_buffs.is_empty()).map(|p| p.hit_buffs.clone());
        if !on || (sk.hit_cc.on_hit.is_empty() && tpl.is_none()) {
            return Vec::new();
        }
        let v = sk.hit_cc.on_hit.clone();
        let mut out: Vec<SpecId> = v.iter().map(|(k, d)| self.cc_spec(k, *d)).collect();
        // P3 (11-19): SkillPlan::hit_buffs, one spec per buff per attack
        // (as group_skill.rs group_add). The original ability applies these
        // buffs before its hit actions, including attribute-only buffs.
        for b in tpl.iter().flatten() {
            let spec = crate::systems::components::spec_of(b, SourceKind::Skill, &mut self.programs);
            if let Some(g) = &spec.graph {
                self.graph_ev_mask |= g.ev_mask();
            }
            out.push(self.buffs.register(spec));
        }
        out
    }

    /// PC MultiMeleeAttack.GetActiveBuffs  can withhold the
    /// ability's active Buffs until its last spell. The hosted mode has two
    /// spells, so the second spell retains the complete copied payload.
    pub(crate) fn defer_mode_active_buffs(&self, uid: Uid, first_spell: &mut Vec<SpecId>) {
        if self.mode_buff_target_spec(uid).is_none() {
            return;
        }
        let Some(state) = self.skill_state(uid) else { return };
        let Some(plan) = self.ops[state.def as usize].skill.as_ref().and_then(|s| s.prefab.as_ref())
            .filter(|p| p.hit_buffs_last_spell)
        else { return };
        // attack_hit_cc appends the authored active Buff specs after the
        // other hit effects. Only the authored specs use this spell flag.
        first_spell.truncate(first_spell.len().saturating_sub(plan.hit_buffs.len()));
    }

    /// P3 (11-19): AbilityStandard.OnCastOnTarget (PC rule-spec)
    /// adds the ability's `_activeBuffs` (Entity.AddBuff, after
    /// AbilityAttachment.Apply) before it runs the cast actions
    /// (DoApplyActionsOnTarget, vslot klass[4]+0xf0). Native skill buffs and
    /// templated graph specs go on `target` before the hit's damage.
    pub(crate) fn apply_hit_buffs_before_actions(&mut self, src: Uid, target: Uid, specs: &[SpecId]) {
        for &s in specs {
            if !self.world.alive[target as usize] {
                return;
            }
            let spec = &self.buffs.specs[s as usize];
            if spec.graph.is_some() || spec.source_kind == SourceKind::Skill {
                self.add_buff(s, target, Some(src));
            }
        }
    }

    pub(crate) fn apply_hit_cc(&mut self, src: Uid, target: Uid, specs: &[SpecId]) {
        for &s in specs {
            if !self.world.alive[target as usize] {
                return;
            }
            let spec = &self.buffs.specs[s as usize];
            if spec.graph.is_some() || spec.source_kind == SourceKind::Skill {
                continue; // applied before the actions
            }
            self.add_buff(s, target, Some(src));
        }
    }

    /// The projectile just spawned by `src` carries `specs`.
    pub(crate) fn tag_projectile_cc(&mut self, specs: &[SpecId]) {
        if specs.is_empty() {
            return;
        }
        let live: Vec<u32> = self.projectiles.iter().map(|p| p.id).chain(self.projectile_stops.iter().map(|s| s.p.id)).collect();
        self.proj_hit_cc.retain(|(id, _)| live.contains(id));
        self.proj_hit_cc.push((self.proj_seq, specs.to_vec()));
    }

    /// A projectile packet of an operator reached `target`.
    pub(crate) fn projectile_hit_cc(&mut self, id: u32, src: Uid, target: Uid) {
        if self.proj_hit_cc.is_empty() {
            return;
        }
        if let Some(specs) = self.proj_hit_cc.iter().find(|(i, _)| *i == id).map(|x| x.1.clone()) {
            self.apply_hit_buffs_before_actions(src, target, &specs);
            self.apply_hit_cc(src, target, &specs);
        }
    }

    /// C12-O skill end of `owner` (systems/skills.rs): the prefab
    /// BuffAfterAffecting buffs on the owner (alive).
    pub(crate) fn skill_end_after(&mut self, owner: Uid, def: usize) {
        {}
        if !self.world.alive[owner as usize] {
            return;
        }
        for spec in self.skill_after_specs.get(def).cloned().unwrap_or_default() {
            self.add_buff(spec, owner, Some(owner));
        }
    }
}
