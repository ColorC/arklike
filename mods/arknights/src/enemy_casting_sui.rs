//! [STUB Act49sideBoss* / Act49sideSsttzSacrificeEnemy]
//! Literal handbook effects and serialized manager data. All recipients are
//! real units/cells; buffs, damage, summons and route updates keep their owners.
use crate::{
    data::{Cell, DamageType},
    fp::Fp,
    nodes::{BbRef, Role},
    world::Uid,
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::OnceLock,
};
pub(crate) fn assets() -> &'static Value {
    static D: OnceLock<Value> = OnceLock::new();
    D.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_casting_sui_assets.json"))
            .expect("Sui serialized manager fields")
    })
}
pub(crate) fn template_info(key: &str) -> Option<&'static crate::prefab::TemplateInfo> {
    static T: OnceLock<BTreeMap<String, crate::prefab::TemplateInfo>> = OnceLock::new();
    T.get_or_init(|| {
        serde_json::from_value(assets()["templates"].clone()).expect("Sui source templates")
    })
    .get(key)
}
pub(crate) const NODE_KINDS: &[&str] = &[
    "Act49sideBossRegisterDefaultSkillFocusGrid",
    "Act49sideBossRegistSelf",
    "Act49sideBossLevelCheckPartSealed",
    "Act49sideBossUpdateSkillFocusGrid",
    "Act49sideBossUpdateWarningEffect",
    "Act49sideBossFinishWarningEffect",
    "Act49sideBossLevelSummonHolderTrap",
    "Act49sideBossLevelClearHolderTrap",
    "Act49sideBossApplySkillDamage",
    "Act49sideBossEmitProjectileToSkillTargetPos",
    "Act49sideBossNoticeHeadSkillProjectileReached",
    "Act49sideBossSyncHPRatio",
    "Act49sideBossTailSetSummonEnemyInterval",
    "Act49sideBossTailChargeSummonCnt",
    "Act49sideBossLevelTriggerLevelFinish",
    "Act49SideWriteCharacter",
    "Act49sideEnemySheartCheckTriggerSkill",
    "Act49sideSsttzSacrificeEnemy",
    "BlockDamage",
    "FilterByBlackboardStrIsValue",
];
#[derive(Clone, Debug, Default)]
pub(crate) struct Part {
    pub uid: Option<Uid>,
    pub default: Option<Cell>,
    pub focus: Option<Cell>,
    pub warning: bool,
    pub holder: Option<Uid>,
    pub full_buff: Option<u32>,
    pub head: Option<Head>,
    pub damage: Fp,
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Head {
    pub main: Fp,
    pub dot: Fp,
    pub main_ep: Fp,
    pub dot_ep: Fp,
    pub duration: Fp,
    pub interval: Fp,
}
#[derive(Clone, Debug)]
pub(crate) struct Flame {
    pub owner: Uid,
    pub cells: Vec<Cell>,
    pub until: Fp,
    pub next: Fp,
    pub head: Head,
}
#[derive(Clone, Debug)]
pub(crate) struct Flight {
    pub owner: Uid,
    pub cell: Cell,
    pub at: Fp,
}
#[derive(Clone, Debug)]
pub(crate) struct Holder {
    pub template: usize,
    pub profile: crate::predefined::Profile,
    pub inst: crate::data::PredefinedInst,
}
#[derive(Default)]
pub(crate) struct State {
    pub parts: BTreeMap<String, Part>,
    pub sealed: BTreeSet<String>,
    pub flames: Vec<Flame>,
    pub flights: Vec<Flight>,
    pub holder: Option<Result<Holder, String>>,
    pub ratio: Option<Fp>,
    pub syncing: bool,
    pub triggers: BTreeSet<usize>,
    pub tail_interval: Option<Fp>,
    pub tail_jobs: Vec<(Fp, Uid)>,
    pub kill_at: Option<Fp>,
    pub finish_at: Option<Fp>,
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Plan {
    Default {
        owner: Role,
        part: String,
        cell: Cell,
    },
    Register {
        owner: Role,
        part: String,
        head: Option<Head>,
    },
    Sealed {
        part: String,
    },
    Focus {
        owner: Role,
        part: String,
    },
    Warning {
        part: String,
        show: bool,
    },
    Holder {
        owner: Role,
        part: String,
        show: bool,
    },
    Damage {
        owner: Role,
        part: String,
        dtype: DamageType,
        scale: Fp,
    },
    Breath {
        owner: Role,
    },
    Impact {
        owner: Role,
    },
    Sync {
        owner: Role,
    },
    TailInterval {
        value: Fp,
    },
    TailCharge {
        owner: Role,
        count: u32,
    },
    Finish {
        owner: Role,
        kill: Fp,
        end: Fp,
    },
    Write {
        owner: Role,
        value: String,
    },
    Ember {
        owner: Role,
    },
    Sacrifice {
        owner: Role,
    },
    Shield {
        source: Option<Role>,
        slot: Option<u8>,
        mask: Option<crate::damage_context::DamageMask>,
    },
    StrCheck {
        owner: Role,
        left: Option<String>,
        right: Option<String>,
        equal: bool,
        ignore_case: bool,
    },
}
fn role(v: &Value, k: &str) -> Result<Role, String> {
    crate::nodes::role(&v[k], k)
}
fn value<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v[k].as_str().filter(|s| !s.is_empty())
}
fn part(v: &Value, strings: &dyn Fn(&str) -> Option<String>) -> Result<String, String> {
    let k = value(v, "_partNameKey").unwrap_or("part_name");
    strings(k)
        .or_else(|| value(v, "_partName").map(str::to_string))
        .filter(|s| ["head", "tail", "left_hand", "right_hand"].contains(&s.as_str()))
        .ok_or("Sui part name missing".into())
}
fn number(bb: &dyn Fn(&str) -> Option<f64>, key: &str) -> Result<Fp, String> {
    bb(key)
        .filter(|x| x.is_finite())
        .map(Fp::from_data)
        .ok_or_else(|| format!("Sui authored {key} missing"))
}
fn grid(s: &str) -> Result<Cell, String> {
    let v = s
        .trim_matches(|c| c == '(' || c == ')')
        .split(',')
        .map(str::trim)
        .map(str::parse::<i32>)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "Sui default_pos malformed")?;
    if v.len() != 2 {
        return Err("Sui default_pos must be row,col".into());
    }
    Ok(Cell {
        row: v[0],
        col: v[1],
    })
}
pub(crate) fn compile(
    c: &str,
    v: &Value,
    bb: &dyn Fn(&str) -> Option<f64>,
    strings: &dyn Fn(&str) -> Option<String>,
) -> Result<Plan, String> {
    Ok(match c {
        "Act49sideBossRegisterDefaultSkillFocusGrid" => Plan::Default {
            owner: role(v, "_targetType")?,
            part: part(v, strings)?,
            cell: grid(
                &strings(value(v, "_defaultPosKey").ok_or("Sui default position key missing")?)
                    .ok_or("Sui default position absent")?,
            )?,
        },
        "Act49sideBossRegistSelf" => {
            let p = part(v, strings)?;
            let head = if p == "head" {
                Some(Head {
                    main: number(bb, "main_attack_atk_scale")?,
                    dot: number(bb, "dot_attack_atk_scale")?,
                    main_ep: number(bb, "main_attack_ele_atk_scale")?,
                    dot_ep: number(bb, "dot_attack_ele_atk_scale")?,
                    duration: number(bb, "dot_attack_duration")?,
                    interval: number(bb, "dot_attack_trigger_interval")?,
                })
            } else {
                None
            };
            Plan::Register {
                owner: role(v, "_targetType")?,
                part: p,
                head,
            }
        }
        "Act49sideBossLevelCheckPartSealed" => Plan::Sealed {
            part: part(v, strings)?,
        },
        "Act49sideBossUpdateSkillFocusGrid" => Plan::Focus {
            owner: role(v, "_targetType")?,
            part: part(v, strings)?,
        },
        "Act49sideBossUpdateWarningEffect" | "Act49sideBossFinishWarningEffect" => Plan::Warning {
            part: part(v, strings)?,
            show: c == "Act49sideBossUpdateWarningEffect",
        },
        "Act49sideBossLevelSummonHolderTrap" | "Act49sideBossLevelClearHolderTrap" => {
            Plan::Holder {
                owner: role(v, "_targetType")?,
                part: part(v, strings)?,
                show: c == "Act49sideBossLevelSummonHolderTrap",
            }
        }
        "Act49sideBossApplySkillDamage" => Plan::Damage {
            owner: role(v, "_targetType")?,
            part: part(v, strings)?,
            dtype: match v["_damageType"].as_str() {
                Some("PHYSICAL") => DamageType::Physical,
                Some("MAGICAL") => DamageType::Magical,
                Some("PURE") => DamageType::True,
                _ => return Err("Sui damage type missing".into()),
            },
            scale: bb("atk_scale").map(Fp::from_data).unwrap_or(Fp::from_data(
                v["_atkScale"].as_f64().ok_or("Sui atk scale missing")?,
            )),
        },
        "Act49sideBossEmitProjectileToSkillTargetPos" => {
            if !value(v, "_projectileKey")
                .is_some_and(|s| s.eq_ignore_ascii_case("projectile_enemy_suisho_firebreath"))
            {
                return Err("Sui head projectile source not extracted".into());
            }
            Plan::Breath {
                owner: role(v, "_targetType")?,
            }
        }
        "Act49sideBossNoticeHeadSkillProjectileReached" => Plan::Impact {
            owner: role(v, "_targetType")?,
        },
        "Act49sideBossSyncHPRatio" => Plan::Sync {
            owner: role(v, "_sourceType")?,
        },
        "Act49sideBossTailSetSummonEnemyInterval" => Plan::TailInterval {
            value: bb(value(v, "_intervalKey").unwrap_or("summon_interval"))
                .map(Fp::from_data)
                .unwrap_or(Fp::from_data(
                    v["_interval"]
                        .as_f64()
                        .ok_or("Sui summon interval missing")?,
                )),
        },
        "Act49sideBossTailChargeSummonCnt" => Plan::TailCharge {
            owner: role(v, "_targetType")?,
            count: (bb(value(v, "_scaleKey").unwrap_or("scale")).unwrap_or(1.)
                * v["_cnt"].as_i64().unwrap_or(1) as f64)
                .max(0.)
                .ceil() as u32,
        },
        "Act49sideBossLevelTriggerLevelFinish" => Plan::Finish {
            owner: role(v, "_sourceType")?,
            kill: Fp::from_data(
                v["_delayToKillAll"]
                    .as_f64()
                    .ok_or("Sui kill delay missing")?,
            ),
            end: Fp::from_data(
                v["_delayToFinishLevel"]
                    .as_f64()
                    .ok_or("Sui finish delay missing")?,
            ),
        },
        "Act49SideWriteCharacter" => Plan::Write {
            owner: role(v, "_targetType")?,
            value: value(v, "_tileType")
                .ok_or("Word tile type missing")?
                .to_string(),
        },
        "Act49sideEnemySheartCheckTriggerSkill" => Plan::Ember {
            owner: role(v, "_targetType")?,
        },
        "Act49sideSsttzSacrificeEnemy" => Plan::Sacrifice {
            owner: role(v, "_targetType")?,
        },
        "BlockDamage" => {
            if v["_useFixedValue"] == true
                || v["_filterApplyWay"] == true
            {
                return Err("casting shield requires its original dynamic HP pool branch".into());
            }
            Plan::Shield {
                source:if v["_useSource"]==true {Some(role(v,"_sourceType")?)}else{None},
                slot: if v["_useDynamicVar"] == true { Some(crate::nodes::rt_index("dynamic")
                    .ok_or("shield dynamic runtime slot absent")?) } else { None },
                mask: if v["_filterDamageType"] == true {
                    Some(crate::damage_context::DamageMask::parse(&v["_damageMask"])?)
                } else {
                    None
                },
            }
        }
        "FilterByBlackboardStrIsValue" => Plan::StrCheck {
            owner: role(v, "_targetType")?,
            left: strings(value(v, "_valueKey").ok_or("Sui string key missing")?),
            right: strings(
                value(v, "_valueKeyToCompare").ok_or("Sui string comparison key missing")?,
            ),
            equal: v["_checkIsEqual"] == true,
            ignore_case: v["_useOrdinalIgnoreCase"] == true,
        },
        _ => return Err(format!("Sui node {c} unsupported")),
    })
}
