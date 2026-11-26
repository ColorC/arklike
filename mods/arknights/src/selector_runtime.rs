//! production adapter for ordinary attached ability selectors.
//! Source list kernels are in selector_source.rs; prefab options remain on
//! the ability, rather than borrowing the normal-attack selector.
use std::sync::Arc;
use crate::component::CRange;
use crate::fp::Fp;
use crate::prefab::{Comp, EnemyPrefab};
use crate::world::Uid;
use crate::event::Sink;
use crate::battle::Battle;
use crate::selector_source::TagBuffFilter;

/// Original range_table grids additionally needed by casting projectiles.
pub(crate) fn fixed_grid(id:&str)->Option<&'static Vec<(i32,i32)>> {
    if let Some(grid)=crate::enemy_template_summon_action_hosts::fixed_grid(id){return Some(grid);}
    // [STUB ConstBoxRange] Preserve the authored range-table cells; these
    // pass through the same facing transform as every other grid selector.
    static SPATIAL:std::sync::OnceLock<std::collections::BTreeMap<String,Vec<(i32,i32)>>>=std::sync::OnceLock::new();
    if let Some(grid)=SPATIAL.get_or_init(||serde_json::from_str::<serde_json::Value>(crate::rule_data_str!("enemy_tile_spatial_effects_assets.json")).and_then(|v|serde_json::from_value(v["ranges"].clone())).expect("spatial range table")).get(id){return Some(grid);}
    static EXTRA:std::sync::OnceLock<std::collections::BTreeMap<String,Vec<(i32,i32)>>>=std::sync::OnceLock::new();
    crate::replacement::fixed_grid(id).or_else(||crate::operator_mode_aura::fixed_grid(id)).or_else(||EXTRA.get_or_init(||
        serde_json::from_str(crate::rule_data_str!("enemy_casting_ranges.json")).expect("casting range table")
    ).get(id))
}

pub(crate) struct GridPositionRange { pub cells: Vec<(i32,i32)>, pub extendable: bool, pub blackboard: bool }
/// A7: GridPositionRange._gridPositions per component path.
pub(crate) fn grid_position_range(path:&str)->Option<&'static GridPositionRange> {
    static D:std::sync::OnceLock<std::collections::BTreeMap<String,GridPositionRange>>=std::sync::OnceLock::new();
    D.get_or_init(||{
        let v:serde_json::Value=serde_json::from_str(crate::rule_data_str!("grid_position_ranges.json")).expect("data/grid_position_ranges.json");
        v["ranges"].as_object().unwrap().iter().map(|(k,r)|(k.clone(),GridPositionRange{
            cells:r["cells"].as_array().unwrap().iter().map(|c|(c[0].as_i64().unwrap() as i32,c[1].as_i64().unwrap() as i32)).collect(),
            extendable:r["extendable"].as_i64()!=Some(0), blackboard:r["blackboard"].as_i64()!=Some(0)})).collect()
    }).get(path)
}

#[derive(Clone, Debug, PartialEq)]
pub struct SelectorSpec {
    /// Authored ConstBoxRange grids; independent of the owner's live range.
    pub fixed_grid: Option<Arc<Vec<(i32,i32)>>>,
    pub class: String,
    pub range: CRange,
    pub range_path: String,
    pub self_only: bool,
    pub host_only: bool,
    pub tile_only: bool,
    pub side: i64,
    pub motion: i64,
    pub category: i64,
    pub ignore_target_free: bool,
    pub force_ignore_camouflage: bool,
    /// [STUB TargetOptions] Ignore this flag alone; retain other untargetability.
    pub target_free_exempt: u32,
    pub ignore_ally_target_free: bool,
    pub ignore_heal_free: bool,
    pub ignore_motion: bool,
    pub exclude_owner: bool,
    pub filter: TagBuffFilter,
    pub post: i64,
    pub max: usize,
    pub secondary: Option<Secondary>,
    /// T06a `AdvancedSelectorWithTileHeightType._heightType` (+0x110): the
    /// post filter keeps only candidates whose root tile has this height
    /// (None: not a tile-height selector).
    pub height: Option<i64>,
    /// A7: BlockedOrAdvancedSelector `_limitedMaxTargetNumToBlockedCnt`
    /// (DoFindTargets -> BattleUtil.LimitMaxNumToBlockCnt
    /// ): Some(allow_zero) caps the max at the owner's block count
    /// (at least 1 unless `_allowZeroBlockCntLimit`).
    pub block_cnt_limit: Option<bool>,
    /// Review round 3: a subclass OnPostFilter run before the base one.
    pub post_class: Option<PostClass>,
}

