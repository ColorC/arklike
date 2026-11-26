use crate::{battle::Battle,event::Sink,selector_runtime::SelectorSpec,world::{Uid,World},fp::Fp};

impl<S:Sink> Battle<S> {
    /// [STUB HitBehaviour] The text says first contacted unit. Assume unit
    /// centres for collision; use the authored circle swept over this step.
    pub(crate) fn target_range_first_contact(&self,owner:Uid,from:(Fp,Fp),to:(Fp,Fp),radius:Fp,filter:crate::component::TargetFilter)->Option<Uid> {
        let (dx,dy)=((to.0-from.0).to_f64(),(to.1-from.1).to_f64());let length2=dx*dx+dy*dy;let radius=radius.to_f64();
        self.world.registered_units.iter().copied().filter(|&u|self.world.alive[u as usize]&&self.passes(owner,u,filter)).filter_map(|u|{
            let (x,y)=((self.world.pos[u as usize].0-from.0).to_f64(),(self.world.pos[u as usize].1-from.1).to_f64());
            let t=if length2>0.{(x*dx+y*dy)/length2}else{0.};let nearest=t.clamp(0.,1.);
            let d2=(x-dx*nearest).powi(2)+(y-dy*nearest).powi(2);
            if d2>radius*radius{return None;}
            let entry=if length2>0.{(t-((radius*radius-(x*x+y*y-t*t*length2)).max(0.)/length2).sqrt()).max(0.)}else{0.};
            Some((entry,u))
        }).min_by(|a,b|a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))).map(|(_,u)|u)
    }
    pub(crate) fn target_range_validate(&self,owner:Uid,s:&SelectorSpec)->Result<(),String> {
        if let Some(crate::enemy_target_range_selector_hosts::RangeRule::Circle{scale:None,scale_from_owner:true,..} | crate::enemy_target_range_selector_hosts::RangeRule::ScaledCircle{..})=
            crate::enemy_target_range_selector_hosts::target_rules(s.post_class.as_ref()).and_then(|r|r.range.as_ref()) {
            let e=self.world.enemy[owner as usize].ok_or("dynamic circle owner radius Host missing")?;
            if self.level.enemies[e.template as usize].native_ability_range_radius.is_none(){return Err("dynamic circle native owner radius missing".into());}
        }
        Ok(())
    }

    /// [STUB CircleRange/CrossTileRangeWithDist/InfiniteLineRange] Range
    /// operands are serialized; extension reads the owner's live modifier.
    pub(crate) fn target_range_contains(&self,owner:Uid,target:Uid,r:&crate::enemy_target_range_selector_hosts::RangeRule)->Result<bool,String> {
        use crate::enemy_target_range_selector_hosts::RangeRule;
        let origin=self.world.pos[owner as usize];let pos=self.world.pos[target as usize];
        Ok(match r {
            RangeRule::ShelterCross{condition,skip}=>{
                let a=World::cell_of(origin);let b=World::cell_of(pos);
                (*skip&&!condition.is_empty()&&self.buffs.contains_enabled(target,condition,None))||a.row==b.row||a.col==b.col
            },
            RangeRule::ScaledCircle{collider,factor}=>{
                // [STUB CircleRange] Text: range shrinks/expands only in its current mode.
                let scale=self.world.enemy[owner as usize].expect("validated scaled circle owner").range_radius.mul(*factor);
                let radius=(collider.mul(scale)+self.world.attrs[owner as usize].get(crate::attributes::Attr::AbilityRangeForwardExtend)).max(Fp::ZERO);
                crate::route::distance(origin,pos)<=radius
            },
            RangeRule::ModeAttackCircle { prefab_radius } => {
                let enemy = self.world.enemy[owner as usize].ok_or("mode attack circle owner missing")?;
                let template = &self.level.enemies[enemy.template as usize];
                let radius = match template.native_ability_range_radius {
                    Some(value) if value >= 0.0 => enemy.range_radius,
                    _ => *prefab_radius,
                };
                let center = (origin.0.to_f64(), origin.1.to_f64());
                let target_pos = (pos.0.to_f64(), pos.1.to_f64());
                let u = target as usize;
                // PhysicsRange.DoFindTargets a02c20 queries Collider2D
                // overlap, so a Character's rim can enter before its center.
                if let Some(e) = self.world.enemy[u] {
                    let template = &self.level.enemies[e.template as usize];
                    let geometry = template.root_geometry.as_ref()
                        .map_err(|err| format!("{}: attack circle target collider: {err}", template.prefab))?;
                    return Ok(geometry.overlaps_circle(pos, origin, radius));
                }
                let key = &self.world.unit_meta[u].id;
                if let Some(cp) = self.custom_profiles.operator(key) {
                    return crate::physical_range::circles_overlap(
                        center, radius.to_f64(), target_pos, cp.collider_radius.max(0.05),
                    ).map_err(|e| format!("mode attack circle {key}: {e}"));
                }
                return crate::physical_range::overlaps_character_with_predefined(
                    key, center, radius.to_f64(), target_pos, true,
                ).map_err(|e| format!("mode attack circle {key}: {e}"));
            },
            RangeRule::Circle{collider,scale,scale_from_owner}=>{
                let scale=if let Some(scale)=scale{*scale}else if *scale_from_owner{self.world.enemy[owner as usize].expect("validated native circle owner").range_radius}else{Fp::ONE};
                let radius=(collider.mul(scale)+self.world.attrs[owner as usize].get(crate::attributes::Attr::AbilityRangeForwardExtend)).max(Fp::ZERO);
                crate::route::distance(origin,pos)<=radius
            },
            RangeRule::Infinite{horizontal,size,offset}=>{
                let forward=self.world.native_facing[owner as usize].body_direction.vector();
                let delta=(pos.0-origin.0,pos.1-origin.1);
                let x=delta.0.mul(Fp::from_f32(forward.0))+delta.1.mul(Fp::from_f32(forward.1));
                let y=delta.1.mul(Fp::from_f32(forward.0))-delta.0.mul(Fp::from_f32(forward.1));
                ((if *horizontal{y}else{x})-*offset).abs()<=size.div(Fp::from_int(2))
            },
            RangeRule::Cross{max_dist,direct,direction}=>{
                let a=World::cell_of(origin);let b=World::cell_of(pos);
                let dx=b.col-a.col;let dy=a.row-b.row;
                if dx!=0&&dy!=0{return Ok(false);}
                if *direction {
                    let (x,y)=self.world.native_facing[owner as usize].last_move_dir;
                    if (x==0.&&y==0.) || (dx as f32*y-dy as f32*x).abs()>1e-5 || dx as f32*x+dy as f32*y<=0. {return Ok(false);}
                }
                let mask=1i64<<(self.changeable_motion_mode(owner)&31);
                let walk=|c:crate::data::Cell|self.level.tile(c).is_some_and(|t|t.passable_mask&mask!=0);
                let steps=dx.abs()+dy.abs();
                let distance=if *direct {
                    if !(0..=steps).all(|i|walk(crate::data::Cell{row:a.row+(b.row-a.row).signum()*i,col:a.col+(b.col-a.col).signum()*i})){return Ok(false);}
                    steps
                }else{
                    let mut seen=std::collections::BTreeSet::new();let mut queue=std::collections::VecDeque::from([(a,0)]);let mut found=None;
                    while let Some((c,d))=queue.pop_front(){
                        if !seen.insert((c.row,c.col))||!walk(c){continue;}
                        if c==b{found=Some(d);break;}
                        for (dr,dc) in [(1,0),(-1,0),(0,1),(0,-1)]{queue.push_back((crate::data::Cell{row:c.row+dr,col:c.col+dc},d+1));}
                    }
                    let Some(d)=found else{return Ok(false);};d
                };
                *max_dist<Fp::ZERO||Fp::from_int(distance as i64)<=*max_dist
            },
        })
    }

    /// [STUB AdvancedSelectorWithBuffStackcount] Enabled live stack counts,
    /// optionally restricted to the real selector owner as the Buff source.
    pub(crate) fn target_stack_filter(&self,owner:Uid,r:&crate::enemy_target_range_selector_hosts::StackRule,out:&mut Vec<Uid>) {
        if r.key.is_empty(){return;}
        let count=|target:Uid|self.buffs.by_owner.get(target as usize).into_iter().flatten().filter_map(|&id|{
            let inst=self.buffs.insts[id as usize];
            (inst.enabled&&!inst.finished&&self.buffs.spec_of(id).key==r.key&&(!r.source||inst.source==Some(owner))).then_some(inst.stack as i64)
        }).sum::<i64>();
        let expected=if r.minimum{out.iter().map(|&u|count(u)).min().unwrap_or(r.count)}else{r.count};
        out.retain(|&u|{
            if !r.allow_missing&&!self.buffs.contains_enabled(u,&r.key,None){return false;}
            let n=count(u);match r.compare {0=>n<expected,1=>n<=expected,2=>n>expected,3=>n>=expected,4=>n==expected,5=>n!=expected,_=>unreachable!("validated stack comparison")}
        });
    }
    /// [STUB AdvancedSelectorWithNoVisionBehind] Handbook: all operators
    /// whose rear tile lacks vision. Facing's inverse vector and live NIGHT
    /// mask are shared engine inputs; an off-map rear tile has no vision.
    pub(crate) fn target_has_vision_behind(&self,target:Uid)->bool {
        let offset=self.world.native_facing[target as usize].body_direction.inverse().vector();
        let pos=self.world.pos[target as usize];
        let cell=World::cell_of((pos.0+Fp::from_f32(offset.0),pos.1+Fp::from_f32(offset.1)));
        self.level.tile(cell).is_some_and(|tile|tile.advanced_buildable_mask&8==0)
    }

    pub(crate) fn target_rules_finish(&self,owner:Uid,s:&SelectorSpec,out:&mut Vec<Uid>) {
        let Some(rules)=crate::enemy_target_range_selector_hosts::target_rules(s.post_class.as_ref())else{return;};
        // [STUB AdvancedSelector._sortByTauntAtLast] Stable descending taunt
        // ordering follows the authored filter, before the target limit.
        if rules.taunt_last {
            out.sort_by_key(|&u|std::cmp::Reverse(self.world.attrs[u as usize].get(crate::attributes::Attr::TauntLevel)));
            out.truncate(s.max);
        }
        if rules.append_owner && s.post==14 && !out.contains(&owner) {out.push(owner);}
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
use crate::{
    attributes::{Attr, AttrSet, N_ATTR},
    battle::Battle,
    data::{Cell, GameData},
    event::{Event, Kind, Side, Sink},
    fp::Fp,
    snapshot::Snapshot,
    world::{EnemyComp, Uid},
};
use std::sync::{Arc, OnceLock};

#[derive(Default)]
struct Events(Vec<Event>);
impl Sink for Events {
    const ENABLED: bool = true;
    fn emit(&mut self, e: &Event, _: &[String]) {
        self.0.push(e.clone());
    }
}
fn data() -> &'static GameData {
    static D: OnceLock<GameData> = OnceLock::new();
    D.get_or_init(|| GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap())
}
fn unit(b: &mut Battle<Events>, side: Side, cell: Cell) -> Uid {
    let mut a = [Fp::ZERO; N_ATTR];
    for (k, v) in [
        (Attr::MaxHp, 10000),
        (Attr::Atk, 100),
        (Attr::Def, 0),
        (Attr::AttackSpeed, 100),
        (Attr::MoveSpeed, 1),
        (Attr::BaseAttackTime, 1),
    ] {
        a[k.idx()] = Fp::from_int(v);
    }
    let u = b
        .world
        .spawn(side, 1, crate::route::centre(cell), AttrSet::new(a));
    b.buffs.ensure_owner(u);
    b.world.unit_meta[u as usize].id=format!("text_unit_{u}");
    b.world.unit_meta[u as usize].actual_character = side == Side::Ally;
    if side == Side::Ally {
        b.world.unit_meta[u as usize].native_kind = "Character";
        b.world.op[u as usize] = Some(crate::world::OperatorComp {
            template: 0,
            tile: cell,
            melee: true,
            deploy_seq: u,
            range_bits: Default::default(),
            range_dir: crate::snapshot::Direction::Right,
            range_extend: 0,
            skill: None,
            fly_first: false,
            selector: crate::world::Selector::Advanced,
            deployed_at: Fp::ZERO,
            cond: vec![],
            skill_buffs: vec![],
        });
        b.op_at_cell[(cell.row * b.level.width + cell.col) as usize] = Some(u);
        b.live_ops.push(u);
    }
    u
}
fn controlled_field(path:&str)->(Battle<Events>,Uid,usize) {
    let scope: serde_json::Value = serde_json::from_str(include_str!(
        "../../../ak_game/fixtures/text_enemy_target_range_selector_hosts_members.json"
    ))
    .unwrap();
    let row = scope["component_objects"].as_array().unwrap().iter().chain(scope["skill_object_contexts"].as_array().unwrap().iter())
        .find(|r| r["path"].as_str().is_some_and(|p|p==path || p.starts_with(&format!("{path}/"))))
        .unwrap();
    let mut s = Snapshot::from_json(include_str!(
        "../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json"
    ))
    .unwrap();
    s.level_id = row["level"].as_str().unwrap().into();
    s.deploy_script.clear();
    let mut b = Battle::new(data(), &s, Events::default(), false).unwrap();
    // Controlled Host tests retain real assets/routes and supply their own units.
    b.world.alive.fill(false);
    b.live_enemies.clear();
    b.live_ops.clear();
    b.op_at_cell.fill(None);
    b.deploy_queue.clear();
    b.dt = Fp::from_data(0.05);
    let t = b
        .level
        .enemies
        .iter()
        .position(|t| t.prefab == row["enemy"].as_str().unwrap())
        .unwrap();
    let u = unit(&mut b, Side::Enemy, Cell { row: 1, col: 1 });
    b.world.unit_meta[u as usize].id=b.level.enemies[t].prefab.clone();
    b.world.enemy[u as usize] = Some(EnemyComp {
        template: t as u16,
        block_cost: 1,
        apply_way: 1,
        range_radius: b.level.enemies[t].range_radius,
        life_point_reduce: 1,
        flying: false,
        unblockable: false,
        unharmful: false,
        always_count_as_killed: false,
    });
    b.world.enemy_skill_cd[u as usize] = b.level.enemies[t]
        .skills
        .iter()
        .map(|_| (Fp::ZERO, 0))
        .collect();
    let n = b.level.enemies[t].comp.abilities.len();
    b.world.comp[u as usize] = Some(crate::systems::components::CompState {
        mode: 0,
        mode_present: true,
        mode_known: true,
        default_mode: Some(0),
        on: vec![false; n],
        latched: vec![false; n],
        restore_at: vec![None; n],
        cast_run: vec![false; n],
        ..Default::default()
    });
    b.live_enemies.push(u);
    b.sched.wave_live = 1;
    (b, u, t)
}
fn field(path:&str)->(Battle<Events>,Uid,usize,Arc<crate::enemy_casting_buff::Plan>) {
    let (mut b,u,t)=controlled_field(path);
    let (i, plan) = b.level.enemies[t]
        .skills
        .iter()
        .enumerate()
        .find_map(|(i, s)| match s {
            crate::enemy_skill::EnemySkillImpl::CastingBuff { plan } if plan.path == path => {
                Some((i, plan.clone()))
            }
            _ => None,
        })
        .unwrap();
    for (j, skill) in b.level.enemies[t].skills.iter_mut().enumerate() {
        if j != i {
            *skill = crate::enemy_skill::EnemySkillImpl::Disabled {
                prefab_key: format!("text_other_{j}"),
            };
        }
    }
    b.world.enemy_sp[u as usize]=plan.sp_cost;
    b.world.comp[u as usize].as_mut().unwrap().mode=plan.mode.unwrap_or(0);
    (b,u,i,plan)
}
fn pulse(b: &mut Battle<Events>, u: Uid, at: Fp) {
    b.play_time = at;
    b.enemy_casting_tick(u);
    b.enemy_active_buff_tick(u);
    b.enemy_casting_tile_tick_all().unwrap();
}
fn mark(b:&mut Battle<Events>,target:Uid,source:Uid,key:&str)->u32 {
    let mut buff=crate::buff::BuffSpec::simple(key,crate::buff::SourceKind::EnemyTalent,None,vec![]);
    buff.trigger_actions_known_empty=true;buff.native_ability_events_empty=true;
    let spec=b.buffs.register(buff);b.add_buff(spec,target,Some(source)).unwrap()
}
fn buffs_for(b:&mut Battle<Events>,owner:Uid,n:usize){for _ in 0..n{b.frame+=1;b.play_time+=b.dt;b.tick_buffs(owner);b.flush_finished_buffs_native(owner);}}
fn aura_tick(b:&mut Battle<Events>,owner:Uid,t:usize,i:usize){
    let crate::component::CKind::Aura{range,filter,exclude_self,prof_mask,rarity_mask,..}=b.level.enemies[t].comp.abilities[i].kind.clone()else{panic!("authored aura")};
    b.comp_aura(owner,t,i,range,filter,exclude_self,(prof_mask,rarity_mask));
}
fn spawn_controlled_enemy(b:&mut Battle<Events>,fake:Uid,t:usize)->Uid {
    b.world.alive[fake as usize]=false;b.live_enemies.clear();
    let (wi,fi,ai,route)=b.level.waves.iter().enumerate().find_map(|(wi,w)|w.fragments.iter().enumerate().find_map(|(fi,f)|f.actions.iter().enumerate().find(|(_,a)|a.enemy==Some(t)).map(|(ai,a)|(wi,fi,ai,a.route)))).unwrap();
    b.spawn_enemy(t,route,Fp::ZERO,Fp::ZERO,(wi,fi,ai));*b.live_enemies.last().unwrap()
}

