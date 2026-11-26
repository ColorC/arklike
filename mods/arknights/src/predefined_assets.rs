//! Minimal prefab facts for all predefined families, extracted from bindings.
use serde_json::Value;
use std::sync::OnceLock;

pub fn doc() -> &'static Value {
    static DOC: OnceLock<Value> = OnceLock::new();
    DOC.get_or_init(|| {
        let mut d: Value = serde_json::from_str(crate::rule_data_str!("predefined_prefabs.json")).expect("predefined prefab data");
        let additional:Value=serde_json::from_str(crate::rule_data_str!("relic_remaining_prefabs.json")).expect("relic device assets");
        for field in ["entities","skills","templates"]{d[field].as_object_mut().expect("predefined maps").extend(additional[field].as_object().expect("relic asset map").clone());}
        let cards=level_cards();
        for field in ["entities","skills","templates"] {d[field].as_object_mut().expect("predefined maps").extend(cards[field].as_object().expect("level token card map").clone());}
        let spawned:Value=serde_json::from_str(crate::rule_data_str!("predefined_spawn_closure.json")).expect("predefined spawn dependencies");
        for field in ["entities","skills","templates"] {d[field].as_object_mut().expect("predefined maps").extend(spawned[field].as_object().expect("spawn dependency map").clone());}
        let runtime:Value=serde_json::from_str(crate::rule_data_str!("predefined_range_colliders.json")).expect("predefined runtime dependencies");
        d["templates"].as_object_mut().unwrap().extend(runtime["templates"].as_object().unwrap().clone());
        assert_eq!(d["schema"], "ak_game.predefined-prefabs.v1");
        d
    })
}

/// All level tokenCards and their referenced logic closure, including bodies
/// that the interpreter explicitly refuses until their Host is implemented.
pub(crate) fn level_cards()->&'static Value {
    static D:OnceLock<Value>=OnceLock::new();
    D.get_or_init(||{
        let d:Value=serde_json::from_str(crate::rule_data_str!("level_token_card_prefabs.json")).expect("level token card assets");
        assert_eq!(d["schema"],"ak_game.level-token-card-prefabs.v1");d
    })
}

pub fn entity(key: &str) -> Option<&'static Value> {
    doc()["entities"].get(key).or_else(||crate::enemy_casting_tokens::assets()["entities"].get(key)).or_else(||crate::enemy_casting_sui::assets()["entities"].get(key)).or_else(||crate::enemy_casting_card::token_assets()["entities"].get(key)).or_else(||crate::enemy_projectile_talents::device(key)).or_else(||crate::enemy_tile_cast_deployment_hosts::assets()["tokens"].get(key))
}

pub fn template_info(key: &str) -> Option<&'static crate::prefab::TemplateInfo> {
    static TEMPLATES: OnceLock<std::collections::BTreeMap<String,crate::prefab::TemplateInfo>> = OnceLock::new();
    TEMPLATES.get_or_init(|| serde_json::from_value(doc()["templates"].clone()).expect("predefined template closure")).get(key).or_else(||crate::enemy_casting_card::token_template(key))
}

pub fn prefab(raw: &Value) -> crate::prefab::EnemyPrefab {
    let mut p = crate::prefab::EnemyPrefab::default();
    for c in raw["components"].as_array().into_iter().flatten() {
        let class = c["class"].as_str().unwrap_or("");
        if crate::component::is_presentation(class) { continue; }
        let mut c = c.clone();
        if c.get("go_path").is_none() { c["go_path"] = c["path"].clone(); }
        let mut comp=crate::prefab::comp_of(&c);
        if let Some(scale)=c["fields"].get("_atkScale"){comp.opts.insert("_atkScale".into(),scale.clone());}
        p.comps.push(comp);
    }
    // Original offline collider extraction, shared by unit and skill prefabs.
    let geometry: &Value = { static D: OnceLock<Value> = OnceLock::new();
        D.get_or_init(||serde_json::from_str(crate::rule_data_str!("predefined_range_colliders.json")).expect("predefined collider assets")) };
    for entity in geometry["entities"].as_object().into_iter().flatten().map(|(_,v)|v)
        .chain(geometry["operator_entities"].as_object().into_iter().flatten().map(|(_,v)|v)) {
        for (path,rows) in entity["colliders"].as_object().into_iter().flatten() {
            if !p.comps.iter().any(|c|c.path==*path&&c.class=="CircleRange"){continue;}
            let rows=rows.as_array().expect("collider rows");
            assert_eq!(rows.len(),1,"predefined circle collider count");let row=&rows[0];
            assert!(row["class"]=="CircleCollider2D"&&row["enabled"]==true&&row["offset"]==serde_json::json!([0.,0.])
                &&row["uniform_scale"]==1.&&row["skew"]==0.&&row["body_affine"]==serde_json::json!([1.,0.,0.,1.,0.,0.]),"predefined circle geometry");
            let c=p.at(path).find(|c|c.class=="CircleRange").unwrap();
            let spec=crate::prefab::CircleRangePrefab{radius:row["radius"].as_f64(),scaleble:c.opt_i64("_scaleble")!=0,
                extendable:c.opt_i64("_extendable")!=0,bb_range_id:c.opt_i64("_useBlackboardRangeId")!=0};
            p.circle_ranges.insert(path.clone(),spec);
        }
    }
    crate::relic_remaining_devices::modes(&mut p,raw);
    p
}
