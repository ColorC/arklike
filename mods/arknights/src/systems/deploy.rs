//! Cost regeneration and the fixed deploy script (backends `CostRegen`,
//! `DeployScript`, `DeployTile`, `RangeRotation`, `OperatorAttributes`).

use crate::attributes::{Attr, AttrSet, N_ATTR};
use crate::battle::Battle;
use crate::data::Cell;
use crate::event::{Kind, Payload, Side, Sink};
use crate::fp::Fp;
use crate::snapshot::Direction;
use crate::systems::scheduler::attack_interval;
use crate::world::{Attack, Blocker, OperatorComp, PeriodicTimer, Selector, SkillState};

/// Range grids are written facing RIGHT (col+ forward, row+ to the left
/// side); rotate for the deploy direction.
pub fn rotate(dr: i32, dc: i32, dir: Direction) -> (i32, i32) {
    match dir {
        Direction::Right => (dr, dc),
        Direction::Left => (-dr, -dc),
        Direction::Up => (dc, -dr),
        Direction::Down => (-dc, dr),
    }
}

/// C15: operators whose prefab plays the born clip at speed 1
/// (`Character._useRealBornTimeFromAnim`, `data/operator_born.json`).
pub(crate) fn born_real_anim_time(char_id: &str) -> bool {
    static D: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    D.get_or_init(|| {
        let v: serde_json::Value = serde_json::from_str(crate::rule_data_str!("operator_born.json")).expect("operator_born.json");
        v["use_real_born_time_from_anim"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)).collect()
    })
    .iter()
    .any(|k| k == char_id)
}

/// Character.PlayBornAnimationAndEffect: a `_useRealBornTimeFromAnim`
/// operator plays its animator `Born` clip at speed 1, so BORN lasts the clip
/// length (`born_clip_seconds`, tools/extract_operator_born.py).
pub(crate) fn born_clip_seconds(char_id: &str) -> Option<Fp> {
    static D: std::sync::OnceLock<std::collections::BTreeMap<String, f64>> = std::sync::OnceLock::new();
    D.get_or_init(|| {
        let v: serde_json::Value = serde_json::from_str(crate::rule_data_str!("operator_born.json")).expect("operator_born.json");
        v["born_clip_seconds"].as_object().into_iter().flatten().filter_map(|(k, s)| s.as_f64().map(|s| (k.clone(), s))).collect()
    })
    .get(char_id)
    .map(|s| Fp::from_data(*s))
}

pub(crate) fn dir_name(d: Direction) -> &'static str {
    match d {
        Direction::Up => "UP",
        Direction::Right => "RIGHT",
        Direction::Down => "DOWN",
        Direction::Left => "LEFT",
    }
}

/// K3 (`16`): a squad member's deck card (`Deck.Card`).
#[derive(Clone, Copy, Debug, Default)]
pub struct Card {
    /// Deck.Card.m_remainingCnt; None for operator cards.
    pub remaining: Option<i64>,
    pub spawned: i64,
    /// The operator this card put on the field (USING).
    pub on_field: Option<crate::world::Uid>,
    /// First frame the card is READY again after a recycle (RESPAWNING).
    pub ready_frame: u32,
    pub native:Option<crate::card_respawn_timer::NativeCard>,
    pub respawn_timer:Option<crate::card_respawn_timer::NativeRespawnTimer>,
    /// Deck.Card CLR default false; modifiers own these actual native fields.
    pub respawn_disabled:bool,
    pub respawn_timer_stopped:bool,
    /// `m_respawnCostMultCnt`.
    pub mult_cnt: i64,
    /// Price paid to the deck for this deployment (redeploy multiplier included).
    /// Entity.get_cost instead reads the current Cost attribute.
    pub paid: i64,
    pub last_death_reason: u8,
}

/// `BattleController.deltaPlayTime` as FP raw (K2 `k2_tests::dt`).
const DT_RAW: u128 = 143165440;

/// Ticks a `PeriodicTimer` of `secs` whole seconds (`ResetRespawnTime`
/// : ObscuredInt seconds -> FP) needs: `remaining -= dt` until
/// <= 0 (`PeriodicTimer.Update` ), i.e. ceil(secs / dt) -- with
/// the FP dt slightly under 1/30 that is 30 * secs + 1 for secs >= 1.
pub fn respawn_ticks(secs: i64) -> u32 {
    if secs <= 0 {
        return 0;
    }
    let num = (secs as u128) << 32;
    num.div_ceil(DT_RAW) as u32
}

