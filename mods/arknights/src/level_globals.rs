//! Ordinary LevelData.globalBuffs. Current 81 GlobalBuff /28/31,
//! controller creation /1c; attached Buffs use the common dispatcher.
//! Shared TargetOptions validation for every ordinary GlobalBuff caller.
use std::collections::BTreeMap;
use std::sync::OnceLock;
use crate::battle::{Battle};
use crate::buff::{SourceKind, SpecId};
use crate::event::{Side, Sink};
use crate::world::Uid;
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct LevelGlobalSpec {
    pub key: String,
    pub target: GlobalTarget,
    /// Side buckets1/2/4, each with Character/Enemy binding outcomes.
    /// A side mask never determines the target's CLR inheritance.
    pub specs_by_side: [[Result<Vec<SpecId>, String>; 2]; 3],
    pub set_owner_as_source: bool,
    pub(crate) native: Option<std::rc::Rc<NativeGlobal>>,
    pub(crate) members: std::rc::Rc<std::cell::RefCell<BTreeMap<Uid,Vec<u32>>>>,
    pub(crate) rune_source: Option<usize>,
    pub(crate) removed: std::rc::Rc<std::cell::Cell<bool>>,
}

#[derive(Debug)]
pub(crate) struct NativeGlobal {
    pub state: crate::global_buff_state::State,
    pub buffs: Option<Vec<Value>>,
    pub order: std::cell::RefCell<Vec<Uid>>,
    pub dictionary_version: std::cell::Cell<u32>,
}

#[cfg(all(test, feature = "repo-tests"))]
mod neutral_source_tests {
    use super::*;
    #[test]
    fn advanced_globals_do_not_keep_cleared_empty_levels_running() {
        let data=crate::c10e_tests::data().unwrap();
        let mut snap=crate::c13_tests::basic();snap.squad.clear();snap.deploy_script.clear();snap.skill_script.clear();
        snap.roguelike_input.hp=999;snap.roguelike_input.max_hp=999;snap.roguelike_input.meta.topic_id="rogue_4".into();snap.max_ticks=20000;
        for level in ["Obt/Roguelike/RO4/level_rogue4_3-1","Obt/Roguelike/RO4/level_rogue4_3-6","Obt/Roguelike/RO4/level_rogue4_t-3"] {
            snap.level_id=level.into();let mut b=Battle::new(data,&snap,crate::event::NullSink,false).unwrap();let outcome=b.run().unwrap();
            let alive=(0..b.world.len()).filter(|&u|b.world.alive[u]).map(|u|(u,b.world.unit_meta[u].id.clone(),b.world.side[u],b.world.motion[u].mode,b.world.mover[u].is_some(),b.enemy_blocks_finish(u as Uid),b.buffs.by_owner[u].iter().map(|&id|(b.buffs.spec_of(id).key.clone(),b.buffs.spec_of(id).life,b.buffs.insts[id as usize].remaining,b.buffs.insts[id as usize].finished)).collect::<Vec<_>>())).collect::<Vec<_>>();
            assert_ne!(outcome,crate::battle::Outcome::Timeout,"{level}: alive={alive:?}; refused={:?}",b.refused);
        }
    }
}

#[derive(Clone, Debug)]
pub struct GlobalTarget {
    pub side_mask: u32,
    pub motion_mask: u32,
    pub category_mask: u32,
    pub player_side_mask: u8,
    pub(crate) advanced: Option<AdvancedTarget>,
}

#[derive(Clone, Debug)]
pub(crate) struct AdvancedTarget {
    source_side: u32,
    ignore_target_free: bool,
    ignore_ally_target_free: bool,
    ignore_heal_free: bool,
    ignore_motion: bool,
    selective: bool,
    exempt_flag: i32,
    exempt_combo: i32,
    exclude: Option<i32>,
    contain: Option<i32>,
    purpose: u32,
    profession: u32,
    unit_types: Option<u32>,
}

/// Common.dll, complete current 84B body. Mask is a byte.
pub(crate) fn player_side_belongs(player: i64, mask: u8) -> bool {
    if player == 0 || mask == 0 { return true; }
    if player == -1 || player == 3 || mask == u8::MAX { return false; }
    u32::from(mask) & 1u32.wrapping_shl(player as u32 & 31) != 0
}

fn flag(v: &Value, field: &str) -> Result<bool, String> {
    match v.get(field) {
        Some(Value::Bool(b)) => Ok(*b),
        Some(Value::Number(n)) if n.as_i64() == Some(0) => Ok(false),
        Some(Value::Number(n)) if n.as_i64() == Some(1) => Ok(true),
        _ => Err(format!("GlobalBuff {field}: boolean source missing/invalid")),
    }
}
fn mask(v: &Value, field: &str) -> Result<u32, String> {
    v.get(field).and_then(Value::as_u64).and_then(|n|u32::try_from(n).ok())
        .ok_or_else(||format!("GlobalBuff {field}: native mask missing/invalid"))
}

