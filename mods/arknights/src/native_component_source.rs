//! Match original serialized MonoBehaviour sources to a compact prefab view.
//! A raw component ordinal is not a compact component ordinal.
use crate::prefab::{Comp,EnemyPrefab};
#[derive(Clone,Debug)]
pub struct Source {pub path:String,pub class:String,pub path_id:i64,pub kind:String,pub component:Comp}
/// Resolve first, mutate second. Duplicate typed references need original
/// PathID; a unique typed reference can acquire its original source PathID.
pub fn merge(prefab:&mut EnemyPrefab,source:Source)->Result<usize,String>{
 if source.path.is_empty()||source.class.is_empty()||source.kind.is_empty()||source.path_id==0{return Err("native component source typed identity/PathID/kind missing".into())}
 let by_id=prefab.comps.iter().enumerate().filter(|(_,c)|c.source_path_id==Some(source.path_id)).map(|(i,_)|i).collect::<Vec<_>>();
 if by_id.len()>1{return Err("native component source PathID duplicated in prefab".into())}
 let index=if let Some(&i)=by_id.first(){
  let c=&prefab.comps[i];if c.path!=source.path||c.class!=source.class{return Err("native component source PathID disagrees with typed reference".into())}Some(i)
 }else{
  let typed=prefab.comps.iter().enumerate().filter(|(_,c)|c.path==source.path&&c.class==source.class).map(|(i,_)|i).collect::<Vec<_>>();
  match typed.as_slice(){[]=>None,[i]=>{if prefab.comps[*i].source_path_id.is_some(){return Err("native component source typed reference belongs to a different PathID".into())}Some(*i)},_=>return Err("native component source typed reference ambiguous without retained PathID".into())}
 };
 match index{
  Some(i)=>{let c=&mut prefab.comps[i];c.source_path_id=Some(source.path_id);c.opts.extend(source.component.opts);c.buffs.extend(source.component.buffs);c.nodes.extend(source.component.nodes);if source.component.actions.is_some(){c.actions=source.component.actions;}Ok(i)},
  None=>{let mut c=source.component;if c.path!=source.path||c.class!=source.class||c.kind!=source.kind{return Err("native missing component payload typed identity mismatch".into())}c.source_path_id=Some(source.path_id);let i=prefab.comps.len();prefab.comps.push(c);Ok(i)},
 }
}
#[cfg(all(test, feature = "repo-tests"))]mod tests{
 use super::*;
 fn source(path:&str,class:&str,id:i64)->Source{Source{path:path.into(),class:class.into(),path_id:id,kind:"other".into(),component:Comp{path:path.into(),class:class.into(),kind:"other".into(),..Default::default()}}}
 #[test]fn source_path_and_class_override_no_compact_ordinal_and_preserve_actual_missing_components(){
  let mut p=EnemyPrefab{comps:vec![Comp{path:"u/Mode".into(),class:"UnitMode".into(),kind:"mode".into(),..Default::default()}],..Default::default()};
  assert_eq!(merge(&mut p,source("u/Graphic","EmptyAnimator",41)).unwrap(),1);assert_eq!(merge(&mut p,source("u/Mode","UnitMode",77)).unwrap(),0);assert_eq!(p.comps[0].class,"UnitMode");assert_eq!(p.comps[0].source_path_id,Some(77));assert_eq!(p.comps[1].source_path_id,Some(41));
 }
 #[test]fn duplicate_typed_components_are_not_guessed_and_bad_source_is_not_inserted(){
  let c=Comp{path:"u".into(),class:"Behaviour".into(),kind:"other".into(),..Default::default()};let mut p=EnemyPrefab{comps:vec![c.clone(),c],..Default::default()};assert!(merge(&mut p,source("u","Behaviour",5)).unwrap_err().contains("ambiguous"));assert_eq!(p.comps.len(),2);p.comps[1].source_path_id=Some(5);assert_eq!(merge(&mut p,source("u","Behaviour",5)).unwrap(),1);
  assert!(merge(&mut p,source("v","Other",5)).unwrap_err().contains("disagrees"));assert_eq!(p.comps.len(),2);
 }
}
