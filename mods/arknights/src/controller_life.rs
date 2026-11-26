//! Current81 Controller life APIs. Field state is distinct from the old
//! battle scalar and input Options; raw wrapped values stay twenty bytes.
//! ASM line references: out/T15b/controller-life-source.asm (receipt SHA).
use crate::{buff_binding::{Handle,Known},obscured_int::Value,ability_context::Reference};
use std::collections::BTreeMap;
pub const GET_MAX:u32=0x0600fc40;pub const GET_LIFE:u32=0x0600fc42;
pub const SET_LIFE:u32=0x0600fc43;pub const MODIFY:u32=0x0600fc7a;
pub const PLAYING:u32=0x0600fc19;pub const STATE:u32=0x0600fc34;
pub const SIDE:u32=0x0600fbc3;pub const MODE:u32=0x0600fc09;pub const EVENT_POOL:u32=0x0600fbfe;
#[derive(Clone,Copy,Debug)]pub enum Dictionary{Life,Temp,LossEnemy,LossOther}
#[derive(Clone,Debug,Default)]pub struct Fields{
    pub state:Known<i32>,pub player_side:Known<i32>,pub maximum:Known<Value>,
    pub life_dict:Known<Option<Handle>>,pub temp_dict:Known<Option<Handle>>,pub character_limit_dict:Known<Option<Handle>>,
    pub loss_enemy_dict:Known<Option<Handle>>,pub loss_other_dict:Known<Option<Handle>>,
    pub mode:Known<Option<Handle>>,pub event_pool:Known<Option<Handle>>,
}
#[derive(Default)]pub struct Runtime{
    pub fields:Fields,pub class_ready:Known<bool>,
    pub dictionaries:crate::list_dict_life::Arena,
    pub unity:crate::unity_object::Arena,
    pub dictionary_ctor:crate::controller_dictionary_stage::Inputs,
    pub metadata:BTreeMap<u32,Known<bool>>,pub patches:BTreeMap<u32,Known<Option<Handle>>>,
    pub obscured_class:Known<bool>,pub crypto_key:Known<i32>,pub crypto_key_storage:Known<bool>,
    pub obscured_metadata:BTreeMap<u32,Known<bool>>,
    pub detector_running:Known<u32>,pub detection_metadata:Known<bool>,pub detector:Known<Option<Handle>>,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub struct Modifier(pub [u8;136]);
