//! ActiveBuffAbility routes that switch one or more authored attack modes.
use crate::{
    component::{bind_buff, CBuff},
    opskill::SkillPlan,
    prefab::{self, Comp, EnemyPrefab, TemplateInfo},
    replacement::TargetSpec,
};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};

#[derive(Deserialize)]
struct Skill {
    character: String,
    components: Vec<Value>,
    modes: BTreeMap<u8, Vec<Value>>,
    #[serde(default)]
    projectiles: BTreeMap<String, Vec<Value>>,
}

#[derive(Deserialize)]
struct Assets {
    skills: BTreeMap<String, Skill>,
    templates: BTreeMap<String, Value>,
}

fn assets() -> &'static Assets {
    static DATA: OnceLock<Assets> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("operator_mode_buff_skills.json"))
            .expect("directional ActiveBuffAbility inputs")
    })
}

pub(crate) fn template_info(key: &str) -> Option<&'static TemplateInfo> {
    static TEMPLATES: OnceLock<BTreeMap<String, TemplateInfo>> = OnceLock::new();
    TEMPLATES
        .get_or_init(|| {
            assets()
                .templates
                .iter()
                .map(|(key, body)| {
                    let mut kinds = Vec::new();
                    prefab::node_kinds(body, &mut kinds);
                    (
                        key.clone(),
                        TemplateInfo {
                            on_event_priority: body.get("onEventPriority").cloned(),
                            kinds,
                            body: Some(body.clone()),
                        },
                    )
                })
                .collect()
        })
        .get(key)
}

fn component<'a>(comps: &'a [Value], class: &str) -> Result<&'a Value, String> {
    let mut found = comps.iter().filter(|c| c["class"] == class);
    let comp = found.next().ok_or_else(|| format!("missing {class}"))?;
    if found.next().is_some() {
        return Err(format!("ambiguous {class}"));
    }
    Ok(comp)
}