impl GlobalTarget {
    fn changes_with_target(&self) -> bool {
        // Allegiance, player side, category and concrete type can change as
        // well as abnormal flags and profession. Watch every advanced target.
        self.advanced.is_some()
    }
    pub fn compile(v: &Value, source_index: i64, player_side: u8) -> Result<Self, String> {
        const FIELDS: &[&str] = &["targetSide","targetMotion","targetCategory","enableAdvancedOptions","ignoreTargetFree","ignoreAllyTargetFree","ignoreHealFree","ignoreMotionMode","ignoreTargetSide","excludeSomeAbnormalFlags","containSomeAbnormalFlags","excludeAbnormalFlag","containAbnormalFlag","purposeMask","professionMask","checkUnitType","unitTypeMask","onlyIgnoreSomeOfTargetFreeCase","abnormalFlag","abnormalCombo"];
        for key in v.as_object().ok_or("GlobalBuff TargetOptions object missing")?.keys() {
            if !FIELDS.contains(&key.as_str()) { return Err(format!("GlobalBuff unknown TargetOptions {key}")); }
        }
        let advanced = if flag(v, "enableAdvancedOptions")? {
            let index = |key:&str, max:u32| -> Result<i32,String> {
                let n=mask(v,key)?;
                if n>max {return Err(format!("GlobalBuff {key} unknown value {n}"));}
                Ok(n as i32)
            };
            let profession=mask(v,"professionMask")?;
            if profession & !1023 != 0 {return Err(format!("GlobalBuff professionMask unknown bits {profession}"));}
            let purpose=mask(v,"purposeMask")?;
            if purpose & !3 != 0 {return Err(format!("GlobalBuff purposeMask unknown bits {purpose}"));}
            let unit_types=if flag(v,"checkUnitType")? {
                let m=mask(v,"unitTypeMask")?;
                if m & !7 != 0 {return Err(format!("GlobalBuff unitTypeMask unknown bits {m}"));}
                // TOKEN=4 and ALL=7 are known native masks. They also need
                // CharacterData.isToken, which the current Unit input lacks.
                if m & 4 != 0 {return Err("GlobalBuff unitTypeMask TOKEN: CharacterData.isToken input missing".into());}
                Some(m)
            } else {None};
            Some(AdvancedTarget {
                source_side:1u32.checked_shl(source_index as u32).filter(|_|(0..=2).contains(&source_index))
                    .ok_or("GlobalBuff native source side invalid")?,
                ignore_target_free:flag(v,"ignoreTargetFree")?,
                ignore_ally_target_free:flag(v,"ignoreAllyTargetFree")?,
                ignore_heal_free:flag(v,"ignoreHealFree")?,
                ignore_motion:flag(v,"ignoreMotionMode")?,
                selective:flag(v,"onlyIgnoreSomeOfTargetFreeCase")?,
                exempt_flag:index("abnormalFlag",46)?,exempt_combo:index("abnormalCombo",3)?,
                exclude:if flag(v,"excludeSomeAbnormalFlags")? {Some(index("excludeAbnormalFlag",45)?)}else{None},
                contain:if flag(v,"containSomeAbnormalFlags")? {Some(index("containAbnormalFlag",45)?)}else{None},
                purpose,profession,unit_types,
            })
        } else {None};
        let relative = mask(v, "targetSide")?;
        let side_mask = {
            if relative & !7 != 0 || !(0..=2).contains(&source_index) {
                return Err("GlobalBuff native source/target side mask Host not installed".into());
            }
            if advanced.is_some() && flag(v,"ignoreTargetSide")? {7}
            else {Side::convert_target_mask(1i64 << source_index, i64::from(relative)) as u32}
        };
        Ok(Self { side_mask, motion_mask: mask(v,"targetMotion")?,
            category_mask: mask(v,"targetCategory")?, player_side_mask: player_side, advanced })
    }

