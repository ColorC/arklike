//! CastSkill with a fixed-wait MultiRangedAttack and a stationary trace projectile.
//! The original component fields are joined by prefab path ID. Animation-event,
//! split-damage and alternative projectile branches have separate host contracts.

use crate::{
    component::{self, CBuff},
    damage_context::SourceAttackType,
    data::DamageType,
    fp::Fp,
    nodes::ProjSpec,
    prefab::{Comp, EnemyPrefab},
    selector_runtime::{self, SelectorSpec},
};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};

#[derive(Deserialize)]
struct SkillAsset {
    #[serde(rename = "cid", alias = "ability_path_id")]
    ability_path_id: i64,
    animation: String,
    animation_seconds: f32,
    max_animation_scale: f32,
    mount_point_type: u8,
}

#[derive(Deserialize)]
struct ProjectileAsset {
    class: String,
    random_delay_to_born: f32,
    random_delay_key: Option<String>,
}

#[derive(Deserialize)]
struct Assets {
    skills: BTreeMap<String, SkillAsset>,
    projectiles: BTreeMap<String, ProjectileAsset>,
}

fn assets() -> &'static Assets {
    static ASSETS: OnceLock<Assets> = OnceLock::new();
    ASSETS.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("operator_attack_cast_assets.json"))
            .expect("operator attack cast assets")
    })
}

#[derive(Clone, Debug)]
pub(crate) struct Plan {
    pub selector: SelectorSpec,
    pub projectile: Arc<ProjSpec>,
    pub random_birth_delay: f32,
    pub damage_type: DamageType,
    pub attack_type: SourceAttackType,
    pub atk_scale: Fp,
    pub cached_atk: bool,
    pub pre_delay: Fp,
    pub duration: Fp,
    pub trigger_delta: f32,
    pub spell_count: u32,
    pub owner_buff_once: bool,
    pub owner_buffs: Vec<CBuff>,
    pub target_buffs: Vec<CBuff>,
}

fn bind_buffs(
    comp: &Comp,
    key: &str,
    bb: &impl Fn(&str) -> Option<f64>,
) -> Result<Vec<CBuff>, String> {
    let mut buffs = Vec::new();
    for raw in comp.buffs.get(key).into_iter().flatten() {
        if let Some(buff) = component::bind_buff(raw, bb, false, true)? {
            buffs.push(buff);
        }
    }
    Ok(buffs)
}

pub(crate) fn compile(id: &str, level: &Value) -> Option<Result<Plan, String>> {
    let comps = crate::opcomp::data().cast_skills.get(id)?;
    let attack = comps.iter().find(|c| c.class == "MultiRangedAttack")?;
    if attack.opt_i64("_waitForAttackEvent") != 0 {
        return None;
    }
    Some(
        compile_attack(id, level, comps, attack)
            .map_err(|why| format!("{id} MultiRangedAttack: {why}")),
    )
}

