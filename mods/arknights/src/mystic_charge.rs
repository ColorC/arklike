//! P3 mystic casters (秘术师): a MultiChargeRangedAttack slot that charges an
//! AbilityChargeableGroup while it has no target and releases the stored
//! charges as ChargeRangedAttack projectiles with its next attack
//! (`data/mystic_charge.json`, tools/extract_mystic_charge.py; PC rule-spec):
//!
//! * CastToTarget f5f330: an invalid target and CanAlwaysTrigger f5f2d0
//!   (= _CheckCanCharge f5ffd0, the group not IsFullCharge f70d00) make a
//!   charge action aimed at the owner; GetAnimKey f5f7e0 plays
//!   `_chargeAnimKey`, CreateProjectile f5f500 creates nothing and
//!   OnCastOnTarget f5fbb0 calls AbilityChargeableGroup.Charge(1) f6fe50.
//!   SelectorOrAlwaysTrigger.Search a94c70 triggers whenever CanAlwaysTrigger
//!   and otherwise searches with force = true (no search ticker).
//! * An attack also casts the group (f5f330 -> slot 0x23 = CastToTarget
//!   f6fbf0): it hands m_chargeTimes to the activated ChargeRangedAttack
//!   (SetActivateAbility f708f0 from the slot's OnAttached f5f9f0), whose
//!   CastToTarget f44330 runs only with charges; CreateProjectile f443f0
//!   creates one `_projectileKey` projectile per charge from
//!   `_mountPointForProjectiles[i]` when the count <= that list's length,
//!   then SetChargeTimes(0) (f45220 -> the group's f70a40, clamped 0..max).
//! * The group's max (DoSetData f70060) is the blackboard int "times"
//!   (string literal 36049 at slot 0x188afbd88) or `_maxChargeTimes`.
//!
//! * Without a group (`_useChargeableGroup` 0) the slot drives its
//!   `_chargeAbility` itself: _CheckCanCharge f5ffd0 calls its CanCharge
//!   (virtual hook, +0x890: f442c0 m_chargeTimes < m_maxChargeTimes),
//!   OnCastOnTarget f5fbb0 its AddChargeTimes (slot 136: f441c0 += 1) and
//!   CastToTarget f5f330 its CastToTarget (slot 0x23); the ability's
//!   m_maxChargeTimes is its blackboard "times" or `_maxChargeTimes`
//!   (DoSetData f44710). Slots from scratchpad/meta/mslots.py.
//! * ExChargeRangedAttack (f48af0 / f48c60 / f48d70 / f491f0 / f49550) adds
//!   ex charges beyond the max (blackboard "times_2", literal 36050, or
//!   `_maxExChargeTimes`) released at `_exMounts` only on a `_targetValidator`
//!   target; with an ex max of 0 and `_forceExCharge` 0 every ex branch is
//!   inert and it is the ChargeRangedAttack above.
//!
//! Hosted here: the group form and the direct form with a ChargeRangedAttack
//! (or an inert ExChargeRangedAttack) that waits for the same attack event
//! without a pre-delay: indigo / hamoni Default, iris, ebnhlz / delphn
//! Default. [STUB] An active talent that feeds the charge abilities
//! (TraitTalent / Talent blackboard: 储存的攻击能量 damage scale, ex charges
//! "times_2") is not read: such operators stay on the literal Charge trait,
//! as do MergeableChargeRangeAttack (veen) and the pre-delay skill-mode
//! charge abilities.
use serde::Deserialize;
use std::{collections::BTreeMap, sync::OnceLock};

#[derive(Debug, Deserialize)]
pub struct ChargeAbility {
    pub class: String,
    #[serde(rename = "_projectileKey")]
    pub projectile_key: Option<String>,
    #[serde(rename = "_waitForAttackEvent")]
    pub wait_event: Option<i64>,
    #[serde(rename = "_preDelay")]
    pub pre_delay: Option<f64>,
    #[serde(rename = "_atkScale")]
    pub atk_scale: Option<f64>,
    #[serde(rename = "_useMountGroup")]
    pub use_mount_group: Option<i64>,
    #[serde(rename = "_extraProjectileKeys", default)]
    pub extra_projectile_keys: Vec<serde_json::Value>,
    #[serde(rename = "_maxChargeTimes")]
    pub max_charge_times: Option<i64>,
    #[serde(rename = "_maxExChargeTimes")]
    pub max_ex_charge_times: Option<i64>,
    #[serde(rename = "_forceExCharge")]
    pub force_ex_charge: Option<i64>,
    /// specialPoint index of each `_mountPointForProjectiles` entry (None:
    /// not a specialPoint type).
    pub special_points: Vec<Option<u8>>,
    #[serde(rename = "_mergeSize")]
    pub merge_size: Option<i64>,
    #[serde(rename = "_mergeProjectileKey")]
    pub merge_projectile_key: Option<String>,
    #[serde(rename = "_onlyAssignChargeCntToBaseAbility")]
    pub only_assign_base: Option<i64>,
    #[serde(default)]
    pub base_ability: Option<String>,
}

