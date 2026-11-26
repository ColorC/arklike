//! Current81 GlobalEnvSystem -> Mainline12SightManager -> EnvTileInfoMaker.
//! All mask fields are independent of Tile.advanced_buildable_mask.
use std::collections::BTreeMap;
use crate::backend::Mech;
use crate::battle::{Battle};
use crate::data::Cell;
use crate::event::Sink;
use crate::world::Uid;
use serde_json::Value;

#[derive(Clone,Debug)]
pub struct MaskSetting {pub status:String,pub masks:Vec<u32>,pub enable:bool}

#[derive(Clone,Debug)]
pub struct SightState {
    pub in_sight:String,pub out_of_sight:String,pub not_viewed:String,
    pub settings:Vec<MaskSetting>,
    /// Native int[,] counters. Do not clamp, booleanize or deduplicate.
    pub counts:Vec<i32>,pub cached:Vec<i32>,
    pub unit_tiles:BTreeMap<Uid,Vec<usize>>,
}

impl SightState {
    fn notify(&self, tile_info:&mut [u32],index:usize,status:&str) {
        // 假设： EnvEventExecutor.OnEnvChanged's non-hotfix base
        // callback has no extra gameplay effect, like the fully read sibling
        // EnvManager.OnTrigger. Current capture is pending;
        // the derived EnvTileInfoMaker mask algorithm itself is fully read.
        for setting in &self.settings {
            if setting.status!=status {continue;}
            for &mask in &setting.masks {
                if setting.enable {tile_info[index]|=mask;} else {tile_info[index]&=!mask;}
            }
        }
    }
    pub fn initialize(&self,tile_info:&mut [u32]) {
        // : CLR-zero matrices; notify *every* actual tile with _notViewed.
        for index in 0..tile_info.len() {self.notify(tile_info,index,&self.not_viewed);}
    }
    pub fn born(&mut self,uid:Uid) {self.unit_tiles.entry(uid).or_default();}
    pub fn update_diff(&mut self,tile_info:&mut [u32]) {
        //  compares actual integers, including 1->2 / 2->1.
        for index in 0..self.counts.len() {
            if self.counts[index]==self.cached[index] {continue;}
            let status=if self.counts[index]>0 {&self.in_sight} else {&self.out_of_sight};
            self.notify(tile_info,index,status);
            self.cached[index]=self.counts[index];
        }
    }
    pub fn trigger(&mut self,uid:Uid,new_tiles:Vec<usize>,tile_info:&mut [u32]) {
        self.born(uid);
        let old=self.unit_tiles.get_mut(&uid).unwrap();
        for &index in old.iter() {self.counts[index]=self.counts[index].wrapping_sub(1);}
        old.clear();old.extend(new_tiles);
        for &index in old.iter() {self.counts[index]=self.counts[index].wrapping_add(1);}
        self.update_diff(tile_info);
    }
    pub fn finish(&mut self,uid:Uid,tile_info:&mut [u32]) {
        if let Some(old)=self.unit_tiles.remove(&uid) {
            for index in old {self.counts[index]=self.counts[index].wrapping_sub(1);}
            self.update_diff(tile_info);
        }
    }
}

#[derive(Clone,Debug,Default)]
pub struct EnvironmentState {
    pub native_card_cost:crate::native_card_cost::Runtime,
    pub native_card_misc:crate::native_card_misc::Runtime,
    pub(crate) native_card_placement:crate::native_card_placement::Runtime,
    pub act44:crate::act44_environment_battle::Runtime,
    pub act27:BTreeMap<String,crate::act27_environment::Act27State>,
    pub act46:crate::act46_environment_battle::Runtime,
    /// Shared native root-tile membership, independent of manager admission.
    pub entities:crate::faction_entities::TileEntities,
    pub faction_buffs:BTreeMap<String,crate::faction_buffs::FactionBuffHost>,
    /// Corresponds to m_tileInfo; no writer aliases the buildability mask.
    pub tile_info:Vec<u32>,
    /// Authored controller keys and status names are retained exactly.
    pub systems:BTreeMap<String,SightState>,
    /// Failed construction is distinct from an actually absent native env.
    pub failures:BTreeMap<String,String>,
    /// Act41SideManager envs (view = our units' shown hit range).
    pub act41:BTreeMap<String,crate::act41_environment::Act41Environment>,
    /// Query failures from immutable legacy selectors are fatal at this tick boundary.
    pub act41_query_errors:std::cell::RefCell<Vec<String>>,
    pub act41_failed:bool,
}