    pub fn verify<S: Sink>(&self, b: &Battle<S>, uid: Uid) -> Result<bool, String> {
        let u = uid as usize;
        let side = b.world.side.get(u).ok_or("GlobalBuff target missing")?.mask() as u32;
        // TargetOptions.VerifyTargetWithPlayerSide subset check.
        if side & !self.side_mask != 0 { return Ok(false); }
        let meta = &b.world.unit_meta[u];
        if !player_side_belongs(meta.player_side, self.player_side_mask) { return Ok(false); }
        // BattleUtil.VerifyTargetWithPlayerSide: actual virtual
        // motion and category; no added alive/target-free gates.
        let motion = if self.advanced.is_some() {b.changeable_motion_mode(uid)} else {b.world.motion[u].mode};
        if !(0..=2).contains(&motion) { return Err("GlobalBuff native motion getter Host unsupported".into()); }
        if (1u32.wrapping_shl(motion as u32) & self.motion_mask) as i32 <= 0 { return Ok(false); }
        if (meta.category as u32 & self.category_mask) as i32 <= 0 {return Ok(false);}
        let Some(a)=&self.advanced else {return Ok(true);};
        // [STUB TargetOptions._VerifyAdvanced ] Authored masks and
        // live native abnormal inputs, shared by all level-global assets.
        // Unit type is independent of allegiance; profession 639 includes
        // the eight operator professions and excludes TOKEN/TRAP.
        if let Some(mask)=a.unit_types {
            let bit=if b.world.op[u].is_some()||meta.actual_character {1}
                else if b.world.enemy[u].is_some() {2}
                else {return Err("GlobalBuff unit type input missing".into());};
            if mask & bit == 0 {return Ok(false);}
        }
        let same=side==a.source_side;
        let selective=a.ignore_target_free && a.selective;
        if (!a.ignore_target_free && !same)||selective {
            if !b.world.alive[u]||b.world.disappeared[u] {return Ok(false);}
            let (flag,combo)=if selective {(a.exempt_flag,a.exempt_combo)}else{(46,3)};
            if b.native_buff_any_flag_ignoring(uid,&[2,5,9,32],flag,combo)? {return Ok(false);}
            // A level GlobalBuff has no source Entity/motion snapshot. The
            // ordinary motion test above is still mandatory; ignoreMotionMode
            // only suppresses the virtual target-free/motion relationship.
            if !a.ignore_motion && b.native_buff_any_flag_ignoring(uid,&[17],flag,combo)? {
                if b.world.blocked_by[u].is_none() && !b.world.blocked_by.iter().any(|x|*x==Some(uid)) {return Ok(false);}
            }
        }
        if same && !a.ignore_ally_target_free && b.native_buff_any_flag(uid,&[15])? {return Ok(false);}
        if let Some(f)=a.exclude {if b.native_buff_any_flag(uid,&[f])? {return Ok(false);}}
        if let Some(f)=a.contain {if !b.native_buff_any_flag(uid,&[f])? {return Ok(false);}}
        if a.purpose & 2 != 0 && !a.ignore_heal_free && b.native_buff_any_flag(uid,&[7])? {return Ok(false);}
        if a.profession!=0 {
            if let Some(op)=&b.world.op[u] {
                let t=b.ops.get(op.template as usize).ok_or("GlobalBuff Character template missing")?;
                let bit=crate::nodes::source_profession_bit(&t.profession)
                    .ok_or_else(||format!("GlobalBuff unknown profession {}",t.profession))?;
                if bit & !a.profession != 0 {return Ok(false);}
            } else if meta.actual_character {
                return Err("GlobalBuff Character profession input missing".into());
            } else if side==1 {return Ok(false);}
        }
        Ok(true)
    }
}

fn prefabs() -> &'static BTreeMap<String,Value> {
    static DATA: OnceLock<BTreeMap<String,Value>> = OnceLock::new();
    DATA.get_or_init(|| {
        let v:Value = serde_json::from_str(crate::rule_data_str!("level_global_assets.json")).expect("current GlobalBuff fields");
        serde_json::from_value(v["prefabs"].clone()).expect("GlobalBuff prefab map")
    })
}

/// Exact current source-table closure of these assets. This independent
/// cache avoids a template::prefabs/prefab::get initialization cycle.
pub(crate) fn template_info(key:&str) -> Option<&'static crate::prefab::TemplateInfo> {
    static TABLE: OnceLock<BTreeMap<String,crate::prefab::TemplateInfo>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let v:Value = serde_json::from_str(crate::rule_data_str!("level_global_assets.json")).expect("current global template closure");
        v["templates"].as_object().into_iter().flatten().map(|(key,body)| {
            let mut kinds = Vec::new();
            crate::prefab::node_kinds(&body["eventToActions"],&mut kinds);
            kinds.sort(); kinds.dedup();
            (key.clone(),crate::prefab::TemplateInfo { kinds,body:Some(body.clone()),on_event_priority:crate::prefab::template_event_priority(key).cloned() })
        }).collect()
    }).get(key)
}

impl<S: Sink> Battle<S> {
    /// Call before initial Unit creation, matching _CreateAndInitGlobalBuffs
    /// . Runtime CreateAndAttachAllUnitGlobalBuff is a separate API.
    pub fn register_level_globals(&mut self) {
        {}
        //  L65-172: real Controller consumer; factory creation and
        // Unity OnInit precede list publication. Catalog compilation below
        // belongs to the explicit legacy path while its scene Host is absent.
        {}

        for row in self.level.global_buffs.clone() {
            match self.compile_level_global(&row) {
                Ok(spec) => {
                    for id in spec.specs_by_side.iter().flatten().filter_map(|r|r.as_ref().ok()).flatten() {
                        if let Some(graph) = self.buffs.specs[*id as usize].graph.as_ref() {
                            self.graph_ev_mask |= graph.ev_mask();
                        }
                    }
                    self.publish_level_global(spec);
                },
                Err(reason) => self.refuse(crate::backend::Mech::Component,
                    format!("GlobalBuff level input: {reason}")),
            }
        }
    }

    fn compile_level_global(&mut self, row: &Value) -> Result<LevelGlobalSpec,String> {
        if row.get("source").is_some_and(|v|!v.is_null()) {
            let key=row["prefabKey"].as_str().ok_or("Rune GlobalBuff prefab key missing")?;
            let fields=prefabs().get(&key.to_ascii_lowercase()).ok_or_else(||format!("{key}: GlobalBuff prefab source missing"))?;
            return self.compile_global_fields(row,Some(fields));
        }
        self.compile_global_fields(row,None)
    }

