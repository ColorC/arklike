//! [STUB ChannelingMeleeAttack/LrwzrdRangedAttack/RangedAttackWithExtraActions/BuffToOwnerDuringAbility]
//! Literal channel/beam/tile-sweep payloads, on existing Buff and damage types.
use crate::{
    component::{CBuff, TargetFilter},
    data::DamageType,
    fp::Fp,
    nodes::Op,
};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};
#[derive(Deserialize)]
struct File {
    enemies: BTreeMap<String, Vec<Field>>,
    #[serde(default)]
    animations: BTreeMap<String, BTreeMap<String, Value>>,
}
#[derive(Deserialize)]
struct Field {
    path: String,
    class: String,
    opts: Value,
    actions: Option<Value>,
}
fn data() -> &'static File {
    static D: OnceLock<File> = OnceLock::new();
    D.get_or_init(|| {
        let mut data:File=serde_json::from_str(crate::rule_data_str!("enemy_casting_fields.json")).expect("extra casting fields");
        let passive:File=serde_json::from_str(crate::rule_data_str!("enemy_passive_templates_fields.json")).expect("passive extra fields");
        data.enemies.extend(passive.enemies);data.animations.extend(passive.animations);
        let summon:File=serde_json::from_str(crate::rule_data_str!("enemy_template_summon_action_hosts_fields.json")).expect("template summon extra fields");
        data.enemies.extend(summon.enemies);data.animations.extend(summon.animations);
        let context:File=serde_json::from_str(crate::rule_data_str!("enemy_attack_context_hosts_fields.json")).expect("attack context extra fields");
        for (key,incoming) in context.enemies {
            let paths=incoming.iter().map(|f|f.path.clone()).collect::<std::collections::BTreeSet<_>>();
            let current=data.enemies.entry(key).or_default();
            current.retain(|f|!paths.contains(&f.path));current.extend(incoming);
        }for (k,clips) in context.animations{data.animations.entry(k).or_default().extend(clips);}data
    })
}
fn n(v: &Value, k: &str) -> i64 {
    v[k].as_i64().unwrap_or(0)
}
fn f(v: &Value, k: &str) -> f64 {
    v[k].as_f64().unwrap_or(0.)
}
fn required(bb: &dyn Fn(&str) -> Option<f64>, k: &str) -> Result<Fp, String> {
    bb(k)
        .filter(|v| v.is_finite())
        .map(Fp::from_data)
        .ok_or_else(|| format!("casting extra missing {k}"))
}
fn class(v: &Value) -> &str {
    v["$type"]
        .as_str()
        .unwrap_or("")
        .rsplit('+')
        .next()
        .unwrap()
        .split(',')
        .next()
        .unwrap()
}
#[derive(Clone, Debug)]
pub(crate) struct During {
    pub start: i64,
    pub end: i64,
    pub force_end: bool,
    pub buffs: Vec<CBuff>,
    pub splash: Option<Fp>,
}
#[derive(Clone, Debug)]
pub(crate) struct Select {
    pub filter: TargetFilter,
    pub radius: Option<Fp>,
    pub grid: Option<Vec<(i32, i32)>>,
    pub buff: String,
    pub exclude: bool,
    pub min_hp: Option<Fp>,
    pub max_hp: Option<(Fp, bool)>,
    pub max: usize,
}
#[derive(Clone, Debug)]
pub(crate) struct HitRate {
    pub key: String,
    pub physical: Fp,
    pub magical: Fp,
}
#[derive(Clone, Debug)]
pub(crate) struct Boost {
    pub key: String,
    pub soul_key: String,
    pub ladder: Fp,
    pub step: Fp,
}
#[derive(Clone, Debug)]
pub(crate) enum Kind {
    Melee { times: Vec<Fp>, splash: Fp },
    Channel,
    Beam { keys: [String; 4], boost: Boost },
    Column,
    SteamBurst { buff: CBuff, range_id: String },
    OwnerBuff,
    AttachedArea(Attached),
    Lasso { speed: Fp, silenceable: bool },
    LinkDamage { speed: Fp, silenceable: bool },
    LinkBuff { speed: Fp, silenceable: bool },
}
/// [STUB AttachToTarget/SelectorHitBehaviour] Authored ground attachment and
/// actual periodic selector, rather than a synthesized trace-target hit.
#[derive(Clone, Debug)]
pub(crate) struct Attached {
    pub extra: Option<Arc<crate::projectile_stop_buffs::Plan>>,
    pub selector: Arc<crate::selector_runtime::SelectorSpec>,
    pub grid: Arc<Vec<(i32, i32)>>,
    pub life: Option<Fp>,
    pub radius: Option<Fp>,
    pub interval: Fp,
    pub first: Fp,
    pub max_hits: usize,
    pub keep_hit_time: Fp,
    pub stop_source_invalid: bool,
    pub keep_on_cast_end: bool,
    pub reach_only: bool,
}
fn attached_fields() -> &'static BTreeMap<String, Vec<Value>> {
    static D: OnceLock<BTreeMap<String, Vec<Value>>> = OnceLock::new();
    D.get_or_init(|| {
        let mut data:BTreeMap<String,Vec<Value>>=serde_json::from_str(crate::rule_data_str!("enemy_casting_attached_projectiles.json")).expect("attached projectile fields");
        let passive:BTreeMap<String,Vec<Value>>=serde_json::from_str(crate::rule_data_str!("enemy_passive_attached_projectiles.json")).expect("passive projectile fields");
        data.extend(passive);
        let summon:BTreeMap<String,Vec<Value>>=serde_json::from_str(crate::rule_data_str!("enemy_template_summon_action_projectiles.json")).expect("summon action projectile fields");
        data.extend(summon);
        let context:Value=serde_json::from_str(crate::rule_data_str!("enemy_attack_context_hosts_fields.json")).expect("attack context projectile fields");
        let projectiles:BTreeMap<String,Vec<Value>>=serde_json::from_value(context["projectiles"].clone()).expect("context projectile dependencies");
        data.extend(projectiles);data
    })
}
pub(crate) fn is_attached_projectile(key: &str) -> bool {
    attached_fields().get(key).is_some_and(|cs| {
        cs.iter().any(|c| c["class"] == "AttachToTarget")
            && cs.iter().any(|c| c["class"] == "SelectorHitBehaviour" || c["class"]=="SelectorForceHitBehaviour")
    })
}
pub(crate) fn is_lasso_projectile(key: &str) -> bool {
    attached_fields().get(key).is_some_and(|cs| {
        cs.iter().any(|c| c["class"] == "LassoProjectile")
            && cs.iter().any(|c| c["class"] == "HarpoonMovement")
    })
}
fn compile_attached(
    key: &str,
    owner: &Value,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Attached, String> {
    let cs = attached_fields()
        .get(key)
        .ok_or("attached projectile source missing")?;
    let get = |class: &str| {
        cs.iter()
            .find(|c| c["class"] == class)
            .map(|c| &c["fields"])
            .ok_or_else(|| format!("attached projectile {class} missing"))
    };
    let simple = get("SimpleProjectile")?;
    let attach = get("AttachToTarget")?;
    let hit = get("SelectorHitBehaviour").or_else(|_|get("SelectorForceHitBehaviour"))?;
    if (n(attach,"_immediatelyReach")!=1 && get("SelectorForceHitBehaviour").is_err())
        || f(attach, "_delayToStart") != 0.0
        || n(attach, "_followTarget") != 0
        || n(attach, "_keepUpdate") != 0
        || n(simple, "_getLifeTimeFromBB") != 0
        || n(simple, "_getMaxHitNumFromBB") != 0
        || !matches!(n(simple, "_lifeTimeType"),1|2)
        || !matches!(n(simple, "_hitNumType"), 1 | 2)
        || n(simple, "_canHitSameTargetMultipleTimes") != 0
    {
        return Err("attached projectile movement/lifetime variant unsupported".into());
    }
    if cs.iter().any(|c| {
        !matches!(
            c["class"].as_str(),
            Some(
                "SimpleProjectile"
                    | "EffectBehaviour"
                    | "AttachToTarget"
                    | "SelectorHitBehaviour" | "SelectorForceHitBehaviour"
                    | "AdvancedSelector"
                    | "ConstBoxRange" | "CircleRange"
                    | "NeverTrigger"
            )
        )
    }) {
        return Err("attached projectile adjacent behaviour unsupported".into());
    }
    for k in [
        "_onlyCheckHitWhenStop",
        "_exceptTraceTarget",
        "_exceptSource",
        "_limitedHitTimes",
        "_stopWhenLimitedHitTimesUsedUp",
    ] {
        if n(hit, k) != 0 {
            return Err(format!("attached selector {k} unsupported"));
        }
    }
    let controller = &simple["_actionController"];
    for k in [
        "_detachBuffsWhenTargetLeave",
        "_detachAllBuffsWhenStopped",
        "_dontAddBuffs",
        "_excludeAttachments",
        "_useSelfBlackboard",
    ] {
        if n(controller, k) != 0 {
            return Err(format!("attached controller {k} unsupported"));
        }
    }
    let extra=crate::projectile_stop_buffs::compile_controller(controller,bb,false)?;
    let interval = hit["_intervalBbKey"]
        .as_str()
        .filter(|k| !k.is_empty())
        .and_then(bb)
        .unwrap_or(f(hit, "_interval"));
    let life = if n(simple,"_lifeTimeType")==2 {None}else{Some(Fp::from_data(f(simple, "_lifeTime")))};
    let reach_only = n(hit, "_onlyCheckHitWhenReachTarget") != 0;
    let interval = if reach_only {
        Fp::ONE
    } else {
        Fp::from_data(interval)
    };
    let max_hits = if n(simple, "_hitNumType") == 2 {
        usize::MAX
    } else {
        usize::try_from(n(simple, "_maxHitNum"))
            .ok()
            .filter(|v| *v > 0)
            .ok_or("attached projectile max hits invalid")?
    };
    if life.is_some_and(|v|v<=Fp::ZERO) || interval <= Fp::ZERO {
        return Err("attached projectile life/interval invalid".into());
    }
    let mut p = crate::prefab::EnemyPrefab::default();
    for c in cs {
        let raw = serde_json::json!({"go_path":c["path"],"class":c["class"],"kind":if c["class"]=="AdvancedSelector"{"selector"}else{"other"},"fields":c["fields"]});
        p.comps.push(crate::prefab::comp_of(&raw));
    }
    for c in cs.iter().filter(|c|c["class"]=="CircleRange") {
        let path=c["path"].as_str().ok_or("attached circle path missing")?;
        let radius=crate::prefab::get().projectiles.get(key).and_then(|p|p.radius).ok_or("attached circle radius missing")?;
        p.circle_ranges.insert(path.into(),crate::prefab::CircleRangePrefab{radius:Some(radius),scaleble:false,extendable:false,bb_range_id:false});
    }
    let holder = crate::prefab::comp_of(
        &serde_json::json!({"go_path":key,"class":"SelectorHitBehaviour","fields":{"_selector":hit["_selector"]}}),
    );
    let mut selector = crate::selector_runtime::compile_selector(&p, &holder, bb)?;
    let grid=selector.fixed_grid.take().unwrap_or_else(||Arc::new(vec![]));
    let radius=match selector.range {crate::component::CRange::Circle(r)=>Some(r),_=>None};
    if grid.is_empty()&&radius.is_none(){return Err("attached selector geometry missing".into());}
    selector.range = crate::component::CRange::Global;
    Ok(Attached {
        extra,
        selector: Arc::new(selector),
        grid,
        life,
        radius,
        interval,
        first: if n(hit, "_waitFirstPeriod") == 0 {
            Fp::ZERO
        } else if f(hit, "_firstPeriod") < 0.0 {
            interval
        } else {
            Fp::from_data(f(hit, "_firstPeriod"))
        },
        max_hits,
        keep_hit_time: Fp::from_data(f(simple, "_keepAlreadyHitTime")),
        stop_source_invalid: n(simple, "_stopWhenSourceInvalid") != 0,
        keep_on_cast_end: n(owner, "_notClearProjectileWhenCastEnd") != 0 || n(simple,"_managedBySource")==0,
        reach_only,
    })
}
#[derive(Clone, Debug)]
pub(crate) struct Plan {
    pub path: String,
    pub kind: Kind,
    pub active: Vec<CBuff>,
    pub actions: Vec<Op>,
    pub during: Vec<During>,
    pub dtype: DamageType,
    pub scale: Fp,
    pub element: u8,
    pub ep_ratio: Fp,
    pub pre: Fp,
    pub post: Fp,
    pub duration: Fp,
    pub period: Fp,
    pub first: Fp,
    pub select: Option<Select>,
    pub reselect: bool,
    pub split_fixed: Option<Fp>,
    pub hitrate: Option<HitRate>,
    pub global_magic: Option<Fp>,
    pub extension: Option<Fp>,
    pub handled_buff_keys: Vec<String>,
}

impl Plan {
    pub(crate) fn range_ids(&self) -> Vec<String> {
        match &self.kind {
            Kind::SteamBurst { range_id, .. } => vec![range_id.clone()],
            _ => vec![],
        }
    }
}

pub(crate) fn compile_during(
    prefab: &str,
    path: &str,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Vec<During>, String> {
    let mut out = vec![];
    for field in data()
        .enemies
        .get(prefab)
        .into_iter()
        .flatten()
        .filter(|c| c.path == path && c.class == "BuffToOwnerDuringAbility")
    {
        let o = &field.opts;
        let start = n(o, "_startEvent");
        let end = n(o, "_endEvent");
        if !matches!(start, 2 | 4) || end != 3 {
            return Err(format!(
                "BuffToOwnerDuringAbility events {start}/{end} unsupported"
            ));
        }
        let mut buffs = vec![];
        let mut splash = None;
        for raw in o["_buffs"]
            .as_array()
            .ok_or("BuffToOwnerDuringAbility buffs missing")?
        {
            let mut original = crate::prefab::buff_of(raw);
            if let Some(ops) = crate::prefab::template_info(&original.template)
                .and_then(|t| t.body.as_ref())
                .and_then(|v| v["eventToActions"]["ON_CALCULATE_DAMAGE"].as_array())
            {
                if ops
                    .iter()
                    .any(|a| class(a) == "IfTargetEqual" && a["_target2"] == "MAIN_TARGET")
                {
                    let scale = ops
                        .iter()
                        .find(|a| class(a) == "AtkScaleUp")
                        .ok_or("owner-during primary-target splash scale missing")?;
                    let key = scale["_atkScaleKey"]
                        .as_str()
                        .ok_or("owner-during splash blackboard key missing")?;
                    splash = Some(
                        bb(key)
                            .or_else(|| bb(&format!("attack@{key}")))
                            .map(Fp::from_data)
                            .unwrap_or_else(|| Fp::from_data(f(scale, "_defaultValue"))),
                    );
                    original.template = "empty".into();
                }
            }
            buffs.push(
                crate::enemy_casting_buff::bind_literal(&original, bb, true, true)?
                    .ok_or("owner-during buff did not bind")?,
            );
        }
        out.push(During {
            start,
            end,
            force_end: n(o, "_forceFinishBuffOnCastEnd") != 0,
            buffs,
            splash,
        });
    }
    Ok(out)
}
pub(crate) fn compile(
    prefab: &str,
    path: &str,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Plan, String> {
    compile_with_strings(prefab, path, bb, &|_| None)
}
pub(crate) fn compile_with_strings(
    prefab: &str,
    path: &str,
    bb: &dyn Fn(&str) -> Option<f64>,
    bb_str: &dyn Fn(&str) -> Option<String>,
) -> Result<Plan, String> {
    let entries = data()
        .enemies
        .get(crate::prefab::owner_key(prefab, path))
        .ok_or("casting extra prefab missing")?;
    let owner = entries
        .iter()
        .find(|c| {
            c.path == path
                && matches!(
                    c.class.as_str(),
                    "MeleeAttack"
                        | "MultiMeleeAttack"
                        | "ChannelingMeleeAttack"
                        | "LrwzrdRangedAttack"
                        | "RangedAttackWithExtraActions"
                        | "ActiveBuffAbility"
                        | "RangedAttack"
                )
        })
        .ok_or("casting extra owner missing")?;
    let o = &owner.opts;
    let prefix = o["_metadata"]["blackboardPrefix"].as_str().unwrap_or("");
    let board = |k: &str| bb(&format!("{prefix}{k}")).or_else(|| bb(k));
    for k in [
        "_transferSource",
        "_useCachedAtkOnly",
    ] {
        if n(o, k) != 0 {
            return Err(format!("{} {k} unsupported", owner.class));
        }
    }
    // [STUB RangedAttack] A zero normal packet with zero EP has no
    // dynamic damage type to consume; authored damage Buffs still execute.
    if n(o,"_useDynamicAttackType")!=0 && (f(o,"_atkScale")!=0. || f(o,"_epDamageRatio")!=0. || board("ep_damage_ratio").is_some_and(|v|v!=0.)) {
        return Err("dynamic extra attack packet type requires its ordinary source".into());
    }
    let mut plan = Plan {
        path: path.into(),
        kind: Kind::Channel,
        active: vec![],
        actions: vec![],
        during: compile_during(prefab, path, &board)?,
        dtype: match n(o, "_damageType") {
            0 | 1 => DamageType::Physical,
            2 => DamageType::Magical,
            3 => DamageType::True,
            x => return Err(format!("extra damageType {x}")),
        },
        scale: board(o["_atkScaleKey"].as_str().unwrap_or(""))
            .map(Fp::from_data)
            .unwrap_or_else(|| Fp::from_data(f(o, "_atkScale"))),
        element: n(o, "_elementDamageType") as u8,
        ep_ratio: board("ep_damage_ratio")
            .map(Fp::from_data)
            .unwrap_or_else(|| Fp::from_data(f(o, "_epDamageRatio"))),
        pre: Fp::from_data(f(o, "_preDelay")),
        post: Fp::from_data(f(o, "_escapeTime")),
        duration: Fp::ZERO,
        period: board("interval")
            .map(Fp::from_data)
            .unwrap_or_else(|| Fp::from_data(f(o, "_triggerDelta"))),
        first: Fp::ZERO,
        select: None,
        reselect: n(o, "_selectTargetTiming") == 1,
        split_fixed: None,
        hitrate: None,
        global_magic: None,
        extension: None,
        handled_buff_keys: vec![],
    };
    let baseline = crate::prefab::get()
        .enemy(prefab)
        .ok_or("extra canonical prefab missing")?;
    let normalized = crate::enemy_casting_buff::with_fields(baseline, prefab)?;
    let canonical = &normalized;
    let component = canonical
        .at(path)
        .find(|c| c.class == owner.class)
        .ok_or("extra canonical owner missing")?;
    let list = if owner.class == "ActiveBuffAbility" {
        "_buffs"
    } else {
        "_activeBuffs"
    };
    for raw in component.buffs.get(list).into_iter().flatten() {
        let mut raw = raw.clone();
        if raw.mods.iter().any(|(a, _, _, _)| matches!(*a, 33 | 34)) {
            let value = |attr: i64, k: &str| {
                raw.mods
                    .iter()
                    .find(|(a, _, _, _)| *a == attr)
                    .map(|(_, _, v, load)| {
                        if *load {
                            required(&board, k)
                        } else {
                            Ok(Fp::from_data(*v))
                        }
                    })
                    .transpose()
                    .map(|v| v.unwrap_or(Fp::ZERO))
            };
            plan.hitrate = Some(HitRate {
                key: raw.key.clone(),
                physical: value(33, "damage_hitrate_physical")?,
                magical: value(34, "damage_hitrate_magical")?,
            });
            raw.mods.retain(|(a, _, _, _)| !matches!(*a, 33 | 34));
        }
        if let Some(body) =
            crate::prefab::template_info(&raw.template).and_then(|t| t.body.as_ref())
        {
            for action in body["eventToActions"]["ON_BUFF_START"]
                .as_array()
                .into_iter()
                .flatten()
            {
                if class(action) == "FixedValueDamage"
                    && action["_devideDamageFromAbilityCnt"] == true
                {
                    plan.split_fixed = Some(required(
                        &board,
                        action["_damageKey"]
                            .as_str()
                            .ok_or("split fixed damage key missing")?,
                    )?);
                    raw.template = "empty".into();
                }
            }
        }
        plan.active.push(
            crate::enemy_casting_buff::bind_literal(&raw, &board, true, true)?
                .ok_or("extra active buff did not bind")?,
        );
    }
    if let Some((sp, sc)) = o["_selector"]["$ref"]
        .as_str()
        .and_then(|s| s.rsplit_once('#'))
    {
        let sel = entries
            .iter()
            .find(|c| c.path == sp && c.class == sc)
            .ok_or("extra selector body missing")?;
        let s = &sel.opts;
        let grid = entries
            .iter()
            .find(|c| c.path == sp && c.class == "ConstBoxRange")
            .map(|c| {
                c.opts["_rangeId"]
                    .as_str()
                    .ok_or("extra grid ID missing")
                    .and_then(|id| {
                        crate::selector_runtime::fixed_grid(id)
                            .cloned()
                            .ok_or("extra grid missing")
                    })
            })
            .transpose()?;
        let radius = if entries
            .iter()
            .any(|c| c.path == sp && c.class == "CircleRange")
        {
            if matches!(owner.class.as_str(), "MeleeAttack" | "MultiMeleeAttack") {
                board("range_radius").map(Fp::from_data)
            } else {
                Some(board("range_radius").or_else(||canonical.circle_ranges.get(sp).and_then(|r|r.radius))
                    .map(Fp::from_data).ok_or("casting selector circle radius missing")?)
            }
        } else {
            None
        };
        plan.select = Some(Select {
            filter: TargetFilter {
                same_side: n(s, "_targetSide") == 1,
                side_any: n(s, "_targetSide") == 3,
                motion: n(s, "_targetMotion"),
                category: n(s, "_targetCategory"),
                tf: n(s, "_ignoreTargetFree") == 0,
                atf: n(s, "_ignoreAllyTargetFree") == 0,
             selective: None, },
            radius,
            grid,
            buff: s["_buffKey"].as_str().unwrap_or("").into(),
            exclude: n(s, "_buffKeyExcluded") != 0,
            min_hp: (n(s, "_filterMinHp") != 0).then(|| Fp::from_data(f(s, "_minHpRatio"))),
            max_hp: (n(s, "_filerMaxHp") != 0).then(|| (Fp::from_data(f(s, "_maxHpRatio")),n(s, "_maxHpExcludeEqual") != 0)),
            max: if n(s, "_limitTargetNum") == 0 {
                usize::MAX
            } else {
                board(s["_maxTargetKey"].as_str().unwrap_or(""))
                    .unwrap_or(f(s, "_maxNum"))
                    .max(0.) as usize
            },
        });
    }
    match owner.class.as_str() {
        "MeleeAttack" | "MultiMeleeAttack" => {
            if plan.during.is_empty() {
                return Err(
                    "ordinary melee Extra requires its co-located BuffToOwnerDuringAbility".into(),
                );
            }
            let clip = data()
                .animations
                .get(prefab)
                .and_then(|m| m.get(o["_animKey"].as_str().unwrap_or("")))
                .ok_or("melee extra attack animation missing")?;
            let times = clip["events"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|e| e["name"] == "OnAttack")
                .filter_map(|e| e["t"].as_f64().map(Fp::from_data))
                .collect::<Vec<_>>();
            if times.len() != 1 + n(o, "_additionalTimes") as usize {
                return Err("melee extra attack event count mismatch".into());
            }
            let splash = plan
                .during
                .iter()
                .find_map(|d| d.splash)
                .ok_or("melee extra owner-during splash rule missing")?;
            plan.first = *times.first().ok_or("melee extra first attack missing")?;
            plan.duration = Fp::from_data(f(clip, "duration"));
            plan.kind = Kind::Melee { times, splash };
        }
        "ChannelingMeleeAttack" => {
            plan.duration = if n(o, "_timeMode") == 3 {
                required(&board, o["_cooldownKey"].as_str().unwrap_or("duration"))?
            } else {
                Fp::ZERO
            };
            plan.first = if n(o, "_specifiedPredelay") != 0 {
                required(&board, "first_trigger_interval")?
            } else {
                plan.pre
            };
            if plan.period <= Fp::ZERO {
                return Err("channel period must be positive".into());
            }
            if n(o, "_selectTargetSource") == 4 {
                plan.global_magic = Some(required(&board, "atk_scale_magic")?);
                plan.extension = Some(required(&board, "duration_extend")?);
                for c in canonical
                    .at(path)
                    .filter(|c| c.class == "BuffDuringCastingFixed")
                {
                    for b in c.buffs.get("_buffs").into_iter().flatten() {
                        plan.handled_buff_keys.push(b.key.clone());
                    }
                }
            }
        }
        "LrwzrdRangedAttack" => {
            let keys = [
                "_rightProjectile",
                "_leftProjectile",
                "_upProjectile",
                "_downProjectile",
            ]
            .map(|k| {
                o[k].as_str()
                    .map(str::to_string)
                    .ok_or_else(|| format!("LrwzrdRangedAttack {k} missing"))
            });
            let [right, left, up, down] = keys;
            let keys = [right?, left?, up?, down?];
            let boost = canonical
                .at(path)
                .find(|c| c.class == "BuffDuringCastingFixed")
                .and_then(|c| c.buffs.get("_buffs"))
                .and_then(|v| v.first())
                .ok_or("laser during boost missing")?;
            let body = crate::prefab::template_info(&boost.template)
                .and_then(|t| t.body.as_ref())
                .ok_or("laser original boost template missing")?;
            let soul_key = body["eventToActions"]["ON_BUFF_START"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|a| class(a) == "AssignBuffCountIntoBlackboard")
                .and_then(|a| a["_buffKey"].as_str())
                .ok_or("laser original soul count key missing")?
                .to_string();
            plan.kind = Kind::Beam {
                keys,
                boost: Boost {
                    key: boost.key.clone(),
                    soul_key,
                    ladder: required(&board, "atk_ladder")?,
                    step: required(&board, "atk_step")?,
                },
            };
            plan.handled_buff_keys.push(boost.key.clone());
            plan.duration = Fp::from_data(f(o, "_cooldown"));
            plan.period = Fp::ONE;
            plan.first = plan.pre;
        }
        "RangedAttackWithExtraActions" => {
            if n(o, "_actionEvent") != 2 || n(o, "_overwriteAbilityActions") != 0 {
                return Err("ranged extra action event/overwrite branch unsupported".into());
            }
            let actions = owner
                .actions
                .as_ref()
                .and_then(Value::as_array)
                .ok_or("ranged extra action list missing")?;
            for action in actions {
                if !matches!(
                    class(action),
                    "CreateTileEffect"
                        | "Act27sideModifyTileCachedSideType"
                        | "CreateBuffOnTileInRange"
                ) {
                    return Err(format!("ranged extra action {} unsupported", class(action)));
                }
            }
            plan.period = required(&board, "interval")?;
            if actions
                .iter()
                .any(|a| class(a) == "Act27sideModifyTileCachedSideType")
            {
                if actions.iter().any(|a| {
                    class(a) == "Act27sideModifyTileCachedSideType" && a["_sideType"] != "ENEMY"
                }) {
                    return Err("ranged extra column non-Enemy steam branch unsupported".into());
                }
                plan.kind = Kind::Column;
                if let Some(clip) = o["_animKey"]
                    .as_str()
                    .and_then(|k| data().animations.get(prefab)?.get(k))
                {
                    plan.duration = Fp::from_data(f(clip, "duration"));
                    plan.pre = clip["events"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .find(|e| e["name"] == "OnAttack")
                        .and_then(|e| e["t"].as_f64())
                        .map(Fp::from_data)
                        .ok_or("ranged extra attack animation event missing")?;
                }
            } else if let Some(a) = actions
                .iter()
                .find(|a| class(a) == "CreateBuffOnTileInRange")
            {
                let raw_range = a["_rangeId"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .ok_or("burst original range missing")?;
                let range_id = bb_str(raw_range).unwrap_or_else(|| raw_range.to_string());
                if range_id.is_empty() {
                    return Err("burst resolved range ID is empty".into());
                }
                let raw = crate::prefab::db_buff_of(
                    a["_buffs"]
                        .as_array()
                        .and_then(|v| v.first())
                        .ok_or("burst original payload missing")?,
                )?;
                let buff = crate::enemy_casting_buff::bind_literal(&raw, &board, true, true)?
                    .ok_or("burst payload did not bind")?;
                plan.kind = Kind::SteamBurst { buff, range_id };
                plan.pre = Fp::from_data(f(o, "_cooldown"));
                plan.post = Fp::from_data(f(o, "_minPostDelayWhenProjectileInvalid"));
            } else {
                return Err("ranged extra fixed-scope geometry not recognized".into());
            }
        }
        "ActiveBuffAbility" => {
            plan.kind = Kind::OwnerBuff;
            plan.first = plan.pre;
            if n(o, "_waitForCasting") != 0 {
                plan.duration = plan
                    .active
                    .iter()
                    .map(|b| {
                        b.life
                            .ok_or("ActiveBuffAbility waiting for an infinite buff is unsupported")
                    })
                    .collect::<Result<Vec<_>, _>>()?
                    .into_iter()
                    .max()
                    .unwrap_or(Fp::ZERO);
            }
        }
        "RangedAttack" => {
            let key = o["_projectileKey"]
                .as_str()
                .ok_or("ranged extra projectile missing")?;
            plan.scale = board(o["_atkScaleKey"].as_str().unwrap_or("atk_scale"))
                .map(Fp::from_data)
                .unwrap_or(Fp::ONE)
                .mul(Fp::from_data(f(o, "_atkScale")));
            if is_lasso_projectile(key) {
                let cs = &attached_fields()[key];
                if cs.iter().any(|c| {
                    !matches!(
                        c["class"].as_str(),
                        Some(
                            "LassoProjectile"
                                | "HarpoonMovement"
                                | "HarpoonRenderer"
                                | "EffectBehaviour"
                        )
                    )
                }) {
                    return Err("lasso adjacent gameplay behaviour unsupported".into());
                }
                let lasso = &cs
                    .iter()
                    .find(|c| c["class"] == "LassoProjectile")
                    .ok_or("lasso source missing")?["fields"];
                let movement = &cs
                    .iter()
                    .find(|c| c["class"] == "HarpoonMovement")
                    .ok_or("lasso movement missing")?["fields"];
                let speed = Fp::from_data(f(movement, "_speed"));
                if speed <= Fp::ZERO
                    || n(lasso, "_keepHitTarget") != 1
                    || n(lasso, "_canHitSameTargetMultipleTimes") != 0
                    || !matches!(n(lasso, "_lifeTimeType"), 1 | 2)
                    || n(lasso, "_maxHitTimes") != -1
                {
                    return Err("lasso source variant unsupported".into());
                }
                // [STUB LassoProjectile] DoLink's packed per-frame split
                // arithmetic is unclear in this one source read. Literal
                // hit_interval is the description/blackboard damage cadence;
                // the ordinary finite interrupting owner Buff bounds the link.
                let cadence = board("hit_interval");
                plan.period = cadence
                    .map(Fp::from_data)
                    .unwrap_or_else(|| Fp::from_data(f(lasso, "_keepAlreadyHitTime")));
                if plan.period <= Fp::ZERO {
                    return Err("lasso hit_interval must be positive".into());
                }
                let stop_life = canonical
                    .at(path)
                    .filter(|c| c.class == "BuffToOwner" && c.opt_i64("_runActionOnEvent") == 4)
                    .flat_map(|c| c.buffs.get("_buffs").into_iter().flatten())
                    .filter(|b| {
                        crate::prefab::template_info(&b.template)
                            .is_some_and(|t| t.kinds.iter().any(|k| k == "InterruptEnemyAbility"))
                    })
                    .map(|b| {
                        crate::enemy_casting_buff::bind_literal(b, &board, true, true).and_then(|b| {
                            b.and_then(|b| b.life)
                                .ok_or("lasso interruption Buff has no finite life".into())
                        })
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                plan.duration = stop_life
                    .into_iter()
                    .min()
                    .or_else(|| board("hit_duration").map(Fp::from_data))
                    .or_else(|| {
                        if n(lasso, "_getLifeTimeFromBB") != 0 {
                            board("projectile_life_time").map(Fp::from_data)
                        } else if n(lasso, "_lifeTimeType") == 1 {
                            Some(Fp::from_data(f(lasso, "_lifeTime")))
                        } else {
                            None
                        }
                    })
                    .or_else(|| board("duration").map(Fp::from_data))
                    // [STUB LassoProjectile] The skill row's hit_duration
                    // supplies the written channel length; projectile life is
                    // the fallback when that row does not override it.
                    .ok_or("lasso finite owner duration missing")?;
                if plan.duration <= Fp::ZERO {
                    return Err("lasso duration must be positive".into());
                }
                let begin = entries
                    .iter()
                    .find(|c| c.path == path && c.class == "ThreePartChannelingAnimation")
                    .and_then(|c| c.opts["_default"]["beginAnim"].as_str())
                    .filter(|k| !k.is_empty());
                plan.first = if n(o, "_waitForAttackEvent") == 0 {
                    plan.pre
                } else {
                    begin
                        .map(|key| {
                            data()
                                .animations
                                .get(prefab)
                                .and_then(|m| m.get(key))
                                .map(|c| Fp::from_data(f(c, "duration")))
                                .ok_or("lasso begin clip missing")
                        })
                        .transpose()?
                        .unwrap_or(Fp::ZERO)
                };
                plan.pre = plan.first;
                plan.post=Fp::from_data(f(o,"_minPostDelayWhenProjectileInvalid"));
                let silenceable = n(lasso, "_isSilenceable") != 0;
                plan.kind = if cadence.is_some() {
                    Kind::Lasso { speed, silenceable }
                } else if plan.scale == Fp::ZERO && !plan.active.is_empty() {
                    Kind::LinkBuff { speed, silenceable }
                } else {
                    Kind::LinkDamage { speed, silenceable }
                };
                return Ok(plan);
            }
            let attached = compile_attached(key, o, &board)?;
            if o["_animKey"].as_str().is_none_or(|k| k.is_empty()) {
                // [STUB ThreePartChannelingAnimation] The charge has no
                // ability clip: its authored duration is the pre-fire charge.
                plan.duration = if n(o, "_timeMode") == 2 {
                    board(o["_cooldownKey"].as_str().unwrap_or("duration"))
                        .map(Fp::from_data)
                        .unwrap_or_else(|| Fp::from_data(f(o, "_cooldown")))
                } else {
                    required(
                        &board,
                        o["_cooldownKey"]
                            .as_str()
                            .ok_or("attached charge duration key missing")?,
                    )?
                };
                plan.first = plan.duration;
            } else {
                let clip = data()
                    .animations
                    .get(prefab)
                    .and_then(|m| m.get(o["_animKey"].as_str().unwrap_or("")))
                    .ok_or("attached ability animation missing")?;
                plan.duration = Fp::from_data(f(clip, "duration"));
                plan.first = clip["events"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|e| e["name"] == "OnAttack")
                    .and_then(|e| e["t"].as_f64())
                    .map(Fp::from_data)
                    .ok_or("attached ability attack event missing")?;
            }
            plan.pre = plan.first;
            // [STUB SelectorHitBehaviour] The text's repeated magical shell
            // is the authored active Buff's AdvancedApplyDamage. Its owning
            // attack has raw _atkScale=0; do not invent an additional physical
            // packet by borrowing that Buff's identically named scale key.
            if f(o, "_atkScale") == 0.0
                && component
                    .buffs
                    .get("_activeBuffs")
                    .into_iter()
                    .flatten()
                    .any(|b| {
                        crate::prefab::template_info(&b.template)
                            .is_some_and(|t| t.kinds.iter().any(|k| matches!(k.as_str(),"AdvancedApplyDamage"|"NoSourceDamage"|"DamageViaAttr")))
                    })
            {
                plan.scale = Fp::ZERO;
            }
            plan.kind = Kind::AttachedArea(attached);
        }
        _ => unreachable!(),
    }
    Ok(plan)
}
#[derive(Clone, Debug)]
pub(crate) struct Cast {
    pub id: u64,
    pub plan: Arc<Plan>,
    pub inputs: Vec<u32>,
    pub primary: Option<u32>,
    pub start: Fp,
    pub end: Fp,
    pub next: Fp,
    pub step: i32,
    pub held: Vec<u32>,
    pub during_held: Vec<(i64, bool, u32)>,
    pub soul_count: i64,
    pub boost_next: Fp,
    pub boost_value: Fp,
    pub boost_id: Option<u32>,
    pub axis: bool,
    pub owner_during_started: bool,
}
#[derive(Default)]
pub(crate) struct State {
    pub next: u64,
    pub generations: BTreeMap<(u32, String), u64>,
    pub casts: BTreeMap<(u32, String), Cast>,
    pub hitrate: BTreeMap<u32, (Fp, Fp)>,
    pub specs: BTreeMap<(u32, String), Vec<u32>>,
    pub attached: Vec<AttachedField>,
}
#[derive(Clone, Debug)]
pub(crate) struct AttachedField {
    pub extra: Option<crate::projectile_stop_buffs::State>,
    pub owner: u32,
    pub cast: Cast,
    pub centre: crate::data::Cell,
    pub next: Fp,
    pub end: Option<Fp>,
    pub position:(Fp,Fp),
    pub hits: std::collections::BTreeMap<u32, Fp>,
    pub count: usize,
}

/// [STUB ThreePartOneshotAnimation] Use the actual three authored clips and
/// their OnAttack event with the shared ordinary timing calculation.
pub(crate) fn oneshot_timing(
    prefab: &str,
    path: &str,
) -> Result<Option<crate::attack_timing::Timing>, String> {
    let Some(behaviour) = data()
        .enemies
        .get(prefab)
        .into_iter()
        .flatten()
        .find(|c| c.path == path && c.class == "ThreePartOneshotAnimation")
    else {
        return Ok(None);
    };
    let o = &behaviour.opts;
    if n(o, "_overrideDownAnimation") != 0 || n(o, "_onlyPlayBeginAnimWhenFirstAttack") != 0 {
        return Err("three-part casting directional/first-only variant unsupported".into());
    }
    let clips = data()
        .animations
        .get(prefab)
        .ok_or("three-part casting animations missing")?;
    let mut times = [Fp::ZERO; 3];
    let mut event = None;
    for (i, key) in ["_beginAnim", "_oneshotAnim", "_endAnim"]
        .iter()
        .enumerate()
    {
        let name = o[*key].as_str().ok_or("three-part animation key missing")?;
        if name.is_empty() {
            continue;
        }
        let clip = clips
            .get(name)
            .ok_or_else(|| format!("three-part clip {name} missing"))?;
        times[i] = Fp::from_data(f(clip, "duration"));
        for e in clip["events"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|e| e["name"] == "OnAttack")
        {
            if event.is_some() {
                return Err("three-part casting multiple attack events unsupported".into());
            }
            event = Some((
                i as u8,
                Fp::from_data(e["t"].as_f64().ok_or("three-part attack time missing")?),
            ));
        }
    }
    if event.is_none() {
        return Err("three-part casting attack event missing".into());
    }
    Ok(Some(crate::attack_timing::Timing {
        clip: None,
        hit: None,
        wait_event: true,
        max_anim_scale: Fp::from_int(-1),
        escape: Fp::ZERO,
        reselect: false,
        three: Some(crate::attack_timing::Three {
            begin: Some(times[0]),
            one: times[1],
            end: times[2],
            event,
            min_scale: Fp::from_data(f(o, "_minAnimScale")),
            max_scale: Fp::from_data(f(o, "_maxAnimScale")),
            begin_first_only: false,
            down: Some(false),
            spells: [(0, Fp::ZERO); crate::attack_timing::MAX_SPELLS],
            n_spells: 0,
        }),
        nopre: None,
        spells: [Fp::ZERO; crate::attack_timing::MAX_SPELLS],
        n_spells: 0,
    }))
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    // TEXT ThreePartOneshotAnimation enemy_skzgly "攻击时停止移动，蓄力后造成伤害": hit time includes the real begin/loop clips before the end clip's OnAttack.
    fn three_part_oneshot_retains_the_authored_hit_in_the_end_clip() {
        let t = oneshot_timing(
            "enemy_2074_skzgly",
            "enemy_2074_skzgly/Modes/Default/Body/Combat",
        )
        .unwrap()
        .unwrap();
        let (duration, hit) = t.times(Fp::from_int(6));
        assert_eq!(duration, Fp::from_int(6));
        assert!((hit.to_f64() - 3.3).abs() < 0.001, "{hit:?}");
        let skill = oneshot_timing("enemy_2075_skgly2", "enemy_2075_skgly2/Skills/PowerAttack")
            .unwrap()
            .unwrap();
        let (_, hit) = skill.times(Fp::from_data(4.5));
        assert!((hit.to_f64() - 2.6333333).abs() < 0.001, "{hit:?}");
    }
    #[test]
    // TEXT ChannelingMeleeAttack Water.duration10/Damage.duration15: metadata prefixes keep independent periods and damage scales.
    fn prefixed_channel_values_do_not_mix_water_and_damage() {
        let bb = |k: &str| match k {
            "Damage.duration" => Some(15.),
            "Damage.interval" => Some(5.),
            "Damage.atk_scale" => Some(1.5),
            _ => None,
        };
        let p = compile(
            "enemy_1581_mnchrs",
            "enemy_1581_mnchrs/Skills/Skill/Damage",
            &bb,
        )
        .unwrap();
        assert_eq!(p.duration, Fp::from_int(15));
        assert_eq!(p.period, Fp::from_int(5));
        assert_eq!(p.scale, Fp::from_data(1.5));
    }
    #[test]
    // TEXT LrwzrdRangedAttack "消耗所有魂灵涡流…直线…持续法术伤害" uses four authored direction keys and retains its real 0.2/7.8 cast timing.
    fn directional_laser_keeps_all_four_asset_keys_and_boost_parameters() {
        let p = compile(
            "enemy_1429_lrwzrd",
            "enemy_1429_lrwzrd/Skill/Laser",
            &|k| match k {
                "atk_scale" => Some(0.4),
                "atk_ladder" => Some(0.25),
                "atk_step" => Some(0.4),
                _ => None,
            },
        )
        .unwrap();
        let Kind::Beam { keys, boost } = p.kind else {
            panic!("beam")
        };
        assert!(keys[0].ends_with("_right"));
        assert!(keys[1].ends_with("_left"));
        assert_eq!(boost.ladder, Fp::from_data(0.25));
        assert_eq!(p.duration, Fp::from_int(8));
        assert_eq!(p.post, Fp::from_data(7.800000190734863));
    }
}
