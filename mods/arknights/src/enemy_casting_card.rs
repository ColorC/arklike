//! [STUB CreateCardBuff / LegionModeOnly*] Card effects belong to the real
//! deck entry and survive a Character's death until its next successful spawn.
use crate::nodes::{BbRef, Role};
use serde_json::Value;
use std::collections::BTreeMap;
pub(crate) const NODE_KINDS: &[&str] = &[
    "ModifyCostIncreaseTime",
    "HideCharacterOrTokenNotInAbilityBlackboard",
    "CreateCardBuff",
    "CreateDeckBuff",
    "AssignAbilityBlackboardFromOthers",
    "SetCharacterInfoToAbilityBlackboardAsKey",
    "FinishCardBuffByKeyInAbilityBlackboard",
    "FinishCardBuffsByKey",
    "CreateCardBuffMarkInAbilityBlackboard",
    "CreateCardBuffToAllCardWithEffect",
    "CreateBuffToCharacterInSpecifiedArea",
    "LegionModeOnlyAssignCardCntToBB",
    "LegionModeOnlyGainGold",
    "LegionModeOnlyGainTrap",
];
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Plan {
    NativeCardBuff{target:Role,life:crate::native_card_misc::Life,ratio:bool,key:Option<String>,only_in_hand:bool,empty:bool,max_stack:bool,stack_max:BbRef,runtime:crate::native_card_misc::Plan},
    CostInterval { source:Role, value:BbRef, fallback:f64, multiply:bool },
    HideUnremembered { owner:Role, ability:String },
    CopyRemembered{source:Role,source_ability:String,target:Role,target_ability:String,host:bool},
    PersistentLock{target:Role,key:String},
    Marker{target:Role,key:Option<String>,cost:crate::native_card_cost::CostPlan},
    RememberCard{owner:Role,target:Role,ability:String,value:f64},
    ReleaseRemembered{owner:Role,ability:String,key:String},
    FinishKey { key:String, ignore_owner:bool, only_owner:bool },
    /// A6 g9e: Nodes.CreateCardBuffMarkInAbilityBlackboard.Execute 10d1190
    /// (UNIQUE_ID): DoCreateCardBuff 10c5dc0 on every Deck(0) card whose
    /// uniqueId key the source's named ability blackboard contains.
    MarkRemembered{source:Role,ability:String,life:crate::native_card_misc::Life,ratio:bool,key:Option<String>,only_in_hand:bool,max_stack:bool,stack_max:BbRef,runtime:crate::native_card_misc::Plan},
    Lock { key:String, duration:BbRef, only_target:bool, target:Role, only_in_hand:bool, manual_state:Option<u8> },
    Area { buff:crate::nodes::ChildBuff, derived:bool, ignore_trap:bool, ignore_token:bool, exclude:bool },
    Respawn {
        cost:crate::native_card_cost::CostPlan,
        absolute: bool,
        target: Role,
        value: Option<f64>,
        ratio: bool,
        only_in_hand: bool,
        key: Option<String>,
    },
    Count {
        slot: u8,
        card: String,
        only_in_hand: bool,
    },
    Gold {
        value: BbRef,
        fallback: i64,
    },
    Trap {
        key: String,
        once: bool,
    },
}
#[derive(Clone, Debug)]
pub(crate) struct CardEffect {
    pub absolute: bool,
    pub key: String,
    pub value: Option<f64>,
    pub ratio: bool,
}
#[derive(Clone, Debug)]
pub(crate) struct CardLock {pub key:String,pub source:Option<u32>,pub end:crate::fp::Fp,pub frame:u32}
#[derive(Clone, Debug)]
pub(crate) struct CardClock {pub ordinary:u32,pub written:u32}
#[derive(Default, Debug)]
pub(crate) struct State {
    pub remembered_units:BTreeMap<(u32,String),BTreeMap<u32,f64>>,
    pub locks:BTreeMap<usize,Vec<CardLock>>,
    pub remembered:BTreeMap<(u32,String),BTreeMap<usize,f64>>,
    pub clocks:BTreeMap<usize,CardClock>,
    pub token_locks:BTreeMap<String,Vec<CardLock>>,
    pub effects: BTreeMap<usize, Vec<CardEffect>>,
    pub markers: BTreeMap<usize,std::collections::BTreeSet<String>>,
    pub cost_modifiers:BTreeMap<usize,Vec<crate::native_card_cost::OwnedCost>>,
    pub legion: bool,
    pub gold: i64,
    pub once: std::collections::BTreeSet<String>,
}
impl State {
    pub(crate) fn from_snapshot(s: &crate::snapshot::Snapshot) -> Result<Self, String> {
        let m = &s.roguelike_input.meta.rest;
        // [STUB LegionModeOnly*] Assumption: an explicit serialized
        // meta.battleMode="LEGION" selects the Legion-only controller.
        // Ordinary roguelike snapshots do not enter that mode.
        let legion = m.get("battleMode").and_then(Value::as_str) == Some("LEGION");
        let gold = if legion {
            m.get("legionGold")
                .or_else(|| m.get("gold"))
                .and_then(Value::as_i64)
                .ok_or("Legion initial gold input missing")?
        } else {
            0
        };
        Ok(Self {
            legion,
            gold,
            ..Default::default()
        })
    }
}
/// Native card timers share deploy::respawn_ticks' 0.0333333f delta,
/// rather than Battle's rounded rational 1/30. Keep fractional durations as
/// fixed-point numerators until the final ceil, just like an ordinary card.
pub(crate) fn limited_card_ticks(duration:crate::fp::Fp)->Result<u32,String>{
    let raw=u128::try_from(duration.raw()).map_err(|_|"limited card effect negative duration")?;
    const NATIVE_CARD_DT_RAW:u128=143165440;
    u32::try_from(raw.div_ceil(NATIVE_CARD_DT_RAW)).map_err(|_|"limited card effect duration overflow".into())
}
fn flag(v: &Value, key: &str) -> Result<bool, String> {
    match (v[key].as_bool(), v[key].as_i64()) {
        (Some(v), _) => Ok(v),
        (_, Some(0)) => Ok(false),
        (_, Some(1)) => Ok(true),
        _ => Err(format!("casting card required flag {key}")),
    }
}
pub(crate) fn compile(
    class: &str,
    v: &Value,
    bb: &dyn Fn(&str) -> Option<f64>,
    strings: &dyn Fn(&str) -> Option<String>,
) -> Result<Plan, String> {
    match class {
        "ModifyCostIncreaseTime" => {
            let key=v["_blackboardKey"].as_str().filter(|s|!s.is_empty()).ok_or("cost interval key missing")?;
            let fallback=v["_deltaCostIncreaseTime"].as_f64().filter(|v|v.is_finite()&&*v>0.).ok_or("cost interval multiplier missing")?;
            Ok(Plan::CostInterval {source:crate::nodes::role(&v["_sourceType"],"cost interval source")?,
                value:crate::nodes::bbref(key,bb),fallback,multiply:flag(v,"_isMulOtherwiseDiv")?})
        },
        "HideCharacterOrTokenNotInAbilityBlackboard" => {
            if v["_infoType"]!="UNIQUE_ID" {return Err("hidden Character storage requires UNIQUE_ID".into());}
            Ok(Plan::HideUnremembered {owner:crate::nodes::role(&v["_sourceType"],"hidden Character source")?,
                ability:v["_abilityName"].as_str().filter(|s|!s.is_empty()).ok_or("hidden Character storage ability missing")?.into()})
        },
        "FinishCardBuffsByKey"=>{
            // A6 g9e 10d5b00: `_findAllCard` -> ForeachActiveDecks; else
            // `_ignoreOwner` -> GetDeck(0), otherwise the owner's side deck.
            // M1 hosts one active deck (the player's, side 0), so Deck(0)
            // with no owner filter is the same card set (猜想: no second
            // active deck exists in M1 levels). The owner-side deck, the
            // Deck(0)+onlyOwner pairing and the uid query stay unhosted.
            let deck0=!flag(v,"_findAllCard")?&&flag(v,"_ignoreOwner")?&&!flag(v,"_onlyOwner")?;
            if (!flag(v,"_findAllCard")?&&!deck0)||flag(v,"_useUid")? {return Err("FinishCardBuffsByKey alternate card query unavailable".into());}
            Ok(Plan::FinishKey{key:v["_cardBuffKey"].as_str().filter(|s|!s.is_empty()).ok_or("FinishCardBuffsByKey key missing")?.into(),
                ignore_owner:flag(v,"_ignoreOwner")?,only_owner:flag(v,"_onlyOwner")?})
        },
        "CreateCardBuffToAllCardWithEffect"=>{
            if v["_lifeType"]!="LIMITED"||flag(v,"_isRatio")?||flag(v,"_enableMaxStackCount")?||!flag(v,"_useCardBuffKey")? {
                return Err("CreateCardBuffToAllCardWithEffect unsupported lifecycle branch".into());
            }
            if !matches!(v["_manuallyChangeCardState"].as_str(),Some("RESPAWNING"|"NONE"))||v["_cardBuffEffectPlugin"]!="plugin_rogue6_char_chimera" {
                return Err("CreateCardBuffToAllCardWithEffect unknown effect plugin/state".into());
            }
            let duration=crate::nodes::rt_index("duration").map(BbRef::Rt)
                .unwrap_or_else(||BbRef::Lit(bb("duration").map(|v|v as f32)));
            if matches!(duration,BbRef::Lit(None)){return Err("limited card effect duration missing".into());}
            Ok(Plan::Lock{key:v["_cardBuffKey"].as_str().filter(|s|!s.is_empty()).ok_or("limited card effect key missing")?.into(),duration,
                only_target:flag(v,"_onlyToTarget")?,target:crate::nodes::role(&v["_targetType"],"limited card target")?,only_in_hand:flag(v,"_filterIsInHand")?,manual_state:(v["_manuallyChangeCardState"]=="RESPAWNING").then_some(3)})
        },
        "CreateBuffToCharacterInSpecifiedArea"=>{
            if flag(v,"_specifyByGridColumn")? {return Err("specified-area card effect column input unavailable".into());}
            let raw=crate::nodes::prefab_buff_of_template_json(&v["_buffData"])?;
            let bound=crate::nodes::with_bound_owner_side(false,||crate::component::bind_buff(&raw,bb,false,true))?
                .ok_or("specified-area card effect must retain its actual Buff")?;
            Ok(Plan::Area{buff:crate::nodes::ChildBuff(std::sync::Arc::new(bound)),derived:flag(v,"_isDerivedBuff")?,
                ignore_trap:flag(v,"_ignoreTrap")?,ignore_token:flag(v,"_ignoreToken")?,exclude:flag(v,"_isExclude")?})
        },
        "AssignAbilityBlackboardFromOthers"=>{
            if v["_useSnapshotAbilityAsTarget"]==true||["_sourceBBKeys","_targetBBKeys"].iter().any(|k|v[*k].as_array().is_some_and(|v|!v.is_empty())){return Err("card ability board partial/snapshot copy unsupported".into());}
            Ok(Plan::CopyRemembered{source:crate::nodes::role(&v["_sourceType"],"card copy source")?,source_ability:v["_sourceAbilityName"].as_str().ok_or("card copy source ability")?.into(),target:crate::nodes::role(&v["_targetType"],"card copy target")?,target_ability:v["_targetAbilityName"].as_str().ok_or("card copy target ability")?.into(),host:v["_useSourceHost"]==true})
        },
        "SetCharacterInfoToAbilityBlackboardAsKey"=>{
            if v["_infoType"]!="UNIQUE_ID"{return Err("character info requires UNIQUE_ID".into());}
            Ok(Plan::RememberCard{owner:crate::nodes::role(&v["_sourceType"],"card storage owner")?,target:crate::nodes::role(&v["_targetType"],"card storage target")?,ability:v["_abilityName"].as_str().filter(|s|!s.is_empty()).ok_or("card storage ability")?.into(),value:v["_value"].as_f64().filter(|v|v.is_finite()).ok_or("card storage value")?})
        },
        "FinishCardBuffByKeyInAbilityBlackboard"=>{
            if v["_infoType"]!="UNIQUE_ID"{return Err("card release requires UNIQUE_ID".into());}
            Ok(Plan::ReleaseRemembered{owner:crate::nodes::role(&v["_sourceType"],"card release owner")?,ability:v["_abilityName"].as_str().ok_or("card release ability")?.into(),key:v["_cardBuffKey"].as_str().ok_or("card release key")?.into()})
        },
        "CreateDeckBuff" => {
            // [STUB CreateDeckBuff] DEVOURED removes exactly this Character's
            // real card from deployment until an authored finish releases it.
            let d=&v["_deckBuff"];
            if d["cardEffectType"]!="DEVOURED"||d["lifeType"]!="ALL_THE_TIME"||v["_onlyToTarget"]!=true
                ||["_randomOneDeckCard","_filterIsInHand","_exceptTokenAndTrap","_onlyTokenAndTrap","_excludeTarget"].iter().any(|k|v[*k]==true)
                ||d["buff"]["templateKey"]!="empty" {return Err("CreateDeckBuff unsupported effect/lifetime/filter".into());}
            Ok(Plan::PersistentLock{target:crate::nodes::role(&v["_target"],"deck target")?,key:String::new()})
        },
        "CreateCardBuffMarkInAbilityBlackboard" => {
            // 10d1190: _infoType 0 keys by charId, 1 by UInt2Str(uniqueId).
            // Only the uniqueId board (SetCharacterInfoToAbilityBlackboardAsKey)
            // is hosted.
            if v["_infoType"]!="UNIQUE_ID" {return Err("card buff mark requires UNIQUE_ID".into());}
            let life=crate::native_card_misc::Life::from_name(v["_lifeType"].as_str().ok_or("card buff mark lifeType source absent")?)?;
            let key=if flag(v,"_useCardBuffKey")?{Some(v["_cardBuffKey"].as_str().ok_or("card buff mark cardBuffKey source absent")?.to_owned())}else{None};
            Ok(Plan::MarkRemembered{source:crate::nodes::role(&v["_sourceType"],"card buff mark source")?,
                ability:v["_abilityName"].as_str().ok_or("card buff mark ability source absent")?.to_owned(),
                life,ratio:flag(v,"_isRatio")?,key,only_in_hand:flag(v,"_filterIsInHand")?,
                max_stack:flag(v,"_enableMaxStackCount")?,stack_max:crate::nodes::bbref("max_stack_cnt",bb),runtime:crate::native_card_misc::compile(bb)})
        },
        "CreateCardBuff" => {
            let life=crate::native_card_misc::Life::from_name(v["_lifeType"].as_str().ok_or("CreateCardBuff lifeType source absent")?)?;
            let empty=flag(v,"_donotInheritBlackboard")?;
            let key=if flag(v,"_useCardBuffKey")?{Some(v["_cardBuffKey"].as_str().ok_or("CreateCardBuff cardBuffKey source absent")?.to_owned())}else{None};
            Ok(Plan::NativeCardBuff{target:crate::nodes::role(&v["_target"],"CreateCardBuff target")?,life,ratio:flag(v,"_isRatio")?,key,only_in_hand:flag(v,"_filterIsInHand")?,empty,
                max_stack:flag(v,"_enableMaxStackCount")?,stack_max:crate::nodes::bbref("max_stack_cnt",bb),runtime:crate::native_card_misc::compile(bb)})
    }
        "LegionModeOnlyAssignCardCntToBB" => {
            if v["_cardLibraryType"] != "USING" {
                return Err("Legion card-count alternate library unavailable".into());
            }
            let key = v["_cardKey"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or("Legion card-count output missing")?;
            Ok(Plan::Count {
                slot: crate::nodes::rt_index(key)
                    .ok_or("Legion card-count runtime output missing")?,
                card: v["_cardId"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .ok_or("Legion card-count id missing")?
                    .into(),
                only_in_hand: flag(v, "_onlyInHand")?,
            })
        }
        "LegionModeOnlyGainGold" => {
            let fallback = v["_goldNum"]
                .as_i64()
                .ok_or("Legion gold default missing")?;
            let value = if flag(v, "_loadFromBlackboard")? {
                let key = v["_goldNumKey"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .ok_or("Legion gold key missing")?;
                crate::nodes::rt_index(key)
                    .map(BbRef::Rt)
                    .unwrap_or_else(|| {
                        BbRef::Lit(bb(key).filter(|x| x.is_finite()).map(|x| x as f32))
                    })
            } else {
                BbRef::Lit(None)
            };
            Ok(Plan::Gold { value, fallback })
        }
        "LegionModeOnlyGainTrap" => {
            if v["_gainToCardType"] != "USING"
                || flag(v, "_releaseDiscardBeforeFind")?
                || flag(v, "_extraCheckOnlyUseOnceList")?
            {
                return Err("Legion trap discard/alternate-library branch unavailable".into());
            }
            let key = strings("token_key")
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    v["_tokenKey"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                })
                .ok_or("Legion trap token_key missing")?;
            Ok(Plan::Trap {
                key,
                once: flag(v, "_onlyUseOnce")?,
            })
        }
        _ => Err(format!("casting card unknown node {class}")),
    }
}

/// Complete, small native declarations used by Legion's gained trap. The
/// passive body has no action nodes: its real flags/immunities are still
/// bound by the ordinary PassiveBuffAbility path.
pub(crate) fn token_assets() -> &'static Value {
    static DATA: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_casting_legion_tokens.json"))
            .expect("casting Legion trap source")
    })
}
pub(crate) fn token_template(key: &str) -> Option<&'static crate::prefab::TemplateInfo> {
    static DATA: std::sync::OnceLock<
        std::collections::BTreeMap<String, crate::prefab::TemplateInfo>,
    > = std::sync::OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_value(token_assets()["templates"].clone())
            .expect("casting Legion trap templates")
    })
    .get(key)
}
pub(crate) fn empty_main_skill(key: &str) -> bool {
    let Some(raw) = token_assets()["skills"].get(key) else {
        return false;
    };
    let Some(comps) = raw["components"].as_array() else {
        return false;
    };
    let Some(cast) = comps.iter().find(|c| c["class"] == "CastSkill") else {
        return false;
    };
    let Some(empty) = comps.iter().find(|c| c["class"] == "EmptyAbility") else {
        return false;
    };
    let f = &cast["fields"];
    // [STUB CastSkill+EmptyAbility] This full authored main skill is an
    // empty ability shell, not a missing effect or a fabricated SkillData.
    // Its absent table level cannot change any payload or override a mode.
    comps.iter().all(|c| {
        matches!(
            c["class"].as_str(),
            Some("CastSkill" | "EmptyAbility" | "AutoLoadBoxRange" | "AdvancedSelector")
        )
    }) && f["_defaultModeIndex"] == -1
        && f["_attackBlackboardModeIndex"] == -1
        && f["_extraAbilities"].as_array().is_some_and(Vec::is_empty)
        && f["_extraAttackBlackboardModeIndices"]
            .as_array()
            .is_some_and(Vec::is_empty)
        && empty["fields"]["_selector"].is_null()
        && empty["fields"].get("_buffs").is_none()
        && empty["fields"].get("_actions").is_none()
}
pub(crate) fn compile_passive_token(
    data: &crate::data::GameData,
    level: &crate::data::Level,
    key: &str,
    raw: &Value,
) -> Result<crate::enemy_casting_tokens::Plan, String> {
    use crate::{
        data::{Cell, PredefinedInst},
        enemy_casting_tokens::Plan,
    };
    let comps = raw["components"]
        .as_array()
        .ok_or("passive card token components missing")?;
    let root = comps
        .iter()
        .find(|c| c["kind"] == "unit")
        .ok_or("passive card root missing")?;
    if root["class"] != "Trap"
        || comps.iter().any(|c| {
            !matches!(
                c["class"].as_str(),
                Some(
                    "Trap"
                        | "UnitMode"
                        | "EmptyActiveAbility"
                        | "AutoLoadBoxRange"
                        | "AdvancedSelector"
                        | "NeverTrigger"
                        | "PassiveBuffAbility"
                )
            )
        })
    {
        return Err("passive token unrelated component contract unavailable".into());
    }
    let passives = comps
        .iter()
        .filter(|c| c["class"] == "PassiveBuffAbility")
        .collect::<Vec<_>>();
    if passives.is_empty() {
        return Err("passive token has no authored passive".into());
    }
    for passive in passives {
        for buff in passive["fields"]["_buffs"]
            .as_array()
            .ok_or("passive token buff list missing")?
        {
            let template = buff["templateKey"]
                .as_str()
                .ok_or("passive token template key missing")?;
            let info = token_template(template).ok_or("passive token complete template missing")?;
            if !info.kinds.is_empty()
                || info
                    .body
                    .as_ref()
                    .and_then(|b| b["eventToActions"].as_object())
                    .is_none_or(|m| !m.is_empty())
            {
                return Err("passive token nonempty actions need their own ordinary Host".into());
            }
        }
    }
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
    let template = crate::predefined::source_template(
        data,
        &declaration,
        raw,
        &level.character_runes,
        level.rune_map_data.as_ref(),
    )?;
    let build = root["fields"]["_buildCondition"]["buildableType"]
        .as_i64()
        .ok_or("passive token build mask missing")?;
    let advanced = root["fields"]["_buildCondition"]["advancedBuildableMask"]
        .as_i64()
        .ok_or("passive token advanced build mask missing")?;
    Ok(Plan {
        template,
        profile,
        declaration,
        build,
        advanced,
        food: None,
    })
}
