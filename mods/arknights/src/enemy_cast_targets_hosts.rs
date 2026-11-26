//! [STUB BuffToCastTargets] Cast-local target ownership. The warning mark,
//! damage and attached summon all consume the same selected target set.
use crate::{battle::Battle, component::CBuff, enemy_casting_buff::Plan, event::Sink, prefab::Comp, world::Uid};

/// [STUB ThreePartChannelingAnimation] A warning-and-shot cast can fire in
/// its loop clip. Preserve that real OnAttack instead of requiring the end
/// animation to contain one. The written shot count remains the ability's.
pub(crate) fn timing(p: &crate::prefab::EnemyPrefab, path: &str, duration: crate::fp::Fp)
    -> Result<Option<(crate::fp::Fp, Option<crate::fp::Fp>)>, String> {
    use crate::fp::Fp;
    let Some(animation) = p.at(path).find(|c| c.class == "ThreePartChannelingAnimation") else { return Ok(None); };
    let Some(ability) = p.at(path).find(|c| c.kind == "ability") else { return Ok(None); };
    if ability.opt_i64("_timeMode") != 3 || ability.opt_i64("_waitForAttackEvent") == 0 { return Ok(None); }
    let prefab = path.split('/').next().ok_or("cast-target animation owner missing")?;
    let bundle = animation.opts.get("_default").ok_or("cast-target animation bundle missing")?;
    let clip = |field: &str| -> Result<(Fp, Option<Fp>), String> {
        let key = bundle[field].as_str().ok_or("cast-target clip key missing")?;
        if key.is_empty() { return Ok((Fp::ZERO, None)); }
        crate::enemy_casting_buff::animation(prefab, key).ok_or_else(|| format!("cast-target clip {key} missing"))
    };
    let (begin, begin_hit) = clip("beginAnim")?;
    let (_, loop_hit) = clip("loopAnim")?;
    let (end, end_hit) = clip("endAnim")?;
    let hit = begin_hit.or_else(|| loop_hit.map(|at| begin + at))
        .or_else(|| end_hit.map(|at| (duration - end).max(begin) + at))
        .ok_or("cast-target channel has no actual attack event")?;
    if hit > duration { return Err("cast-target attack event falls outside the authored duration".into()); }
    Ok(Some((duration, Some(hit))))
}

#[derive(Clone, Debug)]
pub(crate) struct Behaviour {
    pub buffs: Vec<CBuff>,
    pub max: usize,
    pub clear_interrupt: bool,
}
#[derive(Clone, Debug, Default)]
pub(crate) struct State {
    pub targets: std::collections::BTreeMap<(Uid, String), Vec<Uid>>,
    pub held: std::collections::BTreeMap<(Uid, String), Vec<(u32, bool)>>,
}
pub(crate) fn compile(c: &Comp, bb: &dyn Fn(&str) -> Option<f64>) -> Result<Behaviour, String> {
    if c.opt_i64("_extraCondition") != 0 {
        return Err("BuffToCastTargets extra condition unsupported".into());
    }
    if c.opt_i64("_clearBuffWhenChangeTarget") != 1 {
        return Err("BuffToCastTargets retained target Buff branch is not hosted".into());
    }
    // The ability selector already orders this exact pool. A zero post-filter
    // or the same ordinary nearest/taunt priority preserves that order.
    if !matches!(c.opt_i64("_postFilter"), 0 | 4) {
        return Err("BuffToCastTargets independent post-filter unsupported".into());
    }
    let max = if c.opt_i64("_limitTargetNum") != 0 {
        usize::try_from(c.opt_i64("_maxNum")).map_err(|_| "BuffToCastTargets invalid limit")?
    } else { usize::MAX };
    let buffs = c.buffs.get("_buffs").ok_or("BuffToCastTargets buffs missing")?.iter()
        .map(|b| crate::enemy_casting_buff::bind_literal(b, bb, true, true))
        .filter_map(Result::transpose).collect::<Result<Vec<_>, _>>()?;
    Ok(Behaviour { buffs, max, clear_interrupt: c.opt_i64("_alsoClearBuffWhenCastInterrupted") != 0 })
}
impl<S: Sink> Battle<S> {
    pub(crate) fn cast_targets_prune(&mut self, owner: Uid) {
        if self.enemy_casting_held.cast_targets.held.is_empty() { return; }
        let keys = self.enemy_casting_held.cast_targets.held.keys().filter(|(u, _)| *u == owner).cloned().collect::<Vec<_>>();
        for key in keys {
            let ids = self.enemy_casting_held.cast_targets.held.remove(&key).unwrap_or_default();
            let mut keep = Vec::new();
            for (id, policy) in ids {
                let target = self.buffs.insts[id as usize].owner as usize;
                if !self.world.alive[target] || self.world.disappeared[target] {
                    self.remove_buff(id, "cast_target_invalid");
                } else { keep.push((id, policy)); }
            }
            self.enemy_casting_held.cast_targets.held.insert(key.clone(), keep);
            if let Some(targets) = self.enemy_casting_held.cast_targets.targets.get_mut(&key) {
                targets.retain(|&target| self.world.alive[target as usize] && !self.world.disappeared[target as usize]);
            }
        }
    }
    pub(crate) fn cast_targets_start(&mut self, owner: Uid, plan: &Plan, targets: &[Uid]) -> Result<(), String> {
        if plan.target_behaviours.is_empty() { return Ok(()); }
        self.cast_targets_end(owner, plan, false);
        let key = (owner, plan.path.clone());
        self.enemy_casting_held.cast_targets.targets.insert(key.clone(), targets.to_vec());
        let mut held = Vec::new();
        for (index, behaviour) in plan.target_behaviours.iter().enumerate() {
            let specs = self.casting_specs(owner, &plan.path, usize::MAX / 2 + index, &behaviour.buffs);
            for &target in targets.iter().take(behaviour.max) {
                if !self.world.alive[target as usize] || self.world.disappeared[target as usize] { continue; }
                for &spec in &specs {
                    let epoch = self.node_refusal_epoch;
                    if let Some(id) = self.add_buff(spec, target, Some(owner)) { held.push((id, behaviour.clear_interrupt)); }
                    if self.node_refusal_epoch != epoch {
                        for (id, _) in held { self.remove_buff(id, "cast_target_start_refused"); }
                        self.enemy_casting_held.cast_targets.targets.remove(&key);
                        return Err(format!("{} BuffToCastTargets attachment refused", plan.path));
                    }
                }
            }
        }
        self.enemy_casting_held.cast_targets.held.insert(key, held);
        Ok(())
    }
    pub(crate) fn cast_targets_end(&mut self, owner: Uid, plan: &Plan, interrupt: bool) {
        if plan.target_behaviours.is_empty() { return; }
        let key = (owner, plan.path.clone());
        self.enemy_casting_held.cast_targets.targets.remove(&key);
        if let Some(ids) = self.enemy_casting_held.cast_targets.held.remove(&key) {
            for (id, clear_interrupt) in ids {
                if !interrupt || clear_interrupt { self.remove_buff(id, "cast_target_end"); }
            }
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
#[path = "../../ak_game/tests/support/text_enemy_global_unique_cast_targets.rs"]
mod tests;