/// ChargeTimeListener on the group: `_chargedBuffs` while
/// cmp(charges, threshold) holds (`_condType` CompareType: 3 = Ge).
#[derive(Debug, Deserialize)]
pub struct Listener {
    #[serde(rename = "_condType")]
    pub cond: Option<i64>,
    #[serde(rename = "_chargeTimeBlackboardKey")]
    pub bb_key: Option<String>,
    #[serde(rename = "_chargeTimeThreshold")]
    pub threshold: Option<i64>,
    #[serde(default)]
    pub buffs: Vec<Option<String>>,
}

#[derive(Debug, Deserialize)]
pub struct Group {
    #[serde(rename = "_maxChargeTimes")]
    pub max_charge_times: Option<i64>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub listeners: Vec<Listener>,
}

#[derive(Debug, Deserialize)]
pub struct SelectConfig {
    pub ability: Option<String>,
    pub trigger_class: Option<String>,
    pub trigger: BTreeMap<String, serde_json::Value>,
    pub use_input_target: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct SelectGroup {
    pub sequential: Option<i64>,
    pub configs: Vec<SelectConfig>,
}

/// veen's AbilitySelectableGroup: (merged-ball slot path, base slot path,
/// charge threshold source) when the group is exactly
/// [SelectorTriggerWithCertainCondition on one owner buff, SelectorOrAlwaysTrigger]
/// over two hosted MultiChargeRangedAttack slots sharing one charge ability,
/// and the buff is a Ge ChargeTimeListener of their chargeable group.
/// _DoCastInternal fb8e10 (`_selectAbilitySequentially` 0) tries the configs
/// in order and casts the first whose TryCastToTarget fcfcf0 succeeds; the
/// first one's Search a94e10 (`_checkContainBuffs`, `_isAnd`) needs the owner
/// buff, which ChargeTimeListener._DealBuffs 100b710 holds exactly while
/// charges >= the threshold (_CheckCondition 100b400). Returns the threshold
/// listener's (blackboard key, authored threshold).
pub fn merge_select(char_id: &str, group_path: &str) -> Option<(&'static str, &'static str, &'static Listener)> {
    let g = file().select_groups.get(char_id)?.get(group_path)?;
    let [first, second] = g.configs.as_slice() else { return None };
    if g.sequential != Some(0) || first.use_input_target != Some(0) || second.use_input_target != Some(0) { return None; }
    if second.trigger_class.as_deref() != Some("SelectorOrAlwaysTrigger") || first.trigger_class.as_deref() != Some("SelectorTriggerWithCertainCondition") { return None; }
    let t = &first.trigger;
    let int = |k: &str| t.get(k).and_then(|v| v.as_i64());
    let keys: Vec<&str> = t.get("_buffKeys").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str()).collect()).unwrap_or_default();
    if int("_checkContainBuffs") != Some(1) || int("_isAnd") != Some(1) || int("_excludeBuffs") != Some(0) || int("_checkHasSp") != Some(0) || int("_checkNotAbnormalFlags") != Some(0) { return None; }
    let [buff] = keys.as_slice() else { return None };
    let path = |c: &'static SelectConfig| c.ability.as_deref()?.strip_suffix("#MultiChargeRangedAttack");
    let (a, b) = (path(first)?, path(second)?);
    let (sa, sb) = (slot(char_id, a)?, slot(char_id, b)?);
    let same = |x: &Slot, y: &Slot| x.group.as_ref().and_then(|g| g.path.as_deref()) == y.group.as_ref().and_then(|g| g.path.as_deref());
    if !(sa.hosted() && sb.hosted() && same(sa, sb)) || sa.charge_ability != sb.charge_ability { return None; }
    let l = sb.group.as_ref()?.listeners.iter().find(|l| l.buffs.iter().any(|k| k.as_deref() == Some(*buff)))?;
    (l.cond == Some(3)).then_some((a, b, l))
}

#[derive(Debug, Deserialize)]
pub struct Slot {
    #[serde(rename = "_useChargeableGroup")]
    pub use_group: Option<i64>,
    #[serde(rename = "_chargeAnimKey")]
    pub charge_anim_key: Option<String>,
    #[serde(rename = "_chargeDownAnimKey")]
    pub charge_down_anim_key: Option<String>,
    #[serde(rename = "_chargeUpAnimKey")]
    pub charge_up_anim_key: Option<String>,
    #[serde(rename = "_projectileKey")]
    pub projectile_key: Option<String>,
    #[serde(rename = "_atkScale")]
    pub atk_scale: Option<f64>,
    pub charge: Option<ChargeAbility>,
    pub group: Option<Group>,
    pub charge_ability: Option<String>,
}