/// Review round 3: subclass post filters, each run before the base
/// AdvancedSelector.OnPostFilter (like `height`).
#[derive(Clone, Debug, PartialEq)]
pub enum PostClass {
    GlobalBuffRange {key:String},
    TargetRules { rules: crate::enemy_target_range_selector_hosts::TargetRules, base:Option<Box<PostClass>> },
    /// [STUB AdvancedSelectorSortWithCausedDamage] Actual settled HP damage.
    CausedDamage {key:String,max:usize,character_only:bool},
    /// [STUB SelfSelectorInCertainCondition] Conditions apply to the
    /// real owner before that owner can satisfy a skill's target trigger.
    SelfCondition {max_hp_ratio:Option<Fp>,not_buffs:Vec<String>,contain_buffs:Vec<String>},
    /// AdvancedSelectorWithAbnormalFlag.OnPostFilter:
    /// `_abnormalFlagExcluded` (+0x110), `_abnormalFlags` (+0x118),
    /// `_filterAbnormalImmune` (+0x120).
    AbnormalFlag { flags: Vec<i32>, excluded: bool, immune: bool },
    /// [STUB AdvancedSelectorWithID] Literal Entity.id equality is a hard
    /// post filter, before ordinary nearest/order/max-target processing.
    Id { id: String, excluded: bool },
    /// [STUB AdvancedSelectorWithTagAndBuffWithinHpRatio] Hard HP bounds
    /// compose with the inherited tag/buff condition before post ordering.
    HpRatio { min: Option<Fp>, max: Option<(Fp, bool)> },
    Parallel {selectors:Vec<Arc<SelectorSpec>>,ordered:bool},
    /// [STUB GroupSelector] Ordered authored queries; duplicates are removed
    /// only when requested, and the group limit applies after the children.
    Group { selectors: Vec<Arc<SelectorSpec>>, distinct: bool },
    /// GroupSelector: selectable stops after the first nonempty child.
    GroupSelect { selectors: Vec<Arc<SelectorSpec>>, distinct: bool },
    /// [STUB AdvancedSelectorWithValidatorFilter] Validator predicates are
    /// hard conditions, before normal priority and maximum target count.
    Validators { filters: Vec<(crate::enemy_aura_runtime::Validator, bool)> },
    /// [STUB AdvancedSelector] TargetOptions' profession gate composes with
    /// any existing subclass filter instead of replacing its ID/flag rule.
    WithProfession { mask: u32, base: Option<Box<PostClass>> },
    /// AdvancedSelectorWithEnemyOptions.OnPostFilter, hosted
    /// options only: level mask, motion mask, apply way and the abnormal
    /// immunity test `(!GetAbnormalImmune(flag)) != invert`.
    EnemyOptions { level_mask: i64, motion_mask: i64, allow_none_apply_way: bool, apply_way: i64, immune: Option<(i32, bool)> },
}
fn damage_order(pc:Option<&PostClass>)->Option<(&str,usize,bool)> {
    match pc? {PostClass::CausedDamage{key,max,character_only}=>Some((key,*max,*character_only)),PostClass::WithProfession{base,..}|PostClass::TargetRules{base,..}=>damage_order(base.as_deref()),_=>None}
}
fn without_damage_order(pc:Option<PostClass>)->Option<PostClass> {
    match pc {Some(PostClass::CausedDamage{..})=>None,Some(PostClass::WithProfession{mask,base})=>Some(PostClass::WithProfession{mask,base:without_damage_order(base.map(|v|*v)).map(Box::new)}),Some(PostClass::TargetRules{rules,base})=>Some(PostClass::TargetRules{rules,base:without_damage_order(base.map(|v|*v)).map(Box::new)}),other=>other}
}
impl<S:Sink> Battle<S> {
    /// [STUB ConstBoxRange] Both tile and entity queries consume the same
    /// authored cells and actual placed/body facing, including vertical turns.
    pub(crate) fn fixed_grid_contains_cell(&self, owner:Uid, grid:&[(i32,i32)], cell:crate::data::Cell)->bool {
        let (origin,direction)=if let Some(op)=self.world.op[owner as usize].as_ref(){(op.tile,op.range_dir)}
            else if self.world.enemy[owner as usize].is_some(){
                use crate::{facing::Direction as N,snapshot::Direction as D};
                let direction=match self.world.native_facing[owner as usize].body_direction {N::Up=>D::Up,N::Right=>D::Right,N::Down=>D::Down,N::Left=>D::Left};
                (crate::world::World::cell_of(self.world.pos[owner as usize]),direction)
            }else{return false};
        grid.iter().any(|&(row,col)|{let (dr,dc)=crate::systems::deploy::rotate(row,col,direction);cell.row==origin.row+dr&&cell.col==origin.col+dc})
    }
    fn selector_caused_damage(&self,owner:Uid,centre:Uid,selector:&SelectorSpec,exclude:&[Uid])->Result<Vec<Uid>,String> {
        let (key,max,characters)=damage_order(selector.post_class.as_ref()).ok_or("damage order missing")?;
        let recorders=self.buffs.by_owner.get(owner as usize).into_iter().flatten().copied().filter(|&b|{
            let inst=self.buffs.insts[b as usize];!inst.finished&&inst.enabled&&self.buffs.spec_of(b).key==key
        }).collect::<Vec<_>>();
        if recorders.is_empty(){return Err(format!("damage recorder Buff {key} missing"));}
        let mut plain=selector.clone();plain.post_class=without_damage_order(plain.post_class);plain.class="AdvancedSelector".into();plain.post=0;plain.max=128;
        let mut targets=self.find_selector_targets(owner,centre,&plain,exclude)?;
        let damage=|u:Uid|recorders.iter().map(|&b|self.recorded_damage(b,u)).fold(Fp::ZERO,|a,b|a+b);
        targets.retain(|&u|(!characters||self.world.unit_meta[u as usize].actual_character)&&damage(u)>Fp::ZERO);
        // [STUB AdvancedSelectorSortWithCausedDamage] "对自身造成最多伤害的
        // 单位". Sum actual settled damage across this owner's live recorder
        // instances; ties use UID because the description leaves them open.
        targets.sort_by_key(|&u|(std::cmp::Reverse(damage(u)),u));targets.truncate(max);Ok(targets)
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Secondary {
    pub kind: i64,
    pub tag: String,
    pub buff: String,
    pub without: bool,
    pub source: bool,
    pub pairs: Vec<(String,String)>,
}
fn reference(v: Option<&serde_json::Value>) -> Option<(String,String)> {
    let s=v?.get("$ref")?.as_str()?; let (p,c)=s.rsplit_once('#')?;
    Some((p.to_string(),c.to_string()))
}
fn strings(c:&Comp,k:&str)->Vec<String> {c.opts.get(k).and_then(|v|v.as_array()).into_iter().flatten().filter_map(|v|v.as_str().map(str::to_string)).collect()}

/// RangeSelector / AdvancedSelector.SetData and derived options.
pub fn compile_selector(p:&EnemyPrefab, ability:&Comp, bb:&dyn Fn(&str)->Option<f64>)->Result<SelectorSpec,String> {
    let (path,class)=reference(ability.opts.get("_selector")).ok_or("ability _selector reference missing")?;
    let s=p.at(&path).find(|c|c.class==class).ok_or_else(||format!("selector {path}#{class} missing"))?;
    // [STUB SelectorTrigger] Fixed aura dependencies retain their serialized selector fields.
    let enriched=crate::enemy_target_range_selector_hosts::normalize(&crate::enemy_aura_runtime::enriched(s))?;let s=&enriched;
    // [STUB TargetOptions] CAMOUFLAGE (native flag17) is a supported
    // selective target-free exemption; all other exclusions remain active.
    let selective=if s.opt_i64("_ignoreTargetFree")!=0&&s.opt_i64("_onlyIgnoreSomeOfTargetFreeCase")!=0&&s.opt_i64("_abnormalFlag")==9 {crate::buff::ABN_INVISIBLE}else{0};
    let normalized=if selective!=0 {
        let mut n=s.clone();n.opts.insert("_ignoreTargetFree".into(),0.into());n.opts.insert("_onlyIgnoreSomeOfTargetFreeCase".into(),0.into());Some(n)
    }else if s.opt_i64("_ignoreTargetFree")!=0 && s.opt_i64("_onlyIgnoreSomeOfTargetFreeCase")!=0 && s.opt_i64("_abnormalFlag")==17 {
        let mut n=s.clone();n.opts.insert("_ignoreTargetFree".into(),0.into());n.opts.insert("_onlyIgnoreSomeOfTargetFreeCase".into(),0.into());n.opts.insert("_forceIgnoreCamouflage".into(),1.into());Some(n)
    }else{None};let s=normalized.as_ref().unwrap_or(s);
    if class=="GroupSelector" {
        for key in ["_overrideSelector"] {
            if s.opts.get(key).is_some_and(|v| !v.is_null() && v.as_i64()!=Some(0)) {return Err(format!("GroupSelector {key} requires its explicit branch"));}
        }
        let mut children=Vec::new();
        for child in s.opts.get("_rangeSelectorsList").and_then(|v|v.as_array()).ok_or("GroupSelector children missing")? {
            if child["$ref"].as_str().is_some_and(|v|v.ends_with("#GroupSelector")){return Err("nested GroupSelector requires cycle validation".into());}
            let mut holder=ability.clone();holder.opts.insert("_selector".into(),child.clone());
            children.push(Arc::new(compile_selector(p,&holder,bb)?));
        }
        let mut out=children.first().ok_or("GroupSelector empty")?.as_ref().clone();
        let max=if s.opt_i64("_limitTargetNum")!=0 {bb(s.opt_str("_maxNumBlackboardKey")).unwrap_or(s.opt_i64("_maxNum")as f64)}else{usize::MAX as f64};
        if !max.is_finite()||max<0. {return Err("GroupSelector invalid target limit".into());}
        out.class=class;out.max=max as usize;out.range=CRange::Global;out.fixed_grid=None;
        let distinct=s.opt_i64("_distinctTargets")!=0;
        out.post_class=Some(if s.opt_i64("_selectable")!=0 {PostClass::GroupSelect{selectors:children,distinct}}else{PostClass::Group{selectors:children,distinct}});
        return Ok(out);
    }
    if class=="BlockedSelector" {
        return crate::enemy_attack_context_hosts::blocked_selector(s);
    }
    if class=="EmptyRangeSelector" {
        // [STUB EmptyRangeSelector] This authored selector intentionally has
        // no entity targets. Owner-only cast payloads do not use that pool.
        return Ok(SelectorSpec{fixed_grid:None,class,range:CRange::Global,range_path:path,
            self_only:false,host_only:false,tile_only:false,side:0,motion:0,category:0,
            ignore_target_free:false,force_ignore_camouflage:false,target_free_exempt:0,ignore_ally_target_free:false,
            ignore_heal_free:false,ignore_motion:false,exclude_owner:false,filter:TagBuffFilter::default(),
            post:0,max:0,secondary:None,height:None,block_cnt_limit:None,post_class:None});
    }
    if class=="ParallelGroupSelector" {
        for key in ["_sortByTauntAtLast","_excludedIdAtLast","_passOnlyIfSatisfyAll"]{if s.opt_i64(key)!=0{return Err(format!("ParallelGroupSelector {key} requires its explicit branch"));}}
        let mut selectors=Vec::new();
        for child in s.opts.get("_selectorGroup").and_then(|v|v.as_array()).ok_or("parallel selector children missing")?{
            if child["$ref"].as_str().is_some_and(|v|v.ends_with("#ParallelGroupSelector")){return Err("nested parallel selector cycle/producer not supported".into());}
            let mut holder=ability.clone();holder.opts.insert("_selector".into(),child.clone());
            let mut selected=compile_selector(p,&holder,bb)?;
            // [STUB ParallelGroupSelector] Collect the full child pools;
            // the parent's authored max applies after their union/filter.
            if s.opt_i64("_onlyResizeWhenFilter")!=0 {selected.max=usize::MAX;}
            selectors.push(Arc::new(selected));
        }
        let mut out=selectors.first().ok_or("parallel selector empty")?.as_ref().clone();
        out.class=class;out.range=CRange::Global;out.fixed_grid=None;out.filter=TagBuffFilter::default();out.secondary=None;
        out.max=if s.opt_i64("_limitTargetNum")!=0 {let n=bb(s.opt_str("_maxNumBlackboardKey")).unwrap_or(s.opt_i64("_maxNum")as f64);if n<0.||!n.is_finite(){return Err("parallel selector invalid max".into());}n as usize}else{128};
        out.ignore_target_free=s.opt_i64("_ignoreTargetFree")!=0;out.post=s.opt_i64("_postFilter");
        out.post_class=Some(PostClass::Parallel {selectors,ordered:s.opt_i64("_sortAsSelectorOrder")!=0});return Ok(out);
    }
    let self_only=matches!(class.as_str(),"SelfSelector"|"SelfSelectorInCertainCondition");
    let tile_only=matches!(class.as_str(),"TileSelector"|"TargetOffsetTileSelector"|"MostCharacterSurroundTileSelector");
    let host_only=class=="EnemyHostSelector";
    if !matches!(class.as_str(),"BuffKeyInGlobalRangeOrAdvancedSelector"|"AdvancedSelectorWithBuildableType"|"AdvancedSelectorWithTrapSheltr"|"RandomSelector"|"AdvancedSelectorWithBuffStackcount"|"AdvancedSelectorWithNoVisionBehind"|"AdvancedSelectorWithExCludeWhenSucceeded"|"BlockedOrAdvancedSelector"|"EnemyBlockerOrAdvancedSelector"|"AdvancedSelector"|"AdvancedSelectorWithValidatorFilter"|"AdvancedSelectorSortWithCausedDamage"|"AdvancedSelectorWithTagAndBuffKey"|"AdvancedSelectorWithTagAndBuffKeyIgnoredHitRange"|"AdvancedSelectorWithTagAndBuffWithinHpRatio"|"SecondaryFilterAdvancedSelector"|"SecondaryFilterExAdvancedSelector"|"AdvancedSelectorWithTileHeightType"|"AdvancedSelectorWithAbnormalFlag"|"AdvancedSelectorWithEnemyOptions"|"AdvancedSelectorWithID"|"SelfSelector"|"SelfSelectorInCertainCondition"|"TileSelector"|"TargetOffsetTileSelector"|"MostCharacterSurroundTileSelector"|"EnemyHostSelector") {return Err(format!("selector {class} not translated"));}
    // A7: the count limit is read in DoFindTargets  on the
    // BlockedOrAdvancedSelector only; `_allowZeroBlockCntLimit` alone has no
    // effect there.
    let block_cnt_limit=(class=="BlockedOrAdvancedSelector" && s.opt_i64("_limitedMaxTargetNumToBlockedCnt")!=0).then(||s.opt_i64("_allowZeroBlockCntLimit")!=0);
    // These gates require host state that the narrow selector does not claim.
    for k in ["_onlyIgnoreSomeOfTargetFreeCase","_excludeSomeAbnormalFlags","_checkUnitType","_abilityInputTargetAsSortSource","_ignoreHitRange"] {
        if s.opt_i64(k)!=0 {return Err(format!("{class} {k} requires source-specific host"));}
    }
    //  L61-79: `_excludeEnemyInRootTileAtFirst` (+0x138) is a string
    // (ctor initialises it empty). String.IsNullOrEmpty is the
    // opening test; a non-empty id removes every candidate whose tile holds
    // an enemy with that Entity.id. M1 has no Tile.GetEnemies list and no
    // verified Entity.get_id, so the non-empty branch refuses instead of
    // silently passing 假设：.
    {
        match s.opts.get("_excludeEnemyInRootTileAtFirst") {
            None | Some(serde_json::Value::Null) => {}
            Some(serde_json::Value::String(v)) if v.is_empty() => {}
            Some(serde_json::Value::String(v)) => return Err(format!("SecondaryFilterAdvancedSelector _excludeEnemyInRootTileAtFirst {v:?}: root-tile exclusion Host not installed")),
            Some(v) => return Err(format!("SecondaryFilterAdvancedSelector _excludeEnemyInRootTileAtFirst {v}: not a string (root-tile exclusion)")),
        }
    }
    // [STUB AdvancedSelectorWithTagAndBuffKeyIgnoredHitRange] The text
    // promises nearby debris. Assume nearest-first for its unspecified tie
    // order; the authored collider and required Buff key still gate targets.
    let ignored_hit_range=class=="AdvancedSelectorWithTagAndBuffKeyIgnoredHitRange";
    // [STUB AdvancedSelectorWithBuffStackcount] The warning text does not
    // prescribe priority among marked targets; assume nearest for post77.
    // [STUB AdvancedSelectorWithBuildableType] Text: farthest high tile
    // unit. Native post25 is descending distance after the root-tile filter.
    let post=if class=="AdvancedSelectorWithBuildableType"&&s.opt_i64("_postFilter")==25{10}else if class=="AdvancedSelectorWithBuffStackcount"&&s.opt_i64("_postFilter")==77{11}else if ignored_hit_range&&s.opt_i64("_postFilter")==25{4}else{s.opt_i64("_postFilter")};
    if ![0,2,3,4,9,10,11,14,15,16,17,18,19,20,24,34,35,42,45,46,48,54,65].contains(&post) {return Err(format!("selector post filter {post} not translated"));}
    // Self/Tile/Host selectors retain their existing non-range branches.
    // Only a range consumer reads a co-located ConstBoxRange (A-9810).
    let fixed_grid=if self_only||tile_only||host_only {None} else if let Some(r)=p.at(&path).find(|c|c.class=="ConstBoxRange") {
        if r.opt_i64("_extendable")!=0||r.opt_i64("_useBlackboardRangeId")!=0{return Err("ConstBoxRange dynamic options not supported".into());}
        let id=r.opt_str("_rangeId");
        Some(Arc::new(fixed_grid(id).ok_or_else(||format!("ConstBoxRange {id}: source grid not extracted"))?.clone()))
    }else if let Some(r)=p.at(&path).find(|c|c.class=="GridPositionRange") {
        // A7: GridPositionRange.CheckTargetIn: the target's
        // gridPosition equals owner.gridPosition + an authored offset, with
        // no facing rotation. The fixed grid rotates with facing, so only
        // offset sets invariant under a quarter turn are hosted here (all
        // current assets: the owner tile, the 4- and 8-neighbourhoods).
        // The compact prefab drops _gridPositions; data/grid_position_ranges.json
        // (scripts/m1_grid_position_ranges.py) keeps it per component path.
        let _ = r;
        let g=grid_position_range(&path).ok_or("GridPositionRange _gridPositions not extracted")?;
        if g.extendable||g.blackboard{return Err("GridPositionRange dynamic options not supported".into());}
        let rotated:std::collections::BTreeSet<(i32,i32)>=g.cells.iter().map(|&(r,c)|(c,-r)).collect();
        if g.cells.is_empty()||rotated!=g.cells.iter().copied().collect() {return Err("GridPositionRange unrotated offset grid Host pending".into());}
        Some(Arc::new(g.cells.clone()))
    }else{None};
    let mut rules=crate::enemy_target_range_selector_hosts::rules(s);
    crate::enemy_target_range_selector_hosts::extend_rules(p,s,bb,&mut rules)?;
    let range=if self_only||tile_only||host_only||rules.range.is_some() {CRange::Global} else if fixed_grid.is_some(){CRange::OwnerRange} else if p.at(&path).any(|c|c.class=="GlobalRange") {CRange::Global} else if let Some(r)=p.circle_ranges.get(&path).or_else(||p.physics_ranges.get(&path)) {
        if r.extendable||r.bb_range_id {return Err("generic selector dynamic range options".into());}
        if let Some(radius)=r.radius {
            // [STUB CircleRange] Scalable authored colliders use the same
            // range_radius board as the ordinary aura/ability range Host.
            let radius=if r.scaleble {bb("range_radius").map_or(radius,|scale|radius*scale)}else{radius};
            if !radius.is_finite() || radius<0. {return Err("selector scaled circle radius invalid".into());}
            CRange::Circle(Fp::from_data(radius))
        }
        else if let Some(radius)=crate::enemy_mode_selectors::circle_radius(&path) {
            let trigger = format!("{path}#SelectorTrigger");
            if p.circle_ranges.contains_key(&path) && !r.scaleble && p.comps.iter().any(|c| {
                c.kind == "mode" && c.opts.get("_attackTrigger")
                    .and_then(|v| v["$ref"].as_str()) == Some(trigger.as_str())
            }) {
                // UnitMode.OnInit b128c0 passes its rangeRadius to the
                // attack; CircleRange.InitCollidersIfNot 9df490 uses that
                // non-negative option instead of the serialized radius.
                rules.range = Some(crate::enemy_target_range_selector_hosts::RangeRule::ModeAttackCircle {
                    prefab_radius: radius,
                });
            }
            CRange::Circle(radius)
        }
        else if crate::range_area::box_area(&path).is_some() {CRange::Global}
        else {return Err("generic selector unsupported collider geometry".into());}
    } else if let Some(r)=p.at(&path).find(|c|c.class=="CircleRange") {
        if r.opt_i64("_extendable")!=0||r.opt_i64("_useBlackboardRangeId")!=0||r.opt_i64("_scaleble")!=0 {
            return Err("selector CircleRange dynamic options or missing scalable collider".into());
        }
        let radius=bb("range_radius").filter(|r|r.is_finite()&&*r>=0.).ok_or("selector CircleRange radius missing/invalid")?;
        CRange::Circle(Fp::from_data(radius))
    } else if let Some(r)=p.at(&path).find(|c|c.class=="LiteCircleRange") {
        if r.opt_i64("_extendable")!=0||r.opt_i64("_useBlackboardRangeId")!=0{return Err("LiteCircleRange dynamic range input unavailable".into());}
        // [STUB LiteCircleRange] This non-collider range reads its owner's
        // actual circle radius. It has no serialized zero-radius fallback.
        CRange::OwnerRange
    } else if p.at(&path).any(|c|c.class=="AutoLoadBoxRange") {CRange::OwnerRange} else {return Err(format!("selector {path}: range missing"));};
    let max_raw=if s.opt_i64("_limitTargetNum")!=0 {bb(s.opt_str("_maxTargetKey")).map(|v|(v as f32).floor() as i64).unwrap_or(s.opt_i64("_maxNum"))} else {128};
    if max_raw<0 {return Err("selector negative max target count native branch pending".into());}
    if class=="SecondaryFilterExAdvancedSelector" && max_raw!=2 {return Err("extended nearest/farthest selector requires two targets".into());}
    let max=max_raw as usize;
    // [STUB TargetSide.ALL] Native7 uses the existing ALL=7 side-mask
    // conversion, including neutral units; it is not an unknown side.
    if !self_only&&!host_only&&!tile_only&&![0,1,2,3,7].contains(&s.opt_i64("_targetSide")) {return Err(format!("selector target side {} native mask host pending",s.opt_i64("_targetSide")));}
    let filter=TagBuffFilter {
        tag:s.opt_str("_filterTag").into(), tags:strings(s,"_filterTagList"), tag_excluded:s.opt_i64("_tagExcluded")!=0,
        buff:s.opt_str("_buffKey").into(), buffs:strings(s,"_buffs"), buff_excluded:s.opt_i64("_buffKeyExcluded")!=0,
        buffs_or:s.opt_i64("_checkOrInsteadOfAnd")!=0, filter_buff_source:s.opt_i64("_filterBuffSource")!=0, filter_token_host:s.opt_i64("_filterTokenHost")!=0,
    };
    if class=="SecondaryFilterExAdvancedSelector" && s.opt_i64("_secondaryFilterEx")!=0 {return Err("extended secondary filter branch unsupported".into());}
    let secondary=if class=="SecondaryFilterAdvancedSelector" {
        let kind=s.opt_i64("_secondaryFilter");
        if ![0,1,2,3,4,5].contains(&kind) {return Err(format!("secondary filter {kind}"));}
        let mut pairs=Vec::new();
        //  case4 reads BuffKeyPair.ownerBuffKey/targetBuffKey
        // (0401496a/0401496b); null strings follow String.IsNullOrEmpty.
        if kind==4 {
            if let Some(raw)=s.opts.get("_buffKeyPairs").filter(|v|!v.is_null()) {
                for pair in raw.as_array().ok_or("secondary buffKeyPairs must be an array")? {
                    let key=|name:&str| -> Result<String,String> {
                        match pair.get(name) {
                            Some(serde_json::Value::Null)=>Ok(String::new()),
                            Some(serde_json::Value::String(v))=>Ok(v.clone()),
                            _=>Err(format!("secondary pair {name} must be a string or null")),
                        }
                    };
                    pairs.push((key("ownerBuffKey")?,key("targetBuffKey")?));
                }
            }
        }
        Some(Secondary{kind,tag:s.opt_str("_filterTag").into(),buff:s.opt_str("_buffKey").into(),without:s.opt_i64("_withoutThisBuff")!=0,source:s.opt_i64("_filterBuffSource")!=0,pairs})
    } else {None};
    // T06a: AdvancedSelectorWithTileHeightType._heightType (+0x110), read by
    // OnPostFilter L43-92.
    let height=if class=="AdvancedSelectorWithTileHeightType" {
        // A-6704: off by default -- the pre-block refusal text is kept.
        {}
        // `_heightType` 0 (TileData.HeightType.LOW) is the serialized default
        // and is dropped by the extractor, so an absent field means 0.
        match s.opts.get("_heightType") {
            None|Some(serde_json::Value::Null)=>Some(0),
            Some(v)=>Some(v.as_i64().ok_or_else(||format!("AdvancedSelectorWithTileHeightType _heightType {v} not an int"))?),
        }
    } else {None};
    let mut post_class=match class.as_str() {
        // [STUB BuffKeyInGlobalRangeOrAdvancedSelector] Marked units on
        // the spreading field are in global range; others use the real circle.
        "BuffKeyInGlobalRangeOrAdvancedSelector"=>Some(PostClass::GlobalBuffRange{key:s.opts.get("_buffKey").and_then(|v|v.as_str()).filter(|k|!k.is_empty()).ok_or("global range Buff key missing")?.into()}),
        "AdvancedSelectorSortWithCausedDamage"=>Some(PostClass::CausedDamage{key:s.opt_str("_damageRecorderBuffKey").to_string(),max:s.opts.get("_maxTargetNum").and_then(|v|v.as_u64()).ok_or("damage sort max target missing")? as usize,character_only:s.opt_i64("_characterOnly")!=0}),
        "AdvancedSelectorWithValidatorFilter"|"AdvancedSelectorWithExCludeWhenSucceeded"=>{
            let mut filters=Vec::new();
            for setting in s.opts.get("_validatorFilterSettings").and_then(|v|v.as_array()).ok_or("selector validator settings missing")? {
                let (path,class)=reference(setting.get("validator")).ok_or("selector validator reference missing")?;
                let raw=p.at(&path).find(|v|v.class==class).ok_or("selector validator missing")?;
                let mut validator=crate::enemy_aura_runtime::compile_validator(p,raw)?;
                if setting["ignoreTargetSide"].as_i64()==Some(1)||setting["ignoreTargetSide"]==true {validator.filter.side_any=true;}
                let matched=setting["isMatched"].as_bool().or_else(||setting["isMatched"].as_i64().map(|n|n!=0)).ok_or("selector validator isMatched missing")?;
                filters.push((validator,matched));
            }
            Some(PostClass::Validators{filters})
        },
        "SelfSelectorInCertainCondition"=>{
            for key in ["_checkBuffStackCount","_checkDistToExit"]{if s.opt_i64(key)!=0{return Err(format!("SelfSelectorInCertainCondition {key} requires its explicit operand"));}}
            let keys=strings(s,"_buffKeys");
            Some(PostClass::SelfCondition{
                max_hp_ratio:if s.opt_i64("_checkHpRatioCondition")!=0{Some(Fp::from_data(bb("max_hp_ratio").or_else(||s.opts.get("_maxRatio").and_then(|v|v.as_f64())).filter(|v|v.is_finite()).ok_or("SelfSelectorInCertainCondition max HP ratio missing")?))}else{None},
                not_buffs:if s.opt_i64("_checkNotContainBuffs")!=0{keys.clone()}else{Vec::new()},
                contain_buffs:if s.opt_i64("_checkContainBuffs")!=0{keys}else{Vec::new()},
            })
        },
        "AdvancedSelectorWithAbnormalFlag"=>Some(abnormal_flag_class(s)?),
        "AdvancedSelectorWithEnemyOptions"=>Some(enemy_options_class(s)?),
        "AdvancedSelectorWithID"=>Some(id_class(s)?),
        "AdvancedSelectorWithTagAndBuffWithinHpRatio"=>Some(PostClass::HpRatio { min: (s.opt_i64("_filterMinHp")!=0).then(||Fp::from_data(s.opt_f64("_minHpRatio"))), max: (s.opt_i64("_filerMaxHp")!=0).then(||(Fp::from_data(s.opt_f64("_maxHpRatio")),s.opt_i64("_maxHpExcludeEqual")!=0)) }),
        _=>None,
    };
    if s.opt_i64("_needProfessionMask")!=0 {
        let mask=s.opts.get("_professionMask").and_then(|v|v.as_i64()).and_then(|v|u32::try_from(v).ok())
            .ok_or("selector _professionMask missing/invalid")?;
        post_class=Some(PostClass::WithProfession {mask,base:post_class.map(Box::new)});
    }
    if rules!=Default::default() {post_class=Some(PostClass::TargetRules{rules,base:post_class.map(Box::new)});}
    // Secondary's tag/buff fields belong to its preference phase, not to the
    // hard ConditionFilter of AdvancedSelectorWithTagAndBuffKey.
    let filter=if matches!(class.as_str(),"AdvancedSelectorWithTagAndBuffKey"|"AdvancedSelectorWithTagAndBuffKeyIgnoredHitRange"|"AdvancedSelectorWithTagAndBuffWithinHpRatio") {filter} else {TagBuffFilter::default()};
    Ok(SelectorSpec{fixed_grid,class,range,range_path:path.clone(),self_only,host_only,tile_only,side:s.opt_i64("_targetSide"),motion:s.opt_i64("_targetMotion"),category:s.opt_i64("_targetCategory"),ignore_target_free:s.opt_i64("_ignoreTargetFree")!=0,force_ignore_camouflage:s.opt_i64("_forceIgnoreCamouflage")!=0,target_free_exempt:selective,ignore_ally_target_free:s.opt_i64("_ignoreAllyTargetFree")!=0,ignore_heal_free:s.opt_i64("_ignoreHealFree")!=0,ignore_motion:s.opt_i64("_ignoreMotionMode")!=0,exclude_owner:s.opt_i64("_excludeOwner")!=0,filter,post,max,secondary,height,block_cnt_limit,post_class})
}

/// AdvancedSelectorWithAbnormalFlag fields (OnPostFilter ).
fn id_class(s:&Comp)->Result<PostClass,String> {
    let id=s.opts.get("_filterID").and_then(|v|v.as_str())
        .ok_or("AdvancedSelectorWithID _filterID must be a string")?.to_string();
    // The original Rush selector serializes _filterID and omits the false
    // exclusion flag. Preserve that field default; reject malformed values.
    let excluded=match s.opts.get("_filterIDExcluded") {
        None=>false,
        Some(serde_json::Value::Bool(v))=>*v,
        Some(v) if v.as_i64()==Some(0)=>false,
        Some(v) if v.as_i64()==Some(1)=>true,
        _=>return Err("AdvancedSelectorWithID _filterIDExcluded must be a bool".into()),
    };
    Ok(PostClass::Id{id,excluded})
}

fn abnormal_flag_class(s:&Comp)->Result<PostClass,String> {
    let flags=match s.opts.get("_abnormalFlags") {
        None|Some(serde_json::Value::Null)=>Vec::new(),
        Some(v)=>v.as_array().ok_or_else(||format!("AdvancedSelectorWithAbnormalFlag _abnormalFlags {v} not a list"))?.iter()
            .map(|f|f.as_i64().map(|x|x as i32).ok_or_else(||format!("AdvancedSelectorWithAbnormalFlag _abnormalFlags entry {f}")))
            .collect::<Result<Vec<_>,_>>()?,
    };
    Ok(PostClass::AbnormalFlag{flags,excluded:s.opt_i64("_abnormalFlagExcluded")!=0,immune:s.opt_i64("_filterAbnormalImmune")!=0})
}

/// AdvancedSelectorWithEnemyOptions fields. SetData reads the
/// blackboard into `m_enemyKey` / `m_filterMassLevel`, used only by the
/// enemy-key and mass-level filters; those and every other option of
/// OnPostFilter not hosted here refuse at compile (each is off
/// unless its enabling flag is set).
fn enemy_options_class(s:&Comp)->Result<PostClass,String> {
    for k in ["_filterByEnemiesKey","_filterByEnemiesMode","_filterByEnemiesTag","_excludeDisappeared","_excludeInCombat","_filterBuff","_checkReachableToOwner","_checkOwnerCanBlockEnemy","_filterUnbalance","_filterEnemyMassLevel"] {
        if s.opt_i64(k)!=0 {return Err(format!("AdvancedSelectorWithEnemyOptions {k} not hosted"));}
    }
    // L213-222: the immunity test is XORed with byte +0x154
    // (`_filterNotInUnbalance`, sic).
    let immune=(s.opt_i64("_filterAbnormalImmune")!=0).then(||(s.opt_i64("_abnormalFlagImmune") as i32,s.opt_i64("_filterNotInUnbalance")!=0));
    Ok(PostClass::EnemyOptions{level_mask:s.opt_i64("_enemyLevelMask"),motion_mask:s.opt_i64("_motionMask"),allow_none_apply_way:s.opt_i64("_allowNoneApplyWay")!=0,apply_way:s.opt_i64("_applyWay"),immune})
}

impl<S:Sink> Battle<S> {
    pub(crate) fn attached_selector(&self,owner:Uid,name:&str)->Option<Option<Arc<SelectorSpec>>> {
        let t=self.comp_tpl(owner)?;
        (0..self.comp_n(t)).find_map(|i| {
            let a=self.comp_ability(t,i);
            let active=self.comp_active(owner,t,i);
            (active && a.alias==name).then(||a.selector.clone())
        })
    }
    fn selector_has_buff(&self,e:Uid,key:&str,source:Option<Uid>)->bool {
        // Entity.ContainsBuff / FromCertainSource both require isEnabled.
        self.buffs.contains_enabled(e,key,source)
    }
    fn selector_token_host_equal(&self,e:Uid,owner:Uid)->bool {
        // A-6302: AdvancedSelectorWithTagAndBuffKey._CheckBuff
        // L57-112 casts both sides to Character and compares
        // Character.get_tokenOrHostUid = Character.get_data
        //  + 0xa0 (BattleCharacterData.tokenOrHostUniqueId); a unit
        // that is not a Character is deleted by the filter.
        let (a,b)=(&self.world.unit_meta[e as usize],&self.world.unit_meta[owner as usize]);
        a.actual_character&&b.actual_character
            && self.unit_token_or_host(e)==self.unit_token_or_host(owner)
    }
    /// Original virtual hatred producers, separate from C1 attack heuristics.
    pub(crate) fn native_hatred(&self,e:Uid)->Fp {
        let u=e as usize;
        if self.world.enemy[u].is_some() {
            Fp::from_f32(self.world.attrs[u].get(crate::attributes::Attr::TauntLevel).floor_int() as f32 * 100_000_000.0)
                +Fp::from_f32(-self.remaining_distance(e).as_f32()).clamp(Fp::from_int(-100_000_000),Fp::from_int(100_000_000))
        } else {
            // 假设： The read native Character.UpdateHatred formula
            // uses an unresolved static integer baseline. It is common to all
            // ordinary Characters; the source time/gap constants are exact.
            self.world.unit_meta[u].created_time.mul(Fp::from_int(1000)).clamp(Fp::ZERO,Fp::from_int(300_000_000))
                +Fp::from_int(self.world.attrs[u].get(crate::attributes::Attr::TauntLevel).floor_int()).mul(Fp::from_int(300_000_000))
        }
    }
    // 假设： Finite post-filter weight formulas follow the source enum; per-method audit remains open.
    pub(crate) fn selector_weight(&self,e:Uid,source:Uid,post:i64)->Fp {
        let u=e as usize;
        // DistToSourceAsc ARM uses both float return registers,
        // fsub/fmul/fadd then FP(float), not FP distance/sqrt.
        let (a,b)=(self.world.pos[u],self.world.pos[source as usize]);
        let dx=a.0.as_f32()-b.0.as_f32();let dy=a.1.as_f32()-b.1.as_f32();
        let d=Fp::from_f32(dx*dx+dy*dy);
        match post {
            0|35=>self.world.unit_meta[u].created_time,
            34=>-self.world.unit_meta[u].created_time,
            4|9|48|54=>-self.native_hatred(e),46=>self.native_hatred(e),
            // FilterUtil._Filter_HpRatioNotFullAsc: weight
            // Entity.get_hpRatio (validity below FP 1 applied by the caller).
            2|3=>self.world.hp[u].div(self.world.stats[u].max_hp),
            // [STUB Heal RangeHeal] The text permits full-health ammunition
            // recipients. Assume injured recipients have priority, ties by UID.
            65=>self.world.hp[u].div(self.world.stats[u].max_hp),
            10=>-d,11=>d,
            // [STUB selector post24] Written area damage affects every eligible target; assume no priority between them.
            24=>Fp::ZERO,
            15=>-self.world.hp[u],16=>self.world.hp[u],
            17=>-self.world.stats[u].atk,18=>self.world.stats[u].atk,
            19=>-self.world.stats[u].max_hp,20=>self.world.stats[u].max_hp,
            // [STUB selector post42] The device text does not specify an
            // order among eligible operators: prefer the fullest SP bar.
            42=>self.world.op[u].as_ref().and_then(|o|o.skill).map(|s|-s.sp.div(self.ops[s.def as usize].skill.as_ref().map(|d|d.sp_cost).unwrap_or(Fp::ONE).max(Fp::ONE))).unwrap_or(Fp::ZERO),
            45=>-(self.world.hp[u].div(self.world.stats[u].max_hp)),
            _=>unreachable!("post filter validated at compile"),
        }
    }
    /// PC rule-spec FilterUtil: HpRatioAsc a28b00, DefAsc a243c0,
    /// TileHeightDes a2ad80. Prior weight is compared BEFORE the ordinary
    /// weight and is never quantized by WeightedTarget.CompareTo.
    pub(crate) fn selector_weighted_target(&self,e:Uid,source:Uid,post:i64)->Result<crate::selector_source::WeightedTarget,String> {
        let prior_weight=match post {
            9=>self.world.stats[e as usize].def,
            48=>-Fp::from_f32(self.selector_tile_height(e)?),
            _=>Fp::ZERO,
        };
        Ok(crate::selector_source::WeightedTarget{target:e,prior_weight,weight:self.selector_weight(e,source,post)})
    }
    /// Tile.get_height 8fc2c0 consumes the live native base/dynamic/overlap
    /// state. It is independent of mutable Tile.Options.heightType.
    fn selector_tile_height(&self,e:Uid)->Result<f32,String> {
        let u=e as usize;
        let cell=if self.world.enemy[u].is_some(){self.world.motion[u].current_tile}
            else {self.world.op[u].as_ref().map(|op|op.tile)}
            .ok_or_else(||format!("TILE_HEIGHT_DES target {e}: root tile missing"))?;
        self.level.tile(cell).and_then(|tile|tile.native_options.as_ref())
            .ok_or("TILE_HEIGHT_DES physical Tile state missing")?.physical_height.get()
    }
    /// `Entity.get_rootTile` (vslot +0x480 = slot 52) as a Tile height:
    /// an Enemy's cached motion tile, else a Character's placed tile; a
    /// subclass M1 does not place a root tile for is None (the native
    /// null-tile candidate is removed).
    fn selector_root_height(&self,e:Uid)->Option<i64> {
        let u=e as usize;
        let cell=if self.world.enemy.get(u).is_some_and(|x|x.is_some()) {self.world.motion.get(u).and_then(|m|m.current_tile)}
            else if let Some(op)=self.world.op.get(u).and_then(|o|o.as_ref()) {Some(op.tile)}
            else {None};
        self.level.tile(cell?).map(|t|t.height_type)
    }
    /// Review round 3: a subclass OnPostFilter (`PostClass`). The native
    /// loops remove by descending index, so a per-candidate retain keeps the
    /// same survivors in the same order.
    fn selector_post_class(&self,owner:Uid,out:&mut Vec<Uid>,pc:&PostClass)->Result<(),String> {
        if let PostClass::TargetRules{rules,base}=pc {
            if let Some(base)=base {self.selector_post_class(owner,out,base)?;}
            if let Some((shelter,exposed,line,offsets))=&rules.shelter {out.retain(|&u|self.payload_shelter_target(owner,u,shelter,exposed,*line,*offsets));}
            if let Some(buildable)=rules.buildable {
                out.retain(|&u|{
                    let cell=if let Some(op)=&self.world.op[u as usize]{Some(op.tile)}else if self.world.enemy[u as usize].is_some(){self.world.motion[u as usize].current_tile}else{None};
                    !self.world.disappeared[u as usize] && cell.and_then(|c|self.level.tile(c)).is_some_and(|t|t.buildable==buildable)
                });
            }
            if rules.no_vision_behind {out.retain(|&u|!self.target_has_vision_behind(u));}
            if let Some(stack)=&rules.stack {self.target_stack_filter(owner,stack,out);}
            return Ok(());
        }
        if let PostClass::WithProfession {mask,base}=pc {
            if let Some(base)=base {self.selector_post_class(owner,out,base)?;}
            let mut keep=Vec::with_capacity(out.len());
            for &unit in out.iter() {
                let accepted=if let Some(operator)=&self.world.op[unit as usize] {
                    let template=self.ops.get(operator.template as usize).ok_or("selector profession operator template missing")?;
                    let bit=crate::nodes::source_profession_bit(&template.profession)
                        .ok_or_else(||format!("selector unknown Character profession {}",template.profession))?;
                    bit & !*mask == 0
                } else if self.world.unit_meta[unit as usize].actual_character {
                    return Err(format!("selector Character {unit} profession requires its real OperatorComp"));
                } else {
                    // Native profession checking applies to Characters. An
                    // Enemy/other Entity has no Character profession operand.
                    true
                };
                keep.push(accepted);
            }
            let mut index=0;out.retain(|_|{index+=1;keep[index-1]});
            return Ok(());
        }
        let mut keep=Vec::with_capacity(out.len());
        for &e in out.iter() {
            let ok=match pc {
                PostClass::WithProfession {..}|PostClass::TargetRules{..}=>unreachable!("selector wrapper handled above"),
                PostClass::Parallel {..}|PostClass::Group {..}|PostClass::GroupSelect{..}=>return Err("group selector must use its ordinary group producer".into()),
                PostClass::Validators{filters}=>filters.iter().all(|(validator,matched)|self.aura_validator_matches(owner,e,validator)==*matched),
                PostClass::SelfCondition{max_hp_ratio,not_buffs,contain_buffs}=>{
                    let u=e as usize;
                    max_hp_ratio.is_none_or(|ratio|self.world.stats[u].max_hp>Fp::ZERO&&self.world.hp[u]<=self.world.stats[u].max_hp.mul(ratio))
                        &&not_buffs.iter().all(|key|!self.selector_has_buff(e,key,None))
                        &&contain_buffs.iter().all(|key|self.selector_has_buff(e,key,None))
                },
                PostClass::GlobalBuffRange{..}|PostClass::CausedDamage{..}=>true,
                PostClass::Id{id,excluded}=>(self.world.unit_meta[e as usize].id==*id)!=*excluded,
                PostClass::HpRatio {min,max}=> {let hp=self.world.hp[e as usize];let full=self.world.stats[e as usize].max_hp; full>Fp::ZERO && min.is_none_or(|v|hp>=full.mul(v)) && max.is_none_or(|(v,exclusive)|if exclusive{hp<full.mul(v)}else{hp<=full.mul(v)})},
                // : empty `_abnormalFlags` -> nothing removed; any
                // listed flag set (Attributes.GetAbnormalFlag, or
                // GetAbnormalImmune with `_filterAbnormalImmune`) -> removed
                // when `_abnormalFlagExcluded`; none set -> removed when not.
                PostClass::AbnormalFlag{flags,excluded,immune}=>{
                    if flags.is_empty() {true} else {
                        let mut any=false;
                        for &f in flags {
                            if if *immune {self.native_buff_immune(e,f)?} else {self.native_buff_any_flag(e,&[f])?} {any=true;break;}
                        }
                        any!=*excluded
                    }
                }
                // : a non-Enemy candidate is removed; then the
                // hosted options in the native order, ANDed.
                PostClass::EnemyOptions{level_mask,motion_mask,allow_none_apply_way,apply_way,immune}=>{
                    match self.world.enemy[e as usize] {
                        None=>false,
                        Some(en)=>{
                            self.enemy_selector_options(e,*level_mask,*motion_mask,*allow_none_apply_way,*apply_way)&&match immune {
                                None=>true,
                                Some((f,inv))=>(!self.native_buff_immune(e,*f)?)!=*inv,
                            }
                        }
                    }
                }
            };
            keep.push(ok);
        }
        let mut i=0;
        out.retain(|_|{i+=1;keep[i-1]});
        Ok(())
    }
    /// [STUB AdvancedEnemyValidator] Shared with aura target validation;
    /// real enemy rank, live motion and apply-way are hard filters.
    pub(crate) fn enemy_selector_options(&self,e:Uid,levels:i64,motion:i64,allow_none:bool,way:i64)->bool{
        let Some(en)=self.world.enemy[e as usize]else{return false;};
        let t=&self.level.enemies[en.template as usize];let actual=t.apply_way as i64;
        (1i64<<(t.level_type&31))&levels!=0&&(1i64<<(self.changeable_motion_mode(e)&31))&motion!=0
            &&((allow_none&&actual==0)||way&actual!=0)
    }
    fn selector_in_range(&self,e:Uid,centre:Uid,s:&SelectorSpec)->Result<bool,String> {
        if let Some(range)=crate::enemy_target_range_selector_hosts::target_rules(s.post_class.as_ref()).and_then(|r|r.range.as_ref()) {
            return self.target_range_contains(centre,e,range);
        }
        // [STUB PhysicsRange] The exact authored boxes override the abstract
        // range, as fixed grids do below. Reuse the ordinary collider host.
        if let Some(area)=crate::range_area::box_area(&s.range_path) {
            let pos=self.world.pos[centre as usize];let target=self.world.pos[e as usize];
            let rotation=crate::range_area::Area::body_rotation_deg(self.world.native_facing[centre as usize].body_direction);
            return area.contains((pos.0.to_f64(),pos.1.to_f64()),rotation,(target.0.to_f64(),target.1.to_f64()))
                .map_err(|e| e.to_string());
        }
        if let Some(grid)=&s.fixed_grid {
            let cell=crate::world::World::cell_of(self.world.pos[e as usize]);
            return Ok(self.fixed_grid_contains_cell(centre,grid,cell));
        }
        Ok(match s.range {
            CRange::Global=>true,
            CRange::Circle(r)=>{let (a,b)=(self.world.pos[e as usize],self.world.pos[centre as usize]); let dx=a.0-b.0;let dy=a.1-b.1;dx.mul(dx)+dy.mul(dy)<=r.mul(r)},
            CRange::OwnerRange=>if let Some(enemy)=self.world.enemy[centre as usize] {
                let (a,b)=(self.world.pos[e as usize],self.world.pos[centre as usize]);let dx=a.0-b.0;let dy=a.1-b.1;
                dx.mul(dx)+dy.mul(dy)<=enemy.range_radius.mul(enemy.range_radius)
            }else if self.world.enemy[e as usize].is_some() {
                // AutoLoadBoxRange checks the enemy Collider2D against the
                // owner's range cells. Use the same geometry as attack search
                // when the ability validates the candidate before casting.
                self.op_ordinary_range_contains(centre,e)
            }else{self.world.op[centre as usize].as_ref().is_some_and(|o| {
                let cell=self.world.op[e as usize].as_ref().map(|o|o.tile).unwrap_or_else(||crate::world::World::cell_of(self.world.pos[e as usize]));
                let i=(cell.row*self.level.width+cell.col) as usize;o.range_bits.get(i/64).is_some_and(|w|w&(1u64<<(i%64))!=0)
            })},
            // Only an AuraAbility same-object contact box builds this variant;
            // no selector spec does, so a selector target is not in it.
            CRange::Box { .. }=>{debug_assert!(false,"aura contact box reached a selector range");false},
        })
    }
    // [STUB ParallelGroupSelector] Authored order gives marked allies
    // priority over the following hostile pool; duplicate UIDs cannot fill
    // more than one target slot. Sorting without that option uses the same
    // native weight comparer as an ordinary AdvancedSelector.
    fn finish_parallel_targets(&self,owner:Uid,s:&SelectorSpec,ordered:bool,mut targets:Vec<Uid>)->Result<Vec<Uid>,String>{
        targets.retain(|&u|s.ignore_target_free||self.world.side[u as usize]==self.world.side[owner as usize]||self.world.abnormal[u as usize]&(crate::buff::ABN_TARGET_FREE_SET&!s.target_free_exempt)==0);
        if !ordered {
            let gap=crate::selector_source::weight_gap(s.post);
            let mut weights=targets.iter().map(|&e|self.selector_weighted_target(e,owner,s.post)).collect::<Result<Vec<_>,_>>()?;
            weights.sort_by(|a,b|crate::selector_source::weighted_compare(a,b,gap,1_000_000));
            targets=weights.into_iter().map(|w|w.target).collect();
        }
        let mut seen=std::collections::BTreeSet::new();targets.retain(|u|seen.insert(*u));targets.truncate(s.max);Ok(targets)
    }
    /// [STUB FilterUtil._Filter_Random] Each eligible candidate
    /// gets one weight from the battle's seeded RNG, before the ordinary
    /// comparer and maxNum limit. Read-only readiness must not invent a
    /// deterministic replacement for a random post filter.
    pub(crate) fn find_selector_targets_rng(&mut self,owner:Uid,centre:Uid,s:&SelectorSpec,exclude:&[Uid])->Result<Vec<Uid>,String> {
        if let Some(allow_zero)=s.block_cnt_limit {
            // BattleUtil.LimitMaxNumToBlockCnt: min(maxNum, blockCnt), blockCnt at least 1 unless allowZero.
            let mut capped=s.clone();capped.block_cnt_limit=None;
            let n=self.world.attrs[owner as usize].get(crate::attributes::Attr::BlockCnt).floor_int();
            capped.max=capped.max.min((if allow_zero{n}else{n.max(1)}).max(0) as usize);
            return self.find_selector_targets_rng(owner,centre,&capped,exclude);
        }
        if let Some(PostClass::GroupSelect{selectors,distinct})=&s.post_class {
            for child in selectors {let mut targets=self.find_selector_targets_rng(owner,centre,child,exclude)?;
                if !targets.is_empty(){if *distinct{let mut seen=std::collections::BTreeSet::new();targets.retain(|u|seen.insert(*u));}targets.truncate(s.max);return Ok(targets);}}
            return Ok(Vec::new());
        }
        if s.class=="AdvancedSelectorWithExCludeWhenSucceeded" {
            let key=(owner,s.range_path.clone());let mut skipped=exclude.to_vec();
            skipped.extend(self.enemy_casting_held.selector_succeeded.get(&key).into_iter().flatten().copied());
            let mut plain=s.clone();plain.class="AdvancedSelectorWithValidatorFilter".into();
            let targets=self.find_selector_targets_rng(owner,centre,&plain,&skipped)?;
            if !targets.is_empty(){return Ok(targets);}
            // The native selector clears successful targets when the remaining
            // pool is empty, then retries. Dead/invalid targets never fill slots.
            self.enemy_casting_held.selector_succeeded.remove(&key);
            return self.find_selector_targets_rng(owner,centre,&plain,exclude);
        }
        if damage_order(s.post_class.as_ref()).is_some(){return self.selector_caused_damage(owner,centre,s,exclude);}
        if let Some(PostClass::Group{selectors,distinct})=&s.post_class {
            let mut targets=Vec::new();
            for child in selectors {targets.extend(self.find_selector_targets_rng(owner,centre,child,exclude)?);}
            if *distinct {let mut seen=std::collections::BTreeSet::new();targets.retain(|u|seen.insert(*u));}
            targets.truncate(s.max);return Ok(targets);
        }
        // [STUB EnemyBlockerOrAdvancedSelector] Prefer the actual blocker;
        // all remaining targets use the authored AdvancedSelector query.
        if s.class=="EnemyBlockerOrAdvancedSelector" {
            let mut out=Vec::new();let mut skipped=exclude.to_vec();let mut plain=s.clone();plain.class="AdvancedSelector".into();
            if s.max>0 {if let Some(blocker)=self.world.blocked_by[owner as usize] {if self.selector_candidate(owner,centre,blocker,s,exclude,false)? {out.push(blocker);skipped.push(blocker);}}}
            plain.max=s.max-out.len();
            if plain.max>0 {out.extend(self.find_selector_targets_rng(owner,centre,&plain,&skipped)?);}
            return Ok(out);
        }

        if let Some(PostClass::Parallel{selectors,ordered})=&s.post_class{
            let mut targets=Vec::new();for child in selectors{let mut skipped=exclude.to_vec();skipped.extend(targets.iter().copied());targets.extend(self.find_selector_targets_rng(owner,centre,child,&skipped)?);}
            return self.finish_parallel_targets(owner,s,*ordered,targets);
        }
        if s.post!=14{return self.find_selector_targets(owner,centre,s,exclude);}
        let mut candidates=s.clone();candidates.post=0;candidates.secondary=None;candidates.max=usize::MAX;
        let accepted=self.find_selector_targets(owner,centre,&candidates,exclude)?.into_iter().collect::<std::collections::BTreeSet<_>>();
        // ALL's immutable adapter sorts by creation time. Restore the actual
        // UnitManager iteration order before assigning the random weights.
        let mut ordered=self.world.registered_units.clone();
        if s.class=="BlockedOrAdvancedSelector"{ordered.sort_by_key(|&uid|{let blocked=self.world.blocked_by[uid as usize]==Some(owner);(!blocked,if blocked{self.world.block_seq[uid as usize]}else{0})});}
        let mut weighted=Vec::new();
        for uid in ordered{
            if !accepted.contains(&uid){continue;}
            let value=self.rng.next_f64();self.rng_rolls+=1;
            weighted.push(crate::selector_source::WeightedTarget{target:uid,prior_weight:Fp::ZERO,weight:Fp::from_data(value)});
        }
        let gap=crate::selector_source::weight_gap(14);
        weighted.sort_by(|a,b|crate::selector_source::weighted_compare(a,b,gap,1_000_000));
        weighted.truncate(if s.secondary.is_some()||s.class=="SecondaryFilterExAdvancedSelector"{128}else{s.max});
        let mut out=weighted.into_iter().map(|v|v.target).collect();
        self.selector_secondary(owner,s,&mut out)?;
        self.target_rules_finish(owner,s,&mut out);
        Ok(out)
    }
    pub(crate) fn find_selector_targets(&self,owner:Uid,centre:Uid,s:&SelectorSpec,exclude:&[Uid])->Result<Vec<Uid>,String> {
        if let Some(allow_zero)=s.block_cnt_limit {
            // BattleUtil.LimitMaxNumToBlockCnt: min(maxNum, blockCnt), blockCnt at least 1 unless allowZero.
            let mut capped=s.clone();capped.block_cnt_limit=None;
            let n=self.world.attrs[owner as usize].get(crate::attributes::Attr::BlockCnt).floor_int();
            capped.max=capped.max.min((if allow_zero{n}else{n.max(1)}).max(0) as usize);
            return self.find_selector_targets(owner,centre,&capped,exclude);
        }
        self.target_range_validate(centre,s)?;
        if let Some(PostClass::GroupSelect{selectors,distinct})=&s.post_class {
            for child in selectors {let mut targets=self.find_selector_targets(owner,centre,child,exclude)?;
                if !targets.is_empty(){if *distinct{let mut seen=std::collections::BTreeSet::new();targets.retain(|u|seen.insert(*u));}targets.truncate(s.max);return Ok(targets);}}
            return Ok(Vec::new());
        }
        if s.class=="AdvancedSelectorWithExCludeWhenSucceeded" {
            let mut skipped=exclude.to_vec();
            skipped.extend(self.enemy_casting_held.selector_succeeded.get(&(owner,s.range_path.clone())).into_iter().flatten().copied());
            let mut plain=s.clone();plain.class="AdvancedSelectorWithValidatorFilter".into();
            let targets=self.find_selector_targets(owner,centre,&plain,&skipped)?;
            return if targets.is_empty(){self.find_selector_targets(owner,centre,&plain,exclude)}else{Ok(targets)};
        }
        if damage_order(s.post_class.as_ref()).is_some(){return self.selector_caused_damage(owner,centre,s,exclude);}
        if let Some(PostClass::Group{selectors,distinct})=&s.post_class {
            let mut targets=Vec::new();
            for child in selectors {targets.extend(self.find_selector_targets(owner,centre,child,exclude)?);}
            if *distinct {let mut seen=std::collections::BTreeSet::new();targets.retain(|u|seen.insert(*u));}
            targets.truncate(s.max);return Ok(targets);
        }
        // [STUB EnemyBlockerOrAdvancedSelector] Prefer the actual blocker;
        // all remaining targets use the authored AdvancedSelector query.
        if s.class=="EnemyBlockerOrAdvancedSelector" {
            let mut out=Vec::new();let mut skipped=exclude.to_vec();let mut plain=s.clone();plain.class="AdvancedSelector".into();
            if s.max>0 {if let Some(blocker)=self.world.blocked_by[owner as usize] {if self.selector_candidate(owner,centre,blocker,s,exclude,false)? {out.push(blocker);skipped.push(blocker);}}}
            plain.max=s.max-out.len();
            if plain.max>0 {out.extend(self.find_selector_targets(owner,centre,&plain,&skipped)?);}
            return Ok(out);
        }

        if s.class=="BlockedSelector" {
            if s.max==0{return Ok(Vec::new());}
            let mut out=Vec::new();
            for e in self.attack_context_blocked_targets(owner,usize::MAX,exclude){if self.env_target_hit_range(owner,e)?{out.push(e);if out.len()==s.max{break;}}}
            return Ok(out);
        }
        if s.class=="EmptyRangeSelector" {return Ok(Vec::new());}
        if let Some(PostClass::Parallel{selectors,ordered})=&s.post_class{
            let mut targets=Vec::new();for child in selectors{let mut skipped=exclude.to_vec();skipped.extend(targets.iter().copied());targets.extend(self.find_selector_targets(owner,centre,child,&skipped)?);}
            return self.finish_parallel_targets(owner,s,*ordered,targets);
        }
        if s.post==14{return Err("random selector requires the mutable Battle RNG target path".into());}
        if s.fixed_grid.is_some()&&self.world.op[centre as usize].is_none()&&self.world.enemy[centre as usize].is_none(){return Err("ConstBoxRange selector owner facing Host unavailable".into());}
        if s.range==CRange::OwnerRange&&s.fixed_grid.is_none(){
            if let Some(enemy)=self.world.enemy[centre as usize]{
                if self.level.enemies.get(enemy.template as usize).and_then(|t|t.native_ability_range_radius).is_none(){return Err("selector owner circle radius source missing".into());}
            }else if self.world.op[centre as usize].is_none(){return Err("selector owner range Host missing".into());}
        }
        if s.class=="BlockedOrAdvancedSelector" {
            // : validated blocked enemies first in registration
            // order, then RangeSelector candidates excluding that prefix.
            // [STUB BlockedBaseSelector.ValidateTarget] A-9809:
            // current base body unavailable; use the shared Advanced target
            // conditions without the range for the already-blocked prefix.
            let mut plain=s.clone();plain.class="AdvancedSelector".into();
            // Validate the blocked list itself. Scanning through GlobalRange
            // would incorrectly hide a late blocked unit behind its pool cap.
            let mut blocked=Vec::new();
            for &e in &self.world.registered_units {
                if self.world.blocked_by[e as usize]==Some(owner) && self.selector_candidate(owner,centre,e,s,exclude,false)? {blocked.push(e);}
            }
            blocked.sort_by_key(|&e|self.world.block_seq[e as usize]);
            blocked.truncate(s.max);
            if blocked.len()==s.max {return Ok(blocked);}
            let remaining=s.max-blocked.len();
            let mut skipped=exclude.to_vec();skipped.extend(blocked.iter().copied());
            plain.max=remaining;
            blocked.extend(self.find_selector_targets(owner,centre,&plain,&skipped)?.into_iter().take(remaining));
            return Ok(blocked);
        }
        if s.tile_only {return Err("TileSelector used for entity targets".into());}
        if s.host_only {return Ok(self.world.host[owner as usize].filter(|&h|self.world.alive.get(h as usize).copied().unwrap_or(false)).into_iter().collect());}
        if s.self_only {
            let mut out=vec![owner];
            if s.class=="SelfSelectorInCertainCondition" {
                if !self.world.alive[owner as usize]||exclude.contains(&owner){return Ok(Vec::new());}
                if let Some(condition)=&s.post_class{self.selector_post_class(owner,&mut out,condition)?;}
            }
            return Ok(out);
        }
        let mut out=Vec::new();
        // UnitManager.allUnits uses native swap removal, not UID order.
        // 假设： ordinary pool notification -> OnRecycle bridge.
        for &entity in &self.world.registered_units {
            if !self.selector_candidate(owner,centre,entity,s,exclude,true)? {continue;}
            out.push(entity);
            if s.range==CRange::Global&&out.len()==128&&crate::enemy_target_range_selector_hosts::target_rules(s.post_class.as_ref()).is_none_or(|r|r.range.is_none()) {break;}
        }
        // G1 source kernels preserve native reverse-removal and tag/list semantics.
        let mut h=ConditionAdapter{battle:self};
        crate::selector_source::condition_filter(&mut h,&mut out,owner,&s.filter)?;
        if s.exclude_owner && s.side&1!=0 {out.retain(|&e|e!=owner);}
        // T06a AdvancedSelectorWithTileHeightType.OnPostFilter
        // L43-92: descending removal of every candidate whose
        // Entity.get_rootTile (vslot +0x480 = slot 52) is null or whose
        // Tile.get_heightType != `_heightType` (+0x110), before the base
        // AdvancedSelector.OnPostFilter (ordering / maxNum).
        if let Some(want)=s.height {out.retain(|&e|self.selector_root_height(e)==Some(want));}
        if let Some(pc)=&s.post_class {self.selector_post_class(owner,&mut out,pc)?;}
        //  returns hpRatio < FP 1: GenericFilter drops a full-HP
        // candidate.
        if s.post==42 {out.retain(|&e|self.world.op[e as usize].as_ref().is_some_and(|o|o.skill.is_some()));}
        if s.post==3 {out.retain(|&e|self.world.hp[e as usize].div(self.world.stats[e as usize].max_hp)<Fp::ONE);}
        // [STUB FilterUtil._Filter_CrossOnlyWithHatredDes ]
        // gridPosition equality on either axis, before hatred ordering/maxNum.
        if s.post==54 {
            let source=crate::world::World::cell_of(self.world.pos[owner as usize]);
            out.retain(|&e| {let c=crate::world::World::cell_of(self.world.pos[e as usize]);c.row==source.row||c.col==source.col});
        }
        // FilterUtil.GenericFilter + WeightedTarget.CompareTo, ordinary
        // roguelike ( has no ExtraMode adjustment outside Sandbox).
        let mut weights=out.into_iter().map(|e|self.selector_weighted_target(e,owner,s.post)).collect::<Result<Vec<_>,_>>()?;
        let gap=crate::selector_source::weight_gap(s.post);
        weights.sort_by(|a,b|crate::selector_source::weighted_compare(a,b,gap,1_000_000));
        weights.dedup_by(|a,b|crate::selector_source::weighted_compare(a,b,gap,1_000_000)==std::cmp::Ordering::Equal);
        // Filter(ALL) resets maxNum to candidates.Count before GenericFilter.
        let max=if s.secondary.is_some()||s.class=="SecondaryFilterExAdvancedSelector"||crate::enemy_target_range_selector_hosts::target_rules(s.post_class.as_ref()).is_some_and(|r|r.taunt_last) {128}else{s.max};
        if s.post!=0 {weights.truncate(max);}
        let mut out:Vec<_>=weights.into_iter().map(|w|w.target).collect();
        self.selector_secondary(owner,s,&mut out)?;
        self.target_rules_finish(owner,s,&mut out);
        Ok(out)
    }
    fn selector_secondary(&self,owner:Uid,s:&SelectorSpec,out:&mut Vec<Uid>)->Result<(),String>{
        // [STUB SecondaryFilterExAdvancedSelector] "额外对最远目标释放":
        // retain the ordinary nearest target, then the farthest distinct one.
        if s.class=="SecondaryFilterExAdvancedSelector" {
            if s.max==0 {out.clear();}else if out.len()>1&&s.max>1 {let last=*out.last().unwrap();out.truncate(1);out.push(last);}else{out.truncate(s.max);}
        }
        if let Some(f)=&s.secondary {
            let max=if crate::enemy_target_range_selector_hosts::target_rules(s.post_class.as_ref()).is_some_and(|r|r.taunt_last){out.len()}else{s.max};
            crate::selector_source::secondary_without_prior(out,max,|e| {
                Ok::<_,String>(match f.kind {
                    0=>self.world.enemy[e as usize].is_some_and(|e|e.flying),
                    // _CheckSecondFilter: case 1 = applyWay bit 1
                    // (RANGED), case 5 = bit 0 (MELEE); ApplyWay NONE 0,
                    // MELEE 1, RANGED 2, ALL 3 (enemy_database applyWay).
                    1=>self.world.enemy[e as usize].is_some_and(|e|(e.apply_way&2)!=0)||self.world.op[e as usize].as_ref().is_some_and(|o|!o.melee),
                    2=>self.world.unit_meta[e as usize].filter_tags.contains(&f.tag),
                    3=>self.selector_has_buff(e,&f.buff,f.source.then_some(owner))!=f.without,
                    4=>f.pairs.iter().any(|(owner_key,target_key)|
                        (owner_key.is_empty()||self.selector_has_buff(owner,owner_key,None))
                            &&(target_key.is_empty()||self.selector_has_buff(e,target_key,None))),
                    5=>self.world.enemy[e as usize].is_some_and(|e|(e.apply_way&1)!=0)||self.world.op[e as usize].as_ref().is_some_and(|o|o.melee),
                    _=>false,
                })
            })?;
        }
        Ok(())
    }

    pub(crate) fn selector_accepts_attack_input(&self,owner:Uid,target:Uid,s:&SelectorSpec)->Result<bool,String> {
        self.selector_candidate(owner,owner,target,s,&[],false)
    }
    fn selector_candidate(&self,owner:Uid,centre:Uid,e:Uid,s:&SelectorSpec,exclude:&[Uid],range:bool)->Result<bool,String> {
        let u=e as usize;
        if !self.world.alive[u] || self.world.disappeared[u] {return Ok(false);}
        let same=self.world.side[u]==self.world.side[owner as usize];
        if !self.target_side_matches(owner,e,s.side)||self.world.unit_meta[u].category&s.category==0 {return Ok(false);}
        let ab=self.world.abnormal[u];
        // [STUB TargetOptions._forceIgnoreCamouflage] Unblocked camouflage
        // hides hostile targets unless the authored selector ignores it.
        if !same && !s.force_ignore_camouflage && (ab & crate::buff::ABN_CAMOUFLAGE != 0 || self.healing_camouflaged(e))
            && self.world.blocked_by[u].is_none() && !self.world.blocked_by.iter().any(|&b| b==Some(e)) {return Ok(false);}
        if !s.ignore_target_free&&!same&&ab&(crate::buff::ABN_TARGET_FREE_SET&!s.target_free_exempt)!=0 {return Ok(false);}
        if !s.ignore_ally_target_free&&same&&ab&crate::buff::ABN_ALLY_TARGET_FREE!=0 {return Ok(false);}
        // HEAL_FREE participates only in a HEAL-purpose selector; these
        // selectors carry no HEAL purpose, as in the original common path.
        // [STUB TargetOptions] Query current motion, including flight Buffs,
        // levitation and grounding; serialized ignoreMotionMode bypasses it.
        let motion=self.changeable_motion_mode(e);
        // TargetSelector.ValidateTarget a41700 calls target.IsInHitRange
        // independently of the geometric range/blocked-prefix branch.
        if !self.env_target_hit_range(owner,e)? {return Ok(false);}
        Ok((s.ignore_motion || s.motion&(1i64<<(motion&31))!=0) && (!range||self.selector_in_range(e,centre,s)?||crate::enemy_attack_multitarget_mode_payload_hosts::global_buff_range(s.post_class.as_ref()).is_some_and(|key|self.buffs.contains_enabled(e,key,None))) && !exclude.contains(&e))
    }
}
struct ConditionAdapter<'a,S:Sink>{battle:&'a Battle<S>}
impl<S:Sink> crate::selector_source::ConditionHost<Uid> for ConditionAdapter<'_,S> {
    type Error=String;
    fn check_tag(&mut self,e:Uid,t:&str)->Result<bool,String>{Ok(self.battle.world.unit_meta[e as usize].filter_tags.iter().any(|x|x==t))}
    fn same_character_token_host(&mut self,e:Uid,o:Uid)->Result<bool,String>{Ok(self.battle.selector_token_host_equal(e,o))}
    fn contains_buff(&mut self,e:Uid,k:&str,s:Option<Uid>)->Result<bool,String>{Ok(self.battle.selector_has_buff(e,k,s))}
    fn one_of_buffs(&mut self,e:Uid,ks:&[String],s:Option<Uid>)->Result<bool,String>{Ok(ks.iter().any(|k|self.battle.selector_has_buff(e,k,s)))}
}