#[test]
// TEXT enemy_10098_crhro_2 inside.ability_range_forward_extend "处于摄影区域内攻击范围扩大"
fn photography_extends_live_selector_range_and_removes_derived_extension_on_leave() {
    let path="enemy_10098_crhro_2/Talents/inside";
    let (mut b,u,t)=controlled_field(path);
    let i=b.level.enemies[t].comp.abilities.iter().position(|a|a.path==path).unwrap();
    let target=unit(&mut b,Side::Ally,Cell{row:1,col:2});
    b.world.pos[target as usize].0=b.world.pos[u as usize].0+Fp::from_data(3.4);
    b.comp_attach(u,t,i);buffs_for(&mut b,u,3);
    let normal=b.level.enemies[t].comp.attack_tag_selectors[&0].clone();
    assert!(b.find_selector_targets_rng(u,u,&normal,&[]).unwrap().is_empty());
    let photo=mark(&mut b,u,u,"env_act43side[shooting]");buffs_for(&mut b,u,3);
    assert_eq!(b.world.comp[u as usize].as_ref().unwrap().mode,1,"{:?}",b.refused);
    let extension=b.level.enemies[t].talent_bb.iter().find(|(k,_,_)|k=="inside.ability_range_forward_extend").unwrap().1;
    assert_eq!(b.world.attrs[u as usize].get(Attr::AbilityRangeForwardExtend),Fp::from_data(extension));
    let shooting=b.level.enemies[t].comp.attack_tag_selectors[&1].clone();
    assert!(b.find_selector_targets_rng(u,u,&shooting,&[]).unwrap().contains(&target),"{:?}",b.refused);
    b.remove_buff(photo,"text_leave_photography");b.flush_finished_buffs_native(u);buffs_for(&mut b,u,3);
    assert_eq!(b.world.comp[u as usize].as_ref().unwrap().mode,0);
    assert_eq!(b.world.attrs[u as usize].get(Attr::AbilityRangeForwardExtend),Fp::ZERO);
    assert!(b.find_selector_targets_rng(u,u,&normal,&[]).unwrap().is_empty());
    b.comp_detach(u,i);assert!(!b.buffs.contains_enabled(u,"enemy_crhro[inside]",None));
}

