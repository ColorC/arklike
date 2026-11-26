//! [STUB Talent.GenerateAttackBlackboard/AbstractBasicAttack.DoSetData]
//! Handbook: carrying ammunition enhances the attack; the authored headshot_
//! board composes damage, elemental damage, control and device-only damage.
//! Ammunition remains the Enemy's real SP resource, spent by BuffToOwner event4.
use crate::{
    enemy_casting_buff::FieldFile,
    prefab::{Comp, EnemyPrefab},
};
use std::sync::OnceLock;

pub(crate) fn merge_fields(out: &mut FieldFile) {
    let extra: FieldFile = serde_json::from_str(crate::rule_data_str!("enemy_headshot_payload_hosts_fields.json"))
    .expect("headshot fields");
    // Merge exact object paths, preserving other families on the same enemy.
    for (key, incoming) in extra.enemies {
        let paths = incoming
            .iter()
            .map(|c| c.path.clone())
            .collect::<std::collections::BTreeSet<_>>();
        let current = out.enemies.entry(key).or_default();
        current.retain(|c| !paths.contains(&c.path));
        current.extend(incoming);
    }
    for (key, value) in extra.templates {
        out.templates.entry(key).or_insert(value);
    }
    for (key, value) in extra.animations {
        out.animations.entry(key).or_default().extend(value);
    }
}

fn assets() -> &'static serde_json::Value {
    static F: OnceLock<serde_json::Value> = OnceLock::new();
    F.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_headshot_payload_hosts_fields.json"))
        .expect("headshot projectiles")
    })
}

pub(crate) fn projectile_assets() -> &'static serde_json::Value {
    &assets()["projectiles"]
}

/// [STUB EnemyData prefab reference] M1 literal clone contract: a standalone
/// instance may reference an existing prefab while omitting the *entire*
/// talent board. Its description still declares that prefab's ammo effects.
/// Read those constants from the referenced prefab's real DB definition;
/// retain the instance's empty input board and its own SP/attribute overrides.
/// A partially populated board never takes this branch: missing operands refuse.
pub(crate) fn literal_clone_board(t: &crate::data::EnemyTemplate) -> Option<Vec<(String, f64)>> {
    if !t.talent_bb.is_empty() || t.key == t.prefab {
        return None;
    }
    assets()["literal_clone_boards"][&t.prefab]
        .as_array()?
        .iter()
        .map(|entry| Some((entry["key"].as_str()?.to_string(), entry["value"].as_f64()?)))
        .collect()
}

pub(crate) fn candidate(p: &EnemyPrefab, a: &Comp) -> bool {
    a.kind == "ability"
        && matches!(a.class.as_str(), "MeleeAttack" | "RangedAttack")
        && p.at(&a.path).any(|c| {
            c.class == "BuffToOwner"
                && c.buffs
                    .values()
                    .flatten()
                    .any(|b| b.template == "enemy_spmode_sp_reduce")
        })
        && a.opts
            .get("_metadata")
            .is_some_and(|m| m["blackboardPrefix"] == "headshot_")
}

/// Do not let missing authored payloads become zero-valued successful attacks.
pub(crate) fn validate(
    t: &crate::data::EnemyTemplate,
    p: &EnemyPrefab,
    a: &Comp,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<(), String> {
    if !candidate(p, a) {
        return Ok(());
    }
    if !t.sp_data.is_some_and(|s| s.max_sp > 0) {
        return Err("headshot ammunition resource missing".into());
    }
    if !bb("sp").is_some_and(|v| v.is_finite() && v < 0.) {
        return Err("headshot ammunition cost missing/invalid".into());
    }
    for b in a.buffs.get("_activeBuffs").into_iter().flatten() {
        let key = if b.template == "enemy_fixed_value_damage_to_trap" {
            Some("trapdamage")
        } else if b.key == "disarmed_and_cant_use_skill" {
            Some("disarmed_duration")
        } else {
            None
        };
        if let Some(key) = key {
            if !bb(key).is_some_and(|v| v.is_finite() && v > 0.) {
                return Err(format!("headshot {key} missing/invalid"));
            }
        }
    }
    if a.opt_i64("_elementDamageType") != 0
        && !bb("ep_damage_ratio").is_some_and(|v| v.is_finite() && v > 0.)
    {
        return Err("headshot elemental ratio missing/invalid".into());
    }
    Ok(())
}

/// Count only operands whose ordinary owner/hit consumers compiled successfully.
pub(crate) fn attack_keys(
    t: &crate::data::EnemyTemplate,
    p: &EnemyPrefab,
    path: &str,
    plan: &crate::enemy_casting_buff::Plan,
) -> Vec<String> {
    let Some(a) = p.at(path).find(|a| candidate(p, a)) else {
        return vec![];
    };
    let mut keys = Vec::new();
    if plan
        .events
        .iter()
        .flat_map(|(_, _, bs)| bs)
        .any(|b| b.template == "enemy_spmode_sp_reduce")
    {
        keys.push("sp");
    }
    if plan
        .active
        .iter()
        .any(|b| b.template == "enemy_fixed_value_damage_to_trap")
    {
        keys.push("trapdamage");
    }
    if plan.active.iter().any(|b| {
        b.peek
            .iter()
            .any(|(key, value)| key == "disarmed_duration" && value.is_some())
    }) {
        keys.push("disarmed_duration");
    }
    if plan.element.is_some() {
        keys.push("ep_damage_ratio");
    }
    if plan.damage.is_some() {
        keys.push(a.opt_str("_atkScaleKey"));
    }
    let mode = plan.mode.unwrap_or(0) as usize;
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
            let prefix = format!("{}.attack@headshot_", family.to_ascii_lowercase());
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

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    // TEXT ShotBuff headshot_sp "携带弹药时": missing cost/resource must not silently become a free enhanced attack.
    fn missing_ammunition_operands_refuse_the_real_attack() {
        let data = crate::c10e_tests::data().unwrap();
        let mut s = crate::c13_tests::basic();
        s.level_id = "Obt/Roguelike/RO4/level_rogue4_6-2".into();
        let mut t = crate::data::Level::load(data, &s)
            .unwrap()
            .enemies
            .into_iter()
            .find(|t| t.prefab == "enemy_1216_cansld")
            .unwrap();
        let path = format!("{}/Modes/HeadShot/Body/Attack", t.prefab);
        assert!(crate::enemy_casting_buff::compile_component(&t, &path).is_ok());
        t.talent_bb
            .retain(|(key, _, _)| !key.ends_with("headshot_sp"));
        assert!(crate::enemy_casting_buff::compile_component(&t, &path)
            .unwrap_err()
            .contains("ammunition cost"));
        t.talent_bb
            .push(("shotbuff.attack@headshot_sp".into(), -1., None));
        t.sp_data = None;
        assert!(crate::enemy_casting_buff::compile_component(&t, &path)
            .unwrap_err()
            .contains("ammunition resource"));
    }
}