#[cfg(all(test, feature = "repo-tests"))]
mod id_tests {
    use super::*;
    #[test]
    // TEXT enemy_2092_skzamy Blink.selector "转移位置": its empty selector binds successfully and never supplies a fabricated entity target.
    fn empty_range_selector_carries_no_entity_targets(){
        let key="enemy_2092_skzamy";let path="enemy_2092_skzamy/Talents/Blink1";
        let p=crate::enemy_casting_buff::with_fields(crate::prefab::get().enemy(key).unwrap(),key).unwrap();
        let ability=p.at(path).find(|c|c.class=="ActiveBuffAbility").unwrap();
        let selector=compile_selector(&p,ability,&|_|None).unwrap();assert_eq!(selector.class,"EmptyRangeSelector");
        let (mut b,owner,_,_)=field();
        assert!(b.find_selector_targets(owner,owner,&selector,&[]).unwrap().is_empty());
        assert!(b.find_selector_targets_rng(owner,owner,&selector,&[]).unwrap().is_empty());
    }
    use crate::{attributes::{Attr,AttrSet,N_ATTR},event::{NullSink,Side}};

    fn a5_selector(post:i64)->SelectorSpec {
        SelectorSpec {fixed_grid:None,class:"AdvancedSelector".into(),range:CRange::Global,range_path:"a5/test".into(),
            self_only:false,host_only:false,tile_only:false,side:2,motion:3,category:i64::MAX,
            ignore_target_free:true,force_ignore_camouflage:false,target_free_exempt:0,ignore_ally_target_free:true,
            ignore_heal_free:true,ignore_motion:true,exclude_owner:false,filter:TagBuffFilter::default(),
            post,max:1,secondary:None,height:None,block_cnt_limit:None,post_class:None}
    }
    #[test]
    fn a5_post_hp_ratio_keeps_full_hp_and_uses_ratio_not_absolute_hp() {
        let (mut b,owner,a,c)=field();
        b.world.stats[a as usize].max_hp=Fp::from_int(1000);b.world.hp[a as usize]=Fp::from_int(500);
        b.world.stats[c as usize].max_hp=Fp::from_int(100);b.world.hp[c as usize]=Fp::from_int(80);
        let s=a5_selector(2);
        assert_eq!(b.find_selector_targets(owner,owner,&s,&[]).unwrap(),vec![a]);
        b.world.hp[a as usize]=Fp::from_int(1000);b.world.hp[c as usize]=Fp::from_int(100);
        assert_eq!(b.find_selector_targets(owner,owner,&s,&[]).unwrap(),vec![a],"full HP candidates remain and UID breaks the tie");
    }
    #[test]
    fn a5_post_defense_prior_weight_precedes_hatred_and_is_not_quantized() {
        let (mut b,owner,a,c)=field();let s=a5_selector(9);
        b.world.stats[a as usize].def=Fp::from_data(10.0001);b.world.stats[c as usize].def=Fp::from_int(10);
        b.world.unit_meta[a as usize].created_time=Fp::from_int(100);
        assert_eq!(b.find_selector_targets(owner,owner,&s,&[]).unwrap(),vec![c],"even sub-gap defense differences precede hatred");
        b.world.stats[a as usize].def=Fp::from_int(10);
        assert_eq!(b.find_selector_targets(owner,owner,&s,&[]).unwrap(),vec![a],"equal defense uses descending hatred");
        let w=b.selector_weighted_target(a,owner,9).unwrap();
        assert_eq!(w.prior_weight,Fp::from_int(10));assert_eq!(w.weight,-b.native_hatred(a));
        let mut child=s.clone();child.post=0;child.max=128;
        let mut parallel=s.clone();parallel.post_class=Some(PostClass::Parallel{selectors:vec![Arc::new(child)],ordered:false});
        assert_eq!(b.find_selector_targets(owner,owner,&parallel,&[]).unwrap(),vec![a],"unordered parallel uses the same prior/hatred comparator");
        b.world.stats[c as usize].def=Fp::from_int(1);
        assert_eq!(b.find_selector_targets_rng(owner,owner,&parallel,&[]).unwrap(),vec![c]);
    }
    #[test]
    fn a5_post_tile_height_uses_original_map_height_then_hatred_and_refuses_missing_root() {
        let (mut b,e)=crate::c21_tests::battle_with_enemy().expect("gamedata fixture");
        let first=b.world.motion[e as usize].current_tile.unwrap();
        let second=crate::data::Cell {row:first.row,col:if first.col+1<b.level.width{first.col+1}else{first.col-1}};
        let attrs=b.world.attrs[e as usize];
        let a=b.world.spawn(Side::Enemy,1,(Fp::ZERO,Fp::ZERO),attrs);
        let c=b.world.spawn(Side::Enemy,1,(Fp::ONE,Fp::ZERO),attrs);
        for (u,cell) in [(a,first),(c,second)] {b.world.enemy[u as usize]=b.world.enemy[e as usize];b.world.motion[u as usize].current_tile=Some(cell);}
        for (cell,height) in [(first,0),(second,1)] {
            let tile=&mut b.level.tiles[(cell.row*b.level.width+cell.col)as usize];
            tile.native_options=crate::tile_options::State::seed(&serde_json::json!({"heightType":height}));
        }
        assert_eq!(b.selector_weighted_target(c,e,48).unwrap().prior_weight,-Fp::from_f32(0.4));
        let mut s=a5_selector(48);s.side=1;
        assert_eq!(b.find_selector_targets(e,e,&s,&[e]).unwrap(),vec![c]);
        b.level.tiles[(second.row*b.level.width+second.col)as usize].height_type=0;
        assert_eq!(b.find_selector_targets(e,e,&s,&[e]).unwrap(),vec![c],"mutable build options do not change physical base height");
        b.level.tiles[(first.row*b.level.width+first.col)as usize].native_options.as_mut().unwrap().physical_height.overwrite_overlap(0.8).unwrap();
        assert_eq!(b.find_selector_targets(e,e,&s,&[e]).unwrap(),vec![a],"actual token overlap changes height priority");
        let mut child=s.clone();child.post=0;child.max=128;
        let mut parallel=s.clone();parallel.post_class=Some(PostClass::Parallel{selectors:vec![Arc::new(child)],ordered:false});
        assert_eq!(b.find_selector_targets_rng(e,e,&parallel,&[e]).unwrap(),vec![a]);
        b.world.motion[c as usize].current_tile=None;
        assert!(b.find_selector_targets(e,e,&s,&[e]).unwrap_err().contains("root tile missing"));
    }
    #[test]
    fn a5_post_tile_native_overlap_writer_is_idempotent_preserves_and_clears_on_finish() {
        let (mut b,e)=crate::c21_tests::battle_with_enemy().expect("gamedata fixture");
        let cell=b.world.motion[e as usize].current_tile.unwrap();
        let index=(cell.row*b.level.width+cell.col)as usize;
        let raw=crate::predefined_assets::entity("trap_239_dyffgd").unwrap().clone();
        let inst=crate::data::PredefinedInst {key:"trap_239_dyffgd".into(),alias:"a5_height".into(),hidden:false,raw:serde_json::json!({}),cell,direction:0,level:1,phase:0,potential_rank:0,skill_index:0,main_skill_lvl:1,token:true,executed:false,creation_refusal:None};
        let profile=crate::predefined::profile_of(&raw,&b.level,&inst).unwrap();
        let write=profile.tile_options.unwrap();assert_eq!(write.overlap_height,Some(0.4));
        let before=crate::tile_options::current(&b.level.tiles[index]).unwrap();
        let base=b.level.tiles[index].native_options.unwrap().physical_height.get().unwrap();
        write.apply(&mut b.level.tiles[index]).unwrap();write.apply(&mut b.level.tiles[index]).unwrap();
        assert_eq!(b.selector_tile_height(e).unwrap(),base+0.4,"pre-write plus Locate is an overwrite, not a double addition");
        let mut raw_keep=raw.clone();
        for comp in raw_keep["components"].as_array_mut().unwrap().iter_mut().filter(|c|c["class"]=="TrapMode") {
            comp["fields"]["_rewriteTileHeight"]=serde_json::json!(0);
            comp["fields"]["_rewriteHeight"]=serde_json::Value::Null;
        }
        let keep=crate::predefined::profile_of(&raw_keep,&b.level,&inst).unwrap().tile_options.unwrap();
        assert_eq!(keep.overlap_height,None);
        keep.apply(&mut b.level.tiles[index]).unwrap();assert_eq!(b.selector_tile_height(e).unwrap(),base+0.4);
        let written=crate::tile_options::current(&b.level.tiles[index]).unwrap();
        b.predefined_tile_receipts.insert(e,crate::predefined::TileReceipt{index,before,written,rewrite_height_type:true});
        b.op_at_cell[index]=Some(e);
        // A later nonzero overlap is still cleared by the native finish path.
        b.level.tiles[index].native_options.as_mut().unwrap().physical_height.overwrite_overlap(0.8).unwrap();
        b.release_predefined_tile_options(e).unwrap();assert_eq!(b.selector_tile_height(e).unwrap(),base);
    }
    #[test]
    fn a5_post_tile_unhosted_dynamic_height_is_rejected_at_gameplay_consumption() {
        let (mut b,e)=crate::c21_tests::battle_with_enemy().expect("gamedata fixture");
        assert!(b.selector_weighted_target(e,e,48).is_ok());
        crate::tile_options::register_unhosted_height_providers(&serde_json::json!({"components":[{"class":"EnvActionToSetTileGraphicPos","fields":{"m_Enabled":1}}]}),&mut b.level.tiles);
        assert!(b.selector_weighted_target(e,e,48).unwrap_err().contains("dynamic provider Host missing"));
    }
    #[test]
    fn a5_post_shipped_attack_selectors_compile_all_three_filter_types() {
        for (key,post) in [("enemy_1190_krgbow",9),("enemy_1190_krgbow_2",9),("enemy_1301_ymcnon",48),("enemy_1301_ymcnon_2",48),("enemy_1153_dsexcu",2)] {
            let p=crate::enemy_casting_buff::with_fields(crate::prefab::get().enemy(key).unwrap(),key).unwrap();
            let path=format!("{key}/Default/Body/Attack/Trigger");
            let trigger=p.comps.iter().find(|c|c.path==path&&c.class=="AdvancedSelector").unwrap_or_else(||panic!("{key}: attack trigger selector missing"));
            let mut holder=trigger.clone();
            holder.opts.insert("_selector".into(),serde_json::json!({"$ref":format!("{path}#AdvancedSelector")}));
            let selector=crate::selector_runtime::compile_selector(&p,&holder,&|_|None).unwrap();
            assert_eq!(selector.post,post,"{key}");
        }
    }
    fn rush_selector(excluded:bool)->SelectorSpec {
        let key="enemy_5011_mstrfd";
        let mut p=crate::enemy_casting_buff::with_fields(crate::prefab::get().enemy(key).unwrap(),key).unwrap();
        let path=format!("{key}/Modes/Default/Skills/Rush/Trigger");
        let selector=p.comps.iter_mut().find(|c|c.path==path&&c.class=="AdvancedSelectorWithID").unwrap();
        if excluded {selector.opts.insert("_filterIDExcluded".into(),true.into());}
        // SelectorTrigger's ordinary compile adapter references its co-located
        // selector, exactly as the generic skill/ability producer does.
        let mut trigger=p.at(&path).find(|c|c.class=="SelectorTrigger").unwrap().clone();
        trigger.opts.insert("_selector".into(),serde_json::json!({"$ref":format!("{path}#AdvancedSelectorWithID")}));
        compile_selector(&p,&trigger,&|_|None).unwrap()
    }
    fn field()->(Battle<NullSink>,Uid,Uid,Uid) {
        let mut b=Battle::new(crate::c10e_tests::data().unwrap(),&crate::c13_tests::basic(),NullSink,false).unwrap();
        let mut raw=[Fp::ZERO;N_ATTR];raw[Attr::MaxHp.idx()]=Fp::from_int(1000);
        let attrs=AttrSet::new(raw);
        let owner=b.world.spawn(Side::Enemy,1,(Fp::ZERO,Fp::ZERO),attrs);
        let wrong=b.world.spawn(Side::Ally,1,(Fp::ONE,Fp::ZERO),attrs);
        let right=b.world.spawn(Side::Ally,1,(Fp::from_int(4),Fp::ZERO),attrs);
        b.buffs.ensure_owner(right);
        b.world.unit_meta[wrong as usize].id="text_other_entity".into();
        b.world.unit_meta[wrong as usize].filter_tags=vec!["trap_059_peacokfool".into()];
        b.world.unit_meta[right as usize].id="trap_059_peacokfool".into();
        (b,owner,wrong,right)
    }
    #[test]
    // TEXT enemy_6025_tinker MissileSelector RANDOM "发射全图打击的巫术流弹": filter real marked targets, consume seeded battle randomness and keep maxNum1 after the random ordering.
    fn random_post_filter_uses_battle_rng_after_real_buff_conditions(){
        let key="enemy_6025_tinker";
        let p=crate::enemy_casting_buff::with_fields(crate::prefab::get().enemy(key).unwrap(),key).unwrap();
        let a=p.at("enemy_6025_tinker/CommonAbilities/MissileSelector").find(|c|c.class=="EmptyAbility").unwrap();
        let selector=compile_selector(&p,a,&|_|None).unwrap();assert_eq!(selector.post,14);
        let mut results=Vec::new();
        for _ in 0..2{
            let (mut b,owner,first,second)=field();
            let spec=b.buffs.register(crate::buff::BuffSpec::simple("enemy_tinker_mark",crate::buff::SourceKind::EnemyTalent,None,vec![]));
            b.add_buff(spec,first,Some(owner));b.add_buff(spec,second,Some(owner));
            let before=b.rng_rolls;
            assert!(b.find_selector_targets(owner,owner,&selector,&[]).is_err(),"a read-only query cannot pretend to consume the RNG");
            let targets=b.find_selector_targets_rng(owner,owner,&selector,&[]).unwrap();
            assert_eq!(b.rng_rolls-before,2);assert_eq!(targets.len(),1);assert!([first,second].contains(&targets[0]));
            results.push(targets);
        }
        assert_eq!(results[0],results[1],"the same snapshot seed and candidate order reproduce the target");
    }
    #[test]
    // TEXT enemy_5011_mstrfd Rush _filterID "蓄力后冲向锁定目标" selects the exact entity ID before nearest/max filtering.
    fn rush_trigger_selects_entity_id_not_a_nearer_other_or_same_named_tag() {
        let selector=rush_selector(false);
        assert_eq!(selector.post_class,Some(PostClass::Id{id:"trap_059_peacokfool".into(),excluded:false}));
        assert_eq!(selector.max,1);
        let (mut b,owner,wrong,right)=field();
        assert_eq!(b.find_selector_targets(owner,owner,&selector,&[]).unwrap(),vec![right]);
        b.world.unit_meta[right as usize].id="trap_059_peacokfool_extra".into();
        assert!(b.find_selector_targets(owner,owner,&selector,&[]).unwrap().is_empty());
        b.world.unit_meta[wrong as usize].id="trap_059_peacokfool".into();
        assert_eq!(b.find_selector_targets(owner,owner,&selector,&[]).unwrap(),vec![wrong]);
    }
    #[test]
    // TEXT AdvancedSelectorWithID _filterIDExcluded "锁定目标" exclusion inverts only ID equality, retaining ordinary side/alive gates.
    fn excluded_id_is_inverted_and_missing_or_invalid_fields_refuse() {
        let selector=rush_selector(true);
        let (mut b,owner,wrong,_)=field();
        assert_eq!(b.find_selector_targets(owner,owner,&selector,&[]).unwrap(),vec![wrong]);
        b.world.alive[wrong as usize]=false;
        assert!(b.find_selector_targets(owner,owner,&selector,&[]).unwrap().is_empty());
        let mut c=Comp::default();
        assert!(id_class(&c).is_err());
        c.opts.insert("_filterID".into(),"exact_id".into());
        c.opts.insert("_filterIDExcluded".into(),"unknown".into());
        assert!(id_class(&c).is_err());
    }

