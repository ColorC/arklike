//! [STUB MeleeAttack/RangedAttack] Attack objects with owner callbacks and
//! directly callable payloads share the ordinary casting host. Values and
//! selectors stay on the authored object; no enemy identity selects behavior.
use crate::prefab::{Comp, EnemyPrefab};

/// Account only the ordinary attack operands the compiled payload uses.
pub(crate) fn attack_keys(
    t: &crate::data::EnemyTemplate,
    p: &EnemyPrefab,
    path: &str,
    plan: &crate::enemy_casting_buff::Plan,
) -> Vec<String> {
    let Some(a) = p.at(path).find(|a| a.kind == "ability") else {
        return vec![];
    };
    let mode = plan.mode.unwrap_or(0) as usize;
    let mut keys = Vec::new();
    if plan.damage.is_some() {
        keys.push(a.opt_str("_atkScaleKey"));
    }
    if plan.element.is_some() {
        keys.push("ep_damage_ratio");
    }
    if matches!(a.class.as_str(), "MultiMeleeAttack" | "MultiRangedAttack") {
        keys.push("times");
    }
    if plan.selector.is_some() {
        keys.push("max_target");
    }
    if plan
        .active
        .iter()
        .any(|b| b.graph.as_ref().is_some_and(|g| !g.range_ids().is_empty()))
    {
        keys.push("range_id");
    }
    p.comps
        .iter()
        .filter(|c| c.kind == "talent" && crate::enemy_owner_buff_hosts::talent_in_mode(c, mode))
        .flat_map(|c| {
            let family = c.opt_str("_overwriteTalentKey");
            let family = if family.is_empty() {
                c.path.rsplit('/').next().unwrap_or("")
            } else {
                family
            };
            let prefix = format!("{}.attack@", family.to_ascii_lowercase());
            t.talent_bb
                .iter()
                .filter(|(key, _, _)| {
                    key.to_ascii_lowercase()
                        .strip_prefix(&prefix)
                        .is_some_and(|tail| keys.iter().any(|k| tail.eq_ignore_ascii_case(k)))
                })
                .map(|(key, _, _)| key.clone())
                .collect::<Vec<_>>()
        })
        .collect()
}

/// [STUB AuraAbility] An air support's activated mode owns the same literal
/// DEF/recovery aura as its data says, including before the mode is selected.
pub(crate) fn arrival_auras(
    t: &crate::data::EnemyTemplate,
    p: &EnemyPrefab,
    out: &mut crate::component::CompPlan,
) -> std::collections::BTreeSet<String> {
    let mut paths = std::collections::BTreeSet::new();
    if !p
        .comps
        .iter()
        .any(|c| c.class == "AirSupportReachExitChecker")
    {
        return paths;
    }
    for a in p.comps.iter().filter(|c| c.class == "AuraAbility") {
        let board = crate::enemy_casting_buff::board(t, &a.path);
        let bb = |key: &str| {
            board
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| *v)
        };
        let _strings = crate::component::AbilityBbStr::set(
            crate::enemy_casting_buff::board_strings(t, &a.path),
        );
        match crate::component::bind_physics_aura(p, a, &bb, true, true) {
            Ok(kind) => {
                let mode = p
                    .comps
                    .iter()
                    .find(|c| c.kind == "unit")
                    .and_then(|u| u.opts.get("_modes"))
                    .and_then(|v| v.as_array())
                    .and_then(|m| {
                        m.iter().position(|m| {
                            m["$ref"]
                                .as_str()
                                .and_then(|s| s.rsplit_once('#'))
                                .is_some_and(|(path, _)| a.path.starts_with(&format!("{path}/")))
                        })
                    })
                    .map(|m| m as u8);
                out.abilities.push(crate::component::CAbility {
                    skill_inactive: false,
                    toggle_group: None,
                    alias: String::new(),
                    selector: None,
                    path: a.path.clone(),
                    class: a.class.clone(),
                    kind,
                    talent: true,
                    mode,
                });
                {
                    let family = p
                        .at(&a.path)
                        .find(|c| c.class == "Talent")
                        .map(|t| t.opt_str("_overwriteTalentKey"))
                        .unwrap_or("");
                    let family = if family.is_empty() {
                        a.path.rsplit('/').next().unwrap()
                    } else {
                        family
                    };
                    let prefix = format!("{}.", family.to_ascii_lowercase());
                    out.consumed_keys.extend(
                        t.talent_bb
                            .iter()
                            .filter(|(key, _, _)| key.to_ascii_lowercase().starts_with(&prefix))
                            .map(|(key, _, _)| key.clone()),
                    );
                    out.owned_families.insert(family.to_ascii_lowercase());
                }
                paths.insert(a.path.clone());
            }
            Err(why) => out.refused.push(format!("{}:AuraAbility ({why})", a.path)),
        }
    }
    paths
}

