//! Actual Buff+b0 storage and existing shared native GC barrier.
use crate::{battle::{Battle},buff::BuffUid,buff_binding::{Handle,Known},
    buff_load_actions::{self as n,Reader,Host},event::Sink};
fn known<T:Copy>(v:Known<T>,s:&str)->Result<T,String>{v.read().ok_or_else(||format!("Buff actions actual {s} producer Host missing"))}
struct Actions<'a,S:Sink>{b:&'a mut Battle<S>,buff:BuffUid}
impl<S:Sink> Reader for Actions<'_,S>{
    fn array(&mut self)->Result<Option<Handle>,String>{known(self.b.buff_bindings.buff(self.buff)?.actions,"actions array+b0")}
    fn length(&mut self,a:Handle)->Result<u32,String>{self.b.buff_reset_tail.actions.length(a)}
    fn read(&mut self,a:Handle,i:u32)->Result<Option<Handle>,String>{self.b.buff_reset_tail.actions.read(a,i)}
}
impl<S:Sink> Host for Actions<'_,S>{
    fn enter(&mut self)->Result<(),String>{self.b.native_buff_method_entry(n::LOAD)}
    fn store(&mut self,a:Handle,i:u32,v:Option<Handle>)->Result<(),String>{self.b.buff_reset_tail.actions.store(a,i,v)}
    fn barrier(&mut self,a:Handle,i:u32)->Result<(),String>{
        let address=self.b.buff_reset_tail.actions.address(a,i)?;
        //  ARM25df56c/608 ->23ca80c; same actual GC globals/cards
        // as Controller/delegates. No handle arithmetic or null-value bypass.
        self.b.controller_life.dictionaries.equality_barrier.apply(&address)
    }
    fn count(&mut self,_:Handle)->Result<i32,String>{Err("ActionDict<Event,EventToAction>.get_Count0600561f actual74bdf34 full60B source missing (static packed); no empty-map substitute".into())}
    fn pair(&mut self,_:Handle,_:i32)->Result<(u32,Option<Handle>),String>{Err("ActionDict<Event,EventToAction>.get_Item0600562c actual74be774 full148B source missing (static packed); no cached pair substitute".into())}
    fn action_array(&mut self,_:Handle)->Result<Option<Handle>,String>{Err("ActionArray original +10 field producer Host pending after actual get_Item".into())}
    fn compatible(&mut self,_:Handle,_:Handle)->Result<bool,String>{Err("Buff actions array element class+40/runtime23ca95c type-check Host pending".into())}
}
impl<S:Sink> Battle<S>{
    fn actions_enabled(&self)->Result<(),String>{{Ok(())}}
    pub(crate) fn native_buff_load_actions(&mut self,buff:BuffUid,map:Option<Handle>)->Result<(),String>{self.actions_enabled()?;n::load(map,&mut Actions{b:self,buff})}
    pub(crate) fn native_buff_event_actions(&mut self,buff:BuffUid,event:u32)->Result<Option<Handle>,String>{self.actions_enabled()?;n::event(event,&mut Actions{b:self,buff})}
}