fn assets()->&'static Value {
    static DATA:std::sync::OnceLock<Value>=std::sync::OnceLock::new();
    DATA.get_or_init(||serde_json::from_str(crate::rule_data_str!("env_system_assets.json")).expect("current81 env assets"))
}
fn display_assets()->&'static Value {
    static SHAPES:std::sync::OnceLock<Value>=std::sync::OnceLock::new();
    SHAPES.get_or_init(||serde_json::from_str(crate::rule_data_str!("sight_range_assets.json")).expect("current81 display range contracts"))
}
fn one<'a>(components:&'a [Value],class:&str)->Result<&'a Value,String> {
    let mut found=components.iter().filter(|c|c["class"]==class);
    let value=found.next().ok_or_else(||format!("GlobalEnvSystem: {class} absent"))?;
    if found.next().is_some() {return Err(format!("GlobalEnvSystem: multiple {class} Hosts"));}
    Ok(&value["fields"])
}
fn text(v:&Value,key:&str)->Result<String,String> {
    v[key].as_str().map(str::to_owned).ok_or_else(||format!("env {key}: authored string missing"))
}

pub fn sight_from_asset(key:&str,tile_count:usize)->Result<SightState,String> {
    let resource=&assets()["entities"][key.to_ascii_lowercase()];
    let components=resource["components"].as_array().ok_or_else(||format!("GlobalEnvSystem {key}: current prefab missing"))?;
    // This is a source class shape admission, never an env/stage ID special case.
    if components.len()!=3 || components.iter().any(|c|!matches!(c["class"].as_str(),Some("GlobalEnvSystem"|"Mainline12SightManager"|"EnvTileInfoMaker"))) {
        return Err(format!("GlobalEnvSystem {key}: manager/executor class Host not restored"));
    }
    let global=one(components,"GlobalEnvSystem")?;
    let maker=one(components,"EnvTileInfoMaker")?;
    let sight=one(components,"Mainline12SightManager")?;
    for fields in [global,maker,sight] {
        if fields["m_Enabled"].as_i64()!=Some(1) {return Err(format!("GlobalEnvSystem {key}: disabled component lifecycle not restored"));}
    }
    if global["_lifeTimeSetting"]["allowAutoLoad"].as_i64()!=Some(0) ||
        !global["_lifeTimeSetting"]["autoReleaseBehaviour"].is_null() {
        return Err(format!("GlobalEnvSystem {key}: auto load/release Host not restored"));
    }
    if !global["_blackboard"].as_array().is_some_and(Vec::is_empty) ||
        maker["_allowNotAliveTarget"].as_i64()!=Some(0) {
        return Err(format!("GlobalEnvSystem {key}: extra blackboard/target-lifetime Host not restored"));
    }
    let mut settings=Vec::new();
    for s in maker["_maskSettings"].as_array().ok_or("EnvTileInfoMaker mask settings missing")? {
        let masks=s["tileInfoMask"].as_array().ok_or("tileInfoMask array missing")?.iter().map(|n|
            n.as_u64().and_then(|x|u32::try_from(x).ok()).ok_or_else(||"tileInfoMask u32 missing".to_owned())).collect::<Result<Vec<_>,_>>()?;
        let enable=match s["isEnable"].as_i64() {Some(0)=>false,Some(1)=>true,_=>return Err("isEnable native bool missing".into())};
        settings.push(MaskSetting{status:text(s,"statusKey")?,masks,enable});
    }
    Ok(SightState{in_sight:text(sight,"_inSight")?,out_of_sight:text(sight,"_outOfSight")?,not_viewed:text(sight,"_notViewed")?,settings,
        counts:vec![0;tile_count],cached:vec![0;tile_count],unit_tiles:BTreeMap::new()})
}

