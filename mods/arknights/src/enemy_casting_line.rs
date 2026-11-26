//! [STUB Act45SideLineAbility] [STUB Act45SideLineAbility2] Literal connect/obstruct/periodic-damage
//! lifecycle. Values and target buffs come from the authored ability and its
//! skill blackboard; no enemy ID selects behaviour.
use crate::{
    component::CBuff,
    fp::Fp,
    prefab::{Comp, EnemyPrefab},
};
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone, Debug)]
pub(crate) struct Plan {
    pub path: String,
    pub class: String,
    /// The caster's busy period; registering an indefinite Talent line is instantaneous.
    pub duration: Fp,
    /// Physical connections have no timer when _clearLineOnCastEnd is false.
    pub lifetime: Option<Fp>,
    pub selector: Option<Arc<crate::selector_runtime::SelectorSpec>>,
    pub interval: Fp,
    pub first_interval: Fp,
    pub blocker_radius: Fp,
    pub clear_on_end: bool,
    pub buff: CBuff,
    pub marker: Option<CBuff>,
}

pub(crate) fn compile(
    prefab: &str,
    path: &str,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Plan, String> {
    let original = crate::prefab::get()
        .enemy(prefab)
        .ok_or("line prefab missing")?;
    let p = crate::enemy_casting_buff::with_fields(original, prefab)?;
    let matches: Vec<_> = p
        .comps
        .iter()
        .filter(|c| {
            c.path == path
                && matches!(
                    c.class.as_str(),
                    "Act45SideLineAbility" | "Act45SideLineAbility2"
                )
        })
        .collect();
    if matches.len() != 1 {
        return Err(format!(
            "Act45SideLineAbility original component identity missing/ambiguous: {path}"
        ));
    }
    compile_ability(&p, matches[0], bb)
}

fn compile_ability(
    p: &EnemyPrefab,
    ability: &Comp,
    bb: &dyn Fn(&str) -> Option<f64>,
) -> Result<Plan, String> {
    let fields = &ability.opts;
    let path = &ability.path;
    let clear_on_end = match fields.get("_clearLineOnCastEnd").and_then(|v| v.as_i64()) {
        Some(0) => false,
        Some(1) => true,
        _ => return Err("Act45SideLineAbility clear-on-end flag missing".into()),
    };
    let duration = match bb("duration") {
        Some(v) if v.is_finite() && v > 0. => Some(Fp::from_data(v)),
        Some(v) if v.is_finite() && !clear_on_end => None,
        Some(_) => return Err(format!("{} invalid duration: {path}", ability.class)),
        None if clear_on_end => return Err(format!("{} missing duration: {path}", ability.class)),
        None => None,
    };
    let selector = if fields.get("_selector").is_some_and(|v| !v.is_null()) {
        Some(Arc::new(crate::selector_runtime::compile_selector(
            p, ability, bb,
        )?))
    } else {
        None
    };
    let raw = crate::prefab::buff_of(
        fields
            .get("_lineBuff")
            .ok_or("Act45SideLineAbility _lineBuff missing")?,
    );
    if raw.key.is_empty() {
        return Err("Act45SideLineAbility empty line payload".into());
    }
    let mut buff = crate::component::bind_buff(&raw, bb, true, true)?
        .ok_or("Act45SideLineAbility line payload did not bind")?;
    // Both native classes use the original line payload per connection.
    // Some Talent payloads only share damage/ATK and have no trigger event;
    // those must not require a damage interval or manufacture one.
    let graph = buff
        .graph
        .as_mut()
        .ok_or("Act45SideLineAbility line template graph missing")?;
    let graph = Arc::make_mut(graph);
    let periodic = graph
        .ops(crate::nodes::Ev::BuffTrigger)
        .is_some_and(|ops| !ops.is_empty());
    let (first_interval, interval) = if periodic {
        let (_, _, raw_interval, wait, raw_first) =
            raw.trigger.ok_or("line periodic payload timer missing")?;
        let interval = bb("interval").unwrap_or(raw_interval);
        if !interval.is_finite() || interval <= 0. {
            return Err(format!(
                "{} missing/invalid interval: {path}",
                ability.class
            ));
        }
        let first = bb("first_trigger_interval").unwrap_or(raw_first);
        if !first.is_finite() {
            return Err("line first interval invalid".into());
        }
        // The literal line's authored.5s first delay is independent of its
        // .4s repeat period. A negative serialized first means the wait flag.
        (
            Fp::from_data(if first >= 0. {
                first
            } else if wait {
                interval
            } else {
                0.
            }),
            Fp::from_data(interval),
        )
    } else {
        (Fp::ZERO, Fp::ZERO)
    };
    graph.trigger = periodic.then_some((first_interval, interval));
    let marker = match fields.get("_lineBuffMark") {
        Some(value) if value["buffKey"].as_str().is_some_and(|s| !s.is_empty()) => {
            crate::component::bind_buff(&crate::prefab::buff_of(value), bb, true, true)?
        }
        _ => None,
    };
    let key = fields
        .get("_checkProjectileKey")
        .and_then(|v| v.as_str())
        .ok_or("Act45SideLineAbility blocker-check projectile missing")?;
    let blocker_radius = crate::prefab::get()
        .projectiles
        .get(key)
        .and_then(|p| p.radius)
        .filter(|r| r.is_finite() && *r > 0.0)
        .map(Fp::from_data)
        .ok_or_else(|| format!("Act45SideLineAbility blocker radius missing: {key}"))?;
    Ok(Plan {
        path: path.to_string(),
        class: ability.class.clone(),
        duration: duration.unwrap_or(Fp::ZERO),
        lifetime: duration.filter(|_| clear_on_end),
        selector,
        interval,
        first_interval,
        blocker_radius,
        clear_on_end,
        buff,
        marker,
    })
}

#[derive(Clone, Debug)]
pub(crate) struct Line {
    pub target: u32,
    pub held: Vec<u32>,
}
#[derive(Clone, Debug)]
pub(crate) struct Cast {
    pub id: u64,
    pub plan: Arc<Plan>,
    pub end_at: Option<Fp>,
    pub lines: Vec<Line>,
}
#[derive(Default)]
pub(crate) struct State {
    pub next: u64,
    pub casts: BTreeMap<(u32, String), Cast>,
    pub generations: BTreeMap<(u32, String), u64>,
    pub specs: BTreeMap<(u32, String), Vec<crate::buff::SpecId>>,
}

#[cfg(all(test, feature = "repo-tests"))]
pub(crate) mod tests {
    use super::*;
    #[test]
    // TEXT enemy_1569_ldevil AllyLine "每根未被阻挡的丝线都会使莫菲丝攻击力提升"
    fn authored_line_plan_keeps_values_and_independent_first_delay() {
        let p = compile(
            "enemy_1569_ldevil",
            "enemy_1569_ldevil/Modes/Default/Body/Skills/AllyLine",
            &|key| match key {
                "duration" => Some(10.0),
                "interval" => Some(0.4),
                "first_trigger_interval" => Some(0.5),
                "atk" => Some(0.1),
                "atk_scale" => Some(0.5),
                "range_radius" => Some(2.45),
                _ => None,
            },
        )
        .unwrap();
        assert_eq!(p.duration, Fp::from_int(10));
        assert_eq!(p.interval, Fp::from_data(0.4));
        assert_eq!(p.first_interval, Fp::from_data(0.5));
        assert_eq!(p.blocker_radius, Fp::from_data(0.25));
        assert_eq!(
            p.buff.graph.as_ref().unwrap().trigger,
            Some((p.first_interval, p.interval))
        );
        assert!(p.clear_on_end);
    }

    pub(crate) fn talent_plan() -> Plan {
        compile(
            "enemy_1569_ldevil",
            "enemy_1569_ldevil/Talents/EnemyLineAdvanceAll",
            &|key| match key {
                "atk" => Some(0.1),
                "damage_share" => Some(0.5),
                _ => None,
            },
        )
        .unwrap()
    }

    #[test]
    // TEXT enemy_1569_ldevil EnemyLineAdvanceAll "未被阻挡的丝线" (_clearLineOnCastEnd=0) persists without invented duration/period.
    fn nonperiodic_talent_uses_its_selector_and_has_no_expiration() {
        let p = talent_plan();
        assert!(!p.clear_on_end);
        assert_eq!(p.lifetime, None);
        assert_eq!(
            p.duration,
            Fp::ZERO,
            "registering an indefinite line is instantaneous"
        );
        assert_eq!(p.buff.life, None);
        assert_eq!(p.buff.graph.as_ref().unwrap().trigger, None);
        assert_eq!(p.marker.as_ref().unwrap().key, "enemy_ldevil_line[mark]");
        let selector = p.selector.as_ref().unwrap();
        assert_eq!(selector.range, crate::component::CRange::Global);
        assert_eq!(selector.side, 1);
        assert!(selector.exclude_owner);
        assert_eq!(selector.filter.buff, "enemy_ldevil_line[mark]");
        assert!(selector.filter.buff_excluded);
    }

    #[test]
    // TEXT Act45SideLineAbility2 "持续造成法术伤害" shares the explicit per-connection payload timer contract.
    fn second_line_class_keeps_authored_buff_period_and_full_first_delay() {
        let key = "enemy_1569_ldevil";
        let p =
            crate::enemy_casting_buff::with_fields(crate::prefab::get().enemy(key).unwrap(), key)
                .unwrap();
        let mut a = p
            .comps
            .iter()
            .find(|c| c.class == "Act45SideLineAbility" && c.path.ends_with("/AllyLine"))
            .unwrap()
            .clone();
        // A type-dispatch fixture, using the unchanged authored base fields;
        // it is not an invented native asset or an enemy-specific fallback.
        a.class = "Act45SideLineAbility2".into();
        let p = compile_ability(&p, &a, &|key| match key {
            "duration" => Some(10.),
            "interval" => Some(0.4),
            "first_trigger_interval" => Some(0.5),
            "atk" => Some(0.1),
            "atk_scale" => Some(0.5),
            "range_radius" => Some(2.45),
            _ => None,
        })
        .unwrap();
        assert_eq!(p.class, "Act45SideLineAbility2");
        assert_eq!(p.lifetime, Some(Fp::from_int(10)));
        assert_eq!(
            p.buff.graph.as_ref().unwrap().trigger,
            Some((Fp::from_data(0.5), Fp::from_data(0.4)))
        );
        assert!(p.selector.is_some());
    }

    #[test]
    // TEXT enemy_1569_ldevil EnemyLineT/EnemyLineAdvanceT/EnemyLineAdvanceAll "丝线" is triggered by the authored wrapper/respawn actions, not automatic attachment.
    fn ordinary_talent_lines_keep_the_three_real_cast_to_target_producers() {
        let key = "enemy_1569_ldevil";
        let p =
            crate::enemy_casting_buff::with_fields(crate::prefab::get().enemy(key).unwrap(), key)
                .unwrap();
        for (suffix, name) in [
            ("/Modes/Default/Body/Skills/EnemyLine", "EnemyLineT"),
            (
                "/Modes/S2/Body/Skills/EnemyLineAdvance",
                "EnemyLineAdvanceT",
            ),
        ] {
            let wrapper = p
                .comps
                .iter()
                .find(|c| {
                    c.path == format!("{key}{suffix}") && c.class == "AnimatedActionToTargetAbility"
                })
                .unwrap();
            let action = &wrapper.actions.as_ref().unwrap()[0];
            assert_eq!(action["_abilityName"], name);
            assert_eq!(action["_castDirectly"], false);
            assert_eq!(action["_ownerType"], "SOURCE");
            assert_eq!(action["_targetType"], "TARGET");
        }
        let body = crate::prefab::template_info("enemy_ldevil_reborn")
            .unwrap()
            .body
            .as_ref()
            .unwrap();
        let action = &body["eventToActions"]["ON_BUFF_START"][0];
        assert_eq!(action["_abilityName"], "EnemyLineAdvanceAll");
        assert_eq!(action["_castDirectly"], false);
        assert_eq!(action["_ownerType"], "BUFF_OWNER");
        assert_eq!(action["_targetType"], "BUFF_OWNER");
    }
}