    fn publish_level_global(&mut self,spec:LevelGlobalSpec)->usize {
        let id=self.level_global_specs.len();
        if let Some(source)=spec.rune_source {
            // OnInit's source callback precedes the Controller list append.
            self.level.global_runes[source].on_global_init(Some(id),false);
        }
        self.level_global_specs.push(spec);
        id
    }

    /// Rune.SetRuntimeEnabled -> LGlobalBuffNew.OnRuntimeEnabledChanged ->
    /// Controller CreateAndAttachAllUnitGlobalBuff / RemoveGlobalBuff.
    pub(crate) fn set_level_rune_runtime_enabled(&mut self,source:usize,enabled:bool)->Result<(),String> {
        let change=self.level.global_runes.get_mut(source).ok_or("Rune source object missing")?.set_runtime_enabled(enabled);
        match change {
            None=>Ok(()),
            Some(crate::data::rune_global::RuntimeChange::Create(data))=>{
                let spec=self.compile_level_global(&data)?;
                let id=self.publish_level_global(spec);
                let spec=self.level_global_specs[id].clone();
                // Native allUnits uses the real registered UnorderedArray,
                // not sorted world indices or an alive/side approximation.
                self.for_each_registered_global_target(|battle,uid| {
                    let epoch=battle.node_refusal_epoch;
                    battle.apply_level_global(&spec,uid);
                    if battle.node_refusal_epoch!=epoch {return Err("Rune runtime global attachment refused".into());}
                    Ok(())
                })
            },
            Some(crate::data::rune_global::RuntimeChange::Remove(id))=>self.remove_rune_global(id),
        }
    }

    /// Controller64a880 captures the actual allUnits array, then reloads
    /// Count and current indexed item each iteration. Callbacks may append or
    /// swap-remove; neither a snapshot nor retrying the swapped item is native.
    fn for_each_registered_global_target(&mut self,
        mut visit:impl FnMut(&mut Self,Uid)->Result<(),String>)->Result<(),String>{
        let mut index=0usize;
        while index<self.world.registered_units.len(){
            let uid=self.world.registered_units[index];
            visit(self,uid)?;
            index+=1;
        }
        Ok(())
    }

    fn remove_rune_global(&mut self,id:usize)->Result<(),String> {
        let spec=self.level_global_specs.get(id).cloned().ok_or("Rune GlobalBuff object missing")?;
        let native=spec.native.as_ref().ok_or("Rune GlobalBuff initialized state missing")?;
        // OnRemoved760820 traverses targetMap order, checks each ObjectPtr,
        // and calls RemoveBuffs(list) once per authored BuffData entry.
        let version=native.dictionary_version.get();
        let order=native.order.borrow().clone();
        for owner in order {
            if native.dictionary_version.get()!=version {return Err("GlobalBuff targetMap changed during removal enumeration".into());}
            if !self.unit_is_valid(owner)? {continue;}
            let count=native.buffs.as_ref().ok_or("GlobalBuff null _buffs during removal")?.len();
            let buffs=spec.members.borrow().get(&owner).cloned().ok_or("GlobalBuff targetMap list missing")?;
            for _ in 0..count {
                for buff in buffs.iter().copied() {
                    let epoch=self.node_refusal_epoch;
                    self.remove_buff(buff,"global_removed");
                    if self.node_refusal_epoch!=epoch {return Err("GlobalBuff removal callback refused".into());}
                }
            }
        }
        if native.dictionary_version.get()!=version {return Err("GlobalBuff targetMap changed during removal enumeration".into());}
        if !spec.members.borrow().is_empty() {native.dictionary_version.set(version.wrapping_add(1));}
        spec.members.borrow_mut().clear();native.order.borrow_mut().clear();
        native.state.on_removed();spec.removed.set(true);
        if let Some(source)=spec.rune_source {
            self.level.global_runes.get_mut(source).ok_or("GlobalBuff removed Rune source missing")?.on_global_removed(id);
        }
        Ok(())
    }

    /// GlobalBuff-class input contract for the b-line Controller producer:
    /// `fields` must be the actual selected/constructed ordinary GlobalBuff
    /// instance's prefab fields. This entry does not implement or assume
    /// Factory resource resolution, cloning, Unity validity or list writes.
    pub(crate) fn global_from_initialized_prefab(&mut self,row:&Value,fields:&Value)->Result<LevelGlobalSpec,String>{
        {}

        self.compile_global_fields(row,Some(fields))
    }

    fn compile_global_fields(&mut self,row:&Value,initialized:Option<&Value>)->Result<LevelGlobalSpec,String>{
        let saved=crate::nodes::take_summon_keys();
        let result=self.compile_global_fields_inner(row,initialized);
        let _keys=crate::nodes::take_summon_keys();
        for key in saved {crate::nodes::record_summon_key(key);}
        // Global graphs use the same declared Scheduler source map as all
        // other callers. An asset-only enemy cache entry is not a native data
        // producer and must not be promoted into the summon index here.
        result
    }