/// LGlobalEnvSystem/f: TryGetString("key") and RuneLevelExtraOutput.globalEnvSystemDatas.
pub fn rune_env_key(rune:&Value)->Result<String,String> {
    let entries=rune["blackboard"].as_array().ok_or("env_system_new: rune blackboard missing")?;
    let key=entries.iter().find(|e|e["key"].as_str().is_some_and(|k|k.eq_ignore_ascii_case("key")))
        .and_then(|e|e["valueStr"].as_str()).ok_or("env_system_new: TryGetString key missing")?;
    Ok(key.to_owned())
}

impl<S:Sink> Battle<S> {
    /// BasicSkill.AssignData installs OnSkillStart in Ability.onCastStart;
    /// Character passes it to the native container before skill behaviours.
    /// PC Character aa4460/aa4250 -> BuffContainer6c6d70/6c66d0 pushes
    /// BasicSkill.ability, then Buff6d4e60/6d4d00 runs ordinary owner context.
    /// Context-free nodes share this dispatcher; unhosted Ability readers
    /// refuse at their concrete compiler branch, including nested lists.
    pub(crate) fn env_skill_event(&mut self, owner:Uid, started:bool) {
        {}
        let event=if started {crate::nodes::Ev::SkillStart} else {crate::nodes::Ev::SkillFinish};
        if self.graph_ev_mask & crate::nodes::ev_bit(event)==0 {return;}
        // 假设： The event is wired at the existing supported M1
        // skill lifecycle boundary; the full native ActiveBuff cast clock is
        // still a separate Host, not claimed by this environment bridge.
        self.run_owner_event(owner,event,None);
        self.common_flush_finished_native(owner);
    }
    /// Initial common-stage Host. No generic stage guesses: only the source
    /// DefaultGameMode common-stage branch is admitted here.
    pub(crate) fn init_environment_systems(&mut self,data:&crate::data::GameData) {
        if let Err(why)=self.reset_act41_environments(){self.act41_fail(why);}
        self.environments=EnvironmentState{tile_info:vec![0;self.level.tiles.len()],..Default::default()};
        if let Err(why)=self.initialize_native_card_placement(data){self.refuse(Mech::DeployTile,why);}
        {}
        if !self.level.global_env_runes.is_empty() {
            // ConstBoxRange uses its authored rangeId, independent of the
            // operator's attack range. Deferred absent keys still refuse if used.
            let mut ids=std::collections::BTreeSet::new();
            for template in &self.ops {
                for mode in display_assets()["entities"][&template.char_id]["modes"].as_array().into_iter().flatten() {
                    for range in mode["range_candidates"].as_array().into_iter().flatten() {
                        if range["class"]=="ConstBoxRange" {
                            if let Some(id)=range["fields"]["_rangeId"].as_str() {ids.insert(id.to_owned());}
                        }
                    }
                }
            }
            for id in ids {
                if data.range_direction(&id)==Some(1) {
                    if let Some(grids)=data.range_grids(&id) {self.range_grids.insert(id,grids);}
                }
            }
        }
        let has_runes=!self.level.global_env_runes.is_empty();
        let mut all_accepted=true;
        for rune in self.level.global_env_runes.clone() {
            let requested=rune_env_key(&rune).unwrap_or_else(|_|"<unresolved-rune-env-key>".into());
            let result=(||{
                let key=rune_env_key(&rune)?;
                crate::tile_options::register_unhosted_height_providers(&assets()["entities"][&key],&mut self.level.tiles);
                if self.init_act44_environment(&key,&rune)?{return Ok(());}
                if self.init_act27_environment(&key,&rune)?{return Ok(());}
                let act46_bb=rune["blackboard"].as_array().ok_or("env rune blackboard missing")?.iter().map(|e|{
                    let k=e["key"].as_str().ok_or("env blackboard key missing")?.to_owned();
                    let v=e["value"].as_f64().ok_or("env blackboard numeric value missing")?;
                    Ok((k,v as f32))
                }).collect::<Result<std::collections::BTreeMap<_,_>,String>>()?;
                if self.init_act46_environment(&key,act46_bb,data)?{return Ok(());}
                if self.init_tile_condition_environment(&key)?{return Ok(());}
                if self.init_casting_rope_environment(&key,data)?{return Ok(());}
                if self.init_casting_seal_environment(&key)?{return Ok(());}
                if crate::enemy_casting_tile::handles_environment(&key) || key=="env_040_act49side_boss_manager" {return Ok(());}
                if self.init_act41_environment(&key,&rune)? {return Ok(());}
                let state=sight_from_asset(&key,self.level.tiles.len())?;
                state.initialize(&mut self.environments.tile_info);
                if self.environments.systems.insert(key.clone(),state).is_some() {
                    return Err(format!("GlobalEnvSystem {key}: duplicate creation lifecycle not restored"));
                }
                Ok(())
            })();
            if let Err(reason)=result {
                all_accepted=false;
                self.environments.failures.insert(requested,reason.clone());
                self.refuse(crate::backend::Mech::LevelRunes,reason);
            } else {self.enemy_environment_tiles.present.insert(requested);}
        }
        // Initial producer consumes this Rune only after the actual manager
        // and executor shape were constructed. Unknown classes still refuse.
        if has_runes && all_accepted {
            self.level.load_refusals.retain(|(m,k)|!(*m==crate::backend::Mech::RuneOther && k=="env_system_new"));
        }
    }
    pub(crate) fn env_unit_born(&mut self,uid:Uid) {
        let tile=self.faction_root_tile_index(uid);
        self.environments.entities.born(uid,tile,self.world.side[uid as usize]);
        if let Err(why)=self.act44_unit_born(uid){self.refuse(crate::backend::Mech::Component,why);}
        if let Err(why)=self.act27_unit_born(uid){self.refuse(crate::backend::Mech::Component,why);}
        if let Err(why)=self.act41_unit_born(uid){self.act41_fail(why);}
        if let Err(why)=self.act46_born(uid){self.refuse(crate::backend::Mech::LevelRunes,why);}
        self.casting_rope_on_deploy(uid);
        if !self.world.unit_meta[uid as usize].actual_character {return;}
        for state in self.environments.systems.values_mut() {state.born(uid);}
    }
    pub(crate) fn env_unit_finished(&mut self,uid:Uid) {
        if let Err(why)=self.act44_unit_finish(uid){self.refuse(crate::backend::Mech::Component,why);}
        if let Err(why)=self.act41_unit_finish(uid){self.act41_fail(why);}
        self.environments.entities.finish(uid);
        if let Err(why)=self.act27_unit_finished(uid){self.refuse(crate::backend::Mech::Component,why);}
        if let Err(why)=self.act46_finished(uid){self.refuse(crate::backend::Mech::LevelRunes,why);}
        self.casting_steal_on_leave(uid);
        self.casting_rope_on_leave(uid);
        if !self.world.unit_meta[uid as usize].actual_character {return;}
        let EnvironmentState{systems,tile_info,..}=&mut self.environments;
        for state in systems.values_mut() {state.finish(uid,tile_info);}
    }

