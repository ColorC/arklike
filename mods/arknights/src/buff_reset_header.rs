//! Ordinary Buff.Reset header, ending before extraBlackboard alias/copy.
//! These logical handles are original-object transport, never native addresses
//! or permission to construct BuffConfig from an interpreter BuffSpec/UID.
use crate::{ability_context::{Pointer,Reference},buff_binding::{Handle,Known,ResetHost}};
use std::collections::BTreeMap;

#[derive(Clone,Copy,Debug)]
pub struct Config {pub template:Option<Handle>,pub data:Option<Handle>}
#[derive(Clone,Copy,Debug)]
pub struct Args {
    pub config:Config,pub container:Option<Handle>,pub source:Option<Reference>,
    pub ability:Option<Reference>,pub projectile:Option<Reference>,
    pub extra_blackboard:Option<Handle>,pub extra_blackboard2:Option<Handle>,
}
#[derive(Clone,Debug,Default)]
pub struct Data {
    pub key:Known<Option<Handle>>,pub override_effect:Known<Option<Handle>>,
    pub override_priority:Known<u8>,pub priority:Known<i32>,
    pub audio:Known<Option<Handle>>,pub direction:Known<u8>,
    //  C208-277: original fields consumed by the next stage.
    pub duration_key:Known<Option<Handle>>,pub remaining_key:Known<Option<Handle>>,
    pub strip:Known<u8>,pub own_blackboard:Known<Option<Handle>>,
    pub timing:crate::buff_reset_timing::Data,
    pub independent_character_source:Known<u8>, // BuffData+58
    pub buff_priority:Known<i32>, // +a8, distinct from onEventPriority+6c.
    pub priority_keys:Known<Option<Handle>>, // original BuffData+b0 String.
    // data+21..27 -> Buff+1f0..1f4,+1f7,+1f8, raw bytes, not Boolean setters.
    pub gates:[Known<u8>;7],
}
#[derive(Clone,Debug,Default)]
pub struct Template {pub effect:Known<Option<Handle>>,pub priority:Known<i32>,pub actions:Known<Option<Handle>>}
#[derive(Clone,Debug,Default)]
pub struct Fields {
    pub key:Known<Option<Handle>>,pub effect:Known<Option<Handle>>,
    pub direction:Known<u8>,pub priority:Known<i32>,pub audio:Known<Option<Handle>>,
    pub gates:[Known<u8>;7],
}
#[derive(Default)]
pub struct Inputs {
    data:BTreeMap<Handle,Data>,templates:BTreeMap<Handle,Template>,
    string_lengths:BTreeMap<Handle,Known<i32>>,
}
impl Inputs {
    // Producer interfaces: allocation leaves fields unproduced. Neither an
    // asset name nor an interpreter spec automatically registers these objects.
    pub fn data_fields(&mut self,id:Handle)->Data{self.data.entry(id).or_default().clone()}
    pub fn template_fields(&mut self,id:Handle)->Template{self.templates.entry(id).or_default().clone()}
    pub fn string_length(&mut self,id:Handle)->Known<i32>{self.string_lengths.entry(id).or_default().clone()}
    pub fn data(&self,id:Handle)->Result<Data,String>{self.data.get(&id).cloned().ok_or_else(||"BuffData actual object/field producer Host missing (0600fe5e)".into())}
    pub fn template(&self,id:Handle)->Result<Template,String>{self.templates.get(&id).cloned().ok_or_else(||"BuffTemplate actual object/field producer Host missing (0601312b/c)".into())}
    /// mscorlib full28B, reset-source-final.asm L34-40: null OR raw length+10==0.
    /// UTF-8 byte count, a name lookup or unknown length cannot supply this LDR.
    pub fn string_empty(&self,id:Option<Handle>)->Result<bool,String>{
        let Some(id)=id else{return Ok(true)};
        let n=self.string_lengths.get(&id).and_then(Known::read)
            .ok_or("String.IsNullOrEmpty060002a0 actual length+10 field producer Host missing")?;
        Ok(n==0)
    }
}