    #[test]
    // TEXT enemy_1569_ldevil DamageShareSelect "分摊伤害" ignores camouflage only when its authored selector requests it.
    fn force_ignore_camouflage_keeps_the_other_target_free_gates() {
        let key="enemy_1569_ldevil";
        let p=crate::enemy_casting_buff::with_fields(crate::prefab::get().enemy(key).unwrap(),key).unwrap();
        let a=p.at("enemy_1569_ldevil/GeneralAbilities/DamageShareSelect").find(|c|c.class=="MeleeAttack").unwrap();
        let actual=compile_selector(&p,a,&|_|None).unwrap();
        assert!(actual.force_ignore_camouflage);
        let mut selector=rush_selector(false);
        selector.force_ignore_camouflage=actual.force_ignore_camouflage;
        let (mut b,owner,_,right)=field();
        b.world.abnormal[right as usize]|=crate::buff::ABN_CAMOUFLAGE;
        assert_eq!(b.find_selector_targets(owner,owner,&selector,&[]).unwrap(),vec![right]);
        selector.force_ignore_camouflage=false;
        assert!(b.find_selector_targets(owner,owner,&selector,&[]).unwrap().is_empty());
        selector.force_ignore_camouflage=true;
        b.world.abnormal[right as usize]|=crate::buff::ABN_TARGET_FREE;
        assert!(b.find_selector_targets(owner,owner,&selector,&[]).unwrap().is_empty());
    }

