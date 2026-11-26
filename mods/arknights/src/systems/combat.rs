//! Target selection and the normal-attack cycle (backends
//! `TargetOperatorDefault`, `TargetFlyFirst`, `TargetEnemyDefault`,
//! `AttackCycle`, `AttackHitTiming`, `SpRecovery`).

use crate::battle::Battle;
use crate::event::{Kind, Payload, Sink};
use crate::fp::Fp;
use crate::route::{self, Step};
use crate::attributes::Attr;
use crate::buff::{AttackMod, Effect, ABN_FROZEN, ABN_STUNNED};
use crate::world::{OpCast, OpHit, Selector, Uid, World};

/// C13 operator `Character.States` numbers (P2 4.1, ConstructStateMachine
/// ).
pub(crate) const OP_IDLE: u8 = 1;
pub(crate) const OP_ATTACK: u8 = 2;
pub(crate) const OP_COMBAT: u8 = 3;
/// C20 (`1`): SKILL 4 (`Character.States.SkillState`).
pub(crate) const OP_SKILL: u8 = 4;
pub(crate) const OP_STUN: u8 = 5;
/// C15 (`1`): BORN 7 (`Character.States.BornState`).
pub(crate) const OP_BORN: u8 = 7;

impl<S: Sink> Battle<S> {
    /// C9 (backend `AttackHitTiming`): the projectile of `uid`'s normal
    /// attack -- RangedAttack `_projectileKey` (operator prefab) / the enemy
    /// prefab attack's projectile, with a movement `_speed` > 0. Damage then
    /// settles when the projectile reaches (RangedAttack.CreateProjectile +
    /// NewDamageNode, systems/projectile.rs); None -> settled at once.
    pub(crate) fn attack_projectile(&mut self, uid: Uid) -> Result<Option<std::sync::Arc<crate::nodes::ProjSpec>>,String> {
        if let Some(spec) = self.mode_buff_projectile(uid) { return Ok(Some(spec)); }
        {}
        //  L47-66: the shared combat getter can fail; None must
        // continue to mean a known absent projectile, not an unknown slot.
        let split=if self.world.op[uid as usize].as_ref().is_some_and(|o|self.ops[o.template as usize].melee && self.ops[o.template as usize].combat_split.is_some()) {
            self.op_split_combat(uid)?
        } else {false};
        let result=(|| {
        let p = crate::prefab::get();
        let u = uid as usize;
        // Review round 3: the projectile's hit plan (projectile_hits.rs),
        // cached per (key, operator template / enemy template).
        let (key, owner): (&'static str, Result<usize, usize>) = if self.enemy_host(uid) {
                let e = self.world.enemy[u]?;
                let a = p.enemy(&self.level.enemies[e.template as usize].prefab)?.attack.as_ref()?;
                if a.class != "RangedAttack" { return None; }
                (a.projectile.as_deref()?, Err(e.template as usize))
            } else {
                let o = self.world.op[u].as_ref()?;
                // C10-O lord split: the ranged `_attack` while not blocking.
                if self.ops[o.template as usize].melee && (self.ops[o.template as usize].combat_split.is_none() || split) {
                    return None;
                }
                // A current `_attack` of class MeleeAttack creates no
                // projectile (CreateProjectile is RangedAttack f699c0 and its
                // subclasses only); `op_projectile` may be another mode's.
                if !split && self.character_attack_mode(uid).ok().and_then(|m| m.slot("_attack").ok().flatten()).is_some_and(|s| s.class == "MeleeAttack") {
                    return None;
                }
                let id = &self.ops[o.template as usize].char_id;
                // P3 D12: a RangedHeal projectile only where its movement is
                // ported (projectile_motion.rs); others still heal at the strike.
                // P3 mystic: MultiChargeRangedAttack is a RangedAttack
                // (CreateProjectile f5f500 -> RangedAttack's); prefab
                // `op_projectile` lists the exact RangedAttack class only.
                let mystic = self.mystic_slot(uid).and_then(|(s, _)| s.projectile_key.as_deref());
                let key = match p.op_projectile.get(id) {
                    Some(k) => k.as_str(),
                    None if mystic.is_some() => mystic?,
                    None => crate::projectile_motion::operator_ranged_heal(id)
                        .filter(|k| crate::projectile_motion::spec(k).is_ok_and(|s| crate::projectile_motion::Flight::launch(&s, [0.0; 3], [1.0, 0.0, 0.0]).is_some()))?,
                };
                (key, Ok(o.template as usize))
        };
        let cache = match owner { Ok(t) => format!("{key}#op{t}"), Err(t) => format!("{key}#enemy{t}") };
        if let Some(s) = self.proj_specs.get(&cache) {
            return s.clone();
        }
        let hits = match owner {
            Ok(t) => self.ops[t].attack_hits.clone().filter(|h| h.key == key),
            Err(t) if self.level.enemies[t].comp.attack_cross_splash => None,
            Err(t) if crate::projectile_hits::has_hits(key) => match crate::projectile_hits::enemy(key, &self.level.enemies[t].talent_bb) {
                Ok(h) => h,
                Err(e) => {
                    self.refuse(crate::backend::Mech::SplashOrMultiTarget, format!("{}: normal attack {e}; the trace target alone is hit", self.level.enemies[t].key));
                    None
                }
            },
            Err(_) => None,
        };
        // A stationary timed projectile (no movement, hits its trace target at
        // the end of its lifetime) flies with speed 0 (systems/projectile.rs).
        let speed = p.projectiles.get(key).and_then(|x| x.speed).filter(|v| *v > 0.0)
            .or_else(|| crate::projectile_motion::stationary_life(key).map(|_| 0.0));
        let spec = speed.map(|v| std::sync::Arc::new(crate::nodes::ProjSpec { key: key.to_string(), speed: Fp::from_data(v), area: None, actions: Vec::new(), reached_actions: Vec::new(), hits }));
        self.proj_specs.insert(cache, spec.clone());
        spec
        })();
        Ok(result)
    }

    /// Remaining route distance of an enemy (for "closest to exit").
    pub(crate) fn remaining_distance(&self, uid: Uid) -> Fp {
        let u = uid as usize;
        let Some(mv) = self.world.mover[u] else { return Fp::ZERO };
        let plan = self.plans[mv.plan as usize].as_ref().expect("plan");
        {
            if let Some(d)=plan.native_remaining_distance_for(mv.step as usize,self.world.pos[u],self.world.native_cursor[u].as_ref()) {return d;}
        }
        for s in &plan.steps[(mv.step as usize).min(plan.steps.len())..] {
            if let Step::MoveTo { x, y, remain_after, .. } = *s {
                return route::distance(self.world.pos[u], (x, y)) + remain_after;
            }
        }
        Fp::ZERO
    }

    /// C10 (backend `TargetFree`): the abnormal bits that drop an enemy
    /// from `op`'s normal-attack selection -- (own blocked list, range
    /// candidates). TargetSelector.ValidateTarget / TargetOptions.VerifyTarget
    /// (rule-spec): not `_ignoreTargetFree` -> a range candidate that
    /// isTargetFree (Entity.isTargetFreeWithImmuneFlag, rule-spec:
    /// flags 2 / 5 / 9) fails; BlockedBaseSelector._ValidateWithTargetFree:
    /// a blocked entry fails only when isInvincible. `_ignoreTargetFree`
    /// with `_onlyIgnoreSomeOfTargetFreeCase`: IsStillTargetFreeWithImmuneFlag
    /// (`_abnormalFlag` treated as unset) for both; without it, nothing.
    /// The Default-mode selector (`prefab::op_ignore_target_free`).
    pub(crate) fn op_target_free_masks(&self, op: Uid) -> (u32, u32) {
        use crate::buff::{abn_from_native, ABN_INVINCIBLE, ABN_TARGET_FREE_SET};
        let o = self.world.op[op as usize].as_ref().expect("operator comp");
        match crate::prefab::get().op_ignore_target_free.get(&self.ops[o.template as usize].char_id) {
            None => (ABN_INVINCIBLE, ABN_TARGET_FREE_SET),
            Some(-1) => (0, 0),
            Some(&f) => {
                let m = ABN_TARGET_FREE_SET & !abn_from_native(f).unwrap_or(0);
                (m, m)
            }
        }
    }

    /// C11 (backend `TargetFree`): the same masks for an enemy's normal
    /// attack -- (blocker, range candidates). The enemy side runs the same
    /// TargetSelector.ValidateTarget / BlockedBaseSelector rules 假设：
    ///; the
    /// selectors' `_ignoreTargetFree` come from
    /// `prefab::enemy_ignore_target_free`.
    pub fn enemy_target_free_masks(&self, enemy: Uid) -> (u32, u32) {
        use crate::buff::{abn_from_native, ABN_CAMOUFLAGE, ABN_INVINCIBLE, ABN_TARGET_FREE_SET};
        let Some(e) = self.world.enemy[enemy as usize] else { return (ABN_INVINCIBLE, ABN_TARGET_FREE_SET) };
        match crate::prefab::get().enemy_ignore_target_free.get(&self.level.enemies[e.template as usize].prefab) {
            None => (ABN_INVINCIBLE, ABN_TARGET_FREE_SET | ABN_CAMOUFLAGE),
            Some(-1) => (0, 0),
            Some(&f) => {
                let m = ABN_TARGET_FREE_SET & !abn_from_native(f).unwrap_or(0);
                (m, m | ABN_CAMOUFLAGE)
            }
        }
    }

    /// Review round 3b: the motion mask of the operator's current mode's
    /// normal-attack selector (`OperatorTemplate.attack_motion`; the
    /// selected skill's switch-into mode while it is the current mode, as
    /// `op_has_combat`). None: not filtered 假设：.
    pub(crate) fn op_attack_motion(&self, op: Uid) -> Option<i64> {
        if self.summon_trait(op).is_some_and(|p|p.kind==crate::trait_summon::Kind::Skybreaker){return Some(if self.skill_state(op).is_some_and(|s|s.active.is_some()){3}else{2});}

        {}
        let u = op as usize;
        let o = self.world.op[u].as_ref()?;
        let t = &self.ops[o.template as usize];
        let in_mode = t.skill_switch.as_ref().is_some_and(|(m, _)| self.world.comp[u].as_ref().is_some_and(|c| c.mode == *m));
        if in_mode { t.attack_motion.1 } else { t.attack_motion.0 }
    }

    /// Review round 3b 假设：: a range candidate of the operator
    /// normal attack passes the selector's TargetOptions motion mask the
    /// way BattleUtil.VerifyTarget L40-52 reads it (A-6002:
        /// the `Enemy.flying` bit), the check `TargetValidator` /
    /// selector_runtime.rs already apply to the same AdvancedSelector
    /// fields. E.g. char_1035_wisdel's Default AdvancedSelector
    /// `_targetMotion` 1: an aerial enemy is no target (its projectile hit
    /// behaviours are ground-only too and never hit the trace target by
    /// themselves).
    fn attack_motion_passes(&self, target: Uid, mask: Option<i64>) -> bool {
        let Some(m) = mask else { return true };
        let bit = {
            1i64 << (self.changeable_motion_mode(target) & 0x1f)
        };
        m & bit != 0
    }

    /// Operator normal-attack target (backends `TargetOperatorDefault`,
    /// `TargetHatredDes`, `TargetFlyFirst`). Returns
    /// (target, candidates, distToExit, from_own_blocked_list).
    fn attack_side_candidates(&self, owner: Uid) -> Vec<Uid> {
        {}
        // UnitManager side lists include enemy-side Characters/Traps;
        // Scheduler managed Enemy lists deliberately do not.
        (0..self.world.len() as Uid).filter(|&e| {
            let u=e as usize;
            self.world.alive[u] && !self.world.disappeared[u]
                && (self.target_side_matches(owner, e, 2) || self.ak_turret_targetable(owner,e))
                && self.world.unit_meta[u].category & 1 != 0 && self.small_b_target_allowed(owner,e)
        }).collect()
    }