impl Slot {
    /// The form this module hosts (module doc).
    pub fn hosted(&self) -> bool {
        let Some(c) = self.charge.as_ref() else { return false };
        let class = match c.class.as_str() {
            "ChargeRangedAttack" => true,
            "ExChargeRangedAttack" => c.max_ex_charge_times.unwrap_or(0) == 0 && c.force_ex_charge.unwrap_or(0) == 0,
            // MergeableChargeRangeAttack (veen): CastToTarget f50a80 and
            // OnCastOnTarget f51560 differ only with
            // `_onlyAssignChargeCntToBaseAbility`; CreateProjectile f50cd0 is
            // the merged release (systems::mystic_charge).
            "MergeableChargeRangeAttack" => c.only_assign_base == Some(0) && c.base_ability.is_none()
                && c.merge_projectile_key.as_deref().is_some_and(|k| !k.is_empty()),
            _ => false,
        };
        let form = match self.use_group { Some(1) => self.group.is_some(), Some(0) => true, _ => false };
        class && form
            && self.charge_anim_key.as_deref().is_some_and(|k| !k.is_empty())
            && self.charge_down_anim_key.as_deref().unwrap_or("").is_empty()
            && self.charge_up_anim_key.as_deref().unwrap_or("").is_empty()
            && c.wait_event == Some(1)
            && c.pre_delay.unwrap_or(0.0) == 0.0
            && c.use_mount_group.unwrap_or(0) == 0
            && c.extra_projectile_keys.is_empty()
            // MergeAtkScale f44b70 at OnAttached: the charge projectiles carry
            // the slot's attack scale; both are 1 in the hosted data.
            && c.atk_scale == Some(1.0) && self.atk_scale == Some(1.0)
            && c.projectile_key.as_deref().is_some_and(|k| !k.is_empty())
            && !c.special_points.is_empty()
            && c.special_points.iter().all(Option::is_some)
    }
}

#[derive(Deserialize)]
struct File {
    schema: String,
    units: BTreeMap<String, BTreeMap<String, Slot>>,
    #[serde(default)]
    select_groups: BTreeMap<String, BTreeMap<String, SelectGroup>>,
}

fn file() -> &'static File {
    static F: OnceLock<File> = OnceLock::new();
    F.get_or_init(|| {
        let f: File = serde_json::from_str(crate::rule_data_str!("mystic_charge.json")).expect("data/mystic_charge.json");
        assert_eq!(f.schema, "ak_game.mystic-charge.v1");
        f
    })
}

/// The MultiChargeRangedAttack at `path` of operator `char_id`.
pub fn slot(char_id: &str, path: &str) -> Option<&'static Slot> {
    file().units.get(char_id)?.get(path)
}

/// An active talent that feeds the charge abilities (module doc [STUB]):
/// stored energy damage (talent_small_a EnergyDamage: iris, ebnhlz) or ex
/// charges "times_2" (talent_misc EliteEnergy / StoredSarkaz: ebnhlz,
/// delphn). Those operators keep their literal talent hosts.
pub fn talent_fed(t: &crate::data::OperatorTemplate) -> bool {
    t.small_a_talents.iter().any(|p| p.kind == crate::talent_small_a::Kind::EnergyDamage)
        || t.misc_talents.iter().any(|p| match p {
            crate::talent_misc::Plan::Map(m) => m.kind == crate::talent_misc::MapKind::StoredSarkaz,
            crate::talent_misc::Plan::Empty(e) => e.kind == crate::talent_misc::EmptyKind::EliteEnergy,
            _ => false,
        })
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    /// The hosted forms (module doc): group + ChargeRangedAttack, the direct
    /// ChargeRangedAttack and the inert ExChargeRangedAttack; Mergeable and
    /// the pre-delay skill-mode charge abilities are not.
    #[test]
    fn hosted_mystic_slots() {
        let mut got: Vec<String> = super::file().units.iter()
            .flat_map(|(c, s)| s.iter().filter(|(_, x)| x.hosted()).map(move |(p, _)| format!("{c}:{}", p.split("/Modes/").nth(1).unwrap_or(p))))
            .collect();
        got.sort();
        assert_eq!(got, [
            "char_297_hamoni:Default/Body/Attack", "char_297_hamoni:S2/Body/Attack",
            "char_338_iris:Default/Body/Attack", "char_338_iris:S1/Body/Attack_S",
            "char_4046_ebnhlz:Default/Body/Attack", "char_4046_ebnhlz:S1/Body/Attack",
            "char_4110_delphn:Default/Body/Attack", "char_4110_delphn:Default[Ex]/Body/Attack",
            "char_4110_delphn:S1/Body/Attack", "char_4110_delphn:S2/Body/Attack",
            "char_4226_veen:Default/Body/Attack/AttackBase", "char_4226_veen:Default/Body/Attack/AttackWithMergeBall",
            "char_4226_veen:S1/Body/Attack/AttackBase", "char_4226_veen:S1/Body/Attack/AttackWithMergeBall",
            "char_4226_veen:S2/Body/Attack/AttackBase", "char_4226_veen:S2/Body/Attack/AttackWithMergeBall",
            "char_469_indigo:Default/Body/Attack", "char_469_indigo:Default_T1/Body/Attack",
        ]);
    }
}