pub trait ConfigHost {
    fn config_data(&mut self)->Result<Option<Handle>,String>;
    fn config_template(&mut self)->Result<Option<Handle>,String>;
    fn override_effect(&mut self,data:Handle)->Result<Option<Handle>,String>;
    fn template_effect(&mut self,template:Handle)->Result<Option<Handle>,String>;
    fn string_empty(&mut self,string:Option<Handle>)->Result<bool,String>;
    fn override_priority(&mut self,data:Handle)->Result<u8,String>;
    fn data_priority(&mut self,data:Handle)->Result<i32,String>;
    fn template_priority(&mut self,template:Handle)->Result<i32,String>;
}
///  current76B, reset-source-final.asm L1-19 (2a71900..2a7194c). Config is an unboxed
/// two-word value (template+0,data+8). Re-read data after IsNullOrEmpty;
/// fallback template null throws, while a raw null effect is a valid return.
pub fn effect(h:&mut impl ConfigHost)->Result<Option<Handle>,String>{
    let data=h.config_data()?.ok_or("BuffConfig.GetEffectKey0601312b null data")?;
    let value=h.override_effect(data)?;
    if h.string_empty(value)? {
        let template=h.config_template()?.ok_or("BuffConfig.GetEffectKey0601312b null template")?;
        h.template_effect(template)
    } else {
        let data=h.config_data()?.ok_or("BuffConfig.GetEffectKey0601312b null data after string test")?;
        h.override_effect(data)
    }
}
///  current56B, reset-source-final.asm L20-33 (2a7194c..2a71984). Branch on the raw byte
/// (nonzero), retain this data pointer, then select data+6c OR template+20.
pub fn priority(h:&mut impl ConfigHost)->Result<i32,String>{
    let data=h.config_data()?.ok_or("BuffConfig.GetOnEventPriority0601312c null data")?;
    if h.override_priority(data)?!=0 {h.data_priority(data)}
    else {let template=h.config_template()?.ok_or("BuffConfig.GetOnEventPriority0601312c null template")?;h.template_priority(template)}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Slot {Source,Ability,Projectile}
pub trait Host:ResetHost+ConfigHost {
    fn data_key(&mut self,data:Handle)->Result<Option<Handle>,String>;
    fn set_key(&mut self,key:Option<Handle>)->Result<(),String>;
    fn set_effect(&mut self,key:Option<Handle>)->Result<(),String>;
    fn data_direction(&mut self,data:Handle)->Result<u8,String>;
    fn set_direction(&mut self,value:u8)->Result<(),String>;
    fn set_priority(&mut self,value:i32)->Result<(),String>;
    fn data_audio(&mut self,data:Handle)->Result<Option<Handle>,String>;
    fn set_audio(&mut self,value:Option<Handle>)->Result<(),String>;
    fn audio(&mut self)->Result<Option<Handle>,String>;
    fn source_unity_nonnull(&mut self,source:Option<Reference>)->Result<bool,String>;
    fn source_is_character(&mut self,source:Reference)->Result<bool,String>;
    fn audio_targets(&mut self)->Result<Option<Handle>,String>;
    fn audio_length(&mut self,array:Handle)->Result<i32,String>;
    fn audio_target(&mut self,array:Handle,index:u32)->Result<Option<Handle>,String>;
    // +810 -> slot109 -> Entity.TryHookAudio, Character,
    // Enemy (virtual-dispatch). Original first string out is ignored; second
    // string out is used even when null. A false bool ignores both outs.
    fn hook_audio(&mut self,source:Reference,signal:Option<Handle>,subsignal:Option<Handle>)->Result<(bool,Option<Handle>),String>;
    fn wrap(&mut self,slot:Slot,object:Option<Reference>)->Result<Pointer,String>;
    fn write_pointer(&mut self,slot:Slot,pointer:Pointer)->Result<(),String>;
    fn pointer_barrier(&mut self,slot:Slot)->Result<(),String>;
    fn data_gate(&mut self,data:Handle,index:usize)->Result<u8,String>;
    fn write_gate(&mut self,index:usize,value:u8)->Result<(),String>;
}

///  loaded-C L93-170, reset-source-final.asm L253-543, prefix ending25de3dc.
/// Leaves all later lifecycle bytes, BB, timers and actions untouched. There
pub fn run(args:Args,h:&mut impl Host)->Result<(),String>{
    let data=crate::buff_binding::reset_binding(args.config.data,args.container,h)?;
    let key=h.data_key(data)?;h.set_key(key)?;
    let key=effect(h)?;h.set_effect(key)?;
    let data=h.config_data()?.ok_or("Buff.Reset0600fe5e null data before direction")?;
    let direction=h.data_direction(data)?;h.set_direction(direction)?;
    let value=priority(h)?;h.set_priority(value)?;
    let data=h.config_data()?.ok_or("Buff.Reset0600fe5e null data before audio")?;
    let audio=h.data_audio(data)?;h.set_audio(audio)?;
    let audio=h.audio()?;
    if !h.string_empty(audio)? && h.source_unity_nonnull(args.source)? {
        // Source C114: even after Unity's result the raw pointer is checked.
        if let Some(source)=args.source {
            if h.source_is_character(source)? {
                let array=h.audio_targets()?.ok_or("Buff.Reset0600fe5e null audio signal array")?;
                let mut length=h.audio_length(array)?;
                if length>0 {
                    let mut index=0u32;
                    loop {
                        if index>=length as u32{return Err("Buff.Reset0600fe5e audio index out of range".into())}
                        let signal=h.audio_target(array,index)?;
                        let subsignal=h.audio()?; // fresh property getter each iteration
                        let (handled,replacement)=h.hook_audio(source,signal,subsignal)?;
                        if handled {h.set_audio(replacement)?;break;}
                        length=h.audio_length(array)?;index+=1;
                        if i64::from(index)>=i64::from(length){break;}
                    }
                }
            }
        }
    }
    // C154-162: actual shared Wrap64b8ccc, separate return local, publish only
    // after success, then managed barrier. Do not use op_Implicit or UID.
    for (slot,object) in [(Slot::Source,args.source),(Slot::Ability,args.ability),(Slot::Projectile,args.projectile)] {
        let pointer=h.wrap(slot,object)?;h.write_pointer(slot,pointer)?;h.pointer_barrier(slot)?;
    }
    // One data reload/check before seven ordered raw loads/stores.
    let data=h.config_data()?.ok_or("Buff.Reset0600fe5e null data before gate copies")?;
    for index in 0..7 {let value=h.data_gate(data,index)?;h.write_gate(index,value)?;}
    Ok(())
}
