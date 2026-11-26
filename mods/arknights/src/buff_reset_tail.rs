//! Buff.Reset ordinary tail. Executable resistance fields precede fallible
//! Attributes/actions/override/status/shield children; no Reset success tag.
use crate::{ability_context::Reference,buff_binding::{Handle,Known}};
use std::collections::BTreeMap;
#[derive(Clone,Debug,Default)]pub struct Fields{
    pub array:Known<Option<Handle>>,pub mask:Known<u64>,pub flags:[Known<u8>;3],
    pub priority:Known<i32>, // Buff+21c, independent of onEventPriority+218.
}
#[derive(Default)]pub struct Array{pub length:Known<u32>,pub values:BTreeMap<u32,Known<i64>>}
#[derive(Default)]pub struct Arena{arrays:BTreeMap<Handle,Array>,pub actions:crate::buff_load_actions::Arena}
impl Arena{
    /// Actual array identity/length, no allocated or default FP[46] backing.
    pub fn fields(&mut self,id:Handle)->&mut Array{self.arrays.entry(id).or_default()}
    pub fn length(&self,id:Handle)->Result<u32,String>{self.arrays.get(&id).and_then(|a|a.length.read()).ok_or("Buff resistance actual array length+18 producer Host missing".into())}
    pub fn value(&self,id:Handle,index:u32)->Result<i64,String>{self.arrays.get(&id).and_then(|a|a.values.get(&index)).and_then(Known::read).ok_or("actual FP array element producer Host missing".into())}
    pub fn store(&mut self,id:Handle,index:u32,value:i64)->Result<(),String>{
        // The source bounds read already established the physical slot. The
        // store overwrites it even when its former value was not observed.
        let a=self.arrays.get_mut(&id).ok_or("Buff resistance actual array record missing at store")?;
        a.values.entry(index).or_default().write(value);Ok(())
    }
}
pub trait ResistanceHost{
    fn array(&mut self)->Result<Option<Handle>,String>;
    fn fp_zero(&mut self)->Result<i64,String>;
    fn length(&mut self,array:Handle)->Result<u32,String>;
    fn store(&mut self,array:Handle,index:u32,value:i64)->Result<(),String>;
    fn clear_mask(&mut self)->Result<(),String>;
}
///  C386-403, reset-tail-source.asm L581-602: captured mask was
/// loaded at25de850 BEFORE refresh/clear flags. For every index, capture
/// array BEFORE FP class/callee, then null/bounds/store. Clear mask only
/// after all46 stores. A zero captured mask reads no array or FP class.
pub fn resistance(mask:u64,h:&mut impl ResistanceHost)->Result<(),String>{
    if mask==0{return Ok(())}
    for index in 0..46{
        let array=h.array()?;let zero=h.fp_zero()?;
        let array=array.ok_or("Buff.Reset null resistance array+68 after FP conversion")?;
        if index>=h.length(array)?{return Err("Buff.Reset resistance array bounds".into())}
        h.store(array,index,zero)?;
    }
    h.clear_mask()
}
#[derive(Clone,Copy,Debug)]pub enum Cast{Inline(Option<Reference>),Runtime(Option<Reference>)}
pub trait Host:ResistanceHost{
    fn config_data(&mut self)->Result<Option<Handle>,String>;
    fn data_attributes(&mut self,data:Handle)->Result<Option<Handle>,String>;
    fn stack(&mut self)->Result<i32,String>;
    fn load_attributes(&mut self,data:Option<Handle>,stack:i32)->Result<(),String>;
    fn config_template(&mut self)->Result<Option<Handle>,String>;
    fn template_actions(&mut self,template:Handle)->Result<Option<Handle>,String>;
    fn load_actions(&mut self,actions:Option<Handle>)->Result<(),String>;
    fn calculate_priority(&mut self)->Result<i32,String>;
    fn set_priority(&mut self,value:i32)->Result<(),String>;
    fn independent_character_source(&mut self,data:Handle)->Result<u8,String>;
    fn as_character(&mut self,source:Reference)->Result<Cast,String>;
    fn data_override_key(&mut self,data:Handle)->Result<Option<Handle>,String>;
    fn format_base(&mut self,key:Option<Handle>)->Result<Option<Handle>,String>;
    fn character_unity_null(&mut self,source:Option<Reference>)->Result<u32,String>;
    fn card_uid(&mut self,source:Reference)->Result<i32,String>;
    fn format_card(&mut self,base:Option<Handle>,uid:i32)->Result<Option<Handle>,String>;
    fn container(&mut self)->Result<Option<Handle>,String>;
    fn find_override(&mut self,container:Handle,base:Option<Handle>)->Result<Option<Handle>,String>;
    fn set_override(&mut self,key:Option<Handle>)->Result<(),String>;
    fn override_key(&mut self)->Result<Option<Handle>,String>;
    fn update_override(&mut self,container:Handle,base:Option<Handle>,key:Option<Handle>)->Result<(),String>;
    fn init_status(&mut self)->Result<u32,String>;
    fn init_slow(&mut self,status:u8)->Result<u32,String>;
    fn init_ep(&mut self)->Result<u32,String>;
    fn write_flag(&mut self,index:usize,value:u8)->Result<(),String>;
    fn init_shield(&mut self)->Result<(),String>;
}
fn data(h:&mut impl Host)->Result<Handle,String>{h.config_data()?.ok_or("Buff.Reset tail null captured config.data".into())}
fn container(h:&mut impl Host)->Result<Handle,String>{h.container()?.ok_or("Buff.Reset tail null container at override map call".into())}
///  C404-474 / ARM25de8b8..25dec04 (L603-814). Config is the
/// original unboxed two-pointer value. All children have their own entry and
/// patch/CLR/dispatch obligations, not an ordinary mode inherited from Reset.
pub fn run(mask:u64,source:Option<Reference>,h:&mut impl Host)->Result<(),String>{
    resistance(mask,h)?;
    let d=data(h)?;let attributes=h.data_attributes(d)?;let stack=h.stack()?;
    h.load_attributes(attributes,stack)?;
    let template=h.config_template()?.ok_or("Buff.Reset tail null captured config.template")?;
    let actions=h.template_actions(template)?;h.load_actions(actions)?;
    let priority=h.calculate_priority()?;h.set_priority(priority)?;
    let mut d=data(h)?;
    if h.independent_character_source(d)?==0{
        let key=h.data_override_key(d)?;h.set_override(key)?;
    }else{
        // Raw source null skips the cast. Only the runtime-cast branch
        // reloads config.data; the inline class check preserves captured d.
        let character=match source{Some(s)=>match h.as_character(s)?{
            Cast::Inline(c)=>c,Cast::Runtime(c)=>{d=data(h)?;c}
        },None=>None};
        let key=h.data_override_key(d)?;let base=h.format_base(key)?;
        if h.character_unity_null(character)?&1==0{
            let character=character.ok_or("Buff.Reset raw null Character after false Unity result")?;
            let uid=h.card_uid(character)?;let key=h.format_card(base,uid)?;
            h.set_override(key)?;let key=h.override_key()?;
            let owner=container(h)?;h.update_override(owner,base,key)?;
        }else{
            let owner=container(h)?;let key=h.find_override(owner,base)?;h.set_override(key)?;
        }
    }
    let status=(h.init_status()?&1)as u8;h.write_flag(0,status)?;
    let slow=(h.init_slow(status)?&1)as u8;h.write_flag(1,slow)?;
    let ep=(h.init_ep()?&1)as u8;h.write_flag(2,ep)?;h.init_shield()
}
