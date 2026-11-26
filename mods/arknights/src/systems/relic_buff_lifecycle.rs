//! [STUB Buff.OnSkillStart/OnSkillFinish] Literal text and blackboard values.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, BuffUid, SourceKind},
    data::DamageType,
    event::{Side, Sink},
    fp::Fp,
    nodes::Ev,
    relic::Bb,
    world::{Uid, World},
};
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct State {
    count: i64,
    done: bool,
    shield: Fp,
    until: Fp,
    children: Vec<BuffUid>,
    weak_until: Fp,
}
#[derive(Default)]
pub(crate) struct Runtime {
    trigger_sequence: u64,
    states: BTreeMap<BuffUid, State>,
    next_cost: BTreeMap<usize, i64>,
    recovered: BTreeMap<BuffUid, Vec<(BuffUid, Bb)>>,
    mass_loss: BTreeMap<Uid, bool>,
    hosts: BTreeMap<Uid, (BuffUid, std::collections::BTreeSet<BuffUid>)>,
    ep_children: BTreeMap<(Uid, usize), Vec<BuffUid>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Signal {
    Spell,
    EnterLevitate,
    ExitLevitate,
    EnterMassLoss,
    ExitMassLoss,
    Unbalance,
    Takeoff,
    Land,
}

impl<S: Sink> Battle<S> {
    /// [STUB Buff.OnEnterMassLoss/OnExitMassLoss] Observe the real handler,
    /// rather than guessing its invocation from a delayed weight observation.
    fn lifecycle_damage_trigger(&mut self,b:BuffUid,signal:Signal)->u64{
        self.relic_lifecycle.trigger_sequence=self.relic_lifecycle.trigger_sequence.checked_add(1).expect("effect trigger sequence overflow");
        let id=self.relic_lifecycle.trigger_sequence;
        if S::ENABLED{
            let inst=self.buffs.insts[b as usize];let spec=self.buffs.spec_of(b);
            let signal=match signal{Signal::Spell=>"spell",Signal::EnterLevitate=>"enter_levitate",Signal::ExitLevitate=>"exit_levitate",
                Signal::EnterMassLoss=>"enter_mass_loss",Signal::ExitMassLoss=>"exit_mass_loss",Signal::Unbalance=>"unbalance",Signal::Takeoff=>"takeoff",Signal::Land=>"land"};
            let logic=serde_json::json!({"effect":spec.key,"source_kind":spec.source_kind.name(),"producer_buff_uid":b,"trigger_id":id,"trigger":signal});
            let post=serde_json::json!({"mass_loss":self.enemy_mass_loss(inst.owner),"levitate":self.world.abnormal[inst.owner as usize]&crate::buff::ABN_LEVITATE!=0,
                "alive":self.world.alive[inst.owner as usize],"hp":self.world.hp[inst.owner as usize].to_f64(),"invincible":self.world.abnormal[inst.owner as usize]&crate::buff::ABN_INVINCIBLE!=0,
                "buff_enabled":inst.enabled,"buff_finished":inst.finished});
            let src=inst.source.map(|s|self.world.uref(s));let dst=self.world.uref(inst.owner);
            self.emit(crate::event::Kind::EffectTrigger,src,Some(dst),||crate::event::Payload::Raw{
                logic:logic.as_object().unwrap().clone(),pre:Default::default(),post:post.as_object().unwrap().clone()});
        }
        id
    }
    fn lifecycle_ep_rows(&self, owner: Uid, e: usize) -> Vec<(BuffUid, Bb)> {
        let key = match e {
            1 => "rogue_6_ep_sanity_fix",
            2 => "rogue_6_ep_water_fix",
            3 => "rogue_6_ep_fire_fix",
            4 => "rogue_6_ep_dark_fix",
            5 => "rogue_6_ep_anger_fix",
            _ => return vec![],
        };
        self.lifecycle_all()
            .into_iter()
            .filter(|(b, k, _)| self.buffs.insts[*b as usize].owner == owner && k == key)
            .map(|(b, _, bb)| (b, bb))
            .collect()
    }
    pub(crate) fn lifecycle_ep_damage(&self, owner: Uid, e: usize, amount: Fp) -> Fp {
        if e == 5 && !self.lifecycle_ep_rows(owner, e).is_empty() {
            return Fp::ZERO;
        }
        self.lifecycle_ep_rows(owner, e)
            .iter()
            .filter_map(|(_, bb)| bb.num("damage_scale"))
            .fold(amount, |v, s| v.mul(Fp::from_data(s)))
    }
    pub(crate) fn lifecycle_dark_reduction(&self, owner: Uid) -> Fp {
        self.lifecycle_ep_rows(owner, 4)
            .iter()
            .filter_map(|(_, bb)| bb.num("atk"))
            .map(Fp::from_data)
            .max()
            .unwrap_or(Fp::from_data(0.5))
    }
    pub(crate) fn lifecycle_ep_start(&mut self, owner: Uid, e: usize, window: Fp) {
        for (b, bb) in self.lifecycle_ep_rows(owner, e) {
            let mut mods = vec![];
            if e == 3 {
                mods.push((
                    Attr::MagicResistance,
                    FormulaItem::Addition,
                    Fp::from_data(bb.num("magic_resistance").unwrap()),
                ));
            }
            if e == 5 {
                mods.push((
                    Attr::AttackSpeed,
                    FormulaItem::Addition,
                    Fp::from_data(bb.num("attack_speed").unwrap()),
                ));
            }
            if e == 2 {
                mods.push((
                    Attr::Def,
                    FormulaItem::Addition,
                    Fp::from_data(bb.num("def").unwrap()),
                ));
            }
            let life = if e == 2 { None } else { Some(window) };
            let mut spec = BuffSpec::simple(
                format!("lifecycle_ep:{b}:{e}"),
                SourceKind::Relic,
                life,
                mods,
            );
            if e == 1 || e == 2 {
                use crate::nodes::{BbRef, Graph, Op, Role};
                let period = Fp::from_data(bb.num("interval").unwrap());
                spec.graph = Some(std::sync::Arc::new(Graph {
                    events: vec![(
                        Ev::BuffTrigger,
                        vec![Op::FixedDamage {
                            attack_type: None,
                            at: Role::BuffOwner,
                            dst: Role::BuffOwner,
                            src: None,
                            value: BbRef::Lit(Some(bb.num("damage").unwrap() as f32)),
                            mult: None,
                            scale: BbRef::Lit(Some(1.)),
                            dtype: DamageType::Elemental,
                            calc: false,
                            skip: false,
                            unhurtable: true,
                            ignore_for_sp: false,
                        }],
                    )],
                    trigger: Some((period, period)),
                    trigger_count: if e == 2 {
                        Some(bb.num("trig_cnt").unwrap() as u32)
                    } else {
                        None
                    },
                    ..Default::default()
                }));
            }
            let spec = self.buffs.register(spec);
            if let Some(child) = self.add_buff(spec, owner, Some(owner)) {
                // Erosion's DEF loss persists; its finite trigger count owns its timer.
                if e != 2 {
                    self.relic_lifecycle
                        .ep_children
                        .entry((owner, e))
                        .or_default()
                        .push(child);
                }
                self.relic_lifecycle
                    .states
                    .entry(b)
                    .or_default()
                    .children
                    .push(child);
            }
        }
    }
    pub(crate) fn lifecycle_ep_finish(&mut self, owner: Uid, e: usize) {
        if let Some(list) = self.relic_lifecycle.ep_children.remove(&(owner, e)) {
            for b in list {
                self.remove_buff(b, "element_burst_end");
            }
        }
    }
    pub(crate) fn lifecycle_shield_amount(&self, owner: Uid) -> Fp {
        self.relic_lifecycle
            .states
            .iter()
            .filter(|(&id, s)| {
                let b = self.buffs.insts[id as usize];
                b.owner == owner && b.enabled && !b.finished && self.play_time < s.until
            })
            .fold(Fp::ZERO, |total, (_, s)| total + s.shield)
    }
    fn lifecycle_clear(&mut self, b: BuffUid) {
        let children =
            std::mem::take(&mut self.relic_lifecycle.states.entry(b).or_default().children);
        for child in children {
            self.remove_buff(child, "relic_lifecycle_end");
        }
    }
    fn lifecycle_child(
        &mut self,
        b: BuffUid,
        target: Uid,
        key: &str,
        mods: Vec<(Attr, FormulaItem, Fp)>,
        flags: u32,
        life: Option<Fp>,
    ) {
        let owner = self.buffs.insts[b as usize].owner;
        let status = match flags {
            crate::buff::ABN_STUNNED => Some("stun"),
            crate::buff::ABN_COLD => Some("cold"),
            crate::buff::ABN_LEVITATE => Some("levitate"),
            crate::buff::ABN_FEARED => Some("fear"),
            _ => None,
        };
        if let (Some(status), Some(life)) = (status, life) {
            if let Some(child) = self.literal_cc_status(owner, target, status, life) {
                self.relic_lifecycle
                    .states
                    .entry(b)
                    .or_default()
                    .children
                    .push(child);
            }
            return;
        }
        let mut spec = BuffSpec::simple(
            if key == "global_atk" {
                "lifecycle:global_atk".into()
            } else {
                format!("lifecycle:{b}:{key}")
            },
            SourceKind::Relic,
            life,
            mods,
        );
        spec.abnormal = flags;
        spec.native_abnormal_flags = crate::relic_buff_events::native_status_mask(flags);
        let spec = self.buffs.register(spec);
        let owner = self.buffs.insts[b as usize].owner;
        if let Some(child) = self.add_buff(spec, target, Some(owner)) {
            self.relic_lifecycle
                .states
                .entry(b)
                .or_default()
                .children
                .push(child);
        }
    }
    fn lifecycle_manual(&self, u: Uid) -> bool {
        self.world.op[u as usize]
            .as_ref()
            .and_then(|o| self.ops[o.template as usize].skill.as_ref())
            .is_some_and(|s| s.skill_type == crate::skill::SkillType::Manual)
    }
    fn lifecycle_special_tile(&self, u: Uid) -> bool {
        self.level
            .tile(World::cell_of(self.world.pos[u as usize]))
            .is_some_and(|t| {
                matches!(
                    t.key.as_str(),
                    "tile_dygmny_1" | "tile_dygmny_2" | "tile_dygmny_3"
                )
            })
    }
    fn lifecycle_sp(&mut self, u: Uid, value: Fp) {
        self.node_modify_sp(u, value, true);
    }
    pub(crate) fn lifecycle_next_cost_delta(&self,ti:usize)->i64{self.relic_lifecycle.next_cost.get(&ti).copied().unwrap_or(0)}
    pub(crate) fn lifecycle_card_deployed(&mut self, ti: usize) {
        self.relic_lifecycle.next_cost.remove(&ti);
    }
    pub(crate) fn lifecycle_respawn_period(&self, secs: Fp) -> Fp {
        let count = self
            .live_ops
            .iter()
            .filter(|&&u| {
                self.world.alive[u as usize]
                    && self.world.op[u as usize]
                        .as_ref()
                        .is_some_and(|o| self.ops[o.template as usize].profession == "MEDIC")
            })
            .count() as i64;
        let factor = self
            .lifecycle_all()
            .into_iter()
            .filter(|(_, key, _)| key == "rogue_3_relic_book_9")
            .map(|(_, _, bb)| {
                // CalculateBlackboardValueViaParams.Execute10a72a0 reads
                // Singles before multiplication and the authored min bound;
                // only its resulting Single becomes the modifier's FP value.
                let value=(bb.num("respawn_time_factor").unwrap() as f32)*(count as f32);
                let minimum=bb.num("min_value").unwrap() as f32;
                Fp::from_f32(if value<=minimum {minimum}else{value})
            })
            .min()
            .unwrap_or(Fp::ZERO);
        // Native CalculateBlackboardValueViaParams has no finalRound here;
        // RuntimeRespawnTimeModifier carries the ratio into the FP period.
        secs.mul(Fp::ONE + factor)
    }
    fn lifecycle_all(&self) -> Vec<(BuffUid, String, Bb)> {
        self.buffs
            .insts
            .iter()
            .enumerate()
            .filter_map(|(id, i)| {
                if i.finished || !i.enabled {
                    return None;
                }
                self.buffs.specs[i.spec as usize]
                    .graph
                    .as_ref()?
                    .ops(Ev::BuffStart)?
                    .iter()
                    .find_map(|op| match op {
                        crate::nodes::Op::RelicEvent { key, bb, .. }
                            if crate::relic_buff_lifecycle::supports(key) =>
                        {
                            Some((id as BuffUid, key.clone(), bb.clone()))
                        }
                        _ => None,
                    })
            })
            .collect()
    }
    fn lifecycle_last_reason(&self, owner: Uid) -> u8 {
        // [STUB FilterCharacterLastDeathReason] Share the Character/Card
        // lifetime field with authored graphs, including move-like respawns.
        self.world.last_death_reason[owner as usize]
    }
    pub(crate) fn lifecycle_status_started(&mut self, buff: BuffUid) {
        let i = self.buffs.insts[buff as usize];
        let spec = &self.buffs.specs[i.spec as usize];
        if !spec.status_resistable || spec.abnormal == 0 {
            return;
        }
        let listeners = self
            .lifecycle_all()
            .into_iter()
            .filter(|(b, key, _)| {
                *b != buff
                    && self.buffs.insts[*b as usize].owner == i.owner
                    && key == "rogue_3_relic_fight_34"
            })
            .map(|(b, _, bb)| (b, bb))
            .collect::<Vec<_>>();
        if !listeners.is_empty() {
            self.relic_lifecycle.recovered.insert(buff, listeners);
        }
    }
    pub(crate) fn lifecycle_status_finished(&mut self, buff: BuffUid) {
        let Some(list) = self.relic_lifecycle.recovered.remove(&buff) else {
            return;
        };
        for (parent, bb) in list {
            let i = self.buffs.insts[parent as usize];
            if i.finished || !i.enabled || !self.world.alive[i.owner as usize] {
                continue;
            }
            self.lifecycle_clear(parent);
            self.lifecycle_child(
                parent,
                i.owner,
                "recovered",
                vec![
                    (
                        Attr::Atk,
                        FormulaItem::Multiplier,
                        Fp::from_data(bb.num("atk").unwrap()),
                    ),
                    (
                        Attr::OneMinusStatusResistance,
                        FormulaItem::Multiplier,
                        Fp::from_data(bb.num("one_minus_status_resistance").unwrap() - 1.0),
                    ),
                ],
                0,
                Some(Fp::from_data(bb.num("status_resistance[limit]").unwrap())),
            );
        }
    }
    pub(crate) fn lifecycle_signal(&mut self, owner: Uid, signal: Signal) {
        let list = self.lifecycle_all();
        for (b, key, bb) in list {
            // [STUB Buff.OnFlagChanged] An earlier handler can finish or
            // suppress later entries in this snapshot. Recheck at invocation.
            let inst=self.buffs.insts[b as usize];
            if inst.owner != owner || inst.finished || !inst.enabled {
                continue;
            }
            let n = |k: &str| Fp::from_data(bb.num(k).unwrap_or(0.0));
            match key.as_str() {
                "rogue_3_extraDamage[afterAttack]" if signal == Signal::Spell => {
                    let targets = self.lifecycle_enemies(owner);
                    if !targets.is_empty() {
                        let t = targets[self.roll_index(targets.len())];
                        self.deal_buff_damage_with_producer(owner,t,n("value"),DamageType::Magical,b);
                    }
                }
                "rogue_6_shield_when_attack" if signal == Signal::Spell => {
                    let hp = self.world.hp[owner as usize];
                    // HP loss is not damage and cannot kill, as stated by the item.
                    self.world.hp[owner as usize] = (hp - n("value")).max(Fp::ONE);
                    let max = self.world.stats[owner as usize].max_hp;
                    let s = self.relic_lifecycle.states.entry(b).or_default();
                    s.shield = (s.shield + n("add_shield")).min(max);
                    s.until = Fp::from_int(i32::MAX as i64);
                }
                "rogue_3_enemy_get_damage[levitate]" | "rogue_3_enemy_get_damage[MassLoss]"
                    if (key.ends_with("[levitate]")
                        && matches!(signal, Signal::EnterLevitate | Signal::ExitLevitate))
                        || (key.ends_with("[MassLoss]")
                            && matches!(signal, Signal::EnterMassLoss | Signal::ExitMassLoss)) =>
                {
                    let trigger=self.lifecycle_damage_trigger(b,signal);
                    self.node_damage_for_trigger(super::damage::NodePacket {
                        src: None,
                        at: owner,
                        dst: owner,
                        atk: n("value"),
                        dtype: DamageType::Magical,
                        attack_type: None,
                        calc: false,
                        skip: false,
                        unhurtable: true,
                        ignore_for_sp: false,
                    },0,b,trigger);
                }
                "rogue_4_enemy_weak[levitate]"
                | "rogue_4_enemy_weak[MassLoss]"
                | "rogue_4_enemy_weak[unbalance]"
                    if (key.ends_with("[levitate]") && signal == Signal::EnterLevitate)
                        || (key.ends_with("[MassLoss]") && signal == Signal::EnterMassLoss)
                        || (key.ends_with("[unbalance]") && signal == Signal::Unbalance) =>
                {
                    self.relic_lifecycle.states.entry(b).or_default().weak_until =
                        self.play_time + n("weak[limit]");
                }
                "rogue_5_attri_down[unbalance]" if signal == Signal::Unbalance => {
                    self.lifecycle_clear(b);
                    self.lifecycle_child(
                        b,
                        owner,
                        "unbalance",
                        vec![
                            (Attr::Def, FormulaItem::Multiplier, n("def")),
                            (
                                Attr::MagicResistance,
                                FormulaItem::Multiplier,
                                n("magic_resistance"),
                            ),
                        ],
                        0,
                        Some(n("weak[limit]")),
                    );
                }
                "rogue_6_take_off_damage" | "rogue_6_land_damage"
                    if (key == "rogue_6_take_off_damage" && signal == Signal::Takeoff)
                        || (key == "rogue_6_land_damage" && signal == Signal::Land) =>
                {
                    let damage = self.world.stats[owner as usize].atk.mul(n("atk_scale"));
                    for t in self.lifecycle_enemies(owner) {
                        self.deal_buff_damage_with_producer(owner,t,damage,DamageType::Physical,b);
                        if key == "rogue_6_land_damage" {
                            self.lifecycle_child(
                                b,
                                t,
                                "landing_stun",
                                vec![],
                                crate::buff::ABN_STUNNED,
                                Some(n("stun")),
                            );
                        }
                    }
                }
                _ => {}
            }
        }
    }
    pub(crate) fn lifecycle_flags(&mut self, u: Uid, before: u32, after: u32) {
        if (before ^ after) & crate::buff::ABN_LEVITATE != 0 {
            self.lifecycle_signal(
                u,
                if after & crate::buff::ABN_LEVITATE != 0 {
                    Signal::EnterLevitate
                } else {
                    Signal::ExitLevitate
                },
            );
        }
    }
    pub(crate) fn lifecycle_observe_mass(&mut self) {
        let owners = self
            .lifecycle_all()
            .into_iter()
            .filter(|(_, k, _)| k.ends_with("[MassLoss]"))
            .map(|(b, _, _)| self.buffs.insts[b as usize].owner)
            .collect::<std::collections::BTreeSet<_>>();
        for u in owners {
            let loss = self.enemy_mass_loss(u);
            let old = self
                .relic_lifecycle
                .mass_loss
                .insert(u, loss)
                .unwrap_or(false);
            if old != loss {
                self.lifecycle_signal(
                    u,
                    if loss {
                        Signal::EnterMassLoss
                    } else {
                        Signal::ExitMassLoss
                    },
                );
            }
        }
    }
    fn lifecycle_enemies(&self, u: Uid) -> Vec<Uid> {
        self.live_hostiles().iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize]
                    && !self.world.disappeared[t as usize]
                    && self.world.abnormal[t as usize] & crate::buff::ABN_TARGET_FREE_SET == 0
                    && self.multi_target_in_range(u, t)
            })
            .collect()
    }
    pub(crate) fn run_relic_lifecycle(
        &mut self,
        b: BuffUid,
        key: &str,
        bb: &Bb,
        ev: Ev,
        cx: &super::nodes::Ctx,
    ) -> bool {
        let owner = self.buffs.insts[b as usize].owner;
        let n = |k: &str| Fp::from_data(bb.num(k).unwrap_or(0.0));
        if ev == Ev::BuffStart {
            self.relic_lifecycle.states.entry(b).or_default();
        }
        if ev == Ev::BuffFinish {
            let host = self.world.unit_meta[owner as usize].token_host;
            if key == "rogue_3_hostAtkUp" {
                if let Some(host) = host {
                    if let Some((child, parents)) = self.relic_lifecycle.hosts.get_mut(&host) {
                        parents.remove(&b);
                        if parents.is_empty() {
                            let child = *child;
                            self.relic_lifecycle.hosts.remove(&host);
                            self.remove_buff(child, "last_token_departed");
                        }
                    }
                }
            }
            self.lifecycle_clear(b);
            self.relic_lifecycle.states.remove(&b);
            return true;
        }
        if !self.relic_lifecycle.states.contains_key(&b) {
            return false;
        }
        let start = ev == Ev::SkillStart;
        let end = ev == Ev::SkillFinish;
        match key {
            "atk_up_on_skill_start" if start => {
                self.lifecycle_clear(b);
                self.lifecycle_child(
                    b,
                    owner,
                    "skill_atk",
                    vec![(Attr::Atk, FormulaItem::Multiplier, n("atk"))],
                    0,
                    Some(n("duration")),
                );
            }
            "atk_up_on_skill_start[stacked]"
            | "rogue_2_sp_recovery_up[stack]"
            | "rogue_4_pioneer_hand[skill]"
                if start =>
            {
                let s = self.relic_lifecycle.states.get_mut(&b).unwrap();
                s.count = (s.count + 1).min(bb.num("max_stack_cnt").unwrap() as i64);
                let count = Fp::from_int(s.count);
                if key == "rogue_2_sp_recovery_up[stack]" {
                    self.relic_literal_attr(
                        b,
                        Attr::SpRecoveryPerSec,
                        false,
                        n("sp_recovery_per_sec").mul(count),
                    );
                } else {
                    self.relic_literal_attr(b, Attr::Atk, true, n("atk").mul(count));
                    if key == "rogue_4_pioneer_hand[skill]" {
                        self.relic_literal_attr(b, Attr::Def, true, n("def").mul(count));
                    }
                }
            }
            "charge_sp_when_first_skill_end" | "rogue_6_sp_skill_end" if end => {
                if key == "rogue_6_sp_skill_end" || !self.relic_lifecycle.states[&b].done {
                    self.lifecycle_sp(owner, n("sp"));
                    self.relic_lifecycle.states.get_mut(&b).unwrap().done = true;
                }
            }
            "rogue_6_char_skill_add_cost" if start => {
                self.cost = (self.cost + n("cost").floor_int())
                    .min(self.level.options.max_cost.max(self.cost));
            }
            "rogue_5_atk_up_when_skill_start_finish" => {
                if start && self.lifecycle_manual(owner) {
                    self.relic_literal_attr(b, Attr::Atk, true, Fp::ZERO);
                    self.relic_lifecycle.states.get_mut(&b).unwrap().done = true;
                }
                if ev == Ev::BuffStart {
                    self.relic_literal_attr(b, Attr::Atk, true, n("atk"));
                }
            }
            "shield_on_skill_start" | "rogue_6_shield_when_attack" => {
                if start && key == "shield_on_skill_start" {
                    let s = self.relic_lifecycle.states.get_mut(&b).unwrap();
                    s.shield = self.world.stats[owner as usize].max_hp.mul(n("hp_ratio"));
                    s.until = self.play_time + n("duration");
                }
                if ev == Ev::TakeDamage
                    && cx.modk.is_some_and(|m| m.damage)
                    && self.play_time < self.relic_lifecycle.states[&b].until
                {
                    if let Some(packet) = self.packet_value.as_mut() {
                        let s = self.relic_lifecycle.states.get_mut(&b).unwrap();
                        let absorbed = s.shield.min(*packet).max(Fp::ZERO);
                        s.shield -= absorbed;
                        *packet -= absorbed;
                    }
                }
            }
            "rogue_5_atk_up_when_skill_start[global]"
                if start && self.lifecycle_special_tile(owner) =>
            {
                self.lifecycle_clear(b);
                for t in self.live_ops.clone() {
                    if self.world.alive[t as usize]
                        && self.world.unit_meta[t as usize].actual_character
                    {
                        self.lifecycle_child(
                            b,
                            t,
                            "global_atk",
                            vec![(Attr::Atk, FormulaItem::Multiplier, n("atk"))],
                            0,
                            Some(n("duration")),
                        );
                    }
                }
                self.relic_lifecycle
                    .states
                    .get_mut(&b)
                    .unwrap()
                    .children
                    .clear();
            }
            "rogue_5_relic_farmer_6[modify_sp]" if start && self.lifecycle_special_tile(owner) => {
                for t in self.live_ops.clone() {
                    if t != owner
                        && self.world.alive[t as usize]
                        && self.lifecycle_special_tile(t)
                        && self.world.unit_meta[t as usize].actual_character
                    {
                        self.lifecycle_sp(t, n("sp"));
                    }
                }
            }
            "rogue_6_char_kill_add_sp" if start => {
                if self
                    .buffs
                    .contains_enabled(owner, "[g]rogue_6_char_skill_add_cost", None)
                {
                    for t in self.live_ops.clone() {
                        if t != owner
                            && self.world.alive[t as usize]
                            && self.world.unit_meta[t as usize].actual_character
                        {
                            self.lifecycle_sp(t, n("sp"));
                        }
                    }
                }
            }
            "rogue_3_levitate[castSkill]" if start && self.lifecycle_manual(owner) => {
                for t in self.lifecycle_enemies(owner) {
                    self.lifecycle_child(
                        b,
                        t,
                        "levitate",
                        vec![],
                        crate::buff::ABN_LEVITATE,
                        Some(n("levitate_duration")),
                    );
                }
                self.relic_lifecycle
                    .states
                    .get_mut(&b)
                    .unwrap()
                    .children
                    .clear();
            }
            "rogue_5_extra_aoe_damage[skill_start]" if start => {
                let amount = self.world.stats[owner as usize].atk.mul(n("atk_scale"));
                for t in self.lifecycle_enemies(owner) {
                    self.deal_buff_damage_with_producer(owner,t,amount,DamageType::Magical,b);
                }
            }
            "ensure_block" if ev == Ev::OwnerPostBorn => {
                let block = self.world.attrs[owner as usize].get(Attr::BlockCnt);
                if block < Fp::ONE {
                    self.relic_literal_attr(b, Attr::BlockCnt, false, Fp::ONE - block);
                }
            }
            "kill_enemy_to_add_cost" if ev == Ev::TargetKilled => {
                if cx
                    .target
                    .is_some_and(|t| self.world.side[t as usize] == Side::Enemy)
                {
                    self.cost = (self.cost + n("cost").floor_int())
                        .min(self.level.options.max_cost.max(self.cost));
                }
            }
            "rogue_3_decreaseDeployCost" if ev == Ev::TargetKilled => {
                if cx
                    .target
                    .is_some_and(|t| self.world.side[t as usize] == Side::Enemy)
                {
                    for ti in 0..self.n_squad {
                        let in_hand=match self.native_card_is_in_hand(ti){Ok(v)=>v,Err(why)=>{self.refuse(crate::backend::Mech::Component,why);return false;}};
                        if in_hand {
                            *self.relic_lifecycle.next_cost.entry(ti).or_default() +=
                                n("value").floor_int();
                        }
                    }
                }
            }
            "stun_on_reach_exit"
            | "damage_on_reach_exit"
            | "add_sp_on_reach_exit"
            | "rogue_3_respwanSpeedUp"
                if ev == Ev::OwnerReachExit =>
            {
                if self.world.enemy[owner as usize].is_none_or(|e| e.unharmful) {
                    return true;
                }
                if key == "rogue_3_respwanSpeedUp" {
                    let cards = (0..self.n_squad)
                        .filter(|&ti| {
                            self.cards[ti].on_field.is_none()
                                && self.cards[ti].ready_frame > self.frame
                        })
                        .collect::<Vec<_>>();
                    if !cards.is_empty() {
                        let ti = cards[self.roll_index(cards.len())];
                        if let Err(why)=self.scale_card_respawn(ti,Fp::from_data(bb.num("remaining_respawn_time").unwrap())){self.refuse(crate::backend::Mech::Component,why);}
                    }
                } else if key == "add_sp_on_reach_exit" {
                    for t in self.live_ops.clone() {
                        if self.world.alive[t as usize]
                            && self.world.unit_meta[t as usize].actual_character
                        {
                            self.lifecycle_sp(t, n("sp"));
                        }
                    }
                } else {
                    for t in self.live_hostiles() {
                        if self.world.alive[t as usize] {
                            if key == "stun_on_reach_exit" {
                                self.lifecycle_child(
                                    b,
                                    t,
                                    "exit_stun",
                                    vec![],
                                    crate::buff::ABN_STUNNED,
                                    Some(n("stun")),
                                );
                            } else {
                                self.node_damage_with_producer(super::damage::NodePacket{src:None,at:t,dst:t,atk:n("damage"),dtype:DamageType::True,
                                    attack_type:None,calc:false,skip:false,unhurtable:true,ignore_for_sp:false},0,Some(b));
                            }
                        }
                    }
                    // Exit effects are independent of the exiting enemy's lifetime.
                    self.relic_lifecycle
                        .states
                        .get_mut(&b)
                        .unwrap()
                        .children
                        .clear();
                }
            }
            "rogue_4_log_final_locate" if ev == Ev::OwnerPostBorn => {
                if self.world.unit_meta[owner as usize].actual_character
                    && self.lifecycle_last_reason(owner) != 11
                {
                    if let Some(ti) = self.world.op[owner as usize]
                        .as_ref()
                        .map(|o| o.template as usize)
                        .filter(|&ti| ti < self.cards.len())
                    {
                        use crate::enemy_casting_bridge::GlobalValue;
                        let globals = &mut self.enemy_casting_bridge.global;
                        let counter = ("ROGUELIKE".into(), "rogue_4_log_final_locate".into());
                        let count = match globals.get(&counter) {
                            Some(GlobalValue::Number(v)) => *v,
                            _ => Fp::ZERO,
                        };
                        globals.insert(counter, GlobalValue::Number(count + Fp::ONE));
                        // Card indices are stable identities of the battle's actual Deck.
                        // The text needs the last deployment: retain that card's UID string.
                        globals.insert(
                            ("ROGUELIKE".into(), "unique_id".into()),
                            GlobalValue::Text(ti.to_string()),
                        );
                    }
                }
            }
            "rogue_6_char_loss_hp"
                if ev == Ev::OwnerPostBorn && !self.relic_lifecycle.states[&b].done =>
            {
                if self.lifecycle_last_reason(owner) != 11 {
                    // [STUB NoSourceDamage] Current-HP loss uses the same
                    // damage/finish/producer path as the authored post-born graph.
                    let amount=self.world.hp[owner as usize].mul(n("hp_ratio"));
                    self.node_damage_with_producer(super::damage::NodePacket {
                        src:None,at:owner,dst:owner,atk:amount,dtype:DamageType::True,
                        attack_type:Some(crate::damage_context::SourceAttackType::NORMAL),
                        calc:false,skip:false,unhurtable:true,ignore_for_sp:false,
                    },0,Some(b));
                }
                self.relic_lifecycle.states.get_mut(&b).unwrap().done = true;
            }
            "rogue_5_character_cost_damage" if ev == Ev::OwnerPostBorn => {
                let cost = self.world.attrs[owner as usize].get(Attr::Cost);
                for t in self.live_hostiles() {
                    if self.world.alive[t as usize] {
                    self.node_damage_with_producer(super::damage::NodePacket{src:None,at:t,dst:t,atk:cost.mul(n("atk_scale")),dtype:DamageType::True,
                        attack_type:None,calc:false,skip:false,unhurtable:true,ignore_for_sp:false},0,Some(b));
                        if cost >= n("cost_stun") {
                            self.lifecycle_child(
                                b,
                                t,
                                "cost_stun",
                                vec![],
                                crate::buff::ABN_STUNNED,
                                Some(n("stun")),
                            );
                        }
                    }
                }
            }
            "rogue_5_get_atk_when_blocked[stack]" if ev == Ev::OwnerBlockeeChanged => {
                let count = self
                    .world
                    .blocked_by
                    .iter()
                    .filter(|&&u| u == Some(owner))
                    .count() as i64;
                self.relic_literal_attr(
                    b,
                    Attr::Atk,
                    true,
                    n("each_atk").mul(Fp::from_int(count.min(n("max_stack_cnt").floor_int()))),
                );
            }
            "rogue_5_enemy_fear_blocked_first"
                if ev == Ev::OwnerBlockeeChanged
                    && self.world.blocked_by[owner as usize].is_some()
                    && !self.relic_lifecycle.states[&b].done =>
            {
                self.relic_lifecycle.states.get_mut(&b).unwrap().done = true;
                self.lifecycle_child(
                    b,
                    owner,
                    "first_fear",
                    vec![],
                    crate::buff::ABN_FEARED,
                    Some(n("fear")),
                );
            }
            "enemy_finish_aoe_cold_enemy" if ev == Ev::OwnerKilled => {
                for t in self.live_hostiles() {
                    if t != owner
                        && self.world.alive[t as usize]
                        && crate::route::distance(
                            self.world.pos[t as usize],
                            self.world.pos[owner as usize],
                        ) <= Fp::from_data(1.5)
                    {
                        self.lifecycle_child(
                            b,
                            t,
                            "death_cold",
                            vec![(Attr::AttackSpeed, FormulaItem::Addition, Fp::from_int(-30))],
                            crate::buff::ABN_COLD,
                            Some(n("cold")),
                        );
                    }
                }
                self.relic_lifecycle
                    .states
                    .get_mut(&b)
                    .unwrap()
                    .children
                    .clear();
            }
            "rogue_3_hostAtkUp" if ev == Ev::BuffStart => {
                if let Some(host) = self.world.unit_meta[owner as usize].token_host {
                    if let Some((_, parents)) = self.relic_lifecycle.hosts.get_mut(&host) {
                        parents.insert(b);
                    } else {
                        let before = self.buffs.insts.len();
                        self.lifecycle_child(
                            b,
                            host,
                            "token_host",
                            vec![(Attr::Atk, FormulaItem::Multiplier, n("atk"))],
                            0,
                            None,
                        );
                        if before < self.buffs.insts.len() {
                            self.relic_lifecycle
                                .hosts
                                .insert(host, (before as BuffUid, [b].into()));
                            self.relic_lifecycle
                                .states
                                .get_mut(&b)
                                .unwrap()
                                .children
                                .clear();
                        }
                    }
                }
            }
            "damage_resistance[stun&cold&frozen]"
                if ev == Ev::TakeDamage && cx.modk.is_some_and(|p| p.damage) =>
            {
                if self.world.abnormal[owner as usize]
                    & (crate::buff::ABN_STUNNED | crate::buff::ABN_COLD | crate::buff::ABN_FROZEN)
                    != 0
                {
                    if let Some(packet) = self.packet_value.as_mut() {
                        *packet = packet.mul(Fp::ONE - n("damage_resistance"));
                    }
                }
            }
            "rogue_4_enemy_weak[levitate]"
            | "rogue_4_enemy_weak[MassLoss]"
            | "rogue_4_enemy_weak[unbalance]"
                if ev == Ev::TakeDamage && cx.modk.is_some_and(|p| p.damage) =>
            {
                if self.play_time < self.relic_lifecycle.states[&b].weak_until {
                    // Identical vulnerability instances use the strongest factor, once.
                    let first = self
                        .lifecycle_all()
                        .into_iter()
                        .filter(|(id, k, _)| {
                            self.buffs.insts[*id as usize].owner == owner
                                && k.starts_with("rogue_4_enemy_weak")
                                && self
                                    .relic_lifecycle
                                    .states
                                    .get(id)
                                    .is_some_and(|s| s.weak_until > self.play_time)
                        })
                        .map(|(id, _, _)| id)
                        .min();
                    if first == Some(b) {
                        if let Some(packet) = self.packet_value.as_mut() {
                            *packet = packet.mul(n("damage_scale"));
                        }
                    }
                }
            }
            _ => {}
        }
        true
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    include!("../../../ak_game/tests/text_relic_buff_lifecycle/runtime.rs");
    fn source_cost_battle()->crate::battle::Battle<crate::event::NullSink>{
        let mut snap=crate::c13_tests::level_snap("Obt/Roguelike/RO6/level_rogue6_2-1","rogue_6");
        // level_snap intentionally has no squad. Predefined field templates
        // are not Deck Cards; carry a real operator row from the source fixture.
        snap.squad=crate::c13_tests::basic().squad.into_iter().take(1).collect();
        let mut b=crate::battle::Battle::new(crate::c10e_tests::data().unwrap(),&snap,crate::event::NullSink,false).unwrap();
        assert_eq!(b.n_squad,1);assert_eq!(b.cards.len(),1);
        assert_eq!(b.ops[0].char_id,snap.squad[0].char_id);
        b.deploy_queue.clear();b.ops[0].cost=20;b.ops[0].card_cost_delta=0;
        b
    }
    fn source_cost_tile(b:&crate::battle::Battle<crate::event::NullSink>)->crate::data::Cell{
        b.level.tiles.iter().enumerate().find_map(|(i,t)|((t.buildable & if b.ops[0].melee{1}else{2})!=0 && b.op_at_cell[i].is_none()).then_some(crate::data::Cell{row:i as i32/b.level.width,col:i as i32%b.level.width})).unwrap()
    }
    #[test]
    fn native_act44_and_lifecycle_deltas_clamp_once_free_deploy_has_no_phantom_refund(){
        let mut b=source_cost_battle();b.relic_lifecycle.next_cost.insert(0,5);
        b.act44_test_start_rush().unwrap();
        assert!(b.environments.act44.card_cost.contains_key(&0));
        assert_eq!(b.card_cost(0),0,"raw20 plus both native deltas -99 and +5");
        b.cost=50;let before=b.cost;let cell=source_cost_tile(&b);
        let uid=b.deploy_squad_unit(0,cell,crate::snapshot::Direction::Right,0);
        assert_eq!(b.world.deploy_cost_this_time[uid as usize],Some(0));
        assert_eq!(b.entity_cost(uid),0);
        assert!(!b.environments.act44.card_cost.contains_key(&0));
        assert_eq!(b.card_cost(0),20,"both until-spawn modifiers are now consumed");
        assert!(b.withdraw_character_full(uid,false,false,true,false));
        assert_eq!(b.cost,before,"free native Card.get_cost0 must not fabricate a withdrawal refund");
    }
    #[test]
    fn native_buildat_snapshots_redeploy_price_before_consuming_next_delta_even_when_freely(){
        let mut b=source_cost_battle();b.cards[0].mult_cnt=1;b.relic_lifecycle.next_cost.insert(0,5);
        assert_eq!(b.card_cost(0),35);let cell=source_cost_tile(&b);b.cost=50;
        let uid=b.deploy_squad_unit(0,cell,crate::snapshot::Direction::Right,0);
        assert_eq!(b.cards[0].paid,0);
        assert_eq!(b.world.deploy_cost_this_time[uid as usize],Some(35));
        assert_eq!(b.entity_cost(uid),35);
        assert_eq!(b.card_cost(0),30);
        let (ratio,max_ratio)=b.ops[0].withdraw_ratio;
        let expected=((ratio*35.0)as i64).min((max_ratio*20.0)as i64).max(0);
        assert!(b.withdraw_character_full(uid,false,false,true,false));
        assert_eq!(b.cost,50+expected);
    }
}