    pub(crate) fn select_operator_target(&self, op: Uid) -> Option<(Uid, u32, Fp, bool)> {
        let mut picked=(||{
        if let Some(t)=self.runtime_module_preferred_target(op){return Some((t,1,self.remaining_distance(t),self.world.blocked_by[t as usize]==Some(op)));}
        if let Some(t)=self.small_b_sleep_target(op){return Some((t,1,self.remaining_distance(t),false));}
        if let Some(t)=self.global_relay_target(op){return Some((t,1,self.remaining_distance(t),false));}
        if let Some(t)=self.global_sleep_target(op){return Some((t,1,self.remaining_distance(t),false));}
        if let Some(t)=self.ability_group_sleep_targets(op).first().copied(){return Some((t,1,self.remaining_distance(t),self.world.blocked_by[t as usize]==Some(op)));}
        let o = op as usize;
        let comp = self.world.op[o].as_ref().expect("operator comp");
        let (free_blocked, free_range) = self.op_target_free_masks(op);
        let prior = self.ops[comp.template as usize].default_prior_abnormal.filter(|_| comp.selector == Selector::BlockedOrAdvanced);
        // C34 BlockedAndAdvancedSelectorWithRestPostSort: every valid
        // blocked entry in block order, post-sorted when more than one.
        if let Some(flag) = prior {
            let mut mine: Vec<(u32, Uid)> = self.live_enemies.iter().copied().filter(|&e| self.world.blocked_by[e as usize] == Some(op) && self.small_b_target_allowed(op,e) && self.world.abnormal[e as usize] & free_blocked == 0 && self.env_target_allowed(op,e)).map(|e| (self.world.block_seq[e as usize], e)).collect();
            mine.sort();
            let mut mine: Vec<Uid> = mine.into_iter().map(|x| x.1).collect();
            if mine.len() > 1 {
                self.rest_post_sort(&mut mine, flag);
            }
            if let Some(&e) = mine.first() {
                return Some((e, 1, self.remaining_distance(e), true));
            }
        }
        // BlockedOrAdvancedSelector: the owner's own blocked list first, in
        // block order (each entry validated alive).
        if comp.selector == Selector::BlockedOrAdvanced && prior.is_none() {
            let mut best: Option<(u32, Uid)> = None;
            for &e in &self.live_enemies {
                if self.world.blocked_by[e as usize] == Some(op) && self.small_b_target_allowed(op,e) && self.world.abnormal[e as usize] & free_blocked == 0 && self.env_target_allowed(op,e) {
                    let seq = self.world.block_seq[e as usize];
                    if best.map(|(s, _)| seq < s).unwrap_or(true) {
                        best = Some((seq, e));
                    }
                }
            }
            if let Some((_, e)) = best {
                return Some((e, 1, self.remaining_distance(e), true));
            }
        }
        // Range candidates ordered by FilterUtil._Filter_HatredDes:
        // hatred = tauntLevel x C - distToExit, C legacy (taunt primary).
        // FLY_FIRST is a stable preference. The weight order is
        // WeightedTarget<__Canon>.CompareTo: weights quantized
        // by the HATRED gap (FilterUtil.Filter types 4/6/7 ->
        // HATRED_WEIGHT_SMALL_ENOUGH_GAP 0.1,.cctor ) and a tie
        // goes to Entity.CompareTo (lower instance uid); no
        // distance tie-break.
        let gap = crate::selector_source::weight_gap(4);
        let w = self.level.width;
        let motion = self.op_attack_motion(op);
        if self.trait_combat_plan(op).is_some_and(|p|matches!(p.kind,crate::trait_combat::Kind::LowestDef|crate::trait_combat::Kind::Heaviest)) {
            return self.select_operator_targets(op,1).first().copied().map(|t|(t,1,self.remaining_distance(t),false));
        }
        let ranged_first = self.ammo_ranged_weapon_first(op);
        let mut best: Option<(((bool,Fp),bool, bool), crate::selector_source::WeightedTarget, Fp)> = None;
        let mut all: Vec<(((bool,Fp),bool, bool), crate::selector_source::WeightedTarget)> = Vec::new();
        let mut candidates = 0u32;
        for e in self.attack_side_candidates(op) {
            if !self.env_target_allowed(op,e){continue;}
            let eu = e as usize;
            if !self.active_field_can_affect(Some(op),e){continue;}
            let c = World::cell_of(self.world.pos[eu]);
            let ordinary_range=match self.world.enemy[eu] {
                Some(enemy)=>self.level.enemies[enemy.template as usize].root_geometry.as_ref()
                    .expect("enemy spawn validates source Collider2D geometry")
                    .overlaps_cells(self.world.pos[eu],comp.range_bits.cells()),
                // Character/Token side-changing target Hosts retain their own
                // existing point contract; this migration covers Enemy bodies.
                None=>{
                    if c.row < 0 || c.col < 0 || c.row >= self.level.height || c.col >= w {continue;}
                    let bit=(c.row*w+c.col)as usize;
                    comp.range_bits[bit/64]&(1u64<<(bit%64))!=0
                },
            };
            let in_range = self.trait_summon_extended_range(op,e) || self.aura_extended_range(op,e) || self.passive_token_range(op,e) || self.next_attack_extra_range_contains(op,c).or_else(||self.instant_special_range_contains(op, c)).unwrap_or(ordinary_range);
            if !self.trait_summon_target(op,e) || !in_range || (self.world.abnormal[eu] & free_range != 0 && !(self.small_b_can_sleep(op)&&self.world.abnormal[eu]&crate::buff::ABN_SLEEP!=0)) || !self.attack_motion_passes(e, motion) {
                continue;
            }
            candidates += 1;
            let fly = (comp.selector == Selector::SecondaryFilterAdvancedFlyFirst || self.ammo_flying_first(op)) && self.changeable_motion_mode(e)==1;
            let d = self.remaining_distance(e);
            let weight = { -self.native_hatred(e) };
            let ranged = self.world.enemy[eu].is_some_and(|enemy| enemy.apply_way == 2);
            let key = (self.passive_talent_preference(op,e),ranged_first && !ranged, !fly);
            let wt = crate::selector_source::WeightedTarget { weight, prior_weight: Fp::ZERO, target: e };
            if prior.is_some() {
                all.push((key, wt));
            }
            if best.as_ref().map(|b| key.cmp(&b.0).then_with(|| crate::selector_source::weighted_compare(&wt, &b.1, gap, 1_000_000)) == std::cmp::Ordering::Less).unwrap_or(true) {
                best = Some((key, wt, d));
            }
        }
        if let Some(flag) = prior {
            // The base range result through the same OnPostFilter.
            all.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| crate::selector_source::weighted_compare(&a.1, &b.1, gap, 1_000_000)));
            let mut ts: Vec<Uid> = all.into_iter().map(|x| x.1.target).collect();
            crate::selector_rest_post_sort::prior_sort(&mut ts, &|u| self.world.abnormal[u as usize] & flag != 0);
            return ts.first().map(|&t| (t, candidates, self.remaining_distance(t), false));
        }
        best.map(|(_, w, d)| (w.target, candidates, d, false))

        })();
        if self.act41_query_failed(){return None;}
        picked.filter(|entry|self.env_target_allowed(op,entry.0))
    }

    /// Whether unit `t` is inside operator `op`'s own attack range boxes
    /// (AutoLoadBoxRange): an enemy's source Collider2D overlapping a range
    /// cell, another unit's cell in the range.
    pub(crate) fn op_ordinary_range_contains(&self, op: Uid, t: Uid) -> bool {
        let Some(comp) = self.world.op[op as usize].as_ref() else { return false };
        let tu = t as usize;
        match self.world.enemy[tu] {
            Some(enemy)=>self.level.enemies[enemy.template as usize].root_geometry.as_ref()
                .expect("enemy spawn validates source Collider2D geometry")
                .overlaps_cells(self.world.pos[tu],comp.range_bits.cells()),
            // Character/Token side-changing target Hosts retain their own
            // existing point contract; this migration covers Enemy bodies.
            None=>{
                let c = World::cell_of(self.world.pos[tu]);
                let w = self.level.width;
                if c.row < 0 || c.col < 0 || c.row >= self.level.height || c.col >= w {return false;}
                let bit=(c.row*w+c.col)as usize;
                comp.range_bits[bit/64]&(1u64<<(bit%64))!=0
            },
        }
    }

    /// Up to `n` targets for a multi-target attack: the owner's own blocked
    /// list first (block order, BlockedOrAdvanced only), then range
    /// candidates in the selector order; 假设： concatenation, no
    /// duplicates, cut at `n`.
    pub(crate) fn select_operator_targets(&self, op: Uid, n: usize) -> Vec<Uid> {
        let mut picked=(||{
        let o = op as usize;
        let comp = self.world.op[o].as_ref().expect("operator comp");
        let mut out: Vec<Uid> = self.ability_group_sleep_targets(op);
        if out.len()>=n{out.truncate(n);return out;}
        let (free_blocked, free_range) = self.op_target_free_masks(op);
        let prior = self.ops[comp.template as usize].default_prior_abnormal.filter(|_| comp.selector == Selector::BlockedOrAdvanced);
        if comp.selector == Selector::BlockedOrAdvanced {
            let mut mine: Vec<(u32, Uid)> = self.live_enemies.iter().copied().filter(|&e| self.world.blocked_by[e as usize] == Some(op) && self.small_b_target_allowed(op,e) && self.world.abnormal[e as usize] & free_blocked == 0 && self.env_target_allowed(op,e)).map(|e| (self.world.block_seq[e as usize], e)).collect();
            mine.sort();
            let mut mine: Vec<Uid> = mine.into_iter().map(|x| x.1).collect();
            if let Some(flag) = prior.filter(|_| mine.len() > 1) {
                self.rest_post_sort(&mut mine, flag);
                mine.truncate(n);
            }
            for t in mine{if !out.contains(&t){out.push(t);}}
        }
        let w = self.level.width;
        let motion = self.op_attack_motion(op);
        // Same WeightedTarget order as select_operator_target.
        let gap = crate::selector_source::weight_gap(4);
        let mut cand: Vec<(bool, crate::selector_source::WeightedTarget)> = Vec::new();
        for e in self.attack_side_candidates(op) {
            if !self.env_target_allowed(op,e){continue;}
            let eu = e as usize;
            if prior.is_none() && out.contains(&e) {
                continue;
            }
            let c = World::cell_of(self.world.pos[eu]);
            let ordinary_range=match self.world.enemy[eu] {
                Some(enemy)=>self.level.enemies[enemy.template as usize].root_geometry.as_ref()
                    .expect("enemy spawn validates source Collider2D geometry")
                    .overlaps_cells(self.world.pos[eu],comp.range_bits.cells()),
                // Character/Token side-changing target Hosts retain their own
                // existing point contract; this migration covers Enemy bodies.
                None=>{
                    if c.row < 0 || c.col < 0 || c.row >= self.level.height || c.col >= w {continue;}
                    let bit=(c.row*w+c.col)as usize;
                    comp.range_bits[bit/64]&(1u64<<(bit%64))!=0
                },
            };
            let in_range = self.trait_summon_extended_range(op,e) || self.aura_extended_range(op,e) || self.passive_token_range(op,e) || self.next_attack_extra_range_contains(op,c).or_else(||self.instant_special_range_contains(op, c)).unwrap_or(ordinary_range);
            if !self.trait_summon_target(op,e) || !in_range || (self.world.abnormal[eu] & free_range != 0 && !(self.small_b_can_sleep(op)&&self.world.abnormal[eu]&crate::buff::ABN_SLEEP!=0)) || !self.attack_motion_passes(e, motion) {
                continue;
            }
            let fly = comp.selector == Selector::SecondaryFilterAdvancedFlyFirst && self.changeable_motion_mode(e)==1;
            let weight = { -self.native_hatred(e) };
            cand.push((!fly, crate::selector_source::WeightedTarget { weight, prior_weight: Fp::ZERO, target: e }));
        }
        cand.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| crate::selector_source::weighted_compare(&a.1, &b.1, gap, 1_000_000)));
        if let Some(flag) = prior {
            // C34: the base range result, post-sorted and cut, appended
            // while short. 假设：an entry already taken from the blocked
            // list is not added twice.
            let mut ts: Vec<Uid> = cand.into_iter().map(|x| x.1.target).collect();
            crate::selector_rest_post_sort::prior_sort(&mut ts, &|u| self.world.abnormal[u as usize] & flag != 0);
            ts.truncate(n);
            for t in ts {
                if out.len() < n && !out.contains(&t) {
                    out.push(t);
                }
            }
        } else {
            out.extend(cand.into_iter().map(|x| x.1.target));
        }
        self.target_element_prioritize(op,&mut out);
        out.sort_by_key(|&t|self.passive_talent_preference(op,t));
        out.sort_by_key(|&t|self.small_a_window_priority(op,t));
        out.retain(|&t|self.small_a_can_target(op,t));
        out.sort_by_key(|&t|self.trait_combat_preference(op,t));
        out.sort_by_key(|&t|self.runtime_module_target_priority(op,t));
        out.truncate(n);
        out

        })();
        if self.act41_query_failed(){return Vec::new();}
        picked.retain(|&target|self.env_target_allowed(op,target));picked
    }

    /// C13 the ability loop's cooldown count-down for the operator's normal
    /// attack (no stun gate).
    pub(crate) fn op_cooldown_tick(&mut self, uid: Uid) {
        let u=uid as usize;
        if self.op_cooldown_frame.get(u).copied().flatten()==Some(self.frame){return;}
        if self.entity_tick_order_enabled() && !self.entity_after_fsm(uid) {
            return;
        }
        if self.op_cooldown_frame.len()<=u{self.op_cooldown_frame.resize(u+1,None);}
        self.op_cooldown_frame[u]=Some(self.frame);
        // P3 D11 (PC rule-spec AttackState.OnTick reads the cooldown
        // before the ability loop; the loop skips the casting ability in its
        // first frame): no count-down in the frame the cast started. PC
        // evidence: ardign 1.2 s 37 frames, ansel 2.85 s 87, lava 2.9 s 88.
        let started_now = self.op_attack_start_frame.get(u).copied().flatten() == Some(self.frame);
        // Each Ability owns its cooldown (Ability.m_cooldownTimer,
        // UpdateCooldownWhenFinish ): the `_combat` slot counts down
        // apart from `_attack` (esm.combat_cd, as for enemies); only the
        // ability cast this frame skips its count-down.
        let combat_started = started_now && self.world.op_state[u] == OP_COMBAT;
        if !combat_started {
            let cd = &mut self.world.esm[u].combat_cd;
            *cd = crate::systems::scheduler::attack_remaining_after_tick(*cd, self.dt);
        }
        let started_now = started_now && !combat_started;
        if let Some(mut a) = self.world.attack[uid as usize].filter(|_| !started_now) {
            //  L41-51 -> L31-46 is a seconds timer.
            // A-9701 applies M1's frame grid only at this attack consumer.
            self.tick_normal_attack(&mut a);
            self.world.attack[uid as usize] = Some(a);
        }
        // Entity.OnTick ability loop: an operator-owned native HP
        // checker ticks at its ability identity (once per frame).
        self.native_hp_tail(uid);
    }

    /// C15 (`2`): `Character.get_hasCombat` =
    /// `Unit.get_hasCombat` (the current mode's `UnitMode.
    /// get_hasCombat`: `_combat` != null) && !DISABLE_COMBAT (20;
    /// no executed M1 buff carries it). The current mode is the skill's
    /// switch-into mode while it is active (C12-O), else Default.
    pub(crate) fn op_has_combat(&self, uid: Uid) -> Result<bool,String> {
        {
            // Character L47-66 / UnitMode L33-42:
            // exact current mode _combat, then DISABLE_COMBAT(20).
            if self.character_attack_mode(uid)?.slot("_combat")?.is_none(){return Ok(false);}
            return Ok(self.world.abnormal[uid as usize]&crate::buff::ABN_DISABLE_COMBAT==0);
        }

    }

    /// C15: `Character._FetchCombatTarget` -- hasCombat (vslot
    /// 0xa90) && `BlockManager.TryGetCombatTarget` (the first
    /// blocked enemy, in block order, that is alive and not invincible).
    pub(crate) fn op_fetch_combat_target(&self, uid: Uid) -> Result<Option<Uid>,String> {
        if !self.op_has_combat(uid)? {
            return Ok(None);
        }
        { return Ok(self.blocked_enemy_combat_target(uid)); }

    }

    /// C10-O lord split switch: the `_combat` runs while the owner blocks an
    /// enemy 假设：; C15 (`2`): while it is in COMBAT,
    /// i.e. `_FetchCombatTarget` is non-null.
    pub(crate) fn op_split_combat(&self, uid: Uid) -> Result<bool,String> {
        {
            Ok(self.op_fetch_combat_target(uid)?.is_some())
        }
    }

    /// C20 (`1`): one frame of the SKILL 4 cast. Stage 1
    /// (the pre-delay yield of `ActiveBuffAbility.OnWaitForPreDelay` d__33
    ///  without `_waitForCasting`) -> the spell
    /// (`ActiveBuffAbility.OnSpellStart` / DoOnSpellStart
    /// ); stage 2 (the post-delay yield, d__34 ) -> the
    /// cast finishes: the SkillState callback (OnAfterSkill;
    /// escape time <= 0 -> SwitchState IDLE; `_useEscapeTime` skills are
    /// refused by opskill.rs, so the escape is 0). The ability loop keeps
    /// the attack cooldown running. A manual cast (PlayerInput phase) does
    /// not step in its own frame.
    pub(crate) fn op_skill_step(&mut self, uid: Uid) {
        if self.step_group_skill(uid) { return; }
        if self.step_target_skill(uid) { return; }
        let u = uid as usize;
        if self.operator_attack_casts.contains_key(&uid) { self.op_cooldown_tick(uid); return; }
        if self.basic_skill_casts.contains_key(&uid) { self.op_cooldown_tick(uid); return; }
        let Some((stage, at, left)) = self.world.op_skill_cast[u] else { return };
        let native_order = self.entity_tick_order_enabled();
        if !native_order {
            self.op_cooldown_tick(uid);
        }
        if self.frame <= at {
            if native_order { self.op_cooldown_tick(uid); }
            return;
        }
        if stage == 0 {
            // The chant (WaitForFixedSeconds): DoStartSkill -> Cast once it
            // is over; the cast's first step is this frame.
            let left = crate::systems::scheduler::fixed_wait_after_tick(left,self.dt);
            self.world.op_skill_cast[u] = Some(if left <= Fp::ZERO { (1, self.frame, Fp::ZERO) } else { (0, self.frame, left) });
            if left<=Fp::ZERO {
                if self.basic_skill_chants.contains_key(&uid){self.finish_basic_skill_chant(uid);}
                else if let Some(spec)=self.skill_spec_of(uid) {
                    if let Err(why)=self.start_active_buff_fixed_yields(uid,spec){self.refuse(crate::backend::Mech::OperatorSkillState,why);return;}
                }
            }
        } else if stage == 1 {
            self.world.op_skill_cast[u] = Some((2, self.frame, Fp::ZERO));
            if let Some(spec) = self.skill_spec_of(uid) {
                if !self.begin_skill_spell(uid,spec){return;}
            }
        } else {
            self.world.op_skill_cast[u] = None;
            self.world.op_state[u] = OP_IDLE;
        }
        if native_order { self.op_cooldown_tick(uid); }
    }

    pub(crate) fn operator_update(&mut self, uid: Uid) {
        let u = uid as usize;
        self.literal_crowd_passive(uid);
        // C4 conditional talents: owner conditions, field-time stacks.
        self.cond_update(uid);
        // C11-O prefab talent objects: auras, blocked toggles.
        if self.world.comp[u].is_some() {
            self.comp_update(uid);
        }
        // C15 (`1`): BornState.OnTick -- state+0x18 -= dt;
        // <= 0 -> _OnLocate: Character.OnLocate, then
        // ShouldSwitchToAbnormalState (stunned -> STUN 5), else IDLE. BORN
        // never attacks; the rest of Entity.OnTick runs as in
        // any state: SP (SpController.OnTick, no state gate; M1
        // keeps its stun rule: no SP while stunned) and the ability loop
        // (the attack cooldown counts down). The locate tick does not
        // attack (IdleState.OnTick runs from the next frame).
        if self.world.op_state[u] == OP_BORN {
            let left = self.world.op_born_left[u] - self.dt;
            self.world.op_born_left[u] = left;
            if left <= Fp::ZERO {
                self.small_c_owner_locate(uid);
            }
            let stunned = self.world.abnormal[u] & ABN_STUNNED != 0;
            if left <= Fp::ZERO {
                self.world.op_state[u] = if stunned { OP_STUN } else { OP_IDLE };
            }
            if !stunned {
                self.element_update(uid);
                if !self.world.alive[u] {
                    return;
                }
            }
            self.op_cooldown_tick(uid);
            return;
        }
        // Stunned (buff_table `stun`, abnormal STUNNED): no SP, no attack;
        // the attack timer does not run 假设： (backend `AbnormalStun`).
        // C13 (2): `BasicState.ShouldSwitchToAbnormalState`
        //  -> STUN 5; the ability loop of Entity.OnTick still runs
        // the attack cooldown. StunState.OnTick: not stunned any
        // more -> SwitchState(0) = IDLE, no attack that frame; IDLE.OnTick
        //  searches on the next one.
        let c13_sm = true;
        // C17 (`1`): attacks are casts (attack_timing.rs).
        let c17_hit = true;
        if self.world.abnormal[u] & ABN_STUNNED != 0 {
            {
                self.world.op_state[u] = OP_STUN;
                self.op_cooldown_tick(uid);
            }
            // C17: the switch to STUN interrupts an unfinished cast (its
            // spell does not run; the cooldown stays).
            if let Some(mut cast) = self.world.op_cast[u].take() {
                self.finish_replacement_cast(uid, &mut cast, 1);
            }
            // C20: SkillState.OnExit -> BasicSkill.
            // InterruptStartIfNot: a skill cast whose spell has not run is
            // dropped 假设：; after the spell only the
            // finish is dropped.
            self.world.op_skill_cast[u] = None;
            self.basic_skill_chants.remove(&uid);
            if let Some(p)=self.basic_skill_casts.remove(&uid){
                if let Some((buff,why))=p.finished_buff {self.skill_buff_finished(buff,why);}
            }
            return;
        }
        let stun_exit = self.world.op_state[u] == OP_STUN;
        if stun_exit {
            self.world.op_state[u] = OP_IDLE;
        }
        // C4 apoptosis burst window (-1 SP/s, 100 MAGICAL/s, no cast).
        self.element_update(uid);
        if !self.world.alive[u] {
            return;
        }
        // C20: SKILL 4 -- the skill cast steps once per frame after its
        // start frame; no SP 假设：, no attack.
        if self.world.op_skill_cast[u].is_some() {
            self.op_skill_step(uid);
            return;
        }
        if self.world.op_state[u]==OP_SKILL && self.world.comp[u].as_ref()
            .and_then(|s|s.appear_cast.as_ref()).is_some_and(|p|p.switch_state) {
            self.op_cooldown_tick(uid);
            return;
        }
        if self.healing_channel_active(uid) {
            self.op_cooldown_tick(uid);
            return;
        }
        // Literal duration actions have decided their FSM branch; normal
        // Buff/HP/SP processing precedes their attack/heal ability delivery.
        if self.active_buff_text_plan(uid).is_some()&&self.skill_state(uid).is_some_and(|s|s.active.is_some())&&!self.entity_after_fsm(uid){return;}
        if self.support_idle_no_attack(uid){self.op_cooldown_tick(uid);return;}
        if self.small_c_no_attack(uid){self.op_cooldown_tick(uid);return;}
        if self.small_c_energy_attack(uid){return;}
        if self.misc_charge_idle(uid){return;}
        if self.other_lz_tokens_attack(uid) || self.lz_attacks_attack(uid) { return; }
        if self.ak_tokens_attack(uid) {return;}
        if self.global_aura_token_attack(uid){return;}
        if self.remaining_mode_attack(uid){return;}
        if self.global_talent_attack(uid){return;}
        if self.dependency_attack(uid){return;}
        if self.remaining_attack(uid){return;}
        if self.other_ak_attack(uid) { return; }
        if self.passive_direct_attack(uid) { return; }
        if self.healing_operator_mode(uid) {
            return;
        }
        if self.tv_tokens_token_attack(uid) { return; }
        if self.tv_core_idle_attack(uid) { return; }
        if self.target_element_blocks_attack(uid) { return; }
        if self.target_element_normal_attack(uid) { return; }
        if self.target_tokens_attack(uid) { return; }
        if self.tv_support_chain_attack(uid) { return; }
        if self.literal_crowd_attack(uid) || self.crowd_displacement_attack(uid)
            || self.talent_probability_cost_attack(uid) || self.crowd_summons_attack(uid) || self.crowd_special_attack(uid) {return;}
        if self.trait_summon_attack(uid) { return; }
        if self.funnel_normal_attack(uid){return;}
        if self.area_funnel_stop_attack(uid) { return; }
        if self.active_wz_idle_funnel_attack(uid) { return; }

        if self.active_lp_support_chain_attack(uid) { return; }
        if self.hunter_attack(uid) { return; }
        if self.active_support_reload_attack(uid) { return; }
        if self.active_talent_charge_attack(uid) { return; }
        if self.other_lz_attack(uid) { return; }
        if self.active_buff_text_attack(uid) { return; }
        if self.area_mode_normal_attack(uid) { return; }
        if self.passive_talent_attack(uid){return;}
        if self.trait_combat_attack(uid){return;}
        let mut atk = self.world.attack[u].expect("attack comp");
        if self.world.op_state[u]==OP_ATTACK {
            //  L51-76: these checks precede selected-ability
            // readiness, including while the attack is still affecting.
            let usable=self.character_attack_mode(uid).and_then(|m| {
                if m.slot("_attack")?.is_none(){return Ok(false);}
                self.character_can_attack(uid).map(|can|can && !self.world.dialog_target[u])
            });
            match usable {
                Ok(true)=>{},
                Ok(false)=>{
                    self.world.op_state[u]=OP_IDLE;
                    if let Some(mut cast)=self.world.op_cast[u].take(){self.finish_replacement_cast(uid,&mut cast,1);}
                    self.op_cooldown_tick(uid);return;
                },
                Err(why)=>{self.refuse(crate::backend::Mech::OperatorHitTiming,why);self.op_cooldown_tick(uid);return;}
            }
            // AttackState.OnTick -> _CheckSwitchToCombat:
            // unless a replacement attack is casting, a combat target
            // (_FetchCombatTarget) switches to COMBAT even while the `_attack`
            // cast runs. OnExit interrupts that cast; CombatState.
            // OnEnter starts the `_combat` attack when its own
            // cooldown is ready (below). Device 03-08 (20261119-002714):
            // Lappland's ranged cast at 1563, gopro_2 blocked at 1568, state
            // COMBAT at 1569, melee hit 685 at 1585, no projectile.
            let replacement_casting = self.world.op_cast[u].as_ref().is_some_and(|c| c.replacement.is_some());
            if !replacement_casting {
                match self.op_fetch_combat_target(uid) {
                    Ok(Some(_)) => {
                        // The entry below sets COMBAT and casts with
                        // firstAttack (CombatState.OnEnter -> _NextCombatOrExit(true)).
                        if let Some(mut cast) = self.world.op_cast[u].take() {
                            let epoch = self.node_refusal_epoch;
                            self.finish_replacement_cast(uid, &mut cast, 1);
                            if self.node_refusal_epoch != epoch || !self.world.alive[u] { return; }
                        }
                        atk = self.world.attack[u].expect("attack comp");
                    }
                    Ok(None) => {}
                    Err(why) => { self.refuse(crate::backend::Mech::OperatorHitTiming, why); self.op_cooldown_tick(uid); return; }
                }
            }
        }
        // C17: a running cast. AttackState / CombatState.OnTick: the attack
        // is not ready while it runs (`Ability.get_isReady`:
        // !isAffecting), the state holds. The ability loop then counts the
        // cooldown and the cast: the spell at the pre-delay
        // (OnWaitForPreDelay d__16 ), the end m_attackTime after
        // the start (get_postDelay ), and the finish callback
        // : AttackState+0x18 = fixedPlayTime + escapeTime;
        // ready -> _NextAttackOrExit in the same frame. The cast's start
        // frame is not counted (it returns before the ability loop, as the
        // C13 cooldown).
        let mut chained = false;
        {
            if let Some(mut c) = self.world.op_cast[u].take() {
                self.op_cooldown_tick(uid);
                if !self.world.alive[u] {
                    self.finish_replacement_cast(uid, &mut c, 2);
                    return;
                }
                let spelled_before = c.hit.is_none() && c.more.is_empty();
                c.hit_left -= self.dt;
                c.cast_left = self.tick_normal_attack_wait(c.cast_left);
                if c.hit_left <= Fp::ZERO || (c.cast_left <= Fp::ZERO && c.more.is_empty()) {
                    // P3 D14: the pre-delay wait is a coroutine; a strike due
                    // while the cast still runs resumes in the FIFO phase after
                    // every unit (BattleController.OnTick ->
                    // CoroutineSimulator.SimulateTick ). A strike due
                    // on the cast's last frame keeps the unit-tick order.
                    if c.hit.is_some() && c.strike_co.is_some() && c.cast_left > Fp::ZERO {
                        c.strike_due = true;
                    } else if c.hit.is_some() {
                        // OnSpellStart: no valid target ->
                        // FinishIfNot(2): the cast ends now.
                        let epoch=self.node_refusal_epoch;
                        self.op_spell(uid, &mut c);
                        if self.node_refusal_epoch!=epoch {return;}
                        if !self.world.alive[u] {
                            self.finish_replacement_cast(uid, &mut c, 2);
                            return;
                        }
                    }
                }
                if c.cast_left > Fp::ZERO {
                    self.world.op_cast[u] = Some(c);
                    return;
                }
                // The post-delay wait is a coroutine (OnWaitForPostDelay
                // f9bf30 / RangedAttack f6b040): its end, OnCastEnd and the
                // chained next attack run in CoroutineSimulator.SimulateTick,
                // after every unit (BattleController.OnTick ), so the
                // next cast faces the target's position of this frame (P3 c8:
                // Adnachiel's chained casts, 50 casts over two runs). A spell
                // due on the cast's last frame keeps the unit-tick order (D14).
                if spelled_before && c.strike_co.is_some() {
                    c.end_due = true;
                    self.world.op_cast[u] = Some(c);
                    return;
                }
                let reason = c.finish_reason;
                let finish_epoch=self.node_refusal_epoch;
                self.finish_replacement_cast(uid, &mut c, reason);
                if self.node_refusal_epoch!=finish_epoch {return;}
                {}
                //  L55-83: INTERRUPT and a state transition cannot
                // chain; readiness is re-read after the finish callbacks.
                let same=self.world.op_state[u]==c.state && self.world.alive[u];
                {
                    if reason==1 || !same {return;}
                    match self.character_attack_ready(uid) {
                        Ok(ready) if crate::character_attack_flow::may_chain(reason,same,ready)=>{},
                        Ok(_)=>return,
                        Err(why)=>{self.refuse(crate::backend::Mech::OperatorHitTiming,why);return;}
                    }
                }
                atk = self.world.attack[u].expect("attack comp");
                chained = true;
            }
        }
        {
            // C13: the state checks `attack.isReady` before the ability loop
            // counts the cooldown down (Entity.OnTick: state machine, then
            // abilities); the attack cast this frame is not counted down
            // (its first frame is skipped), the same rule as the enemy slot.
            //  L82-110 reads the actual timer before the ability
            // decrement. The finish callback above may already have
            // consumed that tick; neither path predicts a future update.
            let combat_next = matches!(self.op_fetch_combat_target(uid), Ok(Some(_)));
            if !chained && (stun_exit || !self.normal_attack_ready(uid, combat_next, false)) {
                self.op_cooldown_tick(uid);
                return;
            }
        }
        self.operator_attack_enter(uid);
        // CastSkill.OnTick follows the Entity/ability tail.
    }

    /// P3 D2/D7: Character._SearchAttackTarget calls the mode
    /// trigger's Search(force = false). SelectorTrigger.Search
    /// returns without searching unless its find-target ticker is ready,
    /// and otherwise calls Next before FindTargets -- a failed search
    /// re-arms it too. Deterministic mode (CompoundPeriodicTicker._InitIfNot
    /// ): PeriodicTickerNoUpdateNeeded, ready when fixedFrameCnt >=
    /// nextReadyFrame (get_isReady ), Next sets
    /// nextReadyFrame = fixedFrameCnt + period; Reset (waitFirstPeriod false)
    /// starts at 0. Period 3 (SelectorTrigger ctor) -- no operator attack
    /// trigger overrides `_overrideSearchTargetTick` (bindings: all -1).
    /// Device: P3 trace 20261117-011511, Ardign's range first holds the gopro
    /// at 503, the search runs at 504 (state 1 -> 2); Andreana and Kroos
    /// (20261117-104449 / -110815) search at 501, on the same phase.
    /// Applies to the SelectorTrigger family only; the `_combat` slot and
    /// other triggers keep their existing search.
    fn op_trigger_search_ready(&mut self, uid: Uid, mode: Option<&'static crate::character_attack_flow::Mode>) -> bool {
        let Some(m) = mode else { return true };
        if self.op_fetch_combat_target(uid).ok().flatten().is_some() { return true; }
        let Ok(Some(t)) = m.slot("_attackTrigger") else { return true };
        if !matches!(t.class.as_str(), "SelectorTrigger" | "RangedSelectorTrigger") { return true; }
        let key = (uid, t.path.as_str());
        let next = self.op_search_next.get(&key).copied().unwrap_or(0);
        if self.frame < next { return false; }
        self.op_search_next.insert(key, self.frame + 3);
        true
    }

    fn operator_attack_enter(&mut self, uid: Uid) -> bool {
        if self.ammo_direct_attack(uid) { return true; }
        self.op_split_damage.remove(&uid);
        //  L47-61 / L45-75: actual Rust M1 fields and
        // authored mode references supply the original ordinary control.
        // R5: gameplay does not simulate runtime metadata or Unity objects.
        let controlled = true;
        let control_mode = {
            match self.character_attack_mode(uid).and_then(|m| {
                let combat=self.op_fetch_combat_target(uid)?.is_some();
                if m.slot("_attack")?.is_none() && !(combat && m.slot("_combat")?.is_some()) {return Ok(None);}
                self.character_can_attack(uid).map(|can|if can{Some(m)}else{None})
            }) {
                Ok(Some(m)) => Some(m), Ok(None) => return false,
                Err(why) => { self.refuse(crate::backend::Mech::OperatorHitTiming, why); return false; }
            }
        };
        // Review round 1 (F7): Character._SearchAttackTarget
        // searches only when Unit.get_hasAttack && Entity.get_canUseAtkOrCbt
        //  (= get_canUseAbility && !get_isDisarmed
        // ). A disarmed operator stays idle; its cooldown keeps
        // counting. Stunned already returned in operator_update; the other
        // canUseAbility flags (frozen / levitate / palsy / doze) are not
        // re-read here.
        if self.support_kind(uid,crate::trait_support::Kind::Bard)||self.small_b_idle_no_attack(uid)||self.op_is_disarmed(uid) {
            return false;
        }
        let u = uid as usize;
        let search_damage_type = self.world.attack[u].expect("attack comp").damage_type;
        let c13_sm = true;
        let c17_hit = true;
        let strict_hit = true;
        // C4 `MedicHeal`: a healer's slot picks an injured operator.
        let healer = (self.support_blessing_heal(uid) || search_damage_type == crate::data::DamageType::Heal) && !self.ammo_medical_enemy(uid);
        // Character._SearchAttackTarget L112-120 uses the actual
        // mode trigger, not the attack object's path or a generic selector.
        // NeverTrigger.Search ordinary branch returns false for either
        // force value. This branch does not execute an EmptyAnimatedAbility
        // or bypass a replacement trigger producer (Character).
        let never_search = if let Some(m) = control_mode {
            let replacement = match self.registered_character_replacement(uid) {
                Ok(b)=>b.is_some(),Err(why)=>{self.refuse(crate::backend::Mech::OperatorHitTiming,why);return false;}
            };
            //  L63-76: combat is an independent slot request.
            let combat = {
                match self.op_fetch_combat_target(uid) {Ok(t)=>t.is_some(),Err(why)=>{self.refuse(crate::backend::Mech::OperatorHitTiming,why);return false;}}
            };
            // [STUB GroupTrigger/Blessing] The compiled ordinary Blessing
            // host selects enemies before its skill and allied heal targets
            // during it, including the authored target count. Other native
            // groups still require their concrete trigger Host.
            let blessing_group=self.support_kind(uid,crate::trait_support::Kind::Blessing)
                &&m.slot("_attackTrigger").is_ok_and(|t|t.is_some_and(|t|t.class=="GroupTrigger"));
            let search = if blessing_group {
                m.slot("_attack").map(|attack|attack.is_some())
            }else if combat {
                m.slot("_combat").and_then(|s| if s.is_some() { Ok(true) } else { m.allows_selector_search(replacement) })
            } else { m.allows_selector_search(replacement) };
            match search { Ok(found) => !found, Err(why) => {
                self.refuse(crate::backend::Mech::OperatorHitTiming, why); return false;
            }}
        } else {
            let op = self.world.op[u].as_ref().expect("op");
            let template = &self.ops[op.template as usize];
            let mode = self.world.comp[u].as_ref()
                .filter(|c| c.mode_present && c.mode_known).map(|c| c.mode as usize);
            let replacement = self.buffs.find_spec(uid, |s| matches!(s.effect, Effect::NextAttack(_))).is_some()
                || template.skill.as_ref().is_some_and(|s| matches!(s.family, crate::skill::Family::NextAttack(_)));
            match crate::operator_attack_slots::suppress_search(&template.char_id, mode, replacement) {
                Ok(value) => value,
                Err(why) => { self.refuse(crate::backend::Mech::OperatorHitTiming, why); return false; }
            }
        };
        let ticker_ready = never_search || self.op_trigger_search_ready(uid, control_mode);
        let sel = if never_search || !ticker_ready { None } else if healer { self.select_heal_target(uid) } else { self.select_operator_target(uid) };
        let mut first_attack = false;
        let Some((target, candidates, key, mine)) = sel else {
            // P3 mystic: SelectorOrAlwaysTrigger.Search a94c70 triggers without
            // a target while the chargeable group is not full; the cast is a
            // charge action (MultiChargeRangedAttack.CastToTarget f5f330).
            if !never_search && ticker_ready && !healer {
                let epoch = self.node_refusal_epoch;
                if self.mystic_charge_start(uid) { return true; }
                if self.node_refusal_epoch != epoch { return false; }
            }
            // IDLE: `_FetchCombatTarget` / `_SearchAttackTarget` empty. C17:
            // `_NextAttackOrExit` leaves ATTACK only once fixedPlayTime >=
            // AttackState+0x18 (the last cast end + escapeTime).
            if (crate::character_attack_flow::may_exit(self.play_time,self.world.op_exit_at[u])) {
                self.world.op_state[u] = OP_IDLE;
            }
            return false;
        };
        {
            // IDLE / ATTACK -> COMBAT on a blocked target (`_CheckSwitchToCombat`;
            // M1's blocked-target choice is the combat target), else ATTACK.
            // C15 (`2`): COMBAT only when `_FetchCombatTarget`
            // is non-null (hasCombat: the mode has a `_combat`); an operator
            // with `_attack` alone stays in ATTACK while it blocks (B2:
            // 389 ATTACK samples against 5 COMBAT).
            let combat = {
                match self.op_fetch_combat_target(uid) {Ok(t)=>t.is_some(),Err(why)=>{self.refuse(crate::backend::Mech::OperatorHitTiming,why);return false;}}
            };
            let to = if combat { OP_COMBAT } else { OP_ATTACK };
            // C17: a state entry casts with firstAttack true (AttackState /
            // CombatState.OnEnter -> _StartAttack(true)).
            first_attack = self.world.op_state[u] != to;
            self.world.op_state[u] = to;
        }
        let selector = if healer { "Heal/LowestHpRatio" } else { self.world.op[u].as_ref().expect("op").selector.name() };
        let (src, dst) = (self.world.uref(uid), self.world.uref(target));
        self.emit(Kind::TargetSelect, Some(src), Some(dst), || Payload::Target { selector, candidates, key, blocked_by_self: mine });
        // NextAttackOrCombatSkill.OnBeforeAttack 11d9a: an AUTO replacement
        // with no special trigger calls UseSkill only once an attack is starting.
        //  L45-75: capture mode before OnBeforeAttack, then reread
        // it after the skill/talent/buff callbacks before choosing the cast.
        let before_mode = self.world.comp[u].as_ref().map(|s|s.mode);
        //  L51-56 / Entity L38-42: real Rust field;
        // default-initialized on allocation, not a guessed native pointer.
        if self.world.dialog_target[u] {return false;}
        let before_epoch=self.node_refusal_epoch;
        if self.skill_ready(uid) {
            let automatic = self.world.op[u].as_ref().and_then(|o| o.skill).and_then(|st| {
                let d = self.ops[st.def as usize].skill.as_ref()?;
                if d.skill_type != crate::skill::SkillType::Auto && !self.dynamic_auto_skill(uid) { return None; }
                match d.family { crate::skill::Family::NextAttack(am) => Some((d.prefab_id.clone(), self.ops[st.def as usize].char_id.clone(), am, st.def as usize)), _ => None }
            });
            if let Some((sid, char_id, am, skill_def)) = automatic {
                let up = self.world.op[u].as_ref().is_some_and(|o| o.range_dir == crate::snapshot::Direction::Up);
                let down = self.world.op[u].as_ref().is_some_and(|o| o.range_dir == crate::snapshot::Direction::Down);
                let preflight = sid.as_deref().ok_or_else(|| "replacement level.prefabId missing".to_string())
                    .and_then(|pid| crate::replacement::profile(pid, &char_id, am.times, am.max_target, &|k| self.ops[skill_def].skill.as_ref().and_then(|s|s.blackboard_value(k))))
                    .and_then(|p| {
                        // [STUB ReplacementSkill] A-9810: source cancellation
                        // checks its own selector before consuming the next hit.
                        if p.cancel_empty&&self.replacement_target_list(uid,target,&p.targets)?.is_empty(){return Ok(None);}
                        crate::attack_timing::compile_dir(Some(p.rec), up, Some(down)).map(Some)
                    });
                if matches!(preflight,Ok(None)){return false;}
                if let Err(why) = preflight {
                    self.refuse(crate::backend::Mech::AttackCastTiming, why);
                    return false;
                }
                self.cast_skill(uid, "auto");
            }
        }
        {
            //  L121-124 / Buff: execute installed callbacks.
            if self.node_refusal_epoch!=before_epoch {return false;}
            let epoch = before_epoch;
            //  L65-78: Controller observer precedes buff callbacks.
            if let Err(why)=self.notify_character_attack(uid) {
                self.refuse(crate::backend::Mech::OperatorHitTiming,why);return false;
            }
            if !healer { self.runtime_module_before_attack(uid); }
            self.run_owner_event(uid, crate::nodes::Ev::BeforeAttack, None);
            if self.node_refusal_epoch != epoch || !self.world.alive[uid as usize] { return false; }
            //  L45-49: do not cast the old mode after a callback.
            if self.world.comp[u].as_ref().map(|s|s.mode) != before_mode { return true; }
            if let Err(why)=self.require_character_cast_mode(uid){
                self.refuse(crate::backend::Mech::OperatorHitTiming,why);return false;
            }
        }
        // AttackState._StartAttack  runs OnBeforeAttack before
        // casting. Attribute callbacks can have already reset the ability's
        // timer via OnAttackTimeChanged, including its countdown progress.
        let Some(mut atk) = self.world.attack[u] else { return false };
        //  L45-56: only an actually registered replacement supplies
        // the skill attack. An arbitrary armed buff is not the provider.

        let binding={match self.registered_character_replacement(uid){
            Ok(b)=>b,Err(why)=>{self.refuse(crate::backend::Mech::OperatorHitTiming,why);return false;}
        }};
        let mut am = AttackMod::NORMAL;
        let mut consumed = None;
        if let Some(b) = binding {
            if let Effect::NextAttack(m) = self.buffs.spec_of(b).effect {
                am = m;
                consumed = Some(b);
            }
        } else if let Some(b) = self.buffs.find_spec(uid, |s| matches!(s.effect, Effect::AttackModifier(_))) {
            if let Effect::AttackModifier(m) = self.buffs.spec_of(b).effect {
                am = m;
            }
        }
        // C10-O (backend `OperatorAttackModes`): while the operator is in its
        // skill mode (C12-O: switched into by the skill prefab buffs), that
        // mode's attack damage type / selector apply; the Default mode's
        // all-blocked selector applies always.
        let ti = self.world.op[u].as_ref().expect("op").template as usize;
        let native_burst=match self.native_burst_plan(uid){
            Ok(plan)=>plan,Err(why)=>{self.refuse(crate::backend::Mech::AttackCastTiming,why);return false;}
        };
        let replacement_profile = if consumed.is_some() {
            let sid = self.ops[ti].skill.as_ref().expect("replacement skill").prefab_id.as_deref();
            match sid.ok_or_else(|| "replacement level.prefabId missing".to_string())
                .and_then(|pid| crate::replacement::profile(pid, &self.ops[ti].char_id, am.times, am.max_target, &|k| self.ops[ti].skill.as_ref().and_then(|s|s.blackboard_value(k)))) {
                Ok(p) => Some(p),
                Err(why) => {
                    self.refuse(crate::backend::Mech::AttackCastTiming, why);
                    return false;
                }
            }
        } else if let Some(plan)=native_burst.as_ref(){
            match plan.profile(){Ok(profile)=>Some(profile),Err(why)=>{self.refuse(crate::backend::Mech::AttackCastTiming,why);return false;}}
        } else { None };
        let authored_mode_targets = self.mode_buff_target_spec(uid).cloned();
        let in_mode = authored_mode_targets.is_some() ||
            self.ops[ti].skill_switch.as_ref().is_some_and(|(m, _)| self.world.comp[u].as_ref().is_some_and(|c| c.mode == *m));
        let skill_on = consumed.is_none()
            && self.world.op[u].as_ref().and_then(|o| o.skill).is_some_and(|s| s.active.is_some())
            && matches!(self.ops[ti].skill.as_ref().map(|s| &s.family), Some(crate::skill::Family::Prefab { .. }));
        let mode_on = consumed.is_none() && in_mode;
        let mode = if mode_on { self.ops[ti].skill_mode } else { crate::skill::ModeCtx::default() };
        let module_all_blocked=!healer&&self.sandbox54_all_blocked(uid);
        let all_blocked = !healer && (module_all_blocked || self.ops[ti].all_blocked || mode.all_blocked || self.prefab_target_all_blocked(uid));
        // C10-O lord split (UnitMode `_combat` / `_attack`): while the owner
        // blocks an enemy the MeleeAttack `_combat` runs (blocked target,
        // settled at once); otherwise the RangedAttack `_attack` with the
        // trait atk scale (UpdateAtkScaleByTraitData) and its projectile.
        // 假设： the switch is "blocks at least one enemy" at the attack.
        let split_combat = if self.ops[ti].combat_split.is_some() {
            match self.op_split_combat(uid) {Ok(v)=>v,Err(why)=>{self.refuse(crate::backend::Mech::OperatorHitTiming,why);return false;}}
        } else {false};
        if let Some(plan)=native_burst.as_ref(){self.apply_ability_facing(uid,target,plan.facing);}
        else{self.face_attack_for_slot(uid,target,split_combat || self.world.op_state[u]==OP_COMBAT);}
        let split = self.ops[ti].combat_split.filter(|_| {
            // An authored single-slot melee mode supplies its own attack.
            let melee_only = mode_on && authored_mode_targets.is_some()
                && self.character_attack_mode(uid).is_ok_and(|current| {
                    matches!(current.slot("_attack"), Ok(Some(slot)) if slot.class == "MeleeAttack")
                        && matches!(current.slot("_combat"), Ok(None))
                });
            !melee_only
        }).map(|(k, ad, cd)| (k, ad, cd, split_combat));
        let base_dtype = match split {
            Some((_, _, cd, true)) => cd,
            Some((_, ad, _, false)) => ad,
            None => atk.damage_type,
        };
        let dtype = if healer { crate::data::DamageType::Heal } else { replacement_profile.as_ref().map(|p| p.dtype).unwrap_or_else(|| am.dtype.unwrap_or(mode.dtype.unwrap_or(base_dtype))) };
        let (scale, times) = match split {
            Some((k, _, _, false)) if !(mode_on && self.ops[ti].split_skill_unscaled) => (am.scale.mul(k), am.times),
            _ => (am.scale, am.times),
        };
        let scale=scale.mul(self.ability_group_attack_scale(uid));
        let (scale, times) = self.instant_special_attack_mod(uid, scale, times);
        let (scale, times, dtype) = self.around_target_attack(uid, scale, times, dtype);
        // Multi-target skill attacks (backend `MultiTargetSkill`); C10-O
        // all-blocked selector: AdvancedSelector.SetData `_limitTargetNum` 0
        // -> no target limit, `_limitedMaxTargetNumToBlockedCnt` -> capped at
        // the owner's block count (Entity.get_blockCnt, at least 1 with
        // `_allowZeroBlockCntLimit` 0 假设：); candidates are the owner's
        // blocked list first, then the range (BlockedOrAdvanced).
        let mut n_sel = if module_all_blocked {
            1 // The module adds actual blockees, not spare capacity's range targets.
        } else if am.max_target > 1 && !healer {
            am.max_target as usize
        } else if all_blocked {
            self.world.attrs[u].get(Attr::BlockCnt).floor_int().max(1) as usize
        } else {
            0
        };
        if !healer{let n=self.equipment_mode_extra_targets(uid,consumed.is_some()||mode_on,n_sel.max(1));if n>1{n_sel=n;}}
        let replacement_targets = replacement_profile.as_ref().map(|p|p.targets.clone()).or(authored_mode_targets);
        let replacement_selector = replacement_targets.as_ref().and_then(|p|p.selector.clone());
        let targets = if let Some(spec) = replacement_targets.as_ref() {
            match self.replacement_target_list(uid,target,spec) {
                Ok(targets) if spec.allow_no_target || !targets.is_empty() => targets,
                Ok(_) => {
                    //  L95-99: a real false CastToTarget still
                    // dispatches OnAfterAttack(INTERRUPT); no finish delegate
                    // ran, so do not publish an escape deadline/cast-end event.
                    {
                        self.operator_after_attack(uid,consumed.map(|b|(b,replacement_profile.as_ref().is_some_and(|p|p.recover_target_dead))),0,1);
                    }
                    return false;
                }
                Err(why) => { self.refuse(crate::backend::Mech::AttackCastTiming,why); return false; }
            }
        } else if n_sel > 0 { self.select_operator_targets(uid, n_sel) } else { vec![target] };
        let targets = if self.prefab_target_all_blocked(uid) { self.live_enemies.iter().copied().filter(|&t|self.world.alive[t as usize] && self.world.blocked_by[t as usize]==Some(uid)).collect() } else { targets };
        let mut targets=targets;
        if module_all_blocked{self.sandbox54_attack_targets(uid,&mut targets);}
        let targets = self.instant_special_attack_targets(uid, targets);
        let targets = self.around_target_attack_targets(uid, targets);
        let n_targets = targets.len() as u32;
        let interval = atk.timer.period;
        let skill = consumed.is_some();
        let proj = if let Some(p) = replacement_profile.as_ref() {
            { p.projectile.clone() }
        } else { match self.attack_projectile(uid) {
            Ok(p)=>p,Err(why)=>{self.refuse(crate::backend::Mech::OperatorHitTiming,why);return false;}
        }};
        // C10-O skill hit crowd control (systems/opcc.rs).
        let cc = if healer { Vec::new() } else { self.attack_hit_cc(uid, skill, skill_on && (mode_on || self.ops[ti].skill_switch.is_none())) };
        // Review round 4: the Default mode's MeleeAttack INPUT_POINT area
        // (area_melee.rs) -- not under a replacement / next-attack skill, a
        // skill mode, a lord split or a multi-target selector.
        let area = (replacement_profile.is_none() && consumed.is_none() && !mode_on && !healer && n_sel == 0 && split.is_none() && proj.is_none())
            .then(|| self.ops[ti].area_melee.clone()).flatten();
        let mut hit = OpHit { recover_sp: strict_hit, selector: replacement_selector, replacement_targets, input_target: target, targets, times, scale, dtype, healer, cc, proj, reselect: None, area };
        let mut cast: Option<(crate::attack_timing::Timing, Fp, Fp)> = None;
        let mut end_reset_strategy=None;
        let mut end_allow_no_target=false;
        if let Some(custom_op) = self.custom_profiles.operator(&self.ops[ti].char_id) {
            let tm = custom_op.timing();
            let (dur, pre) = tm.times_first(interval, first_attack);
            end_reset_strategy = Some(1);
            cast = Some((tm, dur, pre));
        } else {
            // The slot casting: the current mode's (the skill's switch-into
            // mode while in it, else Default) `_combat` in COMBAT / the lord
            // split's `_combat`, else `_attack`.
            let slot = if split_combat || self.world.op_state[u] == OP_COMBAT { "Combat" } else { "Attack" };
            let mode_name = if let Some(m) = control_mode { m.name.clone() } else { match &self.ops[ti].skill_switch {
                Some((_, m)) if in_mode => m.clone(),
                _ => "Default".to_string(),
            }};
            let up = self.world.op[u].as_ref().is_some_and(|o| o.range_dir == crate::snapshot::Direction::Up);
            // / L25-29: the mode's actual field is the
            // source, even when the object's name is not Attack or Combat.
            let mut rec = if let Some(profile)=replacement_profile.as_ref() {Some(profile.rec)} else {
                let actual_mode=self.world.comp[u].as_ref().filter(|c|c.mode_present && c.mode_known).map(|c|c.mode as usize);
                match actual_mode.ok_or_else(||format!("{}: native current mode source unknown",self.ops[ti].char_id))
                    .and_then(|m|crate::attack_timing::record_for_slot(&self.ops[ti].char_id,m,slot=="Combat")) {
                    Ok(record)=>record,
                    Err(why)=>{self.refuse(crate::backend::Mech::OperatorHitTiming,why);return false;}
                }
            };
            let strategy=if let Some(profile)=replacement_profile.as_ref(){Ok(Some(profile.reset_cd_strategy))}else{
                self.character_attack_mode(uid).and_then(|mode|mode.slot(if slot=="Combat"{"_combat"}else{"_attack"}))
                    .and_then(|source|source.ok_or("actual casting Ability reference missing".into()))
                    .and_then(|source|{end_allow_no_target=crate::ability_cooldown::allow_no_target(&source.path,&source.class);crate::ability_cooldown::strategy(&source.path,&source.class)})
            };
            match strategy {Ok(strategy)=>end_reset_strategy=strategy,Err(why)=>{self.refuse(crate::backend::Mech::AttackCastTiming,why);return false;}}
            //  L49-73: retain F1's implemented per-cast choices.
            // An unhosted selection cannot cast the extractor's chosen child,
            // even when every child's playback timings happen to match.
            if let Some(g) = rec.and_then(|r| r.group.as_ref()).filter(|_| replacement_profile.is_none()) {
                // [STUB AbilitySelectableGroup/Blessing] This complete typed
                // contract owns attack/heal payload and independent shields.
                // Use the actual recorded child timing. Text leaves facing
                // unspecified: retain deployment direction.
                if let Some(result)=self.equipment_wave48_b_blessing_record(uid,g){
                    match result {Ok(child)=>rec=Some(child),Err(why)=>{self.refuse(crate::backend::Mech::AttackCastTiming,why);return false;}}
                }else {
                if g.runtime_select() || (g.class=="AbilitySelectableGroup" && g.select=="first_triggered_config") {
                    let key = (uid, format!("{mode_name}/{slot}"));
                    let (last, mut seq) = self.attack_group_pick.get(&key).cloned().unwrap_or((None, 0));
                    let n = g.children;
                    let pick = match g.select.as_str() {
                        // P3 veen: mystic_charge::merge_select picks the config.
                        "first_triggered_config" => match self.mystic_group_child(uid).map(|i| Ok(Some(i))).unwrap_or_else(|| self.operator_selectable_child(uid,g)) {
                            Ok(Some(pick))=>pick,
                            Ok(None)=>return false,
                            Err(why)=>{self.refuse(crate::backend::Mech::AttackCastTiming,why);return false;}
                        },
                        // Reset L58-86 / ARM L44-56.
                        // The loaded inputs certify the missing key, not a
                        // guessed board. Explicit range producers refuse.
                        "sequential" => {
                            if !self.ops[ti].group_range_input_known_absent {
                                self.refuse(crate::backend::Mech::AttackCastTiming, format!("{}:{mode_name}/{slot}: AbilityRandomGroup Reset random_range_num per-mode operator blackboard Host pending", self.ops[ti].char_id));
                                return false;
                            }
                            let range = match crate::attack_group::reset_range_num(None,n) {
                                Ok(n) => n,
                                Err(why) => { self.refuse(crate::backend::Mech::AttackCastTiming,why); return false; }
                            };
                            match crate::attack_group::sequential_next(&mut seq,range,n) {
                                Ok(pick) => pick,
                                Err(why) => {
                                    self.attack_group_pick.insert(key,(last,seq));
                                    self.refuse(crate::backend::Mech::AttackCastTiming,why);
                                    return false;
                                }
                            }
                        },
                        // _SelectAbilityDifferentFromLastOne.
                        "random_diff_from_last" => {
                            let last = if first_attack { None } else { last };
                            let cands: Vec<usize> = (0..n).filter(|i| Some(*i) != last).collect();
                            if cands.is_empty() { 0 } else { cands[self.roll_index(cands.len())] }
                        }
                        // _SelectAbilityForRandom: randomImp Range(0, count).
                        _ => self.roll_index(n),
                    };
                    self.attack_group_pick.insert(key, (Some(pick), seq));
                    rec = g.recs.get(pick);
                    let child_strategy=g.references.get(pick).and_then(|r|r.as_deref()).ok_or("chosen group child reference missing".to_string())
                        .and_then(|r|{end_allow_no_target=crate::ability_cooldown::allow_no_target_at_path(r);crate::ability_cooldown::strategy_at_path(r)});
                    match child_strategy {
                        // AbilityRandomGroup._OnSubAbilityFinished
                        // forwards the finish flags, not the child timer reset
                        // from EasyToStartAbility.OnCastEnd.
                        Ok(strategy) if g.class != "AbilityRandomGroup" => end_reset_strategy = strategy,
                        Ok(_) => {},
                        Err(why) => { self.refuse(crate::backend::Mech::AttackCastTiming, why); return false; }
                    }
                    //  L63-73 invokes the chosen child's own cast.
                    // [STUB ] A-9109: heterogeneous child payloads and
                    // nonordinary child spell hosts must not reuse a flat hit.
                    // P3 veen: the two MultiChargeRangedAttack children differ
                    // only in `_projectileKey`, which mystic_slot supplies.
                    if self.mystic_group_child(uid).is_none() && (!g.shared_cast_data || rec.is_some_and(|r|!matches!(r.class.as_str(),"MeleeAttack"|"RangedAttack"|"MeleeHeal"|"RangedHeal"|"MultiMeleeAttack"))) {
                        self.refuse(crate::backend::Mech::AttackCastTiming,
                            format!("{}:{mode_name}/{slot}: actual group child payload/cast Host pending (06016617, A-9109)",self.ops[ti].char_id));
                        return false;
                    }
                    //  L49-73: CastToTarget uses the selected child
                    // receiver; its AbstractAnimatedAbility.OnCastStart
                    //  owns DealWithFaceDirection.
                    let child_face = g.references.get(pick).and_then(|r|r.as_deref())
                        .and_then(crate::attack_timing::facing_for_reference);
                    match child_face {
                        Some(options) => self.apply_ability_facing(uid,target,options),
                        None => {
                            self.refuse(crate::backend::Mech::AttackCastTiming,
                                format!("{}:{mode_name}/{slot}: selected group child {pick} facing source missing",self.ops[ti].char_id));
                            return false;
                        }
                    }
                } else {
                    //  L49-143 / L70-98 require a real
                    // selection, even when all children's timings match.
                    // [STUB ] A-9109: readable native ready/trigger/
                    // target/callback Hosts remain required, not first-child success.
                    self.refuse(crate::backend::Mech::AttackCastTiming, format!("{}:{mode_name}/{slot}: {} select {} Host pending; no child cast (A-9109)", self.ops[ti].char_id, g.class, g.select));
                    return false;
                }
                            }
            }

            // A7: UberAnimationEffectEmitter.OnCastStart swaps the
            // playing clip for the next / a random variant per cast.
            if let Some(u) = rec.and_then(|r| r.uber.as_ref()).filter(|u| !u.recs.is_empty()) {
                let key = (uid, format!("{mode_name}/{slot}#uber"));
                let last = self.attack_group_pick.get(&key).and_then(|p| p.0);
                let pick = if u.loop_type == 0 { u.next(last, |_| 0) } else { self.roll_index(u.recs.len()) };
                self.attack_group_pick.insert(key, (Some(pick), 0));
                rec = u.recs.get(pick);
            }
            match rec { Some(r) => { self.op_cast_anim.insert(uid, r.anim_key.as_str()); } None => { self.op_cast_anim.remove(&uid); } }
            let compiled = {
                //  L40-54: _CheckDownAttack chooses faceDirection
                // ( L45-50, ParseDirection(faceTo,0)) or direction
                // ( field +ec), not the card's deployment direction.
                let needs_face = rec.and_then(|r|r.three.as_ref())
                    .is_some_and(|t| t.down_face_to_target && t.down.is_some_and(|d|d!=t.front));
                // Same timing, other clips: the face is read for the muzzle
                // pose only, so an unreadable one leaves the pose unknown.
                let face_for_pose = !needs_face && rec.and_then(|r|r.three.as_ref())
                    .is_some_and(|t| t.down_face_to_target && t.down.is_some() && t.down_anims_differ());
                let native = true;
                let face_down = if needs_face {
                    crate::facing::parse_direction(self.world.native_facing[u].face_to,0.0)
                        .map(|d|Some(d==crate::facing::Direction::Down))
                        .map_err(|e|format!("ThreePart Entity.faceDirection source: {e:?}"))
                } else if face_for_pose {
                    Ok(crate::facing::parse_direction(self.world.native_facing[u].face_to,0.0).ok().map(|d|d==crate::facing::Direction::Down))
                } else { Ok(None) };
                face_down.and_then(|face| crate::attack_timing::compile_directions(rec, up, face,
                    native.then_some(self.world.native_facing[u].body_direction==crate::facing::Direction::Down)))
            };
            match compiled {
                Ok(tm) => {
                    // ThreePartOneshotAnimation plays its own clips (the slot
                    // has no `_animKey`): the muzzle is posed in the clip the
                    // attack event is in.
                    if let Some((t, part)) = tm.three.and_then(|t| t.event.map(|e| (t, e.0))) {
                        match rec.and_then(|r| r.three.as_ref()).and_then(|r3| r3.event_anim(t.down, part)) {
                            Some(a) => { self.op_cast_anim.insert(uid, a); }
                            None => { self.op_cast_anim.remove(&uid); }
                        }
                    }
                    let (dur, pre) = tm.times_first(interval, first_attack);
                    if let Some((count, delta)) = replacement_profile.as_ref().and_then(|p|p.ranged_repeat) {
                        let Some(anim_scale) = tm.simple_anim_scale(interval) else {
                            self.refuse(crate::backend::Mech::AttackCastTiming,"MultiRangedAttack specialized/zero clip animation scale host pending".into());
                            return false;
                        };
                        if pre + delta.mul(anim_scale).mul(Fp::from_int(count as i64)) > dur {
                            self.refuse(crate::backend::Mech::AttackCastTiming,"MultiRangedAttack spells extend past animation: post-delay host pending".into());
                            return false;
                        }
                    }
                    if replacement_profile.as_ref().is_some_and(|p| p.multi) {
                        hit.times = 1; // native multi attack uses separate spells
                    }
                    // P3 D19: a `_splitDamage` MultiMeleeAttack spells k times,
                    // each with 1/k of the packet's damage (MeleeModifierSplitter;
                    // D19b: the split is of the calculated damage, after
                    // defence -- PC c1-gravel 1814: atk 229 vs nsabr def 100
                    // gives (229 - 100) / 2 = 64.5 per spell, not 229/2 - 100).
                    if let Some(k) = rec.map(|r| r.split).filter(|k| *k > 1) {
                        if tm.n_spells as u32 + 1 != k {
                            self.refuse(crate::backend::Mech::OperatorHitTiming, format!("{}: split count {k} vs {} spells", self.ops[ti].char_id, tm.n_spells + 1));
                            return false;
                        }
                        self.op_split_damage.insert(uid, k as i64);
                    }
                    if tm.reselect {
                        hit.reselect = Some(n_sel);
                    }
                    cast = Some((tm, dur, pre));
                }
                Err(why) => {
                    let d = format!("{}:{mode_name}/{slot}: {why}", self.ops[ti].char_id);
                    self.refuse(crate::backend::Mech::OperatorHitTiming, d);
                    { return false; }
                }
            }
        }
        {}
        {
            //  L87-94 -> AbilityStandard.CastToTarget: use the
            // existing per-instance component subscriber host.
            let epoch = self.node_refusal_epoch;
            self.comp_cast_event(uid, if self.world.op_state[u] == OP_COMBAT {2} else {1}, 2);
            if self.node_refusal_epoch != epoch || !self.world.alive[u] {return false;}
        }
        let range_skill = self.begin_next_attack_range(uid);
        if self.world.op_state[u] == OP_COMBAT { self.world.esm[u].combat_cd = atk.timer.period; } else { atk.timer.next(); }
        if self.op_attack_start_frame.len() <= u { self.op_attack_start_frame.resize(u + 1, None); }
        self.op_attack_start_frame[u] = Some(self.frame);
        self.world.attack[u] = Some(atk);
        let (sp_pre, sp_post) = {
            let sp = self.skill_state(uid).map_or(Fp::ZERO, |s| s.sp);
            (sp, sp)
        };
        let hint = if S::ENABLED { Some(Box::new(self.attack_hint(uid))) } else { None };
        self.emit(Kind::AttackStart, Some(src), Some(dst), || Payload::Attack { interval, sp_pre, sp_post, skill: skill || range_skill, scale, times, targets: n_targets, hint });
        self.ability_group_attack_started(uid);
        {}
        match cast {
            Some((tm, dur, pre)) => {
                // C18 (`2`): a MultiMeleeAttack's later spells.
                let st = if let Some((count, delta)) = replacement_profile.as_ref().and_then(|p|p.ranged_repeat) {
                    // MultiRangedAttack 16287: each later spell waits delta *
                    // m_animScale produced by UpdatePlaybackSpeed.
                    let anim_scale=tm.simple_anim_scale(interval).expect("preflight ordinary animation scale");
                    (1..=count).map(|n|pre + delta.mul(anim_scale).mul(Fp::from_int(n as i64))).collect()
                } else { tm.spell_times_first(interval, first_attack) };
                let mut more: Vec<Fp> = if replacement_profile.as_ref().is_some_and(|p| p.ranged_repeat.is_some()) {
                    let mut more = Vec::with_capacity(st.len());
                    let mut prev = pre;
                    for t in &st {
                        more.push((*t - prev).max(Fp::ZERO));
                        prev = *t;
                    }
                    more
                } else { crate::attack_timing::spell_event_waits(pre, &st, self.dt) };
                more.reverse();
                let again = if more.is_empty() { None } else {
                    let mut next = hit.clone();
                    next.recover_sp = false; // EachSpell callback has no SP controller.
                    Some(next)
                };
                if more.len() == 1 {
                    self.defer_mode_active_buffs(uid, &mut hit.cc);
                }
                // P3 D5: the strike frame's clip time (the clip plays at
                // 1 / m_animScale, UpdatePlaybackSpeed ).
                match tm.simple_anim_scale(interval).filter(|s| pre > Fp::ZERO && *s > Fp::ZERO) {
                    Some(s) => {
                        let wait = tm.pre_wait(interval, first_attack, pre, self.dt);
                        let frames = crate::g3f::round_fp_to_i32(wait.div(self.dt)).max(0) as u32;
                        self.op_cast_clip_time.insert(uid, (wait.div(s).as_f32(), self.frame + frames, self.dt.div(s).as_f32()));
                    }
                    None => { self.op_cast_clip_time.remove(&uid); }
                }
                let mut c = OpCast { cached_duration:dur,reset_cd_strategy:end_reset_strategy,cast_mode:self.world.comp[u].as_ref().map(|s|s.mode),state: self.world.op_state[u], slot: if self.world.op_state[u] == OP_COMBAT {2} else {1}, replacement: { consumed.map(|b| (b, replacement_profile.as_ref().is_some_and(|p| p.recover_target_dead))) }, spells_done: 0, allow_no_target: end_allow_no_target, finish_reason: 0, cast_left: dur, hit_left: if pre > Fp::ZERO { tm.pre_wait(interval, first_attack, pre, self.dt) } else { pre }, escape: tm.escape, hit: Some(hit), more, again, strike_co: None, strike_due: false, end_due: false, charge: false };
                self.passive_talent_cast_start(uid);
                if pre <= Fp::ZERO {
                    // 假设： a zero pre-delay spells in the cast frame.
                    let epoch=self.node_refusal_epoch;
                    self.op_spell(uid, &mut c);
                    if self.node_refusal_epoch!=epoch {return false;}
                    if !self.world.alive[u] {
                        self.finish_replacement_cast(uid, &mut c, 2);
                        return false;
                    }
                }
                if c.cast_left > Fp::ZERO {
                    // StartCoroutine: the cast's pre/post-delay waits.
                    c.strike_co = Some(self.queue_strike_coroutine(crate::common_ability::NativeCoroutineTarget::OperatorStrike(uid)));
                    self.world.op_cast[u] = Some(c);
                } else {
                    let reason = c.finish_reason;
                    self.finish_replacement_cast(uid, &mut c, reason);
                    {}
                }
            }
            None => {
                self.op_deliver(uid, hit);
            }
        }
        true
    }

    /// C17 / C18: the cast's due spell. No valid target (`OnSpellStart`
    /// : FinishIfNot(2)) ends the cast now; else a MultiMeleeAttack
    /// with spells left (`CheckAnotherSpell`) waits for the next one
    /// (`OnWaitForTriggerDelta`) -- at least the next frame 假设：.
    fn op_spell(&mut self, uid: Uid, c: &mut OpCast) {
        let Some(h) = c.hit.take() else { return };
        if c.charge {
            // P3 mystic: the charge action's spell (mystic_charge.rs).
            self.mystic_charge_spell(uid);
            c.spells_done += 1;
            return;
        }
        // ExecuteSpell: DoCastOnTargets (slot 91) without a target
        // -> DoOnHasNoTarget (slot 85), which ends the cast with
        // FinishIfNot(3) only when !get_allowNoTarget (slot 18); otherwise
        // the spell runs empty and the cast goes on (no reason-3 cooldown
        // reset). P3 c5-lava: the 573 cast's gopro leaves at 593, the
        // 598 strike finds nothing and the device stays in ATTACK to 661.
        if !self.op_deliver_in_slot(uid, h, Some(c.slot)) && !c.allow_no_target {
            c.finish_reason = 3; // Ability.FinishReason.TARGET_DEAD
            c.cast_left = Fp::ZERO;
            return;
        }
        c.spells_done += 1;
        if let Some(d) = c.more.pop() {
            c.hit_left += d;
            c.hit = c.again.clone();
        }
    }

    /// P3 D14: one MoveNext of the cast's pre-delay coroutine in the shared
    /// FIFO phase. The due spell runs here; a spell without a valid target
    /// ends the cast (FinishIfNot) and the finish callback may chain the next
    /// attack in the same frame ( L55-83), as in the unit tick. A
    /// dead owner or a replaced cast drops the wait (the ability stopped).
    pub(crate) fn operator_strike_tick(&mut self, id: u64, owner: Uid) {
        let u = owner as usize;
        if !self.world.alive[u] { return; }
        let Some(mut c) = self.world.op_cast[u].take() else { return };
        if c.strike_co != Some(id) || !(c.strike_due || c.end_due) {
            self.world.op_cast[u] = Some(c);
            return;
        }
        if c.strike_due {
            c.strike_due = false;
            let epoch = self.node_refusal_epoch;
            self.op_spell(owner, &mut c);
            if self.node_refusal_epoch != epoch { return; }
            if !self.world.alive[u] {
                self.finish_replacement_cast(owner, &mut c, 2);
                return;
            }
        }
        c.end_due = false;
        if c.cast_left > Fp::ZERO {
            self.world.op_cast[u] = Some(c);
            return;
        }
        let reason = c.finish_reason;
        let finish_epoch = self.node_refusal_epoch;
        self.finish_replacement_cast(owner, &mut c, reason);
        if self.node_refusal_epoch != finish_epoch { return; }
        let same = self.world.op_state[u] == c.state && self.world.alive[u];
        if reason == 1 || !same { return; }
        match self.character_attack_ready(owner) {
            Ok(ready) if crate::character_attack_flow::may_chain(reason, same, ready) => {}
            Ok(_) => return,
            Err(why) => { self.refuse(crate::backend::Mech::OperatorHitTiming, why); return; }
        }
        self.operator_attack_enter(owner);
    }

    /// The spell of an operator normal attack (the hits on its targets);
    /// C17 runs it at the cast's pre-delay. False when no target is valid
    /// any more (`OnSpellStart`: FinishIfNot(2), no spell): the
    /// targets fixed at the cast start that are still alive, or with
    /// `_selectTargetTiming` 1 a new search (none -> Finish(3)).
    pub(crate) fn finish_replacement_cast(&mut self, uid: Uid, c: &mut OpCast, reason: u8) {
        let controlled=true;
        {
            //  L55-67: escape end precedes OnAfterAttack; actual
            // cast-end subscribers run before the state finish delegate.
            let epoch=self.node_refusal_epoch;
            self.comp_cast_event(uid,c.slot,3);
            if self.node_refusal_epoch!=epoch {return;}
            self.passive_talent_cast_end(uid);
            if self.world.comp[uid as usize].as_ref().map(|s|s.mode)==c.cast_mode {
                if let (Some(strategy),Some(attack))=(c.reset_cd_strategy,self.world.attack[uid as usize].as_mut()){
                    if c.slot==2 {
                        let cd=self.world.esm[uid as usize].combat_cd;
                        if crate::ability_cooldown::needs_reset(strategy,c.cached_duration,attack.timer.period,cd,self.dt){self.world.esm[uid as usize].combat_cd=Fp::ZERO;}
                    } else if crate::ability_cooldown::needs_reset(strategy,c.cached_duration,attack.timer.period,attack.timer.remaining,self.dt){attack.timer.remaining=Fp::ZERO;}
                }
                // Ability.UpdateCooldownWhenFinish (after OnCastEnd,
                // resetCd false): reason 3 while CheckAtPreCastPhase
                //  (spellCnt == 0) -> PeriodicTimer.Reset(false), the
                // attack is ready again. A spell with no target gets here via
                // ExecuteSpell -> DoOnHasNoTarget
                // (!allowNoTarget: FinishIfNot(3, false)). P3 c6-orchid: the
                // target escaped during the cast, the device leaves ATTACK at
                // the strike frame 1080 (callback: search fails, escape over).
                if reason==3&&c.spells_done==0 {
                    if c.slot==2 {self.world.esm[uid as usize].combat_cd=Fp::ZERO;}
                    else if let Some(attack)=self.world.attack[uid as usize].as_mut(){attack.timer.remaining=Fp::ZERO;}
                }
            }
            self.world.op_exit_at[uid as usize]=self.play_time+c.escape;
        }
        self.finish_next_attack_range(uid, "next_attack_interrupted");
        self.operator_after_attack(uid,c.replacement.take(),c.spells_done,reason);
    }

    ///  L34-98 / ReplacementSkill L58-80: shared actual
    /// after callbacks, also called when CastToTarget returns false. A failed
    /// cast has no OpCast/finish delegate and must not invent either one.
    pub(crate) fn operator_after_attack(&mut self,uid:Uid,replacement:Option<(crate::buff::BuffUid,bool)>,spells_done:u32,reason:u8) {
        self.runtime_module_after_attack(uid);
        let epoch=self.node_refusal_epoch;
        if let Some((binding, recover)) = replacement {
        let cost = self.world.op[uid as usize].as_ref().and_then(|o| self.ops[o.template as usize].skill.as_ref()).map(|s| s.sp_cost);
        self.remove_buff(binding, "replacement_finish");
        // This graph-less internal handle stands for the replacement binding,
        // not a native buff whose OnFinish waits for container cleanup.
        // BasicSkill.OnCastFinish reopens recovery in this callback itself.
        if self.skill_state(uid).is_some_and(|s| s.active == Some(binding)) {
            self.on_buff_finished(binding, "replacement_finish");
        }
        if self.node_refusal_epoch!=epoch {return;}
        if reason == 3 && spells_done == 0 && recover {
            if let Some(cost) = cost { self.node_modify_sp(uid, cost, true); }
        }
        }
        {
            //  L94-98 -> Buff L45-49, event23. The
            // compiler rejects consumers needing an unavailable ability context.
            self.run_owner_event(uid,crate::nodes::Ev::AfterAttack,None);
        }
        self.ammo_after_attack(uid);
    }

    pub(crate) fn replacement_target_list(&mut self, owner: Uid, input: Uid, spec: &crate::replacement::TargetSpec) -> Result<Vec<Uid>,String> {
        let mut targets = if let Some(selector)=spec.selector.as_ref() {
            let centre=match spec.source {1=>owner,2=>input,n=>return Err(format!("replacement target source {n} host pending"))};
            self.find_selector_targets_rng(owner,centre,selector,&[])?
        } else {Vec::new()};
        // Native Contains preserves an existing target's position. Only a
        // missing live input replaces the final selected entry (RemoveAt).
        if spec.always_include && self.world.alive[input as usize] && !targets.contains(&input) {
            targets.pop();
            targets.push(input);
        }
        Ok(targets)
    }

    /// [STUB OnAbilitySpell] Once per real ordinary attack spell, after its
    /// actual ammo consumption and before per-target packets/projectile launch.
    /// Damage packets and attached effects do not manufacture another spell.
    pub(crate) fn normal_spell_observers(&mut self,uid:Uid,targets:&[Uid]){
        self.shadow54_spell(uid,targets);
        self.rosmon54_spell(uid,targets);
        self.remaining54_spell(uid,targets);
        self.equipment_wave47_spell(uid);
        self.equipment_attack_normal_spell(uid,targets);
        self.small_b_first_summon_spell(uid,targets);
        self.equipment_mode_normal_spell(uid,targets);
    }
    pub(crate) fn op_deliver(&mut self, uid: Uid, h: OpHit) -> bool {
        let delivered = self.op_deliver_in_slot(uid,h,None);
        self.ammo_after_attack(uid);
        delivered
    }

    fn op_deliver_in_slot(&mut self, uid: Uid, h: OpHit, casting_slot:Option<u8>) -> bool {
        let echo=h.clone();let delivered=self.op_deliver_in_slot_body(uid,h,casting_slot);
        if delivered{self.phoenix54_normal_replay(uid,echo);}delivered
    }
    fn op_deliver_in_slot_body(&mut self, uid: Uid, h: OpHit, casting_slot:Option<u8>) -> bool {
        let u = uid as usize;
        let atk = self.world.attack[u].expect("attack comp");
        let OpHit { recover_sp, selector: _, replacement_targets, input_target, mut targets, times, scale, dtype, mut healer, mut cc, proj, reselect, area } = h;
        let mut dtype=self.small_a_physical_dtype(uid,dtype,recover_sp&&!healer);
        let mut proj=proj.map(|p|self.small_a_projectile(uid,p));
        if reselect.is_some() && replacement_targets.is_some() {
            match self.replacement_target_list(uid,input_target,replacement_targets.as_ref().unwrap()) {
                Ok(found) => targets=found,
                Err(why) => { self.refuse(crate::backend::Mech::AttackCastTiming,why); return false; }
            }
        } else { match reselect {
            Some(0) => {
                let sel = if healer { self.select_heal_target(uid) } else { self.select_operator_target(uid) };
                targets = sel.map(|s| vec![s.0]).unwrap_or_default();
            }
            Some(n) => targets = self.select_operator_targets(uid, n),
            None => targets.retain(|&t| self.world.alive[t as usize]),
        }}
        // [STUB Blessing/Heal] Literal attack-to-heal traits also apply to
        // ordinary typed delivery callers. A cached enemy target list from
        // before the skill transition cannot receive a HEAL damage packet.
        if recover_sp&&self.support_blessing_heal(uid){
            healer=true;dtype=crate::data::DamageType::Heal;
            let count=self.support_trait(uid).map_or(1,|p|p.targets);
            targets=self.select_heal_targets(uid,count).into_iter().map(|x|x.0).collect();
        }
        if recover_sp && !healer { self.passive_attack_targets(uid, &mut targets); self.misc_attack_targets(uid,&mut targets); self.equipment_talent_attack_targets(uid,&mut targets); }
        if targets.is_empty() && !replacement_targets.as_ref().is_some_and(|s|s.allow_no_target) {
            return false;
        }
        if healer && targets.len()==1 { targets=self.support_heal_targets(uid,targets[0]); }
        if healer {
            let count=self.equipment_mode_extra_heal_targets(uid,targets.len());
            if count>targets.len(){for (t,_,_,_) in self.select_heal_targets(uid,count){if !targets.contains(&t){targets.push(t);}if targets.len()>=count{break;}}}
        }
        if recover_sp&&healer {self.equipment_wave48_c_heal_targets(uid,&mut targets);}
        if !healer { targets=self.support_attack_targets(uid,targets); self.support_attack_begin(uid); }
        if let Some(a) = area.as_deref().filter(|_|!self.trait_combat_runtime.ordinary.contains(&uid)) {
            targets = self.area_melee_targets(uid, targets[0], a);
        }
        if recover_sp&&!healer&&area.is_none(){
            if let Some(splash)=self.trait_summon_splash(uid,&targets){targets=splash;dtype=crate::data::DamageType::Physical;proj=None;}
        }
        //  L77-100: validate/reselect targets BEFORE spell event4.
        let slot=casting_slot.filter(|_|true);
        if slot.is_some(){
            if let Err(why)=self.native_burst_spell_before_count(uid){self.refuse(crate::backend::Mech::AttackCastTiming,why);return false;}
        }
        if let Some(s)=slot {
            let epoch=self.node_refusal_epoch;
            self.comp_cast_event(uid,s,4);
            if self.node_refusal_epoch!=epoch {return false;}
            if !self.world.alive[u] {return true;}
        }
        if !healer {self.sandbox54_attack_targets(uid,&mut targets);}
        // OnSpellStart: an attack/heal ability with no cast target
        // still reaches first-spell slot97 when canCastWithNoTarget is true.
        if recover_sp {
            self.lifecycle_signal(uid,super::relic_buff_lifecycle::Signal::Spell);
            let ammo_target = targets.first().copied().unwrap_or(input_target);
            self.ammo_on_spell(uid, ammo_target, healer);
            if !healer{self.normal_spell_observers(uid,&targets);}
        }
        // Authored BuffWhenCastOnSameTarget (Limbus rows; none in a vanilla battle): once per cast, before its
        // damage, on the cast's targets (operator_buffs.rs operator_cast_on_same_target).
        if !healer {self.operator_cast_on_same_target(uid, targets.first().copied(), targets.len());}
        let literal_trait = recover_sp && !healer && self.trait_combat_runtime.ordinary.contains(&uid);
        // Literal area/chain packets own their target list; retain all ordinary
        // damage/talent callbacks, but do not run a second prefab splash plan.
        let proj = if literal_trait { None } else { proj };
        let times = if literal_trait && self.trait_combat_plan(uid).is_some_and(|p|p.kind==crate::trait_combat::Kind::Double) { times * 2 } else { times };
        let times=times*self.equipment_wave48_a_attack_times(uid,recover_sp&&!healer);
        let small_times=if recover_sp{self.small_a_before_spell(uid,&targets,healer)}else{1};
        let (idle_scale,idle_cc)=if recover_sp&&!healer{self.equipment_next_prepare(uid)}else{(Fp::ONE,vec![])};
        let small_scale=self.small_a_proc_scale(uid).mul(idle_scale);
        let small_pen=self.small_a_penetration(uid,dtype,recover_sp);
        let mut cc=cc;cc.extend(idle_cc);
        if recover_sp{cc.extend(self.small_a_proc_cc(uid));}
        if recover_sp&&!healer{self.small_b_splash_begin(uid,targets.len());}
        let (misc_times,misc_scale)=if recover_sp{self.misc_before_spell(uid,healer)}else{(1,Fp::ONE)};
        let misc_scale=misc_scale.mul(if recover_sp{self.small_b_spell_scale(uid,targets.first().copied().unwrap_or(input_target),healer)}else{Fp::ONE});
        let (small_c_scale,small_c_force)=if recover_sp&&!healer{self.small_c_spell(uid,&mut targets,&mut cc)}else if !healer&&casting_slot.is_some(){self.small_c_later_spell(uid,&mut targets,&mut cc)}else{(Fp::ONE,None)};
        let misc_scale=misc_scale.mul(small_c_scale);
        let base_pen = self.terrain_penetration(uid,dtype) + atk.penetrate_fixed + self.ammo_penetration(uid);
        if !healer && self.deliver_ranged_extra_next(uid,&targets) {
            if recover_sp {self.passive_after_spell(uid);self.gain_sp(uid,2);}
            self.equipment_wave48_c_chain_end(uid);
        if let Some(s)=slot {self.comp_cast_event(uid,s,5);}
            return true;
        }
        let trait_packets = if literal_trait { self.trait_combat_packets(uid,&targets) }
            else if !healer && recover_sp { targets.iter().map(|&t|(t,self.trait_scatter_scale(uid,t))).collect() }
            else { targets.iter().map(|&t|(t,Fp::ONE)).collect() };
        // [STUB OnSpell] Post-attack talent callbacks receive the actual
        // distinct contacts of an area/chain attack, not just its first aim.
        let mut small_targets=Vec::new();for &(target,_) in &trait_packets{if !small_targets.contains(&target){small_targets.push(target);}}
        let scale=scale.mul(if !healer{self.equipment_trait_splash_scale(uid,trait_packets.len())}else{Fp::ONE});
        for (jump, (t, trait_scale)) in trait_packets.into_iter().enumerate() {
            let scale = scale.mul(trait_scale);
            let scale = if healer {
                let chain=self.support_trait(uid).filter(|p|p.kind==crate::trait_support::Kind::Chain);
                let mut k=if self.support_kind(uid,crate::trait_support::Kind::FarHeal){Fp::ONE}else{self.support_heal_scale(uid,t)};
                if let Some(p)=chain {k=k.mul(self.equipment_wave48_c_chain_scale(uid,t,jump,p.value));}
                scale.mul(k)
            } else {scale};
            let (scale, dtype, extra_times) = if recover_sp { self.passive_attack_values(uid, t, scale, dtype) } else { (scale, dtype, 1) };
            for _ in 0..times * extra_times * misc_times * small_times {
                if !self.world.alive[t as usize] || !self.world.alive[u] {
                    break;
                }
                if !healer{self.ability_cast_target_event(uid,t,Some(input_target));}
                let scale = scale.mul(small_scale).mul(misc_scale).mul(self.ammo_scale_for_target(uid, t, healer)).mul(self.ability_group_sleep_scale(uid,t));
                let scale = if !healer && self.skill_state(uid).is_some_and(|s|s.active.is_some()) {scale.mul(self.equipment_skill_damage_scale(uid))} else {scale};
                let a = self.world.stats[u].atk.mul(scale);
                if healer {
                    match &proj {
                        Some(ps) => {
                            let pl = crate::systems::projectile::Payload::Packet { element: None, atk: self.packet_atk(scale, a, false), dtype, penetrate_ratio: Fp::ZERO, penetrate_fixed: Fp::ZERO, heal: true, enemy_callbacks: false, own_buffs: None, attachment: false };
                            self.spawn_unit_projectile(ps.clone(), uid, t, pl);
                        }
                        None => {
                            // AbilityStandard.OnCastOnTarget runs AbilityAttachment.Apply (L70) before the cast actions for
                            // a heal cast too: the authored operator attachments (Limbus rows; none in a vanilla battle) apply here.
                            self.operator_attachments_hit(uid, t, 1);
                            self.equipment_wave48_c_normal_heal(uid, t, a);
                            self.support_normal_heal(uid,t);
                            self.misc_talent_normal_heal(uid,t,a);
                            self.ammo_after_heal(uid, t);
                        }
                    }
                    continue;
                }
                // C4 conditional talents: atk scale vs this target, fixed penetration.
                let (a, pf, live_scale) = match self.cond_attack(uid, t, dtype) {
                    Some((k, p)) => (if k == Fp::ONE { a } else { a.mul(k) }, base_pen + p, scale.mul(k)),
                    None => (a, base_pen, scale),
                };
                match &proj {
                    Some(ps) => {
                        let pl = crate::systems::projectile::Payload::Packet { element: None, atk: self.packet_atk(live_scale, a, false), dtype, penetrate_ratio: atk.penetrate_ratio + small_pen + self.attacker_pen_ratio(uid, dtype), penetrate_fixed: pf, heal: false, enemy_callbacks: false, own_buffs: None, attachment: true };
                        let release = (recover_sp && jump == 0).then(|| pl.clone());
                        // Overlay event0 actions replace the normal projectile damage node.
                        let payload = if ps.actions.is_empty() {
                            pl
                        } else {
                            crate::systems::projectile::Payload::Actions
                        };
                        self.spawn_unit_projectile(ps.clone(), uid, t, payload);
                        self.tag_projectile_cc(&cc);
                        self.small_c_tag_projectile(small_c_force);
                        if let Some(pl) = release { self.mystic_charge_release(uid, ps, t, pl, &cc, small_c_force); }
                    }
                    None => {
                        self.equipment_native_ability_hit(uid,t);
                        // AbilityStandard.OnCastOnTarget: AbilityAttachment.Apply
                        // (L70) precedes the cast actions (L125) -- see packet_hit.
                        if !literal_trait { self.trait_slow_hit(uid,t); }
                        if !cc.is_empty() { self.apply_hit_buffs_before_actions(uid, t, &cc); }
                        self.packet_split = self.op_split_damage.get(&uid).copied();
                        self.deal_normal_damage_ex(uid, t, a, dtype, atk.penetrate_ratio + small_pen + self.attacker_pen_ratio(uid, dtype), pf,false);
                        self.packet_split = None;
                        self.comp_on_attack_hit_attachments(uid,t);
                        if literal_trait { self.trait_combat_hit(uid,t,a,dtype); }
                        if let Some(force)=small_c_force{self.literal_cc_shift(uid,t,force,false);}
                        self.active_lp_core_hit(uid,t);
                        if !cc.is_empty() {
                            self.apply_hit_cc(uid, t, &cc);
                        }
                        self.ammo_on_hit(uid, t);
                    }
                }
            }
        }
        if recover_sp&&!healer{self.trait_summon_after_spell(uid,&small_targets);}
        if recover_sp{self.small_a_after_spell(uid,&small_targets,healer);self.equipment_next_spell(uid,&small_targets,healer);}
        if recover_sp && !healer { self.deliver_next_attack_range(uid); }
        if recover_sp {
            self.passive_after_spell(uid);
            self.gain_sp(uid, 2);
        }
        self.equipment_wave48_c_chain_end(uid);
        if let Some(s)=slot {self.comp_cast_event(uid,s,5);}
        true
    }

    /// Review round 4 AbilityStandard.UpdateTargets case 3
    /// (INPUT_POINT): every live unit passing the selector within the circle
    /// around the input target's position, ascending uid 假设：;
    /// `_alwaysIncludeTarget`: the input target, when missing, replaces the
    /// last entry and is appended. The input target is the one M1's
    /// normal-attack selection holds at the spell (A-9405).
    pub(crate) fn area_melee_targets(&self, uid: Uid, input: Uid, a: &crate::area_melee::AreaMelee) -> Vec<Uid> {
        // A7 FROM_OWNER over AutoLoadBoxRange (blastcasters): every unit the
        // selector passes inside the owner's attack range boxes, the same
        // overlap as its SelectorTrigger's search; ascending uid 假设：.
        if a.own_range {
            let mut v: Vec<Uid> = self.live_enemies.iter().chain(self.live_ops.iter()).copied()
                .filter(|&x| self.world.alive[x as usize] && self.env_target_allowed(uid,x) && self.passes(uid, x, a.filter) && self.op_ordinary_range_contains(uid, x))
                .collect();
            v.sort_unstable();
            v.dedup();
            if self.act41_query_failed(){return Vec::new();}
            return v;
        }
        //  case 2 (INPUT_TARGET): FindTargets only with a valid input target.
        if a.needs_input && !self.world.alive[input as usize] { return Vec::new(); }

        let point = self.world.pos[input as usize];
        let mut v: Vec<Uid> = self.live_enemies.iter().chain(self.live_ops.iter()).copied()
            .filter(|&x| self.world.alive[x as usize] && self.env_target_allowed(uid,x) && self.passes(uid, x, a.filter) && crate::route::distance(point, self.world.pos[x as usize]) <= a.radius)
            .collect();
        v.sort_unstable();
        v.dedup();
        if a.include_input && self.world.alive[input as usize] && !v.contains(&input) {
            v.pop();
            v.push(input);
        }
        if self.act41_query_failed(){return Vec::new();}
        v
    }

    /// `MedicHeal` target: injured live operators in range, plus full-HP
    /// abnormal targets under the ammo rule; lowest hp ratio first (abnormal
    /// first for that rule), ties -> lower uid 假设：. Returns the same
    /// tuple as `select_operator_target` (key = hp ratio).
    pub(crate) fn select_heal_target(&self, op: Uid) -> Option<(Uid, u32, Fp, bool)> {
        self.select_heal_targets(op,1).into_iter().next()
    }
    pub(crate) fn select_heal_targets(&self, op: Uid, limit:usize) -> Vec<(Uid,u32,Fp,bool)> {
        let mut picked:Vec<(Uid,u32,Fp,bool)>=(||{
        let comp = self.world.op[op as usize].as_ref().expect("operator comp");
        let w = self.level.width;
        let mut eligible:Vec<(bool,bool,Fp,Uid)>=Vec::new();
        let mut n = 0u32;
        for &a in &self.live_ops {
            if !self.env_target_allowed(op,a){continue;}
            if (self.world.side[a as usize] != self.world.side[op as usize] || self.world.unit_meta[a as usize].category & 1 == 0) { continue; }
            let au = a as usize;
            let Some(c) = self.world.op[au].as_ref().map(|o| o.tile) else { continue };
            if !self.world.alive[au] || c.row < 0 || c.col < 0 || c.row >= self.level.height || c.col >= w { continue; }
            let bit = (c.row * w + c.col) as usize;
            if !self.support_heal_allowed(Some(op),a) {continue;}
            let special = self.ammo_abnormal_heal_target(op, a);
            if (!self.passive_token_range(op,a) && comp.range_bits.get(bit / 64).is_none_or(|bits| bits & (1u64 << (bit % 64)) == 0)) || self.world.hp[au] >= self.world.stats[au].max_hp && special != Some(true) && !self.support_full_hp_target(op,a) {
                continue;
            }
            // C14 (`2`): isAllyTargetFree (flag 15) and
            // HEAL_FREE (7) fail a same-side heal target.
            if self.world.abnormal[au] & (crate::buff::ABN_ALLY_TARGET_FREE | crate::buff::ABN_HEAL_FREE) != 0 && !self.small_b_token_healer(op,a) {
                continue;
            }
            n += 1;
            let ratio = self.world.hp[au].div(self.world.stats[au].max_hp);
            let key = (self.small_b_heal_preference(op,a)&&self.passive_talent_heal_preference(op,a),special == Some(false), ratio, a);
            eligible.push(key);
        }
        eligible.sort();eligible.into_iter().take(limit).map(|(_,_,r,a)|(a,n,r,false)).collect()

        })();
        if self.act41_query_failed(){return Vec::new();}
        picked.retain(|entry|self.env_target_allowed(op,entry.0));picked
    }

    /// Heal packet: hp += amount, capped at max_hp; event `heal`.
    pub fn heal(&mut self, src: Uid, dst: Uid, amount: Fp) {
        if src!=dst && self.world.abnormal[dst as usize]&crate::buff::ABN_HEAL_FREE!=0 && !self.small_b_token_healer(src,dst) {return;}
        let pre=self.world.hp[dst as usize];
        self.heal_from(Some(src), dst, amount);
        if self.world.alive[dst as usize]{self.misc_talent_heal(src,dst,pre);}
        self.small_a_on_heal(src,dst);
        self.passive_on_heal(src,dst);
    }

    /// C19: `heal` whose source may be none; with `1` the heal
    /// modifier runs ON_BEFORE_APPLYING_MODIFIER / ON_APPLIED_MODIFIER on
    /// the target (Entity.ApplyModifier; DoApplyModifier
    /// : hp += delta, the cap at max hp is M1's).
    pub(crate) fn heal_from(&mut self, src: Option<Uid>, dst: Uid, amount: Fp) {
        self.heal_ex(src, dst, amount, false);
    }

    /// C19: `heal_from`; `skip_events` = shared flag SKIP_MODIFIER_EVENT
    /// (Entity.ApplyModifier skips both modifier events).
    pub(crate) fn heal_ex(&mut self, src: Option<Uid>, dst: Uid, amount: Fp, skip_events: bool) {
        if !self.support_heal_allowed(src,dst) && !(skip_events && src.is_some_and(|o|self.support_kind(o,crate::trait_support::Kind::Bard))) {return;}
        if !self.small_b_heal_allowed(src,dst)||!self.active_field_can_affect(src,dst)||!self.small_c_heal_allowed(src,dst){return;}
        let amount=amount.mul(self.equipment_next_heal(src,skip_events)).mul(self.active_field_heal_scale(src,dst)).mul(self.equipment_heal_scale(src,dst)).mul(self.equipment_talent_heal_scale(dst)).mul(self.equipment_attack_heal_scale(dst)).mul(self.equipment_token_host_heal_scale(dst)).mul(self.equipment_trait_heal_scale(dst));
        let amount=if skip_events {amount.mul(self.relic_recovery_scale(dst))}else{amount};
        let bypass_far=src.is_some_and(|o|self.support_take_far_bypass(o));
        let amount=if !skip_events && !bypass_far {src.filter(|&o|self.support_kind(o,crate::trait_support::Kind::FarHeal)).map_or(amount,|o|amount.mul(self.support_heal_scale(o,dst)))}else{amount};
        let refusal_epoch=self.node_refusal_epoch;
        let d = dst as usize;
        if !self.world.alive[d] {
            return;
        }
        if self.instant_special_convert_heal(src, dst, amount) { return; }
        // ApplyModifier L64-68 also guards ordinary heal packets.
        if self.modifier_is_cancelled(false,amount){return;}
        let modp = !skip_events;
        let info = crate::systems::nodes::ModInfo { attack_type: None, damage: false, heal: true, dtype: crate::data::DamageType::Heal, value: amount, cancelled: false, shared: 0, ignore_for_sp: false };
        if modp {
            self.modifier_event(crate::nodes::Ev::BeforeApplyingModifier, src, dst, info);
            if !self.world.alive[d] || self.node_refusal_epoch!=refusal_epoch {
                return;
            }
        }
        // C31: Entity.ApplyModifier runs the source's ON_OUTPUT_MODIFIER
        // for heals too (damage.rs runs it for damage packets). Heals run
        // it for fan-row buffs only, so native lists keep their frames.
        let info = match src {
            Some(o) if modp && self.fan_rows_present && self.graph_ev_mask & crate::nodes::ev_bit(crate::nodes::Ev::OutputModifier) != 0 => {
                self.fan_rows_only = true;
                let out = self.damage_modifier_owner_event(o, src, dst, info, crate::nodes::Ev::OutputModifier, 0);
                self.fan_rows_only = false;
                out
            }
            _ => info,
        };
        if !self.world.alive[d] || self.node_refusal_epoch!=refusal_epoch { return; }
        // _OnApplyingModifier L50-88: a heal also dispatches
        // event6 before applying HP, including an eventual zero effective heal.
        // ApplyModifier L71-101: SKIP omits the entire callback phase.
        let info = if modp { self.applying_modifier_event(src, dst, info, 0) } else { info };
        if !self.world.alive[d] || self.node_refusal_epoch!=refusal_epoch { return; }
        //  L104-108 rereads the current value after callbacks.
        if self.modifier_is_cancelled(info.cancelled,info.value){return;}
        let amount = info.value.mul(self.small_b_heal_scale(src,dst)).mul(self.healing_received_scale(dst)).mul(self.fan_heal_scale(dst)).mul(self.aura_heal_scale(dst)).mul(self.global_talent_heal_scale(src)).mul(self.small_a_heal_scale(dst));
        let amount=amount.mul(self.small_c_heal_scale(src,dst));
        let pre = self.world.hp[d];
        let post = (pre + amount).min(self.world.stats[d].max_hp);
        self.world.hp[d] = post;
        self.equipment_talent_healed(src,dst,post-pre);
        self.dynamic_overheal(dst,(pre+amount-self.world.stats[d].max_hp).max(Fp::ZERO));
        self.relic_overheal(dst,(pre+amount-self.world.stats[d].max_hp).max(Fp::ZERO));
        if modp {self.small_b_overheal(dst,(pre+amount-self.world.stats[d].max_hp).max(Fp::ZERO));}
        // [STUB FeverCommonBehaviour] Count a successful heal of a band member.
        if post>pre{if let Some(o)=src{self.aura_healed(o,dst);}}
        let s = src.map(|x| self.world.uref(x));
        let t = self.world.uref(dst);
        self.emit(Kind::Heal, s, Some(t), || {
            let f = |v: Fp| serde_json::json!((v.to_f64() * 1_000_000.0).round() / 1_000_000.0);
            let mut logic = serde_json::Map::new();
            logic.insert("amount".into(), f(post - pre));
            logic.insert("raw".into(), f(amount));
            logic.insert("effect".into(), serde_json::json!(if skip_events { "recovery" } else { "heal" }));
            let mut a = serde_json::Map::new();
            a.insert("hp".into(), f(pre));
            let mut b = serde_json::Map::new();
            b.insert("hp".into(), f(post));
            b.insert("hp_raw".into(), serde_json::json!(post.raw()));
            Payload::Raw { logic, pre: a, post: b }
        });
        self.stats_heal(src, post - pre);
        if modp {
            self.applied_modifier_delta(src,dst,info,crate::enemy_damage_event_hosts::ModifierTarget::Hp,post-pre);
        }
        if let Some(src) = src { self.healing_mode_after_heal(src, dst, amount); }
        self.recovery_after_heal(src,dst);
        if modp {self.small_b_healed(src,dst);if !self.equipment_wave48_c_reconstruct_handles(src,dst){self.small_b_reconstruct_jump(src,dst,amount);}}
        if !skip_events{self.small_c_after_heal(src,dst,amount,pre);}
    }

    /// L1 (`2`), shared by operator/enemy physical packets --
    /// `BattleFormula.CalculatePenetrateRatio`: a physical packet
    /// reads the attacker's DEF_PENETRATE attribute; the
    /// magical one reads MAGIC_RESIST_PENETRATE (type 18, not modelled: no
    /// buff of it compiles).
    pub(crate) fn attacker_pen_ratio(&self, uid: Uid, dtype: crate::data::DamageType) -> Fp {
        if dtype == crate::data::DamageType::Physical {
            self.world.attrs[uid as usize].get(Attr::DefPenetrate)
        } else {
            Fp::ZERO
        }
    }

    /// Entity.get_isDisarmed: FORCE_DISARMED (18), or DISARMED
    /// (11) without INVINCIBLE (5).
    pub(crate) fn op_is_disarmed(&self, uid: Uid) -> bool {
        let a = self.world.abnormal[uid as usize];
        a & crate::buff::ABN_FORCE_DISARMED != 0 || (a & crate::buff::ABN_DISARMED != 0 && a & crate::buff::ABN_INVINCIBLE == 0)
    }

    pub(crate) fn enemy_attack(&mut self, uid: Uid) {
        let u = uid as usize;
        let Some(e) = self.world.enemy[u] else { return };
        if self.world.abnormal[u] & (ABN_STUNNED | ABN_FROZEN | crate::buff::ABN_DISARMED_ANY) != 0 {
            return;
        }
        // [STUB CombatWrapper] Legacy ordinary entry uses the same flag31
        // rule: combat-only disarm never silences an unblocked ranged cast.
        if self.world.blocked_by[u].is_some() && self.world.abnormal[u] & crate::buff::ABN_DISARMED_COMBAT != 0 {
            return;
        }
        // C10 (backend ModeAttack): the current mode's normal attack; a mode
        // without one does not attack.
        let Some((extra_hits, split)) = self.enemy_mode_hits(uid) else { return };
        let mut atk = self.world.attack[u].expect("attack comp");
        let ready = self.tick_normal_attack(&mut atk);
        self.world.attack[u] = Some(atk);
        let ready = { self.normal_attack_ready(uid, false, true) };
        if !ready || e.apply_way == 0 {
            return;
        }
        // Blocked: attack the blocker. Otherwise ranged enemies pick the
        // last-deployed operator within rangeRadius (PRTS).
        // C11 (backend TargetFree): the blocker is skipped only when
        // INVINCIBLE (BlockedBaseSelector._ValidateWithTargetFree), range
        // candidates when isTargetFree (flags 2 / 5 / 9).
        let (free_blocked, _) = self.enemy_target_free_masks(uid);
        let (target, selector, candidates) = if let Some(b) = self.world.blocked_by[u].filter(|&b| self.world.abnormal[b as usize] & free_blocked == 0) {
            (Some(b), "blocker", 1u32)
        } else if self.world.blocked_by[u].is_some() {
            // a blocked enemy whose blocker is not selectable does not
            // switch to a range target (C1: melee attacks the blocker only)
            (None, "", 0)
        } else if e.apply_way == 2 || self.level.enemies[e.template as usize].comp.attack_tag_selectors.contains_key(&self.world.comp[u].as_ref().map_or(0,|c|c.mode)) {
            self.enemy_range_target(uid)
        } else {
            (None, "", 0)
        };
        let Some(target) = target else { return };
        self.aura_enemy_spell(uid);
        // [STUB ba.palsy] One layer interrupts one normal attack only.
        if self.element_palsy_interrupt(uid){atk.timer.next();self.world.attack[u]=Some(atk);return;}
        // T08b: a melee normal attack whose PhysicsRange object owns
        // BoxCollider2D -- PhysicsRange.CheckTargetIn tests the
        // target's world position against each collider's world bounds
        // (MapUtil.InBounds ) in the UnitMode._bodyTransform frame,
        // which Entity.SetBodyDirection rotates through
        // MapUtil.FaceTo2d by the body direction (house data:
        // data/prefab_range_colliders.json). The blocker-only *selection* is
        // M1's existing rule (A-7201); this is the range rule itself.
        if let Some(area_path) = self.level.enemies[e.template as usize].comp.attack_area.clone() {
            let inside = match crate::range_area::table().and_then(|t| t.get(&area_path)) {
                Ok(area) => {
                    let rot = crate::range_area::Area::body_rotation_deg(self.world.native_facing[u].body_direction);
                    let o = (self.world.pos[u].0.to_f64(), self.world.pos[u].1.to_f64());
                    let t = (self.world.pos[target as usize].0.to_f64(), self.world.pos[target as usize].1.to_f64());
                    area.contains(o, rot, t)
                }
                Err(err) => Err(err),
            };
            match inside {
                Ok(true) => {}
                Ok(false) => {
                    self.refuse(crate::backend::Mech::Component, format!("native melee selector {area_path}: target {} outside CheckTargetIn 0x060121a2", target as u32));
                    return;
                }
                Err(err) => {
                    self.refuse(crate::backend::Mech::Component, format!("native melee selector area: {err}"));
                    return;
                }
            }
        }
        let (src, dst) = (self.world.uref(uid), self.world.uref(target));
        self.emit(Kind::TargetSelect, Some(src), Some(dst), || Payload::Target { selector, candidates, key: Fp::ZERO, blocked_by_self: selector == "blocker" });
        atk.timer.next();
        self.world.attack[u] = Some(atk);
        let dtype = atk.damage_type;
        self.face_attack_for_slot(uid,target,self.world.blocked_by[u].is_some());
        // C12-E legacy slot: `GetCurrentAttackOrCombatAbility `
        // picks `_combat` while in combat (a blocker), else `_attack`.
        let combat = self.world.blocked_by[u].is_some();
        self.enemy_strike(uid, target, extra_hits, split, dtype, EnemyProj::Prefab, combat);
    }

    /// C10 (backend ModeAttack): (extra hits, `_splitDamage`) of the current
    /// mode's normal attack; None: the mode has none.
    pub(crate) fn enemy_mode_hits(&self, uid: Uid) -> Option<(u32, bool)> {
        let u = uid as usize;
        let e = self.world.enemy[u]?;
        let c = &self.level.enemies[e.template as usize].comp;
        if c.attack_modes.is_empty() {
            Some((c.attack_extra_hits, c.attack_split))
        } else {
            let mode = self.world.comp[u].as_ref().map(|s| s.mode as usize).unwrap_or(0);
            c.attack_modes.get(mode).copied().flatten()
        }
    }

    /// C16: the current mode's normal-attack `_atkScale` when it is not 1
    /// (CompPlan::attack_mode_scales). T11a (`A-6704`): COMBAT casts read the
    /// mode's `_combat` scale (`CompPlan::combat_mode_scales`), ATTACK casts
    /// the `_attack` one (`GetCurrentAttackOrCombatAbility `).
    pub(crate) fn enemy_mode_atk_scale(&self, uid: Uid, combat: bool) -> Option<Fp> {
        let u = uid as usize;
        let e = self.world.enemy[u]?;
        let c = &self.level.enemies[e.template as usize].comp;
        let mode = self.world.comp[u].as_ref().map_or(0,|s|s.mode);
        if let Some(scale)=c.attack_literal_scales.get(&(mode,combat)){return Some(*scale);}
        let scales = if combat {
            if c.combat_mode_scales.is_empty() { return None; }
            &c.combat_mode_scales
        } else {
            if c.attack_mode_scales.is_empty() { return None; }
            &c.attack_mode_scales
        };
        let mode = self.world.comp[u].as_ref().map(|s| s.mode as usize).unwrap_or(0);
        scales.get(mode).copied().filter(|k| *k != Fp::ONE)
    }

    /// Range target of an enemy's normal attack: the last-deployed operator
    /// within rangeRadius (PRTS); C8 SecondaryFilterAdvancedSelector
    /// (OnPostFilter, max 1 target: when some candidate passes the buff
    /// filter, only the passing candidates remain); C8
    /// AdvancedSelectorWithTagAndBuffKey ConditionFilter (strict); C11
    /// target-free candidates skipped. (target, selector name, candidates).
    pub(crate) fn enemy_range_target(&mut self, uid: Uid) -> (Option<Uid>, &'static str, u32) {
        let u = uid as usize;
        let Some(e) = self.world.enemy[u] else { return (None, "", 0) };
        if let Some(selector) = self.level.enemies[e.template as usize].comp.attack_tag_selectors.get(&self.world.comp[u].as_ref().map_or(0,|c|c.mode)).cloned() {
            return match self.find_selector_targets_rng(uid, uid, &selector, &[]) {
                Ok(targets) => (targets.first().copied(), "tag_and_buff", targets.len() as u32),
                Err(why) => { self.refuse(crate::backend::Mech::Component, why); (None,"tag_and_buff",0) }
            };
        }
        let (_, free_range) = self.enemy_target_free_masks(uid);
        let second = self.level.enemies[e.template as usize].comp.attack_second_filter.clone();
        let has = |b: &Self, o: Uid, key: &str| {
            {
                //  _CheckBuff / L110-123: Entity.ContainsBuff
                // requires the key match and Buff.get_isEnabled; an instance
                // suppressed by a higher-priority override is not a hit.
                b.buffs.contains_enabled(o, key, None)
            }
        };
        // BattleUtil.VerifyTarget L40-52 filters on
        // (Entity.get_category & TargetOptions.category) > 0; TargetOptions
        // carries the selector's own `_targetCategory`. C1-C11
        // hard-coded the DEFAULT bit.
        let category_mask = {
            self.level.enemies[e.template as usize].comp.attack_target_category.unwrap_or(1)
        };
        let mut in_range:Vec<Uid>=Vec::new();
        // TargetOptions._VerifyAdvanced: `_needProfessionMask`
        // (+0xd0) gates CheckProfessionMask (`profession & ~mask ==
        // 0`) on Character.get_data.profession (+0x70); the mask is only
        // compiled when the A-6010 host reads it.
        let profession_mask = second.as_ref().map(|f| f.profession_mask).unwrap_or(0);
        for o in self.live_ops.clone() {
            if !self.env_target_allowed(uid,o){continue;}
            let x=o as usize;
            if (!self.target_side_matches(uid, o, 2) || self.world.unit_meta[x].category & category_mask == 0) { continue; }
            if profession_mask != 0 {
                let bit = self.world.op[x].as_ref()
                    .map(|o| crate::template::profession_bit(&self.ops[o.template as usize].profession) as i64)
                    .unwrap_or(0);
                if bit & !profession_mask != 0 { continue; }
            }
            if self.world.abnormal[x]&free_range!=0 || self.healing_camouflaged(o) {continue;}
            let op=self.world.op[x].as_ref().expect("op");
            let inside={
                let key=&self.ops[op.template as usize].char_id;
                let res = if let Some(cp) = self.custom_profiles.operator(key) {
                    crate::physical_range::circles_overlap(
                        (self.world.pos[u].0.to_f64(),self.world.pos[u].1.to_f64()),
                        e.range_radius.to_f64(),
                        (self.world.pos[x].0.to_f64(),self.world.pos[x].1.to_f64()),
                        cp.collider_radius.max(0.05),
                    )
                } else {
                    crate::physical_range::overlaps_character_with_predefined(key,
                        (self.world.pos[u].0.to_f64(),self.world.pos[u].1.to_f64()),e.range_radius.to_f64(),
                        (self.world.pos[x].0.to_f64(),self.world.pos[x].1.to_f64()),true)
                };
                match res {
                    Ok(v)=>v,
                    Err(err)=>{self.refuse(crate::backend::Mech::Component,format!("native ranged candidate collider: {err}"));false}
                }
            };
            if inside {in_range.push(o);}
        }
        // [STUB AdvancedSelector] Relative-side masks also admit neutral
        // Enemy bodies ("被敌人优先攻击"). M1's literal range uses their
        // position and the attacker's authored rangeRadius; it does not
        // require an unrelated CastTile's eight-level collider inventory.
        {
            for target in self.world.registered_units.clone() {
                if !self.env_target_allowed(uid,target){continue;}
                let t=target as usize;
                if self.world.op[t].is_some() || !self.world.alive[t] || self.world.disappeared[t]
                    || !self.target_side_matches(uid,target,2) || self.world.unit_meta[t].category&category_mask==0
                    || self.world.abnormal[t]&free_range!=0 {continue;}
                if self.world.enemy[t].is_none() {
                    self.refuse(crate::backend::Mech::Component,"normal-attack non-Character target has no Enemy host".into());
                    return (None,"native_neutral_host_refused",0);
                }
                if route::distance(self.world.pos[u],self.world.pos[t]) > e.range_radius {continue;}
                if profession_mask!=0 || self.level.enemies[e.template as usize].comp.attack_height_type.is_some() {
                    self.refuse(crate::backend::Mech::Component,"non-Character profession/height target filter Host unavailable".into());
                    return (None,"native_neutral_filter_refused",0);
                }
                in_range.push(target);
            }
        }
        let in_range: Vec<Uid> = match &self.level.enemies[e.template as usize].comp.attack_buff_key_filter {
            Some((key, excluded)) => in_range.into_iter().filter(|&o| has(self, o, key) != *excluded).collect(),
            None => in_range,
        };
        // T06a AdvancedSelectorWithTileHeightType.OnPostFilter
        // L43-92: `Entity.get_rootTile` null or `Tile.get_heightType` !=
        // `_heightType` removes the candidate, before the base post filter
        // (ordering / maxNum below).
        let in_range: Vec<Uid> = match self.level.enemies[e.template as usize].comp.attack_height_type {
            Some(h) => in_range.into_iter().filter(|&o| {
                self.world.op[o as usize].as_ref().and_then(|x| self.level.tile(x.tile)).map(|t| t.height_type) == Some(h)
            }).collect(),
            None => in_range,
        };
        //  _CheckSecondFilter: case 2 SPECIFIED_FILTER_TAG reads the
        // selector's `_filterTag` through Entity.CheckHasFilterTag (the same
        // prefab filter-tag list the attached selectors use); case 3
        // SPECIFIED_BUFF is the A-6301 Entity.ContainsBuff hit.
        let second_pass = |b: &Self, o: Uid, f: &crate::component::AttackSecondFilter| -> bool {
            match f.kind {
                2 => b.world.unit_meta[o as usize].filter_tags.iter().any(|t| t == &f.tag),
                3 => has(b, o, &f.key) != f.without,
                _ => false,
            }
        };
        // Candidates best first: L55-60 orders them with
        // FilterUtil.Filter(candidates, owner, 128, _postFilter),
        // whose SortedSet<WeightedTarget> key is
        // (priorWeight, quantized weight, Entity uid) -- the same kernel the
        // attached selectors use in selector_runtime. The older M1 host kept
        // the last `deploy_seq` instead (A-6007).
        let mut ordered = in_range.clone();
        match second.as_ref().filter(|_| true) {
            Some(f) => {
                let gap = crate::selector_source::weight_gap(f.post);
                let weights=ordered.iter().map(|&o|self.selector_weighted_target(o,uid,f.post)).collect::<Result<Vec<_>,_>>();
                let mut w=match weights {Ok(w)=>w,Err(why)=>{
                    self.refuse(crate::backend::Mech::Component,why);
                    return (None,"selector_post_filter_refused",in_range.len() as u32);
                }};
                w.sort_by(|a, b| crate::selector_source::weighted_compare(a, b, gap, 1_000_000));
                w.dedup_by(|a, b| crate::selector_source::weighted_compare(a, b, gap, 1_000_000) == std::cmp::Ordering::Equal);
                w.truncate(128);
                ordered = w.into_iter().map(|x| x.target).collect();
            }
            None => ordered.sort_by_key(|&o| std::cmp::Reverse(self.world.op[o as usize].as_ref().map(|x| x.deploy_seq).unwrap_or(0))),
        }
        // SecondaryFilterAdvancedSelector.OnPostFilter applies the final
        // taunt sort only when _sortByTauntAtLast is set (below). An
        // unconditional sort here would erase FilterUtil's prior weight.
        // The legacy plain-selector path still models hatred with taunt
        // followed by deployment order. Keep that path's existing ordering.
        if second.is_none() {
            ordered.sort_by_key(|&o|std::cmp::Reverse(self.world.attrs[o as usize].get(Attr::TauntLevel)));
        }
        let pool: Vec<Uid> = match &second {
            Some(f) => {
                let passing: Vec<bool> = ordered.iter().map(|&o| second_pass(self, o, f)).collect();
                {
                    let taunt = |o: Uid| self.world.attrs[o as usize].get(Attr::TauntLevel).floor_int();
                    secondary_pool_ordered(&ordered, &passing, f.max, f.taunt_last, taunt)
                }
            }
            Some(f) => {
                // Pre-T04: only the passing candidates, else every candidate.
                let pass: Vec<Uid> = ordered.iter().copied().filter(|&o| second_pass(self, o, f)).collect();
                if pass.is_empty() { ordered } else { pass }
            }
            None => ordered,
        };
        if self.act41_flush_query_errors(){return (None,"native_hit_range_refused",0);}
        (pool.first().copied(), "last_deployed_in_range", in_range.len() as u32)
    }

    /// C12-E: projectile spec of a projectile key (cached in `proj_specs`;
        pub(crate) fn projectile_spec(&mut self, key: &str) -> Option<std::sync::Arc<crate::nodes::ProjSpec>> {
        {}
        if let Some(s) = self.proj_specs.get(key) {
            return s.clone();
        }
        let p = crate::prefab::get();
        let spec = p.projectiles.get(key).and_then(|x| x.speed).filter(|v| *v > 0.0).map(|v| std::sync::Arc::new(crate::nodes::ProjSpec { key: key.to_string(), speed: Fp::from_data(v), area: None, actions: Vec::new(), reached_actions: Vec::new(), hits: None }));
        self.proj_specs.insert(key.to_string(), spec.clone());
        spec
    }

    /// The active mode's explicit RangedAttack key can carry a root hit
    /// collider of its own. Bind it against this enemy's attack inputs.
    fn enemy_projectile_for_slot(&mut self, owner: Uid, key: &str) -> Result<Option<std::sync::Arc<crate::nodes::ProjSpec>>, String> {
        if !crate::projectile_hits::has_root_hit_box(key) {
            return Ok(self.projectile_spec(key));
        }
        let enemy = self.world.enemy[owner as usize].ok_or("enemy projectile owner missing")?;
        let template = enemy.template as usize;
        let cache = format!("{key}#slot{template}");
        if let Some(spec) = self.proj_specs.get(&cache) {
            return Ok(spec.clone());
        }
        let hits = crate::projectile_hits::enemy(key, &self.level.enemies[template].talent_bb)?
            .ok_or_else(|| format!("projectile {key}: BoxCollider2D without a hit plan"))?;
        let mut spec = self.projectile_spec(key).ok_or_else(|| format!("projectile {key}: speed missing"))?;
        std::sync::Arc::make_mut(&mut spec).hits = Some(hits);
        self.proj_specs.insert(cache, Some(spec.clone()));
        Ok(Some(spec))
    }

    /// One normal attack of an enemy on `target`, after its target_select
    /// event and the timer restart: attack_start, `_disableWhenAttack`,
    /// ON_BEFORE_ATTACK, a charged next-attack skill, the hits, the skill's
    /// stun (C1-C11 `enemy_attack` body).
    pub(crate) fn enemy_strike(&mut self, uid: Uid, target: Uid, extra_hits: u32, split: bool, dtype: crate::data::DamageType, proj_sel: EnemyProj, combat: bool) {
        self.enemy_strike_begin(uid, target, extra_hits);
        self.enemy_strike_hit(uid, target, extra_hits, split, dtype, proj_sel, combat);
        // [STUB ON_AFTER_ATTACK] The immediate enemy strike completes after its hit.
        self.run_owner_event(uid,crate::nodes::Ev::AfterAttack,None);
    }

    /// The cast-start part of an enemy strike: attack_start and the C6
    /// `_disableWhenAttack` toggle.
    pub(crate) fn enemy_strike_begin(&mut self, uid: Uid, target: Uid, extra_hits: u32) {
        let u = uid as usize;
        let (src, dst) = (self.world.uref(uid), self.world.uref(target));
        let interval = self.world.attack[u].expect("attack comp").timer.period;
        let hint = if S::ENABLED { Some(Box::new(self.attack_hint(uid))) } else { None };
        let times = 1 + extra_hits;
        self.emit(Kind::AttackStart, Some(src), Some(dst), || Payload::Attack { interval, sp_pre: Fp::ZERO, sp_post: Fp::ZERO, skill: false, scale: Fp::ONE, times, targets: 1, hint });
        // C6 AdvancedCompoundToggleChecker `_disableWhenAttack`.
        self.comp_on_attack_start(uid);
    }

    /// The spell part of an enemy strike (C17: at the cast's pre-delay):
    /// ON_BEFORE_ATTACK, a charged next-attack skill, the hits, the stun.
    pub(crate) fn enemy_strike_hit(&mut self, uid: Uid, target: Uid, extra_hits: u32, split: bool, dtype: crate::data::DamageType, proj_sel: EnemyProj, combat: bool) {
        self.enemy_strike_hit_with_buffs(uid, target, extra_hits, split, dtype, proj_sel, combat, None);
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn enemy_strike_hit_with_buffs(&mut self, uid: Uid, target: Uid, extra_hits: u32, split: bool, dtype: crate::data::DamageType, proj_sel: EnemyProj, combat: bool, normal_buffs: Option<Vec<crate::buff::SpecId>>) {
        self.enemy_strike_targets_with_buffs(uid,&[target],extra_hits,split,dtype,proj_sel,combat,normal_buffs);
    }

    /// [STUB AbilityStandard.UpdateTargets] One attack spell may own several
    /// target packets. BeforeAttack, charged-attack consumption and SP/output
    /// callbacks still belong to the single spell, rather than each target.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn enemy_strike_targets_with_buffs(&mut self, uid: Uid, targets:&[Uid], extra_hits: u32, split: bool, dtype: crate::data::DamageType, proj_sel: EnemyProj, combat: bool, normal_buffs: Option<Vec<crate::buff::SpecId>>) {
        let u = uid as usize;
        let Some(&input)=targets.first()else{return};
        // C11 ON_BEFORE_ATTACK (Enemy.OnBeforeAttack: abilities, then buffs).
        if self.graph_ev_mask & crate::nodes::ev_bit(crate::nodes::Ev::BeforeAttack) != 0 {
            self.run_owner_event(uid, crate::nodes::Ev::BeforeAttack, None);
            if !self.world.alive[u] {
                return;
            }
        }
        self.ability_cast_target_event(uid,input,Some(input));
        if !self.world.alive[u] || !self.world.alive[input as usize]{return;}
        // C4 enemy skill: a charged next-attack skill replaces this attack.
        let charged = self.enemy_skill_before_attack_target(uid,Some(input));
        // C21 (`8`): SpController.OnOutputAttackOrHeal (at the
        // spell 假设：).
        self.enemy_recover_sp(uid, 2);
        // C8 MultiMeleeAttack: 1 + `_additionalTimes` hits per cycle.
        let hits = 1 + extra_hits;
        let proj = match proj_sel {
            EnemyProj::Prefab => match self.attack_projectile(uid) {
                Ok(p)=>p,Err(why)=>{self.refuse(crate::backend::Mech::EnemyHitTiming,why);return;}
            },
            EnemyProj::Key(None) => None,
            EnemyProj::Key(Some(k)) => match self.enemy_projectile_for_slot(uid, k) {
                Ok(spec) => spec,
                Err(why) => {
                    self.refuse(crate::backend::Mech::SplashOrMultiTarget, why);
                    return;
                }
            },
        };
        let element = self.enemy_element_attack_payload(uid, combat);
        // C10 `_splitDamage` (backend SplitDamage): ApplyDamage.
        // CreateDamageModifier calculates the damage
        // (BattleUtil.CalculateDamageBySource, defence included) and
        // Modifier.Split divides that value by the hit count, so a
        // melee hit divides the calculated damage (packet_split, as the
        // operator D19b path). Device 03-08 (20261119-002714) f1611/1623:
        // enemy_1014_rogue_2 originAtk 450 vs def 382 -> originValue 68,
        // m_value 34 per hit.
        // Every OnCastOnTarget after the first raises its own cast-target
        // event; a DuoRangedAttack repeat casts the same target twice.
        for (i,&target) in targets.iter().enumerate() {
            if i>0 {self.ability_cast_target_event(uid,target,Some(target));}
            for _ in 0..hits {
                if !self.world.alive[u] || !self.world.alive[target as usize] {
                    break;
                }
                // Active buffs precede ApplyDamage.Execute. Its shared
                // modifier reads Entity.atk here ( ->:65),
                // after any active buff changed the source's attributes.
                // A projectile carries a RangedAttack's list to its reach
                // (review round 4, Payload::Packet own_buffs).
                if let Some(specs) = normal_buffs.as_ref().filter(|_| proj.is_none()) {
                    for &spec in specs { self.add_buff(spec, target, Some(uid)); }
                }
                if !self.world.alive[u] || !self.world.alive[target as usize] { break; }
                // Everything the packet multiplies in besides atk itself: C4
                // conditional talent (shared Cond) vs this target, C16
                // (`2`) mode attack `_atkScale`, C10
                // `_splitDamage` per-hit division. `ApplyDamage.
                // CreateDamageModifier ` multiplies them with the atk
                // it reads when the packet settles.
                let mut extra = Fp::ONE;
                if let Some(k) = self.talent_attack_scale(uid, target) { extra = extra.mul(k); }
                if let Some(k) = self.enemy_mode_atk_scale(uid, combat) { extra = extra.mul(k); }
                if split && proj.is_some() { extra = extra.div(Fp::from_int(i64::from(hits))); }
                let a = self.world.stats[u].atk.mul(extra);
                // C9: a RangedAttack with a projectile settles at the reach.
                if let Some(ps) = &proj {
                    let pl = crate::systems::projectile::Payload::Packet { element, atk: self.packet_atk(extra, a, false), dtype, penetrate_ratio: self.attacker_pen_ratio(uid, dtype), penetrate_fixed: Fp::ZERO, heal: false, enemy_callbacks: true, own_buffs: normal_buffs.clone(), attachment: false };
                    if matches!(proj_sel,EnemyProj::Prefab){self.passive_event_extra_projectiles(uid,target,ps,&pl);}
                    self.spawn_unit_projectile(ps.clone(), uid, target, pl);
                    continue;
                }
                // C4 `EnemyAttackDamageType`: the prefab attack ability's type.
                let pen = self.attacker_pen_ratio(uid, dtype);
                self.packet_split = split.then_some(i64::from(hits));
                let accepted=self.deal_damage_typed_outcome(uid,target,a,dtype,pen,Fp::ZERO,false,Some(crate::damage_context::SourceAttackType::NORMAL)).0;
                self.packet_split = None;
                if accepted { if let Some(hit)=element { self.enemy_element_attack_hit(uid,target,hit); } }
                if self.world.alive[u] {
                    self.talent_on_attack_hit(uid, target);
                    self.comp_on_attack_family_hit(uid,target,normal_buffs.is_some(),if combat{2}else{1});
                }
            }
        }
        self.casting_output_event(uid);
        // [猜想] A charged-skill buff lands once per distinct target, also
        // when a DuoRangedAttack repeat lists its single target twice.
        for (i,&target) in targets.iter().enumerate() {
            if targets[..i].contains(&target) {continue;}
            if let Some(charged) = charged.clone() {
                if self.world.alive[target as usize] {
                    let spec = match charged {
                        crate::enemy_skill::Charged::Stun(d) => self.stun_spec(d),
                        crate::enemy_skill::Charged::Buff(cb) => {
                            // C11 BuffDbLoad row (loadFromDB), source = the skill
                            // ability, blackboard = the skill's board.
                            let s = crate::systems::components::spec_of(&cb, crate::buff::SourceKind::Skill, &mut self.programs);
                            self.buffs.register(s)
                        }
                    };
                    self.add_buff(spec, target, Some(uid));
                }
            }
        }
    }
}

