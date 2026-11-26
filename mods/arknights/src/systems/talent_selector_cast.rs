//! A6 g9j runtime of the talent selector-cast Host (talent_selector_cast.rs
//! has the native reading). Each owner's attached talent RangedAttack keeps
//! its own ability blackboard strings, cooldown and casting window.
use crate::{battle::Battle, component::CKind, event::Sink, fp::Fp, systems::nodes::Ctx,
    talent_selector_cast::{Node, Period, Plan}, world::Uid};
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone, Debug, Default)]
pub(crate) struct State {
    /// isCooledDown: play_time >= ready_at.
    pub ready_at: Fp,
    /// isAffecting: play_time < affecting_until.
    pub affecting_until: Fp,
    /// Ability blackboard string pairs (lower-case keys, as rt_strings).
    pub strings: BTreeMap<String, String>,
}

#[derive(Default)]
pub(crate) struct Runtime {
    pub(crate) state: BTreeMap<(Uid, usize), State>,
}

impl<S: Sink> Battle<S> {
    /// TryFindFirstAttachedAbility(searchName) restricted to this Host's
    /// abilities: the first attached SelectorCast object named `name`.
    pub(crate) fn talent_selector_cast_find(&self, owner: Uid, name: &str) -> Option<(usize, usize, Arc<Plan>)> {
        if !self.world.alive[owner as usize] { return None; }
        let t = self.comp_tpl(owner)?;
        (0..self.comp_n(t)).find_map(|i| match &self.comp_ability(t, i).kind {
            CKind::SelectorCast { plan } if plan.name == name && self.comp_active(owner, t, i) => Some((t, i, plan.clone())),
            _ => None,
        })
    }

    fn talent_selector_cast_period(&self, owner: Uid, plan: &Plan) -> Fp {
        match plan.period {
            Period::Fixed(v) => v,
            Period::AttackTime => crate::systems::scheduler::attack_interval(
                self.world.attrs[owner as usize].get(crate::attributes::Attr::BaseAttackTime),
                self.world.attrs[owner as usize].get(crate::attributes::Attr::AttackSpeed),
            ),
        }
    }

    /// AbilityStandard.isReady (g9g SPEC: 605590 = attached && castable &&
    /// isCooledDown && !isAffecting). 猜想: castable is the same control
    /// gate the predefined normal-attack Host uses (stun / freeze / sleep /
    /// palsy / disarm).
    fn talent_selector_cast_ready(&self, owner: Uid, i: usize) -> bool {
        let ab = self.world.abnormal[owner as usize];
        if ab & (crate::buff::ABN_STUNNED | crate::buff::ABN_FROZEN | crate::buff::ABN_SLEEP | crate::buff::ABN_PALSY) != 0 || self.op_is_disarmed(owner) {
            return false;
        }
        let st = self.talent_selector_casts.state.get(&(owner, i));
        st.is_none_or(|s| self.play_time >= s.ready_at && self.play_time >= s.affecting_until)
    }

    pub(crate) fn run_talent_selector_cast(&mut self, cx: &Ctx, node: &Node) -> bool {
        match node {
            Node::Cast { source, target, name, check_ready } => {
                let (Some(owner), Some(centre)) = (self.node_role(cx, *source), self.node_role(cx, *target)) else { return false };
                let Some((t, i, plan)) = self.talent_selector_cast_find(owner, name) else { return false };
                // ability.blackboard.Assign(context blackboard): the context
                // Buff's string pairs replace the ability's. 猜想: numeric
                // pairs of link_buff equal the talent board the ability was
                // bound with, so they are not re-merged.
                if let Some(bb) = cx.buff.and_then(|b| self.rt_strings.get(&b)).cloned() {
                    self.talent_selector_casts.state.entry((owner, i)).or_default().strings.extend(bb);
                }
                if *check_ready && !self.talent_selector_cast_ready(owner, i) { return false; }
                let mut targets = match self.find_selector_targets(owner, centre, &plan.selector, &[]) {
                    Ok(v) => v,
                    Err(e) => { self.refuse(crate::backend::Mech::Component, e); return false; }
                };
                // AdvancedSelectorWithInstanceUid.OnPostFilter.
                if let Some(key) = &plan.uid_key {
                    let value = self.talent_selector_casts.state.get(&(owner, i))
                        .and_then(|s| s.strings.get(&key.to_ascii_lowercase()))
                        .and_then(|v| v.trim().parse::<i64>().ok());
                    if let Some(v) = value { targets.retain(|&u| i64::from(u) == v); }
                }
                targets.truncate(plan.max);
                for target in targets {
                    // CastToTarget(t, 0, true). [STUB RangedAttack] Like the
                    // predefined normal-attack Host, the hit settles at the
                    // cast (no projectile / attack-event delay). 猜想: the
                    // cast keeps the ability affecting for one get_cooldown
                    // (attack_timing.rs: no clip -> m_attackTime = cooldown).
                    let period = self.talent_selector_cast_period(owner, &plan);
                    {
                        let now = self.play_time;
                        let st = self.talent_selector_casts.state.entry((owner, i)).or_default();
                        st.ready_at = now + period;
                        st.affecting_until = now + period;
                    }
                    if plan.scale > Fp::ZERO {
                        self.deal_normal_damage_ex(owner, target, self.world.stats[owner as usize].atk.mul(plan.scale), plan.dtype, Fp::ZERO, Fp::ZERO, false);
                    }
                    if self.world.alive[target as usize] {
                        for spec in self.comp_specs[t][i].main.clone() {
                            let epoch = self.node_refusal_epoch;
                            self.add_buff(spec, target, Some(owner));
                            if self.node_refusal_epoch != epoch { return false; }
                        }
                    }
                }
                true
            }
            Node::ResetCooldown { owner, name, wait_first } => {
                let Some(o) = self.node_role(cx, *owner) else { return false };
                let Some((_, i, plan)) = self.talent_selector_cast_find(o, name) else { return false };
                // 猜想 (klass[2]+0x120 body not read): waitFirstPeriod restarts
                // a full period from now, otherwise the ability is cooled down.
                let ready_at = if *wait_first { self.play_time + self.talent_selector_cast_period(o, &plan) } else { self.play_time };
                self.talent_selector_casts.state.entry((o, i)).or_default().ready_at = ready_at;
                true
            }
            Node::AssignString { owner, name, key, value } => {
                let Some(o) = self.node_role(cx, *owner) else { return false };
                let Some((_, i, _)) = self.talent_selector_cast_find(o, name) else { return false };
                self.talent_selector_casts.state.entry((o, i)).or_default().strings.insert(key.clone(), value.clone());
                true
            }
        }
    }

    /// Test/diagnostic view of an owner's ability string pair.
    #[cfg(all(test, feature = "repo-tests"))]
    pub(crate) fn talent_selector_cast_string(&self, owner: Uid, name: &str, key: &str) -> Option<String> {
        let (_, i, _) = self.talent_selector_cast_find(owner, name)?;
        self.talent_selector_casts.state.get(&(owner, i))?.strings.get(&key.to_ascii_lowercase()).cloned()
    }
}

