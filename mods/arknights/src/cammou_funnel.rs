//! A7 驭械 (CammouTrait / MultiFunnelTrait): the floating unit attacks
//! through the prefab, not a literal trait packet.
//!
//! Native reading (rule-spec spec, bindings operators.json):
//! * The trait object (`CammouTrait`, or `MultiFunnelTrait`, a
//!   PassiveBuffAbility subclass) adds its `_buffs` to the owner; the
//!   templates `cammou_tr` / `kjera_tr` (also rockr) / `gdglow_tr` /
//!   `malist_tr` / `tmslot_tr` (buff_template_data) all run
//!   ON_ABILITY_CAST_ON_TARGET -> `TriggerAbility` `_abilityName` "Funnel",
//!   owner BUFF_OWNER, target TARGET, not `_castDirectly`: every ability
//!   cast on a target (the `_attack` RangedAttack at its strike) casts the
//!   general ability named Funnel at that target.
//! * The Default (and Cammou's S1) UnitMode `_generalAbilities` hold that
//!   `FunnelNormalAttack` / `MultiFunnelNormalAttack` (RangedAttack
//!   subclasses): `_timeMode` 2, `_cooldown` 0, no `_animKey`,
//!   `_waitForAttackEvent`, `_selector` null. Its cast waits
//!   EasyToStartAbility.WaitForNextEvent(19, m_cachedDuration = 0)
//!   through AsyncUtil.WaitWhileForFixedSeconds (:
//!   frameCnt = max(1, round(0 / dt)) = 1), so it spells on the next frame.
//!   AbilityStandard.UpdateTargets: `_selectTargetSource` 1 / 2 with
//!   no selector finds nothing, then `_alwaysIncludeTarget` adds the valid
//!   input target -- the cast target alone for both sources.
//! * Atk scale: `FunnelNormalAttack.OnCastOnTarget` ->
//!   `CammouTrait.SetFunnelAtkScale`; `MultiFunnelNormalAttack.
//!   OnCastOnTarget` -> `MultiFunnelTrait.SetNormalAtkScale`
//!    (then AbstractBasicAttack.ApplyAtkScale). Both: the same
//!   target as the stored one -> stack + 1 while below the max stack count
//!   (else it stays at the max), another target -> store it, stack 0;
//!   scale = min(init + stack x delta, max). MultiFunnelTrait's max is
//!   `m_maxAtkScaleMultiplier` x `m_maxAtkScale` (get_maxAtkScale );
//!   the multiplier is 1 (DoSetData ) until a
//!   ModifyFunnelMaxAtkScaleMultiplier node (rockr S2 overload, whitw2's
//!   talent) calls UpdateMaxAtkScaleMultiplier -- not hosted here.
//!   `_normalAttackMultiFunnelsButSingleAbility` (whitw2 only) limits the
//!   stack to the first funnel ability; whitw2's `_attack` is a
//!   MultiFunnelsNormalAttack and keeps the literal host.
//! * RangedAttack.OnCastOnTarget then creates `_projectileKey` at
//!   `_mountPointType` (SingleSpineAnimator GetMountPoint: 5 / 6 /
//!   8 / 9 -> `_specialPoint0..3`; operator_traits.json `mount_point_types`
//!   keeps the field comp_of drops).
//! * The trait blackboard keys init_atk_scale / delta_atk_scale /
//!   max_atk_scale / max_stack_cnt (CammouTrait.DoSetData,
//!   MultiFunnelTrait.DoSetData ).
//!
//! Device (P3 c10-cammou 20261118-081550): every RangedAttack projectile
//! (516, 555,...) is followed one frame later by the FunnelNormalAttack one
//! on the same target; 29.6 / 51.8 on gopro (ATK 148 x 0.2 / 0.35), 37 ->
//! 64.75 -> 92.5 -> 120.25 on a slime kept as the target, back to 37 on a
//! new one. No device trace has a MultiFunnelTrait operator.
use crate::opcomp::traits_data;
use std::{collections::BTreeSet, sync::OnceLock};

/// Trait object classes whose Funnel is the prefab general ability.
const TRAIT_CLASSES: [&str; 2] = ["CammouTrait", "MultiFunnelTrait"];
const FUNNEL_CLASSES: [&str; 2] = ["FunnelNormalAttack", "MultiFunnelNormalAttack"];

/// The trait object is CammouTrait, or a MultiFunnelTrait without
/// `_normalAttackMultiFunnelsButSingleAbility`, and the Default mode holds
/// its funnel ability.
pub fn owns(char_id: &str) -> bool {
    static OWNERS: OnceLock<BTreeSet<String>> = OnceLock::new();
    OWNERS.get_or_init(|| {
        traits_data().traits.iter().filter(|(id, v)| {
            v.iter().any(|c| TRAIT_CLASSES.contains(&c.class.as_str()) && c.opt_i64("_normalAttackMultiFunnelsButSingleAbility") == 0)
                && funnel(id, 0).ok().flatten().is_some()
        }).map(|(id, _)| id.clone()).collect()
    }).contains(char_id)
}

