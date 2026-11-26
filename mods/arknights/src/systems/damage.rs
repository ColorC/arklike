//! Per-packet damage pipeline (backends `DamagePipelineOrder`,
//! `DamageFormula`, `DamageFormulaStatics`, `FragileProtect`,
//! `ShieldAbsorb`, `DeathCallback`). Every packet is settled on its own;
//! packets are never merged within a tick.

use crate::battle::Battle;
use crate::data::DamageType;
use crate::event::{DamageProducer, DamageStages, Kind, Payload, Sink};
use crate::fp::Fp;

/// NoSourceDamage L91-109; SetSharedFlag shifts the index.
/// Entity.DoApplyModifier L218-238 consumes bit3 before set_hp.
pub const DAMAGE_UNDEADABLE: u32 = 1 << 3;
pub const DAMAGE_WITHOUT_MODIFY: u32 = 1 << 4;
use crate::world::Uid;

/// `BattleFormula.CalculateDamageInternal` (rule-spec ) arithmetic,
/// without its Host layer. Statics: minimum ratio FP(0.05f) (PRTS),
/// percent scale FP(0.01f) (rodata, value per PRTS).
pub fn calculate_damage_internal(
    atk: Fp,
    damage_type: DamageType,
    def: Fp,
    res: Fp,
    penetrate_ratio: Fp,
    penetrate_fixed: Fp,
) -> Fp {
    let min_ratio = Fp::from_f32(0.05);
    let scale = Fp::from_f32(0.01);
    match damage_type {
        DamageType::Physical => {
            let floor = atk.mul(min_ratio);
            let defense = (def - penetrate_fixed).max(Fp::ZERO);
            let defense = defense.mul(Fp::ONE - penetrate_ratio);
            floor.max(atk - defense)
        }
        DamageType::Magical => {
            let floor = atk.mul(min_ratio);
            let resistance = (res - penetrate_fixed).max(Fp::ZERO);
            let resistance = resistance.mul(Fp::ONE - penetrate_ratio);
            let percent = (Fp::from_int(100) - resistance).max(Fp::ZERO);
            floor.max(atk.mul(percent).mul(scale))
        }
        DamageType::True | DamageType::Heal | DamageType::Elemental => atk,
    }
}

/// C21 (`2`): one node packet (`Battle::node_damage`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct NodePacket {
    /// None = the NoSource form.
    pub src: Option<Uid>,
    /// The unit the packet is calculated against (def / res).
    pub at: Uid,
    /// The unit the packet is applied to.
    pub dst: Uid,
    /// Final atk (value x atk scale).
    pub atk: Fp,
    pub dtype: DamageType,
    ///  L58-60 preserves the producer attack type into Modifier.
    pub attack_type: Option<crate::damage_context::SourceAttackType>,
    /// ON_CALCULATE_DAMAGE on the source (WithSourceOnCalDmg).
    pub calc: bool,
    /// SKIP_MODIFIER_EVENT.
    pub skip: bool,
    /// INVINCIBLE cancels the packet.
    pub unhurtable: bool,
    pub ignore_for_sp: bool,
}

impl<S: Sink> Battle<S> {
    fn capture_damage_producer(&self,producer:Option<u32>)->Option<DamageProducer>{
        if !S::ENABLED{return None;}
        producer.map(|b|{let inst=self.buffs.insts[b as usize];let spec=self.buffs.spec_of(b);
            DamageProducer{buff:b,effect:spec.key.clone(),source_kind:spec.source_kind.name(),owner:inst.owner,source:inst.source,trigger:None}})
    }
    pub(crate) fn deal_periodic_damage(&mut self,s:Uid,t:Uid,a:Fp,ty:DamageType,pr:Fp,pf:Fp){self.deal_damage_typed(s,t,a,ty,pr,pf,false,Some(crate::damage_context::SourceAttackType::BUFF));}
    pub fn deal_buff_damage(&mut self,src:Uid,dst:Uid,atk:Fp,ty:DamageType){self.deal_damage_typed(src,dst,atk,ty,Fp::ZERO,Fp::ZERO,false,Some(crate::damage_context::SourceAttackType::BUFF));}
    pub(crate) fn deal_buff_damage_with_producer(&mut self,src:Uid,dst:Uid,atk:Fp,ty:DamageType,producer:u32){
        self.deal_damage_with_producer(src,dst,atk,ty,Fp::ZERO,Fp::ZERO,false,Some(crate::damage_context::SourceAttackType::BUFF),Some(producer));
    }
    pub(crate) fn deal_damage(
        &mut self,
        src: Uid,
        dst: Uid,
        atk: Fp,
        damage_type: DamageType,
        penetrate_ratio: Fp,
        penetrate_fixed: Fp,
    ) {
        self.deal_damage_ex(src, dst, atk, damage_type, penetrate_ratio, penetrate_fixed, false);
    }

    /// [STUB FilterAbilityFamily] Explicit skill-emitter provenance. A
    /// synchronous packet carries the multiplier as its own attack value;
    /// nested talent packets and ordinary attacks receive no ambient flag.
    pub(crate) fn deal_skill_damage(&mut self,src:Uid,dst:Uid,atk:Fp,ty:DamageType,pr:Fp,pf:Fp){
        let atk=atk.mul(self.equipment_attack_skill_scale(src,true));
        self.equipment_native_ability_hit(src,dst);
        self.deal_damage(src,dst,atk,ty,pr,pf);
    }