pub trait Host{
    fn enter(&mut self,token:u32)->Result<(),String>;
    fn is_playing(&mut self)->Result<bool,String>;
    fn player_side(&mut self)->Result<i32,String>;
    fn maximum(&mut self)->Result<Value,String>;
    fn dictionary(&mut self)->Result<Option<Handle>,String>;
    fn initial_dictionary(&mut self,which:Dictionary)->Result<Option<Handle>,String>;
    fn get(&mut self,dictionary:Handle,side:i32)->Result<Value,String>;
    fn set(&mut self,dictionary:Handle,side:i32,value:Value)->Result<(),String>;
    fn wrap(&mut self,value:i32)->Result<Value,String>;
    fn unwrap(&mut self,value:Value)->Result<i32,String>;
    fn obscured_class(&mut self)->Result<(),String>;
    fn game_mode(&mut self)->Result<Option<Handle>,String>;
    fn life_empty(&mut self,mode:Handle,side:i32)->Result<(),String>;
    fn modifier_class(&mut self)->Result<(),String>;
    fn new_modifier(&mut self,value:i32,source:Option<Reference>,side:i32)->Result<Modifier,String>;
    fn shared_flag(&mut self,modifier:&mut Modifier,flag:u32)->Result<(),String>;
    fn apply_global(&mut self,modifier:&mut Modifier,source:Option<Reference>)->Result<bool,String>;
    fn modify_mode(&mut self,mode:Handle,modifier:&mut Modifier)->Result<(),String>;
    fn event_pool(&mut self)->Result<Option<Handle>,String>;
    fn final_delta(&mut self,modifier:&mut Modifier)->Result<i64,String>;
    fn box_fp(&mut self,value:i64)->Result<Option<Handle>,String>;
    fn emit(&mut self,pool:Handle,event:i32,value:Option<Handle>)->Result<(),String>;
    fn audio_class(&mut self)->Result<(),String>;
    fn audio(&mut self)->Result<(),String>;
}
///  ASM L1-53/full212B/ARM259a5ec..630: copy raw Controller+238 before
/// the caller's ObscuredInt class/implicit conversion. Not Options.maxLife.
pub fn maximum(h:&mut impl Host)->Result<i32,String>{h.enter(GET_MAX)?;let v=h.maximum()?;h.obscured_class()?;h.unwrap(v)}
///  ASM L54-133/full320B/ARM259a7c8..858: capture dict BEFORE side0 getter.
/// Getter returns a wrapped value copy; its local decrypt is not a dict write.
pub fn get(side:i32,h:&mut impl Host)->Result<i32,String>{
    h.enter(GET_LIFE)?;let dictionary=h.dictionary()?;
    let side=if side==0{h.player_side()?}else{side};
    let dictionary=dictionary.ok_or("Controller.GetLifePoint0600fc42 null life dictionary+b8")?;
    let value=h.get(dictionary,side)?;h.obscured_class()?;h.unwrap(value)
}
///  ASM L134-339/full824B/ARM259a930..aba8: isPlaying OR force bit0, then
/// resolve side0, wrap BEFORE captured-dict null test, set, FRESH dict/get,
/// <=0 writes wrapped0 before FRESH mode getter/OnLifePointEmpty.
pub fn set(value:i32,side:i32,force:u8,h:&mut impl Host)->Result<(),String>{
    h.enter(SET_LIFE)?;
    if !h.is_playing()? && force&1==0{return Ok(())}
    let side=if side==0{h.player_side()?}else{side};
    let dictionary=h.dictionary()?;h.obscured_class()?;let value=h.wrap(value)?;
    let dictionary=dictionary.ok_or("Controller.SetLifePoint0600fc43 null captured life dictionary after wrap")?;
    h.set(dictionary,side,value)?;
    let dictionary=h.dictionary()?.ok_or("Controller.SetLifePoint0600fc43 null fresh life dictionary")?;
    let value=h.get(dictionary,side)?;let value=h.unwrap(value)?;
    if value>0{return Ok(())}
    let dictionary=h.dictionary()?;h.obscured_class()?;let zero=h.wrap(0)?;
    let dictionary=dictionary.ok_or("Controller.SetLifePoint0600fc43 null clamp dictionary after wrap")?;
    h.set(dictionary,side,zero)?;
    let mode=h.game_mode()?.ok_or("Controller.SetLifePoint0600fc43 null game mode after zero write")?;
    h.life_empty(mode,side)
}
///  ASM L818-2353/current6144B/ARM25b7848..7978 ONLY. Caller must have reached
/// this point in the actual sorted-side loop (after CostManager). Captures
/// each dictionary before conversion; not a complete LoadGame initializer.
pub fn initialize_side_fragment(side:i32,h:&mut impl Host)->Result<(),String>{
    for which in [Dictionary::Life,Dictionary::Temp,Dictionary::LossEnemy,Dictionary::LossOther]{
        let dictionary=h.initial_dictionary(which)?;
        let input=if matches!(which,Dictionary::Life){maximum(h)?}else{0};
        // fd31 has no extra caller class check here; op_Implicit's ctor does.
        let value=h.wrap(input)?;
        let dictionary=dictionary.ok_or_else(||format!("LoadGameWithRune0600fd31 null {which:?} dictionary after conversion"))?;
        h.set(dictionary,side,value)?;
    }
    Ok(())
}
///  Cordinary L54-128/full780B: modifier/Global/Mode/event0x22
/// and audio. No direct i64 life += delta, and no assumed default mode body.
pub fn modify(value:i32,source:Option<Reference>,side:i32,exit:u8,h:&mut impl Host)->Result<bool,String>{
    h.enter(MODIFY)?;if !h.is_playing()?{return Ok(false)}
    h.modifier_class()?;let mut m=h.new_modifier(value,source,side)?;
    if exit&1!=0{h.modifier_class()?;h.shared_flag(&mut m,0x200)?;}
    if !h.apply_global(&mut m,source)?{return Ok(false)}
    let mode=h.game_mode()?.ok_or("Controller.ModifyLifePoint0600fc7a null game mode")?;
    h.modify_mode(mode,&mut m)?;
    let pool=h.event_pool()?;h.modifier_class()?;let delta=h.final_delta(&mut m)?;let boxed=h.box_fp(delta)?;
    let pool=pool.ok_or("Controller.ModifyLifePoint0600fc7a null event pool after box")?;
    h.emit(pool,0x22,boxed)?;h.audio_class()?;h.audio()?;Ok(true)
}
