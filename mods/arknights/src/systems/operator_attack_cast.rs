//! AbilityStandard._DoCast and ExecuteSpell.

use crate::{
    backend::Mech,
    battle::Battle,
    buff::{SourceKind, SpecId},
    common_ability::{wait_frames, NativeCoroutineTarget},
    component::CBuff,
    event::{Kind, Payload, Sink},
    fp::Fp,
    operator_attack_cast::Plan,
    world::Uid,
};
use std::sync::Arc;

#[derive(Clone, Debug, Default)]
pub(crate) struct BuffSpecs {
    owner: Arc<[SpecId]>,
    target: Arc<[SpecId]>,
}

#[derive(Debug)]
pub(crate) struct Pending {
    pub id: u64,
    plan: Arc<Plan>,
    buffs: BuffSpecs,
    start: Fp,
    frames_left: u32,
    spells_left: u32,
}

/// AsyncUtil.WaitForFixedSeconds(Single), MoveNext, captures
/// deltaPlayTime once when the child starts and yields at least once.
fn single_wait(seconds: f32, delta: f32) -> u32 {
    (seconds / delta).round_ties_even().max(1.0) as u32
}

impl<S: Sink> Battle<S> {
    pub(crate) fn register_operator_attack_cast_buffs(&mut self, plan: &Plan) -> BuffSpecs {
        let mut register = |buffs: &[CBuff]| {
            buffs
                .iter()
                .map(|buff| {
                    let spec =
                        super::components::spec_of(buff, SourceKind::Skill, &mut self.programs);
                    let id = self.buffs.register(spec);
                    if !buff.peek.is_empty() {
                        self.spec_peek.insert(id, buff.peek.clone());
                    }
                    id
                })
                .collect::<Arc<[SpecId]>>()
        };
        BuffSpecs {
            owner: register(&plan.owner_buffs),
            target: register(&plan.target_buffs),
        }
    }

    pub(crate) fn start_operator_attack_cast(
        &mut self,
        owner: Uid,
        plan: Arc<Plan>,
    ) -> Result<(), String> {
        let state = self.skill_state(owner).ok_or("CastSkill owner missing")?;
        let buffs = self
            .operator_attack_cast_specs
            .get(state.def as usize)
            .ok_or("CastSkill registered Buff specs missing")?
            .clone();
        let frames_left = wait_frames(plan.pre_delay, self.dt.as_f32())?;
        let u = owner as usize;
        if let Some(mut attack) = self.world.op_cast[u].take() {
            self.finish_replacement_cast(owner, &mut attack, 1);
        }
        self.world.op_state[u] = super::combat::OP_SKILL;
        self.world.op_skill_cast[u] = Some((0, self.frame, Fp::ZERO));
        let id = self.queue_strike_coroutine(NativeCoroutineTarget::OperatorAttackCast(owner));
        let spells_left = plan.spell_count;
        self.operator_attack_casts.insert(
            owner,
            Pending {
                id,
                plan,
                buffs,
                start: self.play_time,
                frames_left,
                spells_left,
            },
        );
        Ok(())
    }

