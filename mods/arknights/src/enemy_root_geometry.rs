//! Collider2D candidates for native PhysicsRange grid-box queries.
//! Source geometry is validated before an enemy enters the World. Binary32
//! shape intersection is the supported Host.
//!
//! Contact skin (P3 D21): a BoxCollider2D range (RangeExternColliderBatch.Rebuild
//! : one box per RangeData.boundingBoxes rect) is queried by
//! Box2dPhysicsUtil._OverlapCollider as
//! PhysicsScene2D.OverlapBox(bounds) (thunk ->,
//! icall OverlapBoxArray_Internal); Box2D overlap counts shapes closer than
//! their radii, and the box carries the project's Physics2DSettings
//! m_DefaultContactOffset 0.01 (APK rule-spec globalgamemanagers). So a circle
//! of radius r is found when its centre is within r + 0.01 of the tile box.
//! Device (PC rule-spec main_02-01, positions the operator reads = the
//! enemy's previous-frame position, since it ticks before the enemy):
//! found at 0.1078 (Durin / Fang, 841), 0.0965 (Durin 1473); not found at
//! 0.1196 (Kroos 840), 0.1188 (Kroos 1566), 0.1287 (Ardign 501): the
//! extra margin lies in (0.0078, 0.0188), the contact offset 0.01.
use serde::Deserialize;
use std::{collections::BTreeMap,sync::OnceLock};
use crate::{data::Cell,fp::Fp};

#[derive(Clone,Debug)]
pub enum Shape { Circle{radius:f32}, Box{offset:[f32;2],half:[f32;2]} }
#[derive(Clone,Debug)]
pub struct Geometry { shapes:Vec<Shape> }
pub(crate) fn circle(radius:f32)->Geometry{Geometry{shapes:vec![Shape::Circle{radius}]}}
/// Physics2DSettings.m_DefaultContactOffset (globalgamemanagers, float 0.01).
pub(crate) const CONTACT_OFFSET: f32 = 0.009_999_999_776_482_582;
#[derive(Deserialize)]
struct Asset {status:String,scale:[f32;3],rotation:[f32;4],#[serde(default)]has_parent:bool,colliders:Vec<Collider>}
#[derive(Deserialize)]struct Collider{class:String,enabled:bool,offset:[f32;2],radius:Option<f32>,size:Option<[f32;2]>,edge_radius:Option<f32>}
#[derive(Deserialize)]struct Catalog{denominator:usize,entries:BTreeMap<String,Asset>}
fn catalog()->&'static Catalog{
    static DATA:OnceLock<Catalog>=OnceLock::new();
    DATA.get_or_init(||serde_json::from_str(crate::rule_data_str!("enemy_root_geometry.json")).expect("original enemy root geometry"))
}
pub(crate) fn resolve(key:&str)->Result<Geometry,String>{let key=crate::prefab::base_key(key);
    let a=catalog().entries.get(key).ok_or_else(||format!("{key}: original enemy Collider2D missing"))?;
    if a.status!="observed" || a.has_parent{return Err(format!("{key}: original root transform unknown"));}
    if a.scale.iter().chain(a.rotation.iter()).any(|v|!v.is_finite()) {return Err(format!("{key}: nonfinite root transform"));}
    let mut shapes=Vec::new();
    for c in &a.colliders {
        if c.offset.iter().any(|v|!v.is_finite()){return Err(format!("{key}: nonfinite collider offset"));}
        let shape=match c.class.as_str(){
            "CircleCollider2D"=>{
                if c.offset!=[0.,0.]{return Err(format!("{key}: offset circle transform Host pending"));}
                // BattleFactory.CreateEnemy925f50 sets localScale to Vector3.one
                // after parenting. Prototype scale is provenance, not runtime
                // scale (Unity thunk6de1390, Vector3.cctor6dc2780).
                let radius=c.radius.filter(|r|r.is_finite()&&*r>=0.).ok_or_else(||format!("{key}: native circle radius missing/invalid"))?;
                Shape::Circle{radius}
            },
            "BoxCollider2D"=>{
                if a.rotation!=[0.,0.,0.,1.]||c.edge_radius!=Some(0.) {return Err(format!("{key}: rotated/rounded box Host pending"));}
                let size=c.size.filter(|s|s.iter().all(|v|v.is_finite()&&*v>=0.)).ok_or_else(||format!("{key}: native box size missing/invalid"))?;
                Shape::Box{offset:c.offset,half:[size[0]*0.5,size[1]*0.5]}
            },
            class=>return Err(format!("{key}: collider {class} Host pending")),
        };
        // A known disabled collider contributes no physical candidates.
        if c.enabled {shapes.push(shape);}
    }
    Ok(Geometry{shapes})
}
/// Two axis-aligned boxes (centre gap `d`, target half extents `half`, the
/// unit tile box half 0.5) overlap within `skin` when the distance between
/// their cores is at most the skin: the gaps per axis meet as a circle.
fn box_skin_overlap(d:(f32,f32),half:[f32;2],skin:f32)->bool{
    let gx=(d.0.abs()-(half[0]+0.5)).max(0.);
    let gy=(d.1.abs()-(half[1]+0.5)).max(0.);
    gx*gx+gy*gy<=skin*skin
}
/// Bounds of an authored box with zero edge radius against the target shape.
/// Generated tile range queries keep their separately validated contact skin.
pub(crate) fn plain_box_overlaps_circle(gap: (f32, f32), half: [f32; 2], radius: f32) -> bool {
    let dx = (gap.0.abs() - half[0]).max(0.0);
    let dy = (gap.1.abs() - half[1]).max(0.0);
    dx * dx + dy * dy <= radius * radius
}

