//! `arknights.m1.battle-snapshot.v1` -- the only seam between out-of-battle
//! state and the battle core (m1-plan §2). Field names follow the native
//! `RoguelikeInput` / `BattleRoguelikeMeta` (rule-spec metadata) and the
//! server's player-character record (`charId`, `evolvePhase`, `level`,
//! `mainSkillLvl`, `potentialRank`, `favorPoint`, `currentEquip`).

use serde::{Deserialize, Serialize};

pub const SCHEMA: &str = "arknights.m1.battle-snapshot.v1";

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub schema: String,
    pub stage_id: String,
    pub level_id: String,
    #[serde(default)]
    pub replace_level_id: Option<String>,
    #[serde(default = "default_difficulty")]
    pub difficulty: String,
    pub roguelike_input: RoguelikeInput,
    pub squad: Vec<SquadChar>,
    #[serde(default)]
    pub deploy_script: Vec<DeployOrder>,
    /// Initial placement exclusions, independent of future replay operations.
    /// Absent preserves the historical script-influenced initialization.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initialization_deploy_script: Option<Vec<DeployOrder>>,
    /// Optional exact entity targets for replaying live UID operations.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub operation_targets: Vec<OperationTarget>,
    /// Manual skill casts (tick, charId); a cast waits until the skill is
    /// ready (C2 `SkillTrigger`).
    #[serde(default)]
    pub skill_script: Vec<SkillOrder>,
    /// Fan-content additional skill slots (`extra_skill.rs`); no vanilla
    /// battle carries any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_skills: Vec<crate::extra_skill::ExtraSkill>,
    /// Start / stop attempts of the additional slots (tick, charId, slot).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_skill_script: Vec<crate::extra_skill::ExtraSkillOrder>,
    /// Fan-content devices placed by the battle input (`device_work.rs`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub devices: Vec<crate::device_work::DeviceInput>,
    /// Player operations on devices (tick, id, op).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub device_script: Vec<crate::device_work::DeviceOrder>,
    /// Fan enemy rules by enemy key (`unit_rules.rs`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unit_rules: Vec<crate::unit_rules::UnitRuleSet>,
    /// Fan finish conditions (`finish_rules.rs`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub finish_rules: Vec<crate::finish_rules::FinishRule>,
    /// Fan buff rows held by operators of a character (`operator_buffs.rs`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub operator_buffs: Vec<crate::operator_buffs::OperatorBuffs>,
    /// Settlement statistics on request (`battle_stats.rs`): off, nothing is
    /// accumulated and summary carries no `operators.stats` / `flawless`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub battle_stats: bool,
    /// Server-decided hidden spawn groups (`action.hiddenGroup`) that are on.
    #[serde(default)]
    pub hidden_groups: Vec<String>,
    /// K1: retreat orders (tick, charId) inferred from a device record
    /// (`scripts/m1_calib.py`). The battle core has no retreat yet: an
    /// order is recorded as a `PlayerRetreat` refusal when its tick is reached.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retreat_script: Vec<RetreatOrder>,
    /// Battle UI button presses (tick, action), e.g. `START_CONFIRM`: the
    /// start button of the roguelike duel / deify choose stage
    /// (`GameMode.ReceiveUIBtnStartConfirm`, `roguelike_game_mode.rs`).
    /// A press waits until the button is enabled.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ui_script: Vec<UiOrder>,
    /// K3: the device's random spawn group draws (`m1_calib.py convert`),
    /// used by `random_k3::preprocess` instead of drawing (the native
    /// `s_randomRogueScheduler` stream is not reproducible from the seed).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub random_group_picks: Vec<RandomGroupPick>,
    /// `GameModeMeta.modeType` the battle ran under (`GameModeFactory.Create`
    ///  switches on it; 1 = RoguelikeGameMode). Absent: the level's
    /// own mode. 0 = DefaultGameMode: its `GetSchedulerPreprocessor`
    ///  is `DefaultSchedulerPreprocessor`, whose `DoPreprocess`
    ///  does nothing, so no random spawn group is drawn
    /// (`Scheduler::new_unprocessed`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_mode_type: Option<i64>,
    /// Timeout in ticks (30 per second).
    #[serde(default = "default_max_ticks")]
    pub max_ticks: u32,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationTarget {
    pub index: usize,
    pub script: String,
    pub tick: u32,
    pub char_id: String,
    pub uid: u32,
}