    fn compile_global_fields_inner(&mut self,row:&Value,initialized:Option<&Value>)->Result<LevelGlobalSpec,String>{
        let native=initialized.is_some();
        let key = row["prefabKey"].as_str().filter(|s|!s.is_empty()).ok_or("GlobalBuffData.prefabKey missing")?;
        for field in row.as_object().ok_or("GlobalBuffData object missing")?.keys() {
            if !matches!(field.as_str(),"prefabKey"|"blackboard"|"overrideCameraEffect"|"passProfessionMaskFlag"|"professionMask"|"playerSideMask"|"useExtraData"|"extraRuntimeData"|"source") {
                return Err(format!("{key}: GlobalBuffData option {field} unsupported"));
            }
        }
        if flag(row,"useExtraData")? || !row["extraRuntimeData"].is_null() {
            return Err(format!("{key}: GlobalBuff extra runtime-data Host not installed"));
        }
        if native && row.get("source").is_none(){return Err(format!("{key}: GlobalBuffData.source transport missing"));}
        let rune_source=if row["source"].is_null() {None} else {
            let source=&row["source"];
            if source.as_object().is_none_or(|o|o.len()!=1) {return Err(format!("{key}: unknown GlobalBuff source object"));}
            let id=source["rune"].as_u64().and_then(|n|usize::try_from(n).ok()).ok_or("GlobalBuff Rune source identity missing")?;
            let rune=self.level.global_runes.get(id).ok_or("GlobalBuff Rune source object missing")?;
            if rune.global_data.as_ref()!=Some(row) {return Err("GlobalBuffData does not belong to its Rune source".into());}
            Some(id)
        };
        let player_side = row["playerSideMask"].as_u64().and_then(|n|u8::try_from(n).ok()).ok_or("GlobalBuffData playerSideMask invalid")?;
        let fields=match initialized {
            Some(fields)=>fields,
            None=>prefabs().get(&key.to_ascii_lowercase()).ok_or_else(||format!("{key}: current GlobalBuff prefab source missing"))?,
        };
        for field in fields.as_object().ok_or("GlobalBuff prefab fields missing")?.keys() {
            if !matches!(field.as_str(),"m_Enabled"|"_key"|"_options"|"_buffs"|"_overrideCameraEffect"|"_deckBuffs"|"_sourceType") {
                return Err(format!("{key}: GlobalBuff prefab field {field} unsupported"));
            }
        }
        if !flag(fields,"m_Enabled")? { return Err(format!("{key}: disabled GlobalBuff lifecycle Host not installed")); }
        if !fields["_deckBuffs"].as_array().ok_or("GlobalBuff deck source missing")?.is_empty() {
            return Err(format!("{key}: GlobalBuff deck-buff Host not installed"));
        }
        let source_index = fields["_sourceType"].as_i64().ok_or("GlobalBuff SideTypeIndex source missing")?;
        let mut raw_options = fields["_options"].clone();
        if flag(row,"passProfessionMaskFlag")? { raw_options["professionMask"] = row["professionMask"].clone(); }
        let target = GlobalTarget::compile(&raw_options, source_index, player_side)?;
        if native {
            // GlobalBuff L50-62 copies the raw Blackboard before
            // the ordinary Init suffix L127-140. DefaultGameMode
            // L39-40 returns data.useExtraData (RO inherits this method);
            // the extra-data branch refuses above; ordinary Rune callbacks
            // retain their actual object in Level.global_runes.
            let board=match row.get("blackboard") {
                Some(Value::Null)=>None,Some(Value::Array(rows))=>Some(rows.clone()),
                _=>return Err(format!("{key}: GlobalBuffData.blackboard transport missing/invalid")),
            };
            let state=crate::global_buff_state::State::initialized_with(board,&mut crate::data::rune_global::compare_key)?;
            let buffs=match fields.get("_buffs") {
                Some(Value::Null)=>None,Some(Value::Array(rows))=>Some(rows.clone()),
                _=>return Err(format!("{key}: native GlobalBuff _buffs transport missing/invalid")),
            };
            // Binding is deferred until TryAddBuff's real target/source
            // query boundary. These legacy slots are deliberately errors,
            // not successful empty effects for the native branch.
            let specs_by_side=std::array::from_fn(|_|std::array::from_fn(|_|Err(
                "native GlobalBuff BuffData binding is deferred to Entity.AddBuff".into())));
            return Ok(LevelGlobalSpec{key:key.into(),target,specs_by_side,set_owner_as_source:false,
                native:Some(std::rc::Rc::new(NativeGlobal{state,buffs,order:Default::default(),dictionary_version:Default::default()})),
                members:Default::default(),rune_source,removed:Default::default()});
        }
        let blackboard = row["blackboard"].as_array().ok_or("GlobalBuffData blackboard missing")?;
        let mut unique = std::collections::BTreeSet::new();
        for pair in blackboard {
            let name = pair["key"].as_str().ok_or("GlobalBuff blackboard key missing")?.to_ascii_lowercase();
            if !unique.insert(name) { return Err(format!("{key}: duplicate GlobalBuffData blackboard key Host not installed")); }
        }
        let num = |name:&str| blackboard.iter().find(|v|v["key"].as_str().is_some_and(|s|s.eq_ignore_ascii_case(name))).and_then(|v|v["value"].as_f64());
        // Only native bool's unambiguous 0/1 input domain is enabled here.
        let set_owner_as_source = match num("set_owner_as_source") {
            None | Some(0.0) => false, Some(1.0) => true,
            Some(_) => return Err(format!("{key}: set_owner_as_source numeric conversion outside 0/1 source domain")),
        };
        if num("add_times").is_some() {
            return Err(format!("{key}: explicit add_times Entity.id counter Host not installed"));
        }
        let strings = blackboard.iter().filter_map(|v|Some((v["key"].as_str()?.to_ascii_lowercase(),v["valueStr"].as_str()?.to_string()))).collect();
        let _strings = crate::component::AbilityBbStr::set(strings);
        let buffs = fields["_buffs"].as_array().ok_or("GlobalBuff _buffs missing")?;
        for raw in buffs {
            crate::global_buff_data::load(raw).map_err(|why|format!("{key}: {why}"))?;
        }
        let native = true;
        let mut specs_by_side: [[Result<Vec<SpecId>,String>;2];3] = std::array::from_fn(|_|std::array::from_fn(|_|Ok(Vec::new())));
        for (side, classes) in specs_by_side.iter_mut().enumerate() {
            if target.side_mask & (1u32 << side) == 0 { continue; }
            for (class,out) in classes.iter_mut().enumerate() {
                {}
                let mut bound = Vec::new();
                for raw in buffs {
                    let data = crate::global_buff_data::load(raw)?;
                    let buff = match crate::component::bind_buff(&data,&num,class == 1,true) {
                        Ok(Some(buff)) => buff,
                        Ok(None) => { *out=Err(format!("{key}: source buff {} has no supported instance",data.key)); break; }
                        Err(reason) => { *out=Err(reason); break; }
                    };
                    let spec = crate::systems::components::spec_of(&buff,SourceKind::LevelGlobal,&mut self.programs);
                    let id = self.buffs.register(spec);
                    if !buff.peek.is_empty() { self.spec_peek.insert(id,buff.peek.clone()); }
                    bound.push(id);
                }
                if out.is_ok() { *out=Ok(bound); }
                {}
            }
            if let [Err(character),Err(enemy)]=classes {
                return Err(if side==0 {character.clone()}else{enemy.clone()});
            }
        }
        Ok(LevelGlobalSpec { key:key.into(), target, specs_by_side, set_owner_as_source,native:None,
            members:Default::default(),rune_source,removed:Default::default() })
    }

