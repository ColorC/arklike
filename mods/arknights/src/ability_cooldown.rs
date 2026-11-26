//! EasyToStartAbility.OnCastEnd f9be00 -> _CheckNeedResetCooldown f9c1e0.
//! An end callback rule, never readiness lookahead or per-tick time snapping.
use crate::fp::Fp;
use serde::Deserialize;
use std::{collections::BTreeMap,sync::OnceLock};
#[derive(Deserialize)]struct Asset{easy:bool,strategy:Option<u8>,error:Option<String>,#[serde(default)]allow_no_target:Option<bool>}
#[derive(Deserialize)]struct Assets{entries:BTreeMap<String,Asset>}
pub(crate) fn strategy(path:&str,class:&str)->Result<Option<u8>,String>{
    static DATA:OnceLock<Assets>=OnceLock::new();
    let data=DATA.get_or_init(||serde_json::from_str(crate::rule_data_str!("ability_cooldown_inputs.json")).expect("native Ability cooldown inputs"));
    let key=format!("{path}#{class}");
    let asset=data.entries.get(&key).ok_or_else(||format!("{key}: actual Ability cooldown-reset input missing"))?;
    if let Some(error)=&asset.error{return Err(format!("{key}: {error}"));}
    if !asset.easy{return Ok(None);}
    asset.strategy.map(Some).ok_or_else(||format!("{key}: original reset strategy missing"))
}
/// Ability.get_allowNoTarget (slot 18) of the actual casting Ability, as
/// scripts/m1_extract_ability_cooldown_inputs.py resolves it from the most
/// derived override (AbilityStandard: selectTargetSource == NONE;
/// AbstractAnimatedAbility: that or `_allowNoTarget`, absent =
/// false). An identity without a resolved value reads false, the C# default.
pub(crate) fn allow_no_target(path:&str,class:&str)->bool{
    allow_no_target_at_path(&format!("{path}#{class}"))
}
pub(crate) fn allow_no_target_at_path(path:&str)->bool{
    static DATA:OnceLock<Assets>=OnceLock::new();
    let data=DATA.get_or_init(||serde_json::from_str(crate::rule_data_str!("ability_cooldown_inputs.json")).expect("native Ability cooldown inputs"));
    let hit=|a:&Asset|a.allow_no_target==Some(true);
    if path.contains('#'){return data.entries.get(path).is_some_and(hit);}
    let prefix=format!("{path}#");
    let mut m=data.entries.range(prefix.clone()..).take_while(|(k,_)|k.starts_with(&prefix));
    match (m.next(),m.next()) {(Some((_,a)),None)=>hit(a),_=>false}
}
pub(crate) fn strategy_at_path(path:&str)->Result<Option<u8>,String>{
    if let Some((object,class))=path.rsplit_once('#'){return strategy(object,class);}
    #[derive(Deserialize)]struct All{entries:BTreeMap<String,Asset>}
    static DATA:OnceLock<All>=OnceLock::new();
    let data=DATA.get_or_init(||serde_json::from_str(crate::rule_data_str!("ability_cooldown_inputs.json")).expect("native Ability cooldown inputs"));
    let prefix=format!("{path}#");
    let mut matches=data.entries.range(prefix.clone()..).take_while(|(k,_)|k.starts_with(&prefix));
    let (_,asset)=matches.next().ok_or_else(||format!("{path}: native Ability identity missing"))?;
    if matches.next().is_some(){return Err(format!("{path}: multiple native Abilities need exact selected component identity"));}
    if let Some(error)=&asset.error{return Err(format!("{path}: {error}"));}
    if !asset.easy{return Ok(None);}
    asset.strategy.map(Some).ok_or_else(||format!("{path}: original reset strategy missing"))
}
pub(crate) fn needs_reset(strategy:u8,cached:Fp,cooldown:Fp,left:Fp,delta:Fp)->bool{
    let mut clock=crate::common_clock::Clock::attached(cooldown);
    clock.duration_snapshot=Some(cached);clock.timer.remaining=left;
    clock.need_easy_reset(i32::from(strategy),cooldown,
        ||crate::common_clock::half_fixed_frame(Some(crate::battle::FIXED_DELTA_TIME.as_f32())),
        ||Ok(delta)).expect("original fixed input and actual clock fields are supplied")
}
#[cfg(all(test, feature = "repo-tests"))]mod tests{
    use super::*;
    #[test]fn native_end_reset_requires_matching_duration_and_strict_frame_threshold(){
        let dt=crate::battle::FIXED_DELTA_TIME;let half=dt.div(Fp::from_int(2));let eps=Fp::from_raw(42_950);
        assert!(needs_reset(1,Fp::ONE,Fp::ONE,half-eps-Fp::from_raw(1),dt));
        assert!(!needs_reset(1,Fp::ONE,Fp::ONE,half-eps,dt));
        assert!(!needs_reset(1,Fp::ONE,Fp::ONE+eps,Fp::ZERO,dt));
        assert!(!needs_reset(0,Fp::ONE,Fp::ONE,Fp::ZERO,dt));
        assert!(needs_reset(2,Fp::ONE,Fp::ONE,dt-eps-Fp::from_raw(1),dt));
    }
}
