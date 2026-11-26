//! [STUB DeckBuffTalent/trap_trfood_common/trap_trfood_frutwn]
//! A token card uses its extracted Trap declaration and ordinary Character
//! creation. Deck overlap permits the authored professions; food timing and
//! values come from the active talent board. No enemy or stage IDs dispatch.
use crate::{
    data::{Cell, GameData, Level, OperatorTemplate, PredefinedInst},
    fp::Fp,
    predefined::Profile,
};
use serde_json::Value;
use std::sync::OnceLock;
pub(crate) fn assets() -> &'static Value {
    static A: OnceLock<Value> = OnceLock::new();
    A.get_or_init(|| {
        let mut data: Value =
            serde_json::from_str(crate::rule_data_str!("enemy_casting_token_cards.json"))
                .expect("casting token card source");
        data["entities"].as_object_mut().unwrap().extend(
            crate::enemy_casting_card::token_assets()["entities"]
                .as_object()
                .unwrap()
                .clone(),
        );
        data
    })
}
pub(crate) fn has_card_source(key: &str) -> bool {
    assets()["entities"].get(key).is_some()
}
#[derive(Clone, Debug)]
pub(crate) struct Plan {
    pub template: OperatorTemplate,
    pub profile: Profile,
    pub declaration: PredefinedInst,
    pub build: i64,
    pub advanced: i64,
    pub food: Option<Food>,
}
#[derive(Clone, Debug)]
pub(crate) struct Food {
    pub professions: u32,
    pub overlap_tag: String,
    pub duration: [Fp; 2],
    pub attack_speed: [Fp; 2],
}
pub(crate) fn compile(data: &GameData, level: &Level, key: &str) -> Result<Plan, String> {
    let raw = assets()["entities"]
        .get(key)
        .ok_or("token card extracted declaration missing")?;
    let comps = raw["components"]
        .as_array()
        .ok_or("token components missing")?;
    if !comps.iter().any(|c| c["class"] == "DeckBuffTalent") {
        return crate::enemy_casting_card::compile_passive_token(data, level, key, raw);
    }
    let root = comps
        .iter()
        .find(|c| c["kind"] == "unit")
        .ok_or("token root missing")?;
    let deck = comps
        .iter()
        .find(|c| c["class"] == "DeckBuffTalent")
        .ok_or("token DeckBuffTalent missing")?;
    let f = &deck["fields"];
    if f["_deckBuffs"].as_array().map(Vec::len) != Some(1)
        || f["_deckBuffs"][0]["buff"]["templateKey"] != "trap_trfood_overlap"
    {
        return Err("token card DeckBuffTalent literal contract unavailable".into());
    }
    let sel = &f["_options"]["selector"];
    if f["_options"]["minCntToTrig"] != 0
        || f["_options"]["useOtherSelectorWhenGetBuff"] != 0
        || [
            "onlySelectMe",
            "excludeMe",
            "enableOverride",
            "excludeNotInHand",
            "excludeNotShowInCardList",
            "excludeHiddenByCardState",
        ]
        .iter()
        .any(|k| sel[*k] != 0)
        || sel["filterTag"] != ""
        || sel["subprofessionTag"] != ""
        || sel["mapTags"].as_array().is_none_or(|a| !a.is_empty())
    {
        return Err("token card DeckBuffTalent selector branch unavailable".into());
    }
    let professions = sel["categoryMask"]
        .as_u64()
        .and_then(|x| u32::try_from(x).ok())
        .ok_or("DeckBuffTalent category mask missing")?;
    let entry = &f["_deckBuffs"][0];
    if [
        "cardEffectType",
        "lifeType",
        "affectInHand",
        "affectOutOfHand",
        "wontSpawnWhenRallyPointSwitch",
        "ignoreSpecialBuild",
    ]
    .iter()
    .any(|k| entry[*k] != 0)
    {
        return Err("token DeckBuffTalent effect/lifecycle branch unavailable".into());
    }
    let b = &entry["buff"];
    let s = |k: &str| {
        b["blackboard"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|v| v["key"] == k)
            .and_then(|v| v["valueStr"].as_str())
    };
    if s("key") != Some(key) {
        return Err("DeckBuffTalent overlap source differs from its token card".into());
    }
    let overlap_tag = s("food_tag")
        .filter(|s| !s.is_empty())
        .ok_or("food tag missing")?
        .to_string();
    let passive = comps
        .iter()
        .find(|c| c["class"] == "PassiveBuffAbility")
        .ok_or("food passive missing")?;
    if passive["fields"]["_buffs"].as_array().map(Vec::len) != Some(1)
        || passive["fields"]["_buffs"][0]["templateKey"] != "trap_trfood_common"
    {
        return Err("token card passive literal contract unavailable".into());
    }
    let source = &data.character_table[key];
    let talent = source["talents"]
        .as_array()
        .into_iter()
        .flatten()
        .find_map(|v| crate::optalent::active_candidate(v, 0, 1, 0))
        .ok_or("token active talent missing")?;
    let description = talent["description"].as_str().unwrap_or("");
    if !description.contains("攻击速度")
        || !description.contains("之后循环")
        || !description.contains("独享")
    {
        return Err("food literal alternating attack-speed text missing".into());
    }
    let get = |k: &str| {
        talent["blackboard"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|v| v["key"] == k)
            .and_then(|v| v["value"].as_f64())
            .filter(|x| x.is_finite())
            .ok_or_else(|| format!("food required {k}"))
    };
    let duration = [
        Fp::from_data(get("duration_1")?),
        Fp::from_data(get("duration_2")?),
    ];
    if duration.iter().any(|x| *x <= Fp::ZERO) {
        return Err("food nonpositive alternating duration".into());
    }
    let attack_speed = [
        Fp::from_data(get("attack_speed_1")?),
        Fp::from_data(get("attack_speed_2")?),
    ];
    let declaration = PredefinedInst {
        alias: format!("token_card:{key}"),
        hidden: false,
        raw: serde_json::json!({}),
        key: key.into(),
        cell: Cell { row: 0, col: 0 },
        direction: 1,
        level: 1,
        phase: 0,
        potential_rank: 0,
        skill_index: 0,
        main_skill_lvl: 1,
        token: true,
        executed: false,
        creation_refusal: None,
    };
    let profile = crate::predefined::profile_of(raw, level, &declaration)?;
    if !profile.filter_tags.contains(&overlap_tag) {
        return Err("food overlap tag absent from real source".into());
    }
    // Both removed declarations are consumed by this literal Host below.
    // All other native dependencies still compile through source_template.
    let mut creation = raw.clone();
    creation["components"].as_array_mut().unwrap().retain(|c| {
        !matches!(
            c["class"].as_str(),
            Some("DeckBuffTalent" | "PassiveBuffAbility")
        )
    });
    let template = crate::predefined::source_template(
        data,
        &declaration,
        &creation,
        &level.character_runes,
        level.rune_map_data.as_ref(),
    )?;
    let build = root["fields"]["_buildCondition"]["buildableType"]
        .as_i64()
        .ok_or("token buildableType missing")?;
    let advanced = root["fields"]["_buildCondition"]["advancedBuildableMask"]
        .as_i64()
        .ok_or("token advancedBuildableMask missing")?;
    Ok(Plan {
        template,
        profile,
        declaration,
        build,
        advanced,
        food: Some(Food {
            professions,
            overlap_tag,
            duration,
            attack_speed,
        }),
    })
}
