//! Literal, data-driven CastSkill sequence/parallel effects.
use crate::{component::CBuff, fp::Fp, opskill::SkillPlan, selector_runtime::SelectorSpec};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};

#[derive(Clone, Debug)]
pub struct Pull {
    pub force: Fp,
    pub duration: Fp,
}
#[derive(Clone, Debug)]
pub struct Leaf {
    pub start: Fp,
    pub end: Fp,
    pub hits: Vec<Fp>,
    pub selector: Arc<SelectorSpec>,
    pub scale: Fp,
    pub damage: bool,
    pub damage_type: crate::data::DamageType,
    pub pull: Option<Pull>,
    pub buffs: Vec<CBuff>,
    pub during: Vec<CBuff>,
}
#[derive(Clone, Debug)]
pub struct Proc {
    pub probability: Fp,
    pub scale: Fp,
    pub duration: Fp,
    pub penetration: Fp,
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub selector: Arc<SelectorSpec>,
    pub leaves: Vec<Leaf>,
    pub duration: Fp,
    pub proc: Option<Proc>,
}

fn sources() -> &'static Value {
    static A: OnceLock<Value> = OnceLock::new();
    A.get_or_init(|| {
        serde_json::from_str(crate::rule_data_str!("group_skill_effects.json"))
            .expect("group skill operands")
    })
}
fn num(v: &Value, k: &str) -> Result<f64, String> {
    v[k].as_f64()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("group skill missing number {k}"))
}
fn text<'a>(v: &'a Value, k: &str) -> Result<&'a str, String> {
    v[k].as_str()
        .ok_or_else(|| format!("group skill missing string {k}"))
}
fn buffs(values: &Value, bb: &BTreeMap<String, f64>, enemy: bool) -> Result<Vec<CBuff>, String> {
    let mut out = Vec::new();
    for raw in values.as_array().ok_or("group skill Buff data missing")? {
        if let Some(mut b) = crate::component::bind_buff(
            &crate::prefab::buff_of(raw),
            &|k| bb.get(k).copied(),
            enemy,
            true,
        )? {
            crate::opskill::retain_level_blackboard(&mut b, bb);
            out.push(b);
        }
    }
    Ok(out)
}

