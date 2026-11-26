//! [STUB AbilityStandard.UpdateTargets] One spell owns a distinct live list.
use crate::{battle::Battle, event::Sink, world::Uid};
impl<S: Sink> Battle<S> {
    /// [STUB UnitMode] Select the real attack/combat slot before its cast.
    pub(crate) fn multitarget_attack_slot_active(
        &self,
        owner: Uid,
        plan: &crate::enemy_casting_buff::Plan,
    ) -> bool {
        if self.world.blocked_by[owner as usize].is_none() {
            return plan.family_mask & 1 != 0;
        }
        let combat = self.world.enemy[owner as usize]
            .and_then(|e| self.sm_modes.get(e.template as usize))
            .and_then(|ms| {
                ms.get(
                    self.world.comp[owner as usize]
                        .as_ref()
                        .map_or(0, |c| c.mode) as usize,
                )
            })
            .and_then(|m| m.combat_own.as_ref())
            .is_some();
        plan.family_mask & if combat { 2 } else { 1 } != 0
    }
    /// [STUB AbstractAnimatedAbility] Reuse the original plan compiler with
    /// the real attack interval. The existing hit-event schedule remains its
    /// sole scheduler; cached plans contain no actor or mutable cast state.
    pub(crate) fn attack_mode_payload_plan(
        &mut self,
        owner: Uid,
        plan: &std::sync::Arc<crate::enemy_casting_buff::Plan>,
    ) -> Result<std::sync::Arc<crate::enemy_casting_buff::Plan>, String> {
        let ti = self.world.enemy[owner as usize]
            .ok_or("attack owner missing")?
            .template as usize;
        let period = self.world.attack[owner as usize]
            .ok_or("ordinary attack interval missing")?
            .timer
            .period;
        if period <= crate::fp::Fp::ZERO {
            return Err("ordinary attack interval is not positive".into());
        }
        if period == self.level.enemies[ti].base_attack_time {
            return Ok(plan.clone());
        }
        let key = (ti, plan.path.clone(), period.raw());
        if let Some(bound) = self.enemy_casting_held.attack_mode_payloads.plans.get(&key) {
            return Ok(bound.clone());
        }
        let mut template = self.level.enemies[ti].clone();
        template.base_attack_time = period;
        let mut bound = crate::enemy_casting_buff::compile_component(&template, &plan.path)?;
        bound.attack_triggered = plan.attack_triggered;
        bound.cooldown = period;
        let bound = std::sync::Arc::new(bound);
        self.enemy_casting_held
            .attack_mode_payloads
            .plans
            .insert(key, bound.clone());
        Ok(bound)
    }
    /// [STUB AbilityStandard.UpdateTargets] Losing one included target
    /// does not erase an owner-centred parallel spell's remaining targets.
    pub(crate) fn attack_expands_without_input(&self, owner: Uid, mode: u8, combat: bool) -> bool {
        self.enemy_cast_receiver(owner, mode, combat)
            .and_then(|slot| {
                self.world.enemy[owner as usize].and_then(|e| {
                    self.level.enemies[e.template as usize]
                        .comp
                        .attack_slot_targets
                        .get(&slot.path)
                })
            })
            .is_some_and(|p| {
                p.targets.source == 1 && p.targets.selector.as_ref().is_some_and(|s| s.max > 1)
            })
    }
    pub(crate) fn enemy_attack_payload_targets(
        &mut self,
        owner: Uid,
        input: Uid,
        mode: u8,
        combat: bool,
    ) -> Result<Vec<Uid>, String> {
        let plan = self
            .enemy_cast_receiver(owner, mode, combat)
            .and_then(|slot| {
                self.world.enemy[owner as usize].and_then(|e| {
                    self.level.enemies[e.template as usize]
                        .comp
                        .attack_slot_targets
                        .get(&slot.path)
                })
            })
            .cloned();
        let mut targets = if let Some(plan) = &plan {
            self.replacement_target_list(owner, input, &plan.targets)?
        } else {
            vec![input]
        };
        let mut accepted=Vec::new();
        for u in targets {
            if !self.world.alive[u as usize]||self.world.disappeared[u as usize]{continue;}
            if let Some(s)=plan.as_ref().and_then(|p|p.targets.selector.as_ref()) {
                if !self.selector_accepts_attack_input(owner,u,s)?{continue;}
            }
            accepted.push(u);
        }
        let mut targets=accepted;
        if let Some(s) = plan.as_ref().and_then(|p| p.targets.selector.as_ref()) {
            targets.truncate(s.max);
        }
        let mut seen = std::collections::BTreeSet::new();
        targets.retain(|u| seen.insert(*u));
        if plan.as_ref().is_some_and(|p| p.include_first) {
            if let Some(i) = targets.iter().position(|&u| u == input) {
                targets.remove(i);
                targets.insert(0, input);
            }
        }
        // DuoRangedAttack.DoCastOnTargets (f47410): after the base
        // cast, `_lastTargetDuoAttack && m_targetCount == 1` casts the cached
        // target once more (OnCastOnTarget counted it).
        if plan.as_ref().is_some_and(|p| p.duo_repeat_last) && targets.len() == 1 {
            targets.push(targets[0]);
        }
        Ok(targets)
    }
}
#[cfg(all(test, feature = "repo-tests"))]
#[path = "../../../ak_game/tests/support/text_enemy_attack_multitarget_mode_payload_hosts_runtime.rs"]
mod tests;

