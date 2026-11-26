//! [STUB ActiveBuffAbility] Duration Buffs use ordinary cast, attribute,
//! target, damage/heal and expiration hosts. No identity-based dispatch.
use crate::{
    attributes::Attr,
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    data::DamageType,
    event::Sink,
    fp::Fp,
    prefab_active_buff::Plan,
    world::{OpHit, Uid},
};
use std::sync::Arc;
impl<S: Sink> Battle<S> {
    pub(super) fn active_buff_text_plan(&self, owner: Uid) -> Option<Arc<Plan>> {
        let op = self.world.op.get(owner as usize)?.as_ref()?;
        self.ops[op.template as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .active_buff_text
            .clone()
    }
    pub(super) fn active_tv_plan(&self, owner: Uid) -> Option<Arc<crate::opskill::SkillPlan>> {
        let op = self.world.op.get(owner as usize)?.as_ref()?;
        self.ops[op.template as usize].skill.as_ref()?.prefab.clone()
    }
    /// Native identity of the attribute Buff an ActiveBuffAbility skill adds:
    /// the prefab's single `_buffs[0]` BuffData gives its buffKey, its
    /// override group (overrideKey, else buffKey; none when disableOverride,
    /// as in buff.rs) and its life from Buff.FetchDuration over the
    /// skill blackboard (durationKey, default "duration", else data.lifeTime,
    /// then lifeTimeType). Device evidence (c2/c3-melan, skcom_atk_up):
    /// Buff `multi_atk`, lifeTime 20, added 1321; Buff.MarkFinish
    /// and Entity.OnBuffFinish at 1922, the skill-end frame.
    /// A non-positive life (lifeTimeType 0, or 2 = infinite) keeps the Buff
    /// untimed; it still leaves with the skill. Several BuffData, or any
    /// missing input, keep the literal carrier unchanged.
    fn active_buff_native_identity(&self, owner: Uid) -> Option<(String, String, Option<Fp>)> {
        let def = self.skill_state(owner).and_then(|s| self.ops[s.def as usize].skill.as_ref())?;
        let input = crate::opskill::active_buff_cast_asset(def.prefab_id.as_deref()?).ok()??;
        let [buff] = input.buffs.as_array()?.as_slice() else {
            return None;
        };
        let key = buff.get("buffKey")?.as_str().filter(|k| !k.is_empty())?.to_string();
        let disable = matches!(buff.get("disableOverride"), Some(v) if v.as_bool() == Some(true) || v.as_i64() == Some(1));
        let group = if disable {
            String::new()
        } else {
            buff.get("overrideKey").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or(&key).to_string()
        };
        let board = def.native_blackboard.as_ref().ok()?;
        let pairs = crate::active_buff_lifetime::board(board).ok()?;
        let life = crate::active_buff_lifetime::fetch_duration(buff, &pairs, None).ok()?;
        Some((key, group, (life > Fp::ZERO).then_some(life)))
    }
    /// A root BuffData of the skill's ActiveBuffAbility has the template
    /// `switch_mode_restart_fsm` and its blackboard `mode` is not the owner's
    /// current mode (the node restarts only on an actual change).
    fn literal_root_restarts_fsm(&self, owner: Uid) -> bool {
        let Some(def) = self.skill_state(owner).and_then(|s| self.ops[s.def as usize].skill.as_ref()) else { return false };
        let Some(Ok(Some(input))) = def.prefab_id.as_deref().map(crate::opskill::active_buff_cast_asset) else { return false };
        let current = self.world.comp[owner as usize].as_ref().filter(|c| c.mode_known && c.mode_present).map(|c| i64::from(c.mode));
        input.buffs.as_array().into_iter().flatten().any(|r| {
            r["templateKey"].as_str() == Some("switch_mode_restart_fsm")
                && r["blackboard"].as_array().into_iter().flatten()
                    .find(|x| x["key"] == "mode").and_then(|x| x["value"].as_f64())
                    .is_some_and(|m| Some(m as i64) != current)
        })
    }
    pub(crate) fn cast_active_buff_text(&mut self, owner: Uid, spec: u32) -> bool {
        let Some(p) = self.active_buff_text_plan(owner) else {
            return false;
        };
        let spec = self.active_wz_skill_spec(owner,spec);
        let active = self.add_buff(spec, owner, Some(owner));
        self.world.op[owner as usize]
            .as_mut()
            .unwrap()
            .skill
            .as_mut()
            .unwrap()
            .active = active;
        self.skill_active_since.insert(owner, self.frame);
        let mut attrs = BuffSpec::simple(
            "literal_active_buff_attributes",
            SourceKind::Skill,
            None,
            p.mods.clone(),
        );
        if let Some((key, group, life)) = self.active_buff_native_identity(owner) {
            attrs.key = key;
            attrs.override_key = group;
            attrs.life = life;
        }
        let spec = self.buffs.register(attrs);
        let carrier = self.add_buff(spec, owner, Some(owner));
        if let Some(id) = carrier {
            self.world.op[owner as usize]
                .as_mut()
                .unwrap()
                .skill_buffs
                .push(id);
        }
        self.attach_skill_buffs(owner);
        // The root `switch_mode_restart_fsm` BuffData lost its template to the
        // literal carrier (skill_root_inputs::bind_early_root_buffs); its
        // SwitchMode(restart) ON_BUFF_START still restarts the FSM
        // (Unit.OnSwitchMode ): the SkillState returns to Idle while
        // the ability keeps its own duration wait, as the node path does.
        if self.literal_root_restarts_fsm(owner) {
            self.restart_active_buff_skill_state(owner, carrier);
        }
        self.rebuild_range(owner);
        if let Some(c)=p.wz.as_ref(){self.active_wz_cast(owner,c);}
        if let Some(d)=self.active_tv_plan(owner).and_then(|p|p.tv_core.clone()).as_ref(){self.tv_core_cast(owner,d);}
        if let Some(d)=self.active_tv_plan(owner).and_then(|p|p.tv_attack.clone()).as_ref(){self.tv_attack_cast(owner,d);}
        if let Some(d)=self.active_tv_plan(owner).and_then(|p|p.tv_support.clone()).as_ref(){self.tv_support_cast(owner,d);}
        if let Some(d)=self.active_tv_plan(owner).and_then(|p|p.tv_tokens.clone()).as_ref(){self.tv_tokens_cast(owner,d);}
        if let Some(d)=p.duration.as_ref(){self.duration_cast(owner,d);}
        if let Some(c)=p.lp_special.as_ref(){self.active_lp_special_cast(owner,c);}
        if let Some(c)=p.lp_attack.as_ref(){self.active_lp_attack_cast(owner,c);}
        if let Some(c)=p.lp_support.as_ref(){self.cast_active_lp_support(owner,c);}
        if let Some(c)=p.lp_core.as_ref(){self.active_lp_core_cast(owner,c);}
        if let Some(d)=p.cooperation.as_ref(){self.cooperation_cast(owner,d);}
        if let Some(d)=p.recovery.as_ref(){self.recovery_cast(owner,d);}
        if let Some(d)=p.terrain.as_ref(){self.terrain_cast(owner,d);}
        if let Some(d)=p.hunter.as_ref(){self.hunter_cast(owner,d);}
        if let Some(c)=p.clauses.as_ref(){self.active_clause_cast(owner,c);}
        if let Some(e)=p.on_attack.as_ref(){self.active_attack_cast(owner,e);}
        if let Some(e)=p.support.as_ref(){self.active_support_cast(owner,e);}
        if let Some(e)=p.talent.as_ref(){self.active_talent_cast(owner,e);}
        if let Some(e)=p.field.as_ref(){self.active_field_cast(owner,e);}
        if let Some(e) = p.extra.as_ref() {
            self.active_extra_cast(owner, e);
        }
        true
    }
    pub(crate) fn active_buff_text_attack(&mut self, owner: Uid) -> bool {
        let Some(p) = self.active_buff_text_plan(owner) else {
            return false;
        };
        if self.skill_state(owner).is_none_or(|s| s.active.is_none()) {
            return false;
        }
        if p.keeps_normal_attack() { return false; }
        let u = owner as usize;
        if self.active_lp_core_windup_attack(owner){return true;}
        if !self.normal_attack_ready(owner, false, false) {
            return true;
        }
        if let Some(d)=p.wz.as_ref(){return self.active_wz_attack(owner,d);}
        if let Some(d)=self.active_tv_plan(owner).and_then(|p|p.tv_core.clone()).as_ref(){if self.tv_core_attack(owner,d){return true;}}
        if let Some(d)=self.active_tv_plan(owner).and_then(|p|p.tv_attack.clone()).as_ref(){return self.tv_attack_run(owner,d);}
        if let Some(d)=self.active_tv_plan(owner).and_then(|p|p.tv_support.clone()).as_ref(){if self.tv_support_attack(owner,d){return true;}}
        if let Some(d)=p.terrain.as_ref(){return self.terrain_attack(owner,d);}
        if let Some(d)=p.brand.as_ref(){return self.brand_attack(owner,d);}
        if let Some(d)=p.recovery.as_ref(){if self.recovery_attack(owner,d){return true;}}
        if let Some(d)=p.cooperation.as_ref(){if self.cooperation_attack(owner,d){return true;}}
        if let Some(e)=p.lp_special.as_ref(){if self.active_lp_special_attack(owner,e){return true;}}
        if let Some(d)=p.duration.as_ref(){if self.duration_attack(owner,d){return true;}}
        if let Some(e)=p.lp_attack.as_ref(){return self.active_lp_attack_run(owner,e);}
        if let Some(e)=p.lp_support.as_ref(){if self.active_lp_support_attack(owner,e){return true;}}
        if let Some(e)=p.on_attack.as_ref(){return self.active_attack_run(owner,e);}
        if let Some(c)=p.clauses.as_ref().filter(|c|c.kind==crate::prefab_active_clauses::Kind::Peak){self.active_clause_refresh_peak(owner,c);}
        if self.active_clause_attack(owner,&p){return true;}
        if let Some(e)=p.support.as_ref(){if self.active_support_attack(owner,e){return true;}}
        if let Some(e)=p.talent.as_ref(){return self.active_talent_attack(owner,e);}
        if let Some(e)=p.field.as_ref(){return self.active_field_attack(owner,e);}
        if let Some(e) = p.extra.as_ref().filter(|e| e.heals()) {
            if self.active_extra_targets(owner, e).is_empty() {
                return true;
            }
            self.world.op_cast[u] = None;
            self.world.op_state[u] = crate::systems::combat::OP_IDLE;
            self.world.attack[u].as_mut().unwrap().timer.next();
            self.active_extra_attack(owner, e, vec![], p.attack.times, p.attack.scale);
            return true;
        }
        let ti = self.world.op[u].as_ref().unwrap().template as usize;
        if self.ops[ti].profession == "MEDIC" {
            let Some((target, _, _, _)) = self.select_heal_target(owner) else {
                return true;
            };
            self.world.op_cast[u] = None;
            self.world.op_state[u] = crate::systems::combat::OP_IDLE;
            self.world.attack[u].as_mut().unwrap().timer.next();
            self.op_deliver(
                owner,
                OpHit {
                    recover_sp: true,
                    selector: None,
                    replacement_targets: None,
                    input_target: target,
                    targets: vec![target],
                    times: p.attack.times,
                    scale: p.attack.scale,
                    dtype: DamageType::Heal,
                    healer: true,
                    cc: vec![],
                    proj: None,
                    reselect: None,
                    area: None,
                },
            );
            return true;
        }
        let mut targets = self.select_operator_targets(owner, usize::MAX);
        if p.blocked {
            targets.retain(|&t| self.world.blocked_by[t as usize] == Some(owner));
        }
        if p.lowest_hp {
            targets.sort_by_key(|&t| {
                self.world.hp[t as usize].div(self.world.stats[t as usize].max_hp)
            });
        }
        if let Some(max)=p.lp_core.as_ref().and_then(|p|p.hp_ceiling) {
            targets.retain(|&t|self.world.hp[t as usize]<=self.world.stats[t as usize].max_hp.mul(max));
        }
        if p.below_half {
            targets.retain(|&t| {
                self.world.hp[t as usize].mul(Fp::from_int(2))
                    <= self.world.stats[t as usize].max_hp
            });
        }
        if p.defense_priority != 0 {
            targets.sort_by_key(|&t| self.world.stats[t as usize].def.mul(Fp::from_int(-p.defense_priority as i64)));
        }
        let ti = self.world.op[u].as_ref().unwrap().template as usize;
        let unlimited = p.attack.max_target == 1
            && crate::opprefab::default_mode(&self.ops[ti].char_id)
                .is_some_and(|a| a.limit_target_num == 0 && a.limited_to_block_cnt != 1);
        if !p.blocked && !unlimited && !p.all_targets {
            // Preserve the ordinary all-blocked profession target capacity.
            let cap=if p.attack.max_target==1 && self.ops[ti].all_blocked {self.world.attrs[u].get(Attr::BlockCnt).floor_int().max(1) as usize}else{p.attack.max_target as usize};
            targets.truncate(cap);
        }
        let Some(&input_target) = targets.first() else {
            return true;
        };
        if p.splash {
            // Text specifies splash without a radius: assume one tile.
            let centre = self.world.pos[input_target as usize];
            targets = self.live_hostiles().iter()
                .copied()
                .filter(|&t| {
                    self.world.alive[t as usize]
                        && crate::route::distance(centre, self.world.pos[t as usize]) <= Fp::ONE
                })
                .collect();
        }
        self.world.op_cast[u] = None;
        self.world.op_state[u] = crate::systems::combat::OP_IDLE;
        self.world.attack[u].as_mut().unwrap().timer.next();
        let mut cc = self.attack_hit_cc(owner, false, true);
        if let Some(duration)=self.active_clause_cc(owner){cc.retain(|&id|self.buffs.specs[id as usize].key!="sluggish");cc.push(self.cc_spec("sluggish",duration));}
        let dtype = p
            .attack
            .dtype
            .unwrap_or(self.world.attack[u].unwrap().damage_type);
        if p.silence > Fp::ZERO {
            for &target in &targets { self.literal_cc_status(owner, target, "silence", p.silence); }
        }
        if let Some(e) = p.extra.as_ref() {
            self.active_extra_attack(owner, e, targets, p.attack.times, p.attack.scale);
            return true;
        }
        self.op_deliver(
            owner,
            OpHit {
                recover_sp: true,
                selector: None,
                replacement_targets: None,
                input_target,
                targets,
                times: p.attack.times,
                scale: p.attack.scale,
                dtype,
                healer: false,
                cc,
                proj: None,
                reselect: None,
                area: None,
            },
        );
        true
    }
    pub(crate) fn finish_active_buff_text(&mut self, owner: Uid, why: &str) {
        self.finish_active_wz(owner,why);
        self.tv_core_finish(owner,why);
        self.tv_attack_finish(owner);
        self.tv_support_finish(owner);
        self.tv_tokens_finish(owner,why);
        self.duration_finish(owner);
        self.finish_active_lp_support(owner,why);
        self.finish_active_lp_special(owner,why);
        self.finish_active_lp_attack(owner);
        self.finish_active_lp_core(owner);
        self.cooperation_finish(owner);
        self.recovery_finish(owner,why);
        self.terrain_finish(owner);
        self.brand_finish(owner);
        self.hunter_finish(owner,why);
        self.active_clause_finish(owner,why);
        self.finish_active_attack(owner);
        self.finish_active_support(owner,why);
        self.finish_active_talent(owner,why);
        self.finish_active_field(owner,why);
        self.active_extra_finish(owner, why);
        if matches!(why, "owner_dead" | "retreat" | "fake_death") {
            return;
        }
        let Some(p) = self.active_buff_text_plan(owner) else {
            return;
        };
        if p.stun_after > Fp::ZERO {
            let spec = self.stun_spec(p.stun_after);
            self.add_buff(spec, owner, Some(owner));
        }
    }
}