pub(crate) fn compile(
    owner: Option<&str>,
    components: &[Value],
    lv: &Value,
) -> Result<SkillPlan, String> {
    if let Some(result) = crate::prefab_ability_group::compile(components, lv) {
        return result;
    }
    // [STUB AbilitySequenceGroup] Static compilation uses the authored owner
    // asset; combat still supplies its actual owner through the ordinary path.
    let root_path = components
        .iter()
        .find(|c| c["class"] == "CastSkill")
        .and_then(|c| c["go_path"].as_str())
        .ok_or("group CastSkill absent")?;
    let owner = owner
        .or_else(|| sources()["owners"][root_path].as_str())
        .ok_or("group skill owner asset missing")?;
    let cast = components
        .iter()
        .find(|c| c["class"] == "CastSkill")
        .ok_or("group CastSkill missing")?;
    let root = text(cast, "go_path")?;
    let cf = &cast["fields"];
    if cf["_allowNoTarget"] != 0 || cf["_switchToState"] != 1 {
        return Err("group skill cast options unsupported".into());
    }
    let bb = crate::skill::blackboard(&lv["blackboard"]);
    if !crate::skill::render(lv["description"].as_str().unwrap_or(""), &bb)
        .2
        .is_empty()
    {
        return Err("group skill description operands missing".into());
    }
    if lv["blackboard"].as_array().is_none_or(|a| {
        a.iter()
            .any(|v| v["value"].as_f64().is_none_or(|n| !n.is_finite()))
    }) {
        return Err("group skill invalid blackboard".into());
    }
    let prefab = crate::predefined_assets::prefab(&serde_json::json!({"components":components}));
    let trigger = cf["_trigger"]["$ref"]
        .as_str()
        .ok_or("group skill trigger missing")?;
    let path = trigger
        .split('#')
        .next()
        .ok_or("group skill trigger path")?;
    let mut trigger_comp = prefab
        .comps
        .iter()
        .find(|c| c.path == path && c.class == "SelectorTrigger")
        .ok_or("group selector trigger missing")?
        .clone();
    trigger_comp
        .opts
        .insert("_selector".into(), cf["_rangeToShow"].clone());
    let selector =
        crate::selector_runtime::compile_selector(&prefab, &trigger_comp, &|k| bb.get(k).copied())?;
    let clip = |key: &str| -> Result<&Value, String> {
        sources()["animations"][owner]["front"]
            .get(key)
            .ok_or_else(|| format!("group skill missing animation {owner}/{key}"))
    };
    let mut begin = Fp::ZERO;
    if cf["_playSkillBeginAnim"] == 1 {
        begin = Fp::from_data(num(clip(text(cf, "_beginAnim")?)?, "duration")?);
    }
    let mut leaves = Vec::new();
    struct Bind<'a> {
        components: &'a [Value],
        prefab: &'a crate::prefab::EnemyPrefab,
        bb: &'a BTreeMap<String, f64>,
        owner: &'a str,
    }
    fn walk(
        b: &Bind<'_>,
        reference: &str,
        start: Fp,
        leaves: &mut Vec<Leaf>,
        depth: usize,
    ) -> Result<Fp, String> {
        if depth > 16 {
            return Err("group skill cyclic/deep reference".into());
        }
        let (path, class) = reference
            .split_once('#')
            .ok_or("group skill reference malformed")?;
        let raw = b
            .components
            .iter()
            .find(|c| c["go_path"] == path && c["class"] == class)
            .ok_or_else(|| format!("group skill child absent {reference}"))?;
        let f = &raw["fields"];
        if matches!(class, "AbilitySequenceGroup" | "AbilityParallelGroup") {
            if !f["_selector"].is_null()
                || [
                    "_enableLoop",
                    "_alwaysNext",
                    "_forceNextIfCastFail",
                    "_checkCanUseSubAbility",
                    "_interruptIfTargetDead",
                    "_castToInputPosIfTargetInvalid",
                ]
                .iter()
                .any(|k| f[*k] == 1)
            {
                return Err("group skill looping/failure policy unsupported".into());
            }
            let mut end = start;
            let mut child_ends = Vec::new();
            let mut ranges = Vec::new();
            for r in f["_abilities"].as_array().ok_or("group children absent")? {
                let at = if class == "AbilitySequenceGroup" {
                    end
                } else {
                    start
                };
                let first = leaves.len();
                end = walk(
                    b,
                    r["$ref"].as_str().ok_or("group child reference absent")?,
                    at,
                    leaves,
                    depth + 1,
                )?;
                child_ends.push(end);
                ranges.push(first..leaves.len());
            }
            if child_ends.is_empty() {
                return Err("empty skill group".into());
            }
            if class == "AbilityParallelGroup" {
                end = if f["_finishAllAbilitiesIfOneFinish"] == 1 {
                    *child_ends.iter().min().unwrap()
                } else {
                    *child_ends.iter().max().unwrap()
                };
                for range in ranges {
                    for leaf in &mut leaves[range] {
                        leaf.end = leaf.end.min(end);
                        leaf.hits.retain(|t| *t < end);
                    }
                }
            }
            return Ok(end);
        }
        if !matches!(
            class,
            "MultiMeleeAttack" | "MultiRangedAttack" | "MeleeAttack" | "RangedAttack"
        ) {
            return Err(format!("group skill child class {class} unsupported"));
        }
        let damage_type=authored_damage_type(f)?;
        if !matches!(f["_timeMode"].as_i64(),Some(1|2))
            || [
                "_refreshTimesOnCastStart",
                "_refreshTimesOnCheckAnotherSpell",
                "_waitAttackEventForAllAttacks",
                "_splitDamage",
            ]
            .iter()
            .any(|k| f[*k] == 1)
        {
            return Err("group skill child timing/split options unsupported".into());
        }
        let prefix = text(&f["_metadata"], "blackboardPrefix")?;
        let get = |key: &str| {
            b.bb.get(&format!("{prefix}{key}"))
                .copied()
                .or_else(|| b.bb.get(key).copied())
        };
        let scale = Fp::from_data(get(text(f, "_atkScaleKey")?).unwrap_or(num(f, "_atkScale")?));
        let count = if class.starts_with("Multi") {
            num(f, "_additionalTimes")? as usize + 1
        } else {
            1
        };
        if count == 0 || count > 1024 {
            return Err("group skill spell count invalid".into());
        }
        let (length,pre)=if let Some(timing)=fixed_attack_timing(f)?{timing}else{
        let anim = text(f, "_animKey")?;
        let clip = sources()["animations"][b.owner]["front"]
            .get(anim)
            .ok_or_else(|| format!("group skill animation missing {anim}"))?;
        let length = Fp::from_data(num(clip, "duration")?);
        let pre = if f["_waitForAttackEvent"] == 1 {
            Fp::from_data(
                clip["events"]
                    .as_array()
                    .ok_or("group animation events absent")?
                    .iter()
                    .find(|v| v["name"] == "OnAttack")
                    .and_then(|v| v["t"].as_f64())
                    .ok_or("group animation attack event absent")?,
            )
        } else {
            Fp::from_data(num(f, "_preDelay")?)
        };
            (length,pre)
        };
        let interval = if count > 1 {
            Fp::from_data(get("hit_interval").ok_or("group multi-spell hit_interval absent")?)
        } else {
            Fp::ZERO
        };
        if count > 1 && interval <= Fp::ZERO {
            return Err("group multi-spell interval must be positive".into());
        }
        // [STUB AbilitySequenceGroup/AbilityParallelGroup] Description's
        // repeated slashes use the authored hit_interval; parallel branches
        // share their start and the serialized first-finish policy.
        let end = start
            + if count > 1 {
                pre + interval.mul(Fp::from_int(count as i64))
            } else {
                length.max(pre)
            };
        let hits = (0..count)
            .map(|i| start + pre + interval.mul(Fp::from_int(i as i64)))
            .collect();
        let comp = b
            .prefab
            .comps
            .iter()
            .find(|c| c.path == path && c.class == class)
            .ok_or("group converted child absent")?;
        let selector = crate::selector_runtime::compile_selector(b.prefab, comp, &get)?;
        let pull = if let Some(key) = f["_projectileKey"].as_str().filter(|k| !k.is_empty()) {
            let p = sources()["harpoons"]
                .get(key)
                .ok_or_else(|| format!("group projectile unsupported/missing {key}"))?;
            Some(Pull {
                force: Fp::from_data(get("force").ok_or("group harpoon force blackboard missing")?),
                duration: Fp::from_data(num(p, "_linkDuration")?),
            })
        } else {
            None
        };
        let mut leaf_bb = b.bb.clone();
        for (key, value) in b.bb {
            if let Some(key) = key.strip_prefix(prefix) {
                leaf_bb.insert(key.into(), *value);
            }
        }
        let during = match b
            .components
            .iter()
            .find(|c| c["go_path"] == path && c["class"] == "BuffDuringCastingFixed")
        {
            Some(c) => buffs(&c["fields"]["_buffs"], &leaf_bb, false)?,
            None => Vec::new(),
        };
        leaves.push(Leaf {
            start,
            end,
            hits,
            selector: Arc::new(selector),
            scale,
            damage: scale > Fp::ZERO,
            damage_type,
            pull,
            buffs: buffs(&f["_activeBuffs"], &leaf_bb, true)?,
            during,
        });
        Ok(end)
    }
    let root_class = components
        .iter()
        .find(|c| {
            c["go_path"] == root
                && matches!(
                    c["class"].as_str(),
                    Some("AbilitySequenceGroup" | "AbilityParallelGroup")
                )
        })
        .and_then(|c| c["class"].as_str())
        .ok_or("group skill root missing")?;
    let duration = walk(
        &Bind {
            components,
            prefab: &prefab,
            bb: &bb,
            owner,
        },
        &format!("{root}#{root_class}"),
        begin,
        &mut leaves,
        0,
    )?;
    let mut skill_start = Vec::new();
    for c in components
        .iter()
        .filter(|c| c["go_path"] == root && c["class"] == "BuffDuringSkill")
    {
        skill_start.extend(buffs(&c["fields"]["_buffs"], &bb, false)?);
    }
    Ok(SkillPlan {
        group_cast: Some(Arc::new(Plan {
            selector: Arc::new(selector),
            leaves,
            duration,
            proc: None,
        })),
        skill_start,
        infinite: true,
        switch_state: true,
        recover_sp_when_affecting: Some(cf["_allowSpRecoveryWhenAffecting"] == 1),
        ..Default::default()
    })
}

