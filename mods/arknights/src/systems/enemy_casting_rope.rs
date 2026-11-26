//! [STUB Act33Side rope] Damage reaches actual connected Characters and
//! ordinary elemental bars; detached/dead units are excluded.
//! (AOEElementDamage: `systems/enemy_element_block_nodes.rs`, A6 g9c.)
use crate::{battle::Battle, enemy_casting_rope::Plan, event::Sink, fp::Fp,
    nodes::Role, systems::nodes::Ctx, world::{Uid,World}};

fn rope_touch(a:(Fp,Fp),b:(Fp,Fp),previous:(Fp,Fp),current:(Fp,Fp),radius:Fp)->bool{
    let to_f=|p:(Fp,Fp)|(p.0.to_f64(),p.1.to_f64());
    let (a,b,p,q)=(to_f(a),to_f(b),to_f(previous),to_f(current));
    let near=|p:(f64,f64)|{
        let d=(b.0-a.0,b.1-a.1);let l=d.0*d.0+d.1*d.1;
        let t=if l>0.{((p.0-a.0)*d.0+(p.1-a.1)*d.1)/l}else{0.}.clamp(0.,1.);
        let delta=(p.0-a.0-t*d.0,p.1-a.1-t*d.1);
        delta.0*delta.0+delta.1*delta.1<=radius.to_f64()*radius.to_f64()
    };
    if near(q){return true;}
    // 假设：a frame's actual movement segment also counts as contact, so a
    // fast enemy cannot skip a stationary chain between ordinary ticks.
    let cross=|u:(f64,f64),v:(f64,f64)|u.0*v.1-u.1*v.0;
    let r=(b.0-a.0,b.1-a.1);let s=(q.0-p.0,q.1-p.1);let d=cross(r,s);
    if d.abs()<1e-12{return false;}
    let v=(p.0-a.0,p.1-a.1);let t=cross(v,s)/d;let u=cross(v,r)/d;
    (0.0..=1.0).contains(&t)&&(0.0..=1.0).contains(&u)
}
impl<S:Sink> Battle<S> {
    fn casting_rope_requested(&self)->bool{
        self.level.global_env_runes.iter().any(|r|r["blackboard"].as_array().is_some_and(|bb|bb.iter().any(|v|v["key"]=="key"&&v["valueStr"]==crate::enemy_casting_rope::ENV_KEY)))
    }
    /// [STUB Act33SideManager.Init] Read the actual manager asset and range
    /// table before ordinary deployment can form a stable chain.
    pub(crate) fn init_casting_rope_environment(&mut self,key:&str,data:&crate::data::GameData)->Result<bool,String>{
        let Some(config)=crate::enemy_casting_rope::config(key,data)?else{return Ok(false);};
        if self.enemy_casting_ropes.config.is_some(){return Err("Act33SideManager duplicate initialization".into());}
        let board:Vec<_>=self.level.global_env_runes.iter().filter(|r|r["blackboard"].as_array().is_some_and(|b|b.iter().any(|v|v["key"]=="key"&&v["valueStr"]==key)))
            .flat_map(|r|r["blackboard"].as_array().into_iter().flatten()).filter_map(|v|Some((v["key"].as_str()?.to_string(),v["value"].as_f64()?))).collect();
        let bb=|key:&str|board.iter().find(|(k,_)|k.eq_ignore_ascii_case(key)).map(|(_,v)|*v);
        bb(&config.break_buff.duration_key).filter(|n|n.is_finite()&&*n>0.).ok_or("Act33SideManager break-rope stun_duration missing")?;
        let mut enemy_specs=vec![];
        for raw in &config.enemy_buffs {
            let bound=crate::component::bind_buff(raw,&bb,true,true)?.ok_or("rope enemy effect unexpectedly empty")?;
            let spec=super::components::spec_of(&bound,crate::buff::SourceKind::Rune,&mut self.programs);
            enemy_specs.push(self.buffs.register(spec));
        }
        let bound=crate::component::bind_buff(&config.break_buff,&bb,false,true)?.ok_or("rope break check unexpectedly empty")?;
        let spec=super::components::spec_of(&bound,crate::buff::SourceKind::Rune,&mut self.programs);
        self.enemy_casting_ropes.break_spec=Some(self.buffs.register(spec));
        self.enemy_casting_ropes.enemy_specs=enemy_specs;
        self.enemy_casting_ropes.config=Some(config);
        Ok(true)
    }
    fn casting_rope_eligible(&self,uid:Uid)->bool{
        let Some(config)=&self.enemy_casting_ropes.config else{return false;};
        if !self.casting_rope_char(uid)||self.world.side[uid as usize]!=crate::event::Side::Ally{return false;}
        let Some(op)=self.world.op[uid as usize].as_ref()else{return false;};
        let Some(template)=self.ops.get(op.template as usize)else{return false;};
        let Some(profession)=crate::nodes::source_profession_bit(&template.profession)else{return false;};
        profession&config.profession_mask!=0 && config.motion_mask&(1i64<<(self.world.motion[uid as usize].mode&31))!=0
    }
    fn casting_rope_count(&self,uid:Uid)->usize{
        self.enemy_casting_ropes.edges.iter().filter(|&&(a,b)|a==uid||b==uid).count()
    }
    fn casting_rope_in_range(&self,centre:Uid,target:Uid)->bool{
        let Some(config)=&self.enemy_casting_ropes.config else{return false;};
        let a=self.world.op[centre as usize].as_ref().map(|o|o.tile).unwrap_or_else(||World::cell_of(self.world.pos[centre as usize]));
        let b=self.world.op[target as usize].as_ref().map(|o|o.tile).unwrap_or_else(||World::cell_of(self.world.pos[target as usize]));
        config.range.contains(&(b.row-a.row,b.col-a.col))
    }
    /// [STUB Act33SideManager.CreateRopeOnCharacterBorn] The text permits
    /// nearby deployed Characters to pass a stable chain. _rangeId and
    /// _ropeMaxCnt bound the literal ordinary producer for every Character.
    pub(crate) fn casting_rope_on_deploy(&mut self,uid:Uid){
        if self.casting_rope_requested()&&self.enemy_casting_ropes.config.is_none(){
            self.refuse(crate::backend::Mech::Component,"Act33SideManager requested but its actual range/capacity producer was not initialized".into());return;
        }
        if !self.casting_rope_eligible(uid)||!self.enemy_casting_ropes.born.insert(uid){return;}
        let max=self.enemy_casting_ropes.config.as_ref().unwrap().max_links;
        let mut candidates:Vec<_>=self.world.registered_units.iter().copied().filter(|&other|other!=uid
            &&self.enemy_casting_ropes.born.contains(&other)&&self.casting_rope_eligible(other)
            &&self.casting_rope_count(other)<max&&self.casting_rope_in_range(uid,other)).collect();
        // 假设：the description does not specify tie-breaking; prefer the
        // fewest existing connections, then nearest and earliest deployment.
        candidates.sort_by_key(|&u|(self.casting_rope_count(u),crate::route::distance(self.world.pos[uid as usize],self.world.pos[u as usize]),
            self.world.op[u as usize].as_ref().map(|o|o.deploy_seq).unwrap_or(u)));
        for other in candidates {
            if self.casting_rope_count(uid)>=max{break;}
            self.enemy_casting_ropes.connect(uid,other);
        }
        self.casting_rope_refresh_break_checks();
    }
    /// [STUB Act33SideManager.RefreshRopeAndTiles] A removed endpoint cannot
    /// carry its former rope to a newly deployed unit which reuses the tile.
    pub(crate) fn casting_rope_on_leave(&mut self,uid:Uid){
        self.enemy_casting_ropes.edges.retain(|&(a,b)|a!=uid&&b!=uid);
        self.enemy_casting_ropes.born.remove(&uid);
        self.casting_rope_refresh_break_checks();
    }
    pub(crate) fn casting_rope_tick(&mut self){
        if self.enemy_casting_ropes.config.is_none(){return;}
        let gone:Vec<_>=self.enemy_casting_ropes.born.iter().copied().filter(|&uid|!self.casting_rope_eligible(uid)).collect();
        for uid in gone{self.casting_rope_on_leave(uid);}
        let born:Vec<_>=self.world.registered_units.iter().copied().filter(|&uid|self.casting_rope_eligible(uid)&&!self.enemy_casting_ropes.born.contains(&uid)).collect();
        for uid in born{self.casting_rope_on_deploy(uid);}
        self.casting_rope_refresh_break_checks();
        if let Err(why)=self.casting_rope_contacts_tick(){self.refuse(crate::backend::Mech::Component,format!("[STUB rope contact] {why}"));}
    }
    fn casting_rope_refresh_break_checks(&mut self){
        let Some(spec)=self.enemy_casting_ropes.break_spec else{return;};
        let owners:Vec<_>=self.enemy_casting_ropes.born.iter().copied().filter(|&uid|self.casting_rope_eligible(uid)
            &&self.world.op[uid as usize].as_ref().is_some_and(|o|self.level.tile(o.tile).is_some_and(|t|matches!(t.key.as_str(),"tile_merope"|"tile_rarope")))).collect();
        for uid in owners {
            let existing=self.buffs.by_owner.get(uid as usize).into_iter().flatten().copied().find(|&id|{
                let i=self.buffs.insts[id as usize];!i.finished&&i.spec==spec
            });
            if self.casting_rope_count(uid)==0 {
                if existing.is_none(){self.add_buff(spec,uid,None);}
            }else if let Some(existing)=existing {
                self.run_buff_graph(existing,crate::nodes::Ev::BuffTrigger);
            }
        }
    }
    fn casting_rope_contacts_tick(&mut self)->Result<(),String>{
        let config=self.enemy_casting_ropes.config.as_ref().ok_or("rope contact manager missing")?.clone();
        let enemies:Vec<_>=self.world.registered_units.iter().copied().filter(|&u|self.world.alive[u as usize]
            &&!self.world.disappeared[u as usize]&&self.world.side[u as usize]==crate::event::Side::Enemy
            &&self.world.enemy[u as usize].is_some()).collect();
        for enemy in enemies {
            if !self.enemy_casting_ropes.initialized_enemies.contains(&enemy){
                for spec in self.enemy_casting_ropes.enemy_specs.clone(){
                    self.add_buff(spec,enemy,None).ok_or("rope env enemy Buff insertion failed")?;
                }
                self.enemy_casting_ropes.initialized_enemies.insert(enemy);
            }
            let pos=self.world.pos[enemy as usize];
            let previous=self.enemy_casting_ropes.previous_positions.insert(enemy,pos).unwrap_or(pos);
            let edges=self.enemy_casting_ropes.edges.clone();
            for (a,b) in edges {
                if !self.casting_rope_char(a)||!self.casting_rope_char(b){continue;}
                // Actual HitBehaviour options: ENEMY, ALL, DEFAULT,
                // ignoreTargetFree=true, ignoreAllyTargetFree=false.
                if !self.passes(a,enemy,crate::component::TargetFilter{same_side:false,side_any:false,motion:3,category:1,tf:false,atf:true, selective: None }){continue;}
                let start=self.world.pos[a as usize];let end=self.world.pos[b as usize];
                if !rope_touch(start,end,previous,pos,config.hit_radius){continue;}
                self.enemy_casting_ropes.active_edge=Some((a,b));
                // [STUB ProjectileActionBehaviour] Exact hit action order:
                // trigger damage/slow, extend.24s contact marker, then cut.
                // Pure audio/graphic events are skipped; Buff graphs retain
                // all actual conditions and combat actions.
                for key in ["enemy_rope_trigger_buff","enemy_rope_flag[extend]","enemy_mmfarm_cut_rope[trigger]"]{
                    let buffs:Vec<_>=self.buffs.by_owner.get(enemy as usize).into_iter().flatten().copied().filter(|&id|{
                        let i=self.buffs.insts[id as usize];!i.finished&&i.enabled&&self.buffs.specs[i.spec as usize].key==key
                    }).collect();
                    for id in buffs {
                        let epoch=self.node_refusal_epoch;
                        self.run_buff_graph(id,crate::nodes::Ev::BuffTrigger);
                        if self.node_refusal_epoch!=epoch {self.enemy_casting_ropes.active_edge=None;return Err(format!("rope hit {key} callback refused"));}
                    }
                }
                self.enemy_casting_ropes.active_edge=None;
            }
        }
        Ok(())
    }
    /// [STUB Act33SideRopeTileBuildableChecker] The authored接驳地块 text:
    /// a nearby actual Character with a spare rope must supply the tile.
    pub(crate) fn casting_rope_tile_deployable(&self,cell:crate::data::Cell)->Result<bool,String>{
        let Some(tile)=self.level.tile(cell)else{return Ok(false);};
        if !matches!(tile.key.as_str(),"tile_merope"|"tile_rarope"){return Ok(true);}
        let config=self.enemy_casting_ropes.config.as_ref().ok_or("rope junction tile without its actual Act33SideManager")?;
        Ok(self.enemy_casting_ropes.born.iter().copied().any(|uid|self.casting_rope_eligible(uid)&&self.casting_rope_count(uid)<config.max_links
            &&{let p=self.world.op[uid as usize].as_ref().unwrap().tile;config.range.contains(&(cell.row-p.row,cell.col-p.col))}))
    }
    fn casting_rope_char(&self, uid:Uid)->bool {
        self.world.alive.get(uid as usize).copied().unwrap_or(false)
            && !self.world.disappeared[uid as usize]
            && self.world.unit_meta[uid as usize].native_kind=="Character"
    }
    fn casting_rope_group(&self, root:Uid)->Vec<Uid> {
        if !self.casting_rope_char(root){return vec![];}
        let edges=self.enemy_casting_ropes.edges.clone();
        let mut group=vec![root];
        let mut cursor=0;
        while cursor<group.len(){
            let u=group[cursor];cursor+=1;
            for &(a,b) in &edges {
                let next=if a==u{Some(b)}else if b==u{Some(a)}else{None};
                if let Some(next)=next.filter(|n|self.casting_rope_char(*n)&&!group.contains(n)){group.push(next);}
            }
        }
        group
    }
    fn casting_rope_execute(&mut self,cx:&Ctx,p:&Plan)->Result<bool,String>{
        if matches!(p,Plan::Collect{..}|Plan::Burn{..})&&self.casting_rope_requested()&&self.enemy_casting_ropes.config.is_none(){
            return Err("Act33SideManager active rune has no initialized rope connection producer".into());
        }
        match p {
            Plan::Count{target,cmp,value}=>{
                let Some(uid)=self.node_role(cx,*target)else{return Ok(false);};
                Ok(cmp.test(Fp::from_int(self.casting_rope_count(uid) as i64),Fp::from_int(*value)))
            },
            Plan::Cut=>{
                let (a,b)=self.enemy_casting_ropes.active_edge.ok_or("CutRopeBySource requires the actual rope hit projectile endpoints")?;
                self.enemy_casting_ropes.disconnect(a,b);self.casting_rope_refresh_break_checks();Ok(true)
            },
            Plan::Collect{target}=>{
                let Some(root)=self.node_role(cx,*target)else{return Ok(false);};
                Ok(self.casting_rope_group(root).len()>1)
            },
            Plan::Burn{source,damage,element}=>{
                let (Some(source),Some(root))=(self.node_role(cx,*source),self.node_role(cx,Role::BuffOwner))else{return Ok(false);};
                // 假设：recollect at each pulse so destroyed ropes and departed
                // Characters stop receiving the channel immediately.
                let group=self.casting_rope_group(root);
                for target in group {
                    if let Some((dtype,value))=damage {
                        self.node_damage(super::damage::NodePacket{src:Some(source),at:target,dst:target,atk:*value,dtype:*dtype,
                            attack_type:Some(crate::damage_context::SourceAttackType::BUFF),calc:false,skip:false,unhurtable:true,ignore_for_sp:false});
                    }
                    if let Some((kind,value))=element {self.element_add(source,target,*kind,*value,Fp::ONE);}
                }
                Ok(true)
            },
        }
    }
    pub(crate) fn run_casting_rope_op(&mut self,cx:&Ctx,p:&Plan)->bool{
        match self.casting_rope_execute(cx,p){Ok(v)=>v,Err(why)=>{self.refuse(crate::backend::Mech::Component,format!("[STUB casting rope] {why}"));false}}
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{attributes::{Attr,AttrSet,N_ATTR},buff::{BuffSpec,SourceKind},event::{NullSink,Side},enemy_casting_rope::compile};
    fn field()->Battle<NullSink>{Battle::new(crate::c10e_tests::data().unwrap(),&crate::c13_tests::basic(),NullSink,false).unwrap()}
    fn unit(b:&mut Battle<NullSink>,side:Side,x:i64,character:bool)->Uid{
        let mut raw=[Fp::ZERO;N_ATTR];raw[Attr::MaxHp.idx()]=Fp::from_int(1000);raw[Attr::Atk.idx()]=Fp::from_int(100);
        let uid=b.world.spawn(side,1,(Fp::from_int(x),Fp::ONE),AttrSet::new(raw));b.buffs.ensure_owner(uid);
        b.world.unit_meta[uid as usize].native_kind=if character{"Character"}else{"Enemy"};uid
    }
    fn context(b:&mut Battle<NullSink>,owner:Uid,source:Uid)->Ctx{
        let spec=b.buffs.register(BuffSpec::simple("rope_text_parent",SourceKind::EnemyTalent,None,vec![]));
        let buff=b.add_buff(spec,owner,Some(source)).unwrap();Ctx{buff:Some(buff),source:Some(source),target:Some(owner),..Default::default()}
    }
    #[test]
    // TEXT Act33SideManager x-2/_ropeMaxCnt "周围有其他干员传递稳固铁链": the real env rune enables deployment-created links, caps both endpoints at2, and ordinary withdrawal/death removes them before subsequent burning.
    fn actual_environment_and_ordinary_deploy_and_finish_produce_the_burn_group(){
        use crate::{data::Cell,snapshot::Direction};
        let mut b=field();b.deploy_queue.clear();
        b.level.global_env_runes=vec![serde_json::json!({"key":"env_system_new","blackboard":[
            {"key":"key","valueStr":"env_012_act33side"},{"key":"stun_duration","value":10.} ]})];
        b.init_environment_systems(crate::c10e_tests::data().unwrap());
        let config=b.enemy_casting_ropes.config.as_ref().expect("ordinary env rune initializes its actual manager");
        assert_eq!(config.max_links,2);assert_eq!(config.profession_mask,639);
        assert_eq!(config.range,crate::c10e_tests::data().unwrap().range_grids("x-2").unwrap());
        let a=b.deploy_squad_unit(0,Cell{row:0,col:0},Direction::Right,0);
        assert!(b.enemy_casting_ropes.edges.is_empty());
        let c=b.deploy_squad_unit(1,Cell{row:0,col:1},Direction::Right,0);
        let d=b.deploy_squad_unit(2,Cell{row:0,col:2},Direction::Right,0);
        let far=b.deploy_squad_unit(3,Cell{row:0,col:6},Direction::Right,0);
        assert_eq!(b.casting_rope_group(a).len(),3);assert!(!b.casting_rope_group(a).contains(&far));
        for u in [a,c,d]{assert_eq!(b.casting_rope_count(u),2);}
        let source=unit(&mut b,Side::Enemy,0,false);let cx=context(&mut b,a,source);
        let ep=compile("Act33SideBurnCharactersWithRope",&serde_json::json!({"_sourceType":"BUFF_SOURCE","_damageType":"NONE","_elementDamageType":"FIRE","_isFixedEpDamage":true,"_fixedEpDamageKey":"dot_ep_value"}),&|k|(k=="dot_ep_value").then_some(80.),&|_|None).unwrap();
        assert!(b.run_casting_rope_op(&cx,&ep));
        for u in [a,c,d]{assert_eq!(b.world.element[u as usize].bar[3],Fp::from_int(80));}
        assert_eq!(b.world.element[far as usize].bar[3],Fp::ZERO);
        b.finish_unit(d,None,"withdraw");
        assert!(b.enemy_casting_ropes.edges.iter().all(|&(x,y)|x!=d&&y!=d));
        assert_eq!(b.casting_rope_group(a).len(),2);
        b.world.alive[c as usize]=false;b.casting_rope_tick();
        assert_eq!(b.casting_rope_group(a),vec![a]);
        assert!(b.enemy_casting_ropes.edges.is_empty());
    }
    #[test]
    // TEXT Act33SideManager env_system_new "稳固铁链": ordinary deployments do not invent stable chains when their actual environment is absent.
    fn absent_environment_does_not_create_a_global_rope_network(){
        use crate::{data::Cell,snapshot::Direction};
        let mut b=field();b.deploy_queue.clear();
        let a=b.deploy_squad_unit(0,Cell{row:0,col:0},Direction::Right,0);
        let c=b.deploy_squad_unit(1,Cell{row:0,col:1},Direction::Right,0);
        b.casting_rope_tick();assert!(b.enemy_casting_ropes.edges.is_empty());
        assert_eq!(b.casting_rope_group(a),vec![a]);assert_eq!(b.casting_rope_group(c),vec![c]);
    }
    #[test]
    // TEXT Act33SideManager sluggish/stun_duration "触碰稳固锁链的敌人停顿；接驳干员失去锁链时眩晕": original env actions apply3s sluggish once while contact is marked; a disconnected junction Character is stunned10s and reconnecting removes the derived stun.
    fn ordinary_rope_contact_uses_original_enemy_buffs_and_break_check_lifecycle(){
        use crate::{data::Cell,snapshot::Direction};
        let mut b=field();b.deploy_queue.clear();
        b.level.global_env_runes=vec![serde_json::json!({"key":"env_system_new","blackboard":[
            {"key":"key","valueStr":"env_012_act33side"},{"key":"stun_duration","value":10.} ]})];
        b.init_environment_systems(crate::c10e_tests::data().unwrap());
        let a=b.deploy_squad_unit(0,Cell{row:1,col:1},Direction::Right,0);
        let junction=Cell{row:1,col:3};let index=(junction.row*b.level.width+junction.col)as usize;
        b.level.tiles[index].key="tile_rarope".into();
        let c=b.deploy_squad_unit(1,junction,Direction::Right,0);
        assert!(b.casting_rope_group(a).contains(&c));
        let enemy=b.world.len()as Uid;
        let line_y=b.world.pos[a as usize].1;let middle_x=(b.world.pos[a as usize].0+b.world.pos[c as usize].0).div(Fp::from_int(2));
        b.spawn_at(0,0,(middle_x,line_y+Fp::ONE),0,Fp::ZERO,Fp::ZERO,(0,0,0),None);
        // Contact starts after birth: native NONE (2) is outside the
        // authored WALK|FLY mask. Use the ordinary ground-mode transition.
        assert!(b.change_motion_mode(enemy,0,false));
        b.casting_rope_tick();assert!(!b.buffs.contains_enabled(enemy,"sluggish",None));
        b.world.pos[enemy as usize]=(middle_x,line_y-Fp::ONE);
        b.casting_rope_tick();assert!(b.buffs.contains_enabled(enemy,"sluggish",None),"refused={:?}; edges={:?}; sides={:?}; category={}; motion={}; touch={}; buffs={:?}",b.refused,b.enemy_casting_ropes.edges,(b.world.side[a as usize],b.world.side[enemy as usize]),b.unit_category(enemy),b.changeable_motion_mode(enemy),rope_touch(b.world.pos[a as usize],b.world.pos[c as usize],(middle_x,line_y+Fp::ONE),b.world.pos[enemy as usize],Fp::from_data(0.25)),
            b.buffs.by_owner.get(enemy as usize).map(|ids|ids.iter().map(|&id|{let i=b.buffs.insts[id as usize];let s=&b.buffs.specs[i.spec as usize];(id,s.key.clone(),i.enabled,i.finished,i.remaining,s.graph.as_ref().map(|g|g.events.len()))}).collect::<Vec<_>>()));
        assert_eq!(b.world.abnormal[enemy as usize]&crate::buff::ABN_STUNNED,0,"the enemy receives the authored sluggish, not the Character's break-rope stun");
        let slow=b.buffs.by_owner[enemy as usize].iter().copied().find(|&id|{let i=b.buffs.insts[id as usize];!i.finished&&b.buffs.specs[i.spec as usize].key=="sluggish"}).unwrap();
        assert_eq!(b.buffs.insts[slow as usize].remaining,Some(Fp::from_int(3)));
        b.world.pos[enemy as usize]=(middle_x,line_y);b.play_time+=b.dt;b.tick_buffs(enemy);
        let remaining=b.buffs.insts[slow as usize].remaining;b.casting_rope_tick();
        assert_eq!(b.buffs.insts[slow as usize].remaining,remaining,"enabled contact marker must prevent refreshing sluggish each tick");
        b.finish_unit(a,None,"withdraw");
        assert!(b.enemy_casting_ropes.edges.is_empty());
        assert_ne!(b.world.abnormal[c as usize]&crate::buff::ABN_STUNNED,0);
        let stun=b.buffs.by_owner[c as usize].iter().copied().find(|&id|{let i=b.buffs.insts[id as usize];!i.finished&&b.buffs.specs[i.spec as usize].key=="act33side_stun"}).unwrap();
        assert_eq!(b.buffs.insts[stun as usize].remaining,Some(Fp::from_int(10)));
        b.casting_rope_tick();assert_eq!(b.buffs.insts[slow as usize].remaining,remaining,"a removed line cannot trigger its old footprint");
        let replacement=b.deploy_squad_unit(2,Cell{row:1,col:1},Direction::Right,0);
        assert!(b.casting_rope_group(c).contains(&replacement));
        b.flush_finished_buffs_native(c);
        assert_eq!(b.world.abnormal[c as usize]&crate::buff::ABN_STUNNED,0);
        assert!(b.buffs.insts[stun as usize].finished);
    }
    #[test]
    // TEXT act33side_check_rope_cnt stun_duration "失去稳固锁链后眩晕，未能重新连接则退场": the original10s check keeps the junction Character alive until its deadline, then InstantKill runs only while the actual rope count remains0.
    fn disconnected_junction_expires_through_the_original_ten_second_buff(){
        use crate::{data::Cell,snapshot::Direction};
        let mut b=field();b.deploy_queue.clear();
        b.level.global_env_runes=vec![serde_json::json!({"key":"env_system_new","blackboard":[
            {"key":"key","valueStr":"env_012_act33side"},{"key":"stun_duration","value":10.} ]})];
        b.init_environment_systems(crate::c10e_tests::data().unwrap());
        let a=b.deploy_squad_unit(0,Cell{row:1,col:1},Direction::Right,0);
        let tile=Cell{row:1,col:3};let index=(tile.row*b.level.width+tile.col)as usize;b.level.tiles[index].key="tile_rarope".into();
        let c=b.deploy_squad_unit(1,tile,Direction::Right,0);b.finish_unit(a,None,"withdraw");
        while b.play_time<Fp::from_data(9.9){b.play_time+=b.dt;b.tick_buffs(c);}
        assert!(b.world.alive[c as usize]);assert_ne!(b.world.abnormal[c as usize]&crate::buff::ABN_STUNNED,0);
        while b.play_time<Fp::from_data(10.1)&&b.world.alive[c as usize]{b.play_time+=b.dt;b.tick_buffs(c);}
        assert!(!b.world.alive[c as usize]);assert!(b.op_at_cell[index].is_none());
    }
    #[test]
    // TEXT enemy_1417_mmdudu_2 RockYou "对目标及稳固锁链连接的所有干员": transitive connectivity includes the target, excludes an unrelated chain, and disconnect/leave removes its victims.
    fn collect_follows_only_live_connected_character_endpoints(){
        let mut b=field();let source=unit(&mut b,Side::Enemy,0,false);let a=unit(&mut b,Side::Ally,1,true);let c=unit(&mut b,Side::Ally,2,true);let d=unit(&mut b,Side::Ally,3,true);let unrelated=unit(&mut b,Side::Ally,4,true);
        let cx=context(&mut b,a,source);b.enemy_casting_ropes.connect(a,c);b.enemy_casting_ropes.connect(c,d);
        let plan=compile("Act33SideCollectCharactersWithRope",&serde_json::json!({"_targetType":"BUFF_OWNER"}),&|_|None,&|_|None).unwrap();
        assert!(b.run_casting_rope_op(&cx,&plan));assert_eq!(b.casting_rope_group(a),vec![a,c,d]);assert!(!b.casting_rope_group(a).contains(&unrelated));
        b.world.disappeared[c as usize]=true;assert!(!b.run_casting_rope_op(&cx,&plan));
        b.world.disappeared[c as usize]=false;b.enemy_casting_ropes.disconnect(a,c);assert!(!b.run_casting_rope_op(&cx,&plan));
    }
    #[test]
    // TEXT enemy_1417_mmdudu_2 RockYou.dot_value/dot_ep_value "持续造成法术伤害和灼燃损伤": each real pulse deals200 magical damage and80 burning to the actual connected component only.
    fn burn_uses_blackboard_amounts_and_ordinary_damage_and_element_paths(){
        let mut b=field();let source=unit(&mut b,Side::Enemy,0,false);let a=unit(&mut b,Side::Ally,1,true);let c=unit(&mut b,Side::Ally,2,true);let other=unit(&mut b,Side::Ally,3,true);let cx=context(&mut b,a,source);b.enemy_casting_ropes.connect(a,c);
        let hp=compile("Act33SideBurnCharactersWithRope",&serde_json::json!({"_sourceType":"BUFF_SOURCE","_damageType":"MAGICAL","_damageKey":"dot_value","_elementDamageType":"NONE"}),&|k|(k=="dot_value").then_some(200.),&|_|None).unwrap();
        let ep=compile("Act33SideBurnCharactersWithRope",&serde_json::json!({"_sourceType":"BUFF_SOURCE","_damageType":"NONE","_elementDamageType":"FIRE","_isFixedEpDamage":true,"_fixedEpDamageKey":"dot_ep_value"}),&|k|(k=="dot_ep_value").then_some(80.),&|_|None).unwrap();
        assert!(b.run_casting_rope_op(&cx,&hp));assert!(b.run_casting_rope_op(&cx,&ep));
        for u in [a,c]{assert!((b.world.hp[u as usize].to_f64()-800.).abs()<0.0001);assert_eq!(b.world.element[u as usize].bar[3],Fp::from_int(80));}
        assert_eq!(b.world.hp[other as usize],Fp::from_int(1000));assert_eq!(b.world.element[other as usize].bar[3],Fp::ZERO);
        b.enemy_casting_ropes.disconnect(a,c);assert!(b.run_casting_rope_op(&cx,&hp));assert!((b.world.hp[c as usize].to_f64()-800.).abs()<0.0001);
    }
}
