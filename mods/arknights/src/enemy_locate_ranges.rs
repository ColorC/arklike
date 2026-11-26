//! Native EntityLocateRange.GetTiles: tile world-position points inside root colliders.
//! Enemy._UpdateCurrentTile ac8ee0 owns the cache; Unity Collider2D.OverlapPoint
//! uses the source-validated, parentless, unrotated unit-scale box/circle subset.
use crate::{data::{Cell,Level},fp::Fp,world::Uid};
use serde::Deserialize;
use std::{collections::BTreeMap,sync::OnceLock};
#[derive(Deserialize)]
struct Sources {schema:String,assets:BTreeMap<String,Asset>}
#[derive(Deserialize)]
struct Asset {native_class:String,giant:bool,status:String,reason:Option<String>,use_blackboard_range_id:serde_json::Value,colliders:Vec<Shape>}
#[derive(Deserialize)]
struct Shape {#[serde(rename="class")]class:String,offset:[f32;2],size:Option<[f32;2]>,radius:Option<f32>}
fn sources()->&'static Sources {
    static D:OnceLock<Sources>=OnceLock::new();
    D.get_or_init(||{let d:Sources=serde_json::from_str(crate::rule_data_str!("giant_locate_ranges.json")).expect("EntityLocateRange source geometry");assert_eq!(d.schema,"ak_game.giant-locate-ranges.v1");d})
}
impl Asset {
    fn validate(&self)->Result<(),String>{
        if self.status!="ok" {return Err(format!("EntityLocateRange source refused: {}",self.reason.as_deref().unwrap_or("missing validation reason")));}
        if self.use_blackboard_range_id!=0 {return Err("EntityLocateRange blackboard range Host pending".into());}
        if !matches!(self.native_class.as_str(),"Enemy"|"EnemyGiantBoss"|"TeamSideEnemyGiantBoss")||self.giant!=matches!(self.native_class.as_str(),"EnemyGiantBoss"|"TeamSideEnemyGiantBoss"){return Err("EntityLocateRange native class proof missing".into());}
        if self.colliders.len()!=1 {return Err("EntityLocateRange root collider count unavailable".into());}
        for shape in &self.colliders {shape.contains((0.,0.))?;}
        Ok(())
    }
}
impl Shape {
    fn contains(&self,point:(f32,f32))->Result<bool,String>{
        if !self.offset.into_iter().all(f32::is_finite)||![point.0,point.1].into_iter().all(f32::is_finite){return Err("EntityLocateRange nonfinite source geometry".into());}
        match self.class.as_str(){
            // Source validation proves identity root scale/rotation, no parent,
            // non-composite box and edgeRadius0. No half-tile expansion/tolerance.
            "BoxCollider2D"=>{let size=self.size.ok_or("locate box size missing")?;if !size.into_iter().all(|v|v.is_finite()&&v>0.){return Err("locate box size invalid".into());}
                let half=(size[0]*0.5,size[1]*0.5);Ok(point.0>=self.offset[0]-half.0&&point.0<=self.offset[0]+half.0&&point.1>=self.offset[1]-half.1&&point.1<=self.offset[1]+half.1)},
            "CircleCollider2D"=>{let radius=self.radius.ok_or("locate circle radius missing")?;if !radius.is_finite()||radius<=0.{return Err("locate circle radius invalid".into());}let d=(point.0-self.offset[0],point.1-self.offset[1]);Ok(d.0*d.0+d.1*d.1<=radius*radius)},
            other=>Err(format!("EntityLocateRange collider {other} Host pending")),
        }
    }
}
fn footprint(level:&Level,key:&str,pos:(Fp,Fp),root:Option<Cell>)->Result<Option<Vec<Cell>>,String>{
    let Some(asset)=sources().assets.get(key) else{return Ok(None);};asset.validate()?;
    let pos=(pos.0.as_f32(),pos.1.as_f32());let mut tiles=Vec::new();
    for row in 0..level.height {for col in 0..level.width {
        let cell=Cell{row,col};if Some(cell)==root{continue;}
        let point=crate::route::centre(cell);let local=(point.0.as_f32()-pos.0,point.1.as_f32()-pos.1);
        for shape in &asset.colliders {if shape.contains(local)? {tiles.push(cell);break;}}
    }}
    Ok(Some(tiles))
}
impl<S:crate::event::Sink> crate::battle::Battle<S>{
    /// Enemy constructor creates an empty m_currentSubTiles list. Native default
    /// DynamicConfig.InternalConfig ctor3e57360 stores true at+0x15; Enemy.Init
    /// therefore initializes center only. No queried geometry is fabricated here.
    pub(crate) fn init_enemy_locate_tiles(&mut self,uid:Uid){
        let Some(e)=self.world.enemy[uid as usize] else{return;};let key=&self.level.enemies[e.template as usize].prefab;
        if let Some(asset)=sources().assets.get(key){self.enemy_locate_tiles.insert(uid,asset.validate().map(|()|Vec::new()));}
    }
    /// Enemy.Init's non-delayed branch follows Entity.Init/OnInit, after abilities.
    pub(crate) fn complete_enemy_tile_init(&mut self,uid:Uid){
        if !self.delay_update_tile_for_enemy&&self.world.enemy[uid as usize].is_some(){
            // BObject.Init6afb40 marks inited before Entity.Init returns to
            // Enemy.Initabca30's immediate tile update. RootTileChanged may
            // create Buffs here; their OnStart must run immediately.
            self.world.inited[uid as usize]=true;
            self.update_enemy_current_tile(uid,false);
        }
    }
    pub(crate) fn refresh_enemy_locate_tiles(&mut self,uid:Uid)->Result<(),String>{
        let Some(e)=self.world.enemy[uid as usize] else{return Ok(());};let key=&self.level.enemies[e.template as usize].prefab;
        match footprint(&self.level,key,self.world.pos[uid as usize],self.world.motion[uid as usize].current_tile){
            Ok(Some(tiles))=>{self.enemy_locate_tiles.insert(uid,Ok(tiles));Ok(())},
            Ok(None)=>Ok(()),
            Err(why)=>{self.enemy_locate_tiles.insert(uid,Err(why.clone()));Err(why)},
        }
    }
    pub(crate) fn native_root_sub_tiles(&self,uid:Uid)->Result<&[Cell],String>{
        self.enemy_locate_tiles.get(&uid).ok_or_else(||"Enemy.rootSubTiles initialization Host not produced".to_string())?.as_ref().map(Vec::as_slice).map_err(Clone::clone)
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    #[test]
    fn source_inventory_covers_all_giant_roots_and_rejects_unknown_shapes(){
        let d=sources();assert_eq!(d.assets.len(),21);assert_eq!(d.assets.values().filter(|a|a.giant).count(),20);
        assert_eq!(d.assets.values().filter(|a|a.giant&&a.colliders[0].class=="BoxCollider2D").count(),18);
        assert_eq!(d.assets.values().filter(|a|a.giant&&a.colliders[0].class=="CircleCollider2D").count(),2);
        for (key,asset) in &d.assets{asset.validate().unwrap_or_else(|e|panic!("{key}: {e}"));}
        let shape=Shape{class:"PolygonCollider2D".into(),offset:[0.,0.],size:None,radius:None};assert!(shape.contains((0.,0.)).is_err());
    }
    #[test]
    fn overlap_point_uses_actual_circle_and_box_points_without_tile_expansion(){
        let circle=Shape{class:"CircleCollider2D".into(),offset:[0.,0.],size:None,radius:Some(1.48)};
        assert!(circle.contains((1.,1.)).unwrap());assert!(!circle.contains((1.25,1.)).unwrap());
        let square=Shape{class:"BoxCollider2D".into(),offset:[0.,1.],size:Some([2.95,2.95]),radius:None};
        assert!(square.contains((1.25,2.25)).unwrap());assert!(!square.contains((1.5,1.)).unwrap());
    }
}
