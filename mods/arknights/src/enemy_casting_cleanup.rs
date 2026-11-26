//! [STUB range-buff / route continuation nodes] Literal adapters for the
//! authored casting effects; targets, route cursors and BuffUIDs stay real.
use crate::{
    component::TargetFilter,
    fp::Fp,
    nodes::{ChildBuff, Role},
    world::Uid,
};
use serde_json::Value;
use std::sync::Arc;
pub(crate) const NODE_KINDS: &[&str] = &[
    "SummonEnemiesFollowMyRouteWithBuff",
    "TrackEnemyInLaterWave",
    "BlinkNode",
    "AssignBackwardTileToBB",
    "TriggerSpecifiedAbility", "CheckEnemySkillAffecting", "SwitchDynamicBuffTileModeUseAbilitySelector", "SummonEnemiesFollowBranchRouteWithRowExpansion",
    "SwitchDynamicBuffTileModeInRange",
    "CreateBuffToCertainProfession",
    "ForceSetToSourcePosition",
    "CreateBuffInCircleRange",
    "CheckHasEnemyInRange",
    "CreateBuffInRange",
    "CopyHealth",
    "EqualizeTargetHpRatio",
    "RebuildCharacterOnRandomTile",
    "CreateBuffToBlockee",
    "ReleaseEnemyFromCurrentWave",
    "CheckUnitInDisappearState",
    "FilterId",
    "ForceSetToTilePosition",
];
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum EnemyRange {
    Radius { value:crate::nodes::BbRef, default:Fp },
    Box(String),
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Plan {
    Active(Box<crate::enemy_active_buff::Node>),
    BlinkBranch { branch:String },
    BlinkDistance { distance:Fp },
    BackwardTile { distance:Fp, passable:bool, row:u8, col:u8 },
    BlinkTile { row:crate::nodes::BbRef,col:crate::nodes::BbRef },
    FinishWaveTrack { source:Role, stride:usize },
    TilePosition { target:Role, row:crate::nodes::BbRef, col:crate::nodes::BbRef, release:bool },
    Disappeared {
        target: Role,
    },
    FilterId {
        target: Role,
        ids: Vec<String>,
        exclude: bool,
    },
    Release {
        source: Role,
        track: Option<usize>,
        absolute: bool,
        clear_cache: bool,
    },
    Rebuild {
        target: Role,
        buffs: Option<[Result<ChildBuff, String>; 2]>,
    },
    Blockee {
        owner: Role,
        buffs: [Result<ChildBuff, String>; 2],
        derived: bool,
        finish: bool,
    },
    CopyHp {
        source: Role,
        target: Role,
        ratio: bool,
    },
    EqualizeHp { source: Option<Role>, target: Role, ratio: Fp },
    Track {
        owner: Role,
        stride: usize,
    },
    Blink {
        owner: Role,
        next: bool,
        end: bool,
    },
    BlinkMapPosition { cached: Option<(crate::nodes::BbRef,crate::nodes::BbRef)> },
    Position {
        reassign: bool,
        target: Role,
        source: Role,
        release: bool,
    },
    Buffs {
        source_side: Option<crate::event::Side>,
        arcs: Vec<(f64,f64)>,
        grid: Option<Vec<(i32,i32)>>,
        sort_hatred: bool,
        max_targets: Option<crate::nodes::BbRef>,
        excluded_flags: u32,
        source: Role,
        centre: Role,
        filter: TargetFilter,
        profession: u32,
        character_only: bool,
        require_healable: bool,
        radius: Option<Fp>,
        exclude: bool,
        exclude_current: bool,
        buffs: Vec<[Result<ChildBuff, String>; 2]>,
        derived: bool,
        finish: bool,
    },
    HasEnemy {
        source: Role,
        area: EnemyRange,
        count: Option<(crate::nodes::BbRef,crate::nodes::Cmp)>,
        assign: Option<u8>,
        exclude: bool,
        included: Vec<String>,
        excluded: Vec<String>,
        enemy_key: Option<String>,
    },
    Summon {
        ignore_offset: bool,
        root_pos: bool,
        map_pos: bool,
        passable_mask: i64,
        outside: bool,
        random_delay: Option<Fp>,
        unharmful: Option<bool>,
        source: Role,
        key: String,
        count: u32,
        delay: Fp,
        offset: (crate::nodes::BbRef, crate::nodes::BbRef),
        offset_default: (Fp, Fp),
        bound: Fp,
        managed: bool,
        dont_block: bool,
        stop: bool,
        buffs: Vec<ChildBuff>,
        no_source: Option<ChildBuff>,
    },
}
#[derive(Clone, Debug)]
pub(crate) struct Pending {
    pub host: Uid,
    pub route: Option<crate::world::Mover>,
    pub at: Fp,
    pub plan: Arc<Plan>,
    pub parent: Option<u32>,
}
#[derive(Default, Debug)]
pub(crate) struct State {
    pub tracked: Vec<(Uid, usize)>,
    pub summons: Vec<Pending>,
}
fn role(v: &Value, k: &str) -> Result<Role, String> {
    crate::nodes::role(&v[k], k)
}
fn flag(v: &Value, k: &str) -> bool {
    v[k] == true || v[k] == 1
}
fn text(v: &Value, k: &str) -> Result<String, String> {
    v[k].as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("cleanup {k} missing"))
}
fn profession(s: &str) -> Result<u32, String> {
    let mut mask = 0;
    for p in s
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "NONE")
    {
        mask |= crate::nodes::source_profession_bit(p).ok_or_else(|| format!("profession {p}"))?;
    }
    Ok(mask)
}
fn child(v: &Value, bb: &dyn Fn(&str) -> Option<f64>, enemy: bool) -> Result<ChildBuff, String> {
    let pb = crate::nodes::prefab_buff_of_template_json(v)?;
    crate::nodes::with_bound_owner_side(enemy, || {
        crate::component::bind_buff(&pb, bb, enemy, true)
    })?
    .map(|b| ChildBuff(Arc::new(b)))
    .ok_or_else(|| format!("cleanup Buff {} has no effect", pb.key))
}
fn children(
    v: &Value,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Vec<[Result<ChildBuff, String>; 2]>, String> {
    let mut out = vec![];
    for raw in v.as_array().ok_or("cleanup buff array missing")? {
        out.push([child(raw, bb, false), child(raw, bb, true)]);
    }
    Ok(out)
}
fn filter(v: &Value) -> Result<(TargetFilter, u32), String> {
    let (same,any) = match v["targetSide"].as_str() {
        Some("ALLY") => (true,false),
        Some("ENEMY") => (false,false),
        Some("BOTH_ALLY_AND_ENEMY") => (false,true),
        _ => return Err("cleanup targetSide missing".into()),
    };
    let motion = match v["targetMotion"].as_str() {
        Some("WALK_ONLY") => 1,
        Some("FLY_ONLY") => 2,
        Some("ALL") => 3,
        _ => return Err("cleanup targetMotion missing".into()),
    };
    for k in [
        "ignoreMotionMode",
        "ignoreTargetSide",
        "containSomeAbnormalFlags",
        "checkUnitType",
    ] {
        if flag(v, k) {
            return Err(format!("cleanup targetOptions {k}"));
        }
    }
    let (tf, atf) = TargetFilter::target_free_checks(&|k| i64::from(flag(v, k)))?;
    Ok((
        TargetFilter {
            same_side: same,
            side_any: any,
            motion,
            category: if v["targetCategory"].as_str().is_some_and(|s|s.contains("TRAP_OR_ITEM")){3}else{1},
            tf,
            atf,
         selective: None, },
        profession(v["professionMask"].as_str().unwrap_or("NONE"))?,
    ))
}
pub(crate) fn compile(
    class: &str,
    v: &Value,
    bb: &dyn Fn(&str) -> Option<f64>,
    strings: &dyn Fn(&str) -> Option<String>,
) -> Result<Plan, String> {
    let plan = match class {
        class if crate::enemy_active_buff::NODE_KINDS.contains(&class)=>Plan::Active(Box::new(crate::enemy_active_buff::compile_node(class,v,bb,strings)?)),
        "ForceSetToTilePosition"=>{
            for key in ["_useSnapshotTile","_findNearestPassableTile","_checkTeleportImmune"] {
                if flag(v,key){return Err(format!("ForceSetToTilePosition {key} requires its explicit branch"));}
            }
            if v["_randomOffset"].as_f64().is_some_and(|n|n>0.)||v["_randomOffsetInnerRange"].as_f64().is_some_and(|n|n>0.) {
                return Err("ForceSetToTilePosition random-offset branch unavailable".into());
            }
            let operand=|field:&str|->Result<crate::nodes::BbRef,String>{
                let key=text(v,field)?;
                Ok(crate::nodes::rt_index(&key).map(crate::nodes::BbRef::Rt)
                    .unwrap_or_else(||crate::nodes::BbRef::Lit(bb(&key).map(|n|n as f32))))
            };
            Plan::TilePosition{target:role(v,"_targetType")?,row:operand("_rowKey")?,col:operand("_colKey")?,release:flag(v,"_releaseFromBlocker")}
        },
        "CheckUnitInDisappearState" => Plan::Disappeared {
            target: role(v, "_ownerType")?,
        },
        "FilterId" => {
            let mut ids = Vec::new();
            let key = v["_filterIdKey"].as_str().filter(|s| !s.is_empty());
            if let Some(id) = key.and_then(strings).or_else(|| {
                v["_filterId"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
            }) {
                ids.push(id);
            }
            for id in v["_filterIds"].as_array().into_iter().flatten() {
                ids.push(
                    id.as_str()
                        .ok_or("FilterId list contains non-string")?
                        .into(),
                );
            }
            if ids.is_empty() {
                return Err("FilterId has no actual id".into());
            }
            Plan::FilterId {
                target: role(v, "_targetType")?,
                ids,
                exclude: flag(v, "_isUnset"),
            }
        }
        "ReleaseEnemyFromCurrentWave" => {
            let absolute=flag(v,"_trackEnemyAtSpecificWave");
            let track = if absolute {
                Some(v["_trackEnemyAtWaveDelta"].as_u64().ok_or("specific wave missing")? as usize)
            }else if flag(v, "_trackEnemyAtNextWave") {
                Some(
                    v["_trackEnemyAtWaveDelta"]
                        .as_u64()
                        .and_then(|n| usize::try_from(n).ok())
                        .ok_or("wave release track delta missing")?
                        .checked_add(1)
                        .ok_or("wave release stride overflow")?,
                )
            } else {
                None
            };
            Plan::Release {
                source: role(v, "_sourceType")?,
                track,
                absolute,
                clear_cache:flag(v,"_removeWaveCache"),
            }
        }
        "RebuildCharacterOnRandomTile" => Plan::Rebuild {
            target: role(v, "_target")?,
            buffs: if flag(v, "_createBuff") {
                Some([child(&v["_buff"], bb, false), child(&v["_buff"], bb, true)])
            } else {
                None
            },
        },
        "CreateBuffToBlockee" => Plan::Blockee {
            owner: role(v, "_buffOwner")?,
            buffs: [child(&v["_buff"], bb, false), child(&v["_buff"], bb, true)],
            derived: flag(v, "_isDerivedBuff"),
            finish: flag(v, "_finishDerivedBuffIfParentFinish"),
        },
        "EqualizeTargetHpRatio" => {
            if v["_skipModifierEvent"]!=true {return Err("EqualizeTargetHpRatio modifier-event branch unsupported".into());}
            let ratio=v["_hpRatio"].as_f64().filter(|v|v.is_finite()).ok_or("EqualizeTargetHpRatio ratio missing")?;
            Plan::EqualizeHp {
                source:if v["_useSourceHpRatio"].as_bool().ok_or("EqualizeTargetHpRatio source flag missing")? {Some(crate::nodes::role(&v["_source"],class)?)}else{None},
                target:crate::nodes::role(&v["_target"],class)?,ratio:Fp::from_data(ratio),
            }
        },
        "CopyHealth" => {
            if flag(v, "_skipModifierEvent") {
                return Err("CopyHealth skip-modifier branch unavailable".into());
            }
            Plan::CopyHp {
                source: role(v, "_sourceType")?,
                target: role(v, "_targetType")?,
                ratio: flag(v, "_copyByRatio"),
            }
        }
        "TrackEnemyInLaterWave" => Plan::Track {
            owner: role(v, "_sourceType")?,
            stride: v["_nextWaveStride"]
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .ok_or("track stride missing")?,
        },
        "AssignBackwardTileToBB" => Plan::BackwardTile {
            distance:Fp::from_data(bb(v["_distanceCustomKey"].as_str().filter(|k|!k.is_empty()).unwrap_or("dist")).unwrap_or(v["_dist"].as_f64().unwrap_or(1.))),
            passable:flag(v,"_checkPassable"),
            row:crate::nodes::rt_index("row").ok_or("backward tile row slot missing")?,
            col:crate::nodes::rt_index("col").ok_or("backward tile col slot missing")?,
        },
        "BlinkNode" => {
            if flag(v,"_useNewRouteBeforeBlink") && flag(v,"_toMapPosition") {
                return Ok(Plan::BlinkBranch{branch:strings("branch_id").or_else(||v["_branchId"].as_str().map(str::to_string)).filter(|s|!s.is_empty()).ok_or("blink branch missing")?});
            }
            for k in [
                "_useNewRouteBeforeBlink",
                "_newRouteStartPointAsTargetPosition",
                "_skipDisappearCheckpoint",
                "_forceSetDisappear",
                "_useRowAndColAsWorldPosition",
            ] {
                if flag(v, k) {
                    return Err(format!("BlinkNode {k} alternate route unavailable"));
                }
            }
            if flag(v,"_useRowAndColOnBlackboard") {
                Plan::BlinkTile {
                    row:crate::nodes::rt_index("row").map(crate::nodes::BbRef::Rt).ok_or("blink row slot missing")?,
                    col:crate::nodes::rt_index("col").map(crate::nodes::BbRef::Rt).ok_or("blink col slot missing")?,
                }
            }else if flag(v, "_toMapPosition") {
                if flag(v,"_toNextCheckpoint") { return Err("BlinkNode conflicting destinations".into()); }
                // [STUB BlinkNode] The landing branch keeps the owner's
                // current map position and synchronizes its route/tile host.
                let cached=crate::nodes::rt_index("location_x").zip(crate::nodes::rt_index("location_y"))
                    .map(|(x,y)|(crate::nodes::BbRef::Rt(x),crate::nodes::BbRef::Rt(y)));
                if flag(v,"_forceToMapPosition") && cached.is_none() {return Err("BlinkNode forced location source missing".into());}
                Plan::BlinkMapPosition {cached}
            } else {
            if !flag(v, "_toNextCheckpoint") {
                let key=v["_distanceCustomKey"].as_str().filter(|s|!s.is_empty()).unwrap_or("dist");
                Plan::BlinkDistance {distance:Fp::from_data(bb(key).ok_or_else(||format!("BlinkNode missing {key}"))?)}
            }else{Plan::Blink {
                owner: Role::Source,
                next: true,
                end: flag(v, "_toEndIfNoCheckpoint"),
            }}
            }
        }
        "ForceSetToSourcePosition" => {
            Plan::Position {
                reassign: flag(v,"_reassignRoute"),
                target: role(v, "_targetType")?,
                source: role(v, "_sourceType")?,
                release: flag(v, "_releaseFromBlocker"),
            }
        }
        "CreateBuffToCertainProfession" => Plan::Buffs {
            source_side: None,
            arcs: vec![],
            grid: None,
            sort_hatred: false,
            max_targets: None,
            excluded_flags: 0,
            source: Role::BuffSource,
            centre: Role::BuffOwner,
            filter: TargetFilter {
                same_side: false,
                side_any: true,
                motion: 3,
                category: 1,
                tf: false,
                atf: false,
             selective: None, },
            profession: profession(&text(v, "_professionMask")?)?,
            character_only: true,
            require_healable: false,
            radius: None,
            exclude: false,
            exclude_current: false,
            buffs: vec![[
                child(&v["_buffData"], bb, false),
                child(&v["_buffData"], bb, true),
            ]],
            derived: flag(v, "_isDerivedBuff"),
            finish: flag(v, "_finishDerivedBuffIfParentFinish"),
        },
        "CreateBuffInCircleRange" | "CreateBuffInRange" => {
            for k in [
                "_useSpecifyBuffSource",
                "_limitCount",
                "_useHostAsSource",
                "_alwaysIncudeCurAtkTarget",
                "_alwaysIncludeSourceBlocker",
                "_randomTarget",
                "_useCurrentModeRange",
                "_useRangeToShow",
                "_useTargetRangeInsteadOfSource",
                "_filterByBuildableType",
                "_filterByTags",
            ] {
                if flag(v, k) {
                    return Err(format!("range buff {k} requires explicit branch"));
                }
            }
            // [STUB CreateBuffInRange] Global range overrides the stored
            // attack-range switch in the authored global collection nodes.
            if flag(v,"_useAttackRange") && !flag(v,"_useGlobalRange") {
                return Err("range buff live attack range requires explicit branch".into());
            }
            let (f, profession) = filter(&v["_targetOptions"])?;
            let grid=if !flag(v,"_useGlobalRange") && class=="CreateBuffInRange" && !flag(v,"_useRadius") {
                let id=strings("range_id").or_else(||v["_rangeId"].as_str().filter(|s|!s.is_empty()).map(str::to_string)).ok_or("range buff range_id missing")?;
                Some(crate::enemy_empty_animated::grid(&id).or_else(||crate::selector_runtime::fixed_grid(&id)).ok_or_else(||format!("range buff grid {id} missing"))?.clone())
            }else{None};
            let radius = if flag(v, "_useGlobalRange") || grid.is_some() {
                None
            } else {
                let n = bb("radius")
                    .or_else(|| bb("range_radius"))
                    .or_else(|| {
                        v[if class == "CreateBuffInCircleRange" {
                            "_rangeRadius"
                        } else {
                            "_radius"
                        }]
                        .as_f64()
                    })
                    .filter(|n| n.is_finite() && *n >= 0.)
                    .ok_or("range buff radius missing")?;
                Some(Fp::from_data(n))
            };
            let source_side=if flag(v,"_useCentainSide"){Some(match v["_side"].as_str(){Some("ALLY")=>crate::event::Side::Ally,Some("ENEMY")=>crate::event::Side::Enemy,Some("NEUTRAL")=>crate::event::Side::Neutral,_=>return Err("range buff specified source side invalid".into())})}else{None};
            Plan::Buffs {
                source_side,
                arcs: crate::enemy_passive_templates::arcs(v)?,
                grid,
                sort_hatred: if flag(v,"_filterTargets") {
                    match v["_filterType"].as_str(){Some("HATRED_DES")=>true,Some("ALL")=>false,_=>return Err("range buff ordering not hosted".into())}
                }else{false},
                // [STUB CreateBuffInRange] Respect the real runtime target
                // count and camouflage exclusion before applying children.
                max_targets: if flag(v,"_limitMaxTarget") {
                    let key=v["_maxTargetKey"].as_str().unwrap_or("max_target");
                    Some(crate::nodes::rt_index(key).map(crate::nodes::BbRef::Rt)
                        .unwrap_or_else(||crate::nodes::BbRef::Lit(bb(key).map(|n|n as f32))))
                }else{None},
                excluded_flags: if flag(&v["_targetOptions"],"excludeSomeAbnormalFlags") {
                    match v["_targetOptions"]["excludeAbnormalFlag"].as_str() {
                        Some("CAMOUFLAGE")=>crate::buff::ABN_CAMOUFLAGE,
                        Some("STUNNED")=>crate::buff::ABN_STUNNED,
                        other=>return Err(format!("range buff excluded flag {other:?} not hosted")),
                    }
                }else{0},
                source: role(v, "_sourceType")?,
                centre: role(v, "_targetType")?,
                filter: f,
                profession,
                character_only: false,
                // HEAL_FREE matters only for a HEAL-purpose target query.
                // The fixed mark node has purpose NONE and ignores that flag.
                require_healable: v["_targetOptions"]["purposeMask"]
                    .as_str()
                    .is_some_and(|s| s.split(',').any(|p| p.trim() == "HEAL"))
                    && !flag(&v["_targetOptions"], "ignoreHealFree"),
                radius,
                exclude: flag(v, "_excludeTarget"),
                // [STUB CreateBuffInRange] Explosion separately adds its
                // blocker, so the range branch must exclude that same target.
                exclude_current: flag(v, "_excludeCurAtkTarget"),
                buffs: children(&v["_buffs"], bb)?,
                derived: flag(v, "_isDerivedBuff"),
                finish: flag(v, "_finishDerivedBuffIfParentFinish"),
            }
        }
        "CheckHasEnemyInRange" => {
            if flag(v,"_useAttackRange") && !flag(v,"_checkRadius") {return Err("enemy range attack-ability range Host pending".into());}
            let area=if flag(v,"_checkRadius") {
                EnemyRange::Radius{value:crate::nodes::bbref_live("range_radius",bb),default:Fp::from_data(v["_rangeRadius"].as_f64().ok_or("enemy range radius default missing")?)}
            }else{
                let id=strings("range_id").or_else(||v["_rangeId"].as_str().map(str::to_owned)).filter(|s|!s.is_empty()).ok_or("enemy fixed box range missing")?;
                EnemyRange::Box(id)
            };
            let list=|k:&str|v[k].as_array().into_iter().flatten().filter_map(|x|x.as_str().map(str::to_owned)).collect();
            let count=if flag(v,"_needCheckCount") {Some((v["_countKey"].as_str().filter(|k|!k.is_empty()).map(|k|crate::nodes::bbref_live(k,bb)).unwrap_or(crate::nodes::BbRef::Lit(None)),crate::enemy_modifier_damage_event_hosts::cmp(&v["_condType"])?))}else{None};
            let assign=if flag(v,"_assignToBB") {v["_assignBBKey"].as_str().filter(|s|!s.is_empty()).map(|k|crate::nodes::rt_read_index(k).ok_or("enemy range output slot missing")).transpose()?}else{None};
            Plan::HasEnemy{source:role(v,"_soureceType")?,area,count,assign,exclude:flag(v,"_excludeSource"),included:list("_includedBuffIds"),excluded:list("_excludedBuffIds"),enemy_key:flag(v,"_checkId").then(||strings("enemy_key").unwrap_or_default())}
        }
        "SummonEnemiesFollowMyRouteWithBuff" => {
            for k in [
                "_useTargetPosition",
                "_skipCheckPoint",
            ] {
                if flag(v, k) {
                    return Err(format!(
                        "follow-route buff summon {k} alternate branch unavailable"
                    ));
                }
            }
            let number = |key: &str, field: &str| {
                bb(key)
                    .or_else(|| v[field].as_f64())
                    .filter(|n| n.is_finite())
            };
            let offset_default = (
                Fp::from_data(
                    v["_offset"]["x"]
                        .as_f64()
                        .filter(|n| n.is_finite())
                        .ok_or("summon authored offset x missing")?,
                ),
                Fp::from_data(
                    v["_offset"]["y"]
                        .as_f64()
                        .filter(|n| n.is_finite())
                        .ok_or("summon authored offset y missing")?,
                ),
            );
            let operand = |field: &str, fallback: Fp| -> Result<crate::nodes::BbRef, String> {
                if !flag(v, "_useOffsetInBB") {
                    return Ok(crate::nodes::BbRef::Lit(Some(fallback.to_f64() as f32)));
                }
                let key = v[field]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .ok_or("summon offset BB key missing")?;
                Ok(if let Some(slot) = crate::nodes::rt_index(key) {
                    crate::nodes::BbRef::Rt(slot)
                } else {
                    crate::nodes::BbRef::Lit(Some(
                        bb(key)
                            .filter(|n| n.is_finite())
                            .map(|n| n as f32)
                            .unwrap_or(fallback.to_f64() as f32),
                    ))
                })
            };
            let offset = (
                operand("_offsetXKey", offset_default.0)?,
                operand("_offsetYKey", offset_default.1)?,
            );
            let mut buffs = vec![];
            for b in v["_additionalBuff"].as_array().into_iter().flatten() {
                buffs.push(child(b, bb, true)?);
            }
            let no_source = if flag(v, "_addNoSourceBuffImmediately") {
                Some(child(&v["_noSourceBuff"], bb, true)?)
            } else {
                None
            };
            Plan::Summon {
                ignore_offset: flag(v,"_ignoreOffset") || flag(v,"_onlySummonOneInTheSamePlace"),
                root_pos: flag(v,"_spawnOnHostRootTile"),
                map_pos: flag(v,"_useMapPosition"),
                passable_mask: match v["_passableMask"].as_str() {Some("NONE")=>0,Some("WALK_ONLY")=>1,Some("FLY_ONLY")=>2,Some("ALL")=>3,_=>return Err("summon passable mask missing".into())},
                outside: flag(v,"_trySummonOutsideWhenInObstacle"),
                random_delay: if flag(v,"_useRandomDelay") {Some(Fp::from_data(v["_randomDelayRange"].as_f64().filter(|n|n.is_finite()&&*n>=0.).ok_or("summon random delay missing")?))}else{None},
                unharmful: flag(v,"_useLocalUnharmfulFlag").then(||flag(v,"_unharmful")),
                source: role(v, "_source")?,
                key: strings("enemy_key")
                    .filter(|s| !s.is_empty())
                    .or_else(|| v["_enemyKey"].as_str().map(str::to_string))
                    .ok_or("summon key missing")?,
                count: number("cnt", "_summonCount")
                    .filter(|n| *n >= 0. && n.fract() == 0. && *n <= u32::MAX as f64)
                    .ok_or("summon count missing")? as u32,
                delay: Fp::from_data(
                    number("delay", "_delayTime")
                        .filter(|n| *n >= 0.)
                        .ok_or("summon delay missing")?,
                ),
                offset,
                offset_default,
                bound: Fp::from_data(
                    number("offset_bound", "_randomOffsetBound")
                        .filter(|n| *n >= 0.)
                        .ok_or("summon bound missing")?,
                ),
                managed: flag(v, "_managedByScheduler"),
                dont_block: flag(v, "_dontBlockWave"),
                stop: flag(v, "_stopSummonIfHostDead"),
                buffs,
                no_source,
            }
        }
        _ => return Err(format!("casting cleanup node {class} unavailable")),
    };
    if let Plan::Summon { key, .. } = &plan {
        crate::nodes::record_summon_key(key.clone());
    }
    Ok(plan)
}

impl Plan {
    pub(crate) fn buffs(&self) -> Vec<&ChildBuff> {
        match self {
            Self::Buffs { buffs, .. } => buffs
                .iter()
                .flat_map(|pair| pair.iter().filter_map(|b| b.as_ref().ok()))
                .collect(),
            Self::Summon {
                buffs, no_source, ..
            } => buffs.iter().chain(no_source.iter()).collect(),
            Self::Blockee { buffs, .. } => buffs.iter().filter_map(|b| b.as_ref().ok()).collect(),
            Self::Rebuild { buffs, .. } => buffs
                .iter()
                .flat_map(|pair| pair.iter().filter_map(|b| b.as_ref().ok()))
                .collect(),
            _ => Vec::new(),
        }
    }
}
