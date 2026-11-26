//! [STUB EnergyBuffAbility] Energy is an independent resource, represented by
//! the authored stack Buff. max_stack_cnt/init_stack_cnt are enemy blackboards;
//! _castAbility names the ordinary ActiveBuff that owns overload and its cleanup.
use crate::{component::CBuff, data::EnemyTemplate};
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone, Debug)]
pub struct Plan {
    pub name: String,
    pub cap: i32,
    pub initial: i32,
    pub buff: CBuff,
    pub overload: Arc<crate::enemy_casting_buff::Plan>,
}
#[derive(Clone, Debug)]
pub(crate) struct Resource {
    pub component: usize,
    pub buff: Option<u32>,
    pub overloaded: bool,
}
#[derive(Default, Debug)]
pub(crate) struct State {
    pub resources: BTreeMap<(u32, String), Resource>,
}

pub(crate) fn template_info(key: &str) -> Option<&'static crate::prefab::TemplateInfo> {
    if key != "enemy_erob_steal_energy" {
        return None;
    }
    static INFO: std::sync::OnceLock<Option<crate::prefab::TemplateInfo>> =
        std::sync::OnceLock::new();
    INFO.get_or_init(||{
        let mut info=crate::enemy_casting_buff::template_info(key)?.clone();
        let actions=info.body.as_mut()?["eventToActions"]["ON_BUFF_START"].as_array_mut()?;
        // [STUB enemy_erob_steal_energy] Handbook explicitly says "地面敌人".
        // Its coarse ALL circle contacts still run through this recipient filter.
        actions.insert(0,serde_json::json!({"$type":"Torappu.Battle.Action.Nodes+CheckMotionMode, Assembly-CSharp","_targetType":"BUFF_OWNER","_mode":"WALK"}));
        info.kinds.push("CheckMotionMode".into());
        Some(info)
    }).as_ref()
}

pub(crate) fn compile(
    t: &EnemyTemplate,
    p: &crate::prefab::EnemyPrefab,
    a: &crate::prefab::Comp,
) -> Result<Plan, String> {
    if a.opts.get("_selector").is_some_and(|v| !v.is_null()) || a.opt_i64("_overEnergied") != 1 {
        return Err("EnergyBuffAbility selector/non-overload branch not hosted".into());
    }
    if a.opt_i64("_ignoreIfOwnerDead") != 0
        || a.opt_i64("_forceAsDmgOrHealAbility") != 0
        || a.opts.get("_metadata").is_some_and(|m| {
            m["blackboardPrefix"]
                .as_str()
                .is_some_and(|s| !s.is_empty())
                || m["namedAsAlias"].as_str().is_some_and(|s| !s.is_empty())
        })
    {
        return Err("EnergyBuffAbility alternate owner/metadata branch not hosted".into());
    }
    let name = a
        .path
        .rsplit('/')
        .next()
        .ok_or("energy ability name missing")?
        .to_string();
    let get = |key: &str| {
        t.talent_bb
            .iter()
            .find(|(k, _, _)| k.eq_ignore_ascii_case(&format!("{name}.{key}")))
            .map(|(_, v, _)| *v)
    };
    let cap = get("max_stack_cnt")
        .filter(|v| v.is_finite() && *v > 0. && v.fract() == 0. && *v <= i32::MAX as f64)
        .ok_or("energy cap missing/invalid")? as i32;
    let initial = get("init_stack_cnt").unwrap_or(0.);
    if !initial.is_finite() || initial < 0. || initial.fract() != 0. {
        return Err("energy initial count invalid".into());
    }
    let target = a.opt_str("_castAbility");
    let over = p
        .comps
        .iter()
        .find(|c| {
            c.class == "ActiveBuffAbility"
                && (c.alias.as_deref() == Some(target) || c.path.rsplit('/').next() == Some(target))
        })
        .ok_or("energy overload ability missing")?;
    let overload = Arc::new(crate::enemy_casting_buff::compile_component(t, &over.path)?);
    let raw = a.opts.get("_buff").ok_or("energy BuffData missing")?;
    let wrapped = serde_json::json!({"class":"PassiveBuffAbility","go_path":a.path,"fields":{"_buffs":[raw]}});
    let parsed = crate::prefab::comp_of(&wrapped);
    let input = parsed
        .buffs
        .get("_buffs")
        .and_then(|bs| bs.first())
        .ok_or("energy BuffData malformed")?;
    let mut buff = crate::enemy_casting_buff::bind_literal(input, &get, true, true)?
        .ok_or("energy BuffData has no effect")?;
    if buff.override_type != 1 || buff.life.is_some() {
        return Err("energy requires a permanent stack Buff".into());
    }
    buff.max_stack = cap as i64;
    buff.max_valid_stack = cap as i64;
    Ok(Plan {
        name,
        cap,
        initial: (initial as i32).min(cap),
        buff,
        overload,
    })
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    #[test]
    fn missing_cap_or_overload_host_refuses() {
        let mut snapshot = crate::c13_tests::basic();
        snapshot.level_id = "Obt/Roguelike/RO6/level_rogue6_3-4".into();
        let level =
            crate::data::Level::load(crate::c10e_tests::data().unwrap(), &snapshot).unwrap();
        let mut t = level
            .enemies
            .iter()
            .find(|t| t.key == "enemy_1353_esabr")
            .unwrap()
            .clone();
        let p = crate::enemy_casting_buff::with_fields(
            crate::prefab::get().enemy(&t.prefab).unwrap(),
            &t.prefab,
        )
        .unwrap();
        let a = p
            .comps
            .iter()
            .find(|c| c.class == "EnergyBuffAbility")
            .unwrap();
        assert_eq!(super::compile(&t, &p, a).unwrap().cap, 10);
        t.talent_bb
            .retain(|(k, _, _)| k != "blacksteel_energy.max_stack_cnt");
        assert!(super::compile(&t, &p, a).unwrap_err().contains("cap"));
        let mut a = a.clone();
        a.opts.insert("_castAbility".into(), "missing".into());
        assert!(super::compile(
            &level
                .enemies
                .iter()
                .find(|t| t.key == "enemy_1353_esabr")
                .unwrap(),
            &p,
            &a
        )
        .unwrap_err()
        .contains("overload"));
    }
}
