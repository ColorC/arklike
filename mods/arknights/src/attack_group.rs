//! AbilityRandomGroup scalar selection shared by the real cast adapters.
//! This does not supply child spell/trigger Hosts or a different RNG stream.

/// Reset C L58-86: GetIntOrDefault narrows through binary32 and
/// truncates toward zero ( raw C L40-58, rule engine); zero means the array length, otherwise signed Min(value, length).
pub fn reset_range_num(value: Option<f64>, children: usize) -> Result<i32, String> {
    let count = i32::try_from(children).map_err(|_| "AbilityRandomGroup array exceeds int32")?;
    let f = value.unwrap_or(0.0) as f32;
    if !f.is_finite() || f < -2_147_483_648.0 || f >= 2_147_483_648.0 {
        return Err("AbilityRandomGroup random_range_num float-to-int boundary not hosted".into());
    }
    let n = f.trunc() as i32;
    Ok(if n == 0 { count } else { n.min(count) })
}

/// _GetAbilityInternal ARM L36-56: an empty array returns before
/// advancing; ADD/SDIV/MSUB operate on signed32, then the stored index is
/// bounds checked as unsigned. ARM SDIV by zero returns zero. This method
/// makes no RNG call and runs before the selected child's readiness check.
pub fn sequential_next(index: &mut i32, range: i32, children: usize) -> Result<usize, String> {
    if children == 0 { return Err("AbilityRandomGroup sequential empty array".into()); }
    let next = index.wrapping_add(1);
    let quotient = if range == 0 { 0 } else { next.wrapping_div(range) };
    *index = next.wrapping_sub(quotient.wrapping_mul(range));
    if *index < 0 || *index as usize >= children {
        return Err(format!("AbilityRandomGroup sequential index {} outside child array {children} (cached range {range})", *index));
    }
    Ok(*index as usize)
}

fn mentions_range_input(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Object(o) => {
            o.get("key").and_then(serde_json::Value::as_str)
                .is_some_and(|k| k.rsplit('@').next().is_some_and(|s| s.eq_ignore_ascii_case("random_range_num")))
                || o.values().any(mentions_range_input)
        }
        serde_json::Value::Array(a) => a.iter().any(mentions_range_input),
        _ => false,
    }
}

/// Reset L58-69 / Talent.GenerateAttackBlackboard L46-78:
/// certify the missing-key (zero) branch from actual loaded table inputs.
/// This conservative certificate includes all talent candidates and all
/// levels of the character's skills. An explicit range producer requires
/// the real per-mode board binding; it is never replaced with array length.
/// Selected compiled skill keys also cover character-rune overrides.
pub(crate) fn default_range_input_known(
    character: &serde_json::Value, skills: &serde_json::Value,
    selected: Option<&crate::skill::SkillDef>,
) -> bool {
    if !character.is_object() || mentions_range_input(character) { return false; }
    let Some(authored) = character["skills"].as_array() else { return false; };
    if !authored.iter().all(|s| s["skillId"].as_str().is_some_and(|id| {
        skills[id]["levels"].is_array() && !mentions_range_input(&skills[id])
    })) { return false; }
    selected.is_none_or(|s| s.original_blackboard.keys().all(|k| {
        k.rsplit('@').next().is_none_or(|v| !v.eq_ignore_ascii_case("random_range_num"))
    }))
}