    /// Wire at the original GlobalBuff TryAddBuff event boundary for each
    /// newly registered Unit, including predefined and summoned units.
    pub(crate) fn level_globals_on_unit_created(&mut self, uid:Uid) {
        for global in self.level_global_specs.clone() {self.apply_level_global(&global,uid);}
    }

    /// [STUB GlobalBuff TargetOptions] Re-evaluate live conditions through
    /// the same birth attachment path. A timed effect is not refreshed each
    /// frame: only leaving and re-entering the eligible set attaches again.
    pub fn refresh_level_global_targets(&mut self) {
        for index in 0..self.level_global_specs.len() {
            let global=&self.level_global_specs[index];
            if global.native.is_some() || !global.target.changes_with_target() {continue;}
            let global=global.clone();
            for uid in 0..self.world.len() as Uid {
                if !self.world.alive[uid as usize] {
                    self.remove_level_global_member(&global,uid);
                } else if self.world.born_phase[uid as usize]==crate::world::BornPhase::PostBorn {
                    self.apply_level_global(&global,uid);
                }
            }
        }
    }

    fn remove_level_global_member(&mut self,global:&LevelGlobalSpec,uid:Uid) {
        let buffs=global.members.borrow_mut().remove(&uid).unwrap_or_default();
        for buff in buffs {self.remove_buff(buff,"global_target_leave");}
    }

    fn apply_level_global(&mut self,global:&LevelGlobalSpec,uid:Uid) {
        if global.removed.get(){return;}
        {}
        let u = uid as usize;
        let side = match self.world.side[u] { Side::Ally => 0, Side::Enemy => 1, Side::Neutral => 2 };
            if let Some(native)=&global.native {
                let result=native.state.try_add_with(&mut NativeAddHost{b:self,uid,target:&global.target,
                    buffs:&native.buffs,members:&global.members,order:&native.order,dictionary_version:&native.dictionary_version},&mut crate::data::rune_global::compare_key);
                if let Err(reason)=result {self.refuse(crate::backend::Mech::Component,
                    format!("GlobalBuff {} target {}: {reason}",global.key,self.world.unit_meta[u].id));}
                return;
            }
            match global.target.verify(self,uid) {
                Ok(true) => {
                    if global.target.advanced.is_some() && global.members.borrow().contains_key(&uid) {return;}
                    let class = {
                        if self.world.enemy[u].is_some() { Some(1) }
                        else if side != 2 && (self.world.op[u].is_some() || self.world.unit_meta[u].native_kind=="Entity") { Some(0) }
                        else { None }
                    };
                    let result = class.map(|class|global.specs_by_side[side][class].clone())
                        .unwrap_or_else(||Err(format!("native GlobalBuff target {} has no supported CLR owner Host",self.world.unit_meta[u].id)));
                    match result {
                        Ok(specs) => {
                            let tracked=global.target.advanced.is_some();
                            if tracked {global.members.borrow_mut().insert(uid,Vec::new());}
                            for spec in specs {
                                if let Some(buff)=self.add_buff(spec,uid,global.set_owner_as_source.then_some(uid)) {
                                    if tracked {global.members.borrow_mut().entry(uid).or_default().push(buff);}
                                }
                            }
                        },
                        Err(reason) => self.refuse(crate::backend::Mech::Component,
                            format!("GlobalBuff {} target {}: {reason}",global.key,self.world.unit_meta[u].id)),
                    }
                },
                Ok(false) => self.remove_level_global_member(global,uid),
                Err(reason) => {
                    self.remove_level_global_member(global,uid);
                    self.refuse(crate::backend::Mech::Component,format!("GlobalBuff {}: {reason}",global.key));
                },
            }
    }
}