    pub(crate) fn faction_root_tile_index(&self,uid:Uid)->Option<usize> {
        let u=uid as usize;
        let cell=if self.world.enemy[u].is_some(){self.world.motion[u].current_tile}
            else {self.world.op[u].as_ref().map(|op|op.tile)}?;
        self.level.tile(cell)?;
        Some((cell.row*self.level.width+cell.col)as usize)
    }
    pub(crate) fn faction_root_changed(&mut self,uid:Uid) {
        let tile=self.faction_root_tile_index(uid);
        let old=self.environments.entities.entities.get(&uid).and_then(|e|e.tile);
        if old!=tile {if let Some(old)=old{if let Err(why)=self.act41_tile_event(uid,old,false){self.act41_fail(why);}}}
        self.environments.entities.root_changed(uid,tile);
        for key in self.environments.act27.keys().cloned().collect::<Vec<_>>() {
            if let Err(why)=self.act27_trigger_entity(&key,uid){self.refuse(crate::backend::Mech::Component,why);}
        }
        if old!=tile {if let Some(tile)=tile{if let Err(why)=self.act41_tile_event(uid,tile,true){self.act41_fail(why);}}}
        self.act41_mark_dirty(uid);
    }
    pub(crate) fn switch_unit_side(&mut self,uid:Uid,side:crate::event::Side)->Result<(),String> {
        self.world.switch_side(uid,side)?;
        self.environments.entities.switch_side(uid,side);
        self.act27_unit_side_changed(uid)?;
        Ok(())
    }
    /// TriggerEnvSystem ordinary branch: valid env + valid target
    /// yields true even if Mainline's Character cast does not accept the target.
    pub(crate) fn trigger_environment(&mut self,key:&str,target:Option<Uid>)->Result<bool,String> {
        {}
        let identity=key.to_owned();
        if let Some(reason)=self.environments.failures.get(key) {return Err(reason.clone());}
        if self.environments.act27.contains_key(&identity) {
            let Some(uid)=target else{return Ok(false);};
            return self.act27_trigger_entity(&identity,uid);
        }
        if !self.environments.systems.contains_key(&identity) {return Ok(false);}
        let Some(uid)=target else {return Ok(false)};
        if !self.world.unit_meta[uid as usize].actual_character {return Ok(true);}
        let tiles=self.native_sight_tiles(uid)?;
        let EnvironmentState{systems,tile_info,..}=&mut self.environments;
        systems.get_mut(&identity).unwrap().trigger(uid,tiles,tile_info);
        Ok(true)
    }
    /// Actual Enemy cached rootTile vs actual placed Character tile.
    pub(crate) fn root_tile_info_mask(&self,owner:Uid,mask:u32)->Result<bool,String> {
        {}
        if !self.environments.failures.is_empty() {return Err("Tile.tileInfo producer contains an unsupported GlobalEnvSystem".into());}
        let u=owner as usize;
        let cell=if self.world.enemy[u].is_some() {self.world.motion[u].current_tile}
            else if let Some(op)=self.world.op[u].as_ref() {Some(op.tile)}
            else {return Err("Entity.rootTile subclass producer not restored".into());};
        let Some(c)=cell else {return Ok(false)};
        if self.level.tile(c).is_none() {return Ok(false);}
        let index=(c.row*self.level.width+c.col) as usize;
        let bits=*self.environments.tile_info.get(index).ok_or("Tile.tileInfo storage missing")?;
        Ok(mask & !bits==0)
    }

