//! [STUB EmptyAnimatedAbility] An empty animation has no intrinsic damage;
//! its authored owner behaviours still execute on the ordinary cast lifecycle.
pub(crate) fn owns(p: &crate::prefab::EnemyPrefab, path: &str) -> bool {
    // [STUB EmptyAnimatedAbility] A pure transition still has a real start,
    // cast lock and finish. Its parent-active condition belongs to EnemySkill.
    let direct = p.at(path).any(|c| c.class == "EmptyAnimatedAbility");
    // [STUB AbilitySequenceGroup] EmptyAnimated children keep the ordinary
    // parent's order and events instead of becoming independent casts.
    direct
        || (p.at(path).any(|c| {
            matches!(
                c.class.as_str(),
                "AbilitySequenceGroup" | "AbilityFirstSucceedGroup" | "AbilitySelectableGroup"
            )
        }) && p.comps.iter().any(|c| {
            c.class == "EmptyAnimatedAbility"
                && c.path.starts_with(&format!("{path}/"))
                && owns(p, &c.path)
        }))
}

pub(crate) fn bind_skill_handles(
    t: &crate::data::EnemyTemplate,
    p: &crate::prefab::EnemyPrefab,
    out: &mut crate::component::CompPlan,
) -> std::collections::BTreeSet<String> {
    let mut paths = std::collections::BTreeSet::new();
    for object in crate::enemy_skill_objects::catalog()
        .enemies
        .get(&t.prefab)
        .into_iter()
        .flatten()
    {
        if !owns(p, &object.path) {
            continue;
        }
        let Some(row) = t.skills_raw.iter().find(|r| {
            r["prefabKey"]
                .as_str()
                .is_some_and(|k| k.eq_ignore_ascii_case(&object.skill_key))
        }) else {
            continue;
        };
        if let Ok(plan) = crate::enemy_casting_buff::compile_skill(t, row, object) {
            if !out.abilities.iter().any(|a| {
                a.path == plan.path && matches!(a.kind, crate::component::CKind::SkillCast { .. })
            }) {
                out.abilities.push(crate::enemy_casting_buff::component(
                    &plan,
                    plan.family_mask,
                ));
            }
            fn own(
                plan: &crate::enemy_casting_buff::Plan,
                paths: &mut std::collections::BTreeSet<String>,
            ) {
                paths.insert(plan.path.clone());
                for child in &plan.children {
                    own(child, paths);
                }
            }
            own(&plan, &mut paths);
        }
    }
    paths
}

