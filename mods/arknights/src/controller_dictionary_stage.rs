//! Five original BattleController ctor field-production fragments. This does
//! not execute their intervening predecessors or complete the parent ctor.
use crate::buff_binding::{Handle,Known};
#[derive(Clone,Copy,Debug,PartialEq,Eq)]pub enum Field{Life,CharacterLimit,Temp,LossEnemy,LossOther}
impl Field{
    pub fn offset(self)->u32{match self{Self::Life=>0xb8,Self::CharacterLimit=>0xc0,Self::Temp=>0xd0,Self::LossEnemy=>0x2d0,Self::LossOther=>0x2d8}}
}
#[derive(Default)]pub struct Inputs{
    pub controller:Known<Handle>,
    // Values transported from the actual globals addressed by captured ctor
    // registers, not classes inferred from a token or initialized tag.
    pub equality_class:Known<Option<Handle>>,   // GOT c6aecb0 -> global
    pub equality_target:Known<Option<Handle>>,  // GOT c5f6ec8 -> global
    pub dictionary_class:Known<Option<Handle>>, // GOT c6c3238 -> global
    // ctor MethodInfo global (GOT c711238) is the existing Arena.ctor_method.
}
pub trait Host{
    fn equality_class(&mut self)->Result<Option<Handle>,String>;
    fn allocate(&mut self,class:Option<Handle>)->Result<Option<Handle>,String>;
    fn equality_target(&mut self)->Result<Option<Handle>,String>;
    fn equality_ctor(&mut self,object:Handle,method:Option<Handle>)->Result<(),String>;
    fn dictionary_class(&mut self)->Result<Option<Handle>,String>;
    fn dictionary_ctor(&mut self,object:Handle,equality:Handle)->Result<(),String>;
    fn install(&mut self,controller:Handle,field:Field,dictionary:Handle)->Result<(),String>;
    fn barrier(&mut self,controller:Handle,field:Field,dictionary:Handle)->Result<(),String>;
}
/// Controller full3448B, controller-dictionary-stage-source.asm:
/// 259ca8c..cae4, 259cae8..cb38, 259cb6c..cbbc, 259cfb4..cffc,
/// 259d000..d050. All five have the same child/store/barrier sequence.
/// Equality target is read AFTER its allocation and BEFORE its constructor;
/// Dictionary class is read AFTER that constructor. Dictionary MethodInfo is
/// read inside dictionary_ctor after its allocation. Null class pointers are
/// passed to the native allocation boundary, not guessed as a default class.
pub fn construct(field:Field,controller:Option<Handle>,h:&mut impl Host)->Result<Handle,String>{
    let class=h.equality_class()?;
    let equality=h.allocate(class)?.ok_or("Controller ctor null Equality allocation before target MethodInfo")?;
    let target=h.equality_target()?;h.equality_ctor(equality,target)?;
    let class=h.dictionary_class()?;
    let dictionary=h.allocate(class)?.ok_or("Controller ctor null Dictionary allocation before constructor")?;
    h.dictionary_ctor(dictionary,equality)?;
    let controller=controller.ok_or("Controller ctor null receiver at dictionary field store")?;
    h.install(controller,field,dictionary)?;h.barrier(controller,field,dictionary)?;Ok(dictionary)
}