/// `name` is the funnel ability of one of `char_id`'s modes.
pub fn hosts(char_id: &str, name: &str) -> bool {
    owns(char_id) && traits_data().mode_general.get(char_id).is_some_and(|m| m.keys().any(|&k| funnel(char_id, k).ok().flatten().is_some_and(|f| f.name == name)))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Funnel {
    /// The ability's search name: `_metadata.namedAsAlias`, else its
    /// GameObject's.
    pub name: String,
    pub projectile: String,
    /// `_specialPoint<n>` of the owner (`_mountPointType` 5 / 6 / 8 / 9).
    pub special: u8,
}

/// The funnel ability of `char_id`'s UnitMode `mode`.
pub fn funnel(char_id: &str, mode: u8) -> Result<Option<Funnel>, String> {
    let Some(comps) = traits_data().mode_general.get(char_id).and_then(|m| m.get(&mode)) else { return Ok(None) };
    let Some(a) = comps.iter().find(|c| FUNNEL_CLASSES.contains(&c.class.as_str())) else { return Ok(None) };
    if a.opt_i64("_timeMode") != 2 || a.opt_f64("_cooldown") != 0.0 || a.opt_f64("_preDelay") != 0.0 || !a.opt_str("_animKey").is_empty() {
        return Err(format!("{}: {} timing options", a.path, a.class));
    }
    if a.opt_i64("_damageType") != 2 || !a.nodes.is_empty() || !a.buffs.is_empty() || a.opts.get("_selector").is_some_and(|s| !s.is_null()) || a.opt_i64("_alwaysIncludeTarget") != 1 {
        return Err(format!("{}: {} damage / target options", a.path, a.class));
    }
    let projectile = a.opt_str("_projectileKey");
    if projectile.is_empty() {
        return Err(format!("{}: {} projectile", a.path, a.class));
    }
    let special = match traits_data().mount_point_types.get(&format!("{}#{}", a.path, a.class)) {
        Some(5) => 0,
        Some(6) => 1,
        Some(8) => 2,
        Some(9) => 3,
        other => return Err(format!("{}: {} `_mountPointType` {other:?}", a.path, a.class)),
    };
    let name = a.alias.clone().unwrap_or_else(|| a.path.rsplit('/').next().unwrap_or("").to_string());
    Ok(Some(Funnel { name, projectile: projectile.to_string(), special }))
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn cammou_owns_its_default_and_s1_funnels() {
        assert!(owns("char_328_cammou"));
        let f = funnel("char_328_cammou", 0).unwrap().unwrap();
        assert_eq!(f, Funnel { name: "Funnel".into(), projectile: "projectile_chr_cammou_funnel".into(), special: 0 });
        assert_eq!(funnel("char_328_cammou", 1).unwrap().unwrap().projectile, "projectile_chr_cammou_funnel_s1");
        assert_eq!(funnel("char_328_cammou", 2).unwrap(), None);
        assert!(hosts("char_328_cammou", "Funnel") && !hosts("char_328_cammou", "Effect"));
    }
    #[test]
    fn multi_funnel_trait_owners_cast_their_default_funnel() {
        // Bindings operators.json: MultiFunnelNormalAttack `_projectileKey`,
        // `_mountPointType` and `_metadata.namedAsAlias` of each Default mode.
        for (id, projectile, special) in [
            ("char_4013_kjera", "projectile_chr_kjera_funnel", 0),
            ("char_377_gdglow", "projectile_chr_gdglow_funnel", 1),
            ("char_4040_rockr", "projectile_chr_rockr_funnel", 1),
            ("char_4054_malist", "projectile_chr_malist_funnel", 0),
            ("char_4236_tmslot", "projectile_chr_tmslot_funnel", 1),
        ] {
            assert!(owns(id), "{id}");
            assert_eq!(funnel(id, 0).unwrap().unwrap(), Funnel { name: "Funnel".into(), projectile: projectile.into(), special }, "{id}");
            assert!(hosts(id, "Funnel"), "{id}");
            // Their skill modes attack with (Multi)FunnelRemoteAttack.
            assert_eq!(funnel(id, 1).unwrap(), None, "{id}");
        }
        // whitw2's `_attack` is a MultiFunnelsNormalAttack
        // (`_normalAttackMultiFunnelsButSingleAbility`).
        assert!(!owns("char_1038_whitw2"));
    }
}