impl<S: Sink> Battle<S> {
    /// Shared operator/TokenCard READY state for scripted and live operations.
    pub(crate) fn card_ready(&self, i: usize) -> bool {
        let misc=self.environments.native_card_misc.options(i);
        self.cards[i].native.is_some_and(|n|misc.permits_state(n.state))
            && self.cards[i].remaining.is_none_or(|n|n>0||self.ops[i].level_token_card.as_ref().is_some_and(|p|p.infinity==Some(true)))
            && self.ops[i].level_token_card.as_ref().is_none_or(|p|!p.hidden&&p.refusal.is_none()&&(misc.dont_occupy_max_deploy||self.cards[i].native.and_then(|n|n.max_deploy).is_some_and(|n|self.cards[i].spawned<i64::from(n))))
            && !self.game_mode_card_hidden(i)
    }

    /// PC Card.get_cost6f2310 -> RuntimeCostModifier719120 aggregate ->
    /// CalculateRuntimeCardCost6872b0. Raw character data remains separate.
    pub fn card_cost(&self,ti:usize)->i64{self.native_card_cost(ti)}

    /// K3: `Deck.Card.OnRecycle` for the card whose operator just
    /// left (withdraw or death): RESPAWNING for `respawnTime`, one more cost
    /// step, and the deploy slot is free again.
    pub(crate) fn card_recycle(&mut self, uid: crate::world::Uid) {
        let Some(ti) = self.world.op[uid as usize].as_ref().map(|o| o.template as usize) else { return };
        if ti < self.n_squad && self.ops[ti].level_token_card.is_some() {
            if let Err(why)=self.native_token_card_recycled(uid,ti){self.refuse(crate::backend::Mech::Component,why);return;}
            match self.native_character_uses_deploy_slot(uid){Ok(true)=>self.deployed-=1,Ok(false)=>{},Err(why)=>self.refuse(crate::backend::Mech::Component,why)}
            return;
        }
        if ti >= self.n_squad || self.cards[ti].on_field != Some(uid) {
            return;
        }
        // K4 (`2`): `ResetRespawnTime` takes the
        // card's attribute snapshot (BattleCharacterData: potentials -4 / -6 s
        // included); the table key frame only without it.
        let period=match self.native_card_period_for(uid,ti){Ok(period)=>period,Err(why)=>{self.refuse(crate::backend::Mech::Component,why);return;}};
        // Roguelike duel / deify choose stage: _SetRespawnTimeAndMultCntZero.
        let zero = self.game_mode_respawn_zero();
        let period=if zero{Fp::ZERO}else{period};
        if let Err(why)=self.reset_card_respawn(ti,period){self.refuse(crate::backend::Mech::Component,why);return;}
        if zero{self.finish_card_respawn(ti);}
        let add_cost_count=match self.cards[ti].native {
            Some(native)=>native.add_cost_count,
            None=>{self.refuse(crate::backend::Mech::Component,"native recycle Card options absent".into());return;}
        };
        let c = &mut self.cards[ti];
        c.last_death_reason = self.world.finish_reason[uid as usize];
        c.on_field = None;
        if !zero&&add_cost_count&&!self.ops[ti].small_c_talents.iter().any(|p|p.kind==crate::talent_small_c::Kind::Redeploy)&&!crate::module_runtime_effects::has_redeploy(&self.ops[ti]){c.mult_cnt += 1;}
        match self.native_character_uses_deploy_slot(uid){Ok(true)=>self.deployed-=1,Ok(false)=>{},Err(why)=>self.refuse(crate::backend::Mech::Component,why)}
        // [STUB CreateDeckBuff] A persistent deck lock survives ordinary recycling.
        self.casting_card_tick();
    }

