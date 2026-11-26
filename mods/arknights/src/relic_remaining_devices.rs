//! [STUB GloballUniqueBuffAbility / UnitMode] Shared device source adapters.
use crate::{
    component::{CAbility, CKind, CRange, TargetFilter},
    data::OperatorTemplate,
    fp::Fp,
    prefab::{AttackPrefab, EnemyPrefab, ModeAttackPrefab},
    relic::Bb,
};
use serde_json::Value;
use std::sync::Arc;
fn reference(v: &Value) -> Option<(&str, &str)> {
    v["$ref"].as_str()?.split_once('#')
}
pub fn modes(p: &mut EnemyPrefab, raw: &Value) {
    let Some(list) = raw["components"]
        .as_array()
        .and_then(|cs| cs.iter().find_map(|c| c["fields"]["_modes"].as_array()))
    else {
        return;
    };
    for mode in list {
        let never = reference(mode)
            .and_then(|(path, class)| p.at(path).find(|c| c.class == class))
            .and_then(|m| m.opts.get("_attackTrigger"))
            .and_then(reference)
            .is_some_and(|(path, class)| {
                class == "NeverTrigger" && p.at(path).any(|c| c.class == "NeverTrigger")
            });
        if never {
            p.mode_attacks.push(None);
            continue;
        }
        let attack = reference(mode)
            .and_then(|(path, class)| p.at(path).find(|c| c.class == class))
            .and_then(|m| {
                m.opts
                    .get("_attack")
                    .filter(|v| !v.is_null())
                    .or_else(|| m.opts.get("_combat"))
            })
            .and_then(reference)
            .and_then(|(path, class)| p.at(path).find(|c| c.class == class))
            .map(|a| ModeAttackPrefab {
                path: a.path.clone(),
                class: a.class.clone(),
                damage_type: a.opt_i64("_damageType"),
                element: a.opt_i64("_elementDamageType"),
                ep_ratio: a.opt_f64("_epDamageRatio"),
                projectile: a
                    .opts
                    .get("_projectileKey")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                atk_scale: a
                    .opts
                    .get("_atkScale")
                    .and_then(Value::as_f64)
                    .unwrap_or(1.),
                active_buffs: a.buffs.get("_activeBuffs").is_some_and(|b| !b.is_empty()),
            });
        p.mode_attacks.push(attack);
    }
    if let Some(a) = p.mode_attacks.first().and_then(Option::as_ref) {
        p.attack = Some(AttackPrefab {
            class: a.class.clone(),
            damage_type: a.damage_type,
            element: a.element,
            ep_ratio: a.ep_ratio,
            projectile: a.projectile.clone(),
        });
    }
}
pub fn unique(
    p: &mut EnemyPrefab,
    bb: &[(String, f64, Option<String>)],
) -> Result<Vec<CAbility>, String> {
    let mut out = Vec::new();
    let look = |k: &str| {
        bb.iter()
            .find(|(key, _, _)| key.eq_ignore_ascii_case(k))
            .map(|(_, v, _)| *v)
    };
    for a in p
        .comps
        .iter()
        .filter(|a| a.class == "GloballUniqueBuffAbility")
    {
        let selector = crate::selector_runtime::compile_selector(p, a, &look)?;
        let buffs = a
            .buffs
            .get("_uniqueBuff")
            .ok_or("GloballUniqueBuffAbility unique buff missing")?
            .iter()
            .map(|b| crate::component::bind_buff(b, &look, true, true))
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .flatten()
            .collect();
        out.push(CAbility {
            skill_inactive: false,
            toggle_group: None,
            alias: a.alias.clone().unwrap_or_default(),
            selector: Some(Arc::new(selector)),
            path: a.path.clone(),
            class: a.class.clone(),
            kind: CKind::Aura {
                buffs,
                passive: vec![],
                physics: None,
                lifecycle: None, validator: None,
                range: CRange::Global,
                filter: TargetFilter {
                    same_side: false,
                    side_any: true,
                    motion: 3,
                    category: 1,
                    tf: false,
                    atf: false,
                 selective: None, },
                exclude_self: false,
                filter_buffs: vec![],
                filter_exclude: false,
                prof_mask: 0,
                rarity_mask: 0,
            },
            talent: true,
            mode: None,
        });
    }
    p.comps.retain(|a| a.class != "GloballUniqueBuffAbility");
    Ok(out)
}
/// [STUB trap_toolgun[rand_action]] Native-exclusive prefab, six written
/// blackboard outcomes. Conditional Dice probabilities are retained verbatim.
pub fn toolgun(t: &mut OperatorTemplate, raw: &Value) -> Result<bool, String> {
    let Some(skill) = &mut t.skill else {
        return Ok(false);
    };
    if !skill.original_blackboard.contains_key("toolgun_damage") {
        return Ok(false);
    }
    let active = raw["components"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|c| c["class"] == "RangedAttack")
        .and_then(|c| c["fields"]["_activeBuffs"].as_array())
        .ok_or("toolgun active buffs missing")?;
    let mut bb = Bb::parse(&serde_json::to_value(&skill.original_blackboard).unwrap())?;
    for b in active {
        if b["templateKey"] == "trap_toolgun[rand_action]" {
            bb.items.extend(Bb::parse(&b["blackboard"])?.items);
        }
    }
    for k in [
        "prob_1",
        "prob_2",
        "prob_3",
        "prob_4",
        "prob_5",
        "dynamic",
        "sp",
        "toolgun_damage",
        "toolgun_stun_duration",
        "toolgun_frozen_duration",
        "trap_toolgun[sp_decrease].sp",
        "toolgun_exp_1",
        "toolgun_exp_2",
        "toolgun_exp_3",
        "toolgun_exp_4",
        "toolgun_exp_5",
        "toolgun_exp_6",
    ] {
        if !bb.num(k).is_some_and(f64::is_finite) {
            return Err(format!("toolgun {k} required"));
        }
    }
    skill.family = crate::skill::Family::Prefab { switch: false };
    skill.refusal = None;
    skill.prefab = Some(Arc::new(crate::opskill::SkillPlan {
        relic_toolgun: Some(bb),
        recover_sp_when_affecting: Some(false),
        ..Default::default()
    }));
    t.refusals
        .retain(|(m, _)| *m != crate::backend::Mech::SkillCastOther);
    Ok(true)
}
use crate::{battle::Battle, event::Sink, world::Uid};
impl<S: Sink> Battle<S> {
    pub(crate) fn cast_relic_toolgun(&mut self, owner: Uid) -> bool {
        let Some(o) = self.world.op[owner as usize].as_ref() else {
            return false;
        };
        let t = &self.ops[o.template as usize];
        let Some(bb) = t
            .skill
            .as_ref()
            .and_then(|s| s.prefab.as_ref())
            .and_then(|p| p.relic_toolgun.clone())
        else {
            return false;
        };
        let Some(selector) = t
            .comp_talents
            .iter()
            .find(|a| a.class == "GloballUniqueBuffAbility")
            .and_then(|a| a.selector.clone())
        else {
            self.refuse(
                crate::backend::Mech::PredefinedToken,
                "toolgun selector missing".into(),
            );
            return true;
        };
        let target = match self.find_selector_targets(owner, owner, &selector, &[]) {
            Ok(v) => v.first().copied(),
            Err(e) => {
                self.refuse(crate::backend::Mech::PredefinedToken, e);
                return true;
            }
        };
        let Some(target) = target else { return true }; // Source CastSkill allows no target.
        let mut outcome = 6;
        for i in 1..=5 {
            if self.roll(Fp::from_data(bb.num(&format!("prob_{i}")).unwrap())) {
                outcome = i;
                break;
            }
        }
        match outcome {
            1 => self.heal_ex(
                Some(owner),
                target,
                Fp::from_data(bb.num("dynamic").unwrap()),
                false,
            ),
            2 => {
                self.modify_entity_sp(
                    target,
                    Fp::from_data(bb.num("sp").unwrap()),
                    true,
                    "toolgun",
                );
            }
            3 => {
                self.node_damage(crate::systems::damage::NodePacket {
                    src: None,
                    at: owner,
                    dst: target,
                    atk: Fp::from_data(bb.num("toolgun_damage").unwrap()),
                    dtype: crate::data::DamageType::True,
                    attack_type: Some(crate::damage_context::SourceAttackType::NORMAL),
                    calc: false,
                    skip: false,
                    unhurtable: false,
                    ignore_for_sp: false,
                });
            }
            4 | 5 => {
                let (key, duration) = if outcome == 4 {
                    ("stun", bb.num("toolgun_stun_duration").unwrap())
                } else {
                    ("frozen", bb.num("toolgun_frozen_duration").unwrap())
                };
                self.literal_cc_status(owner, target, key, Fp::from_data(duration));
                for e in self.live_enemies.clone() {
                    if self.world.blocked_by[e as usize] == Some(target) {
                        self.literal_cc_status(owner, e, key, Fp::from_data(duration));
                    }
                }
            }
            _ => {
                self.modify_entity_sp(
                    target,
                    Fp::from_data(bb.num("trap_toolgun[sp_decrease].sp").unwrap()),
                    true,
                    "toolgun",
                );
            }
        }
        self.log_extra_battle_info(
            owner,
            "toolgun_exp",
            bb.num(&format!("toolgun_exp_{outcome}")).unwrap() as i64,
            false,
        );
        true
    }
}