pub(crate) const NODE_KINDS: &[&str] = &[
    "AssignAmmoSkillRemainingCountToBB",
    "AmmoSkillCountModifier",
    "Empty",
    "IfTargetEqual",
    "EnemyChangeRouteToEndTile",
];

/// [STUB HitBehaviour] A missing range produces no area contacts; the
/// SimpleProjectile's explicit trace flag still delivers one ordinary hit.
pub(crate) fn trace_projectile(key: &str) -> bool {
    static ASSETS: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();
    let Some(cs) = ASSETS.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_attack_payload_hosts_fields.json"))
        .unwrap()
    })["projectiles"][key]
        .as_array()
    else {
        return false;
    };
    cs.iter()
        .any(|c| c["class"] == "HitBehaviour" && c["fields"]["_rangeToLoad"].is_null())
        && cs
            .iter()
            .find(|c| c["class"] == "SimpleProjectile")
            .is_some_and(|c| c["fields"]["_alwaysHitTraceTargetInTheEnd"] == 1)
        && cs.iter().all(|c| {
            matches!(
                c["class"].as_str(),
                Some("SimpleProjectile" | "HitBehaviour" | "EffectBehaviour" | "AdvancedMovement")
            )
        })
}

pub(crate) fn trace_delivery(key: &str) -> Result<(bool, bool), String> {
    static ASSETS: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();
    let assets = ASSETS.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_attack_payload_hosts_fields.json"))
        .unwrap()
    });
    let controller = assets["projectiles"][key]
        .as_array()
        .and_then(|cs| cs.iter().find(|c| c["class"] == "SimpleProjectile"))
        .and_then(|c| c["fields"].get("_actionController"))
        .ok_or("trace projectile action controller missing")?;
    Ok((
        controller["_dontAddBuffs"] == 0,
        controller["_excludeAttachments"] == 0,
    ))
}

/// [STUB LassoProjectile] A zero-damage link with an attack-finish owner
/// callback keeps its cast alive until the target disappears or link expires.
pub(crate) fn control_lasso(p: &EnemyPrefab, a: &Comp) -> Option<Result<crate::fp::Fp, String>> {
    if a.class != "RangedAttack"
        || a.opt_f64("_atkScale") != 0.
        || a.opt_i64("_waitForProjectileInvalid") == 0
        || a.buffs.get("_activeBuffs").is_some_and(|v| !v.is_empty())
        || !p
            .at(&a.path)
            .any(|c| c.class == "ActionToOwner" && c.opt_i64("_runActionOnEvent") == 6)
    {
        return None;
    }
    static ASSETS: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();
    let cs = ASSETS.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_attack_payload_hosts_fields.json"))
        .unwrap()
    })["projectiles"][a.opt_str("_projectileKey")]
    .as_array()?;
    let lasso = cs.iter().find(|c| c["class"] == "LassoProjectile")?;
    Some((|| {
        if cs.iter().any(|c| {
            !matches!(
                c["class"].as_str(),
                Some("LassoProjectile" | "HarpoonMovement" | "HarpoonRenderer")
            )
        }) {
            return Err("control lasso has an additional gameplay behavior".into());
        }
        let f = &lasso["fields"];
        if f["_lifeTimeType"] != 1 || f["_getLifeTimeFromBB"] != 0 {
            return Err("control lasso lifetime branch unsupported".into());
        }
        let life = f["_lifeTime"]
            .as_f64()
            .ok_or("control lasso life missing")?;
        let link = f["_linkDuration"]
            .as_f64()
            .ok_or("control lasso link duration missing")?;
        let duration = life.min(link);
        if !duration.is_finite() || duration <= 0. {
            return Err("control lasso duration invalid".into());
        }
        Ok(crate::fp::Fp::from_data(duration))
    })())
}

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    CarryCharacter {
        time: crate::nodes::BbRef,
        cooldown: crate::nodes::BbRef,
        speed: crate::nodes::BbRef,
        kill_only: bool,
    },
    Equal {
        left: crate::nodes::Role,
        right: crate::nodes::Role,
        null_equal: bool,
    },
    RouteToEnd {
        target: crate::nodes::Role,
    },
    AmmoCount {
        target: crate::nodes::Role,
        output: u8,
    },
    ConsumeAmmo {
        target: crate::nodes::Role,
        count: crate::nodes::BbRef,
        fallback: u32,
        events: bool,
    },
    AuraProjectile {
        position: crate::nodes::Role,
        plan: std::sync::Arc<crate::enemy_projectile_talents::Emission>,
        buffs: Vec<crate::nodes::ChildBuff>,
    },
    /// Assume Empty ends a replacement action list without delivering damage.
    Empty,
}