fn default_difficulty() -> String {
    "NORMAL".into()
}

fn default_max_ticks() -> u32 {
    30 * 60 * 20
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoguelikeInput {
    #[serde(default)]
    pub outer_buffs: Vec<serde_json::Value>,
    #[serde(default)]
    pub relic_buffs: Vec<serde_json::Value>,
    #[serde(default)]
    pub extra_buffs: Vec<serde_json::Value>,
    pub hp: i64,
    pub max_hp: i64,
    /// None preserves missing source input; native inputShield cannot invent0.
    #[serde(default,skip_serializing_if="Option::is_none")]
    pub shield: Option<i64>,
    pub meta: BattleRoguelikeMeta,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BattleRoguelikeMeta {
    #[serde(default)]
    pub topic_id: String,
    pub seed: i32,
    /// DoPreprocess enumerates this native Dictionary in insertion order.
    /// A generic serde_json::Map sorts its keys and changes mixed-box draws.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub box_info: Option<OrderedBoxInfo>,
    /// Transport only: retains native dictionary enumeration through a generic
    /// JSON Value round trip. Raw native input needs no extra field.
    #[serde(default)]
    pub box_info_order: Option<Vec<String>>,
    /// Native fields remain lossless; initial-life production consumes zoneType.
    /// An absent field remains unknown rather than becoming a normal-zone tag.
    #[serde(flatten)]
    pub rest: serde_json::Map<String, serde_json::Value>,
}

/// Preserve this dictionary's sequence without changing JSON ordering globally.
/// Values remain lossless until the scheduler validates its actual operands.
#[derive(Clone, Debug)]
pub struct OrderedBoxInfo(pub Vec<(String, serde_json::Value)>);

impl<'de> Deserialize<'de> for OrderedBoxInfo {
    fn deserialize<D: serde::Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = OrderedBoxInfo;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("the native boxInfo dictionary")
            }
            fn visit_map<M: serde::de::MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
                let mut entries = Vec::new();
                while let Some((key, value)) = map.next_entry::<String, serde_json::Value>()? {
                    if entries.iter().any(|(k, _)| k == &key) {
                        return Err(serde::de::Error::custom("duplicate boxInfo key"));
                    }
                    entries.push((key, value));
                }
                Ok(OrderedBoxInfo(entries))
            }
        }
        de.deserialize_map(Visitor)
    }
}

impl Serialize for OrderedBoxInfo {
    fn serialize<S: serde::Serializer>(&self, ser: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut map = ser.serialize_map(Some(self.0.len()))?;
        for (key, value) in &self.0 {
            map.serialize_entry(key, value)?;
        }
        map.end()
    }
}

impl BattleRoguelikeMeta {
    pub fn retained_boxes(&self) -> Result<Option<Vec<(String, i64)>>, String> {
        if self.rest.contains_key("boxInfo") {
            return Err("boxInfo must use the ordered metadata field".into());
        }
        if self.box_info.is_none() && self.box_info_order.is_some() {
            return Err("boxInfoOrder supplied without boxInfo".into());
        }
        self.box_info.as_ref().map(|boxes| {
            let entries = if let Some(order) = &self.box_info_order {
                if order.len() != boxes.0.len() || order.iter().enumerate().any(|(i, key)| order[..i].contains(key)) {
                    return Err("boxInfoOrder is not a permutation of boxInfo".into());
                }
                order.iter().map(|key| boxes.0.iter().find(|(k, _)| k == key)
                    .ok_or_else(|| "boxInfoOrder is not a permutation of boxInfo".to_string())).collect::<Result<Vec<_>, _>>()?
            } else {
                boxes.0.iter().collect()
            };
            entries.into_iter().map(|(key, value)| {
            if key.starts_with('$') {
                return Err(format!("boxInfo contains unread input marker {key}"));
            }
            let n = value.as_i64().ok_or_else(|| format!("boxInfo count for {key} is not an Int32"))?;
            i32::try_from(n).map_err(|_| format!("boxInfo count for {key} is outside Int32"))?;
            Ok((key.clone(), n))
            }).collect()
        }).transpose()
    }
}