#[test]
// TEXT enemy_10196_ubba AuraAbilityRealCheck "警戒触发后，在较大范围内寻找触发警戒的单位"
fn warning_aura_counts_only_live_marked_hostiles_inside_authored_ten_tiles_and_cleans() {
    let path="enemy_10196_ubba/CommonAbilities/Ability0";
    let (mut b,fake,t)=controlled_field(path);let u=spawn_controlled_enemy(&mut b,fake,t);
    let i=b.level.enemies[t].comp.abilities.iter().position(|a|a.path==path).unwrap();
    let a=unit(&mut b,Side::Ally,Cell{row:1,col:2});
    let decoy=unit(&mut b,Side::Ally,Cell{row:1,col:2});
    let friend=unit(&mut b,Side::Enemy,Cell{row:1,col:2});
    let far=unit(&mut b,Side::Ally,Cell{row:1,col:2});
    b.world.pos[far as usize].0=b.world.pos[u as usize].0+Fp::from_data(10.01);
    for target in [a,friend,far]{mark(&mut b,target,u,"ubtower_warning_mask[target]");}
    b.comp_attach(u,t,i);aura_tick(&mut b,u,t,i);
    assert!(b.buffs.contains_enabled(a,"enemy_ubba_warning_in_range",Some(u)),"{:?}",b.refused);
    for target in [decoy,friend,far]{assert!(!b.buffs.contains_enabled(target,"enemy_ubba_warning_in_range",None));}
    assert_eq!(b.world.comp[u as usize].as_ref().unwrap().mode,1,"actual contact counter switches warning mode: {:?}",b.refused);
    b.world.pos[a as usize].0=b.world.pos[u as usize].0+Fp::from_data(10.01);aura_tick(&mut b,u,t,i);
    b.flush_finished_buffs_native(a);assert!(!b.buffs.contains_enabled(a,"enemy_ubba_warning_in_range",None));
    assert_eq!(b.world.comp[u as usize].as_ref().unwrap().mode,0);
    b.comp_detach(u,i);assert!(!b.buffs.contains_enabled(u,"enemy_ubba_warning_range_checker",None));
}