    /// K3: a retreat order (`Character.Withdraw`, manual):
    /// refund min((int)(m_withdrawCostRecoverRatio x cost), (int)
    /// (_maxWithdrawCostRatioOfRawCost x data cost)) through
    /// `BattleController.ModifyCost` (假设： capped at the max cost), then
    /// `FinishMe(WITHDRAW)`. 假设： `withdrawable` (+0x36e) holds and
    /// `allowWithdrawGainCost` (data +0x90 false, +0x509 true) holds for a
    /// squad operator; `m_limitMaxWithdrawCostByDeployUse` off.
    pub(crate) fn withdraw_order(&mut self, o: &crate::snapshot::RetreatOrder) -> bool {
        let target=self.session_input.targets.get_mut(&("retreatScript".into(),o.tick,o.char_id.clone())).and_then(|v|if v.is_empty(){None}else{v.remove(0)});
        let ti=if let Some(u)=target{self.world.op.get(u as usize).and_then(Option::as_ref).map(|p|p.template as usize).filter(|&i|i<self.n_squad)}else{self.ops[..self.n_squad].iter().position(|t|t.char_id==o.char_id)};
        let Some(ti) = ti else {
            // Owned summon cards use the same retreat queue. Token refund
            // and withdrawability rules remain in the ordinary Withdraw Host.
            if let Some(uid)=self.live_ops.iter().copied().find(|&u|self.world.alive[u as usize]&&target.is_none_or(|wanted|wanted==u)&&self.world.unit_meta[u as usize].token_host.is_some()&&self.world.op[u as usize].as_ref().is_some_and(|p|self.ops[p.template as usize].char_id==o.char_id)){
                let ok=self.withdraw_node(uid,false,false,true);
                if !ok{self.refuse(crate::backend::Mech::PlayerRetreat,format!("{}: token is not withdrawable",o.char_id));}
                return ok;
            }
            self.refuse(crate::backend::Mech::PlayerRetreat, format!("{} at {}: not in the squad", o.char_id, o.tick));
            return false;
        };
        if self.ops[ti].level_token_card.is_some() {
            let living:Vec<_>=self.live_ops.iter().copied().filter(|&u|self.world.alive[u as usize]&&self.world.op[u as usize].as_ref().is_some_and(|p|p.template as usize==ti)&&target.is_none_or(|wanted|wanted==u)).collect();
            return if living.len()==1 {self.withdraw_node(living[0],false,false,true)} else {false};
        }
        let Some(uid) = target.or(self.cards[ti].on_field).filter(|&u| self.world.alive[u as usize]) else {
            // [STUB Character.Withdraw] A known card with no living field
            // character is an inapplicable player action, not a missing Host.
            // Return failure without a refund, recycle or Withdraw callback.
            return false;
        };
        if self.fan_forbid_retreat(uid) {
            return false;
        }
        self.withdraw_refund(uid);
        self.finish_unit(uid, None, "withdraw");
        true
    }

    /// `Character.Withdraw` L108-159: the refund that
    /// `get_allowWithdrawGainCost` gates. Only a squad operator
    /// reaches it: the Token override returns false, and
    /// `Character.get_allowWithdrawGainCost` needs `data+0x90 == 0` and
    /// `this+0x509` (A-0233 / A-0234 hold both for a squad operator).
    pub(crate) fn withdraw_refund(&mut self, uid: crate::world::Uid) {
        let Some(ti) = self.world.op[uid as usize].as_ref().map(|o| o.template as usize) else { return };
        if ti >= self.n_squad || self.ops[ti].level_token_card.is_some() || self.world.unit_meta[uid as usize].predefined {
            return;
        }
        if self.support_kind(uid,crate::trait_support::Kind::Merchant){return;}
        let (ratio, max_ratio) = self.ops[ti].withdraw_ratio;
        // Character.Withdraw L108-158: the refund base is the
        // live Entity Cost attribute, independent of the deck price paid.
        let cost = {
            self.entity_cost(uid)
        };
        let a = (ratio * cost as f32) as i64;
        let b = (max_ratio * self.ops[ti].cost as f32) as i64;
        let refund = self.relic_remaining_refund(uid).or_else(||self.equipment_native_withdraw_refund(uid)).or_else(||self.equipment_paid_refund(ti)).unwrap_or_else(||a.min(b).max(0));
        let pre = self.cost;
        self.cost = (self.cost + refund).min(self.level.options.max_cost.max(pre));
        if S::ENABLED && self.cost != pre {
            let post = self.cost;
            self.emit_cost_change(Some(uid), "withdraw", pre, post);
        }
    }