    #[test]
    // TEXT enemy_1569_ldevil EnemyLine _professionMask=639 "丝线" uses real Character professions and preserves the ID filter.
    fn profession_mask_uses_operator_data_composes_with_id_and_refuses_missing_character_data() {
        let key="enemy_1569_ldevil";
        let p=crate::enemy_casting_buff::with_fields(crate::prefab::get().enemy(key).unwrap(),key).unwrap();
        let a=p.at("enemy_1569_ldevil/Modes/Default/Body/Skills/EnemyLine").find(|c|c.class=="AnimatedActionToTargetAbility").unwrap();
        let actual=compile_selector(&p,a,&|_|None).unwrap();
        assert!(matches!(actual.post_class,Some(PostClass::WithProfession {mask:639,..})));
        let (mut b,owner,wrong,right)=field();
        let first=0usize;
        let first_bit=crate::nodes::source_profession_bit(&b.ops[first].profession).unwrap();
        let second=b.ops.iter().position(|t|crate::nodes::source_profession_bit(&t.profession).is_some_and(|bit|bit!=first_bit)).unwrap();
        for (uid,index) in [(right,first),(wrong,second)] {
            b.world.unit_meta[uid as usize].actual_character=true;
            b.world.op[uid as usize]=Some(crate::world::OperatorComp {template:index as u16,
                tile:crate::world::World::cell_of(b.world.pos[uid as usize]),melee:true,deploy_seq:uid,
                range_bits:Default::default(),range_dir:crate::snapshot::Direction::Right,range_extend:0,
                skill:None,fly_first:false,selector:crate::world::Selector::Advanced,deployed_at:Fp::ZERO,
                cond:vec![],skill_buffs:vec![]});
        }
        b.world.unit_meta[wrong as usize].id="trap_059_peacokfool".into();
        let mut selector=rush_selector(false);
        selector.post_class=Some(PostClass::WithProfession {mask:first_bit,base:selector.post_class.take().map(Box::new)});
        assert_eq!(b.find_selector_targets(owner,owner,&selector,&[]).unwrap(),vec![right]);
        b.world.op[right as usize]=None;
        assert!(b.find_selector_targets(owner,owner,&selector,&[]).unwrap_err().contains("real OperatorComp"));
    }
    fn conditional_self_selector(key:&str,path:&str)->SelectorSpec {
        let p=crate::enemy_casting_buff::with_fields(crate::prefab::get().enemy(key).unwrap(),key).unwrap();
        let mut trigger=p.at(path).find(|c|c.class=="SelectorTrigger").unwrap().clone();
        trigger.opts.insert("_selector".into(),serde_json::json!({"$ref":format!("{path}#SelfSelectorInCertainCondition")}));
        compile_selector(&p,&trigger,&|_|None).unwrap()
    }
    #[test]
    // TEXT enemy_1280_sgmag AddVG/enemy_1535_wlfmster WildCalling "持续施法": original self trigger succeeds only while its owner lacks the enabled vgctrl_s[aura] Buff; unrelated targets never satisfy it.
    fn conditional_self_trigger_observes_the_actual_owner_buff_lifecycle() {
        for (key,path) in [("enemy_1280_sgmag","enemy_1280_sgmag/Skills/AddVG/Trigger"),("enemy_1535_wlfmster","enemy_1535_wlfmster/Modes/M2/Skill/WildCalling/Trigger")] {
            let selector=conditional_self_selector(key,path);
            let (mut b,owner,_,other)=field();b.buffs.ensure_owner(owner);
            assert_eq!(b.find_selector_targets(owner,owner,&selector,&[]).unwrap(),vec![owner]);
            let spec=b.buffs.register(crate::buff::BuffSpec::simple("vgctrl_s[aura]",crate::buff::SourceKind::EnemyTalent,None,vec![]));
            b.add_buff(spec,other,Some(owner));
            assert_eq!(b.find_selector_targets(owner,owner,&selector,&[]).unwrap(),vec![owner]);
            let buff=b.add_buff(spec,owner,Some(owner)).unwrap();
            assert!(b.find_selector_targets(owner,owner,&selector,&[]).unwrap().is_empty());
            b.remove_buff(buff,"text_stop_vg_aura");b.flush_finished_buffs_native(owner);
            assert_eq!(b.find_selector_targets(owner,owner,&selector,&[]).unwrap(),vec![owner]);
            b.world.alive[owner as usize]=false;
            assert!(b.find_selector_targets(owner,owner,&selector,&[]).unwrap().is_empty());
        }
    }
    #[test]
    // TEXT enemy_1336_bldbat BloodHit.rangeRadius "攻击数次使我方干员流血": original LiteCircleRange uses the real1.5 owner radius, retaining the ltstat preference and rejecting missing radius source.
    fn lite_circle_uses_declared_owner_radius_and_keeps_the_secondary_filter() {
        let key="enemy_1336_bldbat";let path="enemy_1336_bldbat/Skills/BloodHit/Selector";
        let p=crate::enemy_casting_buff::with_fields(crate::prefab::get().enemy(key).unwrap(),key).unwrap();
        let mut trigger=p.at(path).find(|c|c.class=="SelectorTrigger").unwrap().clone();
        trigger.opts.insert("_selector".into(),serde_json::json!({"$ref":format!("{path}#SecondaryFilterAdvancedSelector")}));
        let selector=compile_selector(&p,&trigger,&|_|None).unwrap();
        let data=crate::c10e_tests::data().unwrap();
        let db:serde_json::Value=serde_json::from_str(&std::fs::read_to_string(data.root.join("levels/enemydata/enemy_database.json")).unwrap()).unwrap();
        let declared=&db["enemies"].as_array().unwrap().iter().find(|r|r["key"]==key).unwrap()["value"][0]["enemyData"]["rangeRadius"];
        assert_eq!(declared["m_defined"],true);let radius=declared["m_value"].as_f64().unwrap();assert_eq!(radius,1.5);
        let (mut b,owner,near,marked)=field();b.level.enemies[0].native_ability_range_radius=Some(radius as f32);
        b.world.enemy[owner as usize]=Some(crate::world::EnemyComp {template:0,block_cost:1,apply_way:2,range_radius:Fp::from_data(radius),life_point_reduce:1,flying:false,unblockable:false,unharmful:false,always_count_as_killed:false});
        b.world.pos[near as usize]=(Fp::from_data(0.5),Fp::ZERO);b.world.pos[marked as usize]=(Fp::from_data(1.4),Fp::ZERO);
        b.world.unit_meta[marked as usize].filter_tags=vec!["ltstat".into()];
        assert_eq!(b.find_selector_targets(owner,owner,&selector,&[]).unwrap(),vec![marked]);
        b.world.pos[marked as usize]=(Fp::from_data(1.51),Fp::ZERO);
        assert_eq!(b.find_selector_targets(owner,owner,&selector,&[]).unwrap(),vec![near]);
        b.level.enemies[0].native_ability_range_radius=None;
        assert!(b.find_selector_targets(owner,owner,&selector,&[]).unwrap_err().contains("radius source missing"));
    }

