//! [STUB ModifierScaleUp/EpDamageScale/DamageViaEs] Literal relic packet
//! effects, using ordinary damage/heal/element settlement and battle RNG.
use crate::{
    battle::Battle,
    buff::BuffUid,
    data::DamageType,
    event::{Side, Sink},
    fp::Fp,
    nodes::{Ev, Op},
    relic::Bb,
    systems::nodes::{Ctx, ModInfo},
    world::Uid,
};

impl<S: Sink> Battle<S> {
    fn relic_damage_buffs(&self, owner: Uid) -> Vec<(BuffUid, String, Bb)> {
        self.buffs
            .by_owner
            .get(owner as usize)
            .into_iter()
            .flatten()
            .filter_map(|&b| {
                let i = self.buffs.insts[b as usize];
                if i.finished || !i.enabled {
                    return None;
                }
                self.buffs.specs[i.spec as usize]
                    .graph
                    .as_ref()?
                    .events
                    .iter()
                    .flat_map(|(_, ops)| ops)
                    .find_map(|op| match op {
                        Op::RelicEvent { key, bb, .. }
                            if crate::relic_buff_damage::supports(key) =>
                        {
                            Some((b, key.clone(), bb.clone()))
                        }
                        _ => None,
                    })
            })
            .collect()
    }
    /// Recovery/regen packets skip ordinary modifier callbacks, but the text
    /// explicitly includes life recovery as well as healing.
    pub(crate) fn relic_recovery_scale(&self, owner: Uid) -> Fp {
        self.relic_damage_buffs(owner)
            .iter()
            .filter(|(_, key, _)| key == "heal_scale")
            .fold(Fp::ONE, |s, (_, _, bb)| {
                s.mul(Fp::from_data(
                    bb.num("heal_scale").expect("compiled heal_scale"),
                ))
            })
    }
    /// [STUB IsElementDamage] EP accumulation has its own packet identity;
    /// EP cleansing never grants SP or receives damage amplification.
    pub(crate) fn relic_element_modifier(
        &mut self,
        src: Option<Uid>,
        dst: Uid,
        amount: Fp,
        shared: u32,
        applied: bool,
    ) -> Fp {
        if amount <= Fp::ZERO {
            return amount;
        }
        let info = ModInfo {
            damage: false,
            heal: false,
            dtype: DamageType::Elemental,
            attack_type: None,
            value: amount,
            cancelled: false,
            shared,
            ignore_for_sp: false,
        };
        if applied {
            self.modifier_event(Ev::AppliedModifier, src, dst, info);
            amount
        } else {
            self.applying_modifier_event(src, dst, info, shared).value
        }
    }
    pub(crate) fn run_relic_damage(
        &mut self,
        b: BuffUid,
        key: &str,
        bb: &Bb,
        ev: Ev,
        cx: &Ctx,
    ) -> bool {
        let owner = self.buffs.insts[b as usize].owner;
        let n = |k: &str| Fp::from_data(bb.num(k).expect("validated relic damage blackboard"));
        let p = cx.modk;
        if let Some(result) = self.run_relic_damage_packets(b, key, bb, ev, cx) {
            return result;
        }
        match key {
            "heal_scale"
                if ev == Ev::ApplyingModifier && p.is_some_and(|p| p.heal && !p.cancelled) =>
            {
                if let Some(v) = self.packet_value.as_mut() {
                    *v = v.mul(n("heal_scale"));
                }
            }
            "first_deploy_char_element_damage_resistance" if ev == Ev::BuffStart => {
                let c = self
                    .relic_buff_event_runtime
                    .counters
                    .entry(key.into())
                    .or_default();
                *c += 1;
                if *c > 1 {
                    self.remove_buff(b, "not_first_deploy");
                }
            }
            "element_resistance" | "first_deploy_char_element_damage_resistance"
                if ev == Ev::ApplyingModifier
                    && p.is_some_and(|p| p.dtype == DamageType::Elemental && !p.cancelled) =>
            {
                if let Some(v) = self.packet_value.as_mut() {
                    *v = v.mul(Fp::ONE - n("ep_damage_resistance"));
                }
            }
            "damage_scale[ep]"
                if ev == Ev::ApplyingModifier
                    && p.is_some_and(|p| p.dtype == DamageType::Elemental && !p.cancelled) =>
            {
                if let Some(v) = self.packet_value.as_mut() {
                    *v = v.mul(n("ep_damage_scale"));
                }
            }
            "modify_sp[take_ep_damage]"
                if ev == Ev::AppliedModifier
                    && p.is_some_and(|p| {
                        p.dtype == DamageType::Elemental
                            && !p.damage
                            && p.value > Fp::ZERO
                            && !p.cancelled
                    }) =>
            {
                self.node_modify_sp(owner, n("sp"), false);
            }
            "rogue_3_chargeSP[GetHealed]"
                if ev == Ev::AppliedModifier && p.is_some_and(|p| p.heal && !p.cancelled) =>
            {
                // Native x-5 is the owner plus its four adjacent tiles. The
                // 0.5s child buff prevents repeated grants during that window.
                let origin = crate::world::World::cell_of(self.world.pos[owner as usize]);
                let targets = self.live_ops.clone();
                for t in targets {
                    let c = crate::world::World::cell_of(self.world.pos[t as usize]);
                    if (c.row - origin.row).abs() + (c.col - origin.col).abs() > 1 {
                        continue;
                    }
                    let marker = "relic_healed_sp_window";
                    if self.buffs.by_owner[t as usize].iter().any(|&id| {
                        let i = self.buffs.insts[id as usize];
                        !i.finished && i.enabled && self.buffs.spec_of(id).key == marker
                    }) {
                        continue;
                    }
                    let spec = self.buffs.register(crate::buff::BuffSpec::simple(
                        marker,
                        crate::buff::SourceKind::Relic,
                        Some(Fp::from_data(0.5)),
                        vec![],
                    ));
                    self.add_buff(spec, t, Some(owner));
                    self.node_modify_sp(t, n("sp"), false);
                }
            }
            _ => {}
        }
        true
    }
    /// [STUB HEAL_CAN_GENERAL_SHIELD/OnEsOverZero] Overheal is a transient
    /// amount, not a persistent damage-absorbing barrier. Text says surrounding
    /// enemies take precisely this overflow, after their magic resistance.
    pub(crate) fn relic_overheal(&mut self, owner: Uid, overflow: Fp) {
        if overflow <= Fp::ZERO {
            return;
        }
        let buffs = self.relic_damage_buffs(owner);
        let Some(cap) = buffs
            .iter()
            .filter(|(_, k, _)| k == "rogue_1_enable_es_modifier_flag")
            .map(|(_, _, bb)| {
                self.world.stats[owner as usize]
                    .max_hp
                    .mul(Fp::from_data(bb.num("max_es_ratio").unwrap()))
            })
            .max()
        else {
            return;
        };
        let amount = overflow.min(cap);
        for (producer, key, bb) in buffs {
            if key != "rogue_1_damage_via_es" {
                continue;
            }
            // range x-4: the 3x3 tiles surrounding the healed unit.
            let center = crate::world::World::cell_of(self.world.pos[owner as usize]);
            let targets = self.live_hostiles();
            for t in targets {
                let cell = crate::world::World::cell_of(self.world.pos[t as usize]);
                if self.world.alive[t as usize]
                    && self.world.side[t as usize] == Side::Enemy
                    && (cell.row - center.row).abs() <= 1
                    && (cell.col - center.col).abs() <= 1
                {
                    self.node_damage_with_producer(crate::systems::damage::NodePacket {
                        src: None,
                        at: t,
                        dst: t,
                        atk: amount.mul(Fp::from_data(bb.num("atk_scale").unwrap())),
                        dtype: DamageType::Magical,
                        attack_type: Some(crate::damage_context::SourceAttackType::SPLASH),
                        calc: false,
                        skip: false,
                        unhurtable: true,
                        ignore_for_sp: false,
                    },0,Some(producer));
                }
            }
        }
    }
}

