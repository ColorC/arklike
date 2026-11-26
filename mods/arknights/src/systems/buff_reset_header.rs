//! Actual Reset header field producer, given all original Reset arguments.
//! Current M1 BuffSpec/UID/snapshot is never converted into those arguments.
use crate::{ability_context::{Pointer,Reference},battle::{Battle},buff::BuffUid,
    buff_binding::{self,Handle,Known},buff_reset_header::{self as native,Args,ConfigHost,Host,Slot},event::Sink};
struct Reset<'a,S:Sink>{battle:&'a mut Battle<S>,args:Args,fields:buff_binding::Fields}
fn required<T:Copy>(field:Known<T>,name:&str)->Result<T,String>{field.read().ok_or_else(||format!("Buff.Reset0600fe5e {name} original field producer Host missing"))}
impl<S:Sink> buff_binding::ResetHost for Reset<'_,S>{
    fn enter(&mut self)->Result<(),String>{Ok(())} // explicit ordinary, non-hotfix source profile
    fn write_data(&mut self,value:Option<Handle>)->Result<(),String>{self.fields.data.write(value);Ok(())}
    fn data_barrier(&mut self)->Result<(),String>{Ok(())} // Rust field semantics, not native GC/ABI
    fn write_container(&mut self,value:Option<Handle>)->Result<(),String>{self.fields.container.write(value);Ok(())}
    fn container_barrier(&mut self)->Result<(),String>{Ok(())}
}
impl<S:Sink> ConfigHost for Reset<'_,S>{
    fn config_data(&mut self)->Result<Option<Handle>,String>{Ok(self.args.config.data)}
    fn config_template(&mut self)->Result<Option<Handle>,String>{Ok(self.args.config.template)}
    fn override_effect(&mut self,d:Handle)->Result<Option<Handle>,String>{required(self.battle.buff_reset_inputs.data(d)?.override_effect,"BuffData.overrideEffectKey+60")}
    fn template_effect(&mut self,t:Handle)->Result<Option<Handle>,String>{required(self.battle.buff_reset_inputs.template(t)?.effect,"BuffTemplate.effectKey+18")}
    fn string_empty(&mut self,s:Option<Handle>)->Result<bool,String>{self.battle.buff_reset_inputs.string_empty(s)}
    fn override_priority(&mut self,d:Handle)->Result<u8,String>{required(self.battle.buff_reset_inputs.data(d)?.override_priority,"BuffData.overrideOnEventPriority+68")}
    fn data_priority(&mut self,d:Handle)->Result<i32,String>{required(self.battle.buff_reset_inputs.data(d)?.priority,"BuffData.onEventPriority+6c")}
    fn template_priority(&mut self,t:Handle)->Result<i32,String>{required(self.battle.buff_reset_inputs.template(t)?.priority,"BuffTemplate.onEventPriority+20")}
}
impl<S:Sink> Host for Reset<'_,S>{
    fn data_key(&mut self,d:Handle)->Result<Option<Handle>,String>{required(self.battle.buff_reset_inputs.data(d)?.key,"BuffData.buffKey+18")}
    // Ordinary setters/45/47/49/4b and getter, current full
    // bodies in reset-source-final.asm L41-252. Three managed stores include barriers
    // in native code; this records shared Rust fields, not a CLR/XLua ABI.
    fn set_key(&mut self,s:Option<Handle>)->Result<(),String>{self.fields.header.key.write(s);Ok(())}
    fn set_effect(&mut self,s:Option<Handle>)->Result<(),String>{self.fields.header.effect.write(s);Ok(())}
    fn data_direction(&mut self,d:Handle)->Result<u8,String>{required(self.battle.buff_reset_inputs.data(d)?.direction,"BuffData.enableInitDirectionFromSource+c8")}
    fn set_direction(&mut self,v:u8)->Result<(),String>{self.fields.header.direction.write(v&1);Ok(())} //  ASM L145-146/25dcda0..a4
    fn set_priority(&mut self,v:i32)->Result<(),String>{self.fields.header.priority.write(v);Ok(())}
    fn data_audio(&mut self,d:Handle)->Result<Option<Handle>,String>{required(self.battle.buff_reset_inputs.data(d)?.audio,"BuffData.audioSignal+70")}
    fn set_audio(&mut self,s:Option<Handle>)->Result<(),String>{self.fields.header.audio.write(s);Ok(())}
    fn audio(&mut self)->Result<Option<Handle>,String>{required(self.fields.header.audio.clone(),"Buff.audioSignal+260")}
    fn source_unity_nonnull(&mut self,_:Option<Reference>)->Result<bool,String>{Err("Reset audio UnityEngine.Object.op_Inequality actual class/icall Host missing; raw null/alive is not that call".into())}
    fn source_is_character(&mut self,_:Reference)->Result<bool,String>{Err("Reset audio actual Character type/cast Host missing".into())}
    fn audio_targets(&mut self)->Result<Option<Handle>,String>{Err("Reset audio original static signal array class/field producer Host missing".into())}
    fn audio_length(&mut self,_:Handle)->Result<i32,String>{Err("Reset audio original managed array length Host missing".into())}
    fn audio_target(&mut self,_:Handle,_:u32)->Result<Option<Handle>,String>{Err("Reset audio original managed array element Host missing".into())}
    fn hook_audio(&mut self,_:Reference,_:Option<Handle>,_:Option<Handle>)->Result<(bool,Option<Handle>),String>{Err("Reset +810 slot109 Entity.TryHookAudio06010442/Character060128e7/Enemy06012a8d actual virtual Host missing".into())}
    fn wrap(&mut self,_:Slot,r:Option<Reference>)->Result<Pointer,String>{crate::object_ptr::wrap(r,&mut crate::object_ptr::Missing)}
    fn write_pointer(&mut self,s:Slot,p:Pointer)->Result<(),String>{match s{Slot::Source=>&self.fields.source,Slot::Ability=>&self.fields.ability,Slot::Projectile=>&self.fields.projectile}.publish(p);Ok(())}
    fn pointer_barrier(&mut self,_:Slot)->Result<(),String>{Ok(())}
    fn data_gate(&mut self,d:Handle,i:usize)->Result<u8,String>{let data=self.battle.buff_reset_inputs.data(d)?;let f=data.gates.get(i).ok_or("Reset gate index invalid")?;required(f.clone(),"BuffData gate+21..27")}
    fn write_gate(&mut self,i:usize,v:u8)->Result<(),String>{self.fields.header.gates.get(i).ok_or("Reset gate index invalid")?.write(v);Ok(())}
}
impl<S:Sink> Battle<S>{
    /// Full original argument transport interface. It always refuses after
    /// this prefix until BB alias/copy and the rest of are implemented.
    /// In particular header completion is never a NewBuff/Reset success.
    pub(crate) fn native_buff_reset(&mut self,buff:BuffUid,args:Args)->Result<(),String>{
        {}
        let fields=self.buff_bindings.reset_fields(buff);
        native::run(args,&mut Reset{battle:self,args,fields})?;
        {
            {
                let keys=self.native_buff_reset_blackboard_keys(buff,args)?;
                return self.native_buff_reset_timing(buff,args,keys)
            }

        }

    }
}
