//! Original LevelBranchTrigger input and read-only readiness contract.
//! Bound to actual EnemySkill objects, but the EnemySkill/ability cast chain
//! remains refused. A successful readiness query is not a successful cast.
use crate::branch_runtime::BranchRuntime;
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use std::sync::OnceLock;

fn nullable_string<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> { Option::deserialize(d) }

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    #[serde(rename = "m_Enabled")]
    pub enabled: i32,
    #[serde(rename = "_isLoop")]
    pub is_loop: i32,
    #[serde(rename = "_branchId", deserialize_with = "nullable_string")]
    pub branch_id: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    pub prefab: String,
    pub path: String,
    #[serde(default, rename = "cid", alias = "path_id")]
    pub path_id: i64,
    pub component_ordinal: usize,
    pub settings: Settings,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog { pub schema: String, pub records: Vec<Input> }

pub fn catalog() -> &'static Catalog {
    static C: OnceLock<Catalog> = OnceLock::new();
    C.get_or_init(|| serde_json::from_str(crate::rule_data_str!("level_branch_triggers.json")).expect("original LevelBranchTrigger inputs"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub path_id: i64,
    pub is_loop: bool,
    default_id: Option<String>,
    /// Native m_branchId(+0x30), initially null until SetData.
    pub branch_id: Option<String>,
}

pub enum Controller<'a> { Absent, Present(Option<&'a BranchRuntime>) }

impl Plan {
    pub fn new(input: &Input) -> Result<Self, String> {
        if !matches!(input.settings.is_loop, 0 | 1) || !matches!(input.settings.enabled, 0 | 1) {
            return Err("LevelBranchTrigger invalid serialized boolean".into());
        }
        Ok(Self { path_id: input.path_id, is_loop: input.settings.is_loop != 0,
            default_id: input.settings.branch_id.clone(), branch_id: None })
    }

    ///  L40-49: base SetData first, then GetStringOrDefault with
    /// showWarning=false. Current81 base static29a0af8..29a0b70
    /// has no ordinary side effects. Each method's hotfix path is unhosted.
    pub fn set_data(&mut self, blackboard: Option<&Value>) -> Result<(), String> {
        let board = blackboard.filter(|v| !v.is_null()).ok_or("LevelBranchTrigger null Blackboard (0601269d)")?;
        let entries = board.as_array().ok_or("LevelBranchTrigger original Blackboard entries missing")?;
        let mut found = None;
        // TryGetString L42-63: first matching NONEMPTY valueStr;
        // empty/null entries do not prevent a later matching entry succeeding.
        for entry in entries {
            let key = entry["key"].as_str().ok_or("branch Blackboard key missing")?;
            if key != "branch_id" {
                // String.Compare(ignoreCase=true) requires its culture Host
                // for alternate spelling. Never treat such a possible match
                // as absent and silently use the serialized default.
                if !key.is_ascii() || key.bytes().any(|c| c.is_ascii_control()) || key.eq_ignore_ascii_case("branch_id") {
                    return Err("branch Blackboard key requires culture comparison Host".into());
                }
                continue;
            }
            match entry.get("valueStr") {
                Some(Value::String(s)) if !s.is_empty() => { found = Some(s.clone()); break; }
                Some(Value::String(_)) | Some(Value::Null) => {}
                _ => return Err("branch Blackboard original valueStr missing or invalid".into()),
            }
        }
        // GetStringOrDefault L38-42 writes default only on false.
        // Commit after the read succeeds; null/bad input leaves old state.
        self.branch_id = found.or_else(|| self.default_id.clone());
        Ok(())
    }

    ///  L43-70: no controller -> false; an existing controller
    /// with no scheduler is an error. Loop and nonloop use different queries.
    pub fn ready(&self, controller: Controller<'_>) -> Result<bool, String> {
        let scheduler = match controller {
            Controller::Absent => return Ok(false),
            Controller::Present(s) => s.ok_or("LevelBranchTrigger controller scheduler missing")?,
        };
        let id = self.branch_id.as_deref().ok_or("LevelBranchTrigger null branch dictionary key")?;
        // Scheduler/96; no allowSummonSpawnEnemy / job-completion
        // gate here, and neither query changes the phase cursor.
        Ok(if self.is_loop { scheduler.not_empty(id) } else { scheduler.has_next(id) })
    }

    /// /9f L43-44: +0x1d0 -> slot9 ->
    /// LevelBranchTrigger.get_isReadyToTrig (virtual-dispatch).
    pub fn search(&self, controller: Controller<'_>, _force: bool) -> Result<bool, String> { self.ready(controller) }
    pub fn check_target_in(&self, controller: Controller<'_>, _target: Option<crate::world::Uid>) -> Result<bool, String> { self.ready(controller) }

    ///  static29a2ea0..29a2f04: ordinary return keeps x0=0 from
    /// the absent hotfix pointer. C's void return type is not authoritative.
    pub fn target(&self) -> Option<crate::world::Uid> { None }
}

pub fn bind_reference(reference: &str, blackboard: Option<&Value>) -> Result<Plan, String> {
    let path = reference.strip_suffix("#LevelBranchTrigger").ok_or("not a LevelBranchTrigger reference")?;
    let mut records = catalog().records.iter().filter(|r| r.path == path);
    let input = records.next().ok_or("LevelBranchTrigger original object missing")?;
    if records.next().is_some() { return Err("LevelBranchTrigger ambiguous original component identity".into()); }
    let mut plan = Plan::new(input)?;
    // EnemySkill.AssignData L104-117: only a nonnull trigger AND
    // nonnull ESkillData.blackboard invoke virtual SetData. Explicit null
    // leaves m_branchId null on this fresh object; it does not load _branchId.
    // Missing JSON is unknown input, not evidence for that native null branch.
    match blackboard.ok_or("LevelBranchTrigger original ESkillData.blackboard missing")? {
        Value::Null => {}
        board => plan.set_data(Some(board))?,
    }
    Ok(plan)
}