impl Serialize for BattleRoguelikeMeta {
    fn serialize<S: serde::Serializer>(&self, ser: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut map = ser.serialize_map(None)?;
        map.serialize_entry("topicId", &self.topic_id)?;
        map.serialize_entry("seed", &self.seed)?;
        if let Some(boxes) = &self.box_info {
            map.serialize_entry("boxInfo", boxes)?;
            let order = self.box_info_order.clone().unwrap_or_else(|| boxes.0.iter().map(|(k, _)| k.clone()).collect());
            map.serialize_entry("boxInfoOrder", &order)?;
        } else if let Some(order) = &self.box_info_order {
            map.serialize_entry("boxInfoOrder", order)?;
        }
        for (key, value) in &self.rest {
            map.serialize_entry(key, value)?;
        }
        map.end()
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SquadChar {
    pub char_id: String,
    pub evolve_phase: usize,
    pub level: i64,
    #[serde(default = "one")]
    pub main_skill_lvl: usize,
    /// Native `BattleCharacterData.mainSkillIndex` (m_squad `skillIndex`):
    /// -1 (or null) deploys the operator without a main skill
    /// ([`NO_SKILL`]).
    #[serde(default, deserialize_with = "de_skill_index", serialize_with = "ser_skill_index")]
    pub skill_index: usize,
    #[serde(default)]
    pub potential_rank: i64,
    #[serde(default)]
    pub favor_point: i64,
    #[serde(default)]
    pub current_equip: Option<String>,
    /// K1: the native `BattleCharacterData.attributes` the battle reads
    /// (device record, `rogue-collect.md` 3.5: already folded with
    /// potential, trust, module and the roguelike char-attribute rows).
    /// When present the operator's base attributes are these values
    /// instead of the table interpolation, and the roguelike
    /// char-attribute rows are not added again as buffs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub battle_attributes: Option<BattleAttributes>,
}

/// K1 `BattleCharacterData.attributes` (`AttributesData`), the
/// items M1 reads. Float items come from the device record's
/// `raw_attrs` (`m_rawData`, ObscuredFP, verified against
/// BattleCharacterData 280/280).
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BattleAttributes {
    pub max_hp: f64,
    pub atk: f64,
    pub def: f64,
    pub magic_resistance: f64,
    pub cost: i64,
    pub block_cnt: i64,
    pub attack_speed: f64,
    pub base_attack_time: f64,
    #[serde(default)]
    pub sp_recovery_per_sec: Option<f64>,
    /// K4 (`2`): `attributes.respawnTime` (ObscuredInt
    /// seconds, potentials and in-run effects included).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub respawn_time: Option<i64>,
}

fn one() -> usize {
    1
}

/// `skill_index` of an operator deployed without a main skill (native
/// mainSkillIndex -1). Out of every `skills` array, so the skill lookups
/// (`character_table[..]["skills"][i]`) find nothing.
pub const NO_SKILL: usize = 1 << 20;

fn de_skill_index<'de, D: serde::Deserializer<'de>>(d: D) -> Result<usize, D::Error> {
    Ok(match Option::<i64>::deserialize(d)? {
        Some(i) if i >= 0 => i as usize,
        _ => NO_SKILL,
    })
}

fn ser_skill_index<S: serde::Serializer>(v: &usize, s: S) -> Result<S::Ok, S::Error> {
    if *v == NO_SKILL { s.serialize_i64(-1) } else { s.serialize_u64(*v as u64) }
}

pub use td_core::data::Direction;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UiOrder {
    pub tick: u32,
    pub action: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeployOrder {
    pub tick: u32,
    pub char_id: String,
    pub row: i32,
    pub col: i32,
    pub direction: Direction,
}

/// K3: the member of random spawn group `group` of (`wave`, `fragment`)
/// the device kept; `action` indexes the fragment's level `actions`.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RandomGroupPick {
    pub wave: usize,
    pub fragment: usize,
    pub group: String,
    pub action: usize,
}

/// K1 retreat order.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RetreatOrder {
    pub tick: u32,
    pub char_id: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillOrder {
    pub tick: u32,
    pub char_id: String,
}

impl Snapshot {
    pub fn from_json(text: &str) -> Result<Self, String> {
        let snap: Snapshot = serde_json::from_str(text).map_err(|e| format!("snapshot: {e}"))?;
        if snap.schema != SCHEMA {
            return Err(format!("snapshot schema {} != {SCHEMA}", snap.schema));
        }
        Ok(snap)
    }

    /// Level actually loaded (`replaceLevelId` wins when present).
    pub fn effective_level_id(&self) -> &str {
        self.replace_level_id.as_deref().unwrap_or(&self.level_id)
    }
}