    /// T10a: `Nodes.Withdraw.Execute` (rule-spec loaded-c L51-84)
    /// through `Character.Withdraw`. The Character cast is the
    /// node's own type check (an Enemy / other Entity -> false); L65
    /// `Entity.get_isAlive`  gates it; L71-77 `_force` skips
    /// `Character.get_withdrawable` L42 (`+0x36e == 0`;
    /// `Character.BuildAsPredefined` L100 sets +0x36e = 1, and
    /// `Trap.get_withdrawable` L37-46 lets the Trap ctor's
    /// +0x578 = 1 re-allow a Trap). L161-178: `_switchToDeadState` ->
    /// DEADLIKE_WITHDRAW 5, else the node's manual 0 -> SILENT_WITHDRAW 6;
    /// `_needLog` only names the auto-withdraw log line (no logger in M1).
    pub(crate) fn withdraw_node(&mut self,uid:crate::world::Uid,switch_to_dead:bool,force:bool,need_log:bool)->bool {self.withdraw_character_full(uid,switch_to_dead,force,false,need_log)}
    pub(crate) fn withdraw_character_full(&mut self, uid: crate::world::Uid, switch_to_dead: bool, force: bool, manual:bool, need_log: bool) -> bool {
        let u = uid as usize;
        if self.world.op[u].is_none() || !self.world.alive[u] {
            return false;
        }
        // The node's own `Character` cast (the +0xfd0 vslot receiver): a
        // squad operator or a predefined Token / Trap, never an Enemy
        // (Enemy: Unit, not Character).
        if !force {
            // [STUB Character.get_isWithdrawable] A siege flag prevents
            // manual retreat while enabled; forced withdrawals still work.
            match self.native_buff_any_flag(uid, &[27]) {
                Ok(true) => return false,
                Ok(false) => {},
                Err(why) => { self.refuse(crate::backend::Mech::PlayerRetreat,why); return false; }
            }
            let m = &self.world.unit_meta[u];
            let ti=self.world.op[u].as_ref().unwrap().template as usize;
            let withdrawable = if self.ops[ti].level_token_card.is_some() {
                // Token cards use Character.Build, not BuildAsPredefined.
                // Trap.get_withdrawable b090e0 then applies its authored flag.
                if m.is_trap() {
                    match crate::level_token_cards::root_fields(&self.ops[ti].char_id).and_then(|f|f["_withdrawable"].as_i64()) {
                        Some(n)=>n!=0,
                        None=>{self.refuse(crate::backend::Mech::PlayerRetreat,"token Trap._withdrawable source missing".into());return false;}
                    }
                } else {true}
            } else {!m.predefined || m.is_trap()};
            if !withdrawable {
                return false;
            }
        }
        self.withdraw_refund(uid);
        // L179-188: with manual 0, `_needLog` only picks
        // BattleLogger.LogAutoWithdraw; M1 has no battle logger.
        let _ = need_log;
        let code = if switch_to_dead { crate::world::finish::DEADLIKE_WITHDRAW } else if manual {crate::world::finish::WITHDRAW} else { crate::world::finish::SILENT_WITHDRAW };
        self.finish_unit_code(uid, None, "withdraw", code);
        true
    }

    /// Entity.get_cost L41-44 -> Attributes.GetValueRoundToInt(4),
    ///  L33-38. This FP round path does not narrow to float32.
    pub(crate) fn entity_cost(&self, uid: crate::world::Uid) -> i64 {
        crate::g3f::round_fp_to_i32(self.world.attrs[uid as usize].get(Attr::Cost))
    }

    pub(crate) fn phase_cost(&mut self) {
        let step = self.level.options.cost_increase_time;
        // PC BattleCostManager.UpdateCost 684d20: locked/full timers freeze;
        // the PrecisePeriodicTimer uses MathUtil.LE, not raw FP >= period.
        if step <= Fp::from_raw(42_950) || self.cost >= self.level.options.max_cost {
            return;
        }
        if self.enemy_casting_tiles.cost_locks.is_empty() {self.cost_timer += self.dt.mul(self.small_c_cost_rate());}
        while step - self.cost_timer < Fp::from_raw(42_950) {
            self.cost_timer -= step;
            if self.cost < self.level.options.max_cost {
                self.cost += 1;
                if S::ENABLED {
                    let c = self.cost;
                    self.emit_cost_change(None, "natural", c - 1, c);
                }
            }
        }
    }

