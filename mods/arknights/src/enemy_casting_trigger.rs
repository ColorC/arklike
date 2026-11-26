//! [STUB GroupTrigger / SelfSelectorInCertainCondition] Literal readiness
//! composes existing selectors; it never starts a separate ability or consumes
//! skill cooldown/SP. Group Search keeps the first child target for
//! AND, or the first successful child target for OR.
use crate::{battle::Battle, event::Sink, prefab::{Comp, EnemyPrefab}, world::Uid};
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone, Debug)]
pub(crate) enum Predicate {
    Buffs {keys:Vec<String>,all:bool,exclude:bool},
    Branch(crate::level_branch_trigger::Plan),
    Route {radius:crate::fp::Fp,min:usize},
    Group { component_index: usize, all: bool, children: Vec<Predicate> },
    Selector {
        component_index: usize,
        min: i64,
        selector: Option<Arc<crate::selector_runtime::SelectorSpec>>,
        require: Vec<String>,
        forbid: Vec<String>,
    },
}

pub(crate) fn compile(
    p: &EnemyPrefab,
    trigger: &Comp,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Predicate, String> {
    let index = p.comps.iter().position(|c| std::ptr::eq(c, trigger))
        .ok_or("casting trigger component identity missing")?;
    compile_at(p, index, bb, &mut Vec::new())
}

fn compile_at(
    p: &EnemyPrefab,
    index: usize,
    bb: &dyn Fn(&str) -> Option<f64>,
    ancestors: &mut Vec<usize>,
) -> Result<Predicate, String> {
    if ancestors.contains(&index) { return Err("casting trigger cycle".into()); }
    ancestors.push(index);
    let c = &p.comps[index];
    let result = match c.class.as_str() {
        "SelectorTriggerWithCertainCondition"=>{
            // [STUB SelectorTriggerWithCertainCondition] Gun may start while
            // its paired boss is alive OR its authored victory marker exists.
            if c.opt_i64("_checkHasSp")!=0||c.opt_i64("_checkNotAbnormalFlags")!=0||c.opt_i64("_checkContainBuffs")!=1{return Err("conditional selector independent condition unsupported".into())}
            let keys=c.opts["_buffKeys"].as_array().ok_or("conditional selector buff list missing")?.iter().map(|v|v.as_str().map(str::to_string).ok_or("conditional selector buff key invalid".into())).collect::<Result<Vec<_>,String>>()?;
            Ok(Predicate::Buffs{keys,all:c.opt_i64("_isAnd")!=0,exclude:c.opt_i64("_excludeBuffs")!=0})
        },
        "EntityOnRouteTrigger"=>{
            if c.opt_i64("_keepTarget")!=0{return Err("route trigger persistent target branch unsupported".into());}
            let radius=bb("range_radius").filter(|n|n.is_finite()&&*n>=0.).ok_or("route trigger range_radius missing")?;
            let min=c.opts.get("_minTargetNum").and_then(|v|v.as_u64()).ok_or("route trigger min count missing")? as usize;
            Ok(Predicate::Route{radius:crate::fp::Fp::from_data(radius),min})
        },
        "GroupTrigger" => {
            let all = match c.opt_i64("_checkType") {
                0 => false,
                1 => true,
                _ => return Err("GroupTrigger unknown check type".into()),
            };
            if c.opt_i64("_isOverrideSelector") != 0 || c.opt_i64("_useRealCheckTargetIn") != 0 {
                return Err("GroupTrigger override selector / CheckTargetIn branch requires its own Host".into());
            }
            let refs = c.opts.get("_triggers").and_then(|v| v.as_array())
                .ok_or("GroupTrigger child list missing")?;
            let mut occurrences = BTreeMap::<String, usize>::new();
            let mut children = Vec::new();
            for (child_ordinal, reference) in refs.iter().enumerate() {
                let reference = reference["$ref"].as_str().ok_or("GroupTrigger child reference missing")?;
                let (path, class) = reference.rsplit_once('#').ok_or("GroupTrigger child identity missing")?;
                let matches = p.comps.iter().enumerate().filter(|(_, c)| c.path == path && c.class == class)
                    .map(|(i, _)| i).collect::<Vec<_>>();
                let ordinal = occurrences.entry(reference.to_string()).or_default();
                // The source projection keeps path#class but loses Unity's
                // referenced path_id. 假设： repeated same-path references
                // consume the original component list in order (Misery's two
                // SelectorTriggers), rather than collapsing both to.find.
                let child = if let Some(indices)=c.opts.get("_resolvedTriggerIndices").and_then(|v|v.as_array()) {
                    let child=indices.get(child_ordinal).and_then(|v|v.as_u64()).ok_or("resolved trigger index missing")? as usize;
                    if !matches.contains(&child){return Err("resolved trigger identity mismatch".into());}
                    child
                } else if matches.len() == 1 { matches[0] } else {
                    *matches.get(*ordinal).ok_or("GroupTrigger child component ordinal missing")?
                };
                *ordinal += 1;
                children.push(compile_at(p, child, bb, ancestors)?);
            }
            if children.is_empty() { return Err("GroupTrigger empty child list".into()); }
            Ok(Predicate::Group { component_index: index, all, children })
        }
        "SelectorTrigger" | "RangedSelectorTrigger" => {
            // SelectorTrigger obtains its attached selector. For co-located
            // components the extraction lost GetComponent identity; preserve
            // the nearest preceding selector for each original trigger, and
            // fall back to the unique co-located selector if it follows it.
            let selectors = p.comps.iter().enumerate().filter(|(_, s)| s.path == c.path
                && (s.kind == "selector" || s.class == "SelfSelectorInCertainCondition"))
                .collect::<Vec<_>>();
            let (_, s) = selectors.iter().rev().find(|(i, _)| *i < index)
                .copied().or_else(|| selectors.first().copied())
                .ok_or("GroupTrigger child selector missing")?;
            let mut require = Vec::new();
            let mut forbid = Vec::new();
            let selector = if s.class == "SelfSelectorInCertainCondition" {
                // : NOT-CONTAINS checks every key; else CONTAINS
                // requires every key. All fixed group consumers disable the
                // independent HP/stack/distance checks.
                for key in ["_checkHpRatioCondition", "_checkBuffStackCount", "_checkDistToExit"] {
                    if s.opt_i64(key) != 0 { return Err(format!("self selector {key} branch not in the fixed casting trigger contract")); }
                }
                let keys = s.opts.get("_buffKeys").and_then(|v| v.as_array())
                    .ok_or("self selector buff key list missing")?.iter()
                    .map(|v| v.as_str().map(str::to_string).ok_or("self selector buff key invalid".to_string()))
                    .collect::<Result<Vec<_>, _>>()?;
                if s.opt_i64("_checkNotContainBuffs") != 0 { forbid = keys; }
                else if s.opt_i64("_checkContainBuffs") != 0 { require = keys; }
                None
            } else {
                let mut holder = c.clone();
                holder.opts.insert("_selector".into(), serde_json::json!({"$ref":format!("{}#{}", s.path, s.class)}));
                Some(Arc::new(crate::selector_runtime::compile_selector(p, &holder, bb)?))
            };
            let min = c.opts.get("_minTargetNum").and_then(|v| v.as_i64()).unwrap_or(1);
            Ok(Predicate::Selector { component_index: index, min, selector, require, forbid })
        }
        class => Err(format!("GroupTrigger child {class} not hosted")),
    };
    ancestors.pop();
    result
}

impl<S: Sink> Battle<S> {
    /// None: Search failed. Some(None): ready without an entity target.
    /// The fixed selectors are stateless; re-searching resets their previous
    /// result, preserving the authored _resetTriggers=1 without a second clock.
    pub(crate) fn enemy_casting_trigger_search(
        &mut self, owner: Uid, predicate: &Predicate,
    ) -> Result<Option<Option<Uid>>, String> {
        match predicate {
            Predicate::Buffs{keys,all,exclude}=>{
                let present=|key:&String|self.buffs.contains_enabled(owner,key,None);
                let valid=if *all{keys.iter().all(present)}else{keys.iter().any(present)};
                Ok((valid!=*exclude).then_some(None))
            },
            Predicate::Route{radius,min}=>{
                let targets=self.route_lifecycle_forward_targets(owner,*radius)?;
                Ok((targets.len()>=*min).then(||targets.first().copied()))
            },
            Predicate::Branch(p)=>p.search(crate::level_branch_trigger::Controller::Present(Some(&self.branch_runtime)),false).map(|ready|ready.then_some(None)),
            Predicate::Group { component_index: _, all, children } => {
                let mut first = None;
                for (i, child) in children.iter().enumerate() {
                    let result = self.enemy_casting_trigger_search(owner, child)?;
                    if *all {
                        let Some(target) = result else { return Ok(None); };
                        if i == 0 { first = target; }
                    } else if result.is_some() {
                        return Ok(result);
                    }
                }
                Ok(if *all { Some(first) } else { None })
            }
            Predicate::Selector { component_index: _, min, selector, require, forbid } => {
                if !self.world.alive.get(owner as usize).copied().unwrap_or(false)
                    || require.iter().any(|k| !self.buffs.contains_enabled(owner, k, None))
                    || forbid.iter().any(|k| self.buffs.contains_enabled(owner, k, None)) {
                    return Ok(None);
                }
                let targets = match selector {
                    Some(s) => self.find_selector_targets_rng(owner, owner, s, &[])?,
                    None => vec![owner],
                };
                Ok(((targets.len() as i64) >= *min).then(|| targets.first().copied()))
            }
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{buff::{BuffSpec, SourceKind}, event::NullSink, fp::Fp};

    #[test]
    // TEXT enemy_1429_lrwzrd Laser "保有魂灵涡流时，会消耗所有魂灵涡流对目标及其一条直线上的所有我方单位造成持续法术伤害"
    fn real_group_requires_both_soul_and_cross_target_before_ordinary_skill_cast() {
        let data = crate::c10e_tests::data().unwrap();
        let mut b = Battle::new(data, &crate::c13_tests::basic(), NullSink, false).unwrap();
        for _ in 0..900 { b.tick(); if !b.live_enemies.is_empty() { break; } }
        let owner = b.live_enemies[0];
        let target = b.live_ops[0];
        let t = b.world.enemy[owner as usize].unwrap().template as usize;
        b.world.pos[owner as usize] = (Fp::ONE, Fp::ONE);
        for &op in &b.live_ops { b.world.pos[op as usize] = (Fp::from_int(3), Fp::from_int(2)); }
        b.level.enemies[t].prefab = "enemy_1429_lrwzrd".into();
        // Original enemy_database Laser blackboard, not fitted parameters.
        let row = serde_json::json!({"prefabKey":"Laser","cooldown":15.0,"initCooldown":0.0,"spCost":0,
            "blackboard":[{"key":"atk_ladder","value":0.25},{"key":"atk_scale","value":0.4},{"key":"atk_step","value":0.4}]});
        b.level.enemies[t].skills_raw = vec![row.clone()];
        let object = crate::enemy_skill_objects::catalog().enemies["enemy_1429_lrwzrd"].iter()
            .find(|o| o.skill_key == "Laser").unwrap();
        let plan = crate::enemy_casting_buff::compile_skill(&b.level.enemies[t], &row, object).unwrap();
        assert!(plan.auto);
        let predicate = plan.predicate.as_ref().unwrap().clone();
        let Predicate::Group { component_index, all, children } = predicate.as_ref() else { panic!("original group"); };
        assert_eq!(*component_index, 12);
        assert!(*all);
        assert_eq!(children.len(), 2);
        assert!(matches!(children[0], Predicate::Selector { component_index: 13, .. }));
        assert!(matches!(children[1], Predicate::Selector { component_index: 17, .. }));
        b.level.enemies[t].skills = vec![crate::enemy_skill::EnemySkillImpl::CastingBuff { plan: Arc::new(plan) }];
        b.world.enemy_skill_cd[owner as usize] = vec![(Fp::ZERO, 0)];
        b.enemy_casting_tick(owner);
        assert_eq!(b.world.enemy_skill_cd[owner as usize][0].1, 0);
        let spec = b.buffs.register(BuffSpec::simple("enemy_lrwzrd[soulBuff]", SourceKind::EnemyTalent, None, vec![]));
        let soul = b.add_buff(spec, owner, Some(owner)).unwrap();
        b.enemy_casting_tick(owner);
        assert_eq!(b.world.enemy_skill_cd[owner as usize][0].1, 0, "soul alone cannot pass the other AND child");
        b.world.pos[target as usize] = (Fp::from_int(3), Fp::ONE);
        assert_eq!(b.enemy_casting_trigger_search(owner, &predicate).unwrap(), Some(Some(target)));
        b.enemy_casting_tick(owner);
        assert_eq!(b.world.enemy_skill_cd[owner as usize][0].1, 1);
        assert_eq!(b.enemy_casting_held.casts[&(owner, 0)].target, Some(target));
        assert!(b.buffs.insts[soul as usize].finished, "ordinary beam start consumes the actual soul buff");
        b.interrupt_cast(owner);
        assert!(b.enemy_casting_held.casts.is_empty());
    }
}