#[test]
// TEXT enemy_10196_ubba TraceAbility._searchCoolDown "在较大范围内寻找触发警戒的单位"
fn trace_search_uses_one_second_marked_target_query_and_restores_original_route() {
    let (mut b,fake,t)=controlled_field("enemy_10196_ubba/Modes/Warning/Body/GeneralAbilities/TraceAbility");
    b.world.alive[fake as usize]=false;b.live_enemies.clear();
    let (wi,fi,ai,route)=b.level.waves.iter().enumerate().find_map(|(wi,w)|w.fragments.iter().enumerate().find_map(|(fi,f)|f.actions.iter().enumerate().find(|(_,a)|a.enemy==Some(t)).map(|(ai,a)|(wi,fi,ai,a.route)))).unwrap();
    b.spawn_enemy(t,route,Fp::ZERO,Fp::ZERO,(wi,fi,ai));let u=*b.live_enemies.last().unwrap();
    let common=b.level.enemies[t].comp.abilities.iter().position(|a|a.path.ends_with("CommonAbilities/Ability0")).unwrap();b.comp_detach(u,common);
    b.comp_switch_mode(u,1,"text_warning");
    let i=b.level.enemies[t].comp.abilities.iter().position(|a|a.path.ends_with("GeneralAbilities/TraceAbility")).unwrap();
    let original=b.enemy_route_movement.traces[&u].original.unwrap().plan;
    assert_eq!(b.enemy_route_movement.traces[&u].definition.interval,Fp::ONE);
    let start=crate::world::World::cell_of(b.world.pos[u as usize]);
    let mut cells:Vec<_>=(0..b.level.height).flat_map(|row|(0..b.level.width).map(move|col|Cell{row,col})).filter(|&c|b.level.tile(c).unwrap().passable_mask&1!=0 && c!=start).collect();
    cells.sort_by_key(|c|(c.row-start.row).abs()+(c.col-start.col).abs());
    let a=unit(&mut b,Side::Ally,cells[0]);let c=unit(&mut b,Side::Ally,cells[1]);let decoy=unit(&mut b,Side::Ally,cells[0]);
    let mark_a=mark(&mut b,a,u,"ubtower_warning_mask[target]");
    for _ in 0..25 {buffs_for(&mut b,u,1);if b.enemy_route_movement.traces.get(&u).is_some_and(|s|s.target==Some(a)){break;}}
    assert_eq!(b.enemy_route_movement.traces[&u].target,Some(a),"{:?}",b.refused);
    assert_ne!(b.enemy_route_movement.traces[&u].target,Some(decoy));
    b.remove_buff(mark_a,"text_mark_left");b.flush_finished_buffs_native(a);let mark_c=mark(&mut b,c,u,"ubtower_warning_mask[target]");
    buffs_for(&mut b,u,10);assert_eq!(b.enemy_route_movement.traces[&u].target,Some(a),"no early rescan before one second");
    buffs_for(&mut b,u,12);assert_eq!(b.enemy_route_movement.traces[&u].target,Some(c),"{:?}",b.refused);
    b.remove_buff(mark_c,"text_target_invalid");b.flush_finished_buffs_native(c);buffs_for(&mut b,u,22);
    assert_eq!(b.enemy_route_movement.traces[&u].target,None);assert_eq!(b.world.mover[u as usize].unwrap().plan,original);
    b.comp_detach(u,i);b.flush_finished_buffs_native(u);assert!(!b.enemy_route_movement.traces.contains_key(&u));
}

