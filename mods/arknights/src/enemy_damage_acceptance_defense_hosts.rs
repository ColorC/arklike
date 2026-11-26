//! [STUB PropLikeEnemy] Damage acceptance and defense data use ordinary Buff/packet hosts.
use crate::{
    component::{CAbility, CKind, CompPlan},
    data::EnemyTemplate,
    prefab::EnemyPrefab,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
pub struct PropDamage {
    pub mode: Option<u8>,
    pub arts_or_true: bool,
}

pub(crate) fn bind_prop(p: &EnemyPrefab, out: &mut CompPlan) {
    let Some(unit) = p
        .comps
        .iter()
        .find(|c| c.kind == "unit" && c.class == "PropLikeEnemy")
    else {
        return;
    };
    static FIELDS: std::sync::OnceLock<BTreeMap<String, BTreeMap<String, serde_json::Value>>> =
        std::sync::OnceLock::new();
    let fields = FIELDS.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_damage_acceptance_defense_hosts_props.json"))
        .unwrap()
    });
    let value = |key: &str| {
        unit.opts
            .get(key)
            .or_else(|| fields.get(&unit.path)?.get(key))
            .and_then(|v| v.as_i64())
    };
    let result = (|| {
        // [STUB PropLikeEnemy] “需要15次法术或真实伤害击倒” / “需要30次伤害击倒”.
        // The sparse prefab omits explicit false/zero/default-valued fields;
        // preserve the real serialized acceptance and phase fields per asset.
        let specific =
            value("_acceptSpecificDamageType").ok_or("damage type acceptance missing")?;
        if specific != 0 && value("_acceptDamageType") != Some(2) {
            return Err("damage acceptance type unsupported");
        }
        let mode = if value("_onlyAffectSpecificModeIndex").ok_or("phase acceptance missing")? != 0
        {
            Some(
                u8::try_from(value("_specificModeIndex").ok_or("damage phase missing")?)
                    .map_err(|_| "invalid damage phase")?,
            )
        } else {
            None
        };
        Ok(PropDamage {
            mode,
            arts_or_true: specific != 0,
        })
    })();
    match result {
        Ok(config) => out.prop_damage = Some(config),
        Err(why) => out
            .refused
            .push(format!("{}:PropLikeEnemy ({why})", unit.path)),
    }
}

fn has_kind(template: &str, kind: &str, seen: &mut BTreeSet<String>) -> bool {
    if !seen.insert(template.into()) {
        return false;
    }
    let Some(info) = crate::prefab::template_info(template) else {
        return false;
    };
    if info.kinds.iter().any(|k| k == kind) {
        return true;
    }
    fn visit(v: &serde_json::Value, kind: &str, seen: &mut BTreeSet<String>) -> bool {
        match v {
            serde_json::Value::Object(m) => {
                m.get("templateKey")
                    .and_then(|v| v.as_str())
                    .is_some_and(|t| has_kind(t, kind, seen))
                    || m.values().any(|v| visit(v, kind, seen))
            }
            serde_json::Value::Array(a) => a.iter().any(|v| visit(v, kind, seen)),
            _ => false,
        }
    }
    info.body
        .as_ref()
        .is_some_and(|body| visit(body, kind, seen))
}

