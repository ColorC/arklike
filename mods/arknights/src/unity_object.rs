//! Current81 Unity Object operators. Logical game identities never supply
//! native m_CachedPtr or class state; all such fields require a producer.
use crate::{ability_context::Reference,buff_binding::{Handle,Known},controller_globals::Global};
use std::collections::BTreeMap;
pub const EQUAL:u32=0x06000a80;
pub const NOT_EQUAL:u32=0x06000a81;
pub const IMPLICIT:u32=0x06000a4d;
pub const COMPARE:u32=0x06000a4e;
pub const USAGE:usize=0xc6a0560;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub enum Key{Reference(Reference),Global(Global)}
#[derive(Clone,Debug,Default)]pub struct Fields{pub cached_ptr:Known<u64>,
    /// Source-proven projection only; never a fabricated pointer value.
    pub cached_ptr_nonzero:Known<bool>}
#[derive(Default)]pub struct Arena{
    pub once:BTreeMap<u32,Known<u8>>,pub class:Known<Option<Handle>>,
    pub objects:BTreeMap<Handle,Fields>,bindings:Vec<(Key,Known<Handle>)>,
}
impl Arena{
    /// Binding records project actual identities; registration is not native
    /// allocation, object construction, zeroing or a successful cast.
    pub fn binding(&mut self,k:Key)->Known<Handle>{
        let i=if let Some(i)=self.bindings.iter().position(|(x,_)|*x==k){i}else{
            self.bindings.push((k,Known::default()));self.bindings.len()-1
        };self.bindings[i].1.clone()
    }
    pub fn resolve(&self,k:Key)->Result<Handle,String>{
        self.bindings.iter().find(|(x,_)|*x==k).and_then(|(_,v)|v.clone().read())
            .ok_or_else(||format!("Unity original identity binding for {k:?} producer Host missing"))
    }
    pub fn fields(&mut self,o:Handle)->Fields{self.objects.entry(o).or_default().clone()}
}
pub trait Host{
    fn once(&mut self,t:u32)->Result<u8,String>;
    fn metadata(&mut self,slot:usize)->Result<(),String>;
    fn publish_once(&mut self,t:u32)->Result<(),String>;
    fn class(&mut self)->Result<(),String>;
    fn cached_ptr(&mut self,o:Handle)->Result<u64,String>;
    fn cached_ptr_nonzero(&mut self,o:Handle)->Result<u32,String>{
        Ok(intptr_not_equal(self.cached_ptr(o)?,0))
    }
}
/// Core ARM97a651c..6540 / a81 97a24ec..2510 /
/// a4d 97a661c..663c / a4e 97a6578..6598: independent bit0 flags.
pub fn entry(t:u32,h:&mut impl Host)->Result<(),String>{
    if ![EQUAL,NOT_EQUAL,IMPLICIT,COMPARE].contains(&t){return Err("unbound Unity method entry".into())}
    if h.once(t)?&1==0{h.metadata(USAGE)?;h.publish_once(t)?;}Ok(())
}
/// mscorlib exact12B/ARM8da8100..108: CMP X0,X1; CSET NE.
pub fn intptr_not_equal(a:u64,b:u64)->u32{u32::from(a!=b)}
/// Core exact32B/ARM97a6674..68c: null helper, otherwise
/// inline LDR +10, then the REAL IntPtr.op_Inequality (not GetInstanceID).
pub fn alive(o:Option<Handle>,h:&mut impl Host)->Result<u32,String>{
    let o=o.ok_or("Unity IsNativeObjectAlive null helper23ca97c")?;
    h.cached_ptr_nonzero(o)
}
/// Core exact8B/ARM97a6778..77c: raw LDR +10, no metadata/class.
pub fn cached(o:Option<Handle>,h:&mut impl Host)->Result<u64,String>{
    h.cached_ptr(o.ok_or("Unity GetCachedPtr null raw load+10")?)
}
/// Core exact160B/ARM97a659c..6608: both-null after OWN metadata;
/// both-nonnull compare references without reading class/cachedPtr/instanceID.
/// A one-null branch independently checks class BEFORE reading the object.
pub fn compare(a:Option<Handle>,b:Option<Handle>,h:&mut impl Host)->Result<u32,String>{
    entry(COMPARE,h)?;
    match(a,b){
        (None,None)=>Ok(1),
        (Some(a),Some(b))=>Ok(u32::from(a==b)),
        (Some(o),None)|(None,Some(o))=>{h.class()?;Ok((alive(Some(o),h)?^1)&1)},
    }
}
/// Core exact100B/ARM97a6544..6568: own class before callee entry.
pub fn equal(a:Option<Handle>,b:Option<Handle>,h:&mut impl Host)->Result<u32,String>{
    entry(EQUAL,h)?;h.class()?;compare(a,b,h)
}
/// Core exact112B/ARM97a2514..2544: negate only callee bit0.
pub fn not_equal(a:Option<Handle>,b:Option<Handle>,h:&mut impl Host)->Result<u32,String>{
    entry(NOT_EQUAL,h)?;h.class()?;Ok(!compare(a,b,h)?&1)
}
/// Core exact100B/ARM97a6640..666c: exists vs null, negate bit0.
pub fn exists(o:Option<Handle>,h:&mut impl Host)->Result<u32,String>{
    entry(IMPLICIT,h)?;h.class()?;Ok(!compare(o,None,h)?&1)
}