/// Consumer of GlobalBuff.TryAddBuff, shared by every existing ordinary
/// registration caller (deploy/predefined/enemy/summon). Controller's list
/// construction/iteration remains its separate b-line interface.
struct NativeAddHost<'a,S:Sink>{
    b:&'a mut Battle<S>,uid:Uid,target:&'a GlobalTarget,buffs:&'a Option<Vec<Value>>,
    members:&'a std::cell::RefCell<BTreeMap<Uid,Vec<u32>>>,
    order:&'a std::cell::RefCell<Vec<Uid>>,
    dictionary_version:&'a std::cell::Cell<u32>,
}
impl<S:Sink> crate::global_buff_state::Host for NativeAddHost<'_,S>{
    fn buffs_len(&mut self)->Result<Option<usize>,String>{Ok(self.buffs.as_ref().map(Vec::len))}
    fn verify_target(&mut self)->Result<bool,String>{self.target.verify(self.b,self.uid)}
    fn verify_extra(&mut self,_:Option<&[Value]>)->Result<bool,String>{
        //  clears m_extraValidator. The ordinary Rune's OnInit source
        // callback stores the global and changes switchability only; extra
        // runtime-data/derived validator producers remain explicitly refused.
        Ok(true)
    }
    fn entity_id(&mut self)->Result<String,String>{
        self.b.world.unit_meta.get(self.uid as usize).map(|m|m.id.clone())
            .ok_or("GlobalBuff Entity.get_id0601032d owner missing".into())
    }
    fn add_buff(&mut self,index:usize,owner_source:bool,board:Option<&[Value]>)->Result<Option<u32>,String>{
        let raw=self.buffs.as_ref().and_then(|a|a.get(index)).ok_or("GlobalBuff native BuffData index missing")?;
        let data=crate::global_buff_data::load(raw)?;
        let u=self.uid as usize;
        // Side and the bare Entity label cannot establish Character CLR
        // inheritance. Bind only a concrete current Character/Enemy Host.
        let enemy=match (self.b.world.enemy[u].is_some(),self.b.world.op[u].is_some()){
            (true,false)=>true,(false,true)=>false,
            _=>return Err("GlobalBuff actual CLR owner binding Host missing".into()),
        };
        // Existing binder has an Option-valued numeric interface. Retain
        // the FIRST source error, discard its result before spec registration,
        // and propagate it; a missing Host must never become its defaults.
        let error=std::rc::Rc::new(std::cell::RefCell::new(None::<String>));
        let num=|key:&str|->Option<f64>{
            if error.borrow().is_some(){return None;}
            match board.map(|rows|crate::rune_blackboard::try_number_with(rows,key,&mut crate::data::rune_global::compare_key)).transpose(){
                Ok(value)=>value.flatten().map(f64::from),Err(why)=>{*error.borrow_mut()=Some(why);None},
            }
        };
        // Only compile-time creator queries use this scope. Drop it before
        // publishing/starting a live Buff so unrelated reentrant producers do
        // not inherit an ambient GlobalBuff compiler Blackboard.
        let bound={
            let _strings=crate::component::AbilityBbStr::set_fallible(
                board.map(<[Value]>::to_vec),crate::data::rune_global::compare_key,error.clone());
            let result=crate::component::bind_buff(&data,&num,enemy,true);
            if let Some(why)=error.borrow().clone(){return Err(why);}
            result
        };
        let Some(buff)=bound? else{return Ok(None);};
        let spec=crate::systems::components::spec_of(&buff,SourceKind::LevelGlobal,&mut self.b.programs);
        if let Some(graph)=spec.graph.as_ref(){self.b.graph_ev_mask|=graph.ev_mask();}
        let id=self.b.buffs.register(spec);
        if !buff.peek.is_empty(){self.b.spec_peek.insert(id,buff.peek.clone());}
        let epoch=self.b.node_refusal_epoch;
        let result=self.b.add_buff(id,self.uid,owner_source.then_some(self.uid));
        if self.b.node_refusal_epoch!=epoch {
            return Err("GlobalBuff Entity.AddBuff dependency refused; suffix aborted".into());
        }
        Ok(result)
    }
    fn record_buff(&mut self,buff:u32)->Result<(),String>{
        // Opaque simulator allocation handles represent the native identity
        // relation, not its numeric UID/pointer bytes. World/Buff allocations
        // are monotone and not recycled: validate the actual returned object.
        if !self.b.unit_is_valid(self.uid)? {return Err("GlobalBuff target object no longer valid".into());}
        let instance=self.b.buffs.insts.get(buff as usize).ok_or("GlobalBuff AddBuff returned missing instance")?;
        if instance.owner!=self.uid {return Err("GlobalBuff returned Buff belongs to another Entity".into());}
        let mut members=self.members.borrow_mut();
        if !members.contains_key(&self.uid){
            self.order.borrow_mut().push(self.uid);
            self.dictionary_version.set(self.dictionary_version.get().wrapping_add(1));
        }
        members.entry(self.uid).or_default().push(buff);
        Ok(())
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod rune_global_host_tests {
    use super::*;
    use crate::{event::NullSink,fp::Fp,snapshot::Direction};

    fn field()->Battle<NullSink> {field_difficulty("NORMAL")}
    fn field_difficulty(difficulty:&str)->Battle<NullSink> {
        let data=crate::c10e_tests::data().expect("pinned gamedata");
        let mut s=crate::c13_tests::basic();
        s.level_id="Obt/Roguelike/RO1/level_rogue1_3-5".into();
        s.difficulty=difficulty.into();
        s.squad.retain(|c|c.char_id=="char_124_kroos");
        s.deploy_script.clear();s.skill_script.clear();s.max_ticks=120;
        let b=Battle::new(data,&s,NullSink,true).unwrap();
        // The elite input's ebuff_attribute is EAttribuesMul, the same
        // native Type as enemy_attribute_mul (rune_class_registry::host_spelling).
        assert!(b.refused.is_empty(),"{difficulty}: {:?}",b.refused);
        b
    }

    #[test]
    // TEXT 斗兽笼 normal Rune hp_ratio0.5: the real neutral global Buff runs
    // ON_OWNER_POST_BORN on the recruited Character, through normal damage.
    fn rune_global_real_deployment_damage_and_remove_recreate_lifetime() {
        let mut b=field();assert_eq!(b.n_squad,1,"additional token templates are not recruited squad members");
        let owner=b.deploy_squad_unit(0,crate::data::Cell{row:1,col:3},Direction::Right,0);
        assert!(b.refused.is_empty(),"{:?}",b.refused);
        let max=b.world.stats[owner as usize].max_hp;
        let hp=max-max.mul(Fp::from_data(0.5));
        assert_eq!(b.world.hp[owner as usize],hp,"original Rune must actually damage the deployed owner");
        let id=b.level.global_runes[0].global_id.unwrap();
        let old=b.level_global_specs[id].members.borrow()[&owner].clone();
        assert!(!old.is_empty());assert!(old.iter().all(|&i|b.buffs.spec_of(i).key=="[g]deploy_damage"));
        b.set_level_rune_runtime_enabled(0,false).unwrap();
        assert!(b.level_global_specs[id].removed.get());
        assert!(old.iter().all(|&i|b.buffs.insts[i as usize].finished));
        assert_eq!(b.level.global_runes[0].global_id,None);
        b.set_level_rune_runtime_enabled(0,true).unwrap();
        let fresh=b.level.global_runes[0].global_id.unwrap();assert_ne!(fresh,id);
        assert!(!b.level_global_specs[fresh].members.borrow()[&owner].is_empty());
        assert_eq!(b.world.hp[owner as usize],hp,"reattachment must not synthesize a second PostBorn event");
        assert!(b.refused.is_empty(),"{:?}",b.refused);
    }

    #[test]
    fn rune_global_unknown_source_identity_cannot_be_admitted() {
        let mut b=field();
        let mut row=b.level.global_runes[0].global_data.clone().unwrap();
        row["source"]=serde_json::json!({"rune":999});
        assert!(b.compile_level_global(&row).is_err());
        row["source"]=serde_json::json!({"id":0});
        assert!(b.compile_level_global(&row).is_err());
        row["source"]=serde_json::json!({"rune":0});row["blackboard"]=serde_json::json!([]);
        assert!(b.compile_level_global(&row).is_err(),"a source identity must own the actual data object");
    }

    #[test]
    // Same native class, elite difficulty selects its actual hp_ratio0.7 row.
    fn rune_global_elite_uses_the_original_seventy_percent_loss() {
        let mut b=field_difficulty("FOUR_STAR");
        let retained=b.refused.clone();
        let owner=b.deploy_squad_unit(0,crate::data::Cell{row:1,col:3},Direction::Right,0);
        let max=b.world.stats[owner as usize].max_hp;
        assert_eq!(b.world.hp[owner as usize],max-max.mul(Fp::from_data(0.7)));
        assert_eq!(b.refused,retained,"global Host adds no refusal");
    }
}

#[cfg(all(test, feature = "repo-tests"))]
#[path="level_globals_admission_tests.rs"]
mod admission_tests;