/// SecondaryFilterAdvancedSelector.OnPostFilter finite list phase
/// for the normal-attack pool, after the first FilterUtil call and the
/// root-tile exclusion. `ordered` is the candidate list best first (M1's
/// base-order stand-in, A-6007); `passing[i]` is `_CheckSecondFilter`'s
/// result for `ordered[i]`.
pub(crate) fn secondary_pool(ordered: &[Uid], passing: &[bool], max: usize, taunt_last: bool) -> Vec<Uid> {
    if max == 0 {
        return Vec::new();
    }
    let pass = || ordered.iter().zip(passing).filter_map(|(e, p)| p.then_some(*e));
    if max < 2 && !taunt_last {
        // L87-96: the first passing candidate is looked for; when one exists
        // L141-147 removes every failing candidate, then L137-138 cuts the
        // list to maxTargetNum (one). With none the list stays as it is and
        // only the cut applies.
        if passing.iter().any(|p| *p) { pass().take(max).collect() } else { ordered.iter().copied().take(max).collect() }
    } else {
        // L100-115: stable move of the passing candidates to the front (the
        // swap leaves the tail unordered; only membership matters here).
        // L137-138 then cuts to maxTargetNum, so failing candidates fill the
        // slots the passing ones leave.
        let mut out: Vec<Uid> = pass().collect();
        out.extend(ordered.iter().zip(passing).filter_map(|(e, p)| (!*p).then_some(*e)));
        out.truncate(max);
        out
    }
}

