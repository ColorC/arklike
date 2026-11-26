//! Reset's blackboard composition continuation. Native children remain
//! fallible; completing this stage is never completing Buff.Reset.
use crate::{buff_binding::{Handle,Known},collection_ctor::Id};
use std::collections::BTreeMap;

#[derive(Clone,Debug,Default)]
pub struct Fields {
    pub blackboard:Known<Option<Handle>>, // Buff+b8, original ctor producer
    pub derived:Known<Option<Id>>,        // Buff+270, List<ObjectPtr<Buff>>
    // +1f9 started/finished/actuallyFinished/needRemove/actuallyEnabled/
    // lateEnabled/manuallyEnabled. +200 valid is deliberately separate.
    pub status:[Known<u8>;7],pub valid:Known<u8>,pub life_time:Known<i64>,
    pub timing:crate::buff_reset_timing::Fields,
}
#[derive(Clone,Debug,Default)]
pub struct ListFields {
    pub items:Known<Option<Handle>>,pub size:Known<i32>,pub version:Known<i32>,
}
#[derive(Default)]
pub struct Arena {
    lists:BTreeMap<Handle,ListFields>,
    pub query:crate::blackboard_query::Arena,
    pub duration:Known<Option<Handle>>,pub remaining:Known<Option<Handle>>,
    pub prefix_format:Known<Option<Handle>>,
}
impl Arena {
    /// Original-object producer interface; registering an identity leaves
    /// every List<DataPair> field unknown, including size and version.
    pub fn fields(&mut self,id:Handle)->ListFields{self.lists.entry(id).or_default().clone()}
    pub fn list(&self,id:Handle)->Result<ListFields,String>{self.lists.get(&id).cloned().ok_or_else(||"Blackboard original List<DataPair> field producer Host missing".into())}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum List {Blackboard(Handle),Derived(Id)}
pub trait ClearHost {
    type Array:Copy;
    fn size_version(&mut self,list:List)->Result<(i32,i32),String>;
    fn write_size_version(&mut self,list:List,size:i32,version:i32)->Result<(),String>;
    fn items(&mut self,list:List)->Result<Option<Self::Array>,String>;
    fn array_clear(&mut self,array:Option<Self::Array>,index:i32,length:i32)->Result<(),String>;
}
///  C199-206/231-238/256-263; reset-bb-source-final.asm exact ARM
///25de490..4b0 /25de550..570 /25de974..998: LDP size/version BEFORE STP.
/// Size<=0 still writes size0/version+1 but never reads items/clears array.
pub fn clear(list:List,h:&mut impl ClearHost)->Result<(),String>{
    let (size,version)=h.size_version(list)?;
    h.write_size_version(list,0,version.wrapping_add(1))?;
    if size>0{let array=h.items(list)?;h.array_clear(array,0,size)?;}
    Ok(())
}
pub trait CopyHost {
    fn initialize_base_class(&mut self)->Result<(),String>;
    fn base_constructor(&mut self,this:Handle)->Result<(),String>;
    fn copy_add_range(&mut self,this:Handle,source:Option<Handle>)->Result<(),String>;
    fn late_copy_bridge(&mut self)->Result<Option<Handle>,String>;
    fn invoke_copy_bridge(&mut self,bridge:Handle,this:Handle,source:Option<Handle>)->Result<(),String>;
}
///  current224B C35-49: List<DataPair> class init -> ctor ->
/// AddRange -> late Blackboard ctor bridge. Not Assign/dedup, even for null.
pub fn copy_construct(this:Handle,source:Option<Handle>,h:&mut impl CopyHost)->Result<(),String>{
    h.initialize_base_class()?;h.base_constructor(this)?;
    h.copy_add_range(this,source)?;
    if let Some(bridge)=h.late_copy_bridge()?{h.invoke_copy_bridge(bridge,this,source)?;}
    Ok(())
}
pub trait AssignHost {
    type Pair;
    fn assign_entry(&mut self)->Result<(),String>;
    fn destination_size(&mut self,destination:Handle)->Result<i32,String>;
    fn assign_add_range(&mut self,destination:Handle,source:Handle)->Result<(),String>;
    fn source_count(&mut self,source:Handle)->Result<i32,String>;
    fn source_get(&mut self,source:Handle,index:i32)->Result<Self::Pair,String>;
    fn assign_internal(&mut self,destination:Handle,pair:Self::Pair)->Result<(),String>;
}
///  current560B C48-114: ordinary patch boundary precedes null.
/// Empty dest AddRange preserves all DataPairs. Otherwise fresh interface
/// Count/Get each iteration, then _AssignInternal on the entire value pair.
pub fn assign(destination:Handle,source:Option<Handle>,h:&mut impl AssignHost)->Result<(),String>{
    h.assign_entry()?;
    let Some(source)=source else{return Ok(())};
    if h.destination_size(destination)?==0{return h.assign_add_range(destination,source)}
    let mut index=0i32;
    loop{
        if h.source_count(source)?<=index{return Ok(())}
        let pair=h.source_get(source,index)?;h.assign_internal(destination,pair)?;
        index=index.wrapping_add(1);
    }
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Word {EnableSide,StartSide}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Keys {pub duration:Option<Handle>,pub remaining:Option<Handle>}
pub trait Host:ClearHost {
    type Fp:Copy;
    fn blackboard(&mut self)->Result<Option<Handle>,String>;
    fn equals(&mut self,left:Handle,right:Option<Handle>)->Result<bool,String>;
    fn allocate_copy(&mut self)->Result<Option<Handle>,String>;
    fn construct_copy(&mut self,this:Handle,source:Handle)->Result<(),String>;
    fn clear_status(&mut self,word:Word)->Result<(),String>;
    fn derived(&mut self)->Result<Option<Id>,String>;
    fn config_data(&mut self)->Result<Option<Handle>,String>;
    fn data_duration(&mut self,data:Handle)->Result<Option<Handle>,String>;
    fn data_remaining(&mut self,data:Handle)->Result<Option<Handle>,String>;
    fn data_strip(&mut self,data:Handle)->Result<u8,String>;
    fn default_duration(&mut self)->Result<Option<Handle>,String>;
    fn default_remaining(&mut self)->Result<Option<Handle>,String>;
    fn string_empty(&mut self,string:Option<Handle>)->Result<bool,String>;
    fn buff_key(&mut self)->Result<Option<Handle>,String>;
    fn prefix_format(&mut self)->Result<Option<Handle>,String>;
    fn format_prefix(&mut self,format:Option<Handle>,key:Option<Handle>)->Result<Option<Handle>,String>;
    fn assign(&mut self,destination:Handle,source:Option<Handle>)->Result<(),String>;
    fn assign_prefix(&mut self,destination:Handle,source:Handle,prefix:Option<Handle>)->Result<(),String>;
    fn assign_string_prefix(&mut self,destination:Handle,source:Handle,prefix:Option<Handle>)->Result<(),String>;
    fn own_blackboard(&mut self,data:Handle)->Result<Option<Handle>,String>;
    fn contains(&mut self,blackboard:Handle,key:Option<Handle>)->Result<bool,String>;
    fn fp_integer(&mut self,value:i32)->Result<Self::Fp,String>;
    fn try_fp(&mut self,blackboard:Handle,key:Option<Handle>,value:&mut Self::Fp)->Result<bool,String>;
    fn assign_fp(&mut self,blackboard:Handle,key:Option<Handle>,value:Self::Fp)->Result<(),String>;
}
fn required_board(h:&mut impl Host)->Result<Handle,String>{h.blackboard()?.ok_or_else(||"Buff.Reset0600fe5e null blackboard+b8".into())}
fn required_data(h:&mut impl Host)->Result<Handle,String>{h.config_data()?.ok_or_else(||"Buff.Reset0600fe5e null config.data in BB stage".into())}
fn safe_extra(extra:Option<Handle>,h:&mut impl Host)->Result<Option<Handle>,String>{
    let Some(source)=extra else{return Ok(None)};
    let board=h.blackboard()?; // raw nullable argument to virtual Equals
    if !h.equals(source,board)?{return Ok(Some(source))}
    let copy=h.allocate_copy()?.ok_or("Buff.Reset0600fe5e null Blackboard copy allocation")?;
    h.construct_copy(copy,source)?;Ok(Some(copy))
}
///  C171-301. Both aliases are independently tested/copied BEFORE
/// lifecycle/list resets. Every target field read survives child reentry.
/// Stops before C302-307's lifetime out-field TryGetFP; returns both keys.
pub fn run(extra1:Option<Handle>,extra2:Option<Handle>,h:&mut impl Host)->Result<Keys,String>{
    let first=safe_extra(extra1,h)?;let second=safe_extra(extra2,h)?;
    h.clear_status(Word::EnableSide)?;h.clear_status(Word::StartSide)?;
    if let Some(list)=h.derived()?{clear(List::Derived(list),h)?;}
    // ARM25de4bc..528: remaining candidate loads BEFORE selected duration
    // value; both null checks and subsequent property reloads are retained.
    let data=required_data(h)?;let candidate=h.data_duration(data)?;
    let empty=h.string_empty(candidate)?;let data=required_data(h)?;
    let remaining_candidate=h.data_remaining(data)?;
    let duration=if empty{h.default_duration()?}else{h.data_duration(data)?};
    let empty=h.string_empty(remaining_candidate)?;let data=required_data(h)?;
    let remaining=if empty{h.default_remaining()?}else{h.data_remaining(data)?};
    let strip=h.data_strip(data)?!=0;
    let prefix=if strip{
        let key=h.buff_key()?;
        if h.string_empty(key)?{None}else{
            let key=h.buff_key()?;let format=h.prefix_format()?;
            Some(h.format_prefix(format,key)?)
        }
    }else{None};
    let board=required_board(h)?;clear(List::Blackboard(board),h)?;
    for source in [first,second].into_iter().flatten(){
        if let Some(prefix)=prefix{
            let board=required_board(h)?;h.assign_prefix(board,source,prefix)?;
            let board=required_board(h)?;h.assign_string_prefix(board,source,prefix)?;
        }else{let board=required_board(h)?;h.assign(board,Some(source))?;}
    }
    // Data check, THEN board load/check, THEN data.blackboard load.
    let data=required_data(h)?;let board=required_board(h)?;
    let own=h.own_blackboard(data)?;h.assign(board,own)?;
    if prefix.is_some(){
        let board=required_board(h)?;
        if !h.contains(board,duration)?{
            let mut value=h.fp_integer(-1)?;
            let mut found=false;
            if let Some(source)=first{found=h.try_fp(source,duration,&mut value)?;}
            // Always call second even if first succeeded. It shares the same
            // out slot; false may still modify it. No Option::or shortcut.
            if let Some(source)=second{let next=h.try_fp(source,duration,&mut value)?;found=found||next;}
            if found{let board=required_board(h)?;h.assign_fp(board,duration,value)?;}
        }
    }
    Ok(Keys{duration,remaining})
}

pub trait FinishedHost {
    type Fp:Copy;
    fn finished_entry(&mut self)->Result<(),String>;
    fn finished_byte(&mut self)->Result<u8,String>;
    fn started_byte(&mut self)->Result<u8,String>;
    fn life_time(&mut self)->Result<Self::Fp,String>;
    fn is_zero(&mut self,value:Self::Fp)->Result<bool,String>;
}
///  current204B C46-64: raw finished!=0 -> true; otherwise
/// started==0 -> false; only a started object reads lifetime then MathUtil.
pub fn finished(h:&mut impl FinishedHost)->Result<bool,String>{
    h.finished_entry()?;
    if h.finished_byte()?!=0{return Ok(true)}
    if h.started_byte()?==0{return Ok(false)}
    let value=h.life_time()?;h.is_zero(value)
}