impl<S: Sink> Battle<S> {
    fn relic_packet_scale(&mut self, scale: Fp) {
        if let Some(value) = self.packet_value.as_mut() {
            *value = value.mul(scale);
        }
    }
    fn relic_damage_tag(&self, target: Uid, bb: &Bb) -> bool {
        self.world.enemy[target as usize].is_some_and(|e| {
            bb.text("tag").is_some_and(|tag| {
                self.level.enemies[e.template as usize]
                    .filter_tags
                    .iter()
                    .any(|x| x == tag)
            })
        })
    }
    /// [STUB AssignProfessionCntToBlackboard] Count live deployed characters;
    /// tokens and dead/recalled entities do not contribute.
    fn relic_damage_profession_count(&self, profession: &str) -> i64 {
        self.live_ops
            .iter()
            .filter(|&&t| {
                self.world.alive[t as usize]
                    && self.world.unit_meta[t as usize].actual_character
                    && self.world.op[t as usize].as_ref().is_some_and(|o| {
                        self.ops[o.template as usize]
                            .profession
                            .eq_ignore_ascii_case(profession)
                    })
            })
            .count() as i64
    }
    pub(crate) fn relic_damage_avoided(&mut self, owner: Uid) {
        for (b, key, _) in self.relic_damage_buffs(owner) {
            if key == "rogue_5_next_atk_up[evade_or_block]" {
                if let Some(s) = self.relic_buff_event_runtime.states.get_mut(&b) {
                    s.done = true;
                }
            }
        }
    }
    /// [STUB FilterByShieldValue] Shared barriers, including the earlier relic
    /// family, are read at the current packet. Exhausted/disabled buffs do not
    /// leave a cached shield-presence flag.
    fn relic_damage_shield(&self, owner: Uid) -> Fp {
        let ordinary=self.healing_shield_amount(owner).unwrap_or(Fp::ZERO)+self.lifecycle_shield_amount(owner);
        self.relic_buff_event_runtime
            .states
            .iter()
            .filter(|(&b, _)| {
                let i = self.buffs.insts[b as usize];
                i.owner == owner && !i.finished && i.enabled
            })
            .fold(ordinary, |v, (_, s)| v + s.shield)
    }
    /// [STUB rogue_6_shield_hp_ratio] The text says below 10%, once, with a
    /// barrier equal to current maximum HP. Check at the ordinary HP write,
    /// rather than waiting for a made-up periodic/render clock.
    pub(crate) fn relic_damage_hp_changed(&mut self, owner: Uid) {
        if !self.world.alive[owner as usize] {
            return;
        }
        for (b, key, bb) in self.relic_damage_buffs(owner) {
            if key == "rogue_6_shield_hp_ratio"
                && self.world.hp[owner as usize]
                    < self.world.stats[owner as usize]
                        .max_hp
                        .mul(Fp::from_data(bb.num("hp_ratio").unwrap()))
            {
                if let Some(s) = self.relic_buff_event_runtime.states.get_mut(&b) {
                    if !s.done {
                        s.done = true;
                        s.shield = self.world.stats[owner as usize].max_hp;
                    }
                }
            }
        }
    }
    /// [STUB rogue_3_dmgPenetrate[filter_tag]] Packet-local penetration is
    /// supplied before the ordinary DEF/RES formula, so it cannot leak to the
    /// next target or require coupling the two attribute systems.
    pub(crate) fn relic_damage_penetration(
        &self,
        source: Option<Uid>,
        target: Uid,
        ty: DamageType,
        attack: bool,
    ) -> Fp {
        if !attack || !matches!(ty, DamageType::Physical | DamageType::Magical) {
            return Fp::ZERO;
        }
        let Some(owner) = source else {
            return Fp::ZERO;
        };
        self.relic_damage_buffs(owner)
            .iter()
            .filter(|(_, key, bb)| {
                key == "rogue_3_dmgPenetrate[filter_tag]" && self.relic_damage_tag(target, bb)
            })
            .fold(Fp::ZERO, |sum, (_, _, bb)| {
                sum + Fp::from_data(
                    bb.num(if ty == DamageType::Physical {
                        "def_penetrate"
                    } else {
                        "magic_resist_penetrate"
                    })
                    .unwrap(),
                )
            })
    }
    fn relic_extra_packet(&mut self, target: Uid, amount: Fp, ty: DamageType,producer:u32) {
        // Extra damage uses the ordinary target modifier/defense pipeline.
        // An absent source avoids recursively generating its own source effect.
        self.node_damage_with_producer(crate::systems::damage::NodePacket {
            src: None,
            at: target,
            dst: target,
            atk: amount,
            dtype: ty,
            attack_type: Some(crate::damage_context::SourceAttackType::ADDITION),
            calc: false,
            skip: false,
            unhurtable: true,
            ignore_for_sp: false,
        },0,Some(producer));
    }
    fn relic_damage_has_buff(&self, target: Uid, key: &str, source: Option<Uid>) -> bool {
        self.buffs
            .by_owner
            .get(target as usize)
            .into_iter()
            .flatten()
            .any(|&b| {
                let i = self.buffs.insts[b as usize];
                !i.finished
                    && i.enabled
                    && (source.is_none() || i.source == source)
                    && self.buffs.spec_of(b).key.ends_with(key)
            })
    }
    fn run_relic_damage_packets(
        &mut self,
        b: BuffUid,
        key: &str,
        bb: &Bb,
        ev: Ev,
        cx: &Ctx,
    ) -> Option<bool> {
        let owner = self.buffs.insts[b as usize].owner;
        let n = |k: &str| Fp::from_data(bb.num(k).expect("compiled relic packet value"));
        let p = cx.modk;
        let damage = p.is_some_and(|p| p.damage && !p.cancelled && p.value > Fp::ZERO);
        let attack = damage && p.is_some_and(|p| p.attack_type.is_some_and(|a| a.bits() & 3 != 0));
        let target = cx.modifier.map(|(_, t)| t);
        match key {
            "damage_block_once" | "rogue_2_damage_block[stack]" => {
                if ev == Ev::TakeDamage && damage {
                    self.packet_value = Some(Fp::ZERO);
                    self.relic_damage_avoided(owner);
                    if key == "damage_block_once" {
                        self.remove_buff(b, "relic_block_once");
                    } else {
                        self.dec_stack_or_finish(b, 1, "relic_block_layer");
                    }
                }
            }
            "damage_resistance_by_source_in_attack_range" => {
                if ev == Ev::TakeDamage
                    && damage
                    && p.is_some_and(|p| {
                        matches!(p.dtype, DamageType::Physical | DamageType::Magical)
                    })
                {
                    if let Some(source) = cx
                        .modifier
                        .and_then(|m| m.0)
                        .filter(|&s| self.world.alive[s as usize])
                    {
                        if !self.multi_target_in_range(owner, source) {
                            self.relic_packet_scale(Fp::ONE - n("damage_resistance"));
                        }
                    }
                }
            }
            "rogue_1_damage_scale_by_distance"
            | "rogue_5_enemy_damage_scale_by_distance"
            | "rogue_6_damage_scale_by_distance" => {
                if ev == Ev::TakeDamage && damage {
                    if let Some(source) = cx
                        .modifier
                        .and_then(|m| m.0)
                        .filter(|&s| self.world.side[s as usize] == Side::Ally)
                    {
                        let a = self.world.pos[source as usize];
                        let z = self.world.pos[owner as usize];
                        let d = ((a.0 - z.0).mul(a.0 - z.0) + (a.1 - z.1).mul(a.1 - z.1)).sqrt();
                        // The description leaves interpolation unspecified:
                        // linear between the authored min_dist and max_dist.
                        let t = (d - n("min_dist"))
                            .div(n("max_dist") - n("min_dist"))
                            .clamp(Fp::ZERO, Fp::ONE);
                        let t = if key == "rogue_1_damage_scale_by_distance" {
                            t
                        } else {
                            Fp::ONE - t
                        };
                        self.relic_packet_scale(Fp::ONE + n("damage_scale").mul(t));
                    }
                }
            }
            "damage_via_cur_hp_ratio[magic]" => {
                if ev == Ev::OutputDamage && attack {
                    if let Some(t) = target.filter(|&t| self.world.side[t as usize] == Side::Enemy)
                    {
                        let amount = self.world.hp[t as usize].mul(n("hp_ratio"));
                        self.relic_extra_packet(t,amount,DamageType::Magical,b);
                    }
                }
            }
            "enemy_first_damage_down" => {
                if ev == Ev::OutputDamage && damage {
                    self.relic_packet_scale(Fp::ONE - n("damage_resistance"));
                    self.remove_buff(b, "relic_first_output");
                }
            }
            "enemy_shchmr_reborn_damage" => {
                if ev == Ev::OutputDamage
                    && damage
                    && self.relic_damage_has_buff(owner, "enemy_shchmr_reborn", None)
                {
                    self.relic_packet_scale(n("damage_scale"));
                }
            }
            "extra_damage_to_low_hp[pure]" => {
                if ev == Ev::AfterOutputDamage && attack {
                    if let Some(t) = target.filter(|&t| {
                        self.world.alive[t as usize]
                            && self.world.enemy[t as usize].is_some_and(|e| {
                                self.level.enemies[e.template as usize].level_type != 2
                            })
                    }) {
                        let hp = self.world.hp[t as usize];
                        let max = self.world.stats[t as usize].max_hp;
                        if hp < max.mul(n("hp_ratio")) {
                            self.suicide(t, true, true);
                        }
                    }
                }
            }
            "extra_magic_damage[filter_tag]" => {
                if ev == Ev::AfterOutputDamage && damage {
                    if let Some(t) = target
                        .filter(|&t| self.world.alive[t as usize] && self.relic_damage_tag(t, bb))
                    {
                        self.relic_extra_packet(
                            t,
                            self.world.stats[owner as usize].atk.mul(n("atk_scale")),
                            DamageType::Magical,
                            b,
                        );
                    }
                }
            }
            "rogue_3_relic_book_5" => {
                if ev == Ev::TakeDamage
                    && damage
                    && p.is_some_and(|p| p.dtype == DamageType::Physical)
                {
                    let reduction = n("damage_resistance_factor")
                        .mul(Fp::from_int(self.relic_damage_profession_count("TANK")))
                        .min(n("max_value"));
                    self.relic_packet_scale(Fp::ONE - reduction);
                }
            }
            "rogue_3_relic_book_7" => {
                if ev == Ev::TakeDamage
                    && damage
                    && p.is_some_and(|p| p.dtype == DamageType::Magical)
                {
                    let scale = (n("damage_scale_base")
                        + n("damage_scale_factor")
                            .mul(Fp::from_int(self.relic_damage_profession_count("CASTER"))))
                    .min(n("max_value"));
                    self.relic_packet_scale(scale);
                }
            }
            "rogue_3_DamageScale[ViaTargetHPRatio]" => {
                if ev == Ev::OutputDamage && attack {
                    if let Some(t) = target {
                        let ratio =
                            self.world.hp[t as usize].div(self.world.stats[t as usize].max_hp);
                        let progress = (ratio - n("min_hp_ratio"))
                            .div(n("max_hp_ratio") - n("min_hp_ratio"))
                            .clamp(Fp::ZERO, Fp::ONE);
                        let bonus = n("min_add_on_scale")
                            + (n("max_add_on_scale") - n("min_add_on_scale")).mul(progress);
                        self.relic_packet_scale(Fp::ONE + bonus);
                    }
                }
            }
            "rogue_3_dmgPenetrate[filter_tag]" => {
                if ev == Ev::AfterOutputDamage && attack {
                    if let Some(t) = target
                        .filter(|&t| self.world.alive[t as usize] && self.relic_damage_tag(t, bb))
                    {
                        // buff_table sluggish: MoveSpeed FinalScaler=-0.8, EXTEND
                        // the 0.5s window on each hit; it is not an additive slow.
                        let mut spec = crate::buff::BuffSpec::simple(
                            "sluggish",
                            crate::buff::SourceKind::Relic,
                            Some(n("sluggish")),
                            vec![(
                                crate::attributes::Attr::MoveSpeed,
                                crate::attributes::FormulaItem::FinalScaler,
                                Fp::from_data(-0.8),
                            )],
                        );
                        spec.override_type = crate::buff::OverrideType::Extend;
                        let spec = self.buffs.register(spec);
                        if let Some(child) = self.add_buff(spec, t, Some(owner)) {
                            self.relic_buff_event_runtime
                                .states
                                .get_mut(&b)
                                .unwrap()
                                .children
                                .push(child);
                        }
                    }
                }
            }
            "rogue_4_extra_aoe_damage[hand]" => {
                if ev == Ev::AfterOutputDamage && attack && self.roll(n("prob")) {
                    if let Some(t) = target {
                        let center = self.world.pos[t as usize];
                        let radius = n("range_radius");
                        let amount = self.world.stats[owner as usize].atk.mul(n("atk_scale"));
                        for e in self.live_hostiles() {
                            if !self.world.alive[e as usize]
                                || self.world.side[e as usize] != Side::Enemy
                            {
                                continue;
                            }
                            let pos = self.world.pos[e as usize];
                            let dx = pos.0 - center.0;
                            let dy = pos.1 - center.1;
                            if dx.mul(dx) + dy.mul(dy) <= radius.mul(radius) {
                                self.relic_extra_packet(e,amount,DamageType::Physical,b);
                            }
                        }
                    }
                }
            }
            "rogue_5_next_atk_up[evade_or_block]" => {
                if ev == Ev::EvadeDamage {
                    self.relic_damage_avoided(owner);
                }
                if ev == Ev::OutputDamage && attack && self.relic_buff_event_runtime.states[&b].done
                {
                    // Text does not specify multi-packet attack consumption:
                    // consume on its first ordinary damage packet.
                    self.relic_buff_event_runtime
                        .states
                        .get_mut(&b)
                        .unwrap()
                        .done = false;
                    self.relic_packet_scale(n("damage_scale"));
                }
            }
            "rogue_6_char_first_damage" => {
                if ev == Ev::OutputDamage && damage {
                    if let Some(t) = target.filter(|&t| self.world.side[t as usize] == Side::Enemy)
                    {
                        let mark = "rogue_6_char_first_damage[mark]";
                        if !self.relic_damage_has_buff(t, mark, Some(owner)) {
                            self.relic_packet_scale(n("damage_scale"));
                            let mut spec = crate::buff::BuffSpec::simple(
                                mark,
                                crate::buff::SourceKind::Relic,
                                None,
                                vec![],
                            );
                            spec.override_key.clear();
                            let spec = self.buffs.register(spec);
                            self.add_buff(spec, t, Some(owner));
                        }
                    }
                }
            }
            "rogue_6_char_shield_damage_scale" => {
                if ev == Ev::OutputDamage && damage && self.relic_damage_shield(owner) > Fp::ZERO {
                    self.relic_packet_scale(n("damage_scale"));
                }
            }
            "rogue_6_enemy_blocked_damage_scale" => {
                if ev == Ev::OutputDamage
                    && damage
                    && self.world.blocked_by[owner as usize].is_some()
                {
                    self.relic_packet_scale(Fp::ONE - n("damage_resistance"));
                }
            }
            "rogue_6_shield_hp_ratio" => {
                if ev == Ev::BuffStart {
                    self.relic_damage_hp_changed(owner);
                }
                if ev == Ev::BeforeTrySetHpZero
                    && !self.relic_buff_event_runtime.states[&b].done
                    && self.world.abnormal[owner as usize] & crate::buff::ABN_UNDEADABLE == 0
                {
                    if let Some(h) = self.hpz.as_mut() {
                        if !h.cancelled {
                            h.cancelled = true;
                        }
                    }
                }
                if ev == Ev::TakeDamage && damage {
                    let s = self.relic_buff_event_runtime.states.get_mut(&b).unwrap();
                    let amount = self.packet_value.unwrap_or(Fp::ZERO);
                    let absorbed = amount.min(s.shield).max(Fp::ZERO);
                    s.shield -= absorbed;
                    self.packet_value = Some(amount - absorbed);
                    if absorbed > Fp::ZERO {
                        self.relic_damage_avoided(owner);
                    }
                }
            }
            _ => return None,
        }
        Some(true)
    }
}