/// [STUB AuraAbility/PassiveBuffAbility] Install defenses in their authored
/// modes even when a named skill supplies the SwitchMode producer. The older
/// mode discovery only walks exposed Buffs, not SkillCast's named payload.
pub(crate) fn prepare(t: &EnemyTemplate, p: &EnemyPrefab, out: &mut CompPlan) -> BTreeSet<String> {
    let mut paths = BTreeSet::new();
    let shield_modes = p
        .comps
        .iter()
        .filter(|a| {
            a.class == "PassiveBuffAbility"
                && a.buffs
                    .values()
                    .flatten()
                    .any(|b| has_kind(&b.template, "BlockDamage", &mut BTreeSet::new()))
        })
        .filter_map(|a| crate::enemy_reborn_lifecycle::mode(p, &a.path))
        .collect::<BTreeSet<_>>();
    for a in p
        .comps
        .iter()
        .filter(|a| matches!(a.class.as_str(), "AuraAbility" | "PassiveBuffAbility"))
    {
        let board = crate::enemy_casting_buff::board(t, &a.path);
        let projected = a.class == "AuraAbility"
            && board
                .iter()
                .any(|(k, _)| k.eq_ignore_ascii_case("attack@damage_resistance"))
            && a.buffs
                .values()
                .flatten()
                .any(|b| b.template == "damage_resistance");
        let shield = a.class == "PassiveBuffAbility"
            && a.buffs
                .values()
                .flatten()
                .any(|b| has_kind(&b.template, "BlockDamage", &mut BTreeSet::new()));
        let float = a.class == "PassiveBuffAbility"
            && crate::enemy_reborn_lifecycle::mode(p, &a.path)
                .is_some_and(|m| shield_modes.contains(&m))
            && a.buffs
                .values()
                .flatten()
                .any(|b| has_kind(&b.template, "ChangeMotionMode", &mut BTreeSet::new()));
        if !projected && !shield && !float {
            continue;
        }
        let _strings = crate::component::AbilityBbStr::set(
            crate::enemy_casting_buff::board_strings(t, &a.path),
        );
        let reads = std::cell::RefCell::new(BTreeSet::new());
        let bb = |key: &str| {
            // [STUB Talent.GenerateAttackBlackboard] “酩酊…受到的物理与法术伤害减少”.
            // Assumption for two authored versions of this prose operand:
            // a projected attack@ value overrides the unprojected aura default.
            let key = if projected && key.eq_ignore_ascii_case("damage_resistance") {
                "attack@damage_resistance"
            } else {
                key
            };
            let row = board.iter().find(|(k, _)| k.eq_ignore_ascii_case(key));
            if row.is_some() {
                reads.borrow_mut().insert(key.to_ascii_lowercase());
            }
            row.map(|(_, v)| *v)
        };
        let result = if projected {
            crate::component::bind_physics_aura(p, a, &bb, true, true)
        } else {
            a.buffs
                .get("_buffs")
                .into_iter()
                .flatten()
                .map(|b| crate::enemy_casting_buff::bind_literal(b, &bb, true, true))
                .filter_map(Result::transpose)
                .collect::<Result<Vec<_>, _>>()
                .map(|buffs| CKind::Passive { buffs })
        };
        match result {
            Ok(kind) => {
                let selector = if a.opts.get("_selector").is_some_and(|v| !v.is_null()) {
                    match crate::selector_runtime::compile_selector(p, a, &bb) {
                        Ok(selector) => Some(std::sync::Arc::new(selector)),
                        Err(why) => {
                            out.refused.push(format!("{}:{} ({why})", a.path, a.class));
                            continue;
                        }
                    }
                } else {
                    None
                };
                let binding = match crate::toggle_group::binding(p, a) {
                    Ok(binding) => binding,
                    Err(why) => {
                        out.refused.push(format!("{}:{} ({why})", a.path, a.class));
                        continue;
                    }
                };
                out.abilities
                    .retain(|old| !(old.path == a.path && old.class == a.class));
                out.abilities.push(CAbility {
                    skill_inactive: false,
                    toggle_group: binding,
                    alias: a
                        .alias
                        .clone()
                        .unwrap_or_else(|| a.path.rsplit('/').next().unwrap_or("").into()),
                    selector,
                    path: a.path.clone(),
                    class: a.class.clone(),
                    kind,
                    talent: true,
                    mode: crate::enemy_reborn_lifecycle::mode(p, &a.path),
                });
                let family = p.at(&a.path).find(|c| c.kind == "talent").map(|c| {
                    let key = c.opt_str("_overwriteTalentKey");
                    if key.is_empty() {
                        c.path.rsplit('/').next().unwrap_or("")
                    } else {
                        key
                    }
                });
                if let Some(family) = family {
                    out.owned_families.insert(family.to_ascii_lowercase());
                    for read in reads.into_inner() {
                        let want = format!("{family}.{read}");
                        if let Some((key, _, _)) = t
                            .talent_bb
                            .iter()
                            .find(|(key, _, _)| key.eq_ignore_ascii_case(&want))
                        {
                            out.consumed_keys.insert(key.clone());
                        }
                    }
                }
                paths.insert(a.path.clone());
            }
            Err(why) => out.refused.push(format!("{}:{} ({why})", a.path, a.class)),
        }
    }
    paths
}

/// [STUB enemy_mjcbln_shield] Literal barrier break: spend the real capacity,
/// return to ground mode and reset balloon inflation. The source's hanging-
/// tile movement grace is not specified in the prose; assume the ordinary
/// authored drop pause, with no additional hanging-only movement modifier.
pub(crate) fn bind_literal(
    b: &crate::prefab::PrefabBuff,
    bb: &dyn Fn(&str) -> Option<f64>,
    enemy: bool,
    known: bool,
) -> Option<Result<Option<crate::component::CBuff>, String>> {
    if b.template != "enemy_mjcbln_shield" {
        return None;
    }
    Some(crate::nodes::with_rt_family(b, || {
        let capacity = crate::nodes::rt_allow(|| {
            b.bb.iter()
                .find(|(k, _, _)| k.eq_ignore_ascii_case("dynamic"))
                .map(|(_, v, _)| *v)
                .or_else(|| bb("dynamic"))
        })
        .ok_or("barrier capacity missing")?;
        if !capacity.is_finite() || capacity <= 0. {
            return Err("barrier capacity invalid".into());
        }
        let mut plain = b.clone();
        plain.template = "empty".into();
        let mut bound =
            crate::component::bind_buff(&plain, bb, enemy, known)?.ok_or("barrier Buff missing")?;
        let mut body = crate::prefab::template_info(&b.template)
            .and_then(|t| t.body.clone())
            .ok_or("barrier body missing")?;
        body["eventToActions"]["ON_TAKE_DAMAGE"]
            .as_array_mut()
            .ok_or("barrier damage event missing")?
            .retain(|n| {
                n["_conditionNode"]["$type"]
                    .as_str()
                    .is_none_or(|s| !s.contains("+CheckEnemyIsHanging,"))
            });
        let mut graph = crate::nodes::with_owner_side(enemy, || {
            crate::nodes::compile(&b.template, &body, bb, &|_| None)
        })?;
        graph.rt = crate::nodes::rt_inits(
            &|key| {
                crate::nodes::rt_allow(|| {
                    if key.eq_ignore_ascii_case("dynamic") {
                        Some(capacity)
                    } else {
                        bb(key)
                    }
                })
            },
            &|key| b.bb.iter().any(|(k, _, _)| k.eq_ignore_ascii_case(key)),
        );
        graph.rt_keys = crate::nodes::rt_keys();
        bound.graph = Some(std::sync::Arc::new(graph));
        Ok(Some(bound))
    }))
}
#[cfg(all(test, feature = "repo-tests"))]
#[path = "enemy_damage_acceptance_defense_hosts_tests.rs"]
mod tests;