#[test]
// TEXT enemy_10163_mnctur_2 rush.range "移动方向前方有我方单位时发起冲锋"
fn rush_uses_cross_path_direction_and_tracks_real_selected_position() {
    let (mut b,u,i,p)=field("enemy_10163_mnctur_2/Modes/Default/Body/Skills/rush");
    b.world.native_facing[u as usize].last_move_dir=(1.,0.);
    b.world.native_facing[u as usize].body_direction=crate::facing::Direction::Right;
    let front=unit(&mut b,Side::Ally,Cell{row:1,col:3});let back=unit(&mut b,Side::Ally,Cell{row:1,col:0});let side=unit(&mut b,Side::Ally,Cell{row:2,col:2});
    for col in 0..=3{let index=(b.level.width+col)as usize;b.level.tiles[index].passable_mask|=1;}
    let s=p.selector.as_ref().unwrap();assert_eq!(b.find_selector_targets_rng(u,u,s,&[]).unwrap(),vec![front]);
    let wall=(b.level.width+2)as usize;let saved=b.level.tiles[wall].passable_mask;b.level.tiles[wall].passable_mask=0;
    assert!(b.find_selector_targets_rng(u,u,s,&[]).unwrap().is_empty());b.level.tiles[wall].passable_mask=saved;
    assert!(b.casting_start(u,i,Some(front)),"{:?}",b.refused);pulse(&mut b,u,p.pre_delay);
    assert_eq!(b.enemy_casting_traces.active[&u].end,b.world.pos[front as usize],"{:?}",b.refused);
    assert!(!b.buffs.contains_enabled(back,"enemy_mnctur_direction",None));assert!(!b.buffs.contains_enabled(side,"enemy_mnctur_direction",None));
}

#[test]
// TEXT enemy_2123_dyjsww Punishment "锁定与自身平行的一位我方干员进行一次直线攻击，对命中的首个干员造成法术溅射伤害并在其附近可通行地面上部署一个古雕伥"
fn punishment_uses_authored_band_then_first_contact_splash_and_one_ground_summon() {
    let (mut b,u,i,p)=field("enemy_2123_dyjsww/Skills/Punishment");
    // Controlled placement supplies one real authored ground tile near the
    // impact. The stage's upper-border cells are otherwise unbuildable.
    let ground=b.level.tiles.iter().find(|t|t.passable_mask&1!=0&&t.buildable&1!=0).unwrap().clone();
    let ground_index=(2*b.level.width+3)as usize;b.level.tiles[ground_index]=ground;
    let far=unit(&mut b,Side::Ally,Cell{row:1,col:5});
    let outside=unit(&mut b,Side::Ally,Cell{row:3,col:5});
    let select=p.children[0].selector.as_ref().unwrap();
    assert_eq!(b.find_selector_targets_rng(u,u,select,&[]).unwrap(),vec![far]);
    assert!(b.casting_start(u,i,Some(far)),"{:?}",b.refused);
    let mut emitted=false;
    for _ in 0..200 {
        b.play_time+=b.dt;b.enemy_casting_tick(u);
        if b.projectiles.iter().any(|p|p.spec.key=="projectile_enemy_dyjsww_s"){emitted=true;break;}
    }
    assert!(emitted,"real selected child must launch its line attack: {:?}",b.refused);
    let first=unit(&mut b,Side::Ally,Cell{row:1,col:2});
    let splash=unit(&mut b,Side::Ally,Cell{row:2,col:2});
    let friend=unit(&mut b,Side::Enemy,Cell{row:1,col:2});
    let before=b.world.len();
    for _ in 0..80 {
        b.play_time+=b.dt;b.projectiles_tick();
        if b.world.hp[first as usize]<Fp::from_int(10000){break;}
    }
    assert!((b.world.hp[first as usize]-Fp::from_int(9900)).abs()<Fp::from_data(0.002),"{:?}",b.refused);
    assert!((b.world.hp[splash as usize]-Fp::from_int(9900)).abs()<Fp::from_data(0.002),"{:?}",b.refused);
    for target in [far,outside,friend]{assert_eq!(b.world.hp[target as usize],Fp::from_int(10000));}
    let summoned:Vec<_>=(before..b.world.len()).filter(|&v|b.world.op[v].as_ref().is_some_and(|o|b.ops[o.template as usize].char_id=="trap_258_rgcssm")).collect();
    assert_eq!(summoned.len(),1,"{:?}",b.refused);
    let token=summoned[0];let cell=crate::world::World::cell_of(b.world.pos[token]);
    assert_ne!(b.level.tile(cell).unwrap().passable_mask&1,0);assert_eq!(b.world.unit_meta[token].token_host,Some(u));
    assert!(!b.projectiles.iter().any(|p|p.spec.key=="projectile_enemy_dyjsww_s"));
    // The same authored impact in the other boss mode still deals damage,
    // but CheckUnitCurrentMode must suppress this ground summon.
    b.world.comp[u as usize].as_mut().unwrap().mode=1;
    let count=b.world.len();let hp=b.world.hp[first as usize];
    assert!(b.casting_start_plan(u,usize::MAX-15,Some(far),p.clone()));
    for _ in 0..300 {b.play_time+=b.dt;b.enemy_casting_tick(u);b.projectiles_tick();if b.world.hp[first as usize]<hp{break;}}
    assert!(b.world.hp[first as usize]<hp,"second-mode impact still runs: {:?}",b.refused);
    assert_eq!(b.world.len(),count,"second mode must not spawn the dormant trap");
    // TEXT trap_258_rgcssm SwitchAnimation "转化期间无敌"; authored duration=2s.
    let token=token as Uid;
    assert_eq!(b.world.comp[token as usize].as_ref().unwrap().mode,0);
    assert!(b.comp_trigger_ability(token,"SwitchAnimation"),"{:?}",b.refused);
    assert_ne!(b.world.abnormal[token as usize]&crate::buff::ABN_INVINCIBLE,0);
    for _ in 0..30 {b.frame+=1;b.play_time+=b.dt;b.common_clock_tick(token).unwrap();b.phase_native_coroutines();}
    assert_eq!(b.world.comp[token as usize].as_ref().unwrap().mode,0);
    assert_ne!(b.world.abnormal[token as usize]&crate::buff::ABN_INVINCIBLE,0);
    for _ in 0..15 {b.frame+=1;b.play_time+=b.dt;b.common_clock_tick(token).unwrap();b.phase_native_coroutines();}
    b.flush_finished_buffs_native(token);
    assert_eq!(b.world.abnormal[token as usize]&crate::buff::ABN_INVINCIBLE,0,"during Buff clears on finish");
    // The activated trap's subsequent summon is outside this slice. Its
    // missing Host must reject before publishing that partially hosted mode.
    assert_eq!(b.world.comp[token as usize].as_ref().unwrap().mode,0);
    assert!(b.refused.iter().any(|(_,r)|r.starts_with("mode 1 not installed:")),"{:?}",b.refused);
    assert!(!b.cast_skill_without_check(token,"text_unhosted_skill"));
    assert!(b.refused.iter().any(|(_,r)|r.starts_with("trap_258_rgcssm:sktok_rgcssm (")),"{:?}",b.refused);
}

