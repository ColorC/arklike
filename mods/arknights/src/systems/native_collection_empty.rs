//! String instance's actual MethodInfo lives in the common metadata arena.
use crate::{battle::{Battle},buff_binding::Handle,event::Sink,native_collection_empty::{self as n,Host}};
struct Collection<'a,S:Sink>{b:&'a mut Battle<S>}
impl<S:Sink> Host for Collection<'_,S>{
 fn rgctx(&mut self,m:Handle)->Result<Option<Handle>,String>{self.b.controller_life.dictionaries.method(m).rgctx.read().ok_or("CollectionExtensions actual MethodInfo+38 producer Host missing".into())}
 fn initialize_rgctx(&mut self,_:Handle)->Result<(),String>{Err("CollectionExtensions lazy method rgctx2367d64 Host pending before null result".into())}
 fn count(&mut self,_:Handle,_:Handle)->Result<i32,String>{Err("CollectionExtensions639c314..3b0 fresh rgctx/interface class136/type setup/dispatch flag/interface offsets/actual ICollection<String>.Count Host pending; no array-length substitution".into())}
}
impl<S:Sink> Battle<S>{
 pub(crate) fn native_string_collection_empty(&mut self,c:Option<Handle>,m:Option<Handle>)->Result<u32,String>{
  {}n::is_empty(c,m,&mut Collection{b:self})
 }
}
