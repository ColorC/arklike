//! [STUB Act29SideManager] Scene conditions read shared live manager state.
//! The audio node writes the same state used by passive mode and attribute
//! graphs; absent systems are false, never a guessed permanent mood.
//! [STUB Act35SideBattleManager] Crystal cells and counts share actual writer nodes.
//! [STUB CheckHasUnitInRange] Live sides, Buff marks and authored circle radii.
//! [STUB AssignGoldToBlackboard/CheckCurrentTileKey] Current run currency and root tile.
use crate::{
    nodes::{BbRef, Op, Role},
    prefab::TemplateInfo,
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::OnceLock,
};

pub(crate) fn template_info(key: &str) -> Option<&'static TemplateInfo> {
    static DATA: OnceLock<BTreeMap<String, TemplateInfo>> = OnceLock::new();
    DATA.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("enemy_environment_tile_condition_templates.json"))
        .expect("environment templates")
    })
    .get(key)
}
pub(crate) const NODE_KINDS: &[&str] = &[
    "Act35SideCheckIfOnGemsTile",
    "Act35SideAssignGemsCountToBlackboard",
    "Act35SideSummonGems",
    "Act35SideSummonLinkGem",
    "Act35SideEliminateGems",
    "Loop",
    "Act31SideDeathPolluteTile",
    "CreateTileBindingGlobalBuff",
    "RoguelikeShowToastRL05",
    "CheckHasUnitInRange",
    "AssignGoldToBlackboard",
    "CheckCurrentTileKey",
    "CheckContainsEnvSystem",
    "Act29SideCheckCurrentAudioType",
    "Act29SideSwitchCurretnAudioType",
];
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Plan {
    HasUnit {
        at: Role,
        radius: BbRef,
        fallback: f32,
        side: Option<u8>,
        buff: Option<String>,
        exclude: bool,
    },
    Gold {
        out: u8,
    },
    StealGold,
    TileKey {
        at: Role,
        keys: Vec<String>,
        exclude: bool,
    },
    GemsOn {
        key: String,
        at: Role,
        exclude_link: bool,
        not: bool,
    },
    GemsCount {
        key: String,
        at: Role,
        exclude_link: bool,
        out: u8,
        max: BbRef,
        fallback: f32,
    },
    GemsWrite {
        key: String,
        at: Role,
        kind: Option<String>,
    },
    Loop {
        count: BbRef,
        fallback: f32,
        body: Vec<Op>,
        stop_on_success: bool,
    },
    DeathPollute {
        at: Role,
        radius: BbRef,
        fallback: f32,
        amount: BbRef,
    },
    TileGlobal {
        source: Role,
        at: Role,
        prefab: String,
        key: String,
        range: String,
        speed: BbRef,
    },
    Contains(String),
    Audio {
        key: String,
        value: String,
    },
    SwitchAudio {
        key: String,
        opposite: bool,
        value: BbRef,
        text: Option<String>,
    },
}
#[derive(Default)]
pub struct State {
    pub gold: Option<u32>,
    pub(crate) balloon_forces:
        BTreeMap<(u32, u32, String, bool), (crate::data::Cell, crate::fp::Fp)>,
    pub(crate) pollution_environment: bool,
    pub(crate) gems: BTreeMap<String, BTreeMap<(i32, i32), Gem>>,
    pub(crate) globals: BTreeMap<String, TileGlobal>,
    pub present: BTreeSet<String>,
    pub audio: BTreeMap<String, String>,
}
impl State {
    pub(crate) fn from_snapshot(snap: &crate::snapshot::Snapshot) -> Result<Self, String> {
        let gold = snap
            .roguelike_input
            .meta
            .rest
            .get("gold")
            .map(|v| {
                v.as_u64()
                    .and_then(|v| u32::try_from(v).ok())
                    .ok_or("current run gold must be a nonnegative integer")
            })
            .transpose()?;
        Ok(Self {
            gold,
            ..Default::default()
        })
    }
}
#[derive(Clone, Debug)]
pub(crate) struct Gem {
    pub kind: String,
    pub source: u32,
}
pub(crate) struct TileGlobal {
    pub cells: BTreeMap<(i32, i32), u32>,
    pub shared: Option<(String, crate::fp::Fp)>,
    pub target_side: i64,
    pub spec: u32,
    pub held: BTreeMap<u32, u32>,
}
fn operand(v: &Value, key: &str, bb: &dyn Fn(&str) -> Option<f64>) -> BbRef {
    v[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(|s| crate::nodes::bbref_live(s, bb))
        .unwrap_or(BbRef::Lit(None))
}
fn numeric(v: &Value, key: &str) -> Result<f32, String> {
    v[key]
        .as_f64()
        .filter(|x| x.is_finite())
        .map(|v| v as f32)
        .ok_or_else(|| format!("environment numeric {key} missing"))
}
pub(crate) fn gameplay_toast(v: &Value) -> bool {
    v["$type"].as_str().is_some_and(|s| {
        s.split('+').last().and_then(|s| s.split(',').next()) == Some("RoguelikeShowToastRL05")
    }) && v["_toastTypeRL05"] == "GOLD_STEAL"
}
fn text(v: &Value, key: &str) -> Result<String, String> {
    v[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| format!("environment node {key} missing"))
}
pub(crate) fn compile(
    class: &str,
    v: &Value,
    bb: &dyn Fn(&str) -> Option<f64>,
    strings: &dyn Fn(&str) -> Option<String>,
) -> Result<Plan, String> {
    Ok(match class {
        "CheckHasUnitInRange" => {
            if v["_checkRangeId"] == true || v["_checkRadius"] != true {
                return Err("CheckHasUnitInRange requires the authored circle branch".into());
            }
            let fallback = if let Some(raw) = v["_radius"]["_serializedValue"].as_i64() {
                crate::fp::Fp::from_raw(raw).to_f64() as f32
            } else {
                numeric(v, "_radius")?
            };
            let side = if v["_checkSideType"] == true {
                Some(match v["_targetSide"].as_str() {
                    Some("ALLY") => 1,
                    Some("ENEMY") => 2,
                    Some("NEUTRAL") => 4,
                    _ => return Err("CheckHasUnitInRange side missing".into()),
                })
            } else {
                None
            };
            Plan::HasUnit {
                at: crate::nodes::role(&v["_targetType"], class)?,
                radius: operand(v, "_radiusKey", bb),
                fallback,
                side,
                buff: if v["_checkContainsBuff"] == true {
                    Some(text(v, "_buffKey")?)
                } else {
                    None
                },
                exclude: v["_excludeTarget"] == true,
            }
        }
        "RoguelikeShowToastRL05" if gameplay_toast(v) => Plan::StealGold,
        "AssignGoldToBlackboard" => Plan::Gold {
            out: crate::nodes::rt_index(&text(v, "_blackboardKey")?)
                .ok_or("gold output RT slot missing")?,
        },
        "CheckCurrentTileKey" => Plan::TileKey {
            at: crate::nodes::role(&v["_targetType"], class)?,
            keys: v["_tileKey"]
                .as_array()
                .ok_or("tile keys missing")?
                .iter()
                .map(|v| {
                    v.as_str()
                        .map(str::to_owned)
                        .ok_or_else(|| "tile key malformed".to_string())
                })
                .collect::<Result<_, _>>()?,
            exclude: v["_isExclude"] == true,
        },
        "Act35SideCheckIfOnGemsTile" => Plan::GemsOn {
            key: text(v, "_envSystemKey")?,
            at: crate::nodes::role(&v["_targetType"], class)?,
            exclude_link: v["_excludeLinkGems"] == true,
            not: v["_checkNotOn"] == true,
        },
        "Act35SideAssignGemsCountToBlackboard" => Plan::GemsCount {
            key: text(v, "_envSystemKey")?,
            at: crate::nodes::role(&v["_targetType"], class)?,
            exclude_link: v["_excludeLinkGems"] == true,
            out: crate::nodes::rt_index(&text(v, "_blackboardKey")?)
                .ok_or("gems count output RT missing")?,
            max: operand(v, "_maxCountKey", bb),
            fallback: numeric(v, "_maxCount")?,
        },
        "Act35SideSummonGems" | "Act35SideSummonLinkGem" | "Act35SideEliminateGems" => {
            Plan::GemsWrite {
                key: text(v, "_envSystemKey")?,
                at: crate::nodes::role(&v["_targetType"], class)?,
                kind: match class {
                    "Act35SideEliminateGems" => None,
                    "Act35SideSummonLinkGem" => Some("Link".into()),
                    _ => Some(text(v, "_gemsType")?),
                },
            }
        }
        "Loop" => {
            if v["_useMappingList"] == true {
                return Err("Loop key mappings require their mapping Host".into());
            }
            let body = crate::nodes::compile_list(&v["_loopBody"], bb, strings)?;
            // [STUB Loop] Literal repeated Buff grants/revocations. Other
            // control-flow bodies retain an explicit unsupported branch.
            if body
                .iter()
                .any(|op| !matches!(op, Op::CreateBuff { .. } | Op::FinishDerivedById { .. }))
            {
                return Err("Loop non-Buff body not supported by this literal Host".into());
            }
            Plan::Loop {
                count: operand(v, "_loopCntKey", bb),
                fallback: numeric(v, "_loopCnt")?,
                body,
                stop_on_success: v["_stopWhenPreviousSucceed"] == true,
            }
        }
        "Act31SideDeathPolluteTile" => Plan::DeathPollute {
            at: crate::nodes::role(&v["_sourceType"], class)?,
            radius: crate::nodes::bbref_live("range_radius", bb),
            fallback: numeric(v, "_rangeRadius")?,
            amount: crate::nodes::bbref_live("extra_value", bb),
        },
        "CreateTileBindingGlobalBuff" => Plan::TileGlobal {
            source: crate::nodes::role(&v["_abilitySource"], class)?,
            at: crate::nodes::role(&v["_selectorTarget"], class)?,
            prefab: text(v, "_globalBuffPrefabKey")?,
            key: text(v, "_globalBuffKey")?,
            range: strings("range_id").ok_or("tile global ability range_id missing")?,
            speed: crate::nodes::bbref_live("attack_speed", bb),
        },
        "CheckContainsEnvSystem" => Plan::Contains(text(v, "_envSysKey")?),
        "Act29SideCheckCurrentAudioType" => {
            let value = text(v, "_audioType")?;
            if !matches!(value.as_str(), "None" | "Enthusiastic" | "Depressed") {
                return Err(format!("unknown audio type {value}"));
            }
            Plan::Audio {
                key: text(v, "_evnSysKey")?,
                value,
            }
        }
        "Act29SideSwitchCurretnAudioType" => Plan::SwitchAudio {
            key: text(v, "_evnSysKey")?,
            opposite: v["_switchToOposite"] == true,
            value: crate::nodes::bbref_live(&text(v, "_typeKey")?, bb),
            text: strings(&text(v, "_typeKey")?),
        },
        _ => return Err(format!("environment node {class} unsupported")),
    })
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{attributes::Attr, battle::Battle, event::NullSink, fp::Fp};
    pub(super) fn field(key: &str, audio: bool) -> (Battle<NullSink>, u32) {
        field_with_gold(key, audio, None)
    }
    pub(super) fn field_with_gold(
        key: &str,
        audio: bool,
        gold: Option<u32>,
    ) -> (Battle<NullSink>, u32) {
        field_with_setup(key, audio, gold, |_, _| {})
    }
    pub(super) fn field_with_setup(
        key: &str,
        audio: bool,
        gold: Option<u32>,
        setup: impl FnOnce(&mut Battle<NullSink>, usize),
    ) -> (Battle<NullSink>, u32) {
        let members: Value = serde_json::from_str(include_str!(
            "../../ak_game/fixtures/text_enemy_environment_tile_condition_hosts_members.json"
        ))
        .unwrap();
        let row = members["component_objects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["enemy"] == key)
            .unwrap();
        let level = row["level"].as_str().unwrap();
        let topic = format!(
            "rogue_{}",
            level.split("/RO").nth(1).unwrap().chars().next().unwrap()
        );
        let mut snap =
            crate::c10e_tests::snap(&topic, "environment_text", &serde_json::json!(level));
        if let Some(gold) = gold {
            snap.roguelike_input
                .meta
                .rest
                .insert("gold".into(), serde_json::json!(gold));
        }
        let mut b =
            Battle::new(crate::c10e_tests::data().unwrap(), &snap, NullSink, false).unwrap();
        if audio {
            assert!(b
                .init_tile_condition_environment("env_008_act29side_audio_type_switcher")
                .unwrap());
        }
        let ti = b.level.enemies.iter().position(|t| t.key == key).unwrap();
        let (wi, fi, ai, route) = b
            .level
            .waves
            .iter()
            .enumerate()
            .find_map(|(wi, w)| {
                w.fragments.iter().enumerate().find_map(|(fi, f)| {
                    f.actions
                        .iter()
                        .enumerate()
                        .find(|(_, a)| a.enemy == Some(ti))
                        .map(|(ai, a)| (wi, fi, ai, a.route))
                })
            })
            .unwrap();
        setup(&mut b, route);
        b.spawn_enemy(ti, route, Fp::ZERO, Fp::ZERO, (wi, fi, ai));
        let e = *b.live_enemies.last().unwrap();
        b.world.mover[e as usize] = None;
        (b, e)
    }
    pub(super) fn tick(b: &mut Battle<NullSink>, e: u32) {
        for _ in 0..35 {
            b.frame += 1;
            b.play_time += b.dt;
            b.tick_buffs(e);
        }
    }
    pub(super) fn audio(b: &mut Battle<NullSink>, v: f32) {
        let actions = serde_json::json!([{"$type":"Torappu.Battle.Action.Nodes+Act29SideSwitchCurretnAudioType, Assembly-CSharp","_evnSysKey":"env_008_act29side_audio_type_switcher","_switchToOposite":false,"_typeKey":"type"}]);
        let ops = crate::nodes::compile_tile_actions(
            &actions,
            &|k| (k == "type").then_some(v as f64),
            &|_| None,
        )
        .unwrap();
        assert!(b.run_list(&Default::default(), &ops));
    }
    #[test]
    // TEXT enemy_1371_ltnflu buff.attack_speed/move_speed/def "激昂变奏、低沉变奏" change only their real recipients and restore at audio end.
    fn audio_attributes_follow_the_real_switch_node() {
        let (mut b, e) = field("enemy_1371_ltnflu", true);
        let speed = b.world.attrs[e as usize].get(Attr::MoveSpeed);
        let aspd = b.world.attrs[e as usize].get(Attr::AttackSpeed);
        let atk = b.world.attrs[e as usize].get(Attr::Atk);
        tick(&mut b, e);
        assert_eq!(b.world.attrs[e as usize].get(Attr::MoveSpeed), speed);
        audio(&mut b, 1.);
        tick(&mut b, e);
        assert_eq!(
            b.world.attrs[e as usize].get(Attr::AttackSpeed),
            aspd + Fp::from_int(50)
        );
        assert!(
            (b.world.attrs[e as usize].get(Attr::MoveSpeed) - speed.mul(Fp::from_int(2))).abs()
                < Fp::from_data(0.001)
        );
        audio(&mut b, 2.);
        tick(&mut b, e);
        assert_eq!(
            b.world.attrs[e as usize].get(Attr::AttackSpeed),
            aspd - Fp::from_int(50)
        );
        assert!(
            (b.world.attrs[e as usize].get(Attr::Atk) - atk.mul(Fp::from_data(1.2))).abs()
                < Fp::from_data(0.001)
        );
        audio(&mut b, 0.);
        tick(&mut b, e);
        assert_eq!(b.world.attrs[e as usize].get(Attr::MoveSpeed), speed);
        assert_eq!(b.world.attrs[e as usize].get(Attr::Atk), atk);
    }
    #[test]
    // TEXT enemy_1372_ltntpt switchMode "在激昂变奏下，攻击变为法术伤害"
    // TEXT enemy_1373_ltnhor switchMode "在激昂变奏下，攻击变为法术伤害"
    // TEXT enemy_1375_ltnclr switchMode "在沉郁变奏下，攻击力大幅度提升"
    // TEXT enemy_1377_ltnclo switchMode "在沉郁变奏下，攻击力大幅度提升"
    fn all_four_mode_callers_switch_and_restore() {
        for key in [
            "enemy_1372_ltntpt",
            "enemy_1373_ltnhor",
            "enemy_1375_ltnclr",
            "enemy_1377_ltnclo",
        ] {
            let (mut b, e) = field(key, true);
            // Keep the numerical mood check controlled: remove independent
            // accumulating attack talents through the ordinary Buff exit path.
            for id in b.buffs.by_owner[e as usize].clone() {
                if !b.buffs.spec_of(id).key.starts_with("enemy_act29side[") {
                    b.remove_buff(id, "text_control_other_talents");
                }
            }
            tick(&mut b, e);
            let base_atk = b.world.attrs[e as usize].get(Attr::Atk);
            let base_speed = b.world.attrs[e as usize].get(Attr::MoveSpeed);
            let chosen = if key == "enemy_1372_ltntpt" || key == "enemy_1373_ltnhor" {
                1.
            } else {
                2.
            };
            audio(&mut b, chosen);
            tick(&mut b, e);
            assert_eq!(
                b.world.comp[e as usize].as_ref().unwrap().mode,
                1,
                "{key} {:?}",
                b.refused
            );
            let atk_scale = if chosen == 1. { 1. } else { 2.5 };
            let speed_scale = if chosen == 1. { 2. } else { 0.7 };
            assert!(
                (b.world.attrs[e as usize].get(Attr::Atk) - base_atk.mul(Fp::from_data(atk_scale)))
                    .abs()
                    < Fp::from_data(0.001),
                "{key} attack"
            );
            assert!(
                (b.world.attrs[e as usize].get(Attr::MoveSpeed)
                    - base_speed.mul(Fp::from_data(speed_scale)))
                .abs()
                    < Fp::from_data(0.001),
                "{key} speed"
            );
            audio(&mut b, 0.);
            tick(&mut b, e);
            assert_eq!(b.world.comp[e as usize].as_ref().unwrap().mode, 0, "{key}");
            b.finish_unit(e, None, "text_exit");
            tick(&mut b, e);
            assert!(!b
                .buffs
                .contains_enabled(e, "enemy_act29side[buff_enthu]", None));
            assert!(!b
                .buffs
                .contains_enabled(e, "enemy_act29side[buff_depressed]", None));
        }
    }
    #[test]
    // TEXT enemy_10033_cnvbsk mode.INVISIBLE "平时不攻击，失去隐匿时反击"
    // TEXT enemy_10033_cnvbsk_2 mode.INVISIBLE "平时不攻击，失去隐匿时反击"
    // TEXT enemy_10034_cnvsax mode.INVISIBLE "平时不攻击，失去隐匿时反击"
    // TEXT enemy_10034_cnvsax_2 mode.INVISIBLE "平时不攻击，失去隐匿时反击"
    // TEXT enemy_10035_cnvdnc_2 mode.INVISIBLE "失去隐匿时攻击范围扩大"
    fn invisible_condition_is_live_for_all_five_callers() {
        for key in [
            "enemy_10033_cnvbsk",
            "enemy_10033_cnvbsk_2",
            "enemy_10034_cnvsax",
            "enemy_10034_cnvsax_2",
            "enemy_10035_cnvdnc_2",
        ] {
            let (mut b, e) = field(key, false);
            let mut hidden = crate::buff::BuffSpec::simple(
                "text_invisible",
                crate::buff::SourceKind::EnemyTalent,
                None,
                vec![],
            );
            hidden.abnormal = crate::buff::ABN_INVISIBLE;
            hidden.native_abnormal_flags = Ok(1 << 9);
            let hidden = b.buffs.register(hidden);
            b.add_buff(hidden, e, Some(e));
            assert!(b.native_buff_any_flag(e, &[9]).unwrap());
            assert_eq!(
                b.world.comp[e as usize].as_ref().unwrap().mode,
                0,
                "{key} hidden"
            );
            // Ordinary reveal immunity suppresses every actual producer,
            // including the enemy's own innate invisibility Buff.
            let mut reveal = crate::buff::BuffSpec::simple(
                "text_reveal",
                crate::buff::SourceKind::EnemyTalent,
                Some(Fp::from_data(0.5)),
                vec![],
            );
            reveal.abnormal_immune = crate::buff::ABN_INVISIBLE;
            reveal.native_abnormal_immune = Ok(1 << 9);
            let reveal = b.buffs.register(reveal);
            b.add_buff(reveal, e, Some(e));
            assert!(!b.native_buff_any_flag(e, &[9]).unwrap());
            assert_eq!(
                b.world.comp[e as usize].as_ref().unwrap().mode,
                1,
                "{key} revealed {:?}",
                b.refused
            );
            tick(&mut b, e);
            assert!(b.native_buff_any_flag(e, &[9]).unwrap());
            assert_eq!(
                b.world.comp[e as usize].as_ref().unwrap().mode,
                0,
                "{key} hidden restored"
            );
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tile_tests {
    use super::tests::{field, tick};
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        battle::Battle,
        data::{Cell, DamageType},
        event::{NullSink, Side},
        fp::Fp,
        systems::nodes::Ctx,
    };
    fn at(b: &mut Battle<NullSink>, u: u32, c: Cell) {
        b.world.pos[u as usize] = crate::route::centre(c);
        b.world.motion[u as usize].current_tile = Some(c);
    }
    fn unit(b: &mut Battle<NullSink>, side: Side, c: Cell) -> u32 {
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(100000);
        raw[Attr::AttackSpeed.idx()] = Fp::from_int(100);
        let u = b
            .world
            .spawn(side, 1, crate::route::centre(c), AttrSet::new(raw));
        b.world.motion[u as usize].current_tile = Some(c);
        b.buffs.ensure_owner(u);
        u
    }
    fn gem(b: &mut Battle<NullSink>, u: u32, c: Cell, kind: Option<&str>) {
        at(b, u, c);
        let class = match kind {
            None => "Act35SideEliminateGems",
            Some("Link") => "Act35SideSummonLinkGem",
            _ => "Act35SideSummonGems",
        };
        let actions = serde_json::json!([{"$type":format!("Torappu.Battle.Action.Nodes+{class}, Assembly-CSharp"),"_envSystemKey":"env_017_act35side","_targetType":"TARGET","_gemsType":kind}]);
        let ops = crate::nodes::compile_tile_actions(&actions, &|_| None, &|_| None).unwrap();
        assert!(b.run_list(
            &Ctx {
                target: Some(u),
                ..Default::default()
            },
            &ops
        ));
        let entry = b.enemy_environment_tiles.gems["env_017_act35side"].get(&(c.row, c.col));
        assert_eq!(entry.map(|g| g.source), kind.map(|_| u));
    }
    #[test]
    // TEXT enemy_10018_sgrobh gems "位于结晶上时进行超远距离攻击"
    // TEXT enemy_10018_sgrobh_2 gems "位于结晶上时进行超远距离攻击"
    fn gems_root_condition_and_link_exclusion_follow_actual_tile_writes() {
        for key in ["enemy_10018_sgrobh", "enemy_10018_sgrobh_2"] {
            let (mut b, e) = field(key, false);
            b.init_tile_condition_environment("env_017_act35side")
                .unwrap();
            let c = Cell { row: 1, col: 1 };
            at(&mut b, e, c);
            let far = unit(&mut b, crate::event::Side::Ally, Cell { row: 1, col: 7 });
            let reachable = |b: &mut Battle<NullSink>| {
                let ti = b.world.enemy[e as usize].unwrap().template as usize;
                let mode = b.world.comp[e as usize].as_ref().unwrap().mode;
                let mut selector = b.level.enemies[ti].comp.attack_tag_selectors[&mode].clone();
                // Isolate the authored range from the independent two-target cap.
                selector.max = usize::MAX;
                b.find_selector_targets(e, e, &selector, &[])
                    .unwrap()
                    .contains(&far)
            };
            tick(&mut b, e);
            assert_eq!(b.world.comp[e as usize].as_ref().unwrap().mode, 0);
            assert!(!reachable(&mut b));
            gem(&mut b, e, c, Some("Link"));
            tick(&mut b, e);
            assert_eq!(b.world.comp[e as usize].as_ref().unwrap().mode, 0);
            gem(&mut b, e, c, Some("Polluted"));
            tick(&mut b, e);
            assert_eq!(
                b.world.comp[e as usize].as_ref().unwrap().mode,
                1,
                "{key} {:?}",
                b.refused
            );
            assert!(
                reachable(&mut b),
                "{key} crystal range must select the distant actual ally"
            );
            at(&mut b, e, Cell { row: 1, col: 2 });
            tick(&mut b, e);
            assert_eq!(b.world.comp[e as usize].as_ref().unwrap().mode, 0);
            gem(&mut b, e, c, None);
            tick(&mut b, e);
            assert_eq!(b.world.comp[e as usize].as_ref().unwrap().mode, 0);
        }
    }
    #[test]
    // TEXT enemy_10020_sgcat gems.gems/max_target/atk/max_hp "根据场上结晶的数量，提升自身一定攻击力和生命值（有上限）"
    fn gems_count_updates_real_stacks_attributes_cap_and_revokes_on_removal() {
        let (mut b, e) = field("enemy_10020_sgcat", false);
        b.init_tile_condition_environment("env_017_act35side")
            .unwrap();
        let atk = b.world.attrs[e as usize].get(Attr::Atk);
        let hp = b.world.attrs[e as usize].get(Attr::MaxHp);
        let mut cells = vec![];
        for row in 0..b.level.height {
            for col in 0..b.level.width {
                cells.push(Cell { row, col });
            }
        }
        assert!(cells.len() > 41);
        for &c in cells.iter().take(4) {
            gem(&mut b, e, c, Some("Polluted"));
        }
        tick(&mut b, e);
        assert_eq!(b.world.attrs[e as usize].get(Attr::Atk), atk);
        gem(&mut b, e, cells[4], Some("Link"));
        tick(&mut b, e);
        assert_eq!(b.world.attrs[e as usize].get(Attr::Atk), atk);
        gem(&mut b, e, cells[4], Some("Polluted"));
        tick(&mut b, e);
        assert_eq!(
            b.world.attrs[e as usize].get(Attr::Atk),
            atk + Fp::from_int(100)
        );
        assert_eq!(
            b.world.attrs[e as usize].get(Attr::MaxHp),
            hp + Fp::from_int(2000)
        );
        for &c in cells.iter().skip(5).take(36) {
            gem(&mut b, e, c, Some("Polluted"));
        }
        tick(&mut b, e);
        assert_eq!(
            b.world.attrs[e as usize].get(Attr::Atk),
            atk + Fp::from_int(800)
        );
        assert_eq!(
            b.world.attrs[e as usize].get(Attr::MaxHp),
            hp + Fp::from_int(16000)
        );
        assert_eq!(b.world.comp[e as usize].as_ref().unwrap().mode, 1);
        for &c in &cells[..41] {
            gem(&mut b, e, c, None);
        }
        tick(&mut b, e);
        assert_eq!(b.world.attrs[e as usize].get(Attr::Atk), atk);
        assert_eq!(b.world.attrs[e as usize].get(Attr::MaxHp), hp);
        assert_eq!(b.world.comp[e as usize].as_ref().unwrap().mode, 0);
        b.finish_unit(e, None, "text_exit");
        tick(&mut b, e);
        assert!(!b.buffs.contains_enabled(e, "enemy_sgcat[count]", None));
    }
    #[test]
    // TEXT enemy_1390_dhsbr Passive.extra_value "被击倒后对田地造成病害污染；位于受病害污染的田地上时隐匿"
    // TEXT enemy_1390_dhsbr_2 Passive.extra_value "被击倒后对田地造成病害污染；位于受病害污染的田地上时隐匿"
    // TEXT enemy_1392_dhshld Passive.extra_value "被击倒后对田地造成病害污染"
    // TEXT enemy_1392_dhshld_2 Passive.extra_value "被击倒后对田地造成病害污染"
    fn death_pollution_centers_on_actual_blocker_and_invisibility_revokes_on_leave() {
        for key in [
            "enemy_1390_dhsbr",
            "enemy_1390_dhsbr_2",
            "enemy_1392_dhshld",
            "enemy_1392_dhshld_2",
        ] {
            for blocked in [false, true] {
                let (mut b, e) = field(key, false);
                b.init_tile_condition_environment("env_010_act31side_pollute")
                    .unwrap();
                let own = Cell { row: 1, col: 1 };
                let block = Cell { row: 1, col: 4 };
                at(&mut b, e, own);
                for c in [own, block] {
                    let i = (c.row * b.level.width + c.col) as usize;
                    b.level.tiles[i].height_type = 0;
                }
                let amount = if key.contains("dhsbr") { 5 } else { 15 };
                if key.contains("dhsbr") {
                    b.enemy_casting_tile_add_pollution(own, Fp::ZERO, 1, true)
                        .unwrap();
                    tick(&mut b, e);
                    assert!(b
                        .buffs
                        .contains_enabled(e, "enemy_dhsbr_passive[invis]", None));
                    at(&mut b, e, block);
                    tick(&mut b, e);
                    assert!(!b
                        .buffs
                        .contains_enabled(e, "enemy_dhsbr_passive[invis]", None));
                    at(&mut b, e, own);
                    b.enemy_casting_tile_add_pollution(own, Fp::ZERO, -1, true)
                        .unwrap();
                }
                let ally = unit(&mut b, Side::Ally, block);
                if blocked {
                    b.world.blocked_by[e as usize] = Some(ally);
                }
                b.deal_damage(
                    ally,
                    e,
                    Fp::from_int(10000000),
                    DamageType::True,
                    Fp::ZERO,
                    Fp::ZERO,
                );
                let center = if blocked { block } else { own };
                assert_eq!(
                    b.enemy_casting_tile_pollution(center),
                    amount,
                    "{key} blocked={blocked} {:?}",
                    b.refused
                );
                assert_eq!(
                    b.enemy_casting_tile_pollution(if blocked { own } else { block }),
                    0
                );
            }
        }
    }
    #[test]
    // TEXT enemy_2048_smgrd BlackFog.attack_speed/range_id "持续在自身周围8格生成国度，大幅降低其中我方单位的攻击速度"
    // TEXT enemy_2049_smgrd2 BlackFog.attack_speed/range_id "国度" uses its own authored x-3 range and the same -50 allied penalty.
    fn dominion_is_tile_bound_persistent_source_owned_and_clears_at_global_release() {
        for key in ["enemy_2048_smgrd", "enemy_2049_smgrd2"] {
            let (mut b, e) = field(key, false);
            let c = Cell { row: 2, col: 2 };
            at(&mut b, e, c);
            let a = unit(&mut b, Side::Ally, c);
            let ally = unit(&mut b, Side::Ally, Cell { row: 2, col: 3 });
            let friend = unit(&mut b, Side::Enemy, c);
            b.root_tile_changed_event(e);
            b.sync_environment_tile_globals();
            assert_eq!(
                b.world.attrs[a as usize].get(Attr::AttackSpeed),
                Fp::from_int(50),
                "{key} {:?}",
                b.refused
            );
            assert_eq!(
                b.world.attrs[ally as usize].get(Attr::AttackSpeed),
                Fp::from_int(50)
            );
            assert_eq!(
                b.world.attrs[friend as usize].get(Attr::AttackSpeed),
                Fp::from_int(100)
            );
            assert!(b.buffs.contains_enabled(a, "[g]rogue_3_blackfog", Some(e)));
            let far = Cell {
                row: 0,
                col: b.level.width - 1,
            };
            at(&mut b, ally, far);
            b.sync_environment_tile_globals();
            assert_eq!(
                b.world.attrs[ally as usize].get(Attr::AttackSpeed),
                Fp::from_int(100)
            );
            let moved = Cell {
                row: 2,
                col: (b.level.width - 2).max(5),
            };
            at(&mut b, e, moved);
            b.root_tile_changed_event(e);
            assert_eq!(
                b.world.attrs[a as usize].get(Attr::AttackSpeed),
                Fp::from_int(50)
            );
            b.clear_tile_global("[g]rogue_3_blackfog");
            tick(&mut b, a);
            assert_eq!(
                b.world.attrs[a as usize].get(Attr::AttackSpeed),
                Fp::from_int(100)
            );
            assert!(!b.buffs.contains_enabled(a, "[g]rogue_3_blackfog", None));
        }
    }
    #[test]
    // TEXT rogue_3_relic_fight_33/BlackFog "处于【国度】中的敌方单位攻击速度-30" includes real enemy-produced tiles with zero random-tile count.
    fn relic_enemy_penalty_shares_enemy_produced_dominion_and_releases_with_it() {
        let (mut b, e) = field("enemy_2048_smgrd", false);
        b.clear_tile_global("[g]rogue_3_blackfog");
        let p = crate::relic_global_remaining_spatial::plan(
            "rogue_3_blackfog[random_tile]",
            &crate::relic::Bb::parse(&serde_json::json!({"cnt":0,"attack_speed":-50.,"rogue_3_blackfog[enemy].attack_speed":-30.})).unwrap(),
            crate::relic::Selector::default(),
        ).unwrap();
        b.install_relic_spatial(&p);
        assert!(b.relic_selected_tiles(&p.key).is_empty());
        let c = Cell {row:2,col:2};
        at(&mut b,e,c);
        let ally = unit(&mut b,Side::Ally,c);
        let enemy = unit(&mut b,Side::Enemy,c);
        b.root_tile_changed_event(e);
        b.tick_relic_spatial();
        b.sync_environment_tile_globals();
        assert!(b.relic_selected_tiles(&p.key).contains(&c));
        assert_eq!(b.world.attrs[ally as usize].get(Attr::AttackSpeed),Fp::from_int(50));
        assert_eq!(b.world.attrs[enemy as usize].get(Attr::AttackSpeed),Fp::from_int(70));
        let outside = Cell {row:0,col:b.level.width-1};
        at(&mut b,enemy,outside);
        b.tick_relic_spatial();
        b.sync_environment_tile_globals();
        assert_eq!(b.world.attrs[enemy as usize].get(Attr::AttackSpeed),Fp::from_int(100));
        at(&mut b,enemy,c);
        b.tick_relic_spatial();
        b.sync_environment_tile_globals();
        assert_eq!(b.world.attrs[enemy as usize].get(Attr::AttackSpeed),Fp::from_int(70));
        b.remove_relic_tile_host(&p.key);
        assert_eq!(b.world.attrs[enemy as usize].get(Attr::AttackSpeed),Fp::from_int(100));
        assert_eq!(b.world.attrs[ally as usize].get(Attr::AttackSpeed),Fp::from_int(50));
        b.clear_tile_global("[g]rogue_3_blackfog");
        b.tick_relic_spatial();
        assert!(b.relic_selected_tiles(&p.key).is_empty());
        assert_eq!(b.world.attrs[ally as usize].get(Attr::AttackSpeed),Fp::from_int(100));
        assert_eq!(b.world.attrs[enemy as usize].get(Attr::AttackSpeed),Fp::from_int(100));
    }
    #[test]
    // TEXT enemy_10020_sgcat gems.CheckEnemySkillAffecting "根据场上结晶的数量提升自身" mode change waits for the owner's actual skill and resumes after its interruption.
    fn gems_mode_waits_for_real_skill_lifetime_instead_of_cancelling_it() {
        let (mut b, e) = field("enemy_10020_sgcat", false);
        b.init_tile_condition_environment("env_017_act35side")
            .unwrap();
        let ti = b.world.enemy[e as usize].unwrap().template as usize;
        let mut author = b.level.enemies[ti].clone();
        author.prefab = "enemy_2026_syudg".into();
        author.skills_raw.clear();
        author.talent_bb.clear();
        let p = crate::prefab::get().enemy(&author.prefab).unwrap();
        let path = p
            .comps
            .iter()
            .find(|c| c.path.ends_with("/Charge") && c.class == "ActiveBuffAbility")
            .unwrap()
            .path
            .clone();
        let plan = crate::enemy_casting_buff::compile_component(&author, &path).unwrap();
        b.level.enemies[ti].skills = vec![crate::enemy_skill::EnemySkillImpl::CastingBuff {
            plan: std::sync::Arc::new(plan),
        }];
        assert!(b.casting_start(e, 0, None));
        let mut n = 0;
        for row in 0..b.level.height {
            for col in 0..b.level.width {
                if n < 25 {
                    gem(&mut b, e, Cell { row, col }, Some("Polluted"));
                    n += 1;
                }
            }
        }
        tick(&mut b, e);
        assert_eq!(b.world.comp[e as usize].as_ref().unwrap().mode, 0);
        assert!(!b.enemy_casting_held.casts.is_empty());
        b.enemy_casting_interrupt(e, None);
        tick(&mut b, e);
        assert_eq!(b.world.comp[e as usize].as_ref().unwrap().mode, 1);
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod remaining_tests {
    use super::tests::{field, field_with_gold, tick};
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        battle::Battle,
        data::Cell,
        event::{NullSink, Side},
        fp::Fp,
        systems::nodes::Ctx,
    };
    fn unit(b: &mut Battle<NullSink>, side: Side, pos: (Fp, Fp)) -> u32 {
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(100000);
        raw[Attr::AttackSpeed.idx()] = Fp::from_int(100);
        let u = b.world.spawn(side, 1, pos, AttrSet::new(raw));
        b.buffs.ensure_owner(u);
        u
    }
    fn mark(b: &mut Battle<NullSink>, u: u32, key: &str) -> u32 {
        let spec = b.buffs.register(crate::buff::BuffSpec::simple(
            key,
            crate::buff::SourceKind::EnemyTalent,
            None,
            vec![],
        ));
        b.add_buff(spec, u, Some(u)).unwrap()
    }
    #[test]
    // TEXT enemy_10121_uasnip ExtraPowerListener.radius_1/radius_2 "周围有我方单位或矿工游击队时被干扰，无法进行远程攻击；受到指挥官指令时干扰范围缩小"
    fn sniper_reads_actual_side_marker_and_command_reverts_both_radius_thresholds() {
        let (mut b, e) = field("enemy_10121_uasnip", false);
        for u in b.world.registered_units.clone() {
            if u != e {
                b.world.pos[u as usize] = (Fp::from_int(1000), Fp::from_int(1000));
            }
        }
        b.world.pos[e as usize] = (Fp::from_int(2), Fp::from_int(2));
        let allowed = |b: &Battle<NullSink>| {
            b.buffs
                .contains_enabled(e, "uasnip_no_ally_nearby_able_attack", None)
        };
        tick(&mut b, e);
        assert!(allowed(&b), "{:?}", b.refused);
        let a = unit(&mut b, Side::Ally, (Fp::from_data(3.5), Fp::from_int(2)));
        tick(&mut b, e);
        assert!(!allowed(&b));
        b.world.pos[a as usize].0 = Fp::from_data(3.501);
        tick(&mut b, e);
        assert!(allowed(&b));
        let command = mark(&mut b, e, "enemy_uacomd_extra_power");
        b.world.pos[a as usize].0 = Fp::from_int(3);
        tick(&mut b, e);
        assert!(allowed(&b));
        b.world.pos[a as usize].0 = Fp::from_data(2.5);
        tick(&mut b, e);
        assert!(!allowed(&b));
        b.world.pos[a as usize].0 = Fp::from_int(1000);
        unit(&mut b, Side::Enemy, (Fp::from_data(2.1), Fp::from_int(2)));
        let n = unit(&mut b, Side::Neutral, (Fp::from_data(2.1), Fp::from_int(2)));
        tick(&mut b, e);
        assert!(allowed(&b));
        let m = mark(&mut b, n, "enemy_mcreep_self_mark");
        tick(&mut b, e);
        assert!(!allowed(&b));
        b.remove_buff(m, "text_marker_left");
        tick(&mut b, e);
        assert!(allowed(&b));
        b.world.pos[a as usize].0 = Fp::from_int(3);
        b.remove_buff(command, "text_command_end");
        tick(&mut b, e);
        assert!(!allowed(&b));
        b.world.pos[a as usize].0 = Fp::from_int(1000);
        tick(&mut b, e);
        assert!(allowed(&b));
    }
    #[test]
    // TEXT enemy_2106_dyremy GetPower.coin_base/atk/max_hp/max_stack_cnt "持有的源石锭越多，怪葫芦的生命值和攻击力越高"
    fn gold_input_adds_fifteen_percent_per_three_ingots_caps_ten_and_cleans() {
        let (base, e0) = field_with_gold("enemy_2106_dyremy", false, Some(0));
        let atk = base.world.attrs[e0 as usize].get(Attr::Atk);
        let hp = base.world.attrs[e0 as usize].get(Attr::MaxHp);
        for (gold, scale) in [(2, 1.), (9, 1.45), (90, 2.5)] {
            let (mut b, e) = field_with_gold("enemy_2106_dyremy", false, Some(gold));
            assert!(
                (b.world.attrs[e as usize].get(Attr::Atk) - atk.mul(Fp::from_data(scale))).abs()
                    < Fp::from_data(0.01),
                "gold={gold} {:?}",
                b.refused
            );
            assert!(
                (b.world.attrs[e as usize].get(Attr::MaxHp) - hp.mul(Fp::from_data(scale))).abs()
                    < Fp::from_data(0.01)
            );
            b.finish_unit(e, None, "text_death");
            tick(&mut b, e);
            assert!(!b
                .buffs
                .contains_enabled(e, "enemy_dyremy_t[attri_up]", None));
        }
    }
    #[test]
    // TEXT enemy_2106_dyremy GetPower.tile_end/GOLD_STEAL "进入保护目标后偷取一定源石锭"
    // RoguelikeShowToastRL05.Execute (RVA ) only shows the toast:
    // the in-battle RoguelikeInput.meta.gold stays the battle-start value;
    // the exit is recorded for settlement as rogue_thief_reach_exit.
    fn thief_exit_requires_the_actual_end_tile_and_keeps_battle_input_gold() {
        for end in [false, true] {
            let (mut b, e) = field_with_gold("enemy_2106_dyremy", false, Some(9));
            let c = Cell { row: 1, col: 1 };
            b.world.pos[e as usize] = crate::route::centre(c);
            b.world.motion[e as usize].current_tile = Some(c);
            let i = (c.row * b.level.width + c.col) as usize;
            b.level.tiles[i].key = if end { "tile_end" } else { "tile_road" }.into();
            b.enemy_escape(e);
            assert_eq!(b.current_run_gold(), Some(9));
            let exits = b
                .extra_battle_info
                .iter()
                .filter(|((_, k), _)| k == "rogue_thief_reach_exit")
                .map(|(_, v)| *v)
                .sum::<i64>();
            assert_eq!(exits, if end { 1 } else { 0 });
            assert!(!b.refused.iter().any(|(_, r)| r.contains("gold steal")), "{:?}", b.refused);
        }
        let (mut b, e) = field_with_gold("enemy_2106_dyremy", false, Some(0));
        let c = Cell { row: 1, col: 1 };
        b.world.motion[e as usize].current_tile = Some(c);
        let i = (c.row * b.level.width + c.col) as usize;
        b.level.tiles[i].key = "tile_end".into();
        b.enemy_escape(e);
        assert_eq!(b.current_run_gold(), Some(0));
    }
    #[test]
    // TEXT RoguelikeShowToastRL05 GOLD_STEAL "偷取源石锭": the toast node reads no gold, so a missing gold input is not a steal-side refusal (AssignGoldToBlackboard still refuses on its own read).
    fn gold_steal_toast_needs_no_current_gold_input() {
        let (mut b, e) = field("enemy_2106_dyremy", false);
        let c = Cell { row: 1, col: 1 };
        b.world.pos[e as usize] = crate::route::centre(c);
        b.world.motion[e as usize].current_tile = Some(c);
        let i = (c.row * b.level.width + c.col) as usize;
        b.level.tiles[i].key = "tile_end".into();
        b.enemy_escape(e);
        assert_eq!(b.current_run_gold(), None);
        let exits = b
            .extra_battle_info
            .iter()
            .filter(|((_, k), _)| k == "rogue_thief_reach_exit")
            .map(|(_, v)| *v)
            .sum::<i64>();
        assert_eq!(exits, 1);
        assert!(!b.refused.iter().any(|(_, r)| r.contains("gold steal")), "{:?}", b.refused);
        // The AssignGoldToBlackboard refusal itself is asserted by
        // missing_current_gold_is_explicit_at_the_normal_passive_start.
    }
    #[test]
    // TEXT RoguelikeShowToastRL05 GOLD_STEAL "偷取源石锭": succeeding toast leaves RoguelikeInput.meta.gold (RVA ) and the gold-scaled talent unchanged; outside a roguelike mode the node fails (RVA L55-58).
    fn steal_toast_leaves_battle_input_gold_and_requires_roguelike_mode() {
        let (mut b, e) = field_with_gold("enemy_2106_dyremy", false, Some(9));
        let atk = b.world.attrs[e as usize].get(Attr::Atk);
        let plan = Plan::StealGold;
        let cx = crate::systems::nodes::Ctx { target: Some(e), ..Default::default() };
        assert!(b.execute_environment_tile_node(&cx, &plan).unwrap());
        assert_eq!(b.current_run_gold(), Some(9));
        assert_eq!(b.world.attrs[e as usize].get(Attr::Atk), atk);
        b.topic_id.clear();
        assert!(!b.execute_environment_tile_node(&cx, &plan).unwrap());
    }
    #[test]
    // TEXT AssignGoldToBlackboard gold "持有的源石锭" absent input refuses instead of assigning zero or succeeding.
    fn missing_current_gold_is_explicit_at_the_normal_passive_start() {
        let (b, _) = field("enemy_2106_dyremy", false);
        assert!(
            b.refused
                .iter()
                .any(|(_, r)| r.contains("current run gold input missing")),
            "{:?}",
            b.refused
        );
    }
    fn move_to(b: &mut Battle<NullSink>, e: u32, c: Cell) {
        b.world.pos[e as usize] = crate::route::centre(c);
        assert!(b.update_enemy_current_tile(e, true));
    }
    fn force_value(b: &mut Battle<NullSink>, e: u32, buff: u32, value: f64) {
        let actions = serde_json::json!([{"$type":"Torappu.Battle.Action.Nodes+AssignBuffBlackboard, Assembly-CSharp","_targetType":"TARGET","_blackboardKey":"force","_valueKey":"value","_buffKey":"enemy_nsheat[passive]","_buffKeyAssignFrom":null,"_useCurBuffBB":false,"_assignString":false,"_defaultValue":0.,"_assignFirstBuff":true,"_checkAssignToBuffSource":false,"_assignToBuffSourceType":"TARGET","_assignToMainBuff":false}]);
        let ops = crate::nodes::compile_tile_actions(
            &actions,
            &|k| (k == "value").then_some(value),
            &|_| None,
        )
        .unwrap();
        assert!(b.run_list(
            &Ctx {
                buff: Some(buff),
                target: Some(e),
                source: Some(e),
                ..Default::default()
            },
            &ops
        ));
    }
    fn buoyancy_buff(b: &Battle<NullSink>, e: u32) -> u32 {
        b.buffs.by_owner[e as usize].iter().copied().find(|&id| {
            let inst = b.buffs.insts[id as usize];
            !inst.finished && b.buffs.spec_of(id).key == "enemy_nsheat[passive]"
                && b.buffs.spec_of(id).graph.is_some()
        }).unwrap()
    }
    fn buoyancy_birth(key: &str, on_balloon: bool) -> (Battle<NullSink>, u32) {
        super::tests::field_with_setup(key, false, None, |b, route| {
            let a = Cell { row: 1, col: 1 };
            let c = Cell { row: 1, col: 2 };
            b.plans[route].as_mut().unwrap().start = crate::route::centre(a);
            for (cell, balloon) in [(a, on_balloon), (c, true)] {
                let tile = &mut b.level.tiles[(cell.row * b.level.width + cell.col) as usize];
                tile.key = if balloon { "tile_balloon" } else { "tile_road" }.into();
                tile.kind = crate::data::TileKind::Plain;
                tile.height_type = 0;
                tile.buildable = 3;
            }
        })
    }
    #[test]
    // TEXT enemy_10150_nsheat/enemy_10150_nsheat_2 Passive.force "处于可浮空区块时，提供1层浮力" starts at birth and ends with the actual source Buff.
    fn buoyancy_birth_non_balloon_entry_and_source_removal_use_the_normal_passive() {
        for key in ["enemy_10150_nsheat", "enemy_10150_nsheat_2"] {
            for on_balloon in [false, true] {
                let (mut b, e) = buoyancy_birth(key, on_balloon);
                let buff = buoyancy_buff(&b, e);
                let held = b.enemy_environment_tiles.balloon_forces.iter()
                    .filter(|((id, _, _, _), _)| *id == buff).collect::<Vec<_>>();
                assert_eq!(held.len(), usize::from(on_balloon), "{key}");
                if on_balloon {
                    assert_eq!(*held[0].1, (Cell { row: 1, col: 1 }, Fp::ONE));
                    assert_eq!(b.enemy_casting_tiles.balloons[&(1, 1)].up, Fp::ONE);
                }
                // Match the ordinary Units phase before the first movement.
                b.tick_buffs(e);
                assert!(b.buffs.insts[buff as usize].enabled);
                move_to(&mut b, e, Cell { row: 1, col: 2 });
                b.root_tile_changed_event(e);
                b.root_tile_changed_event(e);
                assert_eq!(b.enemy_casting_tiles.balloons[&(1, 2)].up, Fp::ONE);
                force_value(&mut b, e, buff, 5.); // Control value, not the asset's force.
                b.remove_buff(buff, "text_source_removed");
                b.tick_buffs(e);
                b.remove_buff(buff, "text_source_removed");
                b.root_tile_changed_event(e);
                assert_eq!(b.enemy_casting_tiles.balloons[&(1, 2)].up, Fp::ZERO);
                assert!(b.enemy_environment_tiles.balloon_forces.keys().all(|(id, _, _, _)| *id != buff));
            }
        }
    }
    #[test]
    // TEXT enemy_nsheat[passive] force "提供1层浮力" each source owns one layer; death or removal retracts only its own last actual value.
    fn buoyancy_multiple_sources_and_repeated_notifications_do_not_cancel_each_other() {
        for key in ["enemy_10150_nsheat", "enemy_10150_nsheat_2"] {
            let (mut b, first) = buoyancy_birth(key, true);
            b.tick_buffs(first);
            let ti = b.world.enemy[first as usize].unwrap().template as usize;
            let (wi, fi, ai, route) = b.level.waves.iter().enumerate().find_map(|(wi, w)| {
                w.fragments.iter().enumerate().find_map(|(fi, f)| {
                    f.actions.iter().enumerate().find(|(_, a)| a.enemy == Some(ti))
                        .map(|(ai, a)| (wi, fi, ai, a.route))
                })
            }).unwrap();
            b.spawn_enemy(ti, route, Fp::ZERO, Fp::ZERO, (wi, fi, ai));
            let second = *b.live_enemies.last().unwrap();
            assert_ne!(first, second);
            b.world.mover[second as usize] = None;
            b.tick_buffs(second);
            let first_buff = buoyancy_buff(&b, first);
            let second_buff = buoyancy_buff(&b, second);
            assert_ne!(first_buff, second_buff);
            assert_eq!(b.enemy_casting_tiles.balloons[&(1, 1)].up, Fp::from_int(2));
            b.root_tile_changed_event(first);
            b.root_tile_changed_event(first);
            assert_eq!(b.enemy_casting_tiles.balloons[&(1, 1)].up, Fp::from_int(2));
            move_to(&mut b, second, Cell { row: 1, col: 2 });
            assert_eq!(b.enemy_casting_tiles.balloons[&(1, 1)].up, Fp::ONE);
            assert_eq!(b.enemy_casting_tiles.balloons[&(1, 2)].up, Fp::ONE);
            force_value(&mut b, first, first_buff, 5.);
            b.finish_unit(first, None, "text_death");
            b.tick_buffs(first);
            assert_eq!(b.enemy_casting_tiles.balloons[&(1, 1)].up, Fp::ZERO);
            assert_eq!(b.enemy_casting_tiles.balloons[&(1, 2)].up, Fp::ONE);
            assert!(b.enemy_environment_tiles.balloon_forces.keys().any(|(id, _, _, _)| *id == second_buff));
            b.remove_buff(second_buff, "text_source_removed");
            b.tick_buffs(second);
            assert_eq!(b.enemy_casting_tiles.balloons[&(1, 2)].up, Fp::ZERO);
            assert!(b.enemy_environment_tiles.balloon_forces.is_empty());
        }
    }
    #[test]
    // TEXT Act47SideAddForceToBalloon force/row/col "提供1层浮力" missing source context or invalid coordinates refuse without losing an existing contribution.
    fn buoyancy_invalid_inputs_leave_the_existing_source_contribution_intact() {
        let (mut b, e) = buoyancy_birth("enemy_10150_nsheat", true);
        b.tick_buffs(e);
        let buff = buoyancy_buff(&b, e);
        let mut raw = serde_json::json!({"_force":2,"_forceKey":"force","_isUpForce":true,"_targetType":"SOURCE","_updateOldTileVal":true,"_isMinus":false,"_tileKeyRow":"","_tileKeyCol":""});
        let compile = |raw: &Value| crate::enemy_casting_nodes::compile(
            "Act47SideAddForceToBalloon", raw, &|k| (k == "force").then_some(1.), &|_| None,
        ).unwrap();
        let plan = compile(&raw);
        assert!(!b.run_casting_native_op(&Ctx { source: Some(e), ..Default::default() }, &plan));
        assert!(b.refused.iter().any(|(_, reason)| reason.contains("requires an actual Buff")));
        assert!(!b.run_casting_native_op(&Ctx { buff: Some(buff), ..Default::default() }, &plan));
        assert!(b.refused.iter().any(|(_, reason)| reason.contains("relocation owner missing")));
        raw["_tileKeyRow"] = "row".into();
        raw["_tileKeyCol"] = "col".into();
        assert!(crate::enemy_casting_nodes::compile("Act47SideAddForceToBalloon", &raw, &|_| None, &|_| None).is_err());
        let plan = crate::enemy_casting_nodes::compile("Act47SideAddForceToBalloon", &raw,
            &|key| match key { "row" => Some(1.5), "col" | "force" => Some(1.), _ => None }, &|_| None).unwrap();
        assert!(!b.run_casting_native_op(&Ctx { buff: Some(buff), source: Some(e), ..Default::default() }, &plan));
        assert!(b.refused.iter().any(|(_, reason)| reason.contains("coordinate must be a signed integer")));
        assert_eq!(b.enemy_casting_tiles.balloons[&(1, 1)].up, Fp::ONE);
        assert_eq!(b.enemy_environment_tiles.balloon_forces.len(), 1);
        b.remove_buff(buff, "text_source_removed");
        b.tick_buffs(e);
        assert_eq!(b.enemy_casting_tiles.balloons[&(1, 1)].up, Fp::ZERO);
    }
    #[test]
    // TEXT enemy_10150_nsheat Passive.force "处于可浮空区块时，提供1层浮力"
    // TEXT enemy_10150_nsheat_2 Passive.force "处于可浮空区块时，提供1层浮力"
    fn source_buoyancy_moves_atomically_changes_value_and_removes_the_exact_last_contribution() {
        for key in ["enemy_10150_nsheat", "enemy_10150_nsheat_2"] {
            let (mut b, e) = field(key, false);
            // The Damage aura first attaches a same-key, zero-life empty Buff.
            // A normal unit slot ticks Buffs before movement; expire that carrier
            // and promote the real passive before sending root-tile notifications.
            b.tick_buffs(e);
            let a = Cell { row: 1, col: 1 };
            let c = Cell { row: 1, col: 2 };
            let road = Cell { row: 1, col: 3 };
            for tile in [a, c] {
                let i = (tile.row * b.level.width + tile.col) as usize;
                b.level.tiles[i].key = "tile_balloon".into();
                b.level.tiles[i].height_type = 0;
                b.level.tiles[i].buildable = 3;
            }
            let i = (road.row * b.level.width + road.col) as usize;
            b.level.tiles[i].key = "tile_road".into();
            let buff = b.buffs.by_owner[e as usize]
                .iter()
                .copied()
                .find(|&id| {
                    !b.buffs.insts[id as usize].finished
                        && b.buffs.spec_of(id).key == "enemy_nsheat[passive]"
                })
                .unwrap();
            move_to(&mut b, e, a);
            assert!(b.world.alive[e as usize]);
            assert!(b.buffs.insts[buff as usize].enabled);
            assert!(b.buffs.spec_of(buff).graph.is_some());
            assert_eq!(
                b.enemy_casting_tiles.balloons[&(1, 1)].up,
                Fp::ONE,
                "{key} {:?}",
                b.refused
            );
            let protect = b.enemy_casting_tiles.balloons[&(1, 2)].protected_until;
            b.play_time = Fp::from_int(3);
            move_to(&mut b, e, c);
            assert_eq!(b.enemy_casting_tiles.balloons[&(1, 1)].up, Fp::ZERO);
            assert_eq!(b.enemy_casting_tiles.balloons[&(1, 2)].up, Fp::ONE);
            assert_eq!(
                b.enemy_casting_tiles.balloons[&(1, 2)].protected_until,
                protect,
                "connected tiles must not collapse and rise during relocation"
            );
            force_value(&mut b, e, buff, 3.);
            move_to(&mut b, e, c);
            assert_eq!(b.enemy_casting_tiles.balloons[&(1, 2)].up, Fp::from_int(3));
            move_to(&mut b, e, road);
            assert_eq!(b.enemy_casting_tiles.balloons[&(1, 2)].up, Fp::ZERO);
            assert!(b
                .enemy_environment_tiles
                .balloon_forces
                .keys()
                .all(|(id, _, _, _)| *id != buff));
            move_to(&mut b, e, c);
            assert_eq!(b.enemy_casting_tiles.balloons[&(1, 2)].up, Fp::from_int(3));
            force_value(&mut b, e, buff, 5.);
            b.finish_unit(e, None, "text_death");
            tick(&mut b, e);
            assert_eq!(b.enemy_casting_tiles.balloons[&(1, 2)].up, Fp::ZERO);
            assert!(b
                .enemy_environment_tiles
                .balloon_forces
                .keys()
                .all(|(id, _, _, _)| *id != buff));
        }
    }
}