#[test]
// TEXT enemy_1510_frstar2/enemy_2007_flwitch IceBurst "普通攻击和冰环均能造成法术伤害，且对目标施加寒冷效果"
fn ice_bursts_use_the_real_circle_targets_damage_cold_and_cast_cleanup() {
    for path in ["enemy_1510_frstar2/Modes/Default/Skills/IceBurst",
        "enemy_1510_frstar2/Modes/Reborn/Skills/IceBurst[Reborn]",
        "enemy_2007_flwitch/Skills/IceBurst"] {
        let (mut b,u,i,p)=field(path);
        let ally=unit(&mut b,Side::Ally,Cell{row:1,col:2});
        let friend=unit(&mut b,Side::Enemy,Cell{row:1,col:2});
        let far=unit(&mut b,Side::Ally,Cell{row:1,col:2});
        b.world.pos[far as usize].0+=Fp::from_int(100);
        let (dt,scale)=p.damage.unwrap();
        assert_eq!(dt,crate::data::DamageType::Magical);
        assert!(p.active.iter().any(|v|v.key=="e2c_cold"));
        assert!(!p.during.is_empty());
        assert!(b.casting_start(u,i,Some(ally)),"{:?}",b.refused);
        assert!(p.during.iter().flat_map(|d|&d.buffs).all(|cb|b.buffs.contains_enabled(u,&cb.key,Some(u))));
        pulse(&mut b,u,(p.pre_delay-Fp::from_data(0.01)).max(Fp::ZERO));
        assert_eq!(b.world.hp[ally as usize],Fp::from_int(10000));
        pulse(&mut b,u,p.pre_delay);
        assert!(((Fp::from_int(10000)-b.world.hp[ally as usize])-Fp::from_int(100).mul(scale)).abs()<Fp::from_data(0.002),"{path}: {:?}",b.refused);
        assert!(b.buffs.contains_enabled(ally,"e2c_cold",Some(u)),"{path}: {:?}",b.refused);
        assert_eq!(b.world.hp[friend as usize],Fp::from_int(10000));
        assert_eq!(b.world.hp[far as usize],Fp::from_int(10000));
        pulse(&mut b,u,p.duration+Fp::ONE);
        assert!(p.during.iter().flat_map(|d|&d.buffs).all(|cb|!b.buffs.contains_enabled(u,&cb.key,Some(u))));
        let cold=p.active.iter().find(|v|v.key=="e2c_cold").unwrap();
        b.dt=cold.life.expect("authored cold duration")+Fp::ONE;
        b.tick_buffs(ally);b.flush_finished_buffs_native(ally);
        assert!(!b.buffs.contains_enabled(ally,"e2c_cold",None));
    }
}

#[test]
// TEXT enemy_1510_frstar2 IceBurst.atk_scale "冰环法术对被冻结的目标伤害加倍"
fn both_frostnova_forms_double_damage_only_for_frozen_targets() {
    for path in ["enemy_1510_frstar2/Modes/Default/Skills/IceBurst",
        "enemy_1510_frstar2/Modes/Reborn/Skills/IceBurst[Reborn]"] {
        let (mut b,u,i,p)=field(path);
        let ordinary=unit(&mut b,Side::Ally,Cell{row:1,col:2});
        let frozen=unit(&mut b,Side::Ally,Cell{row:1,col:2});
        let mut frozen_buff=crate::buff::BuffSpec::simple("text_frozen",crate::buff::SourceKind::EnemyTalent,None,vec![]);
        frozen_buff.abnormal=crate::buff::ABN_FROZEN;
        frozen_buff.native_abnormal_flags=Ok(1<<16);
        frozen_buff.trigger_actions_known_empty=true;
        frozen_buff.native_ability_events_empty=true;
        let frozen_spec=b.buffs.register(frozen_buff);
        b.add_buff(frozen_spec,frozen,Some(u)).unwrap();
        assert!(b.casting_start(u,i,Some(ordinary)),"{:?}",b.refused);
        pulse(&mut b,u,p.pre_delay);
        let normal=Fp::from_int(10000)-b.world.hp[ordinary as usize];
        let doubled=Fp::from_int(10000)-b.world.hp[frozen as usize];
        assert!((doubled-normal.mul(Fp::from_int(2))).abs()<Fp::from_data(0.002),"{path} normal={normal:?} frozen={doubled:?}: {:?}",b.refused);
        b.enemy_casting_interrupt(u,Some(path));
        assert!(p.during.iter().flat_map(|d|&d.buffs).all(|cb|!b.buffs.contains_enabled(u,&cb.key,Some(u))));
    }
}

