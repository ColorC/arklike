//! [STUB AbilityRandomGroup/AbilitySequenceGroup] Selection and repetition
//! retain ordinary cast callbacks, payloads and exact owned Buff cleanup.
use crate::{battle::Battle, enemy_casting_buff::Plan, event::Sink, fp::Fp, world::Uid};
use std::sync::Arc;
impl<S: Sink> Battle<S> {
    pub(super) fn casting_sequence_summon(
        &mut self,
        cx: &crate::systems::nodes::Ctx,
        p: &crate::enemy_casting_animation_sequence_hosts::Summon,
    ) -> bool {
        for _ in 0..p.count {
            let before = self.world.len();
            let succeeded = self.run_op(cx, &crate::nodes::Op::RuntimeSummon(p.spec.clone()));
            if self.world.len() > before {
                self.set_summoned_enemy_managed(before as Uid, p.managed, false);
            }
            if !succeeded { return false; }
        }
        true
    }

    pub(super) fn casting_has_payload_targets(
        &mut self,
        owner: Uid,
        p: &Plan,
        input: Option<Uid>,
    ) -> Result<bool, String> {
        if let Some(selector) = &p.selector {
            return Ok(!self
                .find_selector_targets_rng(owner, owner, selector, &[])?
                .is_empty());
        }
        if !p.children.is_empty() {
            for child in &p.children {
                if self.casting_has_payload_targets(owner, child, input)? {
                    return Ok(true);
                }
            }
            return Ok(false);
        }
        Ok(p.self_target || input.is_some_and(|t| self.world.alive[t as usize]))
    }

    pub(super) fn casting_random_plan(
        &mut self,
        owner: Uid,
        plan: &Arc<Plan>,
    ) -> Result<Arc<Plan>, String> {
        let Some(cfg) = &plan.group.random else {
            return Ok(plan.clone());
        };
        let key = (owner, plan.path.clone());
        let candidates = self
            .enemy_casting_held
            .random_groups
            .entry(key.clone())
            .or_default()
            .candidates(cfg, plan.children.len());
        if candidates.is_empty() {
            return Err("casting random group has no authored choices".into());
        }
        let index = if cfg.sequential {
            candidates[0]
        } else {
            candidates[self.roll_index(candidates.len())]
        };
        self.enemy_casting_held
            .random_groups
            .get_mut(&key)
            .unwrap()
            .selected(cfg, index);
        let child = plan.children[index].clone();
        let mut actual = (**plan).clone();
        actual.group.random = None;
        actual.duration = child.duration;
        actual.children = vec![child];
        Ok(Arc::new(actual))
    }

    pub(super) fn casting_repeat_child(
        &mut self,
        owner: Uid,
        skill: usize,
        id: u64,
        index: usize,
    ) -> Result<bool, String> {
        let Some(cast) = self
            .enemy_casting_held
            .casts
            .get(&(owner, skill))
            .filter(|c| c.id == id)
        else {
            return Ok(false);
        };
        let child = &cast.children[index];
        if !child.finished {
            return Ok(false);
        }
        let parent = std::iter::once(cast.plan.as_ref())
            .chain(cast.children.iter().map(|c| c.plan.as_ref()))
            .find(|p| {
                p.group
                    .repeat
                    .as_ref()
                    .is_some_and(|(i, _)| p.children[*i].path == child.plan.path)
            });
        let Some(parent) = parent else {
            return Ok(false);
        };
        let target_alive = cast.target.is_none_or(|t| self.world.alive[t as usize]);
        if !target_alive
            || !self.aura_validator_matches(owner, owner, &parent.group.repeat.as_ref().unwrap().1)
        {
            return Ok(false);
        }
        let duration = child.plan.duration;
        if duration <= Fp::ZERO {
            return Err("sequence loop child has no positive logical duration".into());
        }
        let start = child.end_at;
        self.casting_child_deadline(owner, skill, id, index, start + duration);
        let state = &mut self
            .enemy_casting_held
            .casts
            .get_mut(&(owner, skill))
            .unwrap()
            .children[index];
        state.start_at = start;
        state.spell_at = start + state.plan.pre_delay;
        state.started = false;
        state.finished = false;
        state.remaining = state.plan.hit_count;
        Ok(true)
    }

    pub(super) fn casting_cancel_child_group(
        &mut self,
        owner: Uid,
        skill: usize,
        id: u64,
        index: usize,
    ) {
        let Some(cast) = self
            .enemy_casting_held
            .casts
            .get(&(owner, skill))
            .filter(|c| c.id == id)
        else {
            return;
        };
        let path = cast.children[index].plan.path.clone();
        let affected = cast
            .children
            .iter()
            .enumerate()
            .filter(|(_, c)| c.plan.path == path || c.plan.path.starts_with(&format!("{path}/")))
            .map(|(i, c)| (i, c.clone()))
            .collect::<Vec<_>>();
        self.casting_child_deadline(owner, skill, id, index, self.play_time);
        for (i, c) in affected.into_iter().rev() {
            if let Some(cast) = self
                .enemy_casting_held
                .casts
                .get_mut(&(owner, skill))
                .filter(|c| c.id == id)
            {
                cast.children[i].finished = true;
            }
            if c.started && !c.finished {
                self.casting_payload_end(owner, &c.plan, true);
                self.casting_event(owner, &c.plan, 3);
            }
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
#[path = "../../../ak_game/tests/support/text_enemy_casting_animation_sequence_hosts_runtime.rs"]
mod tests;
