//! Source BB query consumer port. No JSON rows, ASCII comparison or local
//! object allocation supplies a native Blackboard, DataPair, String or FP.
use crate::{battle::{Battle},blackboard_query::{self as n,EntryHost,ListHost,Host},
    buff_binding::{Handle,Known},event::Sink};
fn known<T:Copy>(f:Known<T>,s:&str)->Result<T,String>{f.read().ok_or_else(||format!("Blackboard original {s} producer Host missing"))}
struct Query<'a,S:Sink>{b:&'a mut Battle<S>}
impl<S:Sink> Query<'_,S>{
    fn fields(&self,a:Handle,i:i32)->Result<n::PairFields,String>{
        self.b.buff_blackboards.query.arrays.get(&a).and_then(|a|a.slots.get(&i)).cloned().ok_or("DataPair[] original slot producer Host missing".into())
    }
}
impl<S:Sink> EntryHost for Query<'_,S>{
    fn once(&mut self,t:u32)->Result<u8,String>{known(self.b.buff_blackboards.query.once.entry(t).or_default().clone(),&format!("method{t:08x} raw once byte"))}
    fn metadata(&mut self,s:usize)->Result<(),String>{Err(format!("Blackboard metadata GOT{s:x}/usage23ca858 Host pending before once publication"))}
    fn publish_once(&mut self,t:u32)->Result<(),String>{self.b.buff_blackboards.query.once.entry(t).or_default().write(1);Ok(())}
    fn statics(&mut self)->Result<Option<Handle>,String>{
        let c=known(self.b.buff_blackboards.query.blackboard_class.clone(),"class GOTc6bd430")?.ok_or("Blackboard original class global null")?;
        // Original query entries do NOT read Blackboard initialized+e0.
        known(self.b.controller_life.dictionaries.class(c).static_fields,"class static storage+b8")
    }
    fn patch(&mut self,s:Handle,o:u32)->Result<Option<Handle>,String>{
        let p=self.b.buff_blackboards.query.patches.get(&(s,o)).ok_or("Blackboard independent static patch cell unproduced")?;known(p.clone(),"independent static patch reference")
    }
}
impl<S:Sink> ListHost for Query<'_,S>{
    fn size(&mut self,b:Handle)->Result<i32,String>{known(self.b.buff_blackboards.list(b)?.size,"List<DataPair>.size+18")}
    fn items(&mut self,b:Handle)->Result<Option<Handle>,String>{known(self.b.buff_blackboards.list(b)?.items,"List<DataPair>.items+10")}
    fn length(&mut self,a:Handle)->Result<u32,String>{
        let f=self.b.buff_blackboards.query.arrays.get(&a).ok_or("DataPair[] original object producer Host missing")?.length.clone();known(f,"DataPair[] length+18")
    }
    fn tail(&mut self,a:Handle,i:i32)->Result<Option<Handle>,String>{known(self.fields(a,i)?.text,"DataPair tail8/valueStr+10")}
    fn head(&mut self,a:Handle,i:i32)->Result<n::Head,String>{
        let f=self.fields(a,i)?;Ok(n::Head{key:known(f.key,"DataPair key+0")?,number:known(f.number,"DataPair Single bits+8")?,padding:known(f.padding,"DataPair padding+c")?})
    }
}
impl<S:Sink> Host for Query<'_,S>{
    fn string_empty(&mut self,s:Option<Handle>)->Result<u32,String>{Ok(self.b.buff_reset_inputs.string_empty(s)? as u32)}
    fn get_method(&mut self)->Result<Option<Handle>,String>{known(self.b.buff_blackboards.query.get_method.clone(),"closed get_Item MethodInfo GOTc6ca1e0")}
    fn compare(&mut self,l:Option<Handle>,r:Option<Handle>,raw:u8)->Result<i32,String>{n::compare_bool(l,r,raw,self)}
    fn fp_class(&mut self)->Result<(),String>{
        //  ARM41f6634..664c: independently read actual FP class,
        // after capturing Single bits; do not use a parent ordinary/warm tag.
        let c=known(self.b.buff_modifier.fp_class.clone(),"FP class GOTc65a7e8")?.ok_or("Blackboard null FP class")?;
        let state=known(self.b.controller_life.dictionaries.class(c).initialized,"FP initialized+e0")?;
        if state==0{crate::native_managed_object::initialize(c,&mut self.b.controller_life.dictionaries)?;}Ok(())
    }
    fn single(&mut self,v:u32)->Result<i64,String>{Ok(crate::buff_reset_timing::single(f32::from_bits(v)))}
}
impl<S:Sink> n::CompareHost for Query<'_,S>{
    fn compare_once(&mut self)->Result<u8,String>{known(self.b.buff_blackboards.query.compare_once.clone(),"mscorlib06000266 raw once byte")}
    fn publish_compare_once(&mut self)->Result<(),String>{self.b.buff_blackboards.query.compare_once.write(1);Ok(())}
    fn distinct_compare(&mut self,_:Handle,_:Handle,_:u32)->Result<i32,String>{
        Err("Blackboard String.Compare06000266 literal09c4103f/culture dispatch Host pending".into())
    }
}
impl<S:Sink> n::IntHost for Query<'_,S>{
    fn floor_once(&mut self)->Result<u8,String>{known(self.b.buff_blackboards.query.floor_once.clone(),"inline floor raw once byte ce8e5ee")}
    fn publish_floor_once(&mut self)->Result<(),String>{self.b.buff_blackboards.query.floor_once.write(1);Ok(())}
    fn math_class(&mut self)->Result<(),String>{
        //  ARM41f6720..6734. GOTc649c08 ->ca8dd70 resolves to
        // System.Math TypeDef40964, not a guessed UnityEngine.Mathf class.
        let c=known(self.b.buff_blackboards.query.math_class.clone(),"System.Math class GOTc649c08")?.ok_or("Blackboard null System.Math class")?;
        let state=known(self.b.controller_life.dictionaries.class(c).initialized,"System.Math initialized+e0")?;
        if state==0{crate::native_managed_object::initialize(c,&mut self.b.controller_life.dictionaries)?;}Ok(())
    }
    fn floor_i32(&mut self,bits:u32)->Result<i32,String>{
        let f=self.b.buff_blackboards.query.floating.clone();
        let control=known(f.control,"active FPCR")?;let status=known(f.status.clone(),"active FPSR")?;
        let result=crate::native_floor_int::convert(bits,control,status)?;
        // Original sequence completes FP exceptions before integer out store.
        f.status.write(result.status);Ok(result.value)
    }
}
impl<S:Sink> Battle<S>{
    fn blackboard_query_enabled(&self)->Result<(),String>{
        {Ok(())}
    }
    /// Shared source port. On entry/child error the caller's actual out is
    /// untouched; native false writes zero after the real FP conversion.
    pub(crate) fn native_blackboard_try_fp(&mut self,b:Handle,k:Option<Handle>,out:&mut i64)->Result<u32,String>{
        self.blackboard_query_enabled()?;n::try_fp(b,k,&mut Query{b:self},&mut |v|{*out=v;Ok(())})
    }
    pub(crate) fn native_blackboard_try_fp_field(&mut self,b:Handle,k:Option<Handle>,out:Known<i64>)->Result<u32,String>{
        self.blackboard_query_enabled()?;n::try_fp(b,k,&mut Query{b:self},&mut |v|{out.write(v);Ok(())})
    }
    pub(crate) fn native_blackboard_fp_default(&mut self,b:Handle,k:Option<Handle>,default:i64,warning:u8)->Result<i64,String>{
        self.blackboard_query_enabled()?;n::fp_default(b,k,default,warning,&mut Query{b:self})
    }
    pub(crate) fn native_blackboard_try_int(&mut self,b:Handle,k:Option<Handle>,out:&mut i32)->Result<u32,String>{
        self.blackboard_query_enabled()?;n::try_int(b,k,&mut Query{b:self},&mut |v|{*out=v;Ok(())})
    }
    pub(crate) fn native_blackboard_try_int_field(&mut self,b:Handle,k:Option<Handle>,out:Known<i32>)->Result<u32,String>{
        self.blackboard_query_enabled()?;n::try_int(b,k,&mut Query{b:self},&mut |v|{out.write(v);Ok(())})
    }
    pub(crate) fn native_blackboard_int_default(&mut self,b:Handle,k:Option<Handle>,default:i32,warning:u8)->Result<i32,String>{
        self.blackboard_query_enabled()?;n::int_default(b,k,default,warning,&mut Query{b:self})
    }
}