fn compile_attack(id: &str, level: &Value, comps: &[Comp], attack: &Comp) -> Result<Plan, String> {
    let asset = assets()
        .skills
        .get(id)
        .ok_or("animation and mount asset missing")?;
    if attack.source_path_id != Some(asset.ability_path_id)
        || asset.animation.is_empty()
        || asset.mount_point_type != 2
        || !asset.animation_seconds.is_finite()
        || asset.animation_seconds <= 0.0
    {
        return Err("unsupported animation or mount input".into());
    }
    let cast = comps
        .iter()
        .find(|c| c.class == "CastSkill")
        .ok_or("CastSkill missing")?;
    if cast.opt_i64("_allowNoTarget") != 1
        || cast.opt_i64("_switchToState") != 1
        || cast.opt_i64("_playSkillBeginAnim") != 0
        || cast.opt_i64("_checkHasTargetBeforeDoCast") != 0
        || cast.opt_i64("_useTriggerInManualMode") != 0
        || cast.opts.contains_key("_trigger")
        || cast.opt_i64("_shouldCastLikeAttack") != 0
        || cast.opt_i64("_useEscapeTime") != 0
        || cast.opt_i64("_recoverSpIfNoTarget") != 0
        || cast.opt_i64("_resetAbilityCooldownWhenCastEnd") != 0
    {
        return Err("CastSkill trigger or state branch unsupported".into());
    }
    if attack.opt_i64("_timeMode") != 1
        || attack.opt_i64("_selectTargetSource") != 1
        || attack.opt_i64("_selectTargetTiming") != 1
        || attack.opt_i64("_allowNoTarget") != 1
    {
        return Err("time or target selection branch unsupported".into());
    }
    for field in [
        "_interuptIfTargetDead",
        "_waitAttackEventForAllAttacks",
        "_splitDamage",
        "_affectedBySlowDown",
        "_alwaysIncludeTarget",
        "_faceToTarget",
        "_faceToDefault",
        "_faceToFront",
        "_faceToFirstCastTarget",
        "_forceFaceToDirection",
        "_castToFirstRoundTargetLocationsAtProjectileBirth",
        "_limitToOneTargetAfterFirstRound",
        "_waitForProjectileInvalid",
        "_projectileDestination",
        "_transferSource",
        "_enableMountPointGroup",
        "_useMultiAdditionalProjectiles",
        "_onlyFeedActionsToFirstOne",
        "_onlyFeedActiveBuffToFirstOne",
        "_onlyFeedActiveBuffToLastOne",
        "_refreshTimesOnCastStart",
        "_elementDamageType",
        "_extraDamageType",
        "_useDynamicAttackType",
    ] {
        if attack.opt_i64(field) != 0 {
            return Err(format!("{field} branch unsupported"));
        }
    }
    for field in [
        "_additionalProjectile",
        "_additionalProjectiles",
        "_extraProjectileKeys",
        "_hookTheLastProjectile",
    ] {
        if attack.opts.contains_key(field) {
            return Err(format!("{field} branch unsupported"));
        }
    }

    let board = crate::skill::blackboard(&level["blackboard"]);
    let bb = |key: &str| board.get(&key.to_ascii_lowercase()).copied();
    let selector = selector_runtime::compile_selector(
        &EnemyPrefab {
            comps: comps.to_vec(),
            ..Default::default()
        },
        attack,
        &bb,
    )?;
    let target_buffs = bind_buffs(attack, "_activeBuffs", &bb)?;
    let (owner_buff_once, owner_buffs) =
        if let Some(owner) = comps.iter().find(|c| c.class == "BuffToOwner") {
            if owner.opt_i64("_runActionOnEvent") != 4 || owner.opt_i64("_extraCondition") != 0 {
                return Err("BuffToOwner event or condition unsupported".into());
            }
            (
                owner.opt_i64("_onlyRunOnce") != 0,
                bind_buffs(owner, "_buffs", &bb)?,
            )
        } else {
            (false, Vec::new())
        };
    let key = attack.opt_str("_projectileKey");
    let birth = assets()
        .projectiles
        .get(key)
        .ok_or("projectile birth input missing")?;
    if birth.class != "SimpleProjectile" || crate::projectile_motion::stationary_life(key).is_none()
    {
        return Err("stationary trace projectile contract unsupported".into());
    }
    let random_birth_delay = birth
        .random_delay_key
        .as_deref()
        .and_then(bb)
        .map_or(birth.random_delay_to_born, |v| v as f32)
        .max(0.0);
    let projectile = Arc::new(ProjSpec {
        key: key.into(),
        speed: Fp::ZERO,
        area: None,
        actions: Vec::new(),
        reached_actions: Vec::new(),
        hits: None,
    });
    let damage_type = match attack.opt_i64("_damageType") {
        1 => DamageType::Physical,
        2 => DamageType::Magical,
        3 => DamageType::True,
        _ => return Err("damage type unsupported".into()),
    };
    let attack_type = SourceAttackType::parse(&Value::from(attack.opt_i64("_attackType")))?;
    let nominal_scale = attack
        .opts
        .get("_atkScale")
        .and_then(Value::as_f64)
        .ok_or("attack scale missing")?;
    let atk_scale = Fp::from_data(bb(attack.opt_str("_atkScaleKey")).unwrap_or(nominal_scale));

    // DoAttach f90640 populates _cooldown from GetAnimationTime (mode 1).
    // UpdatePlaybackSpeed f91530 converts cooldown to FP, divides by the clip
    // length in Single and clamps the scale before producing both wait times.
    let clip = asset.animation_seconds;
    let cooldown = Fp::from_f32(clip);
    let mut scale = (cooldown.as_f32() / clip).max(0.1);
    if asset.max_animation_scale >= 0.0 {
        scale = scale.min(asset.max_animation_scale);
    }
    let duration = Fp::from_f32(clip * scale);
    let pre = attack
        .opts
        .get("_preDelay")
        .and_then(Value::as_f64)
        .ok_or("pre-delay missing")? as f32;
    let delta = attack
        .opts
        .get("_triggerDelta")
        .and_then(Value::as_f64)
        .ok_or("trigger delta missing")? as f32;
    let spell_count = u32::try_from(attack.opt_i64("_additionalTimes"))
        .map_err(|_| "additional spell count invalid")?
        .checked_add(1)
        .ok_or("spell count overflow")?;
    Ok(Plan {
        selector,
        projectile,
        random_birth_delay,
        damage_type,
        attack_type,
        atk_scale,
        cached_atk: attack.opt_i64("_useCachedAtkOnly") != 0,
        pre_delay: Fp::from_f32(pre * scale).min(duration),
        duration,
        trigger_delta: delta * scale,
        spell_count,
        owner_buff_once,
        owner_buffs,
        target_buffs,
    })
}