    pub(crate) fn phase_player_input(&mut self) {
        self.remaining_card_input();
        self.casting_card_tick();
        self.small_a_player_input();
        self.passive_player_input();
        self.crowd_summon_player_input();
        self.casting_token_player_input();
        self.game_mode_ui_input();
        // Review round 1 (F4, 4-compare K4(c)(d)): the queue replays player
        // input, so only the shared resources (cost, the deployed-unit limit)
        // keep it FIFO. An order whose own card or tile is not ready (card
        // on the field, redeploy not READY, tile occupied, advanced build
        // mask) waits in place while the later due orders go on -- the
        // player's later taps did not wait for it.
        let mut qi = 0;
        while let Some(order) = self.deploy_queue.get(qi) {
            if order.tick > self.frame {
                break;
            }
            let order = order.clone();
            if self.remaining_is_card(&order.char_id){qi+=1;continue;}
            if crate::crowd_summons::is_summon_deploy_id(&order.char_id) || crate::enemy_casting_tokens::has_card_source(&order.char_id){qi+=1;continue;}
            let (ti, under, need) = match self.check_squad_deploy(&order) {
                Ok(v) => v,
                Err((_, true, None)) => break,
                Err((_, false, None)) => { qi += 1; continue; },
                Err((why, _, Some(mech))) => { self.refuse(mech, why); self.deploy_queue.remove(qi); continue; },
            };
            let cell = Cell { row: order.row, col: order.col };
            self.deploy_queue.remove(qi);
            let uid = match self.try_deploy_squad_unit(ti, cell, order.direction, need) {
                Ok(uid) => uid,
                Err(why) => {self.refuse(crate::backend::Mech::DeployTile,why);continue;},
            };
            self.game_mode_deployed(uid, under);
        }
        self.skill_manual_orders();
        self.extra_skill_orders();
        self.device_orders();
    }

    /// One set of runtime gates for scripts, interactive receipts and legal_tiles.
    pub(crate) fn check_squad_deploy(&self, order: &crate::snapshot::DeployOrder)
        -> Result<(usize, Option<crate::world::Uid>, i64), (String, bool, Option<crate::backend::Mech>)> {
        let wait = |s: &str| (s.to_string(), false, None);
        let cell = Cell { row: order.row, col: order.col };
        let tile = self.level.tile(cell).ok_or_else(||wait("tile_outside_map"))?;
        let idx = (cell.row * self.level.width + cell.col) as usize;
        let candidates = (0..self.n_squad).filter(|&i|self.ops[i].char_id==order.char_id).collect::<Vec<_>>();
        let ti=match candidates.iter().copied().find(|&i|self.card_ready(i)){
            Some(ti)=>ti,
            None=>{
                if let Some(why)=candidates.iter().find_map(|&i|self.ops[i].level_token_card.as_ref().and_then(|p|p.refusal.as_ref())){
                    return Err((why.clone(),false,Some(crate::backend::Mech::DeployTile)));
                }
                return Err(wait("card_on_field_cooldown_or_hidden"));
            }
        };
        if let Some(why)=self.ops[ti].level_token_card.as_ref().and_then(|p|p.refusal.as_ref()) {return Err((why.clone(),false,Some(crate::backend::Mech::DeployTile)));}
        match self.check_native_card_placement(ti,cell,order.direction,true) {
            Ok(true)=>{},Ok(false)=>return Err(wait("card_build_condition")),
            Err(e)=>return Err((e,false,Some(crate::backend::Mech::DeployTile))),
        }
        let under=self.op_at_cell[idx].filter(|&o|self.game_mode_overlappable(o,idx));
        if self.op_at_cell[idx].is_some() && under.is_none() {return Err(wait("tile_occupied"));}
        if !self.game_mode_buildable(cell) {return Err(wait("tile_not_buildable"));}
        match self.casting_rope_tile_deployable(cell) {
            Ok(true)=>{}, Ok(false)=>return Err(wait("rope_tile_not_deployable")),
            Err(e)=>return Err((e,false,Some(crate::backend::Mech::SpecialTiles))),
        }
        if !self.small_c_deploy_tile_allowed(ti,cell)||!self.runtime_module_deploy_tile_allowed(ti,cell){return Err(wait("redeploy_tile_not_allowed"));}
        let need=if self.passive_is_free_special_build(ti){0}else{self.card_cost(ti)};
        if self.cost<need{return Err(("insufficient_cost".into(),true,None));}
        if self.passive_uses_slot(ti)&&!self.environments.native_card_misc.options(ti).dont_occupy_deploy&&self.deployed>=self.level.options.character_limit{return Err(("deploy_limit".into(),true,None));}
        match self.token_card_routes_buildable(ti,cell) {
            Ok(true)=>{},Ok(false)=>return Err(wait("token_blocks_route_or_build_condition")),
            Err(e)=>return Err((e,false,Some(crate::backend::Mech::DeployTile))),
        }
        Ok((ti,under,need))
    }

