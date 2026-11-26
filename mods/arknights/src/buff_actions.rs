//! Buff._RunActions writes the shared Context and returns its modified copy.
//! Original object/field transports remain independent fallible Hosts.

pub trait ContextHost {
    type Container:Copy;
    type Context:Copy;
    fn enter_buff_getter(&mut self)->Result<(),String>;
    fn container(&mut self)->Result<Option<Self::Container>,String>;
    fn container_context(&mut self,container:Self::Container)->Result<Option<Self::Context>,String>;
}
///  full128B, buff-actions-source.asm L207-238: ordinary reads
/// Buff+10, checks raw null, then calls. No owner/alive shortcut.
pub fn context<H:ContextHost>(h:&mut H)->Result<Option<H::Context>,String>{
    h.enter_buff_getter()?;
    let container=h.container()?.ok_or("Buff.get_context null container+10")?;
    h.container_context(container)
}

pub trait Host {
    type Context:Copy;
    type Guard;
    type Entity:Copy;
    type Tile;
    type Actions;
    type Blackboard;
    type Snapshot:Clone;
    fn enter(&mut self)->Result<(),String>;
    fn buff_context(&mut self)->Result<Option<Self::Context>,String>;
    fn begin(&mut self,context:Self::Context)->Result<Self::Guard,String>;
    fn set_buff(&mut self,guard:&mut Self::Guard)->Result<(),String>;
    fn source(&mut self)->Result<Option<Self::Entity>,String>;
    fn set_source(&mut self,guard:&mut Self::Guard,source:Option<Self::Entity>)->Result<(),String>;
    fn owner(&mut self)->Result<Option<Self::Entity>,String>;
    fn set_target(&mut self,guard:&mut Self::Guard,owner:Option<Self::Entity>)->Result<(),String>;
    fn alive(&mut self,owner:Self::Entity)->Result<bool,String>;
    fn root_tile(&mut self,owner:Self::Entity)->Result<Option<Self::Tile>,String>;
    fn set_tile(&mut self,guard:&mut Self::Guard,tile:Option<Self::Tile>)->Result<(),String>;
    fn actions(&mut self,event:u32)->Result<Option<Self::Actions>,String>;
    fn controller_context(&mut self)->Result<Option<Self::Context>,String>;
    fn snapshot(&mut self,context:Self::Context)->Result<Self::Snapshot,String>;
    fn blackboard(&mut self)->Result<Self::Blackboard,String>;
    fn run_actions(&mut self,actions:Option<Self::Actions>,kind:i32,board:Self::Blackboard,snapshot:&mut Self::Snapshot)->Result<bool,String>;
    fn dispose(&mut self,guard:&mut Self::Guard)->Result<(),String>;
}

///  full824B ASM L1-206, ordinary L55-112 of its shorter C.
/// Begin precedes LSDA's protected3168..32c4 region. Setters, getters,
/// bounds checks and ActionUtil failures unwind through Dispose3380/33a4;
/// normal Dispose32dc is outside that region, so it is never attempted twice.
pub fn run<H:Host>(event:u32,set_me_as_target:bool,h:&mut H)->Result<H::Snapshot,String>{
    h.enter()?;
    let context=h.buff_context()?.ok_or("Buff._RunActions null Context before Begin")?;
    let mut guard=h.begin(context)?;
    let result=(||{
        h.set_buff(&mut guard)?;
        let source=h.source()?;h.set_source(&mut guard,source)?;
        if set_me_as_target{let owner=h.owner()?;h.set_target(&mut guard,owner)?;}
        let owner=h.owner()?.ok_or("Buff._RunActions null owner before alive")?;
        // +3c0 -> slot40 -> Entity.get_alive; +480 -> slot52 ->
        // Entity.get_rootTile (virtual-dispatch). Neither means World.alive/tile.
        if h.alive(owner)?{
            let owner=h.owner()?.ok_or("Buff._RunActions null owner before rootTile")?;
            let tile=h.root_tile(owner)?;h.set_tile(&mut guard,tile)?;
        }
        let actions=h.actions(event)?;
        // 25e3264/326c retain both getter calls, even though their return
        // values are not passed to ActionUtil. They may throw or change state.
        h.owner()?;h.source()?;
        let context=h.controller_context()?.ok_or("Buff._RunActions null Controller Context before Snapshot")?;
        let mut snapshot=h.snapshot(context)?;
        let board=h.blackboard()?;
        // A null list is still passed to ActionUtil; its bool is ignored.
        h.run_actions(actions,1,board,&mut snapshot)?;
        // Original memcpy240 precedes Dispose. This is the value copy,
        // retaining object references, not an invented zero snapshot.
        Ok(snapshot.clone())
    })();
    match h.dispose(&mut guard){Ok(())=>result,Err(error)=>Err(error)}
}
