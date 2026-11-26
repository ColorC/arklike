//! Common actual639c2f8 full208B. This restores rgctx/null entry;
//! nonnull ICollection dispatch remains a distinct fallible Host obligation.
use crate::buff_binding::Handle;
pub trait Host{
 fn rgctx(&mut self,method:Handle)->Result<Option<Handle>,String>;
 fn initialize_rgctx(&mut self,method:Handle)->Result<(),String>;
 fn count(&mut self,collection:Handle,method:Handle)->Result<i32,String>;
}
/// ARM639c300..310/388..398: MethodInfo+38 is read even for null
/// collection; lazy2367d64 precedes null=true. A nonnull rgctx is not Count.
pub fn is_empty(collection:Option<Handle>,method:Option<Handle>,h:&mut impl Host)->Result<u32,String>{
 let method=method.ok_or("CollectionExtensions null MethodInfo before rgctx+38")?;
 if h.rgctx(method)?.is_none(){h.initialize_rgctx(method)?;}
 let Some(c)=collection else{return Ok(1)};
 Ok(u32::from(h.count(c,method)?==0))
}