impl Geometry {
    /// Box2dPhysicsUtil._OverlapCollider with a CircleCollider2D
    /// range of radius `r` at `centre` (PhysicsRange.DoFindTargets a02c20):
    /// a circle body is found when the centres are closer than the radii
    /// sum (假设：circles carry no contact skin; a box body is reached
    /// within r + the contact offset, as `overlaps_cells`). P3 c10-pudd
    /// 941: gopro (r 0.1) 1.734 from the 1.7 chain range is found.
    pub(crate) fn overlaps_circle(&self,pos:(Fp,Fp),centre:(Fp,Fp),r:Fp)->bool{
        let x=pos.0.as_f32()-centre.0.as_f32();
        let y=pos.1.as_f32()-centre.1.as_f32();
        let r=r.as_f32();
        self.shapes.iter().any(|shape|match shape {
            Shape::Circle{radius}=>x*x+y*y<=(r+radius)*(r+radius),
            Shape::Box{offset,half}=>{
                let gx=((x+offset[0]).abs()-half[0]).max(0.);
                let gy=((y+offset[1]).abs()-half[1]).max(0.);
                gx*gx+gy*gy<=(r+CONTACT_OFFSET)*(r+CONTACT_OFFSET)
            },
        })
    }
    pub(crate) fn overlaps_plain_box(&self, gap: (f32, f32), half: [f32; 2]) -> bool {
        self.shapes.iter().any(|shape| match shape {
            Shape::Circle { radius } => plain_box_overlaps_circle(gap, half, *radius),
            Shape::Box { offset, half: target } => plain_box_overlaps_circle(
                (gap.0 + offset[0], gap.1 + offset[1]),
                [half[0] + target[0], half[1] + target[1]], 0.0,
            ),
        })
    }
    pub(crate) fn overlaps_cells(&self,pos:(Fp,Fp),cells:&[Cell])->bool{
        let x=pos.0.as_f32();let y=pos.1.as_f32();
        cells.iter().any(|c|self.shapes.iter().any(|shape|match shape {
            Shape::Circle{radius}=>{
                let dx=(x-c.col as f32).abs()-0.5;
                let dy=(y-c.row as f32).abs()-0.5;
                let dx=dx.max(0.);let dy=dy.max(0.);
                let reach=radius+CONTACT_OFFSET;
                dx*dx+dy*dy<=reach*reach
            },
            // Box2D b2TestOverlap = b2Distance(useRadii) < rA + rB: a polygon's
            // skin radius is a Minkowski rounding, so the reach past a box
            // target is round at its corners, not a per-axis widening.
            // 未实测：the amount (0.01 if only the query box carries the
            // contact offset, as the measured circle case r + 0.01 implies;
            // 0.02 if the BoxCollider2D target carries one too) waits for a
            // device case on one of the box-collider enemies.
            Shape::Box{offset,half}=>box_skin_overlap(
                (x+offset[0]-c.col as f32,y+offset[1]-c.row as f32),*half,CONTACT_OFFSET),
        }))
    }
}