#[derive(Clone, Debug)]
pub enum Born {
    Bomb { delay: Fp, stun: Fp },
    Crane { respawn_ratio: Fp },
}
/// [STUB PassiveSkill/AppearSkill] Native shape plus the written effect;
/// no identity-dependent behaviour or replacement normal-attack engine.
pub fn born_skill(t: &mut OperatorTemplate, raw: &Value) -> Result<bool, String> {
    let Some(s) = t.skill.as_mut() else {
        return Ok(false);
    };
    let has = |c: &str| {
        raw["components"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|v| v["class"] == c)
    };
    let n = |k: &str| {
        s.original_blackboard
            .get(k)
            .copied()
            .map(Fp::from_data)
            .ok_or_else(|| format!("device {k} missing"))
    };
    let born = if has("AppearSkill") && s.original_blackboard.contains_key("respawn_time") {
        Born::Crane {
            respawn_ratio: n("respawn_time")?,
        }
    } else if has("PassiveSkill")
        && s.text.contains("周围四格")
        && s.original_blackboard.contains_key("attack@stun")
    {
        Born::Bomb {
            delay: n("attack@duration")?,
            stun: n("attack@stun")?,
        }
    } else {
        return Ok(false);
    };
    s.family = crate::skill::Family::Prefab { switch: false };
    s.refusal = None;
    s.prefab = Some(Arc::new(crate::opskill::SkillPlan {
        relic_device_born: Some(born),
        recover_sp_when_affecting: Some(false),
        ..Default::default()
    }));
    t.refusals
        .retain(|(m, _)| *m != crate::backend::Mech::SkillCastOther);
    Ok(true)
}
impl<S: Sink> Battle<S> {
    pub(crate) fn remaining_device_on_born(&mut self, owner: Uid) {
        let Some(o) = self.world.op[owner as usize].as_ref() else {
            return;
        };
        let Some(plan) = self.ops[o.template as usize]
            .skill
            .as_ref()
            .and_then(|s| s.prefab.as_ref())
            .and_then(|p| p.relic_device_born.clone())
        else {
            return;
        };
        match plan {
            Born::Bomb { delay, stun } => {
                let bb = Bb::parse(&serde_json::json!({"stun":stun.to_f64()})).unwrap();
                let mut spec = crate::buff::BuffSpec::simple(
                    "device_bomb",
                    crate::buff::SourceKind::Skill,
                    None,
                    vec![],
                );
                spec.trigger_count = Ok(1);
                spec.graph = Some(Arc::new(crate::nodes::Graph {
                    events: vec![(
                        crate::nodes::Ev::BuffTrigger,
                        vec![crate::nodes::Op::RelicEvent {
                            key: "device_bomb".into(),
                            bb,
                            event: crate::nodes::Ev::BuffTrigger,
                        }],
                    )],
                    trigger: Some((delay, delay)),
                    trigger_count: Some(1),
                    ..Default::default()
                }));
                let id = self.buffs.register(spec);
                self.add_buff(id, owner, Some(owner));
            }
            Born::Crane { respawn_ratio } => {
                let cell = crate::world::World::cell_of(self.world.pos[owner as usize]);
                let target = self.live_ops.iter().copied().find(|&u| {
                    u != owner
                        && self.world.alive[u as usize]
                        && self.world.side[u as usize] == crate::event::Side::Ally
                        && self.world.op[u as usize]
                            .as_ref()
                            .is_some_and(|o| (o.template as usize) < self.n_squad)
                        && crate::world::World::cell_of(self.world.pos[u as usize]) == cell
                });
                if let Some(u) = target {
                    self.relic_rest.device_respawn.insert(u, respawn_ratio);
                    if !self.withdraw_node(u, false, false, true) {
                        self.relic_rest.device_respawn.remove(&u);
                    }
                }
                self.finish_unit_code(
                    owner,
                    None,
                    "device_crane_used",
                    crate::world::finish::SILENT_WITHDRAW,
                );
            }
        }
    }
    pub(crate) fn run_remaining_device_event(
        &mut self,
        b: crate::buff::BuffUid,
        key: &str,
        bb: &Bb,
        ev: crate::nodes::Ev,
    ) -> Option<bool> {
        if key != "device_bomb" {
            return None;
        }
        if ev == crate::nodes::Ev::BuffTrigger {
            let owner = self.buffs.insts[b as usize].owner;
            let cell = crate::world::World::cell_of(self.world.pos[owner as usize]);
            for e in self.live_enemies.clone() {
                let c = crate::world::World::cell_of(self.world.pos[e as usize]);
                if self.world.alive[e as usize]
                    && (cell.row - c.row).abs() + (cell.col - c.col).abs() <= 1
                {
                    self.literal_cc_status(
                        owner,
                        e,
                        "stun",
                        Fp::from_data(bb.num("stun").unwrap()),
                    );
                }
            }
            self.finish_unit_code(
                owner,
                None,
                "device_bomb_used",
                crate::world::finish::SILENT_WITHDRAW,
            );
        }
        Some(true)
    }
}

impl<S: Sink> Battle<S> {
    pub(crate) fn remaining_device_respawn(&mut self, u: Uid, seconds: Fp) -> Fp {
        self.relic_rest
            .device_respawn
            .remove(&u)
            .map_or(seconds, |ratio| seconds.mul(ratio))
    }
}