#[derive(Default, Debug)]
pub(crate) struct State {
    pub carried: Vec<Carried>,
    pub captured: std::collections::BTreeSet<usize>,
}
#[derive(Debug)]
pub(crate) struct Carried {
    pub host: u32,
    pub card: usize,
    pub until: crate::fp::Fp,
    pub direction: crate::snapshot::Direction,
    pub modifier: u32,
    pub volume: i64,
    pub cooldown: crate::fp::Fp,
}

/// [STUB CreateDeckBuff/SpawnCharacterByUid] Literal carrying contract of
/// this authored template: remove the actual Character, hold its real card,
/// increase the carrier's block volume, then put the Character down. All
/// GetChar and lethal-hit callers use this same template, never an enemy ID.
pub(crate) fn bind_carry(
    b: &crate::prefab::PrefabBuff,
    bb: &dyn Fn(&str) -> Option<f64>,
    enemy: bool,
    known: bool,
) -> Option<Result<Option<crate::component::CBuff>, String>> {
    if !matches!(
        b.template.as_str(),
        "enemy_mjcdog_char" | "enemy_mjcdog_kill"
    ) {
        return None;
    }
    Some((|| {
        let mut base = b.clone();
        base.template = "empty".into();
        base.life_type = 2;
        let mut bound = crate::component::bind_buff(&base, bb, enemy, known)?
            .ok_or("carry buff data missing")?;
        let value = |key: &str| {
            crate::nodes::rt_index(key)
                .map(crate::nodes::BbRef::Rt)
                .unwrap_or_else(|| crate::nodes::BbRef::Lit(bb(key).map(|v| v as f32)))
        };
        let kill_only = b.template == "enemy_mjcdog_kill";
        let node = crate::nodes::Op::AttackPayload(Box::new(Node::CarryCharacter {
            time: value("first_trigger_interval"),
            cooldown: value("cooldown"),
            speed: value("move_speed"),
            kill_only,
        }));
        bound.life = Some(if kill_only {
            crate::fp::Fp::from_data(b.life)
        } else {
            crate::fp::Fp::ZERO
        });
        bound.limited_zero = kill_only;
        bound.graph = Some(std::sync::Arc::new(crate::nodes::Graph {
            before_dead: if kill_only {
                vec![node.clone()]
            } else {
                vec![]
            },
            events: if kill_only {
                vec![]
            } else {
                vec![(crate::nodes::Ev::BuffStart, vec![node])]
            },
            rt: crate::nodes::rt_inits(&|k| crate::nodes::rt_allow(|| bb(k)), &|k| {
                b.bb.iter().any(|(key, _, _)| key.eq_ignore_ascii_case(k))
            }),
            rt_keys: crate::nodes::rt_keys(),
            ..Default::default()
        }));
        Ok(Some(bound))
    })())
}