#[cfg(all(test, feature = "repo-tests"))]mod tests{
    use super::*;
    #[test]fn box_skin_reaches_round_corners_not_per_axis(){
        let h=[0.2,0.2];let e=0.7;
        // Along one axis the skin reaches 0.01 past the face.
        assert!(box_skin_overlap((e+0.009,0.),h,CONTACT_OFFSET));
        assert!(!box_skin_overlap((e+0.011,0.),h,CONTACT_OFFSET));
        // Diagonally 0.008 past both faces is 0.0113 from the corner: outside
        // the rounded skin, though inside a per-axis widening.
        assert!(!box_skin_overlap((e+0.008,e+0.008),h,CONTACT_OFFSET));
        assert!(box_skin_overlap((e+0.007,e+0.007),h,CONTACT_OFFSET));
    }
    #[test]fn all_original_root_shapes_are_explicitly_classified(){
        assert_eq!(catalog().entries.len(),catalog().denominator);
        for key in catalog().entries.keys(){resolve(key).unwrap_or_else(|e|panic!("{e}"));}
        assert!(resolve("missing-native-asset").is_err());
    }
    #[test]fn circle_edge_enters_before_its_center_and_boxes_keep_offset(){
        let range=[Cell{row:4,col:2}];
        let circle=resolve("enemy_1007_slime_2").unwrap();
        assert!(!circle.overlaps_cells((Fp::from_data(1.389),Fp::from_int(4)),&range));
        assert!(circle.overlaps_cells((Fp::from_data(1.391),Fp::from_int(4)),&range));
        let shape=Geometry{shapes:vec![Shape::Box{offset:[0.,1.],half:[1.475,1.475]}]};
        assert!(shape.overlaps_cells((Fp::ZERO,Fp::ZERO),&[Cell{row:2,col:1}]));
        assert!(!shape.overlaps_cells((Fp::ZERO,Fp::ZERO),&[Cell{row:3,col:2}]));
    }
    /// P3 D21 device bounds (PC rule-spec main_02-01): an r 0.1 slime whose
    /// previous-frame centre is 0.1078 from a range tile (Fang / Durin, 841)
    /// is found, one at 0.1188 (Kroos, 1566) is not.
    #[test]fn contact_offset_widens_the_circle_reach_between_the_device_bounds(){
        let range=[Cell{row:4,col:2}];
        let circle=resolve("enemy_1007_slime").unwrap();
        for (gap,found) in [(0.1078,true),(0.0965,true),(0.1188,false),(0.1196,false),(0.1287,false)]{
            assert_eq!(circle.overlaps_cells((Fp::from_data(1.5-gap),Fp::from_int(4)),&range),found,"gap {gap}");
            assert_eq!(circle.overlaps_cells((Fp::from_int(2),Fp::from_data(4.5+gap)),&range),found,"gap {gap} above");
        }
    }
    #[test]fn factory_replaces_prototype_scale_before_runtime_overlap(){
        let key="enemy_1122_sphond_2";
        let original=&catalog().entries[key];
        assert_ne!(original.scale,[1.,1.,1.]);
        let Geometry{shapes}=resolve(key).unwrap();
        let Shape::Circle{radius}=shapes[0]else{panic!("original circle");};
        assert_eq!(radius,original.colliders[0].radius.unwrap(),"factory Vector3.one, not serialized prototype scale");
    }
}