fn buffs(
    component: &Value,
    key: &str,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Vec<CBuff>, String> {
    let rows = component["fields"][key]
        .as_array()
        .ok_or_else(|| format!("missing {key}"))?;
    let mut result = Vec::new();
    for raw in rows {
        if let Some(buff) = bind_buff(&prefab::buff_of(raw), bb, false, true)? {
            result.push(buff);
        }
    }
    Ok(result)
}

pub(crate) fn compile(
    id: &str,
    char_id: Option<&str>,
    level: &Value,
) -> Option<Result<SkillPlan, String>> {
    let source = assets().skills.get(id)?;
    Some(compile_source(source, char_id, level).map_err(|e| format!("{id}: {e}")))
}

fn mode_indices(row: &Value) -> Result<Vec<u8>, String> {
    row.as_array()
        .ok_or("mode-index list missing")?
        .iter()
        .map(|item| {
            item.as_u64()
                .and_then(|n| u8::try_from(n).ok())
                .ok_or("invalid mode index".into())
        })
        .collect()
}

fn compile_source(
    source: &Skill,
    char_id: Option<&str>,
    level: &Value,
) -> Result<SkillPlan, String> {
    if char_id.is_some_and(|id| id != source.character) {
        return Err("authored skill owner differs".into());
    }
    if source.components.iter().any(|c| c["class"] == "AttachOrDetachSkill") {
        return compile_duration_attachment(source, level);
    }
    if !source.projectiles.is_empty() {
        return compile_ranged_duration(source, level);
    }
    let cast = component(&source.components, "CastSkill")?;
    let primary = component(&source.components, "ActiveBuffAbility")?;
    let single_mode = source.components.len() == 2;
    let (start, end, indices) = if single_mode {
        let index = single_duration_mode(source, cast, primary, level)?;
        (None, None, vec![index])
    } else {
        let start = component(&source.components, "BuffDuringSkill")?;
        let end = component(&source.components, "BuffAfterSkill")?;
        if source.components.len() != 4 || primary["fields"]["_waitForCasting"] != 0 {
            return Err("unsupported ActiveBuffAbility cast layout".into());
        }
        let cast_fields = &cast["fields"];
        let indices = mode_indices(&cast_fields["_extraAttackBlackboardModeIndices"])?;
        if indices.is_empty()
            || cast_fields["_rangeIdUsageType"] != 7
            || indices != mode_indices(&cast_fields["_extraRangeIdModeIndices"])?
            || !indices.iter().copied().eq(source.modes.keys().copied())
        {
            return Err("routed attack blackboards and range modes differ".into());
        }
        (Some(start), Some(end), indices)
    };
    let board = crate::skill::blackboard(&level["blackboard"]);
    let duration = level["duration"]
        .as_f64()
        .filter(|n| n.is_finite() && *n > 0.0)
        .ok_or("finite skill duration missing")?;
    if single_mode
        && (board.len() != 3
            || !board.get("atk").is_some_and(|v| v.is_finite())
            || !board.get("def").is_some_and(|v| v.is_finite())
            || !board.get("attack@max_target").is_some_and(|v| {
                v.is_finite() && *v >= 1.0 && *v <= i32::MAX as f64 && v.fract() == 0.0
                    && (*v as f32) as f64 == *v
            }))
    {
        return Err("unsupported duration mode level blackboard".into());
    }
    let bb = |key: &str| {
        board
            .get(&key.to_ascii_lowercase())
            .copied()
            .or_else(|| key.eq_ignore_ascii_case("duration").then_some(duration))
    };
    let attack_bb = |key: &str| {
        board
            .get(&format!("attack@{}", key.to_ascii_lowercase()))
            .copied()
    };
    let mut mode_targets = BTreeMap::new();
    let mut first_hit_buffs = None;
    for (index, originals) in &source.modes {
        let mode = crate::character_attack_flow::mode(&source.character, Some(*index as usize))?;
        let slot = mode.slot("_attack")?.ok_or("mode attack missing")?;
        let original = component(originals, "MeleeAttack")?;
        let range = component(originals, "AutoLoadBoxRange")?;
        if slot.class != "MeleeAttack"
            || original["go_path"] != slot.path
            || originals.len() != 3
            || range["fields"]["_extendable"] != 0
            || range["fields"]["_useBlackboardRangeId"] != 0
            || original["fields"]["_selectTargetSource"] != 1
            || original["fields"]["_selectTargetTiming"] != 0
        {
            return Err("unsupported directional MeleeAttack slot".into());
        }
        if single_mode {
            check_single_duration_attack(&source.character, mode, originals, original, range)?;
        }
        let fields = &original["fields"];
        let hit_buffs = &fields["_activeBuffs"];
        if first_hit_buffs.is_some_and(|b| b != hit_buffs) {
            return Err("directional attack Buff lists differ".into());
        }
        first_hit_buffs = Some(hit_buffs);
        let comps = originals.iter().map(prefab::comp_of).collect();
        let ability: Comp = prefab::comp_of(original);
        let selector = crate::selector_runtime::compile_selector(
            &EnemyPrefab {
                comps,
                ..Default::default()
            },
            &ability,
            &attack_bb,
        )?;
        if single_mode
            && (Some(selector.max) != attack_bb("max_target").map(|v| v as usize)
                || !matches!(&selector.range, crate::component::CRange::OwnerRange))
        {
            return Err("duration mode selector must use the owner range and level target limit".into());
        }
        mode_targets.insert(
            *index,
            TargetSpec {
                source: 1,
                selector: Some(Arc::new(selector)),
                always_include: fields["_alwaysIncludeTarget"] == 1,
                allow_no_target: fields["_allowNoTarget"] == 1,
            },
        );
    }
    let first = indices[0];
    let mode_name = crate::character_attack_flow::mode(&source.character, Some(first as usize))?
        .name
        .clone();
    let first_attack = component(&source.modes[&first], "MeleeAttack")?;
    let owner_buffs = buffs(primary, "_buffs", &bb)?;
    if single_mode {
        check_single_duration_buff(primary, &owner_buffs, first, duration)?;
    }
    let mut plan = SkillPlan {
        mode: Some((first, mode_name)),
        mode_buff_targets: mode_targets,
        buffs: owner_buffs,
        skill_start: start.map(|row| buffs(row, "_buffs", &bb)).transpose()?.unwrap_or_default(),
        // BuffAfterSkill.OnSkillEnd uses the existing skill-end callback.
        after: end.map(|row| buffs(row, "_buffs", &bb)).transpose()?.unwrap_or_default(),
        hit_buffs: buffs(first_attack, "_activeBuffs", &attack_bb)?,
        trigger_limit: crate::opskill::cast_trigger_limit(&prefab::comp_of(cast), level)?,
        ..Default::default()
    };
    let path = cast["go_path"].as_str().ok_or("CastSkill path missing")?;
    crate::opskill::bind_cast_fields(&mut plan, path)?;
    if single_mode
        && (!plan.switch_state || plan.begin_anim || plan.wait_casting
            || !plan.begin_key.is_empty() || !plan.begin_key_down.is_empty()
            || plan.recover_sp_when_affecting != Some(false)
            || !crate::opskill::active_buff_fixed_yields_asset(path)?
            || crate::opskill::active_buff_cast_asset(path)?.is_none())
    {
        return Err("duration CastSkill lifecycle differs from the authored root".into());
    }
    if plan.recover_sp_when_affecting.is_none() {
        return Err("BasicSkill SP recovery field missing".into());
    }
    Ok(plan)
}

/// A finite owner Buff switches the sole attack-blackboard and range route.
fn single_duration_mode(
    source: &Skill,
    cast: &Value,
    primary: &Value,
    level: &Value,
) -> Result<u8, String> {
    let (&index, _) = source.modes.first_key_value().ok_or("duration mode missing")?;
    let fields = &cast["fields"];
    if source.modes.len() != 1
        || index == 0
        || fields["_attackBlackboardModeIndex"] != index
        || fields["_rangeIdModeIndex"] != index
        || !cast["go_path"].as_str().is_some_and(|path| !path.is_empty())
        || cast["go_path"] != primary["go_path"]
        || !mode_indices(&fields["_extraAttackBlackboardModeIndices"])?.is_empty()
        || !mode_indices(&fields["_extraRangeIdModeIndices"])?.is_empty()
    {
        return Err("duration cast must route its attack blackboard and range to one mode".into());
    }
    check_integer_fields(fields, "CastSkill", &[
        ("m_Enabled", 1), ("_switchToState", 1), ("_playSkillBeginAnim", 0),
        ("_forceAnimFaceToDefault", 0), ("_useFaceVector", 0), ("_useEscapeTime", 0),
        ("_stopAffectOnInterrupt", 0), ("_earlySkillFinishAtAttackFinished", 0),
        ("_allowSpRecoveryWhenAffecting", 0), ("_canCastWithNoSp", 0),
        ("_canUseInAbnormalState", 0), ("_defaultModeIndex", -1),
        ("_writeDurationToAttackBlackboard", 0), ("_rangeIdUsageType", 7),
        ("_attachSignalIds", 0), ("_checkHasTargetBeforeDoCast", 0),
        ("_shouldCastLikeAttack", 0), ("_useTriggerInManualMode", 0),
        ("_allowNoTarget", 1), ("_recoverSpIfNoTarget", 0),
        ("_resetAbilityCooldownWhenCastEnd", 0),
    ])?;
    if fields["_beginAnim"] != ""
        || fields["_beginAnimDown"] != ""
        || ["_extraAbilities", "_beginEffect"].iter().any(|&key| {
            !fields[key].as_array().is_some_and(Vec::is_empty)
        })
        || ["_trigger", "_availableValidator", "_beginAnimValidator"]
            .iter().any(|&key| fields.get(key) != Some(&Value::Null))
        || level["skillType"] != 1
        || level["durationType"] != 0
        || !level["rangeId"].as_str().is_some_and(|id| !id.is_empty())
    {
        return Err("unsupported duration cast animation, trigger, or range".into());
    }
    let active = &primary["fields"];
    check_integer_fields(active, "ActiveBuffAbility", &[
        ("m_Enabled", 1), ("_waitForCasting", 0), ("_checkBuffEarlyFinish", 0),
        ("_updateLifetimeWhenSpellStart", 0), ("_enableUpdateCooldown", 0),
        ("_interruptAbilityOnDetach", 0), ("_ignoreIfOwnerDead", 0),
        ("_forceAsDmgOrHealAbility", 0), ("_interuptIfTargetDead", 0),
    ])?;
    if active["_preDelay"].as_f64() != Some(0.0)
        || active["_escapeTime"].as_f64() != Some(0.0)
        || active.get("_selector") != Some(&Value::Null)
        || !active["_passiveBuffs"].as_array().is_some_and(Vec::is_empty)
    {
        return Err("unsupported duration ActiveBuffAbility waits or target behavior".into());
    }
    Ok(index)
}

fn check_single_duration_attack(
    character: &str,
    mode: &crate::character_attack_flow::Mode,
    originals: &[Value],
    attack: &Value,
    range: &Value,
) -> Result<(), String> {
    let selector = component(originals, "BlockedOrAdvancedSelector")?;
    let path = selector["go_path"].as_str().ok_or("duration selector path missing")?;
    let fields = &attack["fields"];
    check_integer_fields(fields, "MeleeAttack", &[
        ("m_Enabled", 1), ("_waitForAttackEvent", 1), ("_damageType", 1),
        ("_extraDamageType", 0), ("_useDynamicAttackType", 0),
        ("_timeMode", 0), ("_alwaysIncludeTarget", 1), ("_allowNoTarget", 0),
    ])?;
    check_integer_fields(&selector["fields"], "BlockedOrAdvancedSelector", &[
        ("m_Enabled", 1), ("_limitTargetNum", 1), ("_limitedMaxTargetNumToBlockedCnt", 0),
    ])?;
    if mode.slot("_combat")?.is_some()
        || range["go_path"] != path
        || range["fields"]["m_Enabled"] != 1
        || fields["_selector"]["$ref"] != format!("{path}#BlockedOrAdvancedSelector")
        || selector["fields"]["_maxTargetKey"] != "max_target"
        || selector["fields"]["_maxTargetExtraKey"] != ""
        || !fields["_activeBuffs"].as_array().is_some_and(Vec::is_empty)
        || fields["_atkScale"].as_f64() != Some(1.0)
        || fields["_atkScaleKey"] != "atk_scale"
    {
        return Err("unsupported duration mode selector, attack scale, or hit Buffs".into());
    }
    let timing = crate::attack_timing::lookup(character, &mode.name, "Attack")
        .ok_or("duration mode attack timing missing")?;
    if timing.class != "MeleeAttack"
        || fields["_animKey"].as_str() != Some(timing.anim_key.as_str())
        || fields["_preDelay"].as_f64() != Some(timing.pre_delay)
        || fields["_escapeTime"].as_f64() != Some(timing.escape_time)
        || fields["_maxAnimScale"].as_f64() != Some(timing.max_anim_scale)
        || !timing.wait_event
        || timing.time_mode != 0
        || timing.select_timing != 0
        || !matches!((timing.event, timing.clip), (Some(event), Some(clip))
            if event.is_finite() && clip.is_finite() && event > 0.0 && event <= clip)
        || timing.refused.is_some() || timing.group.is_some()
        || timing.three.is_some() || timing.nopre.is_some()
        || !timing.spells.is_empty() || timing.back_spells.is_some() || timing.split != 0
    {
        return Err("duration mode needs a single authored MeleeAttack event".into());
    }
    Ok(())
}

fn check_single_duration_buff(
    primary: &Value,
    bound: &[CBuff],
    index: u8,
    duration: f64,
) -> Result<(), String> {
    use crate::nodes::{Ev, Op, Role};

    let raw = primary["fields"]["_buffs"].as_array().ok_or("duration owner Buff missing")?;
    let [raw] = raw.as_slice() else {
        return Err("duration ability must author one owner Buff".into());
    };
    let [buff] = bound else {
        return Err("duration ability must bind one owner Buff".into());
    };
    let graph = buff.graph.as_ref().ok_or("duration mode Buff graph missing")?;
    if raw["lifeTimeType"] != 1
        || raw["durationKey"] != ""
        || buff.life != Some(crate::fp::Fp::from_data(duration))
        || graph.events.len() != 2
        || !matches!(graph.ops(Ev::BuffStart), Some([Op::SwitchMode {
            at: Role::Target, mode, restart: false,
        }]) if *mode == index)
        || !matches!(graph.ops(Ev::BuffFinish), Some([Op::SwitchMode {
            at: Role::Target, mode: 0, restart: false,
        }]))
    {
        return Err("duration owner Buff must switch its mode and restore Default on finish".into());
    }
    let modifiers = raw["attributes"]["attributeModifiers"].as_array()
        .ok_or("duration Buff attribute modifiers missing")?;
    if modifiers.len() != 2 || ![(1, 1), (2, 3)].into_iter().all(|(attribute, formula)| {
        modifiers.iter().any(|modifier| {
            modifier["attributeType"] == attribute && modifier["formulaItem"] == formula
                && modifier["loadFromBlackboard"] == 1
                && modifier["fetchBaseValueFromSourceEntity"] == 0
        })
    }) {
        return Err("duration Buff must load its attack multiplier and defense final scaler".into());
    }
    Ok(())
}

/// A casting ActiveBuffAbility switches into a timed ranged attack whose
/// event-zero projectile uses its authored replacement ActionArray.
fn compile_ranged_duration(source: &Skill, level: &Value) -> Result<SkillPlan, String> {
    use crate::{fp::Fp, nodes::{Ev, Op, ProjSpec, Role}};

    let cast = component(&source.components, "CastSkill")?;
    let active = component(&source.components, "ActiveBuffAbility")?;
    let path = cast["go_path"].as_str().ok_or("duration ranged cast path missing")?;
    let fields = &cast["fields"];
    let (&index, comps) = source.modes.first_key_value().ok_or("duration ranged mode missing")?;
    if source.modes.len() != 1 || index == 0 || active["go_path"] != path
        || fields["_attackBlackboardModeIndex"] != index || fields["_rangeIdModeIndex"] != index
        || !mode_indices(&fields["_extraAttackBlackboardModeIndices"])?.is_empty()
        || !mode_indices(&fields["_extraRangeIdModeIndices"])?.is_empty()
    {
        return Err("duration ranged cast must route one mode's blackboard and range".into());
    }
    check_integer_fields(fields, "CastSkill", &[
        ("_switchToState", 1), ("_playSkillBeginAnim", 1), ("_rangeIdUsageType", 7),
        ("_allowSpRecoveryWhenAffecting", 0), ("_useEscapeTime", 0), ("_stopAffectOnInterrupt", 0),
    ])?;
    let carrier = &active["fields"];
    check_integer_fields(carrier, "ActiveBuffAbility", &[
        ("_waitForCasting", 1), ("_waitForAttackEvent", 0), ("_checkBuffEarlyFinish", 0),
        ("_updateLifetimeWhenSpellStart", 0), ("_interuptIfTargetDead", 0),
    ])?;
    if carrier["_preDelay"].as_f64() != Some(0.0)
        || carrier["_escapeTime"].as_f64() != Some(0.0)
        || carrier["_selector"] != Value::Null
        || !carrier["_passiveBuffs"].as_array().is_some_and(Vec::is_empty)
        || !fields["_extraAbilities"].as_array().is_some_and(Vec::is_empty)
        || level["durationType"] != 0
        || !level["rangeId"].as_str().is_some_and(|id| !id.is_empty())
    {
        return Err("unsupported duration ranged cast or owner Buff lifecycle".into());
    }
    let duration = level["duration"].as_f64().filter(|value| value.is_finite() && *value > 0.0)
        .ok_or("duration ranged cast needs a finite skill duration")?;
    let board = crate::skill::blackboard(&level["blackboard"]);
    let bb = |key: &str| board.get(&key.to_ascii_lowercase()).copied()
        .filter(|value| value.is_finite())
        .or_else(|| key.eq_ignore_ascii_case("duration").then_some(duration));
    let attack_bb = |key: &str| bb(&format!("attack@{key}"));
    let owner_buffs = buffs(active, "_buffs", &bb)?;
    let [switch, effect] = owner_buffs.as_slice() else {
        return Err("duration ranged ability must bind a mode Buff and a range effect".into());
    };
    let graph = switch.graph.as_ref().ok_or("duration ranged mode Buff graph missing")?;
    let life = Some(Fp::from_data(duration));
    if switch.life != life || effect.life != life || effect.template != "empty"
        || !effect.mods.is_empty() || graph.events.len() != 2
        || !matches!(graph.ops(Ev::BuffStart), Some([Op::SwitchMode {
            at: Role::Target, mode, restart: true,
        }]) if *mode == index)
        || !matches!(graph.ops(Ev::BuffFinish), Some([Op::SwitchMode {
            at: Role::Target, mode: 0, restart: true,
        }]))
    {
        return Err("duration ranged owner Buffs need their authored restart and duration".into());
    }

    let mode = crate::character_attack_flow::mode(&source.character, Some(index as usize))?;
    let slot = mode.slot("_attack")?.ok_or("duration ranged attack missing")?;
    let raw = component(comps, crate::extra_projectile_inputs::CLASS)?;
    let range = component(comps, "AutoLoadBoxRange")?;
    let selector = component(comps, "AdvancedSelector")?;
    let fields = &raw["fields"];
    if slot.class != crate::extra_projectile_inputs::CLASS || raw["go_path"] != slot.path
        || mode.slot("_combat")?.is_some() || comps.len() != 3 || range["go_path"] != selector["go_path"]
        || fields["_damageType"] != 2 || fields["_projectileDestination"] != 0
        || fields["_timeMode"] != 0 || fields["_selectTargetSource"] != 1
        || fields["_selectTargetTiming"] != 0 || fields["_waitForAttackEvent"] != 1
        || !fields["_activeBuffs"].as_array().is_some_and(Vec::is_empty)
    {
        return Err("unsupported duration ranged attack or selector topology".into());
    }
    let timing = crate::attack_timing::lookup(&source.character, &mode.name, "Attack")
        .ok_or("duration ranged clip input missing")?;
    if timing.refused.is_some() || fields["_animKey"].as_str() != Some(timing.anim_key.as_str())
        || timing.event.is_none() || timing.group.is_some() || !timing.spells.is_empty()
    {
        return Err("duration ranged attack needs one authored clip event".into());
    }
    let selector = crate::selector_runtime::compile_selector(
        &EnemyPrefab { comps: comps.iter().map(prefab::comp_of).collect(), ..Default::default() },
        &prefab::comp_of(raw),
        &attack_bb,
    )?;
    let input = crate::extra_projectile_inputs::load(&slot.path)?;
    if input.input.action_event != 0 || !input.input.overwrite_ability_actions {
        return Err("duration ranged projectile must replace its hit ActionArray".into());
    }
    let action_data = input.input.select_event(0)?.extra_array
        .ok_or("duration ranged projectile ActionArray missing")?;
    let action_json: Value = serde_json::from_str(action_data["SerializedState"].as_str()
        .ok_or("duration ranged ActionArray state missing")?).map_err(|error| error.to_string())?;
    let actions = crate::nodes::compile_projectile_actions(&action_json, &attack_bb, &|_| None)?;
    if actions.is_empty() {
        return Err("duration ranged projectile needs its authored hit actions".into());
    }

    let key = fields["_projectileKey"].as_str().ok_or("duration ranged projectile key missing")?;
    let projectile = source.projectiles.get(key).ok_or("duration ranged projectile missing")?;
    let delivery = &component(projectile, "SimpleProjectile")?["fields"];
    let movement = &component(projectile, "AdvancedMovement")?["fields"];
    let speed = movement["_speed"].as_f64().filter(|value| value.is_finite() && *value > 0.0)
        .ok_or("duration ranged flight speed missing")?;
    if delivery["_alwaysHitTraceTargetInTheEnd"] != 1 || delivery["_maxHitNum"] != 1
        || delivery["_getMaxHitNumFromBB"] != 0 || movement["_speedKey"] != ""
        || movement["_delayToStart"].as_f64() != Some(0.0) || movement["_useDynamicSpeed"] != 0
    {
        return Err("duration ranged projectile needs the authored fixed-speed trace delivery".into());
    }
    let projectile = Arc::new(ProjSpec { key: key.to_owned(), speed: Fp::from_data(speed),
        area: None, actions, reached_actions: Vec::new(), hits: None });
    let targets = TargetSpec { source: 1, selector: Some(Arc::new(selector)),
        always_include: fields["_alwaysIncludeTarget"] == 1, allow_no_target: fields["_allowNoTarget"] == 1 };
    let mut plan = SkillPlan {
        mode: Some((index, mode.name.clone())), restart: true,
        mode_buff_targets: BTreeMap::from([(index, targets)]),
        mode_buff_projectile: Some(projectile),
        buffs: owner_buffs,
        trigger_limit: crate::opskill::cast_trigger_limit(&prefab::comp_of(cast), level)?,
        ..Default::default()
    };
    crate::opskill::bind_cast_fields(&mut plan, path)?;
    if !plan.wait_casting || !plan.switch_state || !plan.begin_anim
        || plan.recover_sp_when_affecting != Some(false)
        || !crate::opskill::active_buff_fixed_yields_asset(path)?
        || crate::opskill::active_buff_cast_asset(path)?.is_none()
    {
        return Err("duration ranged fixed cast lifecycle input differs".into());
    }
    Ok(plan)
}

/// AttachOrDetachSkill with one passive ability and one authored mode attack.
fn compile_duration_attachment(source: &Skill, level: &Value) -> Result<SkillPlan, String> {
    let cast = component(&source.components, "AttachOrDetachSkill")?;
    let attachment = component(&source.components, "PassiveAttachmentAbility")?;
    let prefab_id = cast["go_path"].as_str().ok_or("AttachOrDetachSkill path missing")?;
    if source.components.len() != 2 || attachment["go_path"] != prefab_id {
        return Err("AttachOrDetachSkill must own one passive ability on its root".into());
    }
    let cast_fields = &cast["fields"];
    check_integer_fields(cast_fields, "AttachOrDetachSkill", &[
        ("m_Enabled", 1),
        ("_switchToState", 1),
        ("_isInfinity", 0),
        ("_playSkillBeginAnim", 1),
        ("_useEscapeTime", 0),
        ("_stopAffectOnInterrupt", 0),
        ("_earlySkillFinishAtAttackFinished", 0),
        ("_allowSpRecoveryWhenAffecting", 0),
        ("_canCastWithNoSp", 0),
        ("_canUseInAbnormalState", 0),
        ("_canSilenced", 0),
        ("_defaultModeIndex", -1),
        ("_writeDurationToAttackBlackboard", 0),
        ("_rangeIdUsageType", 7),
        ("_attachSignalIds", 0),
        ("_useFaceVector", 0),
        ("_forceAnimFaceToDefault", 0),
    ])?;
    if ["_extraAbilities", "_beginEffect", "_extraAttackBlackboardModeIndices", "_extraRangeIdModeIndices"]
        .iter().any(|&key| !cast_fields.get(key).and_then(Value::as_array).is_some_and(Vec::is_empty))
        || ["_beginAnimValidator", "_availableValidator"]
            .iter().any(|&key| cast_fields.get(key) != Some(&Value::Null))
    {
        return Err("AttachOrDetachSkill has extra abilities, mode routes, or cast conditions".into());
    }
    let begin = cast_fields["_beginAnim"].as_str().filter(|s| !s.is_empty())
        .ok_or("AttachOrDetachSkill begin animation missing")?;
    if cast_fields["_beginAnimDown"] != "" || level["skillType"] != 1 || level["durationType"] != 0
        || !level["rangeId"].as_str().is_some_and(|s| !s.is_empty())
    {
        return Err("unsupported AttachOrDetachSkill animation, duration, or range".into());
    }
    let duration = level["duration"].as_f64().filter(|v| v.is_finite() && *v > 0.0)
        .ok_or("finite AttachOrDetachSkill duration missing")?;
    let board = crate::skill::blackboard(&level["blackboard"]);
    let finite = |key: &str| board.get(key).copied().filter(|value| value.is_finite());
    if board.keys().any(|key| !matches!(key.as_str(),
        "atk" | "base_attack_time" | "attack@max_target" | "attack@force" |
        "talent@prob" | "skill_max_trigger_time"
    )) || finite("atk").is_none() || finite("base_attack_time").is_none()
        || !finite("attack@max_target").is_some_and(|v| v >= 1.0 && v <= i32::MAX as f64 && v.fract() == 0.0)
        || !finite("attack@force").is_some_and(|v| v >= i32::MIN as f64 && v <= i32::MAX as f64 && v.fract() == 0.0)
        || board.get("talent@prob").is_some_and(|v| !(0.0..=1.0).contains(v))
    {
        return Err("unsupported AttachOrDetachSkill level blackboard".into());
    }
    let bb = |key: &str| {
        finite(&key.to_ascii_lowercase())
            .or_else(|| key.eq_ignore_ascii_case("duration").then_some(duration))
    };
    let attack_bb = |key: &str| finite(&format!("attack@{}", key.to_ascii_lowercase()));

    let (index, mode_comps) = source.modes.first_key_value().ok_or("attached mode missing")?;
    let index = *index;
    if source.modes.len() != 1 || index == 0
        || cast_fields["_attackBlackboardModeIndex"] != index
        || cast_fields["_rangeIdModeIndex"] != index
    {
        return Err("AttachOrDetachSkill blackboard and range must address its attached mode".into());
    }
    let mode = crate::character_attack_flow::mode(&source.character, Some(index as usize))?;
    let slot = mode.slot("_attack")?.ok_or("attached mode attack missing")?;
    let attack = component(mode_comps, "MultiMeleeAttack")?;
    let range = component(mode_comps, "AutoLoadBoxRange")?;
    let selector_asset = component(mode_comps, "BlockedOrAdvancedSelector")?;
    if slot.class != "MultiMeleeAttack" || attack["go_path"] != slot.path
        || mode_comps.len() != 3 || range["go_path"] != selector_asset["go_path"]
        || mode.slot("_combat")?.is_some()
    {
        return Err("unsupported attached mode attack graph".into());
    }
    check_integer_fields(&range["fields"], "AutoLoadBoxRange", &[
        ("_extendable", 0), ("_useBlackboardRangeId", 0),
    ])?;
    let fields = &attack["fields"];
    check_integer_fields(fields, "MultiMeleeAttack", &[
        ("_waitForAttackEvent", 1), ("_waitAttackEventForAllAttacks", 1),
        ("_additionalTimes", 1), ("_splitDamage", 0), ("_timeMode", 0),
        ("_selectTargetSource", 1), ("_selectTargetTiming", 1),
        ("_alwaysIncludeTarget", 1), ("_allowNoTarget", 0),
        ("_refreshTimesOnCastStart", 0), ("_refreshTimesOnCheckAnotherSpell", 0),
        ("_refreshInputTargetOnCheckSpell", 0),
        ("_onlyFeedActiveBuffToFirstOne", 0),
    ])?;
    let hit_buffs_last_spell = match fields["_onlyFeedActiveBuffToLastOne"].as_i64() {
        Some(0) => false,
        Some(1) => true,
        _ => return Err("MultiMeleeAttack active Buff timing missing".into()),
    };
    let anim = fields["_animKey"].as_str().ok_or("attached attack animation missing")?;
    let timing = crate::attack_timing::lookup(&source.character, &mode.name, "Attack")
        .ok_or("attached mode attack events missing")?;
    if fields["_triggerDelta"].as_f64() != Some(0.0)
        || fields["_minPostDelay"].as_f64() != Some(0.0)
        || fields["_atkScale"].as_f64() != Some(1.0) || fields["_atkScaleKey"] != "atk_scale"
        || timing.refused.is_some() || timing.anim_key != anim || timing.spells.len() != 1
        || timing.back_spells.as_ref().is_some_and(|spells| spells.len() != 1)
        || timing.three.is_some() || timing.group.is_some() || timing.split != 0
    {
        return Err("unsupported MultiMeleeAttack spell timing or attack scale".into());
    }
    let selector_path = selector_asset["go_path"].as_str().ok_or("attached selector path missing")?;
    if fields["_selector"]["$ref"] != format!("{selector_path}#BlockedOrAdvancedSelector")
        || selector_asset["fields"]["_maxTargetKey"] != "max_target"
        || selector_asset["fields"]["_limitTargetNum"] != 1
    {
        return Err("attached mode selector must consume the attack blackboard target limit".into());
    }
    let ability = prefab::comp_of(attack);
    let selector = crate::selector_runtime::compile_selector(
        &EnemyPrefab { comps: mode_comps.iter().map(prefab::comp_of).collect(), ..Default::default() },
        &ability,
        &attack_bb,
    )?;

    let attached = &attachment["fields"];
    check_integer_fields(attached, "PassiveAttachmentAbility", &[
        ("m_Enabled", 1), ("_interruptAbilityOnDetach", 0), ("_ignoreIfOwnerDead", 0),
        ("_forceAsDmgOrHealAbility", 0),
    ])?;
    if attached.get("_selector") != Some(&Value::Null)
        || !attached.get("_additiveActiveBuffs").and_then(Value::as_array).is_some_and(Vec::is_empty)
        || attached["_probKey"] != ""
    {
        return Err("unsupported skill-owned PassiveAttachmentAbility target behavior".into());
    }
    let own = buffs(attachment, "_buffs", &bb)?;
    let [mode_buff, effect_buff] = own.as_slice() else {
        return Err("attached ability must bind one timed mode Buff and one held effect Buff".into());
    };
    let graph = mode_buff.graph.as_ref().ok_or("attached mode Buff graph missing")?;
    use crate::nodes::{Ev, Op, Role};
    if mode_buff.life != Some(crate::fp::Fp::from_data(duration))
        || graph.events.len() != 2
        || !matches!(graph.ops(Ev::BuffStart), Some([Op::SwitchMode {
            at: Role::Target, mode, restart: true,
        }]) if *mode == index)
        || !matches!(graph.ops(Ev::BuffFinish), Some([Op::SwitchMode {
            at: Role::Target, mode: 0, restart: true,
        }]))
        || effect_buff.template != "empty" || effect_buff.life.is_some() || !effect_buff.mods.is_empty()
    {
        return Err("unsupported timed mode Buff or held effect layout".into());
    }

    let hit_buffs = buffs(attack, "_activeBuffs", &attack_bb)?;
    if hit_buffs.is_empty() || hit_buffs.iter().any(|buff| buff.graph.is_none()) {
        return Err("attached mode active Buff actions missing".into());
    }
    let mode_attack_talent_chance = if let Some(chance) = finite("talent@prob") {
        // OverrideTalentBlackboardIfExist routes the talent@ prefix to a
        // mode talent that declares _applyBlackboardBySkill.
        let declarations = crate::opcomp::data().ops.get(&source.character)
            .into_iter().flat_map(|talents| talents.values())
            .filter_map(|talent| talent.mode_comps.get(&mode.name))
            .flatten()
            .filter(|comp| comp.kind == "talent" && comp.opt_i64("_applyBlackboardBySkill") != 0)
            .collect::<Vec<_>>();
        let [talent] = declarations.as_slice() else {
            return Err("attached mode must have one skill blackboard talent receiver".into());
        };
        if talent.class != "ProbAdditionNextAtkTalent" || talent.opt_str("_probKey") != "prob"
            || talent.opt_i64("_familyMask") & 1 == 0
        {
            return Err("attached mode probability talent contract unavailable".into());
        }
        Some(crate::fp::Fp::from_data(chance))
    } else {
        None
    };
    let mut plan = SkillPlan {
        attach_before_skill_start: true,
        mode_attack_talent_chance,
        hit_buffs_last_spell,
        mode: Some((index, mode.name.clone())),
        restart: true,
        mode_buff_targets: BTreeMap::from([(index, TargetSpec {
            source: 1, selector: Some(Arc::new(selector)), always_include: true, allow_no_target: false,
        })]),
        buffs: own,
        hit_buffs,
        trigger_limit: crate::opskill::cast_trigger_limit(&prefab::comp_of(cast), level)?,
        ..Default::default()
    };
    crate::opskill::bind_cast_fields(&mut plan, prefab_id)?;
    if !plan.switch_state || !plan.begin_anim || plan.begin_key != begin
        || !plan.begin_key_down.is_empty() || plan.recover_sp_when_affecting != Some(false)
    {
        return Err("AttachOrDetachSkill cast lifecycle extract differs from the root".into());
    }
    Ok(plan)
}

fn check_integer_fields(fields: &Value, component: &str, expected: &[(&str, i64)]) -> Result<(), String> {
    for &(key, value) in expected {
        if fields[key].as_i64() != Some(value) {
            return Err(format!("unsupported {component}.{key}"));
        }
    }
    Ok(())
}

impl<S: crate::event::Sink> crate::battle::Battle<S> {
    pub(crate) fn mode_buff_projectile(&self, owner: crate::world::Uid) -> Option<Arc<crate::nodes::ProjSpec>> {
        self.mode_buff_target_spec(owner)?;
        let op = self.world.op[owner as usize].as_ref()?;
        self.ops[op.template as usize].skill.as_ref()?.prefab.as_ref()?.mode_buff_projectile.clone()
    }

    pub(crate) fn mode_buff_target_spec(&self, owner: crate::world::Uid) -> Option<&TargetSpec> {
        let u = owner as usize;
        let state = self.world.comp[u]
            .as_ref()
            .filter(|s| s.mode_present && s.mode_known)?;
        let op = self.world.op[u].as_ref()?;
        self.ops[op.template as usize]
            .skill
            .as_ref()?
            .prefab
            .as_ref()?
            .mode_buff_targets
            .get(&state.mode)
    }
}
