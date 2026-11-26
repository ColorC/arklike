//! Native Context stacks. Unknown Controller binding is not an empty Context.
use std::num::{NonZeroU64,NonZeroUsize};

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
#[repr(usize)]
pub enum Slot {Source,Target,Buff,Ability,Modifier,Projectile,Tile,AttackInfo,MainTarget,MainBuff}
pub const READ_ORDER:[Slot;10]=[Slot::Source,Slot::Target,Slot::Buff,Slot::Ability,Slot::Modifier,Slot::Projectile,Slot::Tile,Slot::AttackInfo,Slot::MainTarget,Slot::MainBuff];
//  ARM26419b0..2641b08 /: +50 BEFORE +48.
pub const CHANGE_ORDER:[Slot;10]=[Slot::Source,Slot::Target,Slot::Buff,Slot::Ability,Slot::Modifier,Slot::Projectile,Slot::Tile,Slot::MainTarget,Slot::AttackInfo,Slot::MainBuff];
impl Slot {fn pointer(self)->bool{matches!(self,Self::Source|Self::Target|Self::Buff|Self::Projectile|Self::Tile|Self::MainBuff)}}

/// Logical object identities, not fabricated native addresses/instance IDs.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Reference {Ability{owner:u32,index:usize,enemy_skill:bool},Entity{owner:u32},Buff{instance:u32},Object(NonZeroU64)}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Pointer {pub object:Option<Reference>,pub instance:i32}
#[derive(Clone,Debug,PartialEq,Eq)]
pub enum Value {Reference(Option<Reference>),Modifier([u8;136]),AttackInfo([u8;40])}
#[derive(Clone,Debug,PartialEq,Eq)]
enum Cell {Pointer(Pointer),Value(Value)}
#[derive(Clone,Debug,PartialEq,Eq)]
pub struct Snapshot {pub values:[Value;10]}

pub trait PointerHost {
    fn resolve(&mut self,pointer:Pointer)->Result<Option<Reference>,String>;
    fn make(&mut self,object:Reference)->Result<Pointer,String>;
    fn make_null(&mut self)->Result<Pointer,String>;
}
/// Non-null generic ObjectPtr needs native instance-ID and Unity semantics.
/// A World UID/alive bit does not implement either dependency.
pub struct StrictPointers;
impl PointerHost for StrictPointers {
    fn resolve(&mut self,p:Pointer)->Result<Option<Reference>,String>{
        // Common ARM94fdee4 ->94fdf44 returns true for
        // an actual null reference; ObjectPtr.IsValid then returns false.
        if p.object.is_none(){return Ok(None);}
        Err("Context ObjectPtr instanceID/Unity validity Host missing (7af7d34/7af8340)".into())
    }
    fn make(&mut self,_:Reference)->Result<Pointer,String>{
        Err("Context non-null ObjectPtr constructor/instanceID Host missing (7af7f4c)".into())
    }
    fn make_null(&mut self)->Result<Pointer,String>{Ok(Pointer{object:None,instance:0})}
}

/// Current source calls, including Wrap/Lock class/rgctx dependencies.
/// The legacy StrictPointers subset above is used only when this new block
pub struct NativePointers;
impl PointerHost for NativePointers {
    fn resolve(&mut self,p:Pointer)->Result<Option<Reference>,String>{
        crate::object_ptr::lock(p,&mut crate::object_ptr::Missing)
    }
    fn make(&mut self,r:Reference)->Result<Pointer,String>{
        crate::object_ptr::wrap(Some(r),&mut crate::object_ptr::Missing)
    }
    fn make_null(&mut self)->Result<Pointer,String>{
        // /VA64b8ccc: null still requests the real method rgctx.
        crate::object_ptr::wrap(None,&mut crate::object_ptr::Missing)
    }
}