    /// C10: `deal_damage` with the modifier's `ignoreForSp` (no SP on hit
    /// taken, as NoSourceDamage).
    /// [STUB ApplyDamage] Keep attack identity on ordinary melee/ranged hits;
    /// periodic/Buff damage continues to use the untyped entry point.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn deal_damage_ex(&mut self,src:Uid,dst:Uid,atk:Fp,damage_type:DamageType,penetrate_ratio:Fp,penetrate_fixed:Fp,ignore_for_sp:bool) {
        self.deal_damage_typed(src,dst,atk,damage_type,penetrate_ratio,penetrate_fixed,ignore_for_sp,None);
    }
    #[allow(clippy::too_many_arguments)]
    pub fn deal_normal_damage_ex(&mut self,src:Uid,dst:Uid,atk:Fp,damage_type:DamageType,penetrate_ratio:Fp,penetrate_fixed:Fp,ignore_for_sp:bool) {
        self.deal_damage_typed(src,dst,atk,damage_type,penetrate_ratio,penetrate_fixed,ignore_for_sp,Some(crate::damage_context::SourceAttackType::NORMAL));
    }
    /// [STUB BuffDuringCasting] A kill receipt belongs to this packet alone,
    /// not an unrelated nested damage callback or a target already dead.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn deal_normal_damage_killed(&mut self,src:Uid,dst:Uid,atk:Fp,damage_type:DamageType,penetrate_ratio:Fp,penetrate_fixed:Fp,ignore_for_sp:bool) -> bool {
        self.deal_damage_typed(src,dst,atk,damage_type,penetrate_ratio,penetrate_fixed,ignore_for_sp,Some(crate::damage_context::SourceAttackType::NORMAL))
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn deal_damage_typed(
        &mut self,
        src: Uid,
        dst: Uid,
        atk: Fp,
        damage_type: DamageType,
        penetrate_ratio: Fp,
        penetrate_fixed: Fp,
        ignore_for_sp: bool,
        attack_type: Option<crate::damage_context::SourceAttackType>,
    ) -> bool {
        self.deal_damage_typed_outcome(src,dst,atk,damage_type,penetrate_ratio,penetrate_fixed,ignore_for_sp,attack_type).1
    }

    #[allow(clippy::too_many_arguments)]
    /// (accepted, killed): action chaining and kill callbacks are distinct.
    pub(crate) fn deal_damage_typed_outcome(
        &mut self,
        src: Uid,
        dst: Uid,
        atk: Fp,
        damage_type: DamageType,
        penetrate_ratio: Fp,
        penetrate_fixed: Fp,
        ignore_for_sp: bool,
        attack_type: Option<crate::damage_context::SourceAttackType>,
    ) -> (bool, bool) {
        self.deal_damage_with_producer(src,dst,atk,damage_type,penetrate_ratio,penetrate_fixed,ignore_for_sp,attack_type,None)
    }

    /// [STUB Entity.ApplyModifier] Explicit producer travels with this packet,
    /// including nested callbacks. No ambient skill/buff identity is inferred.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn deal_damage_with_producer(&mut self,src:Uid,dst:Uid,atk:Fp,damage_type:DamageType,
        penetrate_ratio:Fp,penetrate_fixed:Fp,ignore_for_sp:bool,
        attack_type:Option<crate::damage_context::SourceAttackType>,producer:Option<u32>) -> (bool,bool) {
        let producer=self.capture_damage_producer(producer);
        let split=self.packet_split.take();
        let d = dst as usize;
        let refusal_epoch = self.node_refusal_epoch;
        if !self.world.alive[d] || self.node_refusal_epoch != refusal_epoch {
            return (false,false);
        }
        // Unit rules `attackTypes` (fan input only): the packet's type is drawn.
        let damage_type = if self.unit_rules_any() { self.unit_rule_attack_type(src, damage_type) } else { damage_type };
        self.goal54_splash_damage(src,dst,atk,damage_type,penetrate_ratio,penetrate_fixed);
        {
            if self.misc_replace_attack(Some(src),dst,attack_type.is_some_and(|a|a.bits()&3!=0)){return (false,false);}
            let atk=self.small_a_skill_damage_atk(src,atk,attack_type.is_some_and(|a|a.bits()&3!=0));
            let atk=self.global_talent_atk(Some(src),dst,atk,attack_type.is_some_and(|a|a.bits()&3!=0));
            let atk=self.passive_talent_atk(Some(src),dst,atk,attack_type.is_some_and(|a|a.bits()&3!=0));
            let atk=self.misc_talent_atk(Some(src),dst,atk,attack_type.is_some_and(|a|a.bits()&3!=0));
            let atk=self.trait_summon_atk(src,dst,atk,attack_type.is_some_and(|a|a.bits()&3!=0));
            let atk=self.runtime_module_attack(src,dst,atk,attack_type.is_some_and(|a|a.bits()&3!=0));
            let atk=atk.mul(self.equipment_token_host_attack_scale(src,dst));
            let (module_scale,module_ratio,module_fixed)=self.equipment_attack_formula(src,dst,damage_type,attack_type.is_some_and(|a|a.bits()&3!=0));
            let atk=atk.mul(self.dynamic_attack_scale(src,dst));
            let atk=atk.mul(module_scale);
            let penetrate_ratio=penetrate_ratio+module_ratio;let penetrate_fixed=penetrate_fixed+module_fixed;
            let atk=self.small_b_atk(src,dst,atk,attack_type.is_some_and(|a|a.bits()&3!=0))+self.small_b_magic_add(dst,damage_type);
            let (small_ratio,small_fixed)=self.small_b_pen(src,dst,damage_type,attack_type.is_some_and(|a|a.bits()&3!=0));
            let atk=self.small_c_atk(Some(src),dst,atk);
            let (small_c_ratio,small_c_fixed)=self.small_c_pen(Some(src),dst,damage_type);
            let penetrate_ratio=penetrate_ratio+small_c_ratio;let penetrate_fixed=penetrate_fixed+small_c_fixed;
            let damage_type=self.small_c_weak_dtype(Some(src),dst,atk,damage_type);
            let before_pen = self.attacker_pen_ratio(src, damage_type);
            let penetrate_ratio=penetrate_ratio+self.relic_damage_penetration(Some(src),dst,damage_type,attack_type.is_some_and(|a|a.bits()&3!=0));
            let atk = if self.graph_ev_mask & crate::nodes::ev_bit(crate::nodes::Ev::CalculateDamage) != 0 {
                self.calc_damage_atk(src, dst, atk)
            } else { atk };
            let atk = if self.graph_ev_mask & crate::nodes::ev_bit(crate::nodes::Ev::BeingCalculateDamage) != 0 {
                self.being_calc_damage_atk(dst, damage_type, atk)
            } else { atk };
            // [STUB BattleFormula.CalculateDamage] A-9803: temporary source
            // penetration created by ON_CALCULATE_DAMAGE belongs to this
            // packet, before the formula; ON_AFTER_OUTPUT_DAMAGE clears it.
            // Retain already captured packet penetration without adding it twice.
            let penetrate_ratio = penetrate_ratio + small_ratio + self.attacker_pen_ratio(src, damage_type) - before_pen;
            let penetrate_fixed = penetrate_fixed + small_fixed + if damage_type==DamageType::Physical{self.active_extra_device_penetration(src).max(self.passive_penetration(src))}else{Fp::ZERO} + self.misc_magic_penetration(Some(src),damage_type) + self.instant_damage_penetration(src, dst) + if damage_type==DamageType::Physical {self.tv_tokens_penetration(src,dst)}else{Fp::ZERO};
            let mut st = self.world.stats[d];
            if damage_type==DamageType::Magical{st.res=st.res.mul(Fp::ONE-self.global_talent_res_ratio(src));}
            let penetrate_fixed=penetrate_fixed+self.equipment_talent_lifecycle_penetration(src,damage_type)+self.equipment_mode_remaining_pen(Some(src),damage_type);
            let formula = calculate_damage_internal(atk, damage_type, st.def, st.res, penetrate_ratio, penetrate_fixed);
            // P3 D19b: MeleeModifierSplitter divides the calculated damage.
            let formula = match split { Some(k) if k > 1 => formula.div(Fp::from_int(k)), _ => formula };
            let p = NodePacket { attack_type, src: Some(src), at: dst, dst, atk, dtype: damage_type,
                calc: false, skip: false, unhurtable: true, ignore_for_sp };
            return self.settle_damage_modifier_with_kill(p, atk, formula, penetrate_ratio, penetrate_fixed, 0, st, producer);
        }

    }

    /// C21 (`2`): a node packet (FixedValueDamage /
    /// DamageViaMaxHpRatio) through BattleUtil.CalculateDamageByAtk* and
    /// Entity.ApplyModifier; true when it was applied (not
    /// evaded, not cancelled by INVINCIBLE, target alive).
    ///
    /// The packet is computed against `p.at` (BattleFormula.CalculateDamage:
    /// ON_CALCULATE_DAMAGE on the source only when `p.calc`, the penetration
    /// of a source as for its attacks, def / res of `p.at`) and applied to
    /// `p.dst`. `p.skip` = SKIP_MODIFIER_EVENT (ApplyModifier: no
    /// ON_BEFORE_APPLYING_MODIFIER, no OnOutputModifier, no
    /// _OnApplyingModifier -> Entity.OnTakeDamage: no evasion,
    /// no SP on hit taken, no ON_TAKE_DAMAGE / ON_OUTPUT_DAMAGE programs, no
    /// ON_APPLIED_MODIFIER / ON_AFTER_OUTPUT_DAMAGE); INVINCIBLE cancels
    /// only when `p.unhurtable` (OnTakeDamage, or OnApplyingSkippedModifer
    /// with SKIP_MODIFIER_CONSIDER_UNHURTABLE). A sourceless packet rolls
    /// no evasion and meets no source-relative scale (as NoSourceDamage,
    /// C8).
    pub(crate) fn node_damage(&mut self, p: NodePacket) -> bool { self.node_damage_with_shared(p,0) }

    pub(crate) fn node_damage_with_shared(&mut self, p: NodePacket, shared_flags: u32) -> bool {
        self.node_damage_with_producer(p,shared_flags,None)
    }

    pub(crate) fn node_damage_with_producer(&mut self, p: NodePacket, shared_flags: u32, producer:Option<u32>) -> bool {
        let producer=self.capture_damage_producer(producer);
        self.node_damage_with_identity(p,shared_flags,producer)
    }

    pub(crate) fn node_damage_for_trigger(&mut self,p:NodePacket,shared_flags:u32,buff:u32,trigger:u64)->bool{
        let mut producer=self.capture_damage_producer(Some(buff));
        if let Some(p)=producer.as_mut(){p.trigger=Some(trigger);}
        self.node_damage_with_identity(p,shared_flags,producer)
    }

    fn node_damage_with_identity(&mut self,mut p:NodePacket,shared_flags:u32,producer:Option<DamageProducer>)->bool{
        let d = p.dst as usize;
        let refusal_epoch = self.node_refusal_epoch;
        if !self.world.alive[d] || self.node_refusal_epoch != refusal_epoch {
            return false;
        }
        if !p.skip { if let Some(src)=p.src { self.goal54_splash_damage(src,p.dst,p.atk,p.dtype,Fp::ZERO,Fp::ZERO); } }
        if !p.skip&&self.misc_replace_attack(p.src,p.dst,p.attack_type.is_some_and(|a|a.bits()&3!=0)){return false;}
        let mut atk = if p.skip {p.atk}else{let atk=self.global_talent_atk(p.src,p.dst,p.atk,p.attack_type.is_some_and(|a|a.bits()&3!=0));self.passive_talent_atk(p.src,p.dst,atk,p.attack_type.is_some_and(|a|a.bits()&3!=0))};
        if !p.skip {atk=self.misc_talent_atk(p.src,p.dst,atk,p.attack_type.is_some_and(|a|a.bits()&3!=0));}
        if let Some(s) = p.src.filter(|_| p.calc) {
            if self.graph_ev_mask & crate::nodes::ev_bit(crate::nodes::Ev::CalculateDamage) != 0 {
                atk = self.calc_damage_atk(s, p.at, atk);
            }
        }
        if p.calc && self.graph_ev_mask & crate::nodes::ev_bit(crate::nodes::Ev::BeingCalculateDamage) != 0 {
            atk = self.being_calc_damage_atk(p.at, p.dtype, atk);
        }
        if !p.skip {if let Some(o)=p.src{atk=self.small_b_atk(o,p.dst,atk,p.attack_type.is_some_and(|a|a.bits()&3!=0));}}
        if !p.skip {atk+=self.small_b_magic_add(p.dst,p.dtype);}
        let (small_ratio,small_fixed)=if !p.skip{p.src.map_or((Fp::ZERO,Fp::ZERO),|o|self.small_b_pen(o,p.dst,p.dtype,p.attack_type.is_some_and(|a|a.bits()&3!=0)))}else{(Fp::ZERO,Fp::ZERO)};
        if !p.skip{if let Some(o)=p.src{atk=self.trait_summon_atk(o,p.dst,atk,p.attack_type.is_some_and(|a|a.bits()&3!=0));}}
        if !p.skip{if let Some(o)=p.src{atk=self.runtime_module_attack(o,p.dst,atk,p.attack_type.is_some_and(|a|a.bits()&3!=0));}}
        if !p.skip{atk=atk.mul(p.src.map_or(Fp::ONE,|s|self.equipment_token_host_attack_scale(s,p.dst)));}
        let mut ast = self.world.stats[p.at as usize];
        if p.dtype==DamageType::Magical{ast.res=ast.res.mul(Fp::ONE-p.src.map_or(Fp::ZERO,|s|self.global_talent_res_ratio(s)));}
        let pen = small_ratio + p.src.map_or(Fp::ZERO, |s| self.attacker_pen_ratio(s, p.dtype));
        let fixed=p.src.and_then(|s|self.cond_attack(s,p.dst,p.dtype)).map_or(Fp::ZERO,|(_,fixed)|fixed);
        let fixed = fixed + p.src.filter(|_| p.attack_type.is_some()).map_or(Fp::ZERO, |s| self.instant_damage_penetration(s, p.dst));
        let fixed = fixed + if p.dtype==DamageType::Physical{p.src.map_or(Fp::ZERO,|s|self.active_extra_device_penetration(s).max(self.passive_penetration(s)))}else{Fp::ZERO};
        let fixed = fixed + self.misc_magic_penetration(p.src,p.dtype) + if p.dtype==DamageType::Physical {p.src.map_or(Fp::ZERO,|s|self.tv_tokens_penetration(s,p.dst))}else{Fp::ZERO};
        let fixed=fixed+small_fixed;
        let atk=if p.skip{atk}else{self.small_c_atk(p.src,p.dst,atk)};
        let (small_c_ratio,small_c_fixed)=self.small_c_pen(p.src,p.dst,p.dtype);
        let pen=pen+small_c_ratio+if p.skip{Fp::ZERO}else{self.relic_damage_penetration(p.src,p.dst,p.dtype,p.attack_type.is_some_and(|a|a.bits()&3!=0))};let fixed=fixed+small_c_fixed;
        if !p.skip{p.dtype=self.small_c_weak_dtype(p.src,p.dst,atk,p.dtype);}
        let (module_scale,module_ratio,module_fixed)=if p.skip{(Fp::ONE,Fp::ZERO,Fp::ZERO)}else{p.src.map_or((Fp::ONE,Fp::ZERO,Fp::ZERO),|s|self.equipment_attack_formula(s,p.dst,p.dtype,p.attack_type.is_some_and(|a|a.bits()&3!=0)))};
        let atk=atk.mul(module_scale);let pen=pen+module_ratio;let fixed=fixed+module_fixed;
        let fixed=fixed+if p.skip{Fp::ZERO}else{p.src.map_or(Fp::ZERO,|s|self.equipment_talent_lifecycle_penetration(s,p.dtype))};
        let fixed=if p.skip{fixed}else{fixed+self.equipment_mode_remaining_pen(p.src,p.dtype)};
        let atk=atk.mul(if p.skip{Fp::ONE}else{p.src.map_or(Fp::ONE,|src|self.dynamic_attack_scale(src,p.dst))});
        let formula = calculate_damage_internal(atk, p.dtype, ast.def, ast.res, pen, fixed);
        {
            return self.settle_damage_modifier(p, atk, formula, pen, fixed, shared_flags, ast, producer);
        }

    }

    /// A0270 ordinary, node, sourceless and environment packets share the
    /// same native event order. Formula is calculated before ApplyModifier;
    /// each buff/node then writes the current FP value in place.
    #[allow(clippy::too_many_arguments)]
    fn settle_damage_modifier(&mut self, p: NodePacket, atk: Fp, formula: Fp,
        pen: Fp, fixed: Fp, shared_flags: u32, formula_attrs: crate::world::Stats,producer:Option<DamageProducer>) -> bool {
        self.settle_damage_modifier_with_kill(p,atk,formula,pen,fixed,shared_flags,formula_attrs,producer).0
    }

    #[allow(clippy::too_many_arguments)]
    fn settle_damage_modifier_with_kill(&mut self, p: NodePacket, atk: Fp, formula: Fp,
        pen: Fp, fixed: Fp, shared_flags: u32, formula_attrs: crate::world::Stats,producer:Option<DamageProducer>) -> (bool,bool) {
        let enable = self.packet_uses_cancel_modifier(p.src, p.dst);
        // Hide the outer lane even for an unrelated nested packet. Graphs
        // without this Op keep the already-closed F event sequence.
        let active = enable.then_some(crate::systems::nodes::LiveModifier {
            source: p.src, target: p.dst, cancelled: None,
        });
        let saved = std::mem::replace(&mut self.live_modifier, active);
        let key=self.enemy_damage_events.pending_key.take();
        let outer_key=std::mem::replace(&mut self.enemy_damage_events.active_key,key);
        let outer_delta=self.enemy_damage_events.delta.take();
        let mut killed=false;
        let result = self.settle_damage_modifier_inner(p, atk, formula, pen, fixed, shared_flags, formula_attrs, producer, &mut killed);
        self.live_modifier = saved;
        self.enemy_damage_events.active_key=outer_key;
        self.enemy_damage_events.delta=outer_delta;
        (result,killed)
    }

    #[allow(clippy::too_many_arguments)]
    fn settle_damage_modifier_inner(&mut self, p: NodePacket, atk: Fp, formula: Fp,
        pen: Fp, fixed: Fp, shared_flags: u32, formula_attrs: crate::world::Stats,producer:Option<DamageProducer>, killed: &mut bool) -> bool {
        use crate::nodes::Ev;
        use crate::systems::nodes::{ModInfo, CancelReason};
        let d = p.dst as usize;
        if !self.active_field_can_affect(p.src,p.dst){return false;}
        if p.src.is_some_and(|s|!self.relic_card_events_can_hit(s,p.dtype)){return false;}
        if p.src.is_some_and(|s|!self.enemy_casting_extra_can_hit(s,p.dtype)){return false;}
        if p.src.is_some_and(|s|!self.passive_can_hit(s,p.dtype)){return false;}
        if p.src.is_some_and(|s|!self.crowd_summon_can_hit(s,p.dtype)){return false;}
        if p.src.is_some_and(|s|!self.talent_probability_cost_can_hit(s,p.dtype)){return false;}
        if self.ak_tokens_friendly_hit(p.src,p.dst,p.attack_type.is_some_and(|a|a.bits()&3!=0)){return true;}
        let refusal_epoch = self.node_refusal_epoch;
        let modp = !p.skip;
        let mut node_blocked = Fp::ZERO;
        //  L74: BeforeApplying receives the same packet flags too.
        let mut info = ModInfo { attack_type: p.attack_type, damage: true, heal: false, dtype: p.dtype, value: formula, cancelled: false, shared: { shared_flags }, ignore_for_sp: p.ignore_for_sp };
        // ApplyModifier L64-68: before any modifier events.
        if self.modifier_is_cancelled(info.cancelled,info.value){return false;}
        if modp {
            if !self.casting_steal_before_target(p.src,p.dst,info){return false;}
            if self.live_modifier.is_some() {
                info = self.damage_modifier_event(p.src, p.dst, info, Ev::BeforeApplyingModifier, shared_flags);
                // ApplyModifier L77-85: only INTERRUPT exits here.
                if self.live_modifier.is_some_and(|m| m.cancelled == Some(CancelReason::Interrupt)) { return false; }
            } else { self.modifier_event(Ev::BeforeApplyingModifier, p.src, p.dst, info); }
            if !self.world.alive[d] || self.node_refusal_epoch != refusal_epoch { return false; }
        }
        if !p.skip {
            // [STUB ON_OUTPUT_MODIFIER] The actual outgoing packet runs
            // before damage-specific callbacks; INTERRUPT replaces it.
            if let Some(src)=p.src {info=self.damage_modifier_owner_event(src,p.src,p.dst,info,Ev::OutputModifier,shared_flags);}
            if self.live_modifier.is_some_and(|m|m.cancelled==Some(CancelReason::Interrupt)) {return false;}
            // ApplyModifier L91-96: source output before target take.
            info = self.damage_modifier_event(p.src, p.dst, info, Ev::OutputDamage, shared_flags);
            if !self.world.alive[d] || self.node_refusal_epoch != refusal_epoch { return false; }
            if !info.cancelled && info.value>Fp::ZERO{self.equipment_mode_remaining_output(p.src);}
            // ApplyModifier L91-96 -> _OnApplyingModifier
            // L50-88: this target phase precedes unhurtable/miss and TakeDamage.
            // +0x970 -> slot 131 -> Entity.OnTakeDamage (virtual-dispatch).
            info = self.applying_modifier_event(p.src, p.dst, info, shared_flags);
            if !self.world.alive[d] || self.node_refusal_epoch != refusal_epoch { return false; }
            // OnTakeDamage L59-80 cancels before its buff container,
            // which still dispatches. DamageScale itself rejects cancellation.
            let unhurtable = p.unhurtable && !(self.active_attack_sleep(p.src,p.dst)||self.other_lz_tokens_sleep_hit(p.src,p.dst)||p.src.is_some_and(|s|self.global_talent_can_sleep(s))&&self.world.abnormal[d]&crate::buff::ABN_SLEEP!=0) && (self.world.abnormal[d] & crate::buff::ABN_INVINCIBLE != 0 || self.reborning(p.dst));
            if self.live_modifier.is_some() {
                if unhurtable { self.cancel_live_modifier(CancelReason::Unhurtable,info.value); }
                info.cancelled |= self.live_modifier.is_some_and(|m| m.cancelled.is_some());
            } else { info.cancelled = unhurtable; }
            if let Some(src) = p.src {
                let missed = !(p.dtype==DamageType::Physical && self.equipment_wave46_front(src,p.dst).1) && !self.equipment_mode_unavoidable(src,p.dst,p.dtype) && !(p.dtype==DamageType::Physical && self.small_a_unavoidable(src)) && (self.dynamic_evade(src,p.dst,p.dtype) || self.equipment_attack_evade(p.dst,p.dtype) || self.equipment_evade(p.dst,p.dtype) || self.trait_combat_evade(p.dst,p.dtype) || (self.world.side[src as usize]==crate::event::Side::Enemy && self.small_a_smoke_evade(src,p.dtype,p.attack_type.is_some_and(|a|a.bits()&3!=0))) || self.small_a_evade(src,p.dst,p.dtype) || self.small_c_evade(p.dst,p.dtype) || self.aura_evade(src,p.dst,p.dtype) || self.passive_token_evade(p.dst,p.dtype) || self.other_lz_evade(src,p.dst,p.dtype) || !self.ammo_unavoidable(src) && !self.active_wz_unavoidable(src) && (self.global_talent_evade(p.dst,p.dtype) || self.equipment_talent_evade(p.src,p.dst,p.dtype) || self.talent_evades(src, p.dst, p.dtype) || self.ammo_evade(Some(src), p.dst) || self.passive_evade(p.dst, p.dtype) || self.no_level_evade(p.dst,p.dtype) || self.active_wz_evade(p.dst,p.dtype) || self.active_clause_evade(p.dst,p.dtype) || self.active_support_evade(p.dst,p.dtype) || self.active_lp_core_evade(p.dst,p.dtype) || self.active_lp_special_evade(p.src,p.dst,p.dtype) || self.tv_support_evade(p.dst,p.dtype) || self.other_special_evade(p.dst,p.dtype) || self.ak_move_evade(p.dst,p.dtype)));
                if missed { self.cancel_live_modifier(CancelReason::HitFailed,info.value); self.active_extra_missed(p.dst); self.other_special_evaded(p.dst); }
                info.cancelled |= missed;
                if missed {self.relic_damage_avoided(p.dst);self.wave53_evaded(p.dst);}
            }
            // SpController.OnTakeDamage runs before the buff
            // container: a later C3 Evade does not undo this recovery.
            // SpController.OnTakeDamage L49-52 uses the same getter.
            if !self.modifier_is_cancelled(info.cancelled,info.value) && !p.ignore_for_sp {
                if self.world.op[d].is_some() { self.gain_sp(p.dst, 4); }
                else if self.world.enemy[d].is_some() { self.enemy_recover_sp(p.dst, 4); }
            }
            if !info.cancelled { self.bounce_take_force(p.dst,p.src,info.value); }
            let outer_blocked = std::mem::replace(&mut self.node_blocked, Fp::ZERO);
            info = self.damage_modifier_event(p.src, p.dst, info, Ev::TakeDamage, shared_flags);
            node_blocked = std::mem::replace(&mut self.node_blocked, outer_blocked);
            if !self.world.alive[d] || self.node_refusal_epoch != refusal_epoch { return false; }
            // [STUB blaze2_e_003_t[inverse]] ON_TAKE_DAMAGE sees the old
            // down mode before this hit reaches small_c_before_hp.
            if !info.cancelled {self.equipment_family_take_damage(p.src,p.dst);}
        } else {
            info.cancelled = p.unhurtable && (self.world.abnormal[d] & crate::buff::ABN_INVINCIBLE != 0 || self.reborning(p.dst));
            // A6 group 6: Entity.OnApplyingSkippedModifer (pc
            // ) cancels with UNHURTABLE first (above), then always runs
            // BuffContainer.OnApplyingSkippedModifier  ->
            // Buff.OnApplyingSkippedModifier  on the target with
            // the same Modifier (CancelModifier writes it back).
            if self.graph_ev_mask & crate::nodes::ev_bit(Ev::ApplyingSkippedModifier) != 0 {
                if info.cancelled && self.live_modifier.is_some() { self.cancel_live_modifier(CancelReason::Unhurtable,info.value); }
                info = self.damage_modifier_event(p.src, p.dst, info, Ev::ApplyingSkippedModifier, shared_flags);
                if !self.world.alive[d] || self.node_refusal_epoch != refusal_epoch { return false; }
            }
        }
        if self.node_refusal_epoch != refusal_epoch { return false; }
        // ApplyModifier L104-108: reread after target callbacks;
        // a DamageScale may have made this packet numerically zero.
        if self.modifier_is_cancelled(info.cancelled,info.value){
            // Battle detail (battleStats): a barrier (BlockDamage) took the
            // whole hit -- logged as a settle with no HP damage, unseen by
            // observers, so play is the same with or without it.
            if self.battle_stats.on && !info.cancelled && node_blocked > Fp::ZERO {
                let hp = self.world.hp[d];
                let stages = DamageStages { attack_type:p.attack_type.map(|t|t.bits()),producer,damage_type: p.dtype.name(), atk, def: formula_attrs.def, res: formula_attrs.res,
                    penetrate_ratio: pen, penetrate_fixed: fixed, formula, after_scale: Fp::ZERO,
                    shield_absorbed: node_blocked, hp_damage: Fp::ZERO, hp_pre: hp, hp_post: hp };
                let (src, dst) = (p.src.map(|s| self.world.uref(s)), self.world.uref(p.dst));
                self.emit_log_only(Kind::DamageSettle, src, Some(dst), || Payload::Damage(stages));
                self.stats_damage(p.src, p.dst, Fp::ZERO);
            }
            return false;
        }
        let mut after_scale = info.value;
        if let Some(src) = p.src.filter(|_| !p.skip && !info.cancelled) {
            if let Some(scale) = self.talent_damage_scale(src, p.dst, p.dtype) {
                after_scale = after_scale.mul(scale);
            }
            if self.character_host(src) {
                after_scale = self.cond_damage_scale(src, p.dst, after_scale);
            }
            after_scale = after_scale.mul(self.multi_target_talent_damage_scale(Some(src), p.dst));
        }
        let after_scale=after_scale.mul(if p.attack_type.is_some_and(|a|a.bits()&4!=0){self.small_a_dot_scale(p.dst)}else{Fp::ONE});
        let after_scale=after_scale.mul(self.small_a_packet_scale(p.dst,p.dtype)).mul(self.global_talent_scale(p.src,p.dst,p.dtype)).mul(self.passive_token_damage_scale(p.src,p.dst,p.dtype)).mul(self.passive_talent_scale(p.src)).mul(self.passive_talent_packet_scale(p.src,p.dst,p.dtype)).mul(self.misc_talent_scale(p.src,p.dst,p.dtype,p.attack_type.is_some_and(|a|a.bits()&3!=0)));
        let st = self.world.stats[d];
        let after_scale=after_scale.mul(self.small_c_scale(p.dst,p.dtype));
        let after_scale = after_scale.mul(self.healing_mode_damage_scale(p.src, p.dst, p.dtype));
        let after_scale = after_scale.mul(self.other_special_damage_scale(p.src,p.dst,p.dtype));
        let after_scale = after_scale.mul(self.special_cc_damage_scale(p.src,p.dst,p.dtype));
        let after_scale = after_scale.mul(self.ammo_special_damage_scale(p.src, p.dst, p.dtype));
        let after_scale = after_scale.mul(p.src.map_or(Fp::ONE,|s|self.crowd_summon_damage_scale(s,p.dst,p.dtype)));
        let after_scale = after_scale.mul(self.talent_probability_cost_damage_scale(p.dst));
        let after_scale = after_scale.mul(self.passive_taken_scale(p.src,p.dst));
        let after_scale = after_scale.mul(self.equipment_attack_magical_scale(p.src,p.dtype));
        let after_scale = after_scale.mul(self.equipment_taken_scale(p.src,p.dst,p.dtype)).mul(self.equipment_wave48_b_damage_scale(p.src,p.dst,p.dtype,info.shared&crate::trap_runtime::ENVIRONMENT_DAMAGE!=0));
        let after_scale = after_scale.mul(self.equipment_output_scale(p.src,p.dst)).mul(self.equipment_wave46_trap_scale(p.src)).mul(self.equipment_wave46_environment(p.dst,info.shared&crate::trap_runtime::ENVIRONMENT_DAMAGE!=0));
        let after_scale=after_scale.mul(self.equipment_mode_output(p.src,p.dst,p.dtype)).mul(self.equipment_mode_taken(p.dst,p.dtype));
        let after_scale=after_scale.mul(self.equipment_family_output(p.src));
        let after_scale=after_scale.mul(self.equipment_charge_taken(p.dst));
        let after_scale = self.active_wz_protect(p.dst,p.dtype,after_scale);
        let after_scale=after_scale.mul(self.other_lz_support_scale(p.dst));
        let after_scale=self.other_lz_support_protect(p.dst,after_scale);
        let after_scale = after_scale.mul(self.active_attack_damage_scale(p.src,p.dst));
        let after_scale = after_scale.mul(self.active_talent_damage_scale(p.src,p.dst));
        let after_scale=after_scale.mul(self.other_modes_damage_scale(p.src,p.dst)).mul(self.ak_tokens_damage_scale(p.dst,p.dtype)).mul(self.social_taken_scale(p.dst,p.dtype));
        let after_scale = after_scale.mul(self.tv_core_taken_scale(p.dst)).mul(self.aura_damage_scale(p.src,p.dst,p.dtype));
        let after_scale = after_scale.mul(self.active_clause_taken_scale(p.dst));
        let after_scale = after_scale.mul(self.active_brand_scale(p.dst,p.dtype));
        let after_scale=after_scale.mul(self.dynamic_damage_scale(p.src,p.dst));
        let after_scale=after_scale.mul(self.fan_damage_scale(p.src.filter(|_|!p.skip),p.dst));
        let before_block=after_scale;
        let after_scale = if info.cancelled { after_scale } else { self.talent_probability_cost_lin_guard(p.dst, after_scale) };
        let after_scale = if info.cancelled { after_scale } else { self.talent_probability_cost_vvana_absorb(p.src, p.dst, after_scale) };
        if !p.skip && after_scale<before_block {self.relic_damage_avoided(p.dst);}
        let after_scale=if !info.cancelled && !p.skip {self.active_extra_damage(p.src,p.dst,p.dtype,after_scale)}else{after_scale};
        let after_scale=if !info.cancelled && !p.skip {self.duration_damage(p.dst,after_scale)}else{after_scale};
        let after_scale=if !info.cancelled && !p.skip {self.active_talent_damage(p.dst,p.dtype,after_scale)}else{after_scale};
        let after_scale=if !info.cancelled && !p.skip {self.active_clause_damage(p.dst,after_scale)}else{after_scale};
        let after_scale=if !info.cancelled && !p.skip {self.recovery_damage(p.dst,p.dtype,after_scale)}else{after_scale};
        let after_scale=if !info.cancelled {self.active_field_damage_floor(p.src,p.dst,after_scale,p.attack_type)}else{after_scale};
        let after_scale=if !info.cancelled && !p.skip {self.active_lp_core_damage(p.dst,after_scale)}else{after_scale};
        let after_scale=if !info.cancelled && !p.skip {self.active_lp_support_damage(p.src,p.dst,p.dtype,after_scale)}else{after_scale};
        let after_scale=if !info.cancelled&&!p.skip{after_scale.mul(self.irene54_taken_scale(p.dst,p.dtype)).mul(self.sandbox54_fragile(p.dst,p.dtype))}else{after_scale};
        let after_scale=if !info.cancelled&&!p.skip{after_scale.mul(self.remaining54_scale(p.src,p.dst))}else{after_scale};
        let after_scale=self.target_element_cage_damage(p.src,p.dst,p.attack_type).unwrap_or(after_scale);
        let after_scale=self.lz_attacks_guard(p.src,p.dst,after_scale,p.attack_type);
        if !info.cancelled&&!p.skip{self.social_before_damage(p.src,p.dst,p.dtype,after_scale,p.attack_type.is_some_and(|a|a.bits()&3!=0));}
        // [STUB ShieldLayer] A physical shield consumes an accepted positive
        // packet, including unavoidable attacks; it is not an evasion roll.
        let after_scale=if !info.cancelled&&!p.skip&&after_scale>Fp::ZERO&&self.equipment_next_shield(p.dst,p.dtype){self.relic_damage_avoided(p.dst);Fp::ZERO}else{after_scale};
        let before_block=after_scale;
        let after_scale=self.other_lz_tokens_absorb(p.src,p.dst,after_scale);
        if !info.cancelled && !p.skip && after_scale<before_block {self.relic_damage_avoided(p.dst);}
        let after_scale=if !info.cancelled&&!p.skip{self.small_b_value(p.src,p.dst,p.dtype,p.attack_type.is_some_and(|a|a.bits()&3!=0),after_scale)}else{after_scale};
        if !info.cancelled&&!p.skip{self.small_c_attack_taken(p.src,p.dst,p.dtype,after_scale,p.attack_type.is_some_and(|a|a.bits()&3!=0));}
        let small_c_absorbed=if !info.cancelled&&!p.skip{self.small_c_absorb(p.dst,after_scale)}else{Fp::ZERO};
        let after_scale=after_scale-small_c_absorbed;
        let after_scale=if info.cancelled {after_scale}else{self.prop_like_damage(p.dst,after_scale,p.dtype)};
        let token_absorbed=if info.cancelled || p.skip {Fp::ZERO}else{self.target_tokens_absorb(p.dst,after_scale)};
        let passive_absorbed = if info.cancelled {Fp::ZERO} else {self.passive_absorb(p.src,p.dst,(after_scale-token_absorbed).max(Fp::ZERO),p.dtype)};
        let shadow_absorbed=if info.cancelled||p.skip{Fp::ZERO}else{self.shadow54_absorb(p.dst,(after_scale-token_absorbed-passive_absorbed).max(Fp::ZERO),p.dtype)};
        let passive_absorbed=passive_absorbed+shadow_absorbed;
        let after_scale=self.aura_flat_damage(p.dst,after_scale,p.dtype);
        let before_block=after_scale;
        let after_scale=self.aura_shield_damage(p.dst,after_scale);
        let after_scale=if !info.cancelled&&!p.skip{self.equipment_mode_shield(p.dst,after_scale)}else{after_scale};
        if !info.cancelled && !p.skip && after_scale<before_block {self.relic_damage_avoided(p.dst);}
        let shield_absorbed = if info.cancelled { Fp::ZERO } else { token_absorbed + passive_absorbed + self.absorb_healing_shield(p.dst, (after_scale-passive_absorbed-token_absorbed).max(Fp::ZERO), p.dtype) };
        // Battle detail (battleStats): the part a barrier node took before this
        // packet reached HP (the event only; HP uses the reduced packet).
        let shown_absorbed = if self.battle_stats.on && !info.cancelled { shield_absorbed + node_blocked } else { shield_absorbed };
        if !p.skip && small_c_absorbed+shield_absorbed>Fp::ZERO {self.relic_damage_avoided(p.dst);}
        if !info.cancelled && p.src.is_some() && p.src!=Some(p.dst) && after_scale>Fp::ZERO {self.active_support_on_damage(p.dst);}
        let to_hp = if info.cancelled { Fp::ZERO } else { after_scale - shield_absorbed };
        let hp_pre = self.world.hp[d];
        //  L218-238: this modifier's flag8 clamps the HP input
        // before set_hp / TrySetHpZero. A cancelled packet never applies it
        // ( L104-107). This does not modify the owner's abnormal state.
        let undeadable = shared_flags & DAMAGE_UNDEADABLE != 0 && !info.cancelled;
        let next_hp = if undeadable { (hp_pre - to_hp).max(Fp::ONE).min(st.max_hp) } else { hp_pre - to_hp };
        let next_hp=self.lz_attacks_lethal(p.dst,next_hp);
        let next_hp=self.special_cc_lethal(p.dst,next_hp).unwrap_or(next_hp);
        let next_hp=self.talent_probability_cost_lethal(p.dst,next_hp).unwrap_or(next_hp);
        let next_hp=self.active_extra_lethal(p.dst,next_hp);
        let next_hp=self.active_clause_lethal(p.dst,next_hp);
        let next_hp=self.equipment_mode_hp_floor(p.dst,next_hp);
        let next_hp=self.ak_move_lethal(p.src,p.dst,next_hp);
        let next_hp=if !info.cancelled{self.small_b_lethal(p.src,p.dst,next_hp)}else{next_hp};
        let next_hp=self.small_c_before_hp(p.dst,next_hp);
        let next_hp=self.equipment_talent_before_hp(p.dst,next_hp);
        let (hp_post,hpz)=if self.small_c_keep_negative(p.dst,next_hp){(next_hp,None)}else{self.try_set_hp_zero(p.dst,hp_pre,next_hp)};
        self.world.hp[d] = hp_post;
        self.relic_damage_hp_changed(p.dst);
        if !info.cancelled&&!p.skip{self.small_c_taken(p.dst,(hp_pre-hp_post).max(Fp::ZERO));self.equipment_talent_lifecycle_taken(p.dst,(hp_pre-hp_post).max(Fp::ZERO));self.equipment_next_damaged(p.dst,(hp_pre-hp_post).max(Fp::ZERO));}
        if !info.cancelled&&!p.skip&&to_hp>Fp::ZERO{self.aura_taken_damage(p.dst);}
        //  L240-247 records the actual HP delta after the floor.
        let hp_damage = if undeadable { hp_pre - hp_post } else { to_hp };
        // [STUB Entity.ApplyModifier ] The event records the
        // actual formula inputs, captured before ON_TAKE_DAMAGE changes
        // defense/resistance (e.g. enemy_cbshld_t). Later attributes are
        // for the next packet; HP settlement still uses the current state.
        let stages = DamageStages { attack_type:p.attack_type.map(|t|t.bits()),producer,damage_type: p.dtype.name(), atk, def: formula_attrs.def, res: formula_attrs.res,
            penetrate_ratio: pen, penetrate_fixed: fixed, formula, after_scale,
            shield_absorbed: shown_absorbed, hp_damage, hp_pre, hp_post };
        let src = p.src.map(|s| self.world.uref(s));
        let dst = self.world.uref(p.dst);
        self.emit(Kind::DamageSettle, src, Some(dst), || Payload::Damage(stages));
        self.stats_damage(p.src, p.dst, hp_pre - hp_post);
        if self.unit_rules_any() { self.unit_rule_damage_taken(p.dst, hp_pre - hp_post); }
        self.ability_group_after_damage(p.src,p.dst,p.dtype,(hp_pre-hp_post).max(Fp::ZERO),p.attack_type.is_some_and(|a|a.bits()&3!=0));
        if !info.cancelled&&!p.skip{self.aura_after_hit(p.src,p.dst,p.attack_type.is_some_and(|a|a.bits()&3!=0));}
        if !info.cancelled && !p.skip {self.target_element_after_damage(p.src,p.dst,p.dtype,to_hp,p.attack_type);}
        self.talent_probability_cost_on_damage(p.dst, to_hp);
        if !info.cancelled && !p.skip && after_scale>Fp::ZERO {self.passive_talent_damage_done(p.src,p.dst,p.dtype,p.attack_type.is_some_and(|a|a.bits()&3!=0),p.ignore_for_sp);self.passive_token_after_hit(p.src,p.dst,p.attack_type.is_some_and(|a|a.bits()&3!=0));}
        if !info.cancelled && !p.skip && after_scale>Fp::ZERO {if let Some(o)=p.src{self.small_a_after_damage(o,p.dst,p.attack_type.is_some_and(|a|a.bits()&3!=0));}}
        if !info.cancelled && !p.skip && after_scale>Fp::ZERO {self.misc_talent_hit(p.src,p.dst,p.attack_type.is_some_and(|a|a.bits()&3!=0),hp_pre,hp_damage);}
        if !info.cancelled&&!p.skip&&to_hp>Fp::ZERO {self.global_talent_after_damage(p.src,p.dst,p.attack_type.is_some_and(|a|a.bits()&3!=0));}
        if !info.cancelled&&!p.skip{self.small_c_after_damage(p.src,p.dst,p.dtype,to_hp,p.attack_type.is_some_and(|a|a.bits()&3!=0));}
        if !info.cancelled && !p.skip {self.support_attack_hit(p.src,p.dst,to_hp,p.attack_type.is_some_and(|a|a.bits()&3!=0));}
        self.healing_mode_after_damage(p.src, p.dst, to_hp);
        if !info.cancelled&&!p.skip {
            self.equipment_attack_taken(p.src,p.dst,p.attack_type.is_some_and(|a|a.bits()&3!=0));
            self.equipment_attack_damage_done(p.src,p.dst,p.dtype,to_hp);
            self.equipment_talent_damage_done(p.src,p.dst,p.attack_type.is_some_and(|a|a.bits()&3!=0),to_hp,p.dtype);
            self.equipment_attack_normal_hit(p.src,p.dst,p.attack_type.is_some_and(|a|a.bits()&1!=0),to_hp);
        }
        if !info.cancelled&&!p.skip {self.runtime_module_output(p.src,p.dst,p.attack_type.is_some_and(|a|a.bits()&3!=0),to_hp);}
        if !info.cancelled&&!p.skip {self.equipment_damage_done(p.src,p.dst,p.dtype,to_hp);}
        if !info.cancelled&&!p.skip {self.equipment_normal_hit(p.src,p.dst,p.attack_type.is_some_and(|a|a.bits()&3!=0));}
        if !info.cancelled&&!p.skip{self.equipment_mode_normal_hit(p.src,p.dst,p.attack_type.is_some_and(|a|a.bits()&1!=0));}
        if !info.cancelled&&!p.skip{self.equipment_trait_damage_done(p.src,p.dst,p.attack_type.is_some_and(|a|a.bits()&1!=0));}
        self.area_defense_after_damage(p.dst,to_hp);
        self.literal_crowd_after_damage(p.src,p.dst,p.dtype,to_hp);
        self.special_cc_after_damage(p.src,p.dst);
        if !info.cancelled&&p.src.is_some_and(|o|self.world.side[o as usize]!=self.world.side[p.dst as usize]){self.small_a_bubble_hit(p.dst,after_scale);}
        if !info.cancelled&&after_scale>Fp::ZERO&&p.attack_type.is_some_and(|a|a.bits()&3!=0)&&p.src.is_some_and(|o|self.world.side[o as usize]!=self.world.side[p.dst as usize]){self.small_a_target_attacked(p.dst);}
        self.ammo_after_damage(p.src, p.dst);
        self.passive_after_damage(p.src, p.dst, p.dtype);
        if !info.cancelled&&!p.skip {self.other_special_received_attack(p.src,p.dst,p.attack_type.is_some_and(|a|a.bits()&3!=0));self.other_special_normal_hit(p.src,p.dst,p.attack_type.is_some_and(|a|a.bits()&3!=0));}
        if !info.cancelled && !p.skip { self.active_wz_after_damage(p.src,p.dst,p.dtype,to_hp,p.attack_type); }
        self.lz_attacks_after_damage(p.src,p.dst,p.dtype,(hp_pre-hp_post).max(Fp::ZERO),p.attack_type);
        self.other_lz_reactive_damage(p.src,p.dst,p.dtype,p.attack_type);
        self.active_attack_after_damage(p.src,p.dst,p.dtype,to_hp);
        if !info.cancelled&&!p.skip{self.social_after_damage(p.src,p.dst,after_scale,p.attack_type.is_some_and(|a|a.bits()&3!=0));}
        self.active_field_after_damage(p.src,p.dst,(hp_pre-hp_post).max(Fp::ZERO));
        self.recovery_after_damage(p.dst,to_hp);
        self.active_lp_support_damage_done(p.src,p.dst,(hp_pre-hp_post).max(Fp::ZERO));
        self.active_tv_attack_damage_done(p.src,p.dst,p.dtype,(hp_pre-hp_post).max(Fp::ZERO));
        self.tv_tokens_after_damage(p.src,p.dst,p.dtype,(hp_pre-hp_post).max(Fp::ZERO),p.attack_type);
        if !info.cancelled && !p.skip {self.active_clause_after_damage(p.src,p.dst,p.dtype,to_hp,p.attack_type);}
        if !info.cancelled&&!p.skip{self.remaining_after_damage(p.src,p.dst,(hp_pre-hp_post).max(Fp::ZERO),p.attack_type.is_some_and(|a|a.bits()&3!=0));}
        if !info.cancelled&&!p.skip{self.small_b_hit(p.src,p.dst,p.dtype,p.attack_type.is_some_and(|a|a.bits()&3!=0),(hp_pre-hp_post).max(Fp::ZERO),hp_post<=Fp::ZERO);}
        if !info.cancelled&&!p.skip{self.equipment_token_host_after_damage(p.dst);}
        self.post_hp_zero(p.dst, hpz);
        if info.cancelled { return false; }
        if hp_post <= Fp::ZERO && !self.small_c_keep_negative(p.dst,hp_post) {
            let alive=self.world.alive[d];
            if !self.small_a_try_doll(p.dst){self.kill(p.dst, p.src);}
            *killed=alive && !self.world.alive[d] && !self.reborning(p.dst);
        }
        else if self.world.enemy[d].is_some() {
            self.talent_on_damaged(p.dst);
            self.comp_on_damaged(p.dst);
        }
        if !p.skip {
            info.value = after_scale;
            if modp { self.applied_modifier_delta(p.src,p.dst,info,crate::enemy_damage_event_hosts::ModifierTarget::Hp,hp_post-hp_pre); }
            if let Some(src) = p.src {
                if self.graph_ev_mask & crate::nodes::ev_bit(Ev::AfterOutputDamage) != 0 {
                    self.run_owner_event_mod(src, Ev::AfterOutputDamage, Some((Some(src), p.dst)), modp.then_some(info));
                }
            }
        }
        if !info.cancelled
            && p.dtype == crate::data::DamageType::Magical
            && to_hp > Fp::ZERO
            && self.world.alive[d]
        {
            self.multi_target_pedro_after_damage(p.dst);
        }
        self.node_refusal_epoch == refusal_epoch
    }

    pub(crate) fn kill(&mut self, uid: Uid, by: Option<Uid>) {
        // A lethal hit can trigger another lethal elemental packet before its tail.
        if !self.world.alive[uid as usize] { return; }
        if self.reborning(uid) { return; }
        if self.dynamic_lethal_save(uid){return;}
        if self.relic_remaining_revive(uid){return;}
        if self.equipment_revive_once(uid){return;}
        let u = uid as usize;
        // C7 RebornTalent (Unit.OnHpZero -> CheckReborn): fake death.
        if self.enemy_host(uid) && self.comp_try_fake_death(uid, by) {
            return;
        }
        self.finish_unit(uid, by, "hp_zero");
    }

    /// C19 (`2`) Entity.Suicide(noSource, skipReborn)
    /// (rule-spec spec): an alive unit's hp is set to 0 with force
    /// (SetHpInternal ignores an ON_BEFORE_TRY_SET_HP_ZERO
    /// cancel when forced) -> OnHpZero(noSource, skipReborn): the reborn
    /// check unless `skip_reborn`, then FinishMe(noSource ?
    /// HP_ZERO_WITH_NO_SOURCE: HP_ZERO). No killer 假设：.
    pub(crate) fn suicide(&mut self, uid: Uid, no_source: bool, skip_reborn: bool) {
        self.suicide_from(uid,no_source,skip_reborn,None);
    }

    pub(crate) fn suicide_from(&mut self, uid: Uid, no_source: bool, skip_reborn: bool, source:Option<Uid>) {
        let u = uid as usize;
        if !self.world.alive[u] {
            return;
        }
        self.world.hp[u] = Fp::ZERO;
        if !skip_reborn&&self.dynamic_lethal_save(uid){return;}
        if !skip_reborn&&self.relic_remaining_revive(uid){return;}
        if !skip_reborn&&self.equipment_revive_once(uid){return;}
        let killer=if no_source {None}else{source};
        if !skip_reborn && self.enemy_host(uid) && self.comp_try_fake_death(uid, killer) {
            return;
        }
        let code = if no_source { crate::world::finish::HP_ZERO_WITH_NO_SOURCE } else { crate::world::finish::HP_ZERO };
        self.finish_unit_code(uid, killer, "instant_kill", code);
    }

    /// The death itself (event, callbacks, removal) with its reason; C13
    /// `fall_down` (HoleTile) comes here without the reborn check.
    pub(crate) fn finish_unit(&mut self, uid: Uid, by: Option<Uid>, reason: &'static str) {
        // C19 Entity.FinishMe -> set_finishReason (Entity.OnHpZero
        // : HP_ZERO, or HP_ZERO_WITH_NO_SOURCE for a sourceless
        // packet).
        use crate::world::finish;
        let code = match reason {
            "withdraw" => finish::WITHDRAW,
            "fall_down" => finish::FALLDOWN,
            _ if by.is_none() => finish::HP_ZERO_WITH_NO_SOURCE,
            _ => finish::HP_ZERO,
        };
        self.finish_unit_code(uid, by, reason, code);
    }

    /// `finish_unit` with the finishReason code given.
    pub(crate) fn finish_unit_code(&mut self, uid: Uid, by: Option<Uid>, reason: &'static str, code: u8) {
        // [STUB Entity.FinishMe] Death-triggered summon bursts may hit the
        // dying unit before its callbacks finish. Finalize and count it once.
        if !self.finishing_units.insert(uid){return;}
        let was_alive=self.world.alive[uid as usize];
        self.finish_unit_code_inner(uid,by,reason,code);
        if was_alive&&!self.world.alive[uid as usize]{
            if let Err(why)=self.native_destroy_finished_entity(uid,code){self.bobject_lifecycle_error(why);}
        }
        self.finishing_units.remove(&uid);
        self.attack_payload_carry_tick();
        self.refresh_relic_dynamic_abilities();
    }
    fn finish_unit_code_inner(&mut self, uid: Uid, by: Option<Uid>, reason: &'static str, code: u8) {
        if crate::world::finish::is_death(code) { self.attack_payload_before_dead(uid,by); }
        self.support_depart(uid);
        self.target_element_departure(uid);
        self.target_tokens_departure(uid);
        self.active_lp_support_unit_finish(uid);
        let u = uid as usize;
        if !self.world.alive[u]{return;}
        // [STUB Buff.OnOwnerDying ] Real death is committed after
        // the reborn check. Notify live buffs before finishing/clearing them;
        // finish_unit_code's actual UID guard prevents recursive dispatch.
        if crate::world::finish::is_death(code) {
            self.run_owner_event(uid,crate::nodes::Ev::OwnerDying,None);
        }
        if crate::world::finish::is_death(code) && self.world.enemy[u].is_some() && by.is_some_and(|o|self.world.side[o as usize]!=self.world.side[u]){self.support_killed(by);}
        self.dynamic_finish(uid,by,code);
        self.aura_death(uid,crate::world::finish::is_death(code));
        if crate::world::finish::is_death(code){self.equipment_attack_enemy_death(uid);}
        self.active_lp_support_unit_finish(uid);
        if crate::world::finish::is_death(code) {self.tv_tokens_enemy_death(uid);self.passive_talent_kill(uid,by);}
        if crate::world::finish::is_death(code){self.equipment_talent_killed(uid,by);}
        self.trait_combat_unit_finish(uid);
        self.hunter_unit_finish(uid);
        self.active_field_unit_finish(uid);
        if crate::world::finish::is_death(code){self.small_a_killed(uid);}
        self.global_talent_unit_finish(uid,by,code);
        self.small_c_unit_finish(uid,by,code);
        self.passive_token_owner_finish(uid,code);
        self.small_b_depart(uid,code);
        self.passive_cleanup(uid);
        self.passive_talent_depart(uid);
        self.cond_on_finish(uid);
        self.equipment_talent_finish(uid);
        self.equipment_token_host_finish(uid,by,code);
        self.equipment_mode_depart(uid);
        if crate::world::finish::is_death(code){self.active_clause_on_death(uid);}
        if crate::world::finish::is_death(code) {self.other_lz_tokens_death(uid);self.lz_attacks_killed(by,uid);}
        self.other_lz_tokens_unit_finish(uid);
        self.clear_healing_shield(uid);
        self.world.alive[u] = false;
        self.bounce_clear(uid);
        self.small_a_depart(uid,code);
        self.global_talent_depart(uid);
        self.world.finish_reason[u] = code;
        let r = self.world.uref(uid);
        let killer = by.map(|b| self.world.uref(b));
        self.emit(Kind::Death, Some(r), killer, || Payload::Death { reason });
        self.stats_finish(uid, by, code);
        self.device_finish(uid, code);
        // Entity.OnFinish sends the killer's event before the
        // dying unit's OnOwnerFinish and buff clearing. Reborn has already
        // returned from kill, and non-death reasons never notify a killer.
        if crate::world::finish::is_death(code) {
            if let Some(k) = by {
                self.target_killed_event(k, uid);
            }
        }
        {
            // C19: Buff.OnOwnerFinish per buff (events 3 / 4, owner_finish_events).
            self.owner_finish_events_with_source(uid, code,by);
        }
        self.environments.entities.finish(uid);
        if let Err(why)=self.faction_buffs_finish(uid){self.refuse(crate::backend::Mech::Component,why);return;}
        self.tile_leave_unit(uid);
        self.forget_tile_root(uid);
        self.clear_buffs_on_death(uid);
        self.equipment_attack_finish(uid);
        // A linked enemy is a passive skill entity, not a wave member.
        if self.world.unit_meta[u].predefined && self.world.unit_meta[u].token_host.is_some()
            && !self.world.unit_meta[u].actual_character && self.world.enemy[u].is_some(){
            self.comp_on_death(uid);self.env_unit_finished(uid);return;
        }
        if self.world.unit_meta[u].predefined && self.world.op[u].is_some() {
            if let Err(e)=self.release_predefined_tile_options(uid){self.refuse(crate::backend::Mech::SpecialTiles,e);}
            self.comp_on_death(uid);
            self.env_unit_finished(uid);
            // A level TokenCard uses this native Token lifecycle as well.
            self.card_recycle(uid);
            let blocked: Vec<Uid> = self.live_enemies.iter().copied().filter(|&e| self.world.blocked_by[e as usize] == Some(uid)).collect();
            for e in blocked { self.release_block_by_blocker(e); }
            self.live_ops.retain(|&x| x != uid);
            let c = self.world.op[u].as_ref().unwrap().tile;
            let idx = (c.row * self.level.width + c.col) as usize;
            if self.op_at_cell[idx] == Some(uid) { self.op_at_cell[idx] = None; }
            // Actual DestroyEntity runs after this OnFinish tail.
            return;
        }
        match self.enemy_host(uid) {
            false if self.world.op[u].is_none() => {
                self.comp_on_death(uid);
                self.env_unit_finished(uid);
            }
            true => {
                self.talent_on_own_death(uid);
                // [STUB BslimeTalent_1] Withdrawal/leak/despawn is not death.
                self.release_block(uid);
                self.live_enemies.retain(|&x| x != uid);
                self.wave_enemy_gone(uid);
                if !self.world.enemy_marked_killed[u] { self.killed += 1; }
                self.comp_on_death(uid);
                self.env_unit_finished(uid);
                self.talent_on_enemy_death(uid);

                self.target_tokens_enemy_died(uid,by);
                self.active_brand_death(uid);
                if let Some(k) = by {
                    if self.character_host(k) {
                        self.trait_on_kill(k);
                        self.cond_on_kill(k);
                        self.area_mode_on_kill(k, uid);
                        self.crowd_summons_on_kill(k, uid);
                    }
                }
                self.active_lp_core_on_kill(by);
                self.cooperation_kill(by);
                self.hunter_kill(by);

                self.talent_probability_cost_on_kill(by, uid);
                self.small_b_kill(by,uid);
                self.ak_move_kill(by,uid);self.social_killed(by,uid);self.ak_tokens_on_kill(by,uid);
            }
            false => {
                // C11-O: the owner's prefab talent aura buffs end with it.
                self.comp_on_death(uid);
                self.env_unit_finished(uid);
                // Release every enemy this operator blocked (ascending uid).
                let blocked: Vec<Uid> = self.live_enemies.iter().copied().filter(|&e| self.world.blocked_by[e as usize] == Some(uid)).collect();
                for e in blocked {
                    self.release_block_by_blocker(e);
                }
                self.live_ops.retain(|&x| x != uid);
                if let Some(op) = self.world.op[u].as_ref() {
                    let c = op.tile;
                    let idx = (c.row * self.level.width + c.col) as usize;
                    if self.op_at_cell[idx] == Some(uid) {
                        self.op_at_cell[idx] = None;
                        self.game_mode_tile_vacated(idx);
                    }
                }
                self.game_mode_character_finished(uid, code);
                {
                    self.card_recycle(uid);
                }
            }
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;

    #[test]
    fn physical_floor_is_five_percent() {
        let d = calculate_damage_internal(Fp::from_int(100), DamageType::Physical, Fp::from_int(1000), Fp::ZERO, Fp::ZERO, Fp::ZERO);
        assert_eq!(d, Fp::from_int(100).mul(Fp::from_f32(0.05)));
    }

    #[test]
    fn physical_penetration_applies_fixed_then_ratio() {
        // def 300, fixed 100 -> 200, ratio 0.5 -> 100; 500 - 100 = 400
        let half = Fp::from_ratio(1, 2);
        let d = calculate_damage_internal(Fp::from_int(500), DamageType::Physical, Fp::from_int(300), Fp::ZERO, half, Fp::from_int(100));
        assert_eq!(d, Fp::from_int(400));
    }

    #[test]
    fn magical_uses_percent_scale() {
        // atk 357, res 20 -> 357 * 80 * 0.01f
        let d = calculate_damage_internal(Fp::from_int(357), DamageType::Magical, Fp::ZERO, Fp::from_int(20), Fp::ZERO, Fp::ZERO);
        assert_eq!(d, Fp::from_int(357).mul(Fp::from_int(80)).mul(Fp::from_f32(0.01)));
        assert!((d.to_f64() - 285.6).abs() < 1e-3);
    }

    #[test]
    fn true_damage_ignores_defence() {
        let d = calculate_damage_internal(Fp::from_int(10), DamageType::True, Fp::from_int(999), Fp::from_int(99), Fp::ZERO, Fp::ZERO);
        assert_eq!(d, Fp::from_int(10));
    }
}

#[cfg(all(test, feature = "repo-tests"))]
#[path="../../../ak_game/tests/support/text_damage_producer.rs"]
mod producer_tests;
