//! [STUB GlobalBuff] Remaining relic hosts, using literal text and table BB.
use crate::{attributes::{Attr, FormulaItem}, fp::Fp, nodes::{Ev, Graph, Op}, relic::Bb, template::PrefabBuff};
use std::sync::Arc;
pub fn custom_mods(key: &str) -> bool {
    matches!(key, "enemy_lighter" | "rogue_5_character_in_candle_holder_common_buff" | "rogue_5_host_in_candle_holder_common_buff")
}
pub fn bind_mods(key: &str, b: &PrefabBuff, bb: &Bb) -> Result<Option<Vec<(Attr, FormulaItem, Fp)>>, String> {
    if !custom_mods(key) && key!="rogue_5_character_sp_zone_attri_up" {return Ok(None)}
    if key == "enemy_lighter" {
        bb.num("mass_level").ok_or("enemy_lighter: mass_level missing")?;
        return Ok(Some(vec![]));
    }
    // These shared templates declare every optional attribute. Only supplied
    // blackboard entries are modifiers; absent entries are not numeric zero.
    let mut mods = vec![];
    for &(at, item, value, load) in &b.mods {
        let attr = Attr::from_native(at).ok_or_else(||format!("unsupported attribute {at}"))?;
        if let Some(value) = if load { bb.num(attr.bb_key()) } else { Some(value) } {
            mods.push((attr, FormulaItem::from_native(item), Fp::from_data(value)));
        }
    }
    if mods.is_empty() {return Err(format!("{key}: no attribute values"));}
    Ok(Some(mods))
}
pub fn compile(key: &str, bb: &Bb) -> Result<Option<Arc<Graph>>, String> {
    if !custom_mods(key) {return Ok(None)}
    let mut graph = Graph::default();
    for event in [Ev::BuffStart, Ev::BuffFinish] {
        graph.events.push((event,vec![Op::RelicEvent{key:key.into(),bb:bb.clone(),event}]));
    }
    Ok(Some(Arc::new(graph)))
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn missing_mass_is_an_error() {
        let b=&crate::template::prefabs().globals["enemy_lighter"].parts[0].buffs[0];
        assert!(bind_mods("enemy_lighter",b,&Bb::default()).is_err());
    }
    #[test]
    fn optional_candle_fields_are_not_synthesized() {
        let k="rogue_5_character_in_candle_holder_common_buff";
        let b=&crate::template::prefabs().globals[k].parts[0].buffs[0];
        let mods=bind_mods(k,b,&Bb::parse(&serde_json::json!({"max_hp":0.3})).unwrap()).unwrap().unwrap();
        assert_eq!(mods,vec![(Attr::MaxHp,FormulaItem::Multiplier,Fp::from_data(0.3))]);
        assert!(bind_mods(k,b,&Bb::default()).is_err());
    }
}