impl<S: Sink> Battle<S> {
    /// [STUB ModifyAttackMaxTileNum/ModifyEnemySkillMaxTarget] Overrides are
    /// owned by the real starting BuffUID. Latest active write wins if several
    /// authors overlap (text does not define ties), and never survives removal.
    pub(crate) fn attack_payload_set_cap(
        &mut self,
        owner: Uid,
        buff: Option<crate::buff::BuffUid>,
        cap: crate::enemy_attack_multitarget_mode_payload_hosts::Cap,
        count: usize,
        check_active: bool,
    ) -> Result<bool, String> {
        use crate::enemy_attack_multitarget_mode_payload_hosts::Cap;
        let id = buff.ok_or("target count modifier requires BuffUID")?;
        let enemy =
            self.world.enemy[owner as usize].ok_or("target count modifier requires enemy")?;
        let t = &self.level.enemies[enemy.template as usize];
        let exists=match &cap{
            Cap::Tiles(mode)=>t.comp.abilities.iter().any(|a|matches!(&a.kind,crate::component::CKind::CastingComponent{plan} if plan.tile.as_ref().is_some_and(|t|t.selector.reference.ends_with("#SmdeerTileSelector")))&&(*mode<0||a.mode==Some(*mode as u8))),
            Cap::Skill(key)=>{
                if !t.skills_raw.iter().any(|r|r["prefabKey"].as_str().is_some_and(|s|s.eq_ignore_ascii_case(key))){
                    if check_active{return Ok(false);}return Err(format!("target count skill {key} absent"));
                }
                t.skills.iter().any(|s|matches!(s,crate::enemy_skill::EnemySkillImpl::CastingBuff{plan} if plan.prefab_key.eq_ignore_ascii_case(key)&&plan.selector.is_some()))
            }
        };
        if !exists {
            return Err(format!("target count Host unavailable: {cap:?}"));
        }
        let caps = &mut self.enemy_casting_held.attack_mode_payloads.caps;
        caps.retain(|(u, b, c, _)| !(*u == owner && *b == id && *c == cap));
        caps.push((owner, id, cap, count));
        Ok(true)
    }
    pub(crate) fn attack_payload_cap(
        &mut self,
        owner: Uid,
        cap: &crate::enemy_attack_multitarget_mode_payload_hosts::Cap,
    ) -> Option<usize> {
        use crate::enemy_attack_multitarget_mode_payload_hosts::Cap;
        let buffs = &self.buffs;
        let world = &self.world;
        let caps = &mut self.enemy_casting_held.attack_mode_payloads.caps;
        caps.retain(|(u, id, _, _)| {
            world.alive.get(*u as usize) == Some(&true)
                && buffs
                    .insts
                    .get(*id as usize)
                    .is_some_and(|b| !b.finished && b.enabled)
        });
        caps.iter()
            .rev()
            .find(|(u, _, c, _)| {
                *u == owner
                    && match (c, cap) {
                        (Cap::Tiles(m), Cap::Tiles(w)) => *m < 0 || m == w,
                        (Cap::Skill(k), Cap::Skill(w)) => k.eq_ignore_ascii_case(w),
                        _ => false,
                    }
            })
            .map(|v| v.3)
    }
    pub(crate) fn attack_payload_skill_targets(
        &mut self,
        owner: Uid,
        plan: &crate::enemy_casting_buff::Plan,
        s: &crate::selector_runtime::SelectorSpec,
    ) -> Result<Vec<Uid>, String> {
        use crate::enemy_attack_multitarget_mode_payload_hosts::Cap;
        if let Some(max) = self.attack_payload_cap(owner, &Cap::Skill(plan.prefab_key.clone())) {
            let mut selector = s.clone();
            selector.max = max;
            self.find_selector_targets_rng(owner, owner, &selector, &[])
        } else {
            self.find_selector_targets_rng(owner, owner, s, &[])
        }
    }
    pub(crate) fn attack_payload_column_targets(
        &mut self,
        owner: Uid,
        plan: &crate::enemy_casting_tile::Plan,
    ) -> Result<Vec<crate::enemy_casting_tile::TileTarget>, String> {
        use crate::{
            enemy_attack_multitarget_mode_payload_hosts::Cap, enemy_casting_tile::TileTarget,
        };
        let ti = self.world.enemy[owner as usize]
            .ok_or("column owner missing")?
            .template as usize;
        let mode = self.world.comp[owner as usize]
            .as_ref()
            .ok_or("column mode missing")?
            .mode;
        let max = self
            .attack_payload_cap(owner, &Cap::Tiles(mode as i64))
            .unwrap_or(plan.selector.max);
        if max == 0 {
            return Ok(vec![]);
        }
        let key = (ti, plan.path.clone());
        let selector = if let Some(s) = self
            .enemy_casting_held
            .attack_mode_payloads
            .column_selectors
            .get(&key)
        {
            s.clone()
        } else {
            let t = &self.level.enemies[ti];
            let p = crate::enemy_casting_buff::with_fields(
                crate::prefab::get()
                    .enemy(&t.prefab)
                    .ok_or("column prefab missing")?,
                &t.prefab,
            )?;
            let (path, class) = plan
                .selector
                .reference
                .rsplit_once('#')
                .ok_or("column selector malformed")?;
            let s = p
                .at(path)
                .find(|c| c.class == class)
                .ok_or("column selector missing")?;
            let mut nested = crate::selector_runtime::compile_selector(&p, s, &|_| None)?;
            nested.max = usize::MAX;
            let nested = std::sync::Arc::new(nested);
            self.enemy_casting_held
                .attack_mode_payloads
                .column_selectors
                .insert(key, nested.clone());
            nested
        };
        let mut units = self.find_selector_targets_rng(owner, owner, &selector, &[])?;
        // [STUB SmdeerTileSelector] _alwaysRandomInTheEnd=1. Shuffle the real
        // candidates, then collapse columns; no invented position or entity.
        for i in (1..units.len()).rev() {
            let j = (self.rng.next_f64() * (i + 1) as f64) as usize;
            units.swap(i, j.min(i));
        }
        let mut out = Vec::<TileTarget>::new();
        for u in units {
            let cell = crate::world::World::cell_of(self.world.pos[u as usize]);
            if self.world.disappeared[u as usize]
                || self.level.tile(cell).is_none()
                || out.iter().any(|t| t.cell.col == cell.col)
            {
                continue;
            }
            out.push(TileTarget {
                cell,
                unit: Some(u),
            });
            if out.len() >= max {
                break;
            }
        }
        Ok(out)
    }
    /// [STUB SmdeerAttackHitBehaviour] Whole-column physical packets use
    /// ordinary tile impacts. Source tables supply speed/lifetime. Text leaves
    /// traversal order unspecified; use top-to-bottom within the chosen column.
    pub(crate) fn attack_payload_column_launch(
        &mut self,
        source: Uid,
        cell: crate::data::Cell,
        plan: std::sync::Arc<crate::enemy_casting_tile::Plan>,
        batch: u64,
        now: crate::fp::Fp,
        speed: crate::fp::Fp,
        life: crate::fp::Fp,
        child: &crate::enemy_casting_tile::Delivery,
    ) -> Result<(), String> {
        use crate::{
            data::Cell,
            enemy_casting_tile::{Delivery, TileShot},
            fp::Fp,
        };
        let Delivery::Impact {
            life: child_life,
            stop_source,
            ..
        } = child
        else {
            return Err("column impact child unavailable".into());
        };
        if speed <= Fp::ZERO {
            return Err("column speed invalid".into());
        }
        for row in 0..self.level.height {
            let at = now + Fp::from_int(row as i64).div(speed);
            if at > now + life {
                continue;
            }
            self.enemy_casting_tiles.shots.push(TileShot {
                extra:None,trace:None,
                atk: self.world.stats[source as usize].atk,
                batch,
                source,
                cell: Cell { row, col: cell.col },
                launched: now,
                arrives: at,
                expires: at + *child_life,
                stop_source: *stop_source,
                plan: plan.clone(),
                delivery: child.clone(),
            });
        }
        Ok(())
    }
}