    pub(crate) fn operator_attack_cast_tick(&mut self, id: u64, owner: Uid) {
        if !self
            .operator_attack_casts
            .get(&owner)
            .is_some_and(|p| p.id == id)
        {
            return;
        }
        let mut cast = self
            .operator_attack_casts
            .remove(&owner)
            .expect("known cast");
        let u = owner as usize;
        if !self.world.alive[u] {
            return;
        }
        if self.world.op_skill_cast[u].is_none() {
            self.finish_operator_attack_cast(owner, "interrupted");
            return;
        }
        cast.frames_left -= 1;
        if cast.frames_left != 0 {
            self.operator_attack_casts.insert(owner, cast);
            return;
        }
        if cast.spells_left == 0 {
            self.finish_operator_attack_cast(owner, "cast_complete");
            return;
        }
        let first = cast.spells_left == cast.plan.spell_count;
        let result = self.operator_attack_cast_spell(owner, &cast, first);
        if let Err(why) = result {
            self.refuse(Mech::OperatorSkillState, why);
            self.finish_operator_attack_cast(owner, "interrupted");
            return;
        }
        cast.spells_left -= 1;
        let dt = self.dt.as_f32();
        if cast.spells_left > 0 {
            // MultiRangedAttack._OnWaitForTriggerDelta.
            cast.frames_left = single_wait(cast.plan.trigger_delta, dt);
        } else {
            // EasyToStartAbility.get_postDelay subtracts elapsed
            // fixed time from the cached duration, after the final spell.
            let remaining = (cast.plan.duration - (self.play_time - cast.start)).max(Fp::ZERO);
            match wait_frames(remaining, dt) {
                Ok(frames) => cast.frames_left = frames,
                Err(why) => {
                    self.refuse(Mech::OperatorSkillState, why);
                    self.finish_operator_attack_cast(owner, "interrupted");
                    return;
                }
            }
        }
        self.operator_attack_casts.insert(owner, cast);
    }

    fn operator_attack_cast_spell(
        &mut self,
        owner: Uid,
        cast: &Pending,
        first: bool,
    ) -> Result<(), String> {
        let op = self.world.op[owner as usize]
            .as_ref()
            .ok_or("CastSkill owner missing at spell")?;
        let mut selector = cast.plan.selector.clone();
        if let Some(grid) = &self.ops[op.template as usize].skill_range {
            // Skill rangeId is visible to the AutoLoadBoxRange selector even
            // before a spell, independent of the ordinary attack's range.
            selector.fixed_grid = Some(Arc::new(grid.clone()));
        }
        let targets = self.find_selector_targets_rng(owner, owner, &selector, &[])?;
        if first {
            self.character_skill_start_callbacks(owner);
        }
        // BuffToOwner.OnCastStart resets m_run. OnEvent
        // runs even when the allowed target set is empty and precedes shots.
        if first || !cast.plan.owner_buff_once {
            let epoch = self.node_refusal_epoch;
            for &buff in cast.buffs.owner.iter() {
                self.add_buff(buff, owner, Some(owner));
                if self.node_refusal_epoch != epoch {
                    return Err("CastSkill BuffToOwner callback refused".into());
                }
            }
        }
        for target in targets {
            let atk = self.world.stats[owner as usize]
                .atk
                .mul(cast.plan.atk_scale);
            let mut birth_frame = self.frame;
            if cast.plan.random_birth_delay > 0.0 {
                self.rng_rolls += 1;
                let delay = (self.rng.next_f64() as f32) * cast.plan.random_birth_delay;
                if delay > 0.0 {
                    birth_frame += single_wait(delay, self.dt.as_f32());
                }
            }
            let payload = super::projectile::Payload::OperatorAttackCast {
                birth_frame,
                attack_scale: cast.plan.atk_scale,
                launch_atk: atk,
                cached_atk: cast.plan.cached_atk,
                damage_type: cast.plan.damage_type,
                attack_type: cast.plan.attack_type,
                buffs: cast.buffs.target.clone(),
            };
            self.spawn_unit_projectile(cast.plan.projectile.clone(), owner, target, payload);
        }
        Ok(())
    }

    fn finish_operator_attack_cast(&mut self, owner: Uid, reason: &'static str) {
        let u = owner as usize;
        self.world.op_skill_cast[u] = None;
        if self.world.op_state[u] == super::combat::OP_SKILL {
            self.world.op_state[u] = super::combat::OP_IDLE;
        }
        self.skill_subtalents_changed(owner, false);
        let Some(state) = self.skill_state(owner) else {
            return;
        };
        let skill_id = self.ops[state.def as usize]
            .skill
            .as_ref()
            .expect("skill definition")
            .skill_id
            .clone();
        self.emit(Kind::SkillEnd, Some(self.world.uref(owner)), None, || {
            Payload::SkillEnd { skill_id, reason }
        });
        self.character_skill_end_callbacks(owner, reason);
    }
}