#[test]
// TEXT enemy_1104_lfkght AtkDesWeaken "使场上攻击力最高的我方单位攻击力大幅降低，持续一定时间"
fn global_weaken_selects_the_highest_hostile_attack_and_expires() {
    for key in ["enemy_1104_lfkght","enemy_1104_lfkght_2","enemy_1104_lfkght_3"] {
        let (mut b,u,i,p)=field(&format!("{key}/Skills/AtkDesWeaken"));
        let high=unit(&mut b,Side::Ally,Cell{row:1,col:2});
        let low=unit(&mut b,Side::Ally,Cell{row:1,col:2});
        let friend=unit(&mut b,Side::Enemy,Cell{row:1,col:2});
        b.world.pos[high as usize].0+=Fp::from_int(100);
        b.world.attrs[high as usize].raw[Attr::Atk.idx()]=Fp::from_int(200);
        b.world.attrs[high as usize].recompute(std::iter::empty());
        b.world.stats[high as usize]=crate::world::Stats::from_attrs(&b.world.attrs[high as usize]);
        assert!(b.casting_start(u,i,Some(high)),"{:?}",b.refused);
        pulse(&mut b,u,p.pre_delay);
        assert!(b.world.attrs[high as usize].get(Attr::Atk)<Fp::from_int(200),"{:?}",b.refused);
        assert_eq!(b.world.attrs[low as usize].get(Attr::Atk),Fp::from_int(100));
        assert_eq!(b.world.attrs[friend as usize].get(Attr::Atk),Fp::from_int(100));
        let cb=p.active.iter().find(|b|b.key=="lfkght_s[weaken]").unwrap();
        let (_,_,value)=cb.mods.iter().find(|(a,_,_)|*a==Attr::Atk).unwrap();
        assert!((b.world.attrs[high as usize].get(Attr::Atk)-Fp::from_int(200).mul(crate::attributes::process_final_scaler(*value))).abs()<Fp::from_data(0.001),"{key} actual={:?} mods={:?}",b.world.attrs[high as usize].get(Attr::Atk),cb.mods);
        b.dt=cb.life.expect("table duration")+Fp::ONE;b.tick_buffs(high);b.flush_finished_buffs_native(high);
        assert_eq!(b.world.attrs[high as usize].get(Attr::Atk),Fp::from_int(200));
    }
}

#[test]
// TEXT enemy_10075_mpwrj Boom "周围存在干员时立即自爆，对周围造成大量法术伤害"
fn boom_uses_authored_trigger_and_circle_instead_of_arbitrary_target() {
    let (mut b,u,i,p)=field("enemy_10075_mpwrj/Modes/Default/Body/Skills/Boom");
    let friend=unit(&mut b,Side::Enemy,Cell{row:1,col:2});
    let selector=p.trigger.as_ref().expect("real proximity trigger");
    assert!(b.find_selector_targets_rng(u,u,selector,&[]).unwrap().is_empty());
    let ally=unit(&mut b,Side::Ally,Cell{row:1,col:2});
    let far=unit(&mut b,Side::Ally,Cell{row:1,col:2});
    b.world.pos[far as usize].0+=Fp::from_int(100);
    assert_eq!(b.find_selector_targets_rng(u,u,selector,&[]).unwrap(),vec![ally]);
    assert!(b.casting_start(u,i,Some(ally)),"{:?}",b.refused);
    pulse(&mut b,u,p.pre_delay);
    assert!(b.world.hp[ally as usize]<Fp::from_int(10000),"{:?}",b.refused);
    assert_eq!(b.world.hp[friend as usize],Fp::from_int(10000));
    assert_eq!(b.world.hp[far as usize],Fp::from_int(10000));
    pulse(&mut b,u,p.duration+Fp::ONE);
    assert!(!b.world.alive[u as usize],"self-destruct must finish its owner: {:?}",b.refused);
}

#[test]
// TEXT enemy_2017_csphts Aoe "会使用技能对周围造成物理伤害，额外造成神经损伤"
fn phantom_area_delivers_physical_packet_and_neural_payload_only_inside() {
    let (mut b,u,i,p)=field("enemy_2017_csphts/Skills/Aoe");
    let ally=unit(&mut b,Side::Ally,Cell{row:1,col:2});
    let far=unit(&mut b,Side::Ally,Cell{row:1,col:2});
    b.world.pos[far as usize].0+=Fp::from_int(100);
    assert_eq!(p.damage.unwrap().0,crate::data::DamageType::Physical);
    assert!(p.element.is_some());
    assert!(b.casting_start(u,i,Some(ally)),"{:?}",b.refused);
    pulse(&mut b,u,p.pre_delay);
    assert!(b.world.hp[ally as usize]<Fp::from_int(10000),"{:?}",b.refused);
    assert_eq!(b.world.hp[far as usize],Fp::from_int(10000));
    assert!(b.world.element[ally as usize].bar[1]>Fp::ZERO,"{:?}",b.refused);
    assert_eq!(b.world.element[far as usize].bar[1],Fp::ZERO);
}

#[test]
// TEXT enemy_1185_nmekgt Backstab "对所有身后一格没有视野的干员造成物理伤害"
fn backstab_checks_each_targets_rear_tile_and_deployment_direction() {
    for key in ["enemy_1185_nmekgt","enemy_1185_nmekgt_2","enemy_1185_nmekgt_3"] {
        let (mut b,u,i,p)=field(&format!("{key}/Skill/Backstab"));
        let blind=unit(&mut b,Side::Ally,Cell{row:1,col:2});
        let seeing=unit(&mut b,Side::Ally,Cell{row:2,col:2});
        let friend=unit(&mut b,Side::Enemy,Cell{row:1,col:2});
        for target in [blind,seeing]{b.world.native_facing[target as usize].body_direction=crate::facing::Direction::Right;}
        let idx=(b.level.width+1)as usize;b.level.tiles[idx].advanced_buildable_mask=8;
        let idx=(2*b.level.width+1)as usize;b.level.tiles[idx].advanced_buildable_mask=1;
        let s=p.selector.as_ref().unwrap();
        assert_eq!(b.find_selector_targets_rng(u,u,s,&[]).unwrap(),vec![blind]);
        b.world.native_facing[blind as usize].body_direction=crate::facing::Direction::Left;
        assert!(b.find_selector_targets_rng(u,u,s,&[]).unwrap().is_empty());
        b.world.native_facing[blind as usize].body_direction=crate::facing::Direction::Right;
        assert!(b.casting_start(u,i,Some(blind)),"{:?}",b.refused);
        pulse(&mut b,u,p.pre_delay);
        let damage=Fp::from_int(100).mul(p.damage.unwrap().1);
        assert!(((Fp::from_int(10000)-b.world.hp[blind as usize])-damage).abs()<Fp::from_data(0.002),"{key}: {:?}",b.refused);
        for target in [seeing,friend]{assert_eq!(b.world.hp[target as usize],Fp::from_int(10000));}
    }
}