/// [STUB HarpoonProjectile] Literal force/weight tiers, tiles per second;
/// no observed trajectory fitting. Immune units are rejected by the consumer.
pub fn pull_speed(force: Fp, mass: i64) -> Fp {
    Fp::from_data(match force.to_f64().floor() as i64 - mass {
        i64::MIN..=-3 => 0.0,
        -2 => 0.1,
        -1 => 0.4,
        0 => 1.6,
        1 => 2.5,
        2 => 3.5,
        _ => 4.0,
    })
}

/// Shared MeleeAttack/RangedAttack payload fields, also used by predefined skills.
fn authored_damage_type(f:&Value)->Result<crate::data::DamageType,String>{
    if f["_useDynamicAttackType"]!=0{return Err("group dynamic attack type Host pending".into());}
    match f["_damageType"].as_i64(){Some(1)=>Ok(crate::data::DamageType::Physical),Some(2)=>Ok(crate::data::DamageType::Magical),Some(3)=>Ok(crate::data::DamageType::True),_=>Err("group damage type missing/unknown".into())}
}
/// AbstractAnimatedAbility FIXED_TIME2: cooldown is serialized, no clip lookup.
fn fixed_attack_timing(f:&Value)->Result<Option<(Fp,Fp)>,String>{
    if f["_timeMode"]!=2{return Ok(None);}
    if f["_waitForAttackEvent"]!=0{return Err("group fixed-time event-wait Host pending".into());}
    // f91530 still scales an actual clip even in FIXED_TIME. The source
    // empty-Animator branch keeps animScale=1; other clip hosts remain pending.
    if text(f,"_animKey")?!=""{return Err("group fixed-time clip scaling Host pending".into());}
    let duration=Fp::from_data(num(f,"_cooldown")?);
    let pre=Fp::from_data(num(f,"_preDelay")?).min(duration);
    Ok(Some((duration,pre)))
}
#[cfg(all(test, feature = "repo-tests"))]mod e1e_tests{
    use super::*;
    #[test]fn e1e_actual_collapse_attack_reads_true_damage_and_fixed_time(){
        let raw=&crate::predefined_assets::doc()["skills"]["sktok_dupilr"];
        let attack=raw["components"].as_array().unwrap().iter().find(|c|c["go_path"]=="sktok_dupilr/AttackEnemy"&&c["class"]=="MeleeAttack").unwrap();
        let f=&attack["fields"];
        assert!(matches!(authored_damage_type(f).unwrap(),crate::data::DamageType::True));
        assert_eq!(fixed_attack_timing(f).unwrap(),Some((Fp::from_f32(1.5),Fp::from_f32(1.5))));
        let bb=BTreeMap::from([("stun".into(),10.)]);
        let b=buffs(&f["_activeBuffs"],&bb,true).unwrap();
        assert_eq!(b.len(),1);assert_eq!(b[0].life,Some(Fp::from_int(10)));
        assert_ne!(b[0].abnormal&crate::buff::ABN_STUNNED,0);
        // The full skill still refuses an unimplemented child. It cannot be
        // admitted by dropping DeadLike, ally/trap kills or SpawnToken.
        let data=crate::c10e_tests::data().expect("gamedata");
        assert!(compile(Some("trap_043_dupilr"),raw["components"].as_array().unwrap(),&data.skill_table["sktok_dupilr"]["levels"][0]).is_err());
    }
}