    pub fn session_deploy_check(&self, order:&crate::snapshot::DeployOrder)->Result<(),String> {
        let cell=Cell{row:order.row,col:order.col};
        self.level.tile(cell).ok_or("tile_outside_map")?;
        if let Some(ti)=(0..self.n_squad).find(|&i|self.ops[i].char_id==order.char_id){
            return self.check_squad_deploy(order).map(|_|()).map_err(|e|e.0);
        }
        if self.remaining_is_card(&order.char_id) {return self.remaining_deploy_check(order).map(|_|());}
        match self.small_a_device_deploy_check(order){Ok(_)=>return Ok(()),Err(e) if e=="not_small_a_device"=>{},Err(e)=>return Err(e)}
        match self.passive_device_deploy_check(order){Ok(_)=>return Ok(()),Err(e) if e=="not_passive_device"=>{},Err(e)=>return Err(e)}
        if crate::crowd_summons::is_summon_deploy_id(&order.char_id){return self.crowd_deploy_check(order).map(|_|());}
        if crate::enemy_casting_tokens::has_card_source(&order.char_id){return self.casting_token_deploy_check(order).map(|_|()).map_err(|e|e.0);}
        Err("unknown_card".into())
    }

    /// Source/Host preflight is independent of ordinary availability and tile
    /// legality gates: forced native deployment may bypass those gates, but
    /// cannot execute an unavailable unit. Call before withdrawing an old UID.
    pub(crate) fn squad_deploy_source_check(&self, ti: usize, cell: Cell) -> Result<(), String> {
        let tpl=self.ops.get(ti).ok_or("deployment Character data absent")?;
        if let Some(plan)=&tpl.level_token_card {
            if let Some(why)=&plan.refusal {return Err(why.clone());}
            plan.profile.as_ref().ok_or("TokenCard native profile absent")?;
        }
        self.level.tile(cell).ok_or("deployment Tile absent")?;
        let card=self.cards.get(ti).ok_or("deployment Card absent")?;
        card.native.as_ref().ok_or("deployment Card ctor/Init transport absent")?;
        card.respawn_timer.as_ref().ok_or("deployment Card respawn timer absent")?;
        if tpl.level_token_card.is_some() {
            i32::try_from(card.remaining.ok_or("TokenCard remainingCnt absent")?)
                .map_err(|_|"TokenCard remainingCnt outside i32")?;
        }
        if self.dt<=Fp::ZERO {return Err("deployment Card requires positive battle deltaTime".into());}
        Ok(())
    }

    #[cfg(all(test, feature = "repo-tests"))]
    pub(crate) fn deploy_squad_unit(&mut self, ti: usize, cell: Cell, direction: Direction, need: i64) -> crate::world::Uid {
        self.try_deploy_squad_unit(ti,cell,direction,need).expect("test deployment source/Host")
    }