#[derive(Clone,Debug)]
pub struct Context {stacks:[Option<Vec<Cell>>;10],scope_known:bool}
impl Context {
    ///  ASM L952-1081 (controller-context-source.asm),
    /// ARM2641dd0..2641fd4 constructs each stack in field order.
    /// All four concrete ctor bodies use capacity100 and no seeded element.
    pub fn constructed()->Self {let mut c=Self::unconstructed();c.construct_in_place();c}
    pub fn unconstructed()->Self {Self{stacks:std::array::from_fn(|_|None),scope_known:true}}
    pub fn construct_in_place(&mut self){
        for s in READ_ORDER{self.stacks[s as usize]=Some(Vec::with_capacity(100));}
        self.scope_known=true;
    }
    /// Buff._RunActions C L55-112 / Context.Clear
    /// ASM L1121-1179 are other shared writers. This is adapter knowledge,
    /// not an extra native Context field. Unhosted
    /// shared writers mean constructor contents are no longer a valid
    /// substitute for the actual ambient stacks.
    fn invalidate_shared_scope(&mut self){self.scope_known=false;}
    pub fn scope_known(&self)->bool{self.scope_known}
    fn require_scope(&self)->Result<(),String>{if self.scope_known{Ok(())}else{Err(
        "Context shared writer-scope Host missing (Buff._RunActions0600fee9/Context.Clear0601009c); constructor empty is not ambient state".into())}}
    pub fn depth(&self,s:Slot)->Result<usize,String>{Ok(self.stack(s)?.len())}
    fn stack(&self,s:Slot)->Result<&Vec<Cell>,String>{self.require_scope()?;self.stacks[s as usize].as_ref().ok_or_else(||format!("Context null {s:?} stack"))}
    fn stack_mut(&mut self,s:Slot)->Result<&mut Vec<Cell>,String>{self.require_scope()?;self.stacks[s as usize].as_mut().ok_or_else(||format!("Context null {s:?} stack"))}
    fn default_value(s:Slot)->Value{match s {
        Slot::Modifier=>Value::Modifier([0;136]),Slot::AttackInfo=>Value::AttackInfo([0;40]),_=>Value::Reference(None),
    }}
    fn check_value(s:Slot,v:&Value)->Result<(),String>{
        let valid=matches!((s,v),(Slot::Modifier,Value::Modifier(_))|(Slot::AttackInfo,Value::AttackInfo(_)))
            || (!matches!(s,Slot::Modifier|Slot::AttackInfo)&&matches!(v,Value::Reference(_)));
        if valid{Ok(())}else{Err(format!("Context {s:?} typed value mismatch"))}
    }
    /// ContextPtrStack.Peek83e22c0 / ValueStack.Peek83e269c,
    /// 83e24d0/83e2890: only a known EMPTY stack returns native default.
    pub fn peek(&self,s:Slot,h:&mut impl PointerHost)->Result<Value,String>{
        let Some(cell)=self.stack(s)?.last() else{return Ok(Self::default_value(s));};
        match cell {Cell::Pointer(p)=>Ok(Value::Reference(h.resolve(*p)?)),Cell::Value(v)=>Ok(v.clone())}
    }
    /// Pointer Pop83e2218 removes the raw entry BEFORE resolving it. Even
    /// _PopAll discarding the result must retain that required resolution.
    pub fn pop(&mut self,s:Slot,h:&mut impl PointerHost)->Result<Value,String>{
        let Some(cell)=self.stack_mut(s)?.pop() else{return Ok(Self::default_value(s));};
        match cell {Cell::Pointer(p)=>Ok(Value::Reference(h.resolve(p)?)),Cell::Value(v)=>Ok(v)}
    }
    pub fn push(&mut self,s:Slot,v:Value,h:&mut impl PointerHost)->Result<(),String>{
        Self::check_value(s,&v)?;
        let cell=if s.pointer(){
            let Value::Reference(object)=v else{unreachable!()};
            // 83e2198 resolves/converts BEFORE checking the stack receiver.
            // ObjectPtr ctor7af7f4c null branch7af8060..68 writes(null,0).
            let p=match object{None=>h.make_null()?,Some(object)=>h.make(object)?};
            Cell::Pointer(p)
        }else{Cell::Value(v)};
        self.stack_mut(s)?.push(cell);Ok(())
    }
    ///  reads all ten fields in order, including their actual
    /// pointer conversions. An unknown/null stack cannot be snapshot zero.
    pub fn snapshot(&self,h:&mut impl PointerHost)->Result<Snapshot,String>{
        self.require_scope()?;
        let mut values=Vec::with_capacity(10);
        for s in READ_ORDER{values.push(self.peek(s,h)?);}
        Ok(Snapshot{values:values.try_into().map_err(|_|"Context Snapshot field count")?})
    }
    /// : TakeSnapshot FIRST. Re-push its resolved objects through
    /// ContextPtrStack.Push, not raw ObjectPtr clones. Preserve any prefix.
    pub fn duplicate_all(&mut self,h:&mut impl PointerHost)->Result<Snapshot,String>{
        let snapshot=self.snapshot(h)?;
        for s in CHANGE_ORDER{self.push(s,snapshot.values[s as usize].clone(),h)?;}
        Ok(snapshot)
    }
    //  full384B ARM2641b64..2641ce4, same CHANGE_ORDER.
    pub fn pop_all(&mut self,h:&mut impl PointerHost)->Result<(),String>{
        for s in CHANGE_ORDER{self.pop(s,h)?;}
        Ok(())
    }
    #[cfg(all(test, feature = "repo-tests"))]
    pub fn null_stack(&mut self,s:Slot){self.stacks[s as usize]=None;}
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Id(NonZeroUsize);
#[derive(Clone,Debug)]
pub struct Guard {pub context:Option<Id>}
/// Per-Battle shared object arena. Default alone leaves the Controller field
/// unknown; the source constructor initializer explicitly allocates and binds
/// one object here. Known binding does not imply known ambient stack contents.
#[derive(Default)]
pub struct Store {objects:Vec<Context>,current:Option<Option<Id>>}
impl Store {
    //  ASM L297-298: managed allocation before Context.ctor.
    pub fn allocate(&mut self)->Id{
        self.objects.push(Context::unconstructed());Id(NonZeroUsize::new(self.objects.len()).unwrap())
    }
    ///  ASM L305-307: the source Controller field write is known,
    /// while the simulated
    /// ambient writer flow remains unhosted. Do not repair that knowledge
    /// merely by rebinding the same object or starting another event.
    pub fn assign_controller_field(&mut self,id:Id)->Result<(),String>{
        self.get_mut(id)?.invalidate_shared_scope();self.current=Some(Some(id));Ok(())
    }
    pub fn construct(&mut self)->Id{
        self.objects.push(Context::constructed());Id(NonZeroUsize::new(self.objects.len()).unwrap())
    }
    /// Controlled binding for an independently established field value.
    /// Rebinding alone never establishes the shared-context writer scope.
    pub fn bind_current(&mut self,id:Option<Id>)->Result<(),String>{
        if let Some(id)=id{self.get(id)?;}
        self.current=Some(id);Ok(())
    }
    //  ASM L889-892: ordinary get_context reads the same +88 field.
    pub fn current(&self)->Result<Option<Id>,String>{self.current.ok_or_else(||
        "Ability.get_context BattleController.m_context/Context ten-stack producer (0600f636/0600fbff/0601009d) Host missing".into())}
    pub fn get(&self,id:Id)->Result<&Context,String>{self.objects.get(id.0.get()-1).ok_or_else(||"Context object identity missing".into())}
    pub fn get_mut(&mut self,id:Id)->Result<&mut Context,String>{self.objects.get_mut(id.0.get()-1).ok_or_else(||"Context object identity missing".into())}
    // : no guard is returned if DuplicateAll fails.
    pub fn begin(&mut self,id:Id,h:&mut impl PointerHost)->Result<Guard,String>{
        self.get_mut(id)?.duplicate_all(h)?;Ok(Guard{context:Some(id)})
    }
    fn guard_context(g:&Guard)->Result<Id,String>{g.context.ok_or_else(||"ChangeGuard null Context".into())}
    //  full140B: pop +28, reread guard/context/+28, push value.
    pub fn set_ability(&mut self,g:&Guard,v:Option<Reference>,h:&mut impl PointerHost)->Result<(),String>{
        self.get_mut(Self::guard_context(g)?)?.pop(Slot::Ability,h)?;
        self.get_mut(Self::guard_context(g)?)?.push(Slot::Ability,Value::Reference(v),h)
    }
    //  full140B: pop/resolve +10, reread, then convert/push.
    pub fn set_source(&mut self,g:&Guard,v:Option<Reference>,h:&mut impl PointerHost)->Result<(),String>{
        self.get_mut(Self::guard_context(g)?)?.pop(Slot::Source,h)?;
        self.get_mut(Self::guard_context(g)?)?.push(Slot::Source,Value::Reference(v),h)
    }
    //  full140B ASM L304-338: shared Buff stack pop, then
    // a fresh conversion and push; this logical handle is not instanceUid.
    pub fn set_buff(&mut self,g:&Guard,v:Option<Reference>,h:&mut impl PointerHost)->Result<(),String>{
        self.get_mut(Self::guard_context(g)?)?.pop(Slot::Buff,h)?;
        self.get_mut(Self::guard_context(g)?)?.push(Slot::Buff,Value::Reference(v),h)
    }
    //  full140B ASM L339-373: the same order on Target+18.
    pub fn set_target(&mut self,g:&Guard,v:Option<Reference>,h:&mut impl PointerHost)->Result<(),String>{
        self.get_mut(Self::guard_context(g)?)?.pop(Slot::Target,h)?;
        self.get_mut(Self::guard_context(g)?)?.push(Slot::Target,Value::Reference(v),h)
    }
    //  full140B ASM L374-408: the Tile+40 pointer stack.
    pub fn set_tile(&mut self,g:&Guard,v:Option<Reference>,h:&mut impl PointerHost)->Result<(),String>{
        self.get_mut(Self::guard_context(g)?)?.pop(Slot::Tile,h)?;
        self.get_mut(Self::guard_context(g)?)?.push(Slot::Tile,Value::Reference(v),h)
    }
    //  full16B: does NOT clear guard.context. Repeated Dispose
    // really invokes PopAll again; no Rust Drop cleanup is invented.
    pub fn dispose(&mut self,g:&Guard,h:&mut impl PointerHost)->Result<(),String>{
        match g.context{None=>Ok(()),Some(id)=>self.get_mut(id)?.pop_all(h)}
    }
}
