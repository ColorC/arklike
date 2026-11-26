//! [STUB EnemySkill / AbilityFirstSucceedGroup / AbilityParallelGroup]
//! Authored skill objects keep their own child casts, selectors and Buff owners.
use serde_json::Value;
use std::sync::OnceLock;

pub(crate) fn assets() -> &'static Value {
    static A: OnceLock<Value> = OnceLock::new();
    A.get_or_init(|| {
        let mut data:Value=serde_json::from_str(crate::rule_data_str!("enemy_skill_binding_equipment_fields.json")).expect("skill equipment fields");
        // [STUB enemy_vtmstr_equip_avaliable] "三种不同装备": the
        // inventory starts empty. Its authored marker finish actions define
        // the exact zero values read by the shared other-Buff predicates.
        let defaults=data["templates"].as_object().unwrap().values().flat_map(|t|t["body"]["eventToActions"]["ON_BUFF_FINISH"].as_array().into_iter().flatten())
            .filter(|a|a["_buffKey"]=="enemy_vtmstr_equip_avaliable"&&a["_blackboardKey"].as_str().is_some_and(|k|k.starts_with("enemy_vtmstr_equip_mark[")))
            .map(|a|serde_json::json!({"key":a["_blackboardKey"],"val":a["_defaultValue"],"overrideIfExists":false})).collect::<Vec<_>>();
        assert_eq!(defaults.len(),3,"equipment inventory definitions");
        let info=&mut data["templates"]["enemy_vtmstr_equip_avaliable"];
        info["kinds"].as_array_mut().unwrap().push("EnsureBlackboardDefaultValue".into());
        info["body"]["eventToActions"]["ON_BUFF_START"].as_array_mut().unwrap().push(serde_json::json!({"$type":"Torappu.Battle.Action.Nodes+EnsureBlackboardDefaultValue","_defaultSettings":defaults}));
        data
    })
}
pub(crate) fn inventory_template(key: &str) -> Option<&'static crate::prefab::TemplateInfo> {
    if key != "enemy_vtmstr_equip_avaliable" {
        return None;
    }
    static T: OnceLock<crate::prefab::TemplateInfo> = OnceLock::new();
    Some(T.get_or_init(|| {
        serde_json::from_value(assets()["templates"][key].clone())
            .expect("equipment inventory template")
    }))
}
pub(crate) fn merge_fields(fields: &mut crate::enemy_casting_buff::FieldFile) {
    let incoming: crate::enemy_casting_buff::FieldFile =
        serde_json::from_value(assets().clone()).expect("skill equipment schema");
    for (key, rows) in incoming.enemies {
        // The whole original component list preserves co-located component ordinals.
        fields.enemies.insert(key, rows);
    }
    fields.templates.extend(incoming.templates);
    for (key, clips) in incoming.animations {
        fields.animations.entry(key).or_default().extend(clips);
    }
}

/// [STUB FarthestPointMovement] Constant direction belongs to the original
/// projectile asset, regardless of the cast's self-selector/input target.
pub(crate) fn projectile_direction(
    key: &str,
) -> Result<Option<(crate::fp::Fp, crate::fp::Fp)>, &'static str> {
    use crate::fp::Fp;
    let Some(asset) = assets()["projectiles"].get(key) else {
        return Ok(None);
    };
    let rows = asset["components"]
        .as_array()
        .ok_or("projectile direction components missing")?;
    let Some(c) = rows.iter().find(|c| c["class"] == "FarthestPointMovement") else {
        return Ok(None);
    };
    if c["fields"]["_useConstDirection"] != 1 {
        return Ok(None);
    }
    let (x, y) = match c["fields"]["_constDirection"].as_i64() {
        Some(0) => (0, 1),
        Some(1) => (1, 0),
        Some(2) => (0, -1),
        Some(3) => (-1, 0),
        _ => return Err("projectile constant direction invalid"),
    };
    Ok(Some((Fp::from_int(x), Fp::from_int(y))))
}

#[cfg(all(test, feature = "repo-tests"))]
#[path = "../../ak_game/tests/support/text_enemy_skill_binding_equipment_behaviour.rs"]
mod tests;