#[test]
// TEXT enemy_1342_frtuna Fire.selector "携带弹药时变为远程攻击并造成高额物理伤害"
fn fire_random_selector_uses_snapshot_rng_and_real_trigger_target() {
    let mut sequences=Vec::new();
    for _ in 0..2 {
        let (mut b,u,i,p)=field("enemy_1342_frtuna/Modes/Default/Body/Skills/Fire");
        let a=unit(&mut b,Side::Ally,Cell{row:1,col:2});
        let c=unit(&mut b,Side::Ally,Cell{row:1,col:2});
        let friend=unit(&mut b,Side::Enemy,Cell{row:1,col:2});
        let far=unit(&mut b,Side::Ally,Cell{row:1,col:2});b.world.pos[far as usize].0+=Fp::from_int(100);
        let s=p.trigger.as_ref().unwrap();
        let sequence:Vec<_>=(0..24).map(|_|{
            let targets=b.find_selector_targets_rng(u,u,s,&[]).unwrap();
            assert_eq!(targets.len(),1);assert!([a,c].contains(&targets[0]));targets[0]
        }).collect();
        assert!(sequence.contains(&a)&&sequence.contains(&c));sequences.push(sequence);
        b.enemy_casting_tick(u);
        let cast=b.enemy_casting_held.casts.get(&(u,i)).expect("automatic Fire trigger starts its own cast");
        let selected=cast.target.unwrap();assert!([a,c].contains(&selected));
        pulse(&mut b,u,p.pre_delay);
        for _ in 0..80 {b.projectiles_tick();}
        assert!(b.world.hp[selected as usize]<Fp::from_int(10000),"{:?}",b.refused);
        assert_eq!(b.world.hp[friend as usize],Fp::from_int(10000));
        assert_eq!(b.world.hp[far as usize],Fp::from_int(10000));
    }
    assert_eq!(sequences[0],sequences[1]);
}

#[test]
// TEXT enemy_10123_uareap SkyProjectile "发射数枚飞弹造成范围伤害"
fn sky_projectiles_exclude_successful_targets_and_reset_when_pool_exhausted() {
    for key in ["enemy_10123_uareap","enemy_10123_uareap_2"] {
        let (mut b,u,i,p)=field(&format!("{key}/Modes/Default/Body/Skills/SkyProjectile"));
        let a=unit(&mut b,Side::Ally,Cell{row:1,col:2});
        let c=unit(&mut b,Side::Ally,Cell{row:1,col:2});
        let friend=unit(&mut b,Side::Enemy,Cell{row:1,col:2});
        let shot=p.children.iter().find(|p|p.class=="MultiRangedAttack").unwrap();
        let s=shot.selector.as_ref().unwrap();
        assert!(b.enemy_casting_held.selector_succeeded.is_empty());
        b.find_selector_targets_rng(u,u,s,&[]).unwrap();
        assert!(b.enemy_casting_held.selector_succeeded.is_empty(),"readiness never counts as success");
        assert!(b.casting_start(u,i,Some(a)),"{:?}",b.refused);
        let start=p.children[0].duration;
        pulse(&mut b,u,start+shot.pre_delay);
        let success=b.enemy_casting_held.selector_succeeded.get(&(u,s.range_path.clone())).unwrap().clone();
        assert_eq!(success.len(),1);
        let next=b.find_selector_targets_rng(u,u,s,&[]).unwrap();
        assert_eq!(next.len(),1);assert!(!success.contains(&next[0]));assert_ne!(next[0],friend);
        pulse(&mut b,u,start+shot.pre_delay+shot.hit_interval);
        let emitted:Vec<_>=b.sink.0.iter().filter(|e|e.kind==Kind::ProjectileEmit).filter_map(|e|e.dst.map(|d|d.uid)).collect();
        assert!(emitted.len()>=2,"{key}: {:?}",b.refused);assert_ne!(emitted[0],emitted[1]);
        assert!(emitted.iter().all(|v|[a,c].contains(v)));
        assert!(!b.find_selector_targets_rng(u,u,s,&[]).unwrap().is_empty(),"pool exhaustion retries eligible targets");
        let delay=shot.special.as_ref().unwrap().flight_time.unwrap();
        b.play_time=start+shot.pre_delay+delay-Fp::from_data(0.001);b.projectiles_tick();
        assert_eq!(b.world.hp[a as usize],Fp::from_int(10000));
        b.play_time=start+shot.pre_delay+delay;b.projectiles_tick();
        let amount=Fp::from_int(100).mul(shot.damage.unwrap().1);
        assert!(((Fp::from_int(10000)-b.world.hp[a as usize])-amount).abs()<Fp::from_data(0.002),"{key}: {:?}",b.refused);
        assert_eq!(b.world.hp[a as usize],b.world.hp[c as usize],"the first missile splashes both nearby hostiles");
        assert_eq!(b.world.hp[friend as usize],Fp::from_int(10000));
        b.enemy_casting_interrupt(u,Some(&p.path));
        assert!(b.enemy_casting_held.selector_succeeded.is_empty());
    }
}

#[test]
// TEXT enemy_2092_skzamy AOEAttack/AOEAttackInit "对周围最多7个目标造成一次真实伤害"
fn both_amiy_area_skills_keep_taunt_order_and_seven_actual_targets() {
    for path in ["enemy_2092_skzamy/Modes/s4/Body/Skills/AOEAttack","enemy_2092_skzamy/Modes/s4/Body/Skills/AOEAttackInit"] {
        let (mut b,u,i,p)=field(path);
        let allies:Vec<_>=(0..8).map(|_|unit(&mut b,Side::Ally,Cell{row:1,col:2})).collect();
        let friend=unit(&mut b,Side::Enemy,Cell{row:1,col:2});
        let high=allies[7];b.world.attrs[high as usize].raw[Attr::TauntLevel.idx()]=Fp::from_int(2);
        b.world.attrs[high as usize].recompute(std::iter::empty());
        let s=p.selector.as_ref().unwrap();assert_eq!(s.max,7);
        let targets=b.find_selector_targets_rng(u,u,s,&[]).unwrap();
        assert_eq!(targets.len(),7);assert_eq!(targets[0],high);assert!(!targets.contains(&friend));
        assert_eq!(p.damage.unwrap().0,crate::data::DamageType::True);
        assert!(b.casting_start(u,i,Some(high)),"{:?}",b.refused);pulse(&mut b,u,p.pre_delay);
        let emitted:Vec<_>=b.sink.0.iter().filter(|e|e.kind==Kind::ProjectileEmit).filter_map(|e|e.dst.map(|d|d.uid)).collect();
        assert_eq!(emitted,targets,"{path}: {:?}",b.refused);
        for _ in 0..80 {b.projectiles_tick();}
        assert_eq!(allies.iter().filter(|&&a|b.world.hp[a as usize]<Fp::from_int(10000)).count(),7);
        assert_eq!(b.world.hp[friend as usize],Fp::from_int(10000));
    }
}

}
