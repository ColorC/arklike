//! Current Rune aliases, independent from the historical ControllerBuff names.
//! cbuff_max_cost -> LMaxCostSet; level_hidden_group_enable ->
//! LHiddenGroupEnable. Native default priority500, reverse input ties.
use crate::{backend::Mech, data::Level};
use serde_json::Value;
pub struct Prep {
    pub max_cost_ceil: Option<i64>,
    pub hidden_groups: Vec<String>,
    /// `RuneLevelExtraOutput.disabledHiddenGroups` populated by
    /// `LHiddenGroupDisable.PreprocessLevelData`. The native
    /// scheduler consumes this separately from enabled groups and removes
    /// disabled names after the enabled list is copied.
    pub disabled_hidden_groups: Vec<String>,
}
fn pair<'a>(r: &'a Value, key: &str) -> Result<Option<&'a Value>, String> {
    let a = r["blackboard"]
        .as_array()
        .ok_or("Rune blackboard missing")?;
    Ok(a.iter().find(|b| b["key"].as_str() == Some(key)))
}
fn integer(r: &Value, key: &str) -> Result<Option<i64>, String> {
    {
        let board=r["blackboard"].as_array().ok_or("Rune blackboard missing")?;
        return crate::rune_blackboard::try_integer(board,key);
    }

}
pub fn prepare(level: &mut Level, groups: &[String]) -> Prep {
    let mut out = Prep {
        max_cost_ceil: None,
        hidden_groups: groups.to_vec(),
        disabled_hidden_groups: Vec::new(),
    };
    let mut supported = std::collections::BTreeMap::<String, bool>::new();
    for raw in level.level_runes.clone().iter().rev() {
        let key = raw["key"].as_str().unwrap_or("<missing>");
        let result = (|| -> Result<(), String> {
            match key {
                "cbuff_max_cost" => {
                    //  L56-80: AND gate, then both writes and sync=false.
                    if let Some(max) = integer(raw, "max_cost")? {
                        if let Some(ceil) = integer(raw, "max_cost_ceil")? {
                            level.options.max_cost = max;
                            out.max_cost_ceil = Some(ceil);
                        }
                    }
                }
                "level_hidden_group_enable" => {
                    {
                        //  L52-90 -> TryGetString L42-63.
                        // The helper skips empty strings and continues later
                        // duplicates; successful values are appended verbatim.
                        let board=raw["blackboard"].as_array().ok_or("Rune blackboard missing")?;
                        if let Some(value)=crate::rune_filters::try_string(Some(board),"key")? {
                            out.hidden_groups.push(value.into());
                        }
                    }
                }
                "level_hidden_group_disable" => {
                    //  returns RuneTarget.LevelData (8). The
                    // ordinary branch reads the first valid `key`
                    // string and appends it to the extra output list. It
                    // does not mutate the enabled list in place; Scheduler
                    // performs the ordered enabled-then-disabled merge.
                    let board=raw["blackboard"].as_array().ok_or("Rune blackboard missing")?;
                    if let Some(value)=crate::rune_filters::try_string(Some(board),"key")? {
                        out.disabled_hidden_groups.push(value.into());
                    }

                }
                "level_predefine_tokens_random_spawn_on_tile" => {
                    // Placement itself draws from the battle RNG
                    // (`place_random_tokens`); here only the inputs.
                    let board=raw["blackboard"].as_array().ok_or("Rune blackboard missing")?;
                    for k in ["tile","token_key"] {
                        crate::rune_filters::try_string(Some(board),k)?.ok_or_else(||format!("{k} missing"))?;
                    }
                }
                _ => return Err(format!("native Rune {key}: level Host not translated")),
            }
            Ok(())
        })();
        *supported.entry(key.into()).or_insert(true) &= result.is_ok();
        if let Err(e) = result {
            level
                .load_refusals
                .push((Mech::RuneOther, format!("{key}: {e}")));
        }
    }
    level
        .load_refusals
        .retain(|(m, key)| !(*m == Mech::RuneOther && supported.get(key) == Some(&true)));
    out
}

/// [STUB LPredefinesTokensRandomSpawnOnTile.PreprocessLevelData /
/// _CheckPosValid ] Rune `level_predefine_tokens_random_spawn_on_tile`
/// ("predefine tokens random spawn on tile"): every predefined token whose
/// characterKey or alias is listed in `token_key` (`|`-separated) is moved to
/// a random map tile whose tileKey is listed in `tile` (`|`-separated). The
/// declared position is an editor placeholder.
/// 假设： runes run in the same native order as `prepare` (priority 500,
/// reverse input ties); declarations are visited in level order; a tile is
/// valid when no token already placed by this pass and no visible predefined
/// unit outside this pass stands on it; each placement is one uniform draw
/// over the valid tiles (row-major from the bottom row) on the battle RNG; a
/// token with no valid tile keeps its declared position.
pub fn place_random_tokens(level: &mut Level, rng: &mut crate::rng::LegacyRandom) {
    const KEY: &str = "level_predefine_tokens_random_spawn_on_tile";
    let split = |raw: &Value, k: &str| -> Vec<String> {
        raw["blackboard"].as_array().and_then(|b| crate::rune_filters::try_string(Some(b), k).ok().flatten())
            .map(|s| s.split('|').filter(|x| !x.is_empty()).map(str::to_string).collect()).unwrap_or_default()
    };
    let runes: Vec<(Vec<String>, Vec<String>)> = level.level_runes.iter().rev()
        .filter(|r| r["key"].as_str() == Some(KEY))
        .map(|r| (split(r, "tile"), split(r, "token_key"))).collect();
    if runes.is_empty() { return; }
    let matched = |p: &crate::data::PredefinedInst, keys: &[String]| keys.iter().any(|k| *k == p.key || *k == p.alias);
    let moving: Vec<bool> = level.predefined.iter().map(|p| p.token && runes.iter().any(|(_, keys)| matched(p, keys))).collect();
    let mut taken: Vec<crate::data::Cell> = level.predefined.iter().zip(&moving).filter(|(p, m)| !**m && !p.hidden).map(|(p, _)| p.cell).collect();
    for (tiles, keys) in &runes {
        for i in 0..level.predefined.len() {
            if !level.predefined[i].token || !matched(&level.predefined[i], keys) { continue; }
            let mut free = Vec::new();
            for row in 0..level.height {
                for col in 0..level.width {
                    let c = crate::data::Cell { row, col };
                    if level.tile(c).is_some_and(|t| tiles.contains(&t.key)) && !taken.contains(&c) { free.push(c); }
                }
            }
            if free.is_empty() { continue; }
            let Some(pick) = rng.pick_weighted(&vec![1; free.len()]) else { continue };
            level.predefined[i].cell = free[pick];
            taken.push(free[pick]);
        }
    }
}
