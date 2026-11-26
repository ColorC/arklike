//! Source Options value producer and Ability.DoSetData field subchain.
//! This does not claim native SetData unique-ID allocation or EnemySkill Init.
use std::sync::Arc;
use serde_json::Value;
use crate::{active_buff_lifetime::{Pair,board,try_float},enemy_skill_objects::SkillObject,world::Uid};

pub type Board = Arc<Vec<Pair>>;
#[derive(Clone,Debug)]
pub struct Options {
    pub blackboard: Option<Board>,
    pub signal_id: Option<String>,
    pub range_id: Option<String>,
    pub range_radius: f32,
    pub family_group: i32,
}
fn original_bool(v:i32,name:&str)->Result<bool,String>{match v{0=>Ok(false),1=>Ok(true),_=>Err(format!("Options original {name} bool invalid"))}}

/// AssignData L70-97 constructs all five fields before Ability.SetData.
/// Names come from the original GameObject input, NOT ESkillData.prefabKey.
/// +c80 -> slot180 -> Enemy.GetModeRangeRadius -> default
/// (virtual-dispatch), then _GetRangeRadius current ARM266864c..26686bc.
pub fn enemy_options(object:&SkillObject,row:&Value,owner_id:&str,raw_radius:Option<f32>)->Result<Options,String>{
    let raw=row.get("blackboard").ok_or("Options original ESkillData.blackboard missing")?;
    let blackboard=if raw.is_null(){None}else{Some(Arc::new(board(raw)?))};
    let signal_id=if original_bool(object.settings.add_enemy_id_to_signal,"_addEnemyIdToSignalId")? {
        // Current metadata literal0xcbc49e0: "{0}.{1}". Entity.id is the
        // assigned EnemyData.key, never prefab/uid/tmplId.
        Some(format!("{}.{}",owner_id,object.skill_key))
    }else{Some(object.skill_key.clone())};
    // Native owner getter executes before the blackboard query. Missing raw
    // Single is an error even when a board might override its eventual value.
    let mut range_radius=raw_radius.ok_or("Options native Enemy.defaultRangeRadius Single input missing")?;
    if let Some(bb)=&blackboard {
        // Literal0xcbbdfd0 = range_radius; GetFloatOrDefault with
        // showWarning=false preserves Single until its final caller uses it.
        if let Some(value)=try_float(bb,"range_radius")?{range_radius=value;}
    }
    let family_group=if original_bool(object.settings.cast_like_attack,"_castLikeAttack")?{0}else{2};
    // get_familyGroup L38: (!castLikeAttack)<<1, not familyMask.
    Ok(Options{blackboard,signal_id,range_id:None,range_radius,family_group})
}

fn nullable_string<'a>(v:&'a Value,key:&str)->Result<Option<&'a str>,String>{
    match v.get(key){Some(Value::Null)=>Ok(None),Some(Value::String(s))=>Ok(Some(s)),
        _=>Err(format!("Options original metadata {key} missing/invalid"))}
}

pub trait Host {
    ///  L59-62 converts into a local ObjectPtr before publishing +50.
    fn owner_pointer(&mut self,owner:Option<Uid>)->Result<crate::ability_context::Pointer,String>;
    fn generate_prefix(&mut self,source:&Board,prefix:&str)->Result<Board,String>;
    fn selector_is_null(&mut self)->Result<bool,String>;
    fn selector_set_data(&mut self,board:Board)->Result<(),String>;
}

#[derive(Clone,Debug,Default)]
pub struct State {
    /// Logical caller binding, not a native instance ID or the +50 field.
    pub owner:Option<Option<Uid>>,
    /// Stable ObjectPtr field at +50; callbacks read its current two words.
    pub owner_pointer:crate::object_ptr::Field,
    pub blackboard:Option<Board>,
    pub options:Option<Options>,
    /// Adapter bookkeeping, not native Ability fields.
    pub completed:bool,
    pub failure:Option<String>,
}
impl State {
    /// Ability.DoSetData L50-117 ordinary field order. The source
    /// owner ObjectPtr is written first; dependency errors retain that prefix.
    pub fn do_set_data(&mut self,owner:Option<Uid>,options:Options,fields:&Value,h:&mut impl Host)->Result<(),String>{
        //  L59-62 / ARM255283c..2552848: failed conversion cannot
        // publish the wrapper's partially constructed temporary to +50.
        let pointer=h.owner_pointer(owner)?;
        self.owner_pointer.publish(pointer);
        self.owner=Some(owner);
        self.data_after_owner(options,fields,h)
    }

    fn data_after_owner(&mut self,mut options:Options,fields:&Value,h:&mut impl Host)->Result<(),String>{
        let bb=match &options.blackboard {
            None=>Arc::new(Vec::new()), // new Blackboard
            Some(source)=>{
                match nullable_string(&fields["_metadata"],"blackboardPrefix")?{
                    Some(prefix) if !prefix.is_empty()=>h.generate_prefix(source,prefix)?,
                    _=>Arc::new(source.as_ref().clone()), // copy ctor
                }
            }
        };
        self.blackboard=Some(bb.clone());
        options.blackboard=Some(bb.clone());
        if let Some(alias)=nullable_string(&fields["_metadata"],"namedAsAlias")?.filter(|s|!s.is_empty()){
            options.signal_id=Some(match options.signal_id.as_deref().filter(|s|!s.is_empty()){
                Some(prefix)=>format!("{prefix}.{alias}"),None=>alias.to_owned(),
            });
        }
        // set_options L50-57 writes all32B. get_options
        // reads the same32B; both blackboard references must be identical.
        self.options=Some(options);
        if !h.selector_is_null()? {h.selector_set_data(bb)?;}
        Ok(())
    }
    /// Ability.get_signalId L39-40 reads get_options.signalId.
    /// A known null signal is valid data; an unproduced Options is Err.
    pub fn signal_id(&self)->Result<Option<String>,String>{
        Ok(self.options.as_ref().ok_or("Ability.Options field producer missing")?.signal_id.clone())
    }
}