/// [STUB EmitProjectile/AuraHitBehaviour] Text: attacks leave a burning
/// area. The ordinary persistent projectile owns contact BuffUIDs until a
/// target leaves or its authored projectile_life_time expires.
pub(crate) fn aura_projectile(
    v: &serde_json::Value,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Option<Result<crate::nodes::Op, String>> {
    static ASSETS: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();
    let key = v["_projectileKey"].as_str()?;
    let cs = ASSETS.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_attack_payload_hosts_fields.json"))
        .unwrap()
    })["projectiles"][key]
        .as_array()?;
    let aura = cs.iter().find(|c| c["class"] == "AuraHitBehaviour")?;
    Some((|| {
        use crate::{
            component::TargetFilter,
            fp::Fp,
            nodes::{ChildBuff, Op, Role},
        };
        for flag in [
            "_emitOnRootTile",
            "_targetPosFromBB",
            "_useSourceAsProjectileSource",
            "_useProjectileAsTarget",
            "_useTargetAsStartPoint",
            "_useSourceProjectileAsStartPoint",
            "_extraBlackboard",
            "_useTileAsTarget",
            "_useSnapshotAbilityWhenFromBuff",
            "_useTargetRootTile",
            "_useAbilityTileSelector",
        ] {
            if v[flag] == true {
                return Err(format!("aura projectile {flag} unsupported"));
            }
        }
        if v["_overwriteActions"] != true
            || v["_overwriteBuffs"] != true
            || v["_ev"] != "ON_HIT_OBJECT"
        {
            return Err("aura projectile needs explicit replacement actions and buffs".into());
        }
        if v["_actions"].as_array().is_none_or(|a| {
            a.iter().any(|a| {
                a["$type"]
                    .as_str()
                    .is_none_or(|s| !s.split(',').next().unwrap_or("").ends_with("+Empty"))
            })
        }) {
            return Err("aura projectile action payload requires its contact Host".into());
        }
        let projectile = &cs
            .iter()
            .find(|c| c["class"] == "SimpleProjectile")
            .ok_or("aura projectile base missing")?["fields"];
        if projectile["_lifeTimeType"] != 1 || projectile["_stopWhenSourceInvalid"] != 0 {
            return Err("aura projectile lifetime branch unsupported".into());
        }
        let lifetime = if projectile["_getLifeTimeFromBB"] == 1 {
            bb("projectile_life_time")
        } else {
            projectile["_lifeTime"].as_f64()
        }
        .filter(|n| n.is_finite() && *n > 0.)
        .ok_or("aura projectile lifetime missing")?;
        let radius = bb("projectile_range")
            .filter(|n| n.is_finite() && *n > 0.)
            .ok_or("aura projectile projectile_range missing")?;
        let options = &aura["fields"]["_targetOptions"];
        let side = options["targetSide"]
            .as_i64()
            .ok_or("aura target side missing")?;
        if !matches!(side, 1 | 2) || options["targetCategory"] != 1 {
            return Err("aura projectile target category unsupported".into());
        }
        let mut buffs = Vec::new();
        for raw in v["_buffDataList"]
            .as_array()
            .ok_or("aura projectile buff list missing")?
        {
            let data = crate::nodes::prefab_buff_of_template_json(raw)?;
            // [STUB EmitProjectile._extraBlackboard] The field's fixed-value
            // damage retains its default multiplier. The attack action's
            // zero atk_scale suppresses the shell hit, not the burning field.
            let field_bb = |key: &str| {
                if key.eq_ignore_ascii_case("atk_scale") && v["_extraBlackboard"] == false {
                    None
                } else {
                    bb(key)
                }
            };
            let buff = crate::enemy_casting_buff::bind_literal(&data, &field_bb, false, true)?
                .ok_or("aura projectile gameplay buff empty")?;
            buffs.push(ChildBuff(std::sync::Arc::new(buff)));
        }
        let controller = &projectile["_actionController"];
        let plan = crate::enemy_projectile_talents::Emission {
            path: String::new(),
            key: key.into(),
            node_roles: None, // AuraProjectile supplies its own typed position role.
            actions: vec![],
            reached: vec![],
            filter: Some(TargetFilter {
                same_side: side == 1,
                side_any: false,
                motion: options["targetMotion"]
                    .as_i64()
                    .ok_or("aura motion missing")?,
                category: 1,
                tf: true,
                atf: true,
             selective: None, }),
            radius: Some(Fp::from_data(radius)),
            profession: 0,
            tile: false,
            lifetime: Fp::from_data(lifetime),
            persistent: true,
            reach_at_end: false,
            // A target keeps one Buff for continuous contact. The Buff's own
            // interval controls damage; no duplicate hit timer deals damage.
            interval: Fp::from_data(lifetime),
            detach_leave: controller["_detachBuffsWhenTargetLeave"] == 1,
            detach_stop: controller["_detachAllBuffsWhenStopped"] == 1,
            ignore_hit: false,
            ignore_reach: true,
            ignore_tile: true,
        };
        Ok(Op::AttackPayload(Box::new(Node::AuraProjectile {
            position: crate::nodes::role(&v["_sourceType"], "aura emission position")?,
            plan: std::sync::Arc::new(plan),
            buffs,
        })))
    })())
}