    #[test]
    // TEXT EnemyBlockerOrAdvancedSelector blocker "优先攻击阻挡自身的单位": the real blocker bypasses range, excluded/dead blockers fall back to the ordinary target pool.
    fn enemy_blocker_selector_prefers_real_blocker_and_keeps_exclusions(){
        let key="enemy_10099_crvln_2";
        let p=crate::enemy_casting_buff::with_fields(crate::prefab::get().enemy(key).unwrap(),key).unwrap();
        let mut holder=p.comps.iter().find(|c|c.class=="MultiRangedAttack").unwrap().clone();
        holder.opts.insert("_selector".into(),serde_json::json!({"$ref":format!("{key}/Modes/Shooting/Body/Attack/Selector/Selector1#EnemyBlockerOrAdvancedSelector")}));
        let selector=compile_selector(&p,&holder,&|_|None).unwrap();let(mut b,owner,near,far)=field();
        b.world.enemy[owner as usize]=Some(crate::world::EnemyComp{template:0,block_cost:1,apply_way:0,range_radius:Fp::from_int(2),life_point_reduce:1,flying:false,unblockable:false,unharmful:false,always_count_as_killed:false});
        b.world.blocked_by[owner as usize]=Some(far);
        assert_eq!(b.find_selector_targets_rng(owner,owner,&selector,&[]).unwrap(),vec![far]);
        assert_eq!(b.find_selector_targets_rng(owner,owner,&selector,&[far]).unwrap(),vec![near]);
        b.world.blocked_by[owner as usize]=None;
        assert_eq!(b.find_selector_targets_rng(owner,owner,&selector,&[]).unwrap(),vec![near]);
    }

}
