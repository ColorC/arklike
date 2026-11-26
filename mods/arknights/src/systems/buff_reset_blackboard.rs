//! Original Reset composition continuation and consumers of its shared fields.
use crate::{battle::{Battle},buff::BuffUid,buff_binding::{Handle,Known},
    buff_reset_blackboard::{self as native,Keys,ClearHost,CopyHost,AssignHost,Host,List,Word,FinishedHost},
    buff_reset_header::Args,collection_ctor::{self,Element,Kind},event::Sink};
fn required<T:Copy>(field:Known<T>,name:&str)->Result<T,String>{field.read().ok_or_else(||format!("Buff.Reset0600fe5e {name} original field producer Host missing"))}
struct Reset<'a,S:Sink>{battle:&'a mut Battle<S>,args:Args,fields:crate::buff_binding::Fields}
#[derive(Clone,Copy)]
enum Array {DataPairs(Handle),BuffPointers(collection_ctor::ArrayId)}
impl<S:Sink> Reset<'_,S>{
    fn derived_fields(&self,id:collection_ctor::Id)->Result<collection_ctor::Object,String>{
        let o=self.battle.collection_ctor_arena.get(id)?;
        if o.kind!=Kind::List||o.element!=Element::BuffPtr{return Err("Reset derived list is not original List<ObjectPtr<Buff>>".into())}Ok(o)
    }
}
impl<S:Sink> ClearHost for Reset<'_,S>{
    type Array=Array;
    fn size_version(&mut self,l:List)->Result<(i32,i32),String>{
        let (size,version)=match l{List::Blackboard(id)=>{let f=self.battle.buff_blackboards.list(id)?;(f.size,f.version)},List::Derived(id)=>{let f=self.derived_fields(id)?;(f.size,f.version)}};
        // Native LDP reads both BEFORE STP: no size mutation if either is unknown.
        Ok((required(size,"List size+18")?,required(version,"List version+1c")?))
    }
    fn write_size_version(&mut self,l:List,size:i32,version:i32)->Result<(),String>{
        let (s,v)=match l{List::Blackboard(id)=>{let f=self.battle.buff_blackboards.list(id)?;(f.size,f.version)},List::Derived(id)=>{let f=self.derived_fields(id)?;(f.size,f.version)}};
        s.write(size);v.write(version);Ok(()) // one source STP, no callback between fields
    }
    fn items(&mut self,l:List)->Result<Option<Array>,String>{match l{
        List::Blackboard(id)=>Ok(required(self.battle.buff_blackboards.list(id)?.items,"Blackboard List<DataPair> items+10")?.map(Array::DataPairs)),
        List::Derived(id)=>Ok(required(self.derived_fields(id)?.items,"derived List<ObjectPtr<Buff>> items+10")?.map(Array::BuffPointers)),
    }}
    fn array_clear(&mut self,a:Option<Array>,_:i32,_:i32)->Result<(),String>{
        // Keep exact array namespace/type. Native Array.Clear still
        // needs its actual typed array/runtime Host, even for a known null.
        let kind=match a{None=>"null",Some(Array::DataPairs(id))=>{let _=id;"24B DataPair"},Some(Array::BuffPointers(id))=>{let _=id;"16B ObjectPtr<Buff>"}};
        Err(format!("Reset Array.Clear06000e28 {kind} actual managed array/runtime Host missing"))
    }
}
impl<S:Sink> CopyHost for Reset<'_,S>{
    fn initialize_base_class(&mut self)->Result<(),String>{Err("Blackboard.ctor0600785a original List<DataPair> class/cctor Host missing".into())}
    fn base_constructor(&mut self,_:Handle)->Result<(),String>{Err("Blackboard.ctor original List<DataPair> constructor0600335b VA742088c Host missing".into())}
    fn copy_add_range(&mut self,_:Handle,_:Option<Handle>)->Result<(),String>{Err("Blackboard.ctor original List<DataPair>.AddRange0600336e VA7421628 Host missing".into())}
    fn late_copy_bridge(&mut self)->Result<Option<Handle>,String>{Err("Blackboard.ctor original late DelegateBridge static+8 field producer Host missing".into())}
    fn invoke_copy_bridge(&mut self,_:Handle,_:Handle,_:Option<Handle>)->Result<(),String>{Err("Blackboard.ctor original late DelegateBridge call4e59ff4 ABI Host missing".into())}
}
impl<S:Sink> AssignHost for Reset<'_,S>{
    type Pair=[u64;3]; // opaque original24B value; never a number-only map
    fn assign_entry(&mut self)->Result<(),String>{Ok(())} // explicit ordinary non-hotfix profile
    fn destination_size(&mut self,d:Handle)->Result<i32,String>{required(self.battle.buff_blackboards.list(d)?.size,"Blackboard destination size+18")}
    fn assign_add_range(&mut self,_:Handle,_:Handle)->Result<(),String>{Err("Blackboard.Assign0600785e original List<DataPair>.AddRange Host missing".into())}
    fn source_count(&mut self,_:Handle)->Result<i32,String>{Err("Blackboard.Assign original ICollection<DataPair>.Count actual interface dispatch Host missing".into())}
    fn source_get(&mut self,_:Handle,_:i32)->Result<Self::Pair,String>{Err("Blackboard.Assign original IList<DataPair>.get_Item24B actual interface Host missing".into())}
    fn assign_internal(&mut self,_:Handle,_:Self::Pair)->Result<(),String>{Err("Blackboard._AssignInternal06007864 original pair/lookup/mutation Host missing".into())}
}
impl<S:Sink> Host for Reset<'_,S>{
    type Fp=i64;
    fn blackboard(&mut self)->Result<Option<Handle>,String>{required(self.fields.reset.blackboard.clone(),"Buff blackboard+b8")}
    fn equals(&mut self,_:Handle,_:Option<Handle>)->Result<bool,String>{Err("Reset virtual+140 slot0 Equals runtime class/override dispatch Host missing; handle equality cannot replace Object.Equals06001104".into())}
    fn allocate_copy(&mut self)->Result<Option<Handle>,String>{Err("Reset original Blackboard class allocation Host missing; no clone from a Vec/snapshot".into())}
    fn construct_copy(&mut self,this:Handle,source:Handle)->Result<(),String>{native::copy_construct(this,Some(source),self)}
    fn clear_status(&mut self,w:Word)->Result<(),String>{
        //  C197-198 / ARM25de480/484, two overlapping32-bit stores.
        let range=match w{Word::EnableSide=>3..7,Word::StartSide=>0..4};
        for i in range{self.fields.reset.status[i].write(0);}Ok(())
    }
    fn derived(&mut self)->Result<Option<collection_ctor::Id>,String>{required(self.fields.reset.derived.clone(),"Buff derivedBuffs+270")}
    fn config_data(&mut self)->Result<Option<Handle>,String>{Ok(self.args.config.data)}
    fn data_duration(&mut self,d:Handle)->Result<Option<Handle>,String>{required(self.battle.buff_reset_inputs.data(d)?.duration_key,"BuffData.durationKey+80")}
    fn data_remaining(&mut self,d:Handle)->Result<Option<Handle>,String>{required(self.battle.buff_reset_inputs.data(d)?.remaining_key,"BuffData.remainingTimeKey+88")}
    fn data_strip(&mut self,d:Handle)->Result<u8,String>{required(self.battle.buff_reset_inputs.data(d)?.strip,"BuffData.stripBlackboardParamsWithBuffKey+b8")}
    fn default_duration(&mut self)->Result<Option<Handle>,String>{required(self.battle.buff_blackboards.duration.clone(),"original duration literal object")}
    fn default_remaining(&mut self)->Result<Option<Handle>,String>{required(self.battle.buff_blackboards.remaining.clone(),"original buff_remaining_time literal object")}
    fn string_empty(&mut self,s:Option<Handle>)->Result<bool,String>{self.battle.buff_reset_inputs.string_empty(s)}
    fn buff_key(&mut self)->Result<Option<Handle>,String>{required(self.fields.header.key.clone(),"Buff.key+208")}
    fn prefix_format(&mut self)->Result<Option<Handle>,String>{required(self.battle.buff_blackboards.prefix_format.clone(),"original {0}. format literal object")}
    fn format_prefix(&mut self,_:Option<Handle>,_:Option<Handle>)->Result<Option<Handle>,String>{Err("Reset String.Format mscorlib060002cb original formatting/string-object Host missing".into())}
    fn assign(&mut self,d:Handle,s:Option<Handle>)->Result<(),String>{native::assign(d,s,self)}
    fn assign_prefix(&mut self,_:Handle,_:Handle,_:Option<Handle>)->Result<(),String>{Err("Reset Blackboard.AssignByPrefix06007881 original pairs/strings Host missing".into())}
    fn assign_string_prefix(&mut self,_:Handle,_:Handle,_:Option<Handle>)->Result<(),String>{Err("Reset Blackboard.AssignValueStrByPrefix06007882 original pairs/strings Host missing".into())}
    fn own_blackboard(&mut self,d:Handle)->Result<Option<Handle>,String>{required(self.battle.buff_reset_inputs.data(d)?.own_blackboard,"BuffData.blackboard+c0")}
    fn contains(&mut self,_:Handle,_:Option<Handle>)->Result<bool,String>{Err("Reset Blackboard.ContainsKey06007863 original key lookup Host missing".into())}
    fn fp_integer(&mut self,value:i32)->Result<i64,String>{
        {return self.battle.native_timing_integer(value)}

    }
    fn try_fp(&mut self,b:Handle,k:Option<Handle>,v:&mut i64)->Result<bool,String>{Ok(self.battle.native_blackboard_try_fp(b,k,v)?&1!=0)}
    fn assign_fp(&mut self,_:Handle,_:Option<Handle>,_:i64)->Result<(),String>{Err("Reset Blackboard.Assign(FP)06007861 original pair mutation Host missing".into())}
}
struct Finished {fields:crate::buff_binding::Fields}
impl FinishedHost for Finished {
    type Fp=i64;
    fn finished_entry(&mut self)->Result<(),String>{Ok(())} // ordinary non-hotfix getter profile
    fn finished_byte(&mut self)->Result<u8,String>{required(self.fields.reset.status[1].clone(),"Buff finished+1fa")}
    fn started_byte(&mut self)->Result<u8,String>{required(self.fields.reset.status[0].clone(),"Buff started+1f9")}
    fn life_time(&mut self)->Result<i64,String>{required(self.fields.reset.life_time.clone(),"Buff lifeTime+80")}
    fn is_zero(&mut self,_:i64)->Result<bool,String>{Err("Buff.get_isFinished0600fe52 MathUtil class/IsZero original FP comparison Host missing".into())}
}
impl<S:Sink> Battle<S>{
    /// Continuation interface for independently established original header
    /// fields/arguments. It never supplies a constructor or completes Reset.
    pub(crate) fn native_buff_reset_blackboard(&mut self,buff:BuffUid,args:Args)->Result<(),String>{
        {}
        self.native_buff_reset_blackboard_keys(buff,args)?;
        Err("Buff.Reset0600fe5e BB composition produced; lifetime out-field0600786f/selection/timers/modifiers/actions/override/shield Host pending".into())
    }
    /// Intermediate result transport, given the original continuation inputs.
    /// Keys are not permission to bypass predecessor failures or complete Reset.
    pub(crate) fn native_buff_reset_blackboard_keys(&mut self,buff:BuffUid,args:Args)->Result<Keys,String>{
        {}
        let fields=self.buff_bindings.buff(buff)?;
        native::run(args.extra_blackboard,args.extra_blackboard2,&mut Reset{battle:self,args,fields})
    }
    pub(crate) fn native_buff_finished(&mut self,buff:BuffUid)->Result<bool,String>{
        {}
        native::finished(&mut Finished{fields:self.buff_bindings.buff(buff)?})
    }
    pub(crate) fn native_buff_started(&mut self,buff:BuffUid)->Result<bool,String>{
        {}
        //  ASM25eb5d8: LDRB +1f9 then bit0 test, distinct from
        // get_isFinished's raw-byte nonzero branch.
        Ok(required(self.buff_bindings.buff(buff)?.reset.status[0].clone(),"Buff started+1f9")?&1!=0)
    }
    pub(crate) fn native_buff_blackboard(&mut self,buff:BuffUid)->Result<Option<Handle>,String>{
        {}
        required(self.buff_bindings.buff(buff)?.reset.blackboard,"Buff blackboard+b8")
    }
}
