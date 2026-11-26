//! A7 驭械 (CammouTrait / MultiFunnelTrait) runtime: the trait buff's
//! TriggerAbility casts the mode's (Multi)FunnelNormalAttack; it spells one
//! frame later at that target with the trait ramp and flies its projectile
//! from its `_mountPointType` special point (crate::cammou_funnel has the
//! native reading).
use crate::{battle::Battle, data::DamageType, event::Sink, fp::Fp, world::Uid};

#[derive(Default)]
pub(crate) struct Runtime {
    /// (owner, target, spell frame, projectile key, special point) of a
    /// cast waiting its frame.
    pending: Vec<(Uid, Uid, u32, String, u8)>,
    /// The trait's last target / stack per owner.
    last: std::collections::BTreeMap<Uid, (Uid, u32)>,
}

impl<S: Sink> Battle<S> {
    /// The prefab host owns this operator's floating unit (no literal
    /// trait packet, the `_attack` is the ordinary RangedAttack).
    pub(crate) fn cammou_hosted(&self, o: Uid) -> bool {
        self.world.op.get(o as usize).and_then(|x| x.as_ref()).is_some_and(|op| crate::cammou_funnel::owns(&self.ops[op.template as usize].char_id))
    }
    fn cammou_mode(&self, o: Uid) -> u8 {
        self.world.comp[o as usize].as_ref().filter(|c| c.mode_present && c.mode_known).map_or(0, |c| c.mode)
    }

    /// Nodes.TriggerAbility (not `_castDirectly`) naming the owner's
    /// FunnelNormalAttack: CastToTarget(target). None: not this host.
    /// A cast still running (its next-frame spell) refuses the new one.
    pub(crate) fn cammou_funnel_trigger(&mut self, o: Uid, name: &str, target: Option<Uid>) -> Option<bool> {
        let op = self.world.op.get(o as usize)?.as_ref()?;
        let id = self.ops[op.template as usize].char_id.clone();
        if !crate::cammou_funnel::owns(&id) {
            return None;
        }
        let funnel = match crate::cammou_funnel::funnel(&id, self.cammou_mode(o)) {
            Ok(Some(f)) if f.name == name => f,
            Ok(_) => return None,
            Err(why) => { self.refuse(crate::backend::Mech::ModeAttack, why); return Some(false); }
        };
        let Some(t) = target.filter(|&t| self.world.alive[t as usize]) else { return Some(false) };
        if !self.world.alive[o as usize] || self.cammou_funnel_rt.pending.iter().any(|p| p.0 == o) {
            return Some(false);
        }
        self.cammou_funnel_rt.pending.push((o, t, self.frame + 1, funnel.projectile, funnel.special));
        Some(true)
    }

    /// The waiting casts spell now. The wait is a coroutine
    /// (EasyToStartAbility.OnWaitForPreDelay ->
    /// AsyncUtil.WaitWhileForFixedSeconds), resumed by the
    /// CoroutineSimulator after the units and projectiles tick
    /// (BattleController.OnTick ): device 517 creates the funnel
    /// projectile and its first move is at 518, as the 516 RangedAttack one.
    pub(crate) fn tick_cammou_funnel(&mut self) {
        if self.cammou_funnel_rt.pending.is_empty() {
            return;
        }
        let frame = self.frame;
        let due: Vec<_> = self.cammou_funnel_rt.pending.iter().filter(|p| p.2 <= frame).cloned().collect();
        for (o, t, f, key, special) in due {
            // Still casting while it spells: its own cast-on-target event
            // cannot cast it again.
            if self.world.alive[o as usize] && self.world.alive[t as usize] {
                self.cammou_funnel_spell(o, t, &key, special);
            }
            // The cast ends with its spell (post-delay 0).
            self.cammou_funnel_rt.pending.retain(|p| !(p.0 == o && p.2 == f));
        }
    }

    fn cammou_funnel_spell(&mut self, o: Uid, t: Uid, key: &str, special: u8) {
        let Some(p) = self.summon_trait(o).cloned() else { return };
        // CammouTrait.SetFunnelAtkScale / MultiFunnelTrait.
        // SetNormalAtkScale (max x m_maxAtkScaleMultiplier 1).
        let stack = match self.cammou_funnel_rt.last.get(&o) {
            Some(&(last, n)) if last == t => if n < p.stacks { n + 1 } else { n },
            _ => 0,
        };
        self.cammou_funnel_rt.last.insert(o, (t, stack));
        let scale = (p.init + p.delta.mul(Fp::from_int(stack as i64))).min(p.max);
        // RangedAttack.OnCastOnTarget: the owner's ON_ABILITY_CAST_ON_TARGET
        // (cammou_tr's TriggerAbility fails: this cast is still running),
        // then the projectile.
        self.ability_cast_target_event(o, t, Some(t));
        if !self.world.alive[o as usize] || !self.world.alive[t as usize] {
            return;
        }
        let Some(speed) = crate::prefab::get().projectiles.get(key).and_then(|x| x.speed).filter(|v| *v > 0.0) else {
            self.refuse(crate::backend::Mech::ModeAttack, format!("{key}: funnel projectile speed missing"));
            return;
        };
        let spec = std::sync::Arc::new(crate::nodes::ProjSpec { key: key.to_string(), speed: Fp::from_data(speed), area: None, actions: Vec::new(), reached_actions: Vec::new(), hits: None });
        let dtype = DamageType::Magical;
        let pl = crate::systems::projectile::Payload::Packet { element: None, atk: self.packet_atk(scale, self.world.stats[o as usize].atk.mul(scale), false), dtype, penetrate_ratio: self.attacker_pen_ratio(o, dtype), penetrate_fixed: Fp::ZERO, heal: false, enemy_callbacks: false, own_buffs: None, attachment: true };
        self.spawn_unit_projectile_from(spec, o, t, pl, Some(special));
    }
}