    /// Unit.GetRangeOfMode -> current UnitMode.rangeToShow
    /// -> SelectorTrigger / RangeSelector -> actual Range.
    /// This admits only a source class shape backed by the current prefab.
    /// Unsupported getters remain an explicit producer error, never owner-grid.
    pub(crate) fn native_sight_tiles(&self,uid:Uid)->Result<Vec<usize>,String> {
        let u=uid as usize;
        let state=self.world.comp[u].as_ref().ok_or("display range: Unit.currentMode producer absent")?;
        if !state.mode_known {return Err("display range: Unit.currentMode producer unknown".into());}
        if !state.mode_present {return Ok(Vec::new());}
        self.native_sight_tiles_of_mode(uid,state.mode)
    }
    pub(crate) fn native_sight_tiles_of_mode(&self,uid:Uid,mode:u8)->Result<Vec<usize>,String> {
        let shapes=display_assets();
        let u=uid as usize;
        let op=self.world.op[u].as_ref().ok_or("display range: actual Character Host absent")?;
        let template=&self.ops[op.template as usize];
        let Some(modes)=shapes["entities"][&template.char_id]["modes"].as_array() else {
            // UnitMode.get_rangeToShow b13c70 L39-47: a Unity-null
            // _rangeToShow falls back to _attackTrigger. Unit.GetRangeOfMode
            // b176b0 returns that getter for _modes[mode], and
            // Mainline12SightManager.OnTrigger 87e6f0 skips Map.TryGetTiles
            // for null: the unit views no tile. mode_display primary_present
            // is exactly that pointer pair (PC91 _modes rows; e.g. TrapMode
            // trap_251_buftrp/Modes/Default _rangeToShow=_attackTrigger=null).
            if let Some(rows)=crate::native_card_placement::assets()["mode_display"][&template.char_id].as_array() {
                // An index outside the source rows means the mode producer
                // disagrees with _modes; refuse rather than read it as null.
                let row=rows.get(mode as usize).ok_or_else(||format!("{}: UnitMode rangeToShow index outside source _modes",template.char_id))?;
                match row["primary_present"].as_bool() {
                    Some(false)=>return Ok(Vec::new()),
                    Some(true)=>{},
                    None=>return Err(format!("{}: UnitMode rangeToShow pointer source absent",template.char_id)),
                }
            }
            // [STUB UnitMode.rangeToShow] A predefined unit without the
            // display asset whose only mode-body Range is one plain
            // AutoLoadBoxRange (the duel walls' Empty ability: the trap's
            // phase rangeId) shows that grid.
            let ranges:Vec<&serde_json::Value>=crate::predefined_assets::entity(&template.char_id).into_iter()
                .flat_map(|e|e["components"].as_array().into_iter().flatten())
                .filter(|c|c["class"].as_str().is_some_and(|k|k.ends_with("Range"))&&c["go_path"].as_str().is_some_and(|p|p.contains("/Modes/")&&p.contains("/Body/")))
                .collect();
            let plain=matches!(ranges.as_slice(),[r] if r["class"]=="AutoLoadBoxRange" && r["fields"]["m_Enabled"].as_i64()==Some(1)
                && r["fields"]["_useBlackboardRangeId"].as_i64()==Some(0) && r["fields"]["_extendable"].as_i64()==Some(0));
            if !plain {return Err(format!("{}: current81 UnitMode asset missing",template.char_id));}
            let grids=self.current_base_range(uid).ok_or("display range: actual Character Host absent")?;
            return Ok(self.sight_cells(uid,op.tile,&grids));
        };
        let Some(mode)=modes.get(mode as usize) else {return Ok(Vec::new());};
        if mode["selected_class"].is_null() && mode["selected_raw_null"].as_bool()==Some(true) {
            return Ok(Vec::new());
        }
        {}
        if mode["range_mutator_referrer_count"].as_u64()!=Some(0) {
            return Err("display range: runtime range mutation producer not restored".into());
        }
        if mode["selector_candidate_count"].as_u64()!=Some(1) || mode["range_candidate_count"].as_u64()!=Some(1) {
            return Err("display range: unique native selector/range component not established".into());
        }
        let selector=mode["selector_candidates"][0]["class"].as_str().ok_or("display selector class missing")?;
        let selected=mode["selected_class"].as_str().ok_or("selected IDrawableRange class missing")?;
        // Current81 metadata: SecondaryFilterAdvancedSelector -> AdvancedSelector
        // -> RangeSelector. Both class slot14 and IDrawableRange offset4+slot2
        // resolve to RangeSelector.CheckTargetIn; only entity postfilter
        // slot40 is overridden by Secondary. This is geometry only.
        // [STUB EmptyRangeSelector] An authored empty range shows no tile.
        if selector=="EmptyRangeSelector" && (selected==selector || (selected=="SelectorTrigger" && mode["selection"]=="attack_trigger_fallback")) {
            return Ok(Vec::new());
        }
        // AdvancedSelectorWithRandomTarget overrides only OnPostFilter
        // (slot40) and SetData; its CheckTargetIn is RangeSelector's too.
        if !matches!(selector,"RangeSelector"|"AdvancedSelector"|"BlockedOrAdvancedSelector"|"SecondaryFilterAdvancedSelector"|"AdvancedSelectorWithRandomTarget") ||
            !(selected==selector || (selected=="SelectorTrigger" && mode["selection"]=="attack_trigger_fallback")) {
            return Err(format!("display range: {selected}/{selector} virtual CheckTargetIn Host not restored"));
        }
        let range=&mode["range_candidates"][0];
        let fields=&range["fields"];
        if fields["m_Enabled"].as_i64()!=Some(1) || fields["_useBlackboardRangeId"].as_i64()!=Some(0) {
            return Err("display range: disabled/blackboard native Range Host not restored".into());
        }
        // [STUB Range._extendable] An extendable range shows the same forward
        // extension (ABILITY_RANGE_FORWARD_EXTEND) the attack range uses; a
        // non-extendable one ignores it.
        let extend=if fields["_extendable"].as_i64().unwrap_or(0)!=0 {op.range_extend} else {0};
        let grids:&[(i32,i32)]=&Self::extend_range(match range["class"].as_str() {
            Some("AutoLoadBoxRange")=>{
                // [STUB GetModeRangeId] The shown range is the operator's
                // current AutoLoadBoxRange grid: the active duration skill's
                // `rangeId` while it runs, else the phase range (the same
                // selection the attack range uses, rebuild_range).
                self.current_base_range(uid).ok_or("display range: actual Character Host absent")?
            },
            Some("ConstBoxRange")=>{
                let id=fields["_rangeId"].as_str().ok_or("ConstBoxRange rangeId missing")?;
                self.range_grids.get(id).ok_or_else(||format!("ConstBoxRange {id}: RangeDB Host missing"))?
            },
            Some(other)=>return Err(format!("display range: {other}.CheckTargetIn Host not restored")),
            None=>return Err("display range component class missing".into()),
        },extend);
        Ok(self.sight_cells(uid,op.tile,grids))
    }
    fn sight_cells(&self,uid:Uid,tile:Cell,grids:&[(i32,i32)])->Vec<usize> {
        let direction=self.world.native_facing[uid as usize].body_direction;
        let mut covered=vec![false;self.level.tiles.len()];
        for &(dr,dc) in grids {
            let (r,c)=match direction {
                crate::facing::Direction::Right=>(dr,dc),
                crate::facing::Direction::Left=>(dr.wrapping_neg(),dc.wrapping_neg()),
                crate::facing::Direction::Up=>(dc,dr.wrapping_neg()),
                crate::facing::Direction::Down=>(dc.wrapping_neg(),dr),
            };
            let cell=Cell{row:tile.row.wrapping_add(r),col:tile.col.wrapping_add(c)};
            if self.level.tile(cell).is_some() {covered[(cell.row*self.level.width+cell.col) as usize]=true;}
        }
        // Map.TryGetTiles enumerates actual tiles once, not the range's
        // grid list. A duplicate authored grid must not duplicate sight counts.
        covered.into_iter().enumerate().filter_map(|(i,in_range)|in_range.then_some(i)).collect()
    }
}