    pub(crate) fn try_deploy_squad_unit(&mut self, ti: usize, cell: Cell, direction: Direction, need: i64) -> Result<crate::world::Uid,String> {
        self.try_deploy_squad_unit_with_card_draw(ti,cell,direction,need,false,false,false)
    }
    /// Native Draw flags are independent of paid cost. Every production path
    /// keeps source preflight, Card.get_cost snapshot and failure propagation.
    pub(crate) fn try_deploy_squad_unit_with_card_draw(&mut self, ti:usize, cell:Cell, direction:Direction, need:i64, freely:bool, force_reduce:bool, dont_update:bool)->Result<crate::world::Uid,String> {
        self.squad_deploy_source_check(ti,cell)?;
        let deploy_card_cost=self.card_cost(ti);
        let card_misc=self.native_card_misc(ti)?;
        let tpl = self.ops[ti].clone();
        let token_profile=tpl.level_token_card.as_ref().map(|plan|plan.profile.as_ref().ok_or("TokenCard native profile absent")).transpose()?;
        let spawn_side=token_profile.map(|profile|profile.side).unwrap_or(Side::Ally);
        let idx = (cell.row * self.level.width + cell.col) as usize;
        for (m, d) in tpl.refusals.clone() {
            self.refuse(m, d);
        }
        let cost_pre = self.cost;
        self.cost -= need;
        self.lifecycle_card_deployed(ti);
        if self.passive_uses_slot(ti)&&!card_misc.dont_occupy_deploy {self.deployed += 1;}
        self.deploy_seq += 1;
        let class = (self.level.enemies.len() + ti) as u16;
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::Cost.idx()] = Fp::from_int(deploy_card_cost);
        raw[Attr::MaxHp.idx()] = tpl.max_hp;
        raw[Attr::Atk.idx()] = tpl.atk;
        raw[Attr::Def.idx()] = tpl.def;
        raw[Attr::MagicResistance.idx()] = tpl.res;
        raw[Attr::AttackSpeed.idx()] = tpl.attack_speed;
        raw[Attr::BaseAttackTime.idx()] = tpl.base_attack_time;
        raw[Attr::BlockCnt.idx()] = Fp::from_int(tpl.block_cnt);
        raw[Attr::SpRecoveryPerSec.idx()] = tpl.sp_recovery;
        raw[Attr::SpRecoverRatio.idx()] = Fp::ONE;
        raw[Attr::SlowDown.idx()] = Fp::ONE;
        let attrs = AttrSet::new(raw);
        let uid = self.world.spawn_unborn(spawn_side, class, crate::route::centre(cell), attrs);
        self.world.unit_meta[uid as usize].native_kind = token_profile.map(|profile|profile.native_kind).unwrap_or("Character");
        if let Some(profile)=token_profile {
            self.world.unit_meta[uid as usize].category=profile.category;
            self.world.unit_meta[uid as usize].filter_tags=profile.filter_tags.clone();
            self.world.unit_meta[uid as usize].predefined=true;
            self.register_predefined_normal_attacks(ti);
        }
        self.world.unit_meta[uid as usize].id = tpl.char_id.clone();
        self.world.unit_meta[uid as usize].actual_character = true;
        self.world.unit_meta[uid as usize].created_time = self.play_time;
        self.buffs.ensure_owner(uid);
        let u = uid as usize;
        let bits = crate::grid_range::GridRange::from_grid(self.level.width,self.level.height,cell,direction,&tpl.range);
        self.world.deploy_cost_this_time[u]=Some(deploy_card_cost as i32);
        self.world.op[u] = Some(OperatorComp {
            template: ti as u16,
            tile: cell,
            melee: tpl.melee,
            deploy_seq: self.deploy_seq,
            range_bits: bits,
            range_dir: direction,
            range_extend: 0,
            skill: tpl.skill.as_ref().map(|s| SkillState { def: ti as u16, sp: s.init_sp, charges: 0, active: None }),
            fly_first: tpl.fly_first,
            selector: if tpl.fly_first {
                Selector::SecondaryFilterAdvancedFlyFirst
            } else if tpl.melee {
                Selector::BlockedOrAdvanced
            } else {
                Selector::Advanced
            },
            deployed_at: self.play_time,
            cond: Vec::new(),
            skill_buffs: Vec::new(),
        });
        self.native_card_misc_snapshot(ti,uid,card_misc)?;
        self.init_motion(uid, i32::from(tpl.airborne_on_deploy));
        let face_vector = match direction {
            Direction::Up => (0.0, 1.0), Direction::Right => (1.0, 0.0),
            Direction::Down => (0.0, -1.0), Direction::Left => (-1.0, 0.0),
        };
        self.init_native_facing(uid, face_vector);
        if tpl.level_token_card.is_none() {self.world.attack[u] = Some(Attack {
            timer: PeriodicTimer::new_ready(attack_interval(attrs.get(Attr::BaseAttackTime), attrs.get(Attr::AttackSpeed))),
            damage_type: tpl.damage_type,
            penetrate_ratio: Fp::ZERO,
            penetrate_fixed: Fp::ZERO,
        });}
        if tpl.melee || tpl.level_token_card.is_some() {
            let cap = attrs.get(Attr::BlockCnt).floor_int();
            self.world.blocker[u] = Some(Blocker { capacity: cap, used: 0 });
        }
        self.op_at_cell[idx] = Some(uid);
        self.live_ops.push(uid);
        self.native_card_draw_deployed(ti,uid,freely,force_reduce,dont_update)?;
        if let Some(profile)=token_profile {
            self.locate_token_card(uid,profile)?;
        }
        self.casting_card_spawned(ti)?;
        self.act44_card_spawned(ti,uid)?;
        self.act46_card_spawned(ti,uid)?;
        self.cards[ti].paid = need;
        self.world.op_state[u] = crate::systems::combat::OP_BORN;
        self.world.op_born_left[u] = Fp::ONE;
        if born_real_anim_time(&tpl.char_id) {
            match born_clip_seconds(&tpl.char_id) {
                Some(len) => self.world.op_born_left[u] = len,
                None => self.refuse(crate::backend::Mech::OperatorBornAnimTime, tpl.char_id.clone()),
            }
        }
        let (cost_post, dir) = (self.cost, dir_name(direction));
        self.world.last_death_reason[u] = self.cards[ti].last_death_reason;
        // PC Character.OnInit creates talent Buffs before inited=true;
        // Unit.OnBorn attaches common Buffs after it. The Units phase has
        // already taken its object snapshot, so this unit first ticks at F+1.
        self.publish_unit_unity_created(uid)?;
        self.comp_init_before_born(uid);
        // SelectorTrigger.Reset: a fresh find-target ticker
        // (waitFirstPeriod false) for every attack trigger of the unit.
        self.op_search_next.retain(|k, _| k.0 != uid);
        // Init registers native Buff attribute layers even when OnStart waits
        // for the first update. Report the real post-init deployment state.
        // Keep the cost-paid gameplay hook before Init, as before.
        let r = self.world.uref(uid);
        let (attrs, hp) = (self.world.attrs[u], self.world.hp[u]);
        self.emit(Kind::Deploy, Some(r), None, || Payload::Deploy { row: cell.row, col: cell.col, dir, cost_pre, cost_post, hp, attrs });
        // Native event order reports deployment before the cost-change
        // receipt. The gameplay cost was already deducted above; this keeps
        // the observable session contract in native order.
        self.emit_cost_change(Some(uid), "deploy", cost_pre, cost_post);
        self.owner_born_event(uid);
        self.comp_attach_common_born(uid);
        self.operator_buffs_born(uid);
        self.support_deploy(uid);
        self.trait_combat_on_deploy(uid);
        self.tile_sync_unit(uid);
        self.relic_on_born(uid);
        self.cond_on_deploy(uid);
        let post_born_epoch=self.node_refusal_epoch;
        if !self.owner_post_born_event(uid) {
            if self.node_refusal_epoch!=post_born_epoch {return Err("Character post-born callback refused".into());}
            return Ok(uid);
        }
        self.comp_attach_trait_born(uid);
        self.equipment_talent_born(uid);
        self.equipment_family_deploy(uid);
        self.equipment_mode_remaining_deploy(uid);
        self.crowd_summons_on_operator_deploy(uid);
        self.talent_probability_cost_on_operator_deploy(uid);
        self.passive_on_deploy(uid);
        self.active_lp_support_deploy(uid);
        self.active_wz_deploy(uid);
        self.remaining_mode_deploy(uid);
        self.dependency_deploy(uid);
        self.remaining_deploy(uid);
        self.other_lz_deploy(uid);
        self.other_lz_tokens_deploy(uid);
        self.lz_attacks_deploy(uid);
        self.small_a_restore_mana(uid);
        self.relic_card_events_on_deploy(uid,ti,need);
        self.irene54_deploy(uid);
        self.rosmon54_deploy(uid);
        self.remaining54_deploy(uid);
        Ok(uid)
    }
}