pub(crate) fn compile_node(
    class: &str,
    v: &serde_json::Value,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Node, String> {
    use crate::nodes::{role, rt_index, BbRef};
    match class {
        "IfTargetEqual" => Ok(Node::Equal {
            left: role(&v["_target1"], "equality left")?,
            right: role(&v["_target2"], "equality right")?,
            null_equal: v["_equalIfBothNull"] == true,
        }),
        "EnemyChangeRouteToEndTile" => Ok(Node::RouteToEnd {
            target: role(&v["_target"], "route target")?,
        }),
        "Empty" => Ok(Node::Empty),
        "AssignAmmoSkillRemainingCountToBB" => Ok(Node::AmmoCount {
            target: role(&v["_targetType"], "ammo count target")?,
            output: rt_index(
                v["_blackboardKey"]
                    .as_str()
                    .ok_or("ammo count output key missing")?,
            )
            .ok_or("ammo count output slot missing")?,
        }),
        "AmmoSkillCountModifier" => {
            for key in [
                "_modifyMaxCount",
                "_restoreMaxCount",
                "_addCountUsePercent",
                "_recoverEventCount",
                "_discardRemainingCount",
                "_useEvtRetAsReturnValue",
            ] {
                if v[key] == true {
                    return Err(format!(
                        "AmmoSkillCountModifier {key} requires its own branch"
                    ));
                }
            }
            if v["_addCount"].as_i64().unwrap_or(0) != 0 || v["_consumeEventCount"] != true {
                return Err("AmmoSkillCountModifier requires the consume branch".into());
            }
            let key = v["_consumeCountBBKey"].as_str().filter(|k| !k.is_empty());
            let count = key
                .and_then(rt_index)
                .map(BbRef::Rt)
                .unwrap_or_else(|| BbRef::Lit(key.and_then(bb).map(|n| n as f32)));
            let fallback = u32::try_from(
                v["_consumeCount"]
                    .as_i64()
                    .ok_or("ammo consume count missing")?,
            )
            .map_err(|_| "ammo consume count negative")?;
            Ok(Node::ConsumeAmmo {
                target: role(&v["_targetType"], "ammo consume target")?,
                count,
                fallback,
                events: v["_triggerConsumeEvent"] == true,
            })
        }
        _ => Err(format!("attack payload node {class} unsupported")),
    }
}

pub(crate) fn candidate(p: &EnemyPrefab, c: &Comp) -> bool {
    if c.kind != "ability" {
        return false;
    }
    // [STUB EnemyHostSelector] Common host-targeted attacks already use
    // CKind::HostLink: repeat the authored hit Buffs while the projection
    // lives and detach them when it dies. A fixed-time cast must not claim
    // that same object or report its persistent lasso as an unsupported hit.
    if c.class == "RangedAttack" && c.path.contains("/CommonAbility/")
        && c.opts.get("_selector").and_then(|v| v["$ref"].as_str())
            .is_some_and(|r| r.ends_with("#EnemyHostSelector"))
    {
        return false;
    }
    let normal = p.comps.iter().filter(|m| m.class == "UnitMode").any(|m| {
        ["_attack", "_combat"].iter().any(|key| {
            m.opts
                .get(*key)
                .and_then(|v| v["$ref"].as_str())
                .and_then(|r| r.rsplit_once('#'))
                .is_some_and(|(path, _)| path == c.path)
        })
    });
    match c.class.as_str() {
        "SummonEnemyToTileAbility" => true,
        "AnimatedActionToTargetAbility" => {
            c.buffs.get("_activeBuffs").is_some_and(|b| !b.is_empty())
        }
        "MeleeAttack" | "RangedAttack" => {
            if c.class == "RangedAttack"
                && c.opt_i64("_timeMode") == 2
                && c.opt_str("_animKey").is_empty()
            {
                return true;
            }
            p.at(&c.path).any(|b| b.class == "ActionToOwner")
            || !normal && p.at(&c.path).any(|b| b.class == "BuffToOwner")
            // Fixed-time attacks outside a mode are direct-call objects. Their
            // selector is real even when the metadata alias is omitted.
            || !normal && c.opt_i64("_timeMode") == 2 && c.opts.get("_selector").is_some_and(|s| !s.is_null())
        }
        _ => false,
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;

    #[test]
    fn host_links_keep_their_owner_without_excluding_other_fixed_attacks() {
        let mut count = 0;
        for p in crate::prefab::get().enemies.values() {
            for c in &p.comps {
                if c.class != "RangedAttack" || !c.path.contains("/CommonAbility/")
                    || !c.opts.get("_selector").and_then(|v| v["$ref"].as_str())
                        .is_some_and(|r| r.ends_with("#EnemyHostSelector")) { continue; }
                count += 1;
                assert!(!candidate(p, c));
                let mut ordinary = c.clone();
                ordinary.opts.insert("_selector".into(), serde_json::json!({"$ref":"unit/selector#AdvancedSelector"}));
                assert!(candidate(p, &ordinary));
            }
        }
        assert!(count >= 2, "both authored host-link variants must be covered");
    }
}
