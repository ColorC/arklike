//! Source-backed Unit default-mode producers (current81).
use crate::prefab::{Comp, EnemyPrefab};
use crate::snapshot::SquadChar;
use serde_json::Value;

/// Virtual slot 18: Talent overrides BasicTalent's -1 getter. The class
/// sets below come from current81 `fields Talent` inheritance census; the
/// method census has no third implementation of get_defaultModeIndex.
pub(crate) fn talent_index(c: &Comp) -> Result<i64, String> {
    match c.class.as_str() {
        "Talent" | "AppearTalent" | "AppearSyncedTalent" | "SilenceableTalent" |
        "RebornTalent" | "ManualTriggerRebornTalent" | "ComposedRangeTalent" |
        "ProbAdditionNextAtkTalent" | "ProbReplaceNextAtkTalent" |
        "SkillInfluencedTalent" | "SkillSyncedTalent" | "TraitTalent" => {
            // comp_of deliberately omits serialized zero-valued fields.
            Ok(c.opt_i64("_defaultModeIndex"))
        }
        "BasicTalent" | "DeckBuffTalent" | "DeckManagedCardBuffTalent" |
        "DeckMiscTalent" | "DeckTakeExtraEnemyTalent" | "DeckTalentToAddCardCost" |
        "DeckTalentToAddMaxCost" | "DeckTalentToAddMinCostWithBuff" |
        "DeckTalentToModifyHealScaleByCost" | "DecklikeRuntimeCostTalent" |
        "CardIconWithNumPluginTalent" | "CommonUICardPluginTalent" |
        "HunterBulletBarPluginTalent" | "PeriodModifySharedDataBbTalent" |
        "Svash2Skchr3CardIconPluginTalent" | "Thorn2CardTalent" |
        "MarblesPhysicalTalent" | "BounceEnemyPhysicalFeatureTalent" => Ok(-1),
        k => Err(format!("defaultModeIndex getter class {k} not classified")),
    }
}

pub(crate) fn mode_count(p: &EnemyPrefab) -> Option<usize> {
    p.comps.iter().find(|c| c.kind == "unit")?.opts.get("_modes")?.as_array().map(Vec::len)
}

/// Enemy._GetDefaultModeIndex. A positive root override additionally
/// needs live BasicTalent.data validity; this host is not yet extracted.
pub(crate) fn enemy_default(p: &EnemyPrefab) -> Result<u8, String> {
    let count = mode_count(p).ok_or("enemy _modes not extracted")?;
    if count == 0 { return Err("enemy default mode array is empty".into()); }
    for c in p.comps.iter().filter(|c| c.kind == "talent" && !c.path.contains("/Modes/")) {
        let i = talent_index(c)?;
        if i > 0 && (i as usize) < count {
            return Err(format!("{} positive default mode needs live valid-root Talent.data", c.path));
        }
    }
    Ok(0)
}

/// Character and Token use the same Unit._modes producer. Predefined
/// prefabs are extracted separately from the ordinary operator comp table.
pub(crate) fn operator_mode_count(id: &str) -> Option<usize> {
    crate::opcomp::data().modes.get(id).map(Vec::len).or_else(|| {
        let raw=crate::predefined_assets::entity(id)?;
        let root=raw["components"].as_array()?.iter().find(|c|c["kind"]=="unit")?;
        root["fields"]["_modes"].as_array().map(Vec::len)
    })
}

/// Character._GetDefaultModeIndex: only root objects whose talentKey
/// exists in the selected candidate map contribute; a valid skill overrides
/// all talents. Read the authored BasicSkill scalar even outside the standard CastSkill compiler; custom provider overrides remain explicit refusals.
pub(crate) fn operator_default(c: &Value, sc: &SquadChar, skill_table: &Value) -> Result<u8, String> {
    let p = crate::opcomp::data();
    let count = operator_mode_count(&sc.char_id).ok_or("operator _modes not extracted")?;
    if count == 0 { return Err("operator default mode array is empty".into()); }
    let keys: std::collections::BTreeSet<String> = c["talents"].as_array().into_iter().flatten().enumerate()
        .filter_map(|(i,t)| crate::optalent::active_candidate(t, sc.evolve_phase as i64, sc.level, sc.potential_rank)
            .map(|v| v["prefabKey"].as_str().map(str::to_owned).unwrap_or_else(|| (i+1).to_string())))
        .collect();
    let mut result = 0;
    let mut override_value = None;
    let predefined = crate::predefined_assets::entity(&sc.char_id).map(crate::predefined_assets::prefab);
    let ordinary = p.ops.get(&sc.char_id).into_iter().flat_map(|m|m.values()).flat_map(|p|p.comps.iter());
    let special = predefined.as_ref().into_iter().flat_map(|p|p.comps.iter());
    for t in ordinary.chain(special).filter(|t| t.kind == "talent" && !t.path.contains("/Modes/")) {
            let key = t.opt_str("_overwriteTalentKey");
            let key = if key.is_empty() { crate::component::talent_name(&t.path).unwrap_or("") } else { key };
            if !keys.contains(key) { continue; }
            let i = talent_index(t)?;
            if i >= 0 && (i as usize) < count {
                if override_value.is_some_and(|v| v != i) {
                    return Err("multiple distinct root default modes need native _talents order".into());
                }
                override_value = Some(i);
                result = i;
            }
    }
    if let Some(sid) = c["skills"][sc.skill_index]["skillId"].as_str() {
        let mut selected_level=skill_table[sid]["levels"][sc.main_skill_lvl.saturating_sub(1)].clone();
        if !selected_level.is_null(){
            if let Some(key)=c["skills"][sc.skill_index]["overridePrefabKey"].as_str().filter(|s|!s.is_empty()){
                selected_level["prefabId"]=Value::String(key.into());
            }
        }
        let level=&selected_level;
        if !crate::enemy_casting_card::empty_main_skill(sid) {
        if let Some(asset_key) = crate::skill::level_prefab_id(level)? {
            let i = crate::replacement::default_index(asset_key)?;
            if i >= 0 && (i as usize) < count { result = i; }
        }
        }
    }
    u8::try_from(result).map_err(|_| format!("default mode {result} exceeds runtime index width"))
}