pub(crate) const NODE_KINDS: &[&str] = &[
    "AttributeModifierWithLevelProgress",
    "CheckCurrentLevelProgressRatio",
    "FinishSeveralBuffsById",
    "AssignAttributeAsDynamicVarToBB",
    "AssignCardRemainingCntToBlackboard",
    "SummonEnemiesFollowBranchRoute",
    "IsPropLikeStaticBlockToken",
    "IgnoreAllButMoveCp",
    "AssignGlobalBlackboardToBlackboard",
    "AssignUidToBlackBoard",
    "CreateBuffToUid",
    "CreateBuffToUnitId",
    "CheckUnitSideOfMap",
    "AssignLocationPosToBlackboard",
];
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BranchSummon {
    pub buff: Option<crate::nodes::ChildBuff>,
    pub branch: String,
    pub index: crate::nodes::BbRef,
    pub all: bool,
    pub unharmful: bool,
    pub managed: bool,
    pub count_as_killed: bool,
    pub set_host: bool,
    pub enemy: Option<String>,
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Effect {
    ProgressAttribute{target:crate::nodes::Role,attr:crate::attributes::Attr,final_scale:bool,guaranteed:crate::nodes::BbRef,maximum:crate::nodes::BbRef},
    LevelProgress { owner:crate::nodes::Role, cmp:crate::nodes::Cmp, value:crate::nodes::BbRef },
    Location {
        target: crate::nodes::Role,
        x: u8,
        y: u8,
    },
    FinishWaveAll,
    WriteUid {
        target: crate::nodes::Role,
        key: String,
        slot: Option<u8>,
        numeric: bool,
    },
    Global {
        channel: String,
        key: String,
        output: String,
        slot: Option<u8>,
        text: bool,
    },
    BuffUid {
        source: crate::nodes::Role,
        key: String,
        slot: Option<u8>,
        string: bool,
        enemy: bool,
        buff: crate::nodes::ChildBuff,
    },
    BuffId {
        source: crate::nodes::Role,
        id: String,
        buff: crate::nodes::ChildBuff,
    },
    IgnoreCheckpoints {
        target: crate::nodes::Role,
        ignore: bool,
    },
    StaticToken {
        target: crate::nodes::Role,
    },
    SideOfMap {
        target: crate::nodes::Role,
        left: bool,
    },
    SummonBranch(BranchSummon),
    FinishKeys {
        target: crate::nodes::Role,
        keys: Vec<String>,
    },
    Dynamic {
        target: crate::nodes::Role,
        attribute: crate::attributes::Attr,
        scale: crate::nodes::BbRef,
        output: u8,
    },
    CardCount {
        key: String,
        output: u8,
    },
    String {
        key: String,
        copy: Option<String>,
        value: Option<String>,
    },
    Branch {
        op: crate::branch_runtime::BranchOp,
    },
}
pub(crate) fn compile(
    class: &str,
    v: &serde_json::Value,
    bb: &dyn Fn(&str) -> Option<f64>,
    strings: &dyn Fn(&str) -> Option<String>,
) -> Result<Effect, String> {
    use crate::nodes::BbRef;
    let key = |name: &str| {
        v[name]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .ok_or_else(|| format!("{class} missing {name}"))
    };
    let slot = |name: &str| {
        crate::nodes::rt_index(name).ok_or_else(|| format!("{class} runtime {name} missing"))
    };
    let child = || -> Result<crate::nodes::ChildBuff, String> {
        let data = crate::nodes::prefab_buff_of_template_json(&v["_buff"])?;
        crate::nodes::with_bound_owner_side(true, || {
            crate::component::bind_buff(&data, bb, true, true)
        })?
        .map(|b| crate::nodes::ChildBuff(std::sync::Arc::new(b)))
        .ok_or("linked child Buff missing".into())
    };
    Ok(match class {
        "AttributeModifierWithLevelProgress"=>Effect::ProgressAttribute {
            target:crate::nodes::role(&v["_targetType"],"level progress attribute target")?,
            attr:crate::attributes::Attr::from_bb_key(&key("_attributeType")?.to_ascii_lowercase()).ok_or("level progress attribute unsupported")?,
            final_scale:v["_isFinalScale"].as_bool().ok_or("level progress attribute channel missing")?,
            guaranteed:crate::nodes::bbref_live(&key("_guaranteedPercentageString")?,bb),
            maximum:crate::nodes::bbref_live(&key("_maxPercentageString")?,bb),
        },
        "CheckCurrentLevelProgressRatio" => Effect::LevelProgress {owner:crate::nodes::role(&v["_ownerType"],"level progress owner")?,cmp:match v["_condType"].as_str(){Some("LT")=>crate::nodes::Cmp::Lt,Some("LE")=>crate::nodes::Cmp::Le,Some("GT")=>crate::nodes::Cmp::Gt,Some("GE")=>crate::nodes::Cmp::Ge,Some("EQUALS")=>crate::nodes::Cmp::Eq,_=>return Err("level progress comparator missing".into())},
            value:crate::nodes::bbref_live(&key("_levelProgressKey")?,bb)},
        "AssignLocationPosToBlackboard" => Effect::Location {
            target: crate::nodes::role(&v["_targetType"], class)?,
            x: slot("location_x")?,
            y: slot("location_y")?,
        },
        "CheckUnitSideOfMap" => Effect::SideOfMap {
            target: crate::nodes::role(&v["_source"], class)?,
            left: v["_checkLeft"].as_bool().ok_or("map-side flag missing")?,
        },
        "FinishCurrentWave" => {
            if v["_finishAndSkip"] == true || v["_trackSourceAtNextWave"] == true {
                return Err("finish-all alternate source/skip branch unsupported".into());
            }
            Effect::FinishWaveAll
        }
        "AssignUidToBlackBoard" => {
            if v["_buffKey"].as_str().is_some_and(|s| !s.is_empty()) {
                return Err("UID assignment to another Buff unsupported".into());
            }
            let key = key("_blackBoardKey")?;
            Effect::WriteUid {
                target: crate::nodes::role(&v["_targetType"], class)?,
                slot: crate::nodes::rt_index(&key),
                key,
                numeric: v["_assignAsInt"] == true,
            }
        }
        "AssignGlobalBlackboardToBlackboard" => {
            let output = key("_blackboardKey")?;
            Effect::Global {
                channel: key("_channel")?.to_ascii_uppercase(),
                key: key("_globalblackboardKey")?.to_ascii_lowercase(),
                slot: crate::nodes::rt_index(&output),
                output,
                text: v["_assignString"] == true,
            }
        }
        "CreateBuffToUid" => {
            let key = key("_uidKey")?;
            Effect::BuffUid {
                source: crate::nodes::role(&v["_buffSource"], class)?,
                slot: crate::nodes::rt_index(&key),
                key,
                string: v["_getStrInsteadOfInt"] == true,
                enemy: v["_getFromEnemy"] == true,
                buff: child()?,
            }
        }
        "CreateBuffToUnitId" => {
            if v["_useTargetOptions"] == true {
                return Err("linked entity-id target options not hosted".into());
            }
            Effect::BuffId {
                source: crate::nodes::role(&v["_source"], class)?,
                id: key("_unitId")?,
                buff: child()?,
            }
        }
        // Nodes.IgnoreAllButMoveCp fields `_ownerType` (token ),
        // `_ignore`;.ctor  defaults
        // `_ownerType` = 3 (BUFF_OWNER), `_ignore` = true.
        "IgnoreAllButMoveCp" => {
            if let Some(k) = v.as_object().and_then(|o| o.keys().find(|k| !["$type", "_ownerType", "_ignore"].contains(&k.as_str()))) {
                return Err(format!("IgnoreAllButMoveCp unknown field {k}"));
            }
            Effect::IgnoreCheckpoints {
                target: if v["_ownerType"].is_null() { crate::nodes::Role::BuffOwner } else { crate::nodes::role(&v["_ownerType"], class)? },
                ignore: if v["_ignore"].is_null() { true } else { v["_ignore"].as_bool().ok_or("IgnoreAllButMoveCp _ignore malformed")? },
            }
        }
        "IsPropLikeStaticBlockToken" => Effect::StaticToken {
            target: crate::nodes::role(&v["_targetType"], class)?,
        },
        "SummonEnemiesFollowBranchRoute" => {
            let raw = &v["_buffToEnemy"];
            let buff = if raw["buffKey"].as_str().is_some_and(|s| !s.is_empty()) {
                let data = crate::nodes::prefab_buff_of_template_json(raw)?;
                crate::nodes::with_bound_owner_side(true, || {
                    crate::component::bind_buff(&data, bb, true, true)
                })?
                .map(|b| crate::nodes::ChildBuff(std::sync::Arc::new(b)))
            } else {
                None
            };
            let enemy = v["_overrideEnemyKey"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            if let Some(key) = &enemy {
                crate::nodes::record_summon_key(key.clone());
            }
            Effect::SummonBranch(BranchSummon {
                buff,
                branch: strings("branch_id")
                    .or_else(|| {
                        v["_defaultBranchId"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .map(str::to_string)
                    })
                    .ok_or("branch summon branch_id missing")?,
                index: crate::nodes::rt_index("action_index")
                    .map(BbRef::Rt)
                    .unwrap_or_else(|| BbRef::Lit(bb("action_index").map(|v| v as f32))),
                all: v["_summonAllRoute"] == true,
                unharmful: v["_unharmful"] == true,
                managed: v["_managedByScheduler"] == true,
                count_as_killed: v["_alwaysCountAsKilled"] == true,
                set_host: v["_setHostUid"] == true,
                enemy,
            })
        }
        "FinishSeveralBuffsById" => {
            if v["_decCntIfStack"] == true || v["_updateOverrideMap"] != true {
                return Err("finish several buffs alternate stack branch".into());
            }
            Effect::FinishKeys {
                target: crate::nodes::role(&v["_targetType"], class)?,
                keys: v["_buffKeys"]
                    .as_array()
                    .ok_or("finish keys list missing")?
                    .iter()
                    .map(|v| {
                        v.as_str()
                            .map(str::to_string)
                            .ok_or("finish key malformed".into())
                    })
                    .collect::<Result<_, String>>()?,
            }
        }
        "AssignAttributeAsDynamicVarToBB" => {
            // A7: any attribute the owner carries (ATK / DEF /...), read
            // like MAX_HP as its current value.
            let attribute = match v["_attributeType"].as_str() {
                Some("MAX_HP") => crate::attributes::Attr::MaxHp,
                Some(name) if crate::attributes::Attr::from_bb_key(&name.to_ascii_lowercase()).is_some() => {
                    crate::attributes::Attr::from_bb_key(&name.to_ascii_lowercase()).unwrap()
                }
                other => return Err(format!("dynamic attribute {other:?} not hosted")),
            };
            let scale = key("_scaleVar")?;
            let scale = crate::nodes::rt_index(&scale)
                .map(BbRef::Rt)
                // [STUB AssignAttributeAsDynamicVarToBB] An omitted optional
                // multiplier is neutral: shield pools still use actual MAX_HP
                // and their authored init_shield_hp_ratio in the next node.
                .unwrap_or_else(|| BbRef::Lit(Some(bb(&scale).unwrap_or(1.) as f32)));
            Effect::Dynamic {
                target: crate::nodes::role(&v["_targetType"], class)?,
                attribute,
                scale,
                output: slot("dynamic")?,
            }
        }
        "AssignCardRemainingCntToBlackboard" => Effect::CardCount {
            key: key("_cardKey")?,
            output: slot(&key("_blackboardKey")?)?,
        },
        "AssignValueToBB" => {
            let copy = v["_copyFromKey"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(str::to_ascii_lowercase);
            let value = copy.as_deref().and_then(strings);
            Effect::String {
                key: key("_blackboardKey")?.to_ascii_lowercase(),
                copy,
                value,
            }
        }
        "MoveNextLevelBranch" => Effect::Branch {
            op: crate::branch_runtime::compile(v, strings)?,
        },
        _ => return Err(format!("empty animated node {class} unsupported")),
    })
}

pub(crate) fn grid(id: &str) -> Option<&'static Vec<(i32, i32)>> {
    static GRIDS: std::sync::OnceLock<std::collections::BTreeMap<String, Vec<(i32, i32)>>> =
        std::sync::OnceLock::new();
    GRIDS
        .get_or_init(|| {
            serde_json::from_str(crate::rule_data_str!("enemy_empty_animated_ranges.json"))
                .expect("empty animated grids")
        })
        .get(id)
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        battle::Battle,
        enemy_casting_buff::Plan,
        enemy_skill::EnemySkillImpl,
        event::{NullSink, Side},
        fp::Fp,
        world::{EnemyComp, Uid},
    };
    use std::sync::Arc;
    fn field(id: &str, key: &str) -> (Battle<NullSink>, Uid, Plan) {
        field_object(id, key, None)
    }
    fn field_object(id: &str, key: &str, path: Option<&str>) -> (Battle<NullSink>, Uid, Plan) {
        let data = crate::c10e_tests::data().unwrap();
        let mut b = Battle::new(data, &crate::c13_tests::basic(), NullSink, false).unwrap();
        let db: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(data.root.join("levels/enemydata/enemy_database.json"))
                .unwrap(),
        )
        .unwrap();
        let row = &db["enemies"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["key"] == id)
            .unwrap()["value"][0]["enemyData"];
        let t = &mut b.level.enemies[0];
        t.key = id.into();
        t.prefab = id.into();
        t.skills_raw = row["skills"].as_array().unwrap().clone();
        if let Some(sp) = row["spData"].as_object() {
            t.sp_data = Some(crate::data::EnemySpData {
                sp_type: sp["spType"].as_i64().unwrap(),
                max_sp: sp["maxSp"].as_i64().unwrap(),
                init_sp: sp["initSp"].as_i64().unwrap(),
                increment: Fp::from_data(sp["increment"].as_f64().unwrap()),
            });
        }
        t.talent_bb = row["talentBlackboard"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| {
                (
                    v["key"].as_str().unwrap().into(),
                    v["value"].as_f64().unwrap(),
                    v["valueStr"].as_str().map(str::to_string),
                )
            })
            .collect();
        let skill = t.skills_raw.iter().find(|s| s["prefabKey"] == key).unwrap();
        let object = crate::enemy_skill_objects::catalog().enemies[id]
            .iter()
            .find(|o| o.skill_key == key && path.is_none_or(|path| o.path == path))
            .unwrap();
        let mut plan = crate::enemy_casting_buff::compile_skill(t, skill, object).unwrap();
        plan.mode = None; // isolate the ability from unrelated mode attach effects
        t.skills = vec![EnemySkillImpl::CastingBuff {
            plan: Arc::new(plan.clone()),
        }];
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(1000);
        raw[Attr::AttackSpeed.idx()] = Fp::from_int(100);
        raw[Attr::BaseAttackTime.idx()] = Fp::ONE;
        let owner = b
            .world
            .spawn(Side::Enemy, 1, (Fp::ONE, Fp::ONE), AttrSet::new(raw));
        b.buffs.ensure_owner(owner);
        b.world.unit_meta[owner as usize].id = id.into();
        b.world.unit_meta[owner as usize].native_kind = "Enemy";
        b.world.enemy[owner as usize] = Some(EnemyComp {
            template: 0,
            block_cost: 1,
            apply_way: 1,
            range_radius: Fp::from_int(10),
            life_point_reduce: 1,
            flying: false,
            unblockable: false,
            unharmful: false,
            always_count_as_killed: false,
        });
        b.world.enemy_skill_cd[owner as usize] = vec![(plan.init_cooldown, 0)];
        b.live_enemies.push(owner);
        b.sched.wave_live += 1;
        (b, owner, plan)
    }
    #[test]
    // TEXT enemy_10085_hllevi Roar.attack_speed "降低全场我方单位的攻击速度，持续一定时间"
    fn roar_changes_only_hostile_attack_speed_for_the_blackboard_duration() {
        let (mut b, owner, plan) = field("enemy_10085_hllevi", "Roar");
        let attrs = b.world.attrs[owner as usize];
        let ally = b
            .world
            .spawn(Side::Ally, 1, (Fp::from_int(20), Fp::ONE), attrs);
        let friend = b
            .world
            .spawn(Side::Enemy, 1, (Fp::from_int(2), Fp::ONE), attrs);
        for u in [ally, friend] {
            b.buffs.ensure_owner(u);
            b.world.unit_meta[u as usize].actual_character = true;
        }
        let amount = plan.active[0]
            .mods
            .iter()
            .find(|(a, _, _)| *a == Attr::AttackSpeed)
            .unwrap()
            .2;
        assert!(amount < Fp::ZERO);
        let life = plan.active[0].life.unwrap();
        assert!(b.casting_start(owner, 0, None));
        assert_eq!(
            b.world.attrs[ally as usize].get(Attr::AttackSpeed),
            Fp::from_int(100)
        );
        b.play_time += plan.pre_delay;
        b.enemy_casting_tick(owner);
        assert_eq!(
            b.world.attrs[ally as usize].get(Attr::AttackSpeed),
            Fp::from_int(100) + amount
        );
        assert_eq!(
            b.world.attrs[friend as usize].get(Attr::AttackSpeed),
            Fp::from_int(100)
        );
        assert_eq!(
            b.world.attrs[owner as usize].get(Attr::AttackSpeed),
            Fp::from_int(100)
        );
        b.dt = life + Fp::ONE;
        b.tick_buffs(ally);
        b.flush_finished_buffs_native(ally);
        assert_eq!(
            b.world.attrs[ally as usize].get(Attr::AttackSpeed),
            Fp::from_int(100)
        );
    }
    #[test]
    // TEXT enemy_10088_hlsnip AddBullet.sp "未携带弹药时原地装弹"
    fn never_trigger_reload_waits_for_explicit_cast_and_only_normal_finish_grants_sp() {
        for normal in [false, true] {
            let (mut b, owner, plan) = field("enemy_10088_hlsnip", "AddBullet");
            assert!(!plan.auto);
            assert!(plan.duration > Fp::ZERO);
            b.world.enemy_sp[owner as usize] = Fp::ZERO;
            b.enemy_casting_tick(owner);
            assert!(b.enemy_casting_held.casts.is_empty());
            assert!(b.casting_start(owner, 0, None));
            assert_eq!(b.world.enemy_sp[owner as usize], Fp::ZERO);
            if normal {
                b.play_time += plan.duration;
                b.enemy_casting_tick(owner);
            } else {
                b.enemy_casting_interrupt(owner, None);
            }
            let amount = b.level.enemies[0]
                .skills_raw
                .iter()
                .find(|s| s["prefabKey"] == "AddBullet")
                .unwrap()["blackboard"]
                .as_array()
                .unwrap()
                .iter()
                .find(|v| v["key"] == "sp")
                .unwrap()["value"]
                .as_f64()
                .unwrap();
            assert_eq!(
                b.world.enemy_sp[owner as usize],
                if normal {
                    Fp::from_data(amount)
                } else {
                    Fp::ZERO
                }
            );
            assert!(b.enemy_casting_held.casts.is_empty());
            b.enemy_casting_tick(owner);
            assert_eq!(
                b.world.enemy_sp[owner as usize],
                if normal {
                    Fp::from_data(amount)
                } else {
                    Fp::ZERO
                }
            );
        }
    }
    #[test]
    // TEXT enemy_10114_ymgsld EndShieldSwitchMode.mode "失去屏障后防御力降低"
    fn mode_after_effect_waits_for_natural_finish_and_cleans_cast_immunity() {
        for normal in [false, true] {
            let (mut b, owner, plan) = field("enemy_10114_ymgsld", "EndShieldSwitchMode");
            b.level.enemies[0].comp = Default::default();
            b.world.comp[owner as usize] = Some(crate::systems::components::CompState {
                mode: 0,
                mode_present: true,
                mode_known: true,
                default_mode: Some(0),
                ..Default::default()
            });
            assert_eq!(plan.after_affect.len(), 1);
            assert!(b.casting_start(owner, 0, None));
            assert_eq!(b.world.comp[owner as usize].as_ref().unwrap().mode, 0);
            let mut stun = crate::buff::BuffSpec::simple(
                "text_stun_probe",
                crate::buff::SourceKind::Abnormal,
                Some(Fp::ONE),
                vec![],
            );
            stun.abnormal = crate::buff::ABN_STUNNED;
            let spec = b.buffs.register(stun);
            b.add_buff(spec, owner, Some(owner));
            assert_eq!(
                b.world.abnormal[owner as usize] & crate::buff::ABN_STUNNED,
                0
            );
            if normal {
                b.play_time += plan.duration;
                b.enemy_casting_tick(owner);
            } else {
                b.enemy_casting_interrupt(owner, None);
            }
            assert_eq!(
                b.world.comp[owner as usize].as_ref().unwrap().mode,
                u8::from(normal)
            );
            assert!(b.enemy_casting_held.instances.is_empty());
            b.add_buff(spec, owner, Some(owner));
            assert_ne!(
                b.world.abnormal[owner as usize] & crate::buff::ABN_STUNNED,
                0
            );
        }
    }
    #[test]
    // TEXT enemy_2145_cadejo ReviveEnd.owner "全部击倒后依次召唤3个<痛楚化身>"
    fn action_to_owner_end_removes_the_caster_and_preserves_the_external_input_target() {
        let (mut b, owner, plan) = field("enemy_2145_cadejo", "ReviveEnd");
        let target = b.world.spawn(
            Side::Ally,
            1,
            (Fp::ONE, Fp::ONE),
            b.world.attrs[owner as usize],
        );
        b.buffs.ensure_owner(target);
        assert!(plan.action_events.iter().any(|(event, _, _)| *event == 3));
        assert!(b.casting_start(owner, 0, Some(target)));
        assert!(b.world.alive[owner as usize]);
        assert!(b.world.alive[target as usize]);
        b.play_time += plan.duration;
        b.enemy_casting_tick(owner);
        assert!(!b.world.alive[owner as usize]);
        assert!(b.world.alive[target as usize]);
        assert_eq!(
            b.world.finish_reason[owner as usize],
            crate::world::finish::NONE
        );
    }
    #[test]
    // TEXT EnemySkill spCost "技能消耗技力，随后重新冷却"
    fn explicit_cast_uses_the_same_sp_cooldown_and_count_as_automatic_cast() {
        let (mut b, owner, mut plan) = field("enemy_10085_hllevi", "Roar");
        plan.sp_cost = Fp::from_int(2);
        plan.auto = false;
        plan.cooldown = Fp::from_int(5);
        b.level.enemies[0].skills = vec![EnemySkillImpl::CastingBuff {
            plan: Arc::new(plan),
        }];
        b.world.enemy_sp[owner as usize] = Fp::ONE;
        assert!(!b.casting_start(owner, 0, None));
        assert_eq!(b.world.enemy_skill_cd[owner as usize][0].1, 0);
        b.world.enemy_sp[owner as usize] = Fp::from_int(3);
        b.world.alive[owner as usize] = false;
        assert!(!b.casting_start(owner, 0, None));
        assert_eq!(b.world.enemy_sp[owner as usize], Fp::from_int(3));
        assert_eq!(b.world.enemy_skill_cd[owner as usize][0].1, 0);
        b.world.alive[owner as usize] = true;
        assert!(b.casting_start(owner, 0, None));
        assert_eq!(b.world.enemy_sp[owner as usize], Fp::ONE);
        assert_eq!(
            b.world.enemy_skill_cd[owner as usize][0],
            (Fp::from_int(5), 1)
        );
    }

    #[test]
    // TEXT enemy_10001_trslim StartRun "移动速度提升且不可阻挡一段时间"
    fn fleeing_uses_the_authored_speed_and_three_second_block_free_and_skips_waits() {
        use crate::{
            attributes::FormulaItem,
            route::{RoutePlan, Step},
            world::Mover,
        };
        let (mut b, owner, plan) = field("enemy_10001_trslim", "StartRun");
        b.level.enemies[0].comp = Default::default();
        b.world.comp[owner as usize] = Some(crate::systems::components::CompState {
            mode: 0,
            mode_present: true,
            mode_known: true,
            default_mode: Some(0),
            ..Default::default()
        });
        let route = b.plans.len();
        b.plans.push(Some(RoutePlan {
            start: (Fp::ONE, Fp::ONE),
            steps: vec![
                Step::WaitSeconds(Fp::from_int(100)),
                Step::MoveTo {
                    x: Fp::from_int(5),
                    y: Fp::ONE,
                    fallback: false,
                    remain_after: Fp::ZERO,
                },
            ],
            ..Default::default()
        }));
        b.world.mover[owner as usize] = Some(Mover {
            plan: route as u16,
            step: 0,
            wait_until: Some(Fp::from_int(100)),
            speed_per_tick: Fp::ONE,
            fragment_start: Fp::ZERO,
            wave_start: Fp::ZERO,
        });
        b.world.attrs[owner as usize].raw[Attr::MoveSpeed.idx()] = Fp::ONE;
        b.world.attrs[owner as usize].recompute(std::iter::empty());
        assert!(b.casting_start(owner, 0, None));
        b.play_time += plan.duration;
        b.enemy_casting_tick(owner);
        assert_ne!(
            b.world.abnormal[owner as usize] & crate::buff::ABN_BLOCK_FREE,
            0
        );
        assert!(plan
            .events
            .iter()
            .flat_map(|(_, _, bs)| bs)
            .any(|buff| buff.mods.contains(&(
                Attr::MoveSpeed,
                FormulaItem::FinalScaler,
                Fp::from_data(1.5)
            ))));
        assert_eq!(
            b.world.attrs[owner as usize].get(Attr::MoveSpeed),
            Fp::from_data(1.5)
        );
        b.move_enemy(owner);
        assert!(b.world.pos[owner as usize].0 > Fp::ONE);
        b.dt = Fp::from_int(4);
        b.tick_buffs(owner);
        b.flush_finished_buffs_native(owner);
        assert_eq!(
            b.world.abnormal[owner as usize] & crate::buff::ABN_BLOCK_FREE,
            0
        );
    }
    #[test]
    // TEXT enemy_10049_pcaptn_2 SummonSailor "每隔一段时间召唤2名<历险水手>协助作战"
    fn captain_summons_two_real_sailors_on_the_route_with_their_birth_buff() {
        let (mut b, owner, plan) = field("enemy_10049_pcaptn_2", "SummonSailor");
        let mut child = b.level.enemies[0].clone();
        child.key = "enemy_10043_sailor_2".into();
        child.prefab = child.key.clone();
        child.comp = Default::default();
        child.skills.clear();
        child.skill_objects.clear();
        child.skills_raw.clear();
        child.skill_refused.clear();
        child.talent_refused.clear();
        let index = b.level.enemies.len();
        b.level.enemies.push(child);
        b.enemy_refusals_done.push(false);
        b.classes.insert(index, b.classes[0].clone());
        b.level
            .summon_index
            .push(("enemy_10043_sailor_2".into(), index));
        b.register_comp_specs();
        let route = b.plans.iter().position(Option::is_some).unwrap();
        b.world.mover[owner as usize] = Some(crate::world::Mover {
            plan: route as u16,
            step: 0,
            wait_until: None,
            speed_per_tick: Fp::ZERO,
            fragment_start: Fp::ZERO,
            wave_start: Fp::ZERO,
        });
        let before = b.world.len();
        assert!(b.casting_start(owner, 0, None));
        b.play_time += plan.pre_delay;
        b.enemy_casting_tick(owner);
        let children = (before..b.world.len())
            .filter(|&u| b.world.enemy[u].is_some_and(|e| e.template as usize == index))
            .collect::<Vec<_>>();
        assert_eq!(children.len(), 2, "{:?}", b.refused);
        for child in children {
            assert_eq!(b.world.host[child], Some(owner));
            assert!(b.buffs.contains_enabled(
                child as u32,
                "pcaptn_m0_s1[summon_effect]",
                Some(owner)
            ));
        }
    }
    #[test]
    // TEXT enemy_2126_dycyue SendPunchCard "【醉生】往待部署区加入一张“宿傲”"
    fn punch_card_is_added_once_per_spell_and_stops_at_the_blackboard_eight_card_limit() {
        let (mut b, owner, plan) = field("enemy_2126_dycyue", "SendPunchCard");
        b.token_cards.clear();
        for expected in [1, 2, 3, 4, 5, 6, 7, 8, 8] {
            assert!(b.casting_start(owner, 0, None));
            b.play_time += plan.duration;
            b.enemy_casting_tick(owner);
            let cards = b
                .token_cards
                .iter()
                .filter(|c| c.key.as_deref() == Some("trap_790_dytswd"))
                .map(|c| c.cnt)
                .sum::<i64>();
            assert_eq!(cards, expected, "{:?}", b.refused);
        }
    }

    #[test]
    // TEXT EmptyAnimatedAbility owner_behaviours "施放、结束与复活时执行自身效果"
    fn component_owners_have_a_real_cast_producer_for_their_authored_payloads() {
        let paths: Vec<String> = serde_json::from_str(include_str!(
            "../../ak_game/fixtures/enemy_empty_animated_component_paths.json"
        ))
        .unwrap();
        let data = crate::c10e_tests::data().unwrap();
        let db: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(data.root.join("levels/enemydata/enemy_database.json"))
                .unwrap(),
        )
        .unwrap();
        let base = crate::data::Level::load(data, &crate::c13_tests::basic())
            .unwrap()
            .enemies
            .remove(0);
        let mut errors = vec![];
        for path in paths {
            let id = path.split('/').next().unwrap();
            let mut t = base.clone();
            t.key = id.into();
            t.prefab = id.into();
            let row = &db["enemies"]
                .as_array()
                .unwrap()
                .iter()
                .find(|e| e["key"] == id)
                .unwrap()["value"][0]["enemyData"];
            t.skills_raw = row["skills"].as_array().unwrap().clone();
            t.talent_bb = row["talentBlackboard"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| {
                    (
                        v["key"].as_str().unwrap().into(),
                        v["value"].as_f64().unwrap(),
                        v["valueStr"].as_str().map(str::to_string),
                    )
                })
                .collect();
            let p = crate::component::compile(&t, &|_| false);
            fn contains(plan: &Plan, path: &str) -> bool {
                plan.path == path || plan.children.iter().any(|c| contains(c, path))
            }
            if !p.abilities.iter().any(|a| match &a.kind {
                crate::component::CKind::CastingComponent { plan } => contains(plan, &path),
                crate::component::CKind::SkillCast { .. } => crate::enemy_skill_objects::catalog()
                    .enemies[id]
                    .iter()
                    .filter(|o| o.path == a.path)
                    .any(|o| {
                        t.skills_raw
                            .iter()
                            .filter(|r| {
                                r["prefabKey"]
                                    .as_str()
                                    .is_some_and(|key| key.eq_ignore_ascii_case(&o.skill_key))
                            })
                            .any(|r| {
                                crate::enemy_casting_buff::compile_skill(&t, r, o)
                                    .is_ok_and(|plan| contains(&plan, &path))
                            })
                    }),
                _ => false,
            }) {
                let failed = crate::enemy_skill_objects::catalog().enemies[id]
                    .iter()
                    .filter(|o| path.starts_with(&format!("{}/", o.path)))
                    .flat_map(|o| {
                        t.skills_raw
                            .iter()
                            .filter(|r| r["prefabKey"].as_str() == Some(o.skill_key.as_str()))
                            .filter_map(|r| {
                                crate::enemy_casting_buff::compile_skill(&t, r, o).err()
                            })
                    })
                    .collect::<Vec<_>>();
                errors.push(format!(
                    "{path}: parent={failed:?}; {:?}",
                    p.refused
                        .iter()
                        .filter(|r| r
                            .split_once(':')
                            .is_some_and(|(owner, _)| owner == path
                                || path.starts_with(&format!("{owner}/"))))
                        .collect::<Vec<_>>()
                ));
            }
        }
        assert!(errors.is_empty(), "{}", errors.join("\n"));
    }

    #[test]
    // TEXT enemy_2118_dylbhm ChangeYinYang.hp_ratio "改变自身的晦明属性并获得屏障"
    fn yin_yang_shield_uses_live_max_hp_and_collected_count_only_after_rebirth() {
        for reborn in [false, true] {
            let (mut b, owner, plan) = field("enemy_2118_dylbhm", "ChangeYinYang");
            b.level.enemies[0].comp = Default::default();
            b.world.comp[owner as usize] = Some(crate::systems::components::CompState {
                mode: 0,
                mode_present: true,
                mode_known: true,
                default_mode: Some(0),
                ..Default::default()
            });
            let add_mark = |b: &mut Battle<NullSink>, uid: u32, key: &str| {
                let spec = b.buffs.register(crate::buff::BuffSpec::simple(
                    key,
                    crate::buff::SourceKind::EnemyTalent,
                    None,
                    vec![],
                ));
                b.add_buff(spec, uid, Some(uid));
            };
            if reborn {
                add_mark(&mut b, owner, "enemy_dylbhm_after_reborn");
            }
            for _ in 0..2 {
                let ally = b.world.spawn(
                    Side::Ally,
                    1,
                    (Fp::ONE, Fp::ONE),
                    b.world.attrs[owner as usize],
                );
                b.buffs.ensure_owner(ally);
                add_mark(&mut b, ally, "buff_yin");
            }
            assert!(b.casting_start(owner, 0, None));
            b.play_time += plan.pre_delay;
            b.enemy_casting_tick(owner);
            b.dt = Fp::from_data(0.03);
            b.tick_buffs(owner);
            b.flush_finished_buffs_native(owner);
            let shield = b.buffs.by_owner[owner as usize]
                .iter()
                .copied()
                .find(|&id| {
                    !b.buffs.insts[id as usize].finished
                        && b.buffs.spec_of(id).key == "enemy_dylbhm_shield[physical]"
                });
            assert_eq!(shield.is_some(), reborn, "{:?}", b.refused);
            if let Some(shield) = shield {
                let graph = b.buffs.spec_of(shield).graph.as_ref().unwrap();
                let slot = graph.rt_keys.iter().position(|k| k == "dynamic").unwrap();
                assert_eq!(b.rt_bb[&shield][slot], Some(2000.));
                assert_eq!(b.buffs.spec_of(shield).life, Some(Fp::from_int(15)));
                b.dt = Fp::from_int(16);
                b.tick_buffs(owner);
                b.flush_finished_buffs_native(owner);
                assert!(b.buffs.insts[shield as usize].finished);
            }
        }
    }
    #[test]
    // TEXT enemy_1532_minima RefreshShield "周期性刷新可以抵挡物理与法术伤害的屏障，屏障存在期间攻击范围内的其他敌人获得隐匿"
    fn refresh_replaces_all_three_shields_and_activates_the_existing_invisibility_wrapper() {
        let (mut b, owner, plan) = field("enemy_1532_minima", "RefreshShield");
        let mut comp = crate::component::compile(&b.level.enemies[0], &|_| false);
        comp.abilities.retain(|a| {
            a.path
                .starts_with("enemy_1532_minima/Modes/Default/InvisibleAura")
        });
        comp.mode_slot.clear();
        assert!(
            comp.abilities
                .iter()
                .any(|a| a.class == "ActiveAbilityWrapper"),
            "{:?}",
            comp.refused
        );
        b.level.enemies[0].comp = comp;
        b.register_comp_specs();
        b.comp_on_spawn(owner);
        let friend = b.world.spawn(
            Side::Enemy,
            1,
            (Fp::from_int(2), Fp::ONE),
            b.world.attrs[owner as usize],
        );
        b.buffs.ensure_owner(friend);
        b.world.enemy[friend as usize] = b.world.enemy[owner as usize];
        b.live_enemies.push(friend);
        b.sched.wave_live += 1;
        let mut previous = Vec::new();
        for _ in 0..2 {
            assert!(b.casting_start(owner, 0, None));
            b.play_time += plan.duration;
            b.enemy_casting_tick(owner);
            b.comp_update(owner);
            let layers = b.buffs.by_owner[owner as usize]
                .iter()
                .copied()
                .filter(|&id| {
                    !b.buffs.insts[id as usize].finished
                        && [
                            "enemy_minima_shield[a]",
                            "enemy_minima_shield[b]",
                            "enemy_minima_shield[c]",
                        ]
                        .contains(&b.buffs.spec_of(id).key.as_str())
                })
                .collect::<Vec<_>>();
            assert_eq!(layers.len(), 3, "{:?}", b.refused);
            for id in &previous {
                assert!(b.buffs.insts[*id as usize].finished);
            }
            previous = layers;
            assert_ne!(
                b.world.abnormal[friend as usize] & crate::buff::ABN_INVISIBLE,
                0,
                "{:?}",
                b.refused
            );
            assert_eq!(
                b.world.abnormal[owner as usize] & crate::buff::ABN_INVISIBLE,
                0
            );
        }
        let capacity = previous
            .iter()
            .map(|&id| {
                let graph = b.buffs.spec_of(id).graph.as_ref().unwrap();
                let slot = graph.rt_keys.iter().position(|k| k == "dynamic").unwrap();
                b.rt_bb[&id][slot].unwrap()
            })
            .sum::<f32>();
        assert!(capacity > 0.);
        let attacker = b.world.spawn(
            Side::Ally,
            1,
            (Fp::ONE, Fp::ONE),
            b.world.attrs[owner as usize],
        );
        b.buffs.ensure_owner(attacker);
        let hp = b.world.hp[owner as usize];
        b.deal_damage(
            attacker,
            owner,
            Fp::from_f32(capacity),
            crate::data::DamageType::Physical,
            Fp::ZERO,
            Fp::ZERO,
        );
        assert_eq!(b.world.hp[owner as usize], hp);
        b.flush_finished_buffs_native(owner);
        b.comp_update(owner);
        assert_eq!(
            b.world.abnormal[friend as usize] & crate::buff::ABN_INVISIBLE,
            0,
            "refused={:?}, layers={:?}, aura={:?}, component={:?}",
            b.refused,
            previous
                .iter()
                .map(|&id| (
                    b.buffs.spec_of(id).key.clone(),
                    b.buffs.insts[id as usize].finished,
                    b.rt_bb.get(&id)
                ))
                .collect::<Vec<_>>(),
            b.buffs.by_owner[owner as usize]
                .iter()
                .filter(|&&id| b.buffs.spec_of(id).key == "enemy_minima_shield[aura]")
                .map(|&id| (id, b.buffs.insts[id as usize].finished))
                .collect::<Vec<_>>(),
            b.world.comp[owner as usize]
        );
    }
    #[test]
    // TEXT enemy_2148_shorbb Revive "洛伦茨，扰动之谬被击杀后解除无敌并开始行动"
    fn authored_global_uid_writer_and_reader_trigger_the_real_named_revive_skill() {
        let (mut b, owner, plan) = field("enemy_2148_shorbb", "Revive");
        b.level.enemies[0].comp = Default::default();
        b.level.enemies[0]
            .comp
            .abilities
            .push(crate::enemy_casting_buff::component(
                &plan,
                plan.family_mask,
            ));
        b.register_comp_specs();
        b.comp_on_spawn(owner);
        let p = crate::enemy_casting_buff::with_fields(
            crate::prefab::get().enemy("enemy_2148_shorbb").unwrap(),
            "enemy_2148_shorbb",
        )
        .unwrap();
        let raw = p
            .comps
            .iter()
            .flat_map(|c| c.buffs.values())
            .flatten()
            .find(|b| b.template == "enemy_shorbb_passive")
            .unwrap();
        let bound = crate::component::bind_buff(raw, &|_| None, true, true)
            .unwrap()
            .unwrap();
        let spec = crate::systems::components::spec_of(
            &bound,
            crate::buff::SourceKind::EnemyTalent,
            &mut b.programs,
        );
        let spec = b.buffs.register(spec);
        b.add_buff(spec, owner, Some(owner));
        assert_eq!(
            b.enemy_casting_bridge
                .global
                .get(&("ROGUELIKE".into(), "uid_trap_boss".into())),
            Some(&crate::enemy_casting_bridge::GlobalValue::Text(
                owner.to_string()
            ))
        );
        let source = b.world.spawn(
            Side::Enemy,
            1,
            (Fp::ONE, Fp::ONE),
            b.world.attrs[owner as usize],
        );
        b.buffs.ensure_owner(source);
        let data=crate::nodes::prefab_buff_of_template_json(&serde_json::json!({"buffKey":"text_boss_change","templateKey":"trap_shbctl_boss_change","lifeTimeType":"IMMEDIATELY","overrideOnEventPriority":true,"onEventPriority":"DEFAULT","attributes":{"abnormalFlags":[],"abnormalImmunes":[],"abnormalAntis":[],"abnormalCombos":[],"abnormalComboImmunes":[],"attributeModifiers":[]}})).unwrap();
        let bound = crate::component::bind_buff(&data, &|_| None, true, true)
            .unwrap()
            .unwrap();
        let spec = crate::systems::components::spec_of(
            &bound,
            crate::buff::SourceKind::EnemyTalent,
            &mut b.programs,
        );
        let spec = b.buffs.register(spec);
        b.add_buff(spec, source, Some(source));
        assert!(
            b.enemy_casting_held.casts.contains_key(&(owner, 0)),
            "{:?}",
            b.refused
        );
        assert!(!b
            .enemy_casting_held
            .casts
            .keys()
            .any(|(uid, _)| *uid == source));
        b.enemy_casting_interrupt(owner, None);
        b.enemy_casting_bridge.global.clear();
        let before = b.node_refusal_epoch;
        b.add_buff(spec, source, Some(source));
        assert!(b.node_refusal_epoch > before);
        assert!(b.enemy_casting_held.casts.is_empty());
    }
    #[test]
    // TEXT enemy_2126_dycyue SummonBody "周期性召唤宿傲"
    fn summon_body_uses_the_live_branch_index_and_real_extra_route_without_a_default_index() {
        for action_index in [Some(0.), Some(1.), None] {
            let (mut b, owner, plan) = field("enemy_2126_dycyue", "SummonBody");
            let mut child = b.level.enemies[0].clone();
            child.key = "enemy_2128_dysuib".into();
            child.prefab = child.key.clone();
            child.comp = Default::default();
            child.skills.clear();
            child.skills_raw.clear();
            child.skill_objects.clear();
            child.skill_refused.clear();
            child.talent_refused.clear();
            let index = b.level.enemies.len();
            b.level.enemies.push(child);
            b.enemy_refusals_done.push(false);
            b.classes.insert(index, b.classes[0].clone());
            let mut fake = b.level.enemies[index].clone();
            fake.key = "enemy_2132_dyfake".into();
            fake.prefab = fake.key.clone();
            let fake_index = b.level.enemies.len();
            b.level.enemies.push(fake);
            b.enemy_refusals_done.push(false);
            b.classes.insert(fake_index, b.classes[0].clone());
            b.register_comp_specs();
            let raw: serde_json::Value = serde_json::from_str(
                &std::fs::read_to_string(
                    crate::c10e_tests::data()
                        .unwrap()
                        .root
                        .join("levels/obt/roguelike/ro1/level_rogue1_1-1.json"),
                )
                .unwrap(),
            )
            .unwrap();
            let branches = serde_json::json!({"dycyue_body":{"phases":[{"preDelay":0.,"actions":[{
                "actionType":0,"key":"enemy_2128_dysuib","count":1,"preDelay":0.,"interval":1.,"routeIndex":0,"blockFragment":false
            }]}]}});
            let route = b.plans.iter().position(Option::is_some).unwrap();
            let extra = serde_json::json!([raw["routes"][route].clone()]);
            b.branch_runtime =
                crate::branch_runtime::BranchRuntime::new(&branches, &extra, &[]).unwrap();
            if let Some(value) = action_index {
                let mut spec = crate::buff::BuffSpec::simple(
                    "enemy_dycyue_branch_buff",
                    crate::buff::SourceKind::EnemyTalent,
                    None,
                    vec![],
                );
                spec.graph = Some(Arc::new(crate::nodes::Graph {
                    rt: vec![crate::nodes::RtInit {
                        init: Some(value),
                        own: true,
                    }],
                    rt_keys: vec!["action_index".into()],
                    ..Default::default()
                }));
                let spec = b.buffs.register(spec);
                b.add_buff(spec, owner, Some(owner));
            }
            let before = b.world.len();
            let started = b.casting_start(owner, 0, None);
            b.play_time += plan.pre_delay;
            b.enemy_casting_tick(owner);
            if action_index == Some(0.) {
                assert!(started, "{:?}", b.refused);
                assert_eq!(b.world.len(), before + 2, "{:?}", b.refused);
                let fake = b.world.enemy[before].unwrap();
                let body = b.world.enemy[before + 1].unwrap();
                assert_eq!(fake.template as usize, fake_index);
                assert_eq!(body.template as usize, index);
                assert!(fake.unharmful && body.unharmful);
                assert!(b.sched.unmanaged.contains(&(before as u32)));
                assert!(!b.sched.unmanaged.contains(&((before + 1) as u32)));
                assert!(b.world.mover[before].is_some());
                assert_eq!(
                    b.world.mover[before].unwrap().plan,
                    b.world.mover[before + 1].unwrap().plan
                );
                assert!(b.buffs.contains_enabled(
                    before as u32,
                    "enemy_dycyue_summon_body[time_kill]",
                    Some(owner)
                ));
                b.dt = Fp::from_int(4);
                b.tick_buffs(before as u32);
                b.flush_finished_buffs_native(before as u32);
                assert!(!b.world.alive[before]);
                assert!(b.world.alive[before + 1]);
            } else {
                assert_eq!(b.world.len(), before);
                if action_index.is_some() {
                    assert!(
                        b.refused
                            .iter()
                            .any(|(_, why)| why.contains("action_index")),
                        "{:?}",
                        b.refused
                    );
                }
            }
        }
    }
    #[test]
    // TEXT enemy_2119_dyshhj HpTriggerBoombard.side "生命值低于一定比例时，立即发动一次使全场单位强制撤退的【不寐】"
    fn bombard_sequence_chooses_its_real_side_before_the_following_global_payload() {
        for side in 0..3 {
            let (mut b, owner, plan) = field("enemy_2119_dyshhj", "HpTriggerBoombard");
            b.level.enemies[0].comp = Default::default();
            b.world.comp[owner as usize] = Some(crate::systems::components::CompState {
                mode: 0,
                mode_present: true,
                mode_known: true,
                default_mode: Some(0),
                ..Default::default()
            });
            let mid = Fp::from_int(b.level.width as i64 - 1).div(Fp::from_int(2));
            b.world.pos[owner as usize].0 = match side {
                0 => Fp::ZERO,
                1 => mid,
                _ => Fp::from_int(b.level.width as i64 - 1),
            };
            assert_eq!(plan.class, "AbilitySequenceGroup");
            assert!(b.casting_start(owner, 0, None), "{:?}", b.refused);
            b.enemy_casting_tick(owner);
            assert_eq!(
                b.world.comp[owner as usize].as_ref().unwrap().mode,
                if side == 0 { 1 } else { 2 },
                "{:?}",
                b.refused
            );
            assert!(b.world.alive[owner as usize]);
        }
    }
    #[test]
    // TEXT enemy_2119_dyshhj landing_duration "并停留在场上一段时间"
    fn skill_activation_flag_stops_new_uses_until_its_actual_buff_expires() {
        let (mut b, owner, _) = field("enemy_10085_hllevi", "Roar");
        b.world.enemy_skill_cd[owner as usize][0].0 = Fp::ZERO;
        let raw=crate::nodes::prefab_buff_of_template_json(&serde_json::json!({
            "buffKey":"text_skill_not_activatable","templateKey":"empty","overrideOnEventPriority":true,"onEventPriority":"DEFAULT",
            "lifeTimeType":"LIMITED","lifeTime":1.,"attributes":{"abnormalFlags":["SKILL_NOT_ACTIVATABLE"],"abnormalImmunes":[],"abnormalAntis":[],"abnormalCombos":[],"abnormalComboImmunes":[],"attributeModifiers":[]}
        })).unwrap();
        let bound = crate::enemy_casting_buff::bind_literal(&raw, &|_| None, true, true)
            .unwrap()
            .unwrap();
        let spec = crate::systems::components::spec_of(
            &bound,
            crate::buff::SourceKind::EnemyTalent,
            &mut b.programs,
        );
        let spec = b.buffs.register(spec);
        b.add_buff(spec, owner, Some(owner));
        assert!(b.native_buff_any_flag(owner, &[24]).unwrap());
        b.enemy_casting_tick(owner);
        assert_eq!(b.world.enemy_skill_cd[owner as usize][0].1, 0);
        assert!(b.enemy_casting_held.casts.is_empty());
        let op = b.deploy_squad_unit(
            0,
            crate::data::Cell { row: 0, col: 0 },
            crate::snapshot::Direction::Right,
            0,
        );
        let mut ready = b.skill_state(op).unwrap();
        ready.sp = Fp::from_int(999);
        b.set_skill_state(op, ready);
        assert!(b.skill_ready(op));
        b.add_buff(spec, op, Some(owner));
        assert!(!b.skill_ready(op));
        assert!(!b.cast_skill(op, "text"));
        b.dt = Fp::from_int(2);
        b.tick_buffs(owner);
        b.flush_finished_buffs_native(owner);
        assert!(!b.native_buff_any_flag(owner, &[24]).unwrap());
        b.enemy_casting_tick(owner);
        assert_eq!(b.world.enemy_skill_cd[owner as usize][0].1, 1);
        b.tick_buffs(op);
        b.flush_finished_buffs_native(op);
        assert!(b.skill_ready(op));
    }
    #[test]
    // TEXT enemy_2119_dyshhj SuicideBoombard.location "战斗经过较长时间后，发动一次【不寐】后退场"
    fn real_suicide_sequence_captures_a_position_and_its_blink_consumes_that_same_value() {
        let (mut b, owner, group) = field("enemy_2119_dyshhj", "SuicideBoombard");
        // Drive the original first child through the ordinary cast slot;
        // the separate full-parent test retains every authored child.
        let mut first = (*group.children[0]).clone();
        first.mode = None;
        b.level.enemies[0].skills = vec![EnemySkillImpl::CastingBuff {
            plan: Arc::new(first),
        }];
        b.level.enemies[0].comp = Default::default();
        b.world.comp[owner as usize] = Some(crate::systems::components::CompState {
            mode: 0,
            mode_present: true,
            mode_known: true,
            default_mode: Some(0),
            ..Default::default()
        });
        let target = b.deploy_squad_unit(
            0,
            crate::data::Cell { row: 0, col: 2 },
            crate::snapshot::Direction::Right,
            0,
        );
        let captured = b.world.pos[target as usize];
        b.world.pos[owner as usize] = (Fp::from_int(5), Fp::ONE);
        assert!(b.casting_start(owner, 0, Some(target)));
        b.enemy_casting_tick(owner);
        assert!(b.world.alive[owner as usize], "{:?}", b.refused);
        let (id,blink,x,y)=(0..b.buffs.insts.len() as u32).filter(|&id|b.buffs.insts[id as usize].owner==target && b.buffs.insts[id as usize].source==Some(owner)).find_map(|id| {
            let graph=b.buffs.spec_of(id).graph.as_ref()?;
            let x=graph.rt_keys.iter().position(|k|k=="location_x")?;
            let y=graph.rt_keys.iter().position(|k|k=="location_y")?;
            let blink=graph.ops(crate::nodes::Ev::BuffStart)?.iter().find(|op|matches!(op,crate::nodes::Op::CastingCleanup(p) if matches!(p.as_ref(),crate::enemy_casting_cleanup::Plan::BlinkMapPosition{cached:Some(_)})))?.clone();
            Some((id,blink,x,y))
        }).unwrap();
        assert_eq!(b.rt_bb[&id][x], Some(2.));
        assert_eq!(b.rt_bb[&id][y], Some(0.));
        assert_eq!(b.world.pos[owner as usize], captured);
        assert_eq!(b.world.pos[target as usize], captured);
        let cx = b.buff_ctx(id);
        b.world.pos[owner as usize] = (Fp::from_int(6), Fp::ONE);
        assert!(b.run_list(&cx, &[blink.clone()]));
        assert_eq!(b.world.pos[owner as usize], captured);
        b.rt_bb.get_mut(&id).unwrap()[x] = None;
        assert!(!b.run_list(&cx, &[blink]));
        assert_eq!(b.world.pos[owner as usize], captured);
        assert!(b
            .refused
            .iter()
            .any(|(_, why)| why.contains("blink location value missing")));
    }
    #[test]
    // TEXT enemy_2119_dyshhj SuicideBoombard.withdraw "【不寐】使目标和周围8格的我方单位强制撤退"
    fn full_suicide_sequence_withdraws_the_matching_character_and_keeps_its_empty_card_buff_until_respawn(
    ) {
        let (mut b, owner, plan) = field("enemy_2119_dyshhj", "SuicideBoombard");
        b.level.enemies[0].comp = Default::default();
        b.world.comp[owner as usize] = Some(crate::systems::components::CompState {
            mode: 0,
            mode_present: true,
            mode_known: true,
            default_mode: Some(0),
            ..Default::default()
        });
        // The original ordinary-character branch creates its empty card
        // Buff before forcing that same real card's Character to withdraw.
        b.ops[0].respawn_time = 70;
        b.ops[0].respawn_time_data = Some(70);
        let target = b.deploy_squad_unit(
            0,
            crate::data::Cell { row: 0, col: 0 },
            crate::snapshot::Direction::Right,
            0,
        );
        let epoch = b.node_refusal_epoch;
        assert!(b.casting_start(owner, 0, None));
        b.enemy_casting_tick(owner);
        b.play_time += plan.duration;
        b.enemy_casting_tick(owner);
        assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
        assert!(!b.world.alive[target as usize]);
        assert!(b.cards[0].on_field.is_none());
        assert!(b.enemy_casting_cards.effects[&0]
            .iter()
            .any(|e| e.key == "enemy_dyshhj_s_withdraw[buff]" && e.value.is_none()));
        assert_eq!(
            b.cards[0].ready_frame - b.frame,
            crate::systems::deploy::respawn_ticks(70)
        );
        b.frame = b.cards[0].ready_frame;
        b.deploy_squad_unit(
            0,
            crate::data::Cell { row: 0, col: 0 },
            crate::snapshot::Direction::Right,
            0,
        );
        assert!(!b.enemy_casting_cards.effects.contains_key(&0));
    }
    #[test]
    // TEXT enemy_10127_rkmbst M1Start._immuneStunWhenAffecting "被<矿工游击队>攻击数次后失去能力"
    fn transition_without_owner_payload_still_has_the_real_cast_and_immunity_lifetime() {
        let (mut b, owner, plan) = field("enemy_10127_rkmbst", "M1Start");
        assert!(super::owns(
            crate::prefab::get().enemy("enemy_10127_rkmbst").unwrap(),
            &plan.path
        ));
        assert!(!plan.auto);
        b.enemy_casting_tick(owner);
        assert!(b.enemy_casting_held.casts.is_empty());
        let hp = b.world.hp[owner as usize];
        assert!(b.casting_start(owner, 0, None));
        let mut stun = crate::buff::BuffSpec::simple(
            "text_transition_stun",
            crate::buff::SourceKind::Abnormal,
            Some(Fp::ONE),
            vec![],
        );
        stun.abnormal = crate::buff::ABN_STUNNED;
        let spec = b.buffs.register(stun);
        b.add_buff(spec, owner, Some(owner));
        assert_eq!(
            b.world.abnormal[owner as usize] & crate::buff::ABN_STUNNED,
            0
        );
        b.play_time += plan.duration;
        b.enemy_casting_tick(owner);
        assert!(b.enemy_casting_held.casts.is_empty());
        assert_eq!(b.world.hp[owner as usize], hp);
        b.add_buff(spec, owner, Some(owner));
        assert_ne!(
            b.world.abnormal[owner as usize] & crate::buff::ABN_STUNNED,
            0
        );
    }
    #[test]
    // TEXT enemy_2126_dycyue SendPunchCard.max_cards "往待部署区加入一张“宿傲”"
    fn overridden_send_card_uses_the_authored_thirteen_only_when_its_comparison_key_is_absent() {
        let (mut b, owner, _) = field("enemy_2126_dycyue", "SendPunchCard");
        let path = crate::c10e_tests::data()
            .unwrap()
            .root
            .join("levels/obt/roguelike/ro5/level_rogue5_b-8.json");
        let raw: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let override_data = &raw["enemyDbRefs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == "enemy_2126_dycyue")
            .unwrap()["overwrittenData"];
        let t = &mut b.level.enemies[0];
        t.skills_raw = override_data["skills"].as_array().unwrap().clone();
        t.talent_bb.clear();
        let row = t
            .skills_raw
            .iter()
            .find(|r| r["prefabKey"] == "SendPunchCard")
            .unwrap();
        let object = crate::enemy_skill_objects::catalog().enemies["enemy_2126_dycyue"]
            .iter()
            .find(|o| o.skill_key == "SendPunchCard")
            .unwrap();
        let mut plan = crate::enemy_casting_buff::compile_skill(t, row, object).unwrap();
        plan.mode = None;
        assert_eq!(plan.init_cooldown, Fp::from_int(99999));
        t.skills = vec![EnemySkillImpl::CastingBuff {
            plan: Arc::new(plan.clone()),
        }];
        b.world.enemy_skill_cd[owner as usize] = vec![(plan.init_cooldown, 0)];
        b.enemy_casting_tick(owner);
        assert!(b.enemy_casting_held.casts.is_empty());
        for count in 1..=14 {
            assert!(b.casting_start(owner, 0, None));
            b.play_time += plan.duration;
            b.enemy_casting_tick(owner);
            let cards = b
                .token_cards
                .iter()
                .filter(|c| c.key.as_deref() == Some("trap_790_dytswd"))
                .map(|c| c.cnt)
                .sum::<i64>();
            assert_eq!(cards, count.min(13), "{:?}", b.refused);
        }
    }
    #[test]
    fn fixed_original_skill_objects_use_the_real_normal_binding_path() {
        let paths: Vec<String> =
            serde_json::from_str(include_str!("../../ak_game/fixtures/enemy_empty_animated_paths.json"))
                .unwrap();
        let mut errors = Vec::new();
        for path in paths {
            let id = path.split('/').next().unwrap();
            let object = crate::enemy_skill_objects::catalog().enemies[id]
                .iter()
                .find(|o| o.path == path)
                .unwrap();
            let (mut b, _, _) = field_object(id, &object.skill_key, Some(&path));
            let t = &mut b.level.enemies[0];
            t.comp = crate::component::compile(t, &|_| false);
            crate::enemy_skill_objects::compile(t);
            if !t
                .skills
                .iter()
                .any(|s| matches!(s,EnemySkillImpl::CastingBuff{plan} if plan.path==path))
            {
                errors.push(format!("{path}: {:?}", t.skill_refused));
            }
        }
        assert!(errors.is_empty(), "{}", errors.join("\n"));
    }
}