/// The same L80-138 list phase with the native in-place swaps
/// (L100-115) and the `_sortByTauntAtLast` comparer
/// `AdvancedSelector._CompareEntityTauntLevel`
/// (`-(a.tauntLevel.CompareTo(b.tauntLevel))`: highest taunt first). Native
/// `List<T>.Sort` is an introsort, so equal taunt levels have no guaranteed
/// order; the stable sort keeps the swap order instead.
pub(crate) fn secondary_pool_ordered(ordered: &[Uid], passing: &[bool], max: usize, taunt_last: bool, taunt: impl Fn(Uid) -> i64) -> Vec<Uid> {
    if max == 0 {
        return Vec::new();
    }
    let mut v: Vec<Uid> = ordered.to_vec();
    if max < 2 && !taunt_last {
        // L87-96 looks for the first passing candidate, then L141-147 removes
        // every failing one in reverse; with none the list is untouched.
        if passing.iter().any(|p| *p) {
            for i in (0..v.len()).rev() {
                if !passing[i] {
                    v.remove(i);
                }
            }
        }
    } else {
        // L100-115: v[dst] <-> v[src] for every passing src; `passing` is
        // evaluated on the pre-swap element at `src`, as the native loop does.
        let mut dst = 0;
        for src in 0..v.len() {
            if passing[src] {
                v.swap(dst, src);
                dst += 1;
            }
        }
        if taunt_last {
            v.sort_by(|a, b| taunt(*b).cmp(&taunt(*a)));
        }
    }
    v.truncate(max);
    v
}

/// C12-E: where an enemy strike takes its projectile from.
#[derive(Clone, Copy, Debug)]
pub(crate) enum EnemyProj {
    /// The prefab attack record (`attack_projectile`, C9-C11).
    Prefab,
    /// The casting slot's `_projectileKey` (None: settles at once).
    Key(Option<&'static str>),
}
