//! Original Reset tail adapter. Raw fields are shared; pending child entries
//! are errors, not a completed Reset or permission to enable/start the Buff.
use crate::{ability_context::Reference,battle::{Battle},buff::BuffUid,
    buff_binding::{Fields,Handle,Known},buff_reset_header::Args,
    buff_reset_tail::{self as n,Host,ResistanceHost,Cast},event::Sink};
fn known<T:Copy>(f:&Known<T>,s:&str)->Result<T,String>{f.read().ok_or_else(||format!("Buff.Reset tail actual {s} producer Host missing"))}
struct Tail<'a,S:Sink>{battle:&'a mut Battle<S>,buff:BuffUid,args:Args,fields:Fields}
impl<S:Sink> ResistanceHost for Tail<'_,S>{
    fn array(&mut self)->Result<Option<Handle>,String>{known(&self.fields.tail.array,"resistance array+68")}
    fn fp_zero(&mut self)->Result<i64,String>{self.battle.native_timing_integer(0)}
    fn length(&mut self,a:Handle)->Result<u32,String>{self.battle.buff_reset_tail.length(a)}
    fn store(&mut self,a:Handle,i:u32,v:i64)->Result<(),String>{self.battle.buff_reset_tail.store(a,i,v)}
    fn clear_mask(&mut self)->Result<(),String>{self.fields.tail.mask.write(0);Ok(())}
}
impl<S:Sink> Host for Tail<'_,S>{
    fn config_data(&mut self)->Result<Option<Handle>,String>{Ok(self.args.config.data)}
    fn data_attributes(&mut self,d:Handle)->Result<Option<Handle>,String>{known(&self.battle.buff_reset_inputs.data(d)?.timing.attributes,"BuffData attributes+10")}
    fn stack(&mut self)->Result<i32,String>{known(&self.fields.reset.timing.stack,"stack+9c")}
    fn load_attributes(&mut self,data:Option<Handle>,stack:i32)->Result<(),String>{self.battle.native_buff_load_modifiers(self.buff,data,stack)}
    fn config_template(&mut self)->Result<Option<Handle>,String>{Ok(self.args.config.template)}
    fn template_actions(&mut self,t:Handle)->Result<Option<Handle>,String>{known(&self.battle.buff_reset_inputs.template(t)?.actions,"BuffTemplate eventToActions+28")}
    fn load_actions(&mut self,a:Option<Handle>)->Result<(),String>{self.battle.native_buff_load_actions(self.buff,a)}
    fn calculate_priority(&mut self)->Result<i32,String>{
        //  C410: pass captured Config's TWO words to the overload.
        self.battle.native_buff_priority_config(self.buff,self.args.config)
    }
    fn set_priority(&mut self,v:i32)->Result<(),String>{self.battle.native_buff_set_priority(self.buff,v)}
    fn independent_character_source(&mut self,d:Handle)->Result<u8,String>{known(&self.battle.buff_reset_inputs.data(d)?.independent_character_source,"BuffData independentCharacterSource+58")}
    fn as_character(&mut self,_:Reference)->Result<Cast,String>{Err("Reset actual source Character inline/runtime cast and branch-specific config reload Host pending; no ability/UID substitute".into())}
    fn data_override_key(&mut self,_:Handle)->Result<Option<Handle>,String>{Err("BuffData.GetOverrideKey06007891 actual current81 entry/static/string Host pending; full172B ELF available, old2.7.61 C not proof".into())}
    fn format_base(&mut self,_:Option<Handle>)->Result<Option<Handle>,String>{Err("Reset HGString.Format95281d0 actual class/literal/string Host pending".into())}
    fn character_unity_null(&mut self,s:Option<Reference>)->Result<u32,String>{
        //  C440-443: caller E0 before independent Core.
        self.battle.native_unity_class()?;self.battle.native_unity_ref_null(s)
    }
    fn card_uid(&mut self,_:Reference)->Result<i32,String>{Err("Reset Character.get_cardUid0601283a actual a-owned getter interface pending".into())}
    fn format_card(&mut self,_:Option<Handle>,_:i32)->Result<Option<Handle>,String>{Err("Reset HGString.Format952861c actual boxed-int/string/class Host pending".into())}
    fn container(&mut self)->Result<Option<Handle>,String>{Ok(self.args.container)}
    fn find_override(&mut self,_:Handle,_:Option<Handle>)->Result<Option<Handle>,String>{Err("BuffContainer.GetOverrideKeyCandidate0600ff3b actual per-container dictionary Host pending".into())}
    fn set_override(&mut self,_:Option<Handle>)->Result<(),String>{Err("Buff.set_overrideKey0600fe26 independent metadata/class/patch/barrier Host pending".into())}
    fn override_key(&mut self)->Result<Option<Handle>,String>{Err("Buff.get_overrideKey0600fe25 independent metadata/class/patch Host pending".into())}
    fn update_override(&mut self,_:Handle,_:Option<Handle>,_:Option<Handle>)->Result<(),String>{Err("BuffContainer.EnsureOverrideIndependentKey0600ff3c actual per-container dictionary Host pending".into())}
    fn init_status(&mut self)->Result<u32,String>{Err("Buff._InitIsStatusResistable0600fefa own entry/AutoCalc Host pending; full176B available".into())}
    fn init_slow(&mut self,_:u8)->Result<u32,String>{Err("Buff._InitCanSlowDown0600fefb own entry/DB/string Host pending; full228B available".into())}
    fn init_ep(&mut self)->Result<u32,String>{Err("Buff._InitIsEpBreakBuff0600fefc own entry/DB/enumerator/interface/dispose Host pending; full776B available".into())}
    fn write_flag(&mut self,i:usize,v:u8)->Result<(),String>{self.fields.tail.flags.get(i).ok_or("invalid Reset tail flag index")?.write(v);Ok(())}
    fn init_shield(&mut self)->Result<(),String>{Err("Buff._InitShieldSource0600ff06 own entry/actions/actual types/shield-source Host pending; full456B available".into())}
}
impl<S:Sink> Battle<S>{
    /// Resume after the original timing/flag stores with the actual mask
    /// captured at25de850. This is not an independent complete Reset call.
    pub(crate) fn native_buff_reset_tail(&mut self,buff:BuffUid,args:Args,captured_mask:u64)->Result<(),String>{
        {}
        let fields=self.buff_bindings.buff(buff)?;
        n::run(captured_mask,args.source,&mut Tail{battle:self,buff,args,fields})
    }
}
