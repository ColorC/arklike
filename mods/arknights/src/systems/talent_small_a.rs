//! [STUB AppearTalent] Shared literal lifecycle for the fixed small-talent slice.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, SourceKind},
    data::DamageType,
    event::Sink,
    evidence::{EffectBinding, EffectCondition, AttributeBinding, AttributeOperation},
    fp::Fp,
    talent_small_a::{Kind as K, Plan},
    world::{Uid, World},
};
use std::collections::{BTreeMap, BTreeSet};
type Mods = Vec<(Attr, FormulaItem, Fp)>;
#[derive(Default)]
pub struct Runtime {
    card_plugins: serde_json::Value,
    held: BTreeMap<(Uid, usize, Uid), (u32, Mods)>,
    pub first: BTreeSet<usize>,
    pending_cost: i64,
    first_groups: BTreeSet<usize>,
    last_group: bool,
    previous_group: BTreeMap<Uid, bool>,
    pub tags: BTreeMap<String, Vec<String>>,
    bombed: BTreeSet<Uid>,
    delayed_random: Vec<(Uid,Uid,usize,Fp,Fp,Fp,Fp)>,
    random_damage_count: BTreeMap<Uid,u32>,
    fragile: BTreeMap<Uid, (Fp, Fp)>,
    proc: BTreeMap<Uid, (Fp, Fp, Option<Fp>)>,
    stacks: BTreeMap<Uid, (Uid, u32, Option<u32>)>,
    consumed: BTreeMap<Uid, u32>,
    dots: BTreeMap<(Uid, Uid, K), (Fp, Fp, Fp)>,
    seen: BTreeSet<(Uid, Uid)>,
    seeded: BTreeMap<Uid, BTreeSet<(i32, i32)>>,
    protected: BTreeMap<Uid, Fp>,
    charged: BTreeSet<Uid>,
    skill_proc: BTreeMap<Uid, Fp>,
    next: BTreeMap<(Uid, K), Fp>,
    chosen_ammo: BTreeMap<Uid, Option<Uid>>,
    bubbles: BTreeMap<Uid, (Uid, Option<Fp>)>,
    res_buffs: BTreeMap<(Uid, Uid), (u32, Fp)>,
    eye_respawn: BTreeMap<Uid, Fp>,
    dolls: BTreeMap<Uid, (Fp, DamageType, u32)>,
    doll_next: BTreeMap<Uid, Fp>,
    physical: BTreeMap<Uid, DamageType>,
    off_mana: BTreeMap<usize, (Fp, Fp)>,
    zones: Vec<(Uid, (Fp, Fp), Fp, Fp, Fp)>,
    device_stock: BTreeMap<usize, u32>,
    devices: Vec<Device>,
    last_attack: BTreeMap<Uid, Fp>,
    orbs: BTreeMap<Uid, Vec<Orb>>,
    dust_boost: BTreeMap<(Uid, Uid), Fp>,
}
struct Device {
    host: Uid,
    token: Uid,
    target: Uid,
    kind: K,
    end: Option<Fp>,
    next: Fp,
    buff: Option<u32>,
}
struct Orb {
    angle: f64,
    ready: Fp,
}
impl<S: Sink> Battle<S> {
    /// The enabled plans, shared with the template (perf: no deep clone;
    /// iterates as the owned snapshot it replaces).
    pub fn small_a_plans(&self, o: Uid) -> crate::plan_table::View<Plan> {
        self.world
            .op
            .get(o as usize)
            .and_then(Option::as_ref)
            .map_or_else(crate::plan_table::View::empty, |c| {
                self.ops[c.template as usize].small_a_talents.view_filtered(|p| p.enabled)
            })
    }
    /// Borrowed view of the same enabled plans for read-only callers
    /// (perf only: no per-call deep clone, same plans and order).
    fn small_a_plans_iter(&self, o: Uid) -> impl Iterator<Item = &Plan> + '_ {
        self.world
            .op
            .get(o as usize)
            .and_then(Option::as_ref)
            .into_iter()
            .flat_map(move |c| self.ops[c.template as usize].small_a_talents.iter().filter(|p| p.enabled))
    }
    pub(crate) fn init_small_a(&mut self, d: &crate::data::GameData) {
        for (id, c) in d.character_table.as_object().into_iter().flatten() {
            self.small_a_runtime.tags.insert(
                id.clone(),
                ["nationId", "groupId", "teamId"]
                    .iter()
                    .filter_map(|k| c[*k].as_str().map(str::to_string))
                    .collect(),
            );
        }
    }
    fn small_a_tag(&self, o: Uid, tag: &str) -> bool {
        self.small_a_runtime
            .tags
            .get(&self.world.unit_meta[o as usize].id)
            .is_some_and(|ts| ts.iter().any(|t| t == tag))
    }
    pub(crate) fn small_a_previous_kazimierz(&self,o:Uid)->bool{self.small_a_runtime.previous_group.get(&o).copied().unwrap_or(false)}
    fn small_a_active(&self, o: Uid) -> bool {
        self.skill_state(o).is_some_and(|s| s.active.is_some()) || self.literal_passive_window(o)
    }
    fn small_a_age(&self, o: Uid) -> Fp {
        self.play_time - self.world.op[o as usize].as_ref().unwrap().deployed_at
    }
    fn small_a_near(&self, o: Uid, t: Uid, eight: bool) -> bool {
        let a = World::cell_of(self.world.pos[o as usize]);
        let b = World::cell_of(self.world.pos[t as usize]);
        let r = (a.row - b.row).abs();
        let c = (a.col - b.col).abs();
        if eight {
            r.max(c) <= 1
        } else {
            r + c <= 1
        }
    }
    fn small_a_water(&self) -> bool {
        self.level
            .rune_map_data
            .as_ref()
            .and_then(|m| m["tags"].as_array())
            .is_some_and(|ts| ts.iter().any(|t| t == "water"))
            || self.level.tiles.iter().any(|t| t.key.contains("water"))
    }
    pub fn small_a_card_cost_delta(&self, ti: usize) -> i64 {
        let mut n = 0;
        for p in &self.ops[ti].small_a_talents {
            if !p.enabled {
                continue;
            }
            if !self.small_a_runtime.first.contains(&ti)
                && matches!(p.kind, K::RetreatCost | K::FirstSp | K::FirstAttack)
            {
                n += p.v("runtime_cost").floor_int();
            }
        }
        for (s, o) in self.ops.iter().take(self.n_squad).enumerate() {
            for p in &o.small_a_talents {
                if p.enabled
                    && p.kind == K::FirstCost
                    && !self.small_a_runtime.first_groups.contains(&s)
                    && self
                        .small_a_runtime
                        .tags
                        .get(&self.ops[ti].char_id)
                        .is_some_and(|ts| p.tags.iter().any(|tag| ts.contains(tag)))
                {
                    n += p.v("runtime_cost").floor_int();
                }
            }
        }
        n += self.small_a_runtime.pending_cost;
        n
    }
    pub fn small_a_uses_slot(&self, ti: usize) -> bool {
        !self.ops[ti].small_a_talents.iter().any(|p| {
            p.enabled
                && p.kind == K::MapSlot
                && self
                    .level
                    .rune_map_data
                    .as_ref()
                    .and_then(|m| m["tags"].as_array())
                    .is_some_and(|ts| {
                        ts.iter()
                            .any(|t| t.as_str().is_some_and(|t| p.tags.iter().any(|s| s == t)))
                    })
        })
    }
    pub fn small_a_deploy(&mut self, o: Uid) {
        let ti = self.world.op[o as usize].as_ref().unwrap().template as usize;
        // Summon creation does not spend a squad card's first-deploy/next-deploy benefit.
        if ti >= self.n_squad {
            return;
        }
        // [STUB RechargeToken] Initialize the ordinary device owner from the
        // same bound carry count as its summon cards, before deployment effects.
        if self.small_a_owns_devices(o) {
            let initial=self.small_a_device_plan(o)
                .and_then(|p|crate::talent_passive_tokens::carry_count(&p.text))
                .or_else(||self.passive_token_template(ti).map(|p|p.initial));
            if let Some(initial)=initial {
                self.small_a_runtime.device_stock.entry(ti).or_insert(initial);
            }
        }
        let first = self.small_a_runtime.first.insert(ti);
        self.small_a_runtime.pending_cost = 0;
        let previous = self.small_a_runtime.last_group;
        self.small_a_runtime.last_group = self.small_a_tag(o, "kazimierz");
        self.small_a_runtime.previous_group.insert(o, previous);
        for (s, op) in self.ops.iter().take(self.n_squad).enumerate() {
            for p in &op.small_a_talents {
                if p.kind == K::FirstCost
                    && self
                        .small_a_runtime
                        .tags
                        .get(&self.ops[ti].char_id)
                        .is_some_and(|ts| p.tags.iter().any(|tag| ts.contains(tag)))
                {
                    self.small_a_runtime.first_groups.insert(s);
                }
            }
        }
        for p in self.small_a_plans(o) {
            match p.kind {
                // [STUB AppearTalent] A deployment-price tradeoff retains its
                // authored stun, in addition to its pre-battle card modifiers.
                K::DeckCost if p.text.starts_with("部署费用") && p.bb.contains_key("stun") => {
                    self.literal_cc_status(o,o,"stun",p.v("stun"));
                }
                K::DeployHeal => {
                    let amount =
                        p.bb.get("value").copied().unwrap_or_else(|| {
                            self.world.stats[o as usize].atk.mul(p.v("heal_scale"))
                        });
                    for t in self.live_ops.clone() {
                        if self.world.alive[t as usize] && self.target_side_matches(o, t, 1) {
                            self.heal(o, t, amount);
                        }
                    }
                }
                // [STUB AttachListenerToTileAbility] The upgraded prose
                // explicitly seeds the deployment tile. born_range_id is a
                // string range key (0-1); its numeric blackboard value is 0.
                K::HealSeed if p.text.contains("部署时立即给所处地块播种该效果")
                    && p.bb.contains_key("born_range_id") =>
                {
                    let c = World::cell_of(self.world.pos[o as usize]);
                    self.small_a_runtime.seeded.entry(o).or_default().insert((c.row, c.col));
                }
                K::FirstSp if first => {
                    self.modify_entity_sp(o, p.v("sp"), false, "small_a_first_sp");
                }
                K::FirstAttack if first => {
                    self.small_a_buff(
                        o,
                        o,
                        "first_atk",
                        None,
                        vec![(Attr::Atk, FormulaItem::Multiplier, p.v("atk"))],
                    );
                }
                K::DeckRespawn => {
                    self.small_a_buff(
                        o,
                        o,
                        "self_atk",
                        None,
                        vec![(Attr::Atk, FormulaItem::Multiplier, p.v("atk"))],
                    );
                }
                K::DeployMelee => {
                    for t in self.live_ops.clone() {
                        if self.world.alive[t as usize]
                            && self.world.op[t as usize]
                                .as_ref()
                                .is_some_and(|c| self.ops[c.template as usize].melee)
                        {
                            self.small_a_buff(
                                o,
                                t,
                                "deploy_melee",
                                Some(p.v("duration")),
                                crate::talent_small_a::mods(&p),
                            );
                        }
                    }
                }
                K::DeployCost => {
                    if !self.live_ops.iter().any(|&t| {
                        t != o && self.world.alive[t as usize] && self.small_a_near(o, t, false)
                    }) {
                        self.cost = (self.cost + p.v("cost").floor_int()).min(self.max_cost_ceil);
                    }
                }
                K::DeployTrue => {
                    for t in self.live_hostiles() {
                        if self.world.alive[t as usize] && self.small_a_near(o, t, false) {
                            for _ in 0..if previous { 2 } else { 1 } {
                                self.deal_damage(
                                    o,
                                    t,
                                    self.world.stats[o as usize].atk.mul(p.v("atk_scale")),
                                    DamageType::True,
                                    Fp::ZERO,
                                    Fp::ZERO,
                                );
                            }
                            self.literal_cc_status(o, t, "stun", p.v("stun"));
                        }
                    }
                }
                K::DeployFlash => {
                    // 假设：未写明的闪光弹溅射半径采用一格邻域圆。
                    if let Some(t) = self.select_operator_targets(o, 1).first().copied() {
                        for e in
                            self.literal_cc_near(self.world.pos[t as usize], Fp::from_data(1.2))
                        {
                            self.literal_cc_status(o, e, "stun", p.v("stun"));
                        }
                    }
                }
                _ => {}
            }
        }
        for host in self.live_ops.clone() {
            if !self.world.alive[host as usize] {
                continue;
            }
            for p in self.small_a_plans(host) {
                if p.kind == K::SnowEye && self.small_a_eye_eligible(host, ti) {
                    self.modify_entity_sp(o, p.v("sp"), false, "small_a_eye_sp");
                    self.small_a_runtime
                        .eye_respawn
                        .insert(o, p.v("respawn_time"));
                }
            }
        }
        self.tick_small_a();
    }
    pub fn small_a_buff(
        &mut self,
        o: Uid,
        t: Uid,
        k: &str,
        life: Option<Fp>,
        mods: Mods,
    ) -> Option<u32> {
        self.small_a_buff_bound(o, t, k, life, mods, None)
    }
    fn small_a_buff_bound(&mut self, o: Uid, t: Uid, k: &str, life: Option<Fp>, mods: Mods,
        binding: Option<EffectBinding>) -> Option<u32> {
        let mut spec = BuffSpec::simple(format!("small_a:{k}:{o}"), SourceKind::Talent, life, mods);
        spec.evidence = binding;
        if k == "substitute" && self.small_a_plans_iter(o).any(|p| p.kind == K::DollAura) {
            spec.abnormal = crate::buff::ABN_DISARMED;
            spec.native_abnormal_flags = Ok(1 << 11);
        }

        if k.strip_prefix("held:")
            .and_then(|i| i.parse::<usize>().ok())
            .and_then(|i| self.small_a_plans(o).get(i).cloned())
            .is_some_and(|p| p.kind == K::Kjerag)
        {
            spec.abnormal_immune = crate::buff::ABN_FROZEN;
            spec.native_abnormal_immune = Ok(1 << 16);
        }
        let spec = self.buffs.register(spec);
        self.add_buff(spec, t, Some(o))
    }
    pub fn tick_small_a(&mut self) {
        self.small_a_publish_cards();
        self.small_a_periodic();
        self.small_a_timers();
        self.small_a_devices_tick();
        self.small_a_dust_tick();
        let mut desired = BTreeMap::new();
        let mut bindings = BTreeMap::new();
        let sources = self.live_ops.clone();
        for o in sources {
            if !self.world.alive[o as usize] {
                continue;
            }
            for (i, p) in self.small_a_plans(o).into_iter().enumerate() {
                let mut mods = vec![];
                match p.kind {
                    K::HealSeed => {
                        for &t in &self.live_ops {
                            let c = World::cell_of(self.world.pos[t as usize]);
                            if self.world.alive[t as usize]
                                && self
                                    .small_a_runtime
                                    .seeded
                                    .get(&o)
                                    .is_some_and(|set| set.contains(&(c.row, c.col)))
                            {
                                desired.insert(
                                    (o, i, t),
                                    vec![(
                                        Attr::HpRecoveryPerSec,
                                        FormulaItem::Addition,
                                        p.v("hp_recovery_per_sec"),
                                    )],
                                );
                            }
                        }
                    }
                    K::Dust if !self.small_a_dust_delegated(o) && !self.support_kind(o,crate::trait_support::Kind::Bard) => {
                        let ratio =
                            p.bb.get("trait@attack@atk_to_hp_recovery_ratio")
                                .or_else(|| p.bb.get("trait@heal_scale"))
                                .copied()
                                .expect("bard healing trait");
                        for &t in &self.live_ops {
                            if self.world.alive[t as usize] && self.multi_target_in_range(o, t) {
                                let scale = self.small_a_dust_boost(o, t);
                                desired.insert(
                                    (o, i, t),
                                    vec![(
                                        Attr::HpRecoveryPerSec,
                                        FormulaItem::Addition,
                                        self.world.stats[o as usize].atk.mul(ratio).mul(scale),
                                    )],
                                );
                            }
                        }
                    }
                    K::Mana if self.skill_state(o).is_some_and(|s| s.sp > Fp::ZERO) => {
                        mods.push((Attr::Atk, FormulaItem::Multiplier, p.v("atk")))
                    }
                    K::PhysicalMode => {
                        self.small_a_physical_mode(o, &p);
                        if self.small_a_active(o) {
                            mods.push((Attr::Atk, FormulaItem::Multiplier, p.v("atk")));
                        }
                    }
                    K::DollAura if self.small_a_runtime.dolls.contains_key(&o) => {
                        for &t in &self.live_hostiles() {
                            if self.world.alive[t as usize] && self.small_a_near(o, t, true) {
                                desired.insert(
                                    (o, i, t),
                                    vec![(
                                        Attr::MoveSpeed,
                                        FormulaItem::Multiplier,
                                        p.v("move_speed"),
                                    )],
                                );
                            }
                        }
                    }
                    K::RoadSpeed => {
                        for &t in self.live_ops.iter().chain(self.live_hostiles().iter()) {
                            if !self.world.alive[t as usize] {
                                continue;
                            }
                            let ally = self.world.side[t as usize] == self.world.side[o as usize];
                            let key = if ally {
                                "attack_speed_ally"
                            } else {
                                "attack_speed_enemy"
                            };
                            let extra = if ally {
                                "attack_speed_ally_extra"
                            } else {
                                "attack_speed_enemy_extra"
                            };
                            let v = p.v(key)
                                + if self.small_a_long_road(t, p.v("cnt").floor_int() as i32) {
                                    p.v(extra)
                                } else {
                                    Fp::ZERO
                                };
                            desired.insert(
                                (o, i, t),
                                vec![(Attr::AttackSpeed, FormulaItem::Addition, v)],
                            );
                        }
                    }
                    K::Kjerag => {
                        let scale = if self.small_a_age(o) >= p.v("interval") {
                            Fp::from_int(2)
                        } else {
                            Fp::ONE
                        };
                        for &t in &self.live_ops {
                            if self.world.alive[t as usize] && self.small_a_tag(t, "kjerag") {
                                desired.insert(
                                    (o, i, t),
                                    vec![
                                        (Attr::Def, FormulaItem::Addition, p.v("def").mul(scale)),
                                        (
                                            Attr::HpRecoveryPerSecByMaxHpRatio,
                                            FormulaItem::Addition,
                                            p.v("hp_recovery_per_sec_by_max_hp_ratio").mul(scale),
                                        ),
                                    ],
                                );
                            }
                        }
                    }
                    K::DelayedAmmo if self.small_a_age(o) >= p.v("interval") => {
                        mods.push((Attr::Atk, FormulaItem::Multiplier, p.v("atk")))
                    }
                    K::WaterSpeed => {
                        mods.push((
                            Attr::AttackSpeed,
                            FormulaItem::Addition,
                            p.v("chen2_t_2[common].attack_speed")
                                + if self.small_a_water() {
                                    p.v("chen2_t_2[map].attack_speed")
                                } else {
                                    Fp::ZERO
                                },
                        ));
                    }
                    K::WaterAttack => {
                        mods.push((
                            Attr::Atk,
                            FormulaItem::Multiplier,
                            p.v("ceylon_t_1[common].atk")
                                + if self.small_a_water() {
                                    p.v("celyon_t_1[map].atk")
                                } else {
                                    Fp::ZERO
                                },
                        ));
                    }
                    K::GroundAttack => {
                        let c = World::cell_of(self.world.pos[o as usize]);
                        let all = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().all(|(r, k)| {
                            let r = c.row + r;
                            let k = c.col + k;
                            r >= 0
                                && k >= 0
                                && r < self.level.height
                                && k < self.level.width
                                && self.level.tiles[(r * self.level.width + k) as usize].height_type
                                    == 0
                        });
                        if let Some(mut b) = self.talent_effect_binding(o, &p.candidate, "AdjacentTileToggleChecker") {
                            b.condition = Some(EffectCondition::flag("four_adjacent_ground_tiles", all));
                            b.attributes.push(AttributeBinding { attribute: Attr::Atk, formula: FormulaItem::Multiplier,
                                keys: vec!["atk".into(), "ashlok_t_1.atk".into()], operation: AttributeOperation::Replace });
                            bindings.insert((o, i, o), b);
                        }
                        mods.push((
                            Attr::Atk,
                            FormulaItem::Multiplier,
                            p.v(if all { "ashlok_t_1.atk" } else { "atk" }),
                        ));
                    }
                    K::IsolatedRegen => {
                        let alone = !self.live_ops.iter().any(|&t| {
                            t != o && self.world.alive[t as usize] && self.small_a_near(o, t, true)
                        });
                        mods.push((
                            Attr::HpRecoveryPerSecByMaxHpRatio,
                            FormulaItem::Addition,
                            p.v(if alone {
                                "kirara_t_2.hp_recovery_per_sec_by_max_hp_ratio"
                            } else {
                                "hp_recovery_per_sec_by_max_hp_ratio"
                            }),
                        ));
                    }
                    K::BlockStats => {
                        if !self.world.blocked_by.iter().any(|b| *b == Some(o)) {
                            mods.push((
                                Attr::AttackSpeed,
                                FormulaItem::Addition,
                                p.v("attack_speed"),
                            ));
                        } else {
                            mods.push((Attr::Atk, FormulaItem::Multiplier, p.v("atk")));
                        }
                    }
                    K::SkillRegen if self.small_a_active(o) => mods.push((
                        Attr::HpRecoveryPerSecByMaxHpRatio,
                        FormulaItem::Addition,
                        p.v("hp_recovery_per_sec_by_max_hp_ratio"),
                    )),
                    K::SkillUntargetable if self.small_a_active(o) => {
                        mods.push((Attr::TauntLevel, FormulaItem::Addition, p.v("taunt_level")))
                    }
                    K::CostDefense => {
                        for &t in &self.live_ops {
                            if self.world.alive[t as usize]
                                && self.world.op[t as usize].as_ref().is_some_and(|c| {
                                    self.ops[c.template as usize].cost
                                        <= p.v("cond.cost").floor_int()
                                })
                            {
                                desired.insert(
                                    (o, i, t),
                                    vec![(Attr::Def, FormulaItem::Multiplier, p.v("def"))],
                                );
                            }
                        }
                    }
                    K::DeployBomb
                        if self.small_a_age(o) >= p.v("interval")
                            && !self.small_a_runtime.bombed.contains(&o) =>
                    {
                        self.small_a_runtime.bombed.insert(o);
                        for t in self.live_hostiles() {
                            if self.world.alive[t as usize] && self.small_a_near(o, t, true) {
                                self.small_a_runtime_bomb(o, t, &p);
                            }
                        }
                        self.finish_unit_code(
                            o,
                            None,
                            "small_a_self_exit",
                            crate::world::finish::SILENT_WITHDRAW,
                        );
                    }
                    _ => {}
                }
                if !mods.is_empty() {
                    desired.insert((o, i, o), mods);
                }
            }
        }
        let old = std::mem::take(&mut self.small_a_runtime.held);
        for (key, (b, m)) in old {
            if desired.get(&key) == Some(&m) && !self.buffs.insts[b as usize].finished {
                self.small_a_runtime.held.insert(key, (b, m));
            } else {
                self.remove_buff(b, "small_a_end");
            }
        }
        for (key, m) in desired {
            if !self.small_a_runtime.held.contains_key(&key) {
                if let Some(b) =
                    self.small_a_buff_bound(key.0, key.2, &format!("held:{}", key.1), None, m.clone(), bindings.remove(&key))
                {
                    self.small_a_runtime.held.insert(key, (b, m));
                }
            }
        }
        for o in self.live_ops.clone() {
            if self.world.alive[o as usize] {
                for p in self.small_a_plans(o) {
                    if p.kind == K::PhysicalMode {
                        self.small_a_physical_mode(o, &p);
                    }
                }
            }
        }
    }
    fn small_a_runtime_bomb(&mut self, o: Uid, t: Uid, p: &Plan) {
        self.deal_damage(
            o,
            t,
            self.world.stats[o as usize]
                .atk
                .mul(p.v("damage_by_atk_scale")),
            DamageType::Physical,
            Fp::ZERO,
            Fp::ZERO,
        );
        // 假设：爆炸先造成说明中的400%伤害，随后附加脆弱。
        let s = BuffSpec::simple(
            format!("small_a_bomb:{o}"),
            SourceKind::Talent,
            Some(p.v("weak[limit]")),
            vec![],
        );
        self.small_a_runtime.fragile.insert(
            t,
            (self.play_time + p.v("weak[limit]"), p.v("damage_scale")),
        );
        let id = self.buffs.register(s);
        self.add_buff(id, t, Some(o));
    }
    pub fn small_a_depart(&mut self, o: Uid, code: u8) {
        self.small_a_runtime.random_damage_count.remove(&o);
        self.small_a_runtime.delayed_random.retain(|v|v.0!=o);
        if let Some(c) = self.world.op[o as usize].as_ref() {
            let ti = c.template as usize;
            if self.small_a_plans_iter(o).any(|p| p.kind == K::Mana) {
                let mana = self.skill_state(o).map_or(Fp::ZERO, |s| s.sp);
                self.small_a_runtime
                    .off_mana
                    .insert(ti, (mana, self.play_time));
            }
        }

        if code == crate::world::finish::WITHDRAW {
            for p in self.small_a_plans(o) {
                if p.kind == K::RetreatCost {
                    self.small_a_runtime.pending_cost += p.v("value").floor_int();
                }
            }
        }
        self.tick_small_a();
    }
    pub fn small_a_heal_scale(&self, t: Uid) -> Fp {
        let mut scale = Fp::ONE;
        for op in self.ops.iter().take(self.n_squad) {
            for p in &op.small_a_talents {
                if !p.enabled {
                    continue;
                }
                if p.kind == K::CostHeal
                    && self.world.op[t as usize].as_ref().is_some_and(|c| {
                        self.ops[c.template as usize].cost <= p.v("cost").floor_int()
                    })
                {
                    scale = scale.max(p.v("heal_scale"));
                }
            }
        }
        for &o in &self.live_ops {
            if !self.world.alive[o as usize] {
                continue;
            }
            for p in self.small_a_plans_iter(o) {
                if p.kind == K::HighestHeal {
                    let target = self
                        .live_ops
                        .iter()
                        .copied()
                        .filter(|&t| {
                            self.world.alive[t as usize] && self.multi_target_in_range(o, t)
                        })
                        .max_by_key(|&t| self.world.stats[t as usize].max_hp);
                    if target == Some(t) {
                        scale = scale.max(p.v("heal_scale"));
                    }
                }
            }
        }
        scale
    }
    pub fn small_a_evade(&mut self, src: Uid, t: Uid, dtype: DamageType) -> bool {
        for p in self.small_a_plans(t) {
            if p.kind == K::SkillRegen
                && self.small_a_active(t)
                && dtype == DamageType::Physical
                && self.world.enemy[src as usize].is_some_and(|e| {
                    self.level.enemies[e.template as usize].range_radius <= Fp::ONE
                })
                && self.roll(p.v("prob"))
            {
                return true;
            }
        }
        false
    }
    pub fn small_a_damage_scale(&self, t: Uid) -> Fp {
        let bubble = self
            .small_a_runtime
            .bubbles
            .get(&t)
            .filter(|(_, end)| end.is_none_or(|end| end > self.play_time))
            .and_then(|(o, _)| {
                self.small_a_plans(*o)
                    .into_iter()
                    .find(|p| p.kind == K::Bubble)
            })
            .map_or(Fp::ZERO, |p| p.v("damage_resistance"));
        (Fp::ONE
            - self
                .small_a_runtime
                .protected
                .get(&t)
                .copied()
                .unwrap_or(Fp::ZERO)
                .max(bubble))
        .mul(
            self.small_a_runtime
                .fragile
                .get(&t)
                .filter(|(end, _)| *end > self.play_time)
                .map_or(Fp::ONE, |(_, v)| *v),
        )
    }
    pub fn small_a_unavoidable(&self, o: Uid) -> bool {
        self.small_a_active(o)
            && self
                .small_a_plans_iter(o)
                .any(|p| p.kind == K::SkillUntargetable)
    }
}

impl<S: Sink> Battle<S> {
    /// [STUB ProbAdditionNextAtkTalent/ProbReplaceNextAtkTalent] One snapshot RNG roll per attack, before its packets.
    pub fn small_a_before_spell(&mut self, o: Uid, targets: &[Uid], heal: bool) -> u32 {
        self.small_a_runtime.proc.remove(&o);
        if heal {
            return 1;
        }
        let mut times = 1;
        for p in self.small_a_plans(o) {
            match p.kind {
                K::ProcIgnore => {
                    if self.roll(p.v("prob")) {
                        self.small_a_runtime
                            .proc
                            .insert(o, (Fp::ONE, Fp::ONE, None));
                    }
                }
                K::ProcBoost => {
                    let prob = if p.bb.contains_key("prob1") {
                        p.v(if self.small_a_active(o) {
                            "prob2"
                        } else {
                            "prob1"
                        })
                    } else {
                        p.v("prob")
                    };
                    if self.small_a_active(o)
                        && p.text.contains("技能释放时")
                        && self.small_a_runtime.skill_proc.contains_key(&o)
                    {
                        let scale = self.small_a_runtime.skill_proc[&o];
                        self.small_a_runtime.proc.insert(o, (scale, Fp::ZERO, None));
                    } else if self.roll(prob) {
                        let scale =
                            p.bb.get("atk_scale")
                                .copied()
                                .unwrap_or_else(|| Fp::ONE + p.v("atk"));
                        self.small_a_runtime
                            .proc
                            .insert(o, (scale, Fp::ZERO, p.bb.get("stun").copied()));
                    }
                }
                K::ProcDouble => {
                    let extra = if self.small_a_active(o) {
                        Fp::from_int(*self.small_a_runtime.consumed.get(&o).unwrap_or(&0) as i64)
                            .mul(p.bb.get("prob_add").copied().unwrap_or(Fp::ZERO))
                    } else {
                        Fp::ZERO
                    };
                    if self.roll((p.v("prob") + extra).min(Fp::ONE)) {
                        times *= 2;
                    }
                }
                K::ProcRandom if p.bb.contains_key("attack@prob1") => {},
                K::ProcRandom if !p.bb.contains_key("prob") => {
                    // A7: haak_t_1 (char_225_haak), the PassiveAttachmentAbility
                    // additive active buff put on every attack: ON_BUFF_START
                    // FinishBuffsById haak_t_atk, then RandomCreateBuff over its
                    // four `_datas` (weight 1.0 each, authored order):
                    // haak_t_atk on BUFF_SOURCE (AtkScaleUp atk_scale for this
                    // attack), sluggish / stun (loadFromDB) on BUFF_OWNER,
                    // haak_t_heal on BUFF_SOURCE (hp_ratio). Not a prob-gated
                    // pick: before this arm the `prob` read panicked.
                    let t = targets.first().copied();
                    match self.roll_index(4) {
                        0 => {
                            self.small_a_runtime.proc.insert(o, (p.v("atk_scale"), Fp::ZERO, None));
                        }
                        1 => {
                            if let Some(t) = t {
                                self.literal_cc_status(o, t, "sluggish", p.v("sluggish"));
                            }
                        }
                        2 => {
                            if let Some(t) = t {
                                self.literal_cc_status(o, t, "stun", p.v("stun"));
                            }
                        }
                        _ => {
                            let amount = self.world.stats[o as usize].max_hp.mul(p.v("hp_ratio"));
                            self.heal(o, o, amount);
                        }
                    }
                }
                K::ProcRandom => {
                    if self.roll(p.v("prob")) {
                        // [STUB AbilityRandomGroup] Module text scales every successful outcome.
                        let scale=p.bb.get("atk_scale").copied().unwrap_or(Fp::ONE);
                        self.small_a_runtime.proc.insert(o,(scale,Fp::ZERO,None));
                        // 假设：未写明三种效果权重，等概率选择。
                        match self.roll_index(3) {
                            0 => times *= 2,
                            1 => {
                                self.small_a_runtime
                                    .proc
                                    .insert(o, (scale, Fp::ZERO, Some(p.v("stun"))));
                            }
                            _ => {
                                self.small_a_runtime
                                    .proc
                                    .insert(o, (scale, p.v("def_penetrate"), None));
                            }
                        }
                    }
                }
                K::AttackStacks => {
                    if let Some(&t) = targets.first() {
                        let (old, n, b) = self
                            .small_a_runtime
                            .stacks
                            .remove(&o)
                            .unwrap_or((t, 0, None));
                        if let Some(b) = b {
                            self.remove_buff(b, "small_a_change_target");
                        }
                        let count = if old == t { n + 1 } else { 1 }
                            .min(p.v("max_stack_cnt").floor_int() as u32);
                        let id = self.small_a_buff(
                            o,
                            o,
                            "same_target",
                            None,
                            vec![(
                                Attr::Atk,
                                FormulaItem::Multiplier,
                                p.v("atk").mul(Fp::from_int(count as i64)),
                            )],
                        );
                        self.small_a_runtime.stacks.insert(o, (t, count, id));
                    }
                }
                _ => {}
            }
        }
        times
    }
    pub fn small_a_penetration(&self, o: Uid, ty: DamageType, normal: bool) -> Fp {
        if ty != DamageType::Physical || !normal {
            return Fp::ZERO;
        }
        self.small_a_runtime.proc.get(&o).map_or(Fp::ZERO, |p| p.1)
    }
    pub fn small_a_after_spell(&mut self, o: Uid, targets: &[Uid], heal: bool) {
        if heal {
            return;
        }
        for p in self.small_a_plans(o) {
            let atk = self.world.stats[o as usize].atk;
            match p.kind {
                // [STUB AbilityRandomGroup/PassiveBuffAbility] Four authored weighted
                // delayed outcomes are distinct from the three-outcome proc.
                K::ProcRandom if p.bb.contains_key("attack@prob1") => {
                    if self.small_a_runtime.random_damage_count.get(&o).copied().unwrap_or(0)>=3 {continue;}
                    let Some(&target)=targets.first()else{continue;};
                    let roll=Fp::from_data(self.rng.next_f64());self.rng_rolls+=1;
                    let mut sum=Fp::ZERO;let mut choice=3;
                    for (i,key) in ["attack@prob1","attack@prob2","attack@prob3","attack@prob4"].into_iter().enumerate(){sum+=p.v(key);if roll<sum{choice=i;break;}}
                    // Delay is the existing explosion projectile's one second.
                    if choice<3{self.small_a_runtime.delayed_random.push((o,target,choice,self.play_time+Fp::ONE,atk.mul(p.v("attack@bomb_scale")),p.v("attack@sleep"),p.v("attack@stun")));}
                }
                K::ExtraRandom => {
                    if self.roll(p.v("prob")) {
                        let ts = self.select_operator_targets(o, usize::MAX);
                        if !ts.is_empty() {
                            let t = ts[self.roll_index(ts.len())];
                            self.deal_damage(
                                o,
                                t,
                                atk.mul(p.v("atk_scale")),
                                DamageType::Magical,
                                Fp::ZERO,
                                Fp::ZERO,
                            );
                            self.literal_cc_status(o, t, "sluggish", p.v("sluggish"));
                        }
                    }
                }
                K::ExtraLowest => {
                    if self.mode54_lowest_supplied_by_skill(o){continue;}
                    let mut lowest=targets.iter().copied().filter(|&t|self.world.alive[t as usize]).collect::<Vec<_>>();
                    lowest.sort_by_key(|&t|(self.world.hp[t as usize],t));
                    for t in lowest.into_iter().take(self.mode54_lowest_count(o,p.bb.get("attack@max_target").map_or(1,|v|v.floor_int().max(1)as usize))) {
                        self.deal_damage(
                            o,
                            t,
                            atk.mul(p.v("attack@mizuki_t_1.atk_scale")),
                            DamageType::Magical,
                            Fp::ZERO,
                            Fp::ZERO,
                        );
                        self.mode54_lowest_hit(o,t);
                    }
                }
                K::ExtraLight => {
                    for &t in targets {
                        if self.world.alive[t as usize] {
                            let light =
                                self.effective_enemy_mass(t) <= p.v("mass_level").floor_int();
                            self.deal_damage(
                                o,
                                t,
                                atk.mul(p.v(if light {
                                    "atk_scale_hi"
                                } else {
                                    "atk_scale_lo"
                                })),
                                DamageType::Magical,
                                Fp::ZERO,
                                Fp::ZERO,
                            );
                        }
                    }
                }

                _ => {}
            }
        }
    }
    /// [STUB PassiveAttachmentAbility/ApplyCacheAtkDamageFromBuff] Cache attack damage and start the authored DOT life.
    pub fn small_a_after_damage(&mut self, o: Uid, t: Uid, normal: bool) {
        if !normal {
            return;
        }
        for p in self.small_a_plans(o) {
            match p.kind {
                K::WindowRes if self.small_a_age(o) < p.v("duration") => {
                    if let Some((b, _)) = self.small_a_runtime.res_buffs.remove(&(o, t)) {
                        self.remove_buff(b, "small_a_res_refresh");
                    }
                    if let Some(b) = self.small_a_buff(
                        o,
                        t,
                        "window_res",
                        Some(p.v("buff_duration")),
                        vec![(
                            Attr::MagicResistance,
                            FormulaItem::Multiplier,
                            p.v("magic_resistance"),
                        )],
                    ) {
                        self.small_a_runtime
                            .res_buffs
                            .insert((o, t), (b, self.play_time + p.v("buff_duration")));
                    }
                }
                K::OutsideStun => {
                    let c = self.world.op[o as usize].as_ref().unwrap();
                    let origin = World::cell_of(self.world.pos[o as usize]);
                    let cell = World::cell_of(self.world.pos[t as usize]);
                    let inside = self.ops[c.template as usize].range.iter().any(|&(r, k)| {
                        let (r, k) = super::deploy::rotate(r, k, c.range_dir);
                        cell.row == origin.row + r && cell.col == origin.col + k
                    });
                    if !inside && self.roll(p.v("buff_prob")) {
                        self.literal_cc_status(o, t, "stun", p.v("stun"));
                    }
                }
                K::TraitSlow => {
                    self.literal_cc_status(
                        o,
                        t,
                        "sluggish",
                        p.v("sluggish")
                            + p.bb
                                .get("trait@sluggish")
                                .copied()
                                .unwrap_or(Fp::from_data(0.8)),
                    );
                }
                K::DotBleed if self.world.blocked_by[t as usize].is_none() => {
                    let value = self.world.stats[o as usize].atk.mul(p.v("atk_scale"));
                    self.small_a_runtime.dots.insert(
                        (o, t, p.kind),
                        (
                            self.play_time + p.v("duration"),
                            self.play_time + Fp::ONE,
                            value,
                        ),
                    );
                }
                K::DotFlat => {
                    let sea = self.world.unit_meta[t as usize]
                        .filter_tags
                        .iter()
                        .any(|x| x.eq_ignore_ascii_case("seamonster"));
                    let value = p.v(if sea { "damage_seamonster" } else { "damage" });
                    self.small_a_runtime.dots.insert(
                        (o, t, p.kind),
                        (
                            self.play_time + p.v("duration"),
                            self.play_time + p.v("interval"),
                            value,
                        ),
                    );
                }
                K::DotElement if self.small_a_runtime.seen.insert((o, t)) => {
                    let value = self.world.stats[o as usize]
                        .atk
                        .mul(p.v("attack@ep_damage_ratio_talent"));
                    self.small_a_runtime.dots.insert(
                        (o, t, p.kind),
                        (
                            self.play_time + p.v("attack@dmg_duration"),
                            self.play_time + Fp::ONE,
                            value,
                        ),
                    );
                }
                _ => {}
            }
        }
    }
    /// [STUB AttachListenerToTileAbility/Talent] Ordinary healing creates the written barrier or seeded tiles.
    pub fn small_a_on_heal(&mut self, o: Uid, t: Uid) {
        for p in self.small_a_plans(o) {
            match p.kind {
                K::HealShield => {
                    let value = self.world.stats[o as usize].atk.mul(p.v("attack@scale"));
                    self.grant_healing_shield(
                        o,
                        t,
                        value,
                        value,
                        p.v("attack@shield_duration"),
                        None,
                    );
                }
                K::HealSeed => {
                    let c = World::cell_of(self.world.pos[t as usize]);
                    let set = self.small_a_runtime.seeded.entry(o).or_default();
                    for (r, k) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                        set.insert((c.row + r, c.col + k));
                    }
                }
                _ => {}
            }
        }
    }
    pub fn small_a_prepare_skill(&mut self, o: Uid) {
        self.small_a_runtime.consumed.remove(&o);
        self.small_a_runtime.charged.remove(&o);
        if self.small_a_plans_iter(o).any(|p| p.kind == K::SkillHeal) {
            if let Some(s) = self.skill_state(o) {
                let cost = self.ops[s.def as usize].skill.as_ref().unwrap().sp_cost;
                if s.sp + cost.mul(Fp::from_int(s.charges as i64)) >= cost.mul(Fp::from_int(2)) {
                    self.small_a_runtime.charged.insert(o);
                }
            }
        }
    }
    pub fn small_a_skill_started(&mut self, o: Uid) {
        for p in self.small_a_plans(o) {
            match p.kind {
                K::ProcBoost if p.text.contains("技能释放时") => {
                    let scale = if self.roll(p.v("prob")) {
                        Fp::ONE + p.v("atk")
                    } else {
                        Fp::ONE
                    };
                    self.small_a_runtime.skill_proc.insert(o, scale);
                }
                K::SkillHeal => {
                    self.heal(
                        o,
                        o,
                        self.world.stats[o as usize].max_hp.mul(p.v(
                            if self.small_a_runtime.charged.contains(&o) {
                                "billro_t_1[enhance].heal_scale"
                            } else {
                                "heal_scale"
                            },
                        )),
                    );
                }
                K::SkillCold => {
                    if let Some(t) = self.select_operator_targets(o, 1).first().copied() {
                        self.deal_damage(
                            o,
                            t,
                            self.world.stats[o as usize].atk.mul(p.v("atk_scale")),
                            DamageType::Physical,
                            Fp::ZERO,
                            Fp::ZERO,
                        );
                        self.literal_cc_status(o, t, "cold", p.v("cold"));
                    }
                }
                _ => {}
            }
        }
    }
    pub fn small_a_killed(&mut self, t: Uid) {
        if self.world.enemy[t as usize].is_none() {
            return;
        }
        for o in self.live_ops.clone() {
            if !self.world.alive[o as usize] || !self.multi_target_in_range(o, t) {
                continue;
            }
            for p in self.small_a_plans(o) {
                if p.kind == K::DeathSp {
                    self.modify_entity_sp(o, p.v("bldsk_t_1[self].sp"), false, "small_a_death_sp");
                    let allies: Vec<_> = self
                        .live_ops
                        .iter()
                        .copied()
                        .filter(|&a| {
                            a != o
                                && self.world.alive[a as usize]
                                && self.multi_target_in_range(o, a)
                        })
                        .collect();
                    if !allies.is_empty() {
                        let a = allies[self.roll_index(allies.len())];
                        self.modify_entity_sp(
                            a,
                            p.v("bldsk_t_1[rand].sp"),
                            false,
                            "small_a_random_sp",
                        );
                    }
                }
            }
        }
    }
    pub fn small_a_ammo_consumed(&mut self, o: Uid, n: u32) {
        *self.small_a_runtime.consumed.entry(o).or_default() += n;
    }
    fn small_a_periodic(&mut self) {
        let now = self.play_time;
        let pending=std::mem::take(&mut self.small_a_runtime.delayed_random);
        for (o,t,choice,at,atk,sleep,stun) in pending{
            if !self.world.alive[o as usize]||!self.world.alive[t as usize]||self.small_a_runtime.random_damage_count.get(&o).copied().unwrap_or(0)>=3{continue;}
            if at>now{self.small_a_runtime.delayed_random.push((o,t,choice,at,atk,sleep,stun));continue;}
            match choice{
                0=>{*self.small_a_runtime.random_damage_count.entry(o).or_default()+=1;self.deal_buff_damage(o,t,atk,DamageType::Physical);},
                1=>{self.literal_cc_status(o,t,"sleep",sleep);},
                2=>{self.literal_cc_status(o,t,"stun",stun);},
                _=>unreachable!(),
            }
        }
        let mut due = vec![];
        self.small_a_runtime.dots.retain(|&(o, t, k), v| {
            if !self.world.alive[t as usize] {
                return false;
            }
            while v.1 <= now && v.1 <= v.0 {
                due.push((o, t, k, v.2));
                v.1 += Fp::ONE;
            }
            now < v.0
        });
        for (o, t, k, value) in due {
            if self.world.alive[t as usize] {
                if k == K::DotElement {
                    self.element_add(o, t, 3, value, Fp::ONE);
                } else {
                    self.deal_buff_damage(o, t, value, DamageType::Magical);
                }
            }
        }
        self.small_a_runtime.protected.clear();
        for o in self.live_ops.clone() {
            if !self.world.alive[o as usize] {
                continue;
            }
            for p in self.small_a_plans(o) {
                if p.kind == K::HealSeed {
                    for t in self.live_ops.clone() {
                        let c = World::cell_of(self.world.pos[t as usize]);
                        if self.world.alive[t as usize]
                            && self
                                .small_a_runtime
                                .seeded
                                .get(&o)
                                .is_some_and(|set| set.contains(&(c.row, c.col)))
                        {
                            let v = self.small_a_runtime.protected.entry(t).or_default();
                            *v = (*v).max(p.v("damage_resistance"));
                        }
                    }
                }
            }
        }
    }
}

impl<S: Sink> Battle<S> {
    pub fn small_a_proc_scale(&self, o: Uid) -> Fp {
        let value = self.small_a_runtime.proc.get(&o).map_or(Fp::ONE, |p| p.0);
        if self.small_a_active(o) {
            value.mul(
                self.small_a_plans_iter(o)
                    .find(|p| p.kind == K::Lightning)
                    .map_or(Fp::ONE, |p| p.v("atk_scale[skill_up]")),
            )
        } else {
            value
        }
    }
    pub fn small_a_proc_cc(&mut self, o: Uid) -> Vec<u32> {
        let mut specs = vec![];
        if let Some((_, _, Some(life))) = self.small_a_runtime.proc.get(&o).copied() {
            let mut s =
                BuffSpec::simple("small_a_proc_stun", SourceKind::Talent, Some(life), vec![]);
            s.abnormal = crate::buff::ABN_STUNNED;
            s.native_abnormal_flags = Ok(1);
            s.status_resistable = true;
            specs.push(self.buffs.register(s));
        }
        if self.small_a_runtime.proc.contains_key(&o) {
            for p in self.small_a_plans(o) {
                if p.kind == K::ProcBoost && p.bb.contains_key("duration") {
                    let mut s = BuffSpec::simple(
                        format!("small_a_proc_debuff:{o}"),
                        SourceKind::Talent,
                        Some(p.v("duration")),
                        vec![(Attr::Atk, FormulaItem::Multiplier, p.v("atk"))],
                    );
                    s.override_type = crate::buff::OverrideType::Extend;
                    specs.push(self.buffs.register(s));
                }
            }
        }
        specs
    }
}

impl<S: Sink> Battle<S> {
    pub fn small_a_skill_damage_atk(&self, o: Uid, a: Fp, normal: bool) -> Fp {
        if normal {
            a
        } else {
            a.mul(
                self.small_a_runtime
                    .skill_proc
                    .get(&o)
                    .copied()
                    .unwrap_or(Fp::ONE),
            )
        }
    }
    pub fn small_a_weightless(&self, t: Uid) -> bool {
        self.live_ops.iter().copied().any(|o| {
            self.world.alive[o as usize]
                && self.changeable_motion_mode(o) == 1
                && self.multi_target_in_range(o, t)
                && self
                    .small_a_plans_iter(o)
                    .any(|p| p.kind == K::ExtraLight)
        })
    }
    pub(crate) fn small_a_weightless_sources(&self,t:Uid)->Vec<Uid>{
        self.live_ops.iter().copied().filter(|&o|self.world.alive[o as usize]&&self.changeable_motion_mode(o)==1&&self.multi_target_in_range(o,t)&&self.small_a_plans_iter(o).any(|p|p.kind==K::ExtraLight)).collect()
    }
}

impl<S: Sink> Battle<S> {
    /// [STUB Thorn2CardTalent] Count a straight continuous passable road through the recipient's tile.
    pub fn small_a_long_road(&self, t: Uid, need: i32) -> bool {
        let c = World::cell_of(self.world.pos[t as usize]);
        if c.row < 0 || c.col < 0 || c.row >= self.level.height || c.col >= self.level.width {
            return false;
        }
        let tile = &self.level.tiles[(c.row * self.level.width + c.col) as usize];
        if !tile.walkable() || tile.height_type != 0 {
            return false;
        }
        for (dr, dc) in [(1, 0), (0, 1)] {
            let mut n = 1;
            for sign in [-1, 1] {
                let (mut r, mut k) = (c.row + dr * sign, c.col + dc * sign);
                while r >= 0 && k >= 0 && r < self.level.height && k < self.level.width {
                    let tile = &self.level.tiles[(r * self.level.width + k) as usize];
                    if !tile.walkable() || tile.height_type != 0 {
                        break;
                    }
                    n += 1;
                    r += dr * sign;
                    k += dc * sign;
                }
            }
            if n >= need {
                return true;
            }
        }
        false
    }
    pub fn small_a_magic_pen(&self, t: Uid, ty: DamageType) -> Fp {
        if ty != DamageType::Magical || !self.world.unit_meta[t as usize].actual_character {
            return Fp::ZERO;
        }
        self.live_ops
            .iter()
            .copied()
            .filter(|&o| self.world.alive[o as usize] && self.multi_target_in_range(o, t))
            .flat_map(|o| self.small_a_plans(o))
            .filter(|p| p.kind == K::MagicPen)
            .map(|p| p.v("magic_resist_penetrate_fixed"))
            .max()
            .unwrap_or(Fp::ZERO)
    }
    pub fn small_a_ammo_bonus(&self, t: Uid) -> u32 {
        let mut bonus = 0;
        for o in self
            .live_ops
            .iter()
            .copied()
            .filter(|&o| self.world.alive[o as usize])
        {
            for p in self.small_a_plans_iter(o) {
                match p.kind {
                    K::DelayedAmmo if o == t && self.small_a_age(o) >= p.v("interval") => {
                        bonus += p.v("add_count").floor_int() as u32
                    }
                    K::DelayedAllyAmmo if self.small_a_age(o) >= p.v("duration") => {
                        if o == t {
                            bonus += p.v("self_ammo").floor_int() as u32;
                        } else if p.bb.contains_key("ally_ammo")
                            && self.small_a_runtime.chosen_ammo.get(&o) == Some(&Some(t))
                        {
                            bonus += p.v("ally_ammo").floor_int() as u32;
                        }
                    }
                    _ => {}
                }
            }
        }
        bonus
    }
    pub fn small_a_window_priority(&self, o: Uid, t: Uid) -> u8 {
        if !self
            .small_a_plans_iter(o)
            .any(|p| p.kind == K::WindowRes && self.small_a_age(o) < p.v("duration"))
        {
            return 0;
        }
        u8::from(
            self.small_a_runtime
                .res_buffs
                .get(&(o, t))
                .is_some_and(|&(b, end)| {
                    end > self.play_time && !self.buffs.insts[b as usize].finished
                }),
        )
    }
    pub fn small_a_eye_eligible(&self, o: Uid, ti: usize) -> bool {
        let host = self.world.op[o as usize].as_ref().unwrap().template as usize;
        ti == host
            || self
                .svash_eye_cost(o)
                .is_some_and(|cost| self.card_cost(ti) <= cost)
    }
    pub fn small_a_eye_order(&self, o: Uid) -> Option<Vec<Option<usize>>> {
        self.svash_deck_order(o)
    }
    pub fn small_a_respawn_period(&self, o: Uid, period: Fp) -> Fp {
        self.small_a_runtime
            .eye_respawn
            .get(&o)
            .map_or(period, |ratio| period.mul(*ratio).max(Fp::ZERO))
    }
    pub fn small_a_bubble_hit(&mut self, t: Uid, amount: Fp) {
        if amount > Fp::ZERO {
            if let Some((o, end)) = self.small_a_runtime.bubbles.get(&t).copied() {
                if end.is_none() {
                    if let Some(p) = self
                        .small_a_plans(o)
                        .into_iter()
                        .find(|p| p.kind == K::Bubble)
                    {
                        self.small_a_runtime
                            .bubbles
                            .insert(t, (o, Some(self.play_time + p.v("interval"))));
                        self.equipment_wave48_b_generic_bubble_hit(o,t,p.v("interval"));
                    }
                }
            }
        }
    }
    pub fn small_a_enemy_spawn(&mut self, t: Uid, route: usize) {
        let Some(start) = self
            .level
            .routes
            .get(route)
            .and_then(Option::as_ref)
            .map(|r| r.start)
        else {
            return;
        };
        // A summoned unit using the same route is not an entrant from its start tile.
        if World::cell_of(self.world.pos[t as usize]) != start {
            return;
        }
        for o in self.live_ops.clone() {
            if !self.world.alive[o as usize]
                || !self
                    .small_a_plans_iter(o)
                    .any(|p| p.kind == K::SpawnPalsy)
            {
                continue;
            }
            let nearest = self
                .level
                .routes
                .iter()
                .flatten()
                .map(|r| r.start)
                .min_by_key(|&cell| {
                    (
                        crate::route::distance(
                            self.world.pos[o as usize],
                            crate::route::centre(cell),
                        ),
                        cell.row,
                        cell.col,
                    )
                });
            if nearest == Some(start) {
                self.world.element[t as usize].palsy =
                    self.world.element[t as usize].palsy.saturating_add(1);
            }
        }
    }
    fn small_a_timers(&mut self) {
        let now = self.play_time;
        self.small_a_doll_tick();
        self.small_a_runtime.zones.retain(|z| z.3 > now);
        self.small_a_runtime.bubbles.retain(|&t, (o, end)| {
            self.world.alive[t as usize]
                && self.world.alive[*o as usize]
                && end.is_none_or(|end| end > now)
        });
        for o in self.live_ops.clone() {
            if !self.world.alive[o as usize] {
                continue;
            }
            for p in self.small_a_plans(o) {
                match p.kind {
                    K::DelayedAllyAmmo
                        if self.small_a_age(o) >= p.v("duration")
                            && p.bb.contains_key("ally_ammo")
                            && !self.small_a_runtime.chosen_ammo.contains_key(&o) =>
                    {
                        let ts: Vec<_> = self
                            .live_ops
                            .iter()
                            .copied()
                            .filter(|&t| {
                                t != o
                                    && self.world.alive[t as usize]
                                    && self.small_a_tag(t, "laterano")
                            })
                            .collect();
                        let pick = if ts.is_empty() {
                            None
                        } else {
                            Some(ts[self.roll_index(ts.len())])
                        };
                        // 假设：20秒到点选择一次；当时没有其他拉特兰干员就不补选。
                        self.small_a_runtime.chosen_ammo.insert(o, pick);
                    }
                    K::Lightning => {
                        self.world.motion[o as usize].mode =
                            if self.small_a_active(o) { 0 } else { 1 };
                        let next = self
                            .small_a_runtime
                            .next
                            .entry((o, p.kind))
                            .or_insert(now + p.v("interval"));
                        if *next <= now {
                            *next += p.v("interval");
                            self.small_a_lightning(o, &p);
                        }
                    }
                    K::Bubble => {
                        if self.ops[self.world.op[o as usize].as_ref().unwrap().template as usize]
                            .skill
                            .as_ref()
                            .and_then(|s| s.prefab.as_ref())
                            .and_then(|p| p.other_ak.as_ref())
                            .and_then(|p| p.social.as_ref())
                            .is_some_and(|p| p.kind == crate::prefab_other_ak_social::Kind::Bubbles)
                        {
                            continue;
                        }
                        let period = self.world.attack[o as usize].as_ref().unwrap().timer.period;
                        let next = self
                            .small_a_runtime
                            .next
                            .entry((o, p.kind))
                            .or_insert(now + period);
                        if *next <= now {
                            *next = now + period;
                            let t = self
                                .live_ops
                                .iter()
                                .copied()
                                .filter(|&t| {
                                    self.world.alive[t as usize]
                                        && self.multi_target_in_range(o, t)
                                        && !self.small_a_runtime.bubbles.contains_key(&t)
                                })
                                .min();
                            if let Some(t) = t {
                                self.small_a_runtime.bubbles.insert(t, (o, None));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    pub fn small_a_lightning(&mut self, o: Uid, p: &Plan) {
        let op = self.world.op[o as usize].as_ref().unwrap();
        let cells: Vec<_> = (0..self.level.height * self.level.width)
            .filter(|&i| {
                op.range_bits
                    .get(i as usize / 64)
                    .is_some_and(|b| b & (1u64 << (i % 64)) != 0)
            })
            .map(|i| crate::data::Cell {
                row: i / self.level.width,
                col: i % self.level.width,
            })
            .collect();
        for cell in cells {
            // [STUB Leizi2Talent1Ability] Text states 10% per tile per second; empty tiles also draw.
            if self.roll(Fp::from_ratio(1, 10)) {
                for t in self.live_hostiles() {
                    if self.world.alive[t as usize]
                        && World::cell_of(self.world.pos[t as usize]) == cell
                    {
                        self.deal_damage(
                            o,
                            t,
                            self.world.stats[o as usize].atk.mul(p.v("atk_scale_t")),
                            DamageType::Magical,
                            Fp::ZERO,
                            Fp::ZERO,
                        );
                    }
                }
            }
        }
    }
}

impl<S: Sink> Battle<S> {
    /// [STUB WeakDamage/Protect] The glossary's fragile/protection clauses cover physical and magical packets.
    pub fn small_a_packet_scale(&self, t: Uid, ty: DamageType) -> Fp {
        if matches!(ty, DamageType::Physical | DamageType::Magical) {
            self.small_a_damage_scale(t)
                .mul(if self.small_a_runtime.dolls.contains_key(&t) {
                    self.small_a_plans_iter(t)
                        .find(|p| p.kind == K::DollGuard)
                        .map_or(Fp::ONE, |p| Fp::ONE - p.v("damage_resistance"))
                } else {
                    Fp::ONE
                })
        } else {
            Fp::ONE
        }
    }
}

impl<S: Sink> Battle<S> {
    /// [STUB Character substitute trait/ActiveBuffAbility] The shared trait supplies the 20-second carrier; each talent supplies only its stated effect.
    pub fn small_a_try_doll(&mut self, o: Uid) -> bool {
        if self.small_a_runtime.dolls.contains_key(&o) || !self.world.alive[o as usize] {
            return false;
        }
        let p = self.small_a_plans_iter(o).find(|p| matches!(p.kind, K::DollAura | K::DollGuard | K::DollBurst)).cloned();
        let trait_plan=self.summon_trait(o).filter(|p|p.kind==crate::trait_summon::Kind::Doll).cloned();
        let trait_life=trait_plan.as_ref().map(|p|p.duration);
        if p.is_none() && trait_life.is_none(){return false;}
        if let Some(b) = self.skill_state(o).and_then(|s| s.active) {
            self.remove_buff(b, "small_a_substitute_skill_end");
        }
        self.world.op_cast[o as usize] = None;
        self.world.op_skill_cast[o as usize] = None;
        let life = trait_life.unwrap_or_else(||p.as_ref().unwrap().v("trait@duration"));
        let dtype = self.world.attack[o as usize].as_ref().unwrap().damage_type;
        // [STUB Stand/PassiveBuffAbility] Both trait attributes share the
        // native MULTIPLIER chain with carry talents; restore full HP after
        // the selected Stand modifiers have rebuilt the current maximum.
        let mut mods = vec![(Attr::BlockCnt, FormulaItem::FinalScaler, Fp::ZERO)];
        if let Some(trait_plan) = trait_plan {
            mods.push((Attr::Atk, FormulaItem::Multiplier, trait_plan.doll_atk));
            mods.push((Attr::MaxHp, FormulaItem::Multiplier, trait_plan.doll_max_hp));
        }
        let b = self
            .small_a_buff(
                o,
                o,
                "substitute",
                Some(life),
                mods,
            )
            .unwrap();
        self.world.hp[o as usize] = self.world.stats[o as usize].max_hp;
        self.small_a_runtime
            .dolls
            .insert(o, (self.play_time + life, dtype, b));
        self.small_a_runtime
            .doll_next
            .insert(o, self.play_time + Fp::ONE);
        for t in self.live_hostiles() {
            if self.world.blocked_by[t as usize] == Some(o) {
                self.release_block(t);
            }
        }
        if p.as_ref().is_some_and(|p|p.kind == K::DollGuard) {
            self.world.attack[o as usize].as_mut().unwrap().damage_type = DamageType::Magical;
        }
        if p.as_ref().is_some_and(|p|p.kind == K::DollBurst) {
            let p=p.as_ref().unwrap();
            for t in self.live_hostiles() {
                if self.world.alive[t as usize] && self.small_a_near(o, t, true) {
                    self.deal_damage(
                        o,
                        t,
                        self.world.stats[o as usize].atk.mul(p.v("damage_scale")),
                        DamageType::Magical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                }
            }
        }
        self.tick_small_a();
        true
    }
    pub fn small_a_is_doll(&self, o: Uid) -> bool {
        self.small_a_runtime.dolls.contains_key(&o)
    }
    fn small_a_doll_tick(&mut self) {
        let now = self.play_time;
        let entries: Vec<_> = self
            .small_a_runtime
            .dolls
            .iter()
            .map(|(&o, &s)| (o, s))
            .collect();
        for (o, (end, dtype, b)) in entries {
            if !self.world.alive[o as usize] || now >= end {
                self.small_a_runtime.dolls.remove(&o);
                self.small_a_runtime.doll_next.remove(&o);
                if !self.buffs.insts[b as usize].finished {
                    self.remove_buff(b, "small_a_substitute_return");
                }
                if let Some(a) = self.world.attack[o as usize].as_mut() {
                    a.damage_type = dtype;
                }
                if self.world.alive[o as usize] {
                    self.world.hp[o as usize] = self.world.stats[o as usize].max_hp;
                    // [STUB ghost2_switchend] The native mode-0 check only
                    // triggers this authored alias after the body returns.
                    for helper in self.small_a_plans(o).into_iter().filter(|p|p.kind==K::DollReturnSp) {
                        self.modify_entity_sp(o,helper.v("sp"),false,"switch_recover_sp");
                    }
                }
                continue;
            }
            if let Some(p) = self
                .small_a_plans(o)
                .into_iter()
                .find(|p| p.kind == K::DollAura)
            {
                let next = self.small_a_runtime.doll_next.get_mut(&o).unwrap();
                if *next <= now {
                    *next += Fp::ONE;
                    let atk = self.world.stats[o as usize].atk.mul(p.v("atk_scale"));
                    for t in self.live_hostiles() {
                        if self.world.alive[t as usize] && self.small_a_near(o, t, true) {
                            self.deal_buff_damage(o, t, atk, DamageType::Magical);
                        }
                    }
                }
            }
        }
    }
    pub fn small_a_smoke_evade(&mut self, src: Uid, ty: DamageType, attack: bool) -> bool {
        if !attack
            || !matches!(ty, DamageType::Physical | DamageType::Magical)
            || self.changeable_motion_mode(src) != 0
        {
            return false;
        }
        let mut prob = Fp::ZERO;
        for o in self.live_ops.clone() {
            let (scale,skill_range)=self.passive_smoke_terms(o).unwrap_or((Fp::ONE,false));
            let inside=if skill_range {self.multi_target_in_range(o,src)} else {self.small_a_near(o,src,true)};
            if self.world.alive[o as usize]
                && self.small_a_active(o)
                && inside
            {
                for p in self.small_a_plans_iter(o) {
                    if p.kind == K::Smoke {
                        prob = prob.max((-p.v(if ty == DamageType::Physical {
                            "damage_hitrate_physical"
                        } else {
                            "damage_hitrate_magical"
                        })).mul(scale));
                    }
                }
            }
        }
        prob > Fp::ZERO && self.roll(prob)
    }
    pub(crate) fn small_a_owns_hitrate(&self,o:Uid)->bool {
        self.small_a_plans_iter(o).any(|p|p.kind==K::Smoke)
    }
    pub fn small_a_pull_bonus(&mut self, o: Uid, t: Uid, pull: bool) -> Fp {
        if !pull
            || !self.world.unit_meta[t as usize]
                .filter_tags
                .iter()
                .any(|s| s == "infection")
        {
            return Fp::ZERO;
        }
        for p in self.small_a_plans(o) {
            if p.kind == K::PullBonus {
                self.literal_cc_status(o, t, "silence", p.v("skill@silence"));
                return p.v("skill@delta_force");
            }
        }
        Fp::ZERO
    }
    pub fn small_a_no_natural_sp(&self, o: Uid) -> bool {
        self.small_a_plans_iter(o).any(|p| p.kind == K::Mana)
    }
    pub fn small_a_mana_power(&self, o: Uid) -> bool {
        self.small_a_no_natural_sp(o) && self.skill_state(o).is_some_and(|s| s.sp > Fp::ZERO)
    }
    pub fn small_a_projectile(
        &self,
        o: Uid,
        spec: std::sync::Arc<crate::nodes::ProjSpec>,
    ) -> std::sync::Arc<crate::nodes::ProjSpec> {
        if !self.small_a_mana_power(o) {
            return spec;
        }
        let mut s = (*spec).clone(); // 假设：文字未给扩大比例，按1.5倍半径；未给原半径时使用1.5格。
        if let Some(h) = s.hits.as_mut() {
            std::sync::Arc::make_mut(h).radius =
                std::sync::Arc::make_mut(h).radius.mul(Fp::from_data(1.5));
        } else if let Some((r, _)) = s.area.as_mut() {
            *r = r.mul(Fp::from_data(1.5));
        } else {
            s.area = Some((
                Fp::from_data(1.5),
                crate::component::TargetFilter {
                    same_side: false,
                    side_any: false,
                    motion: 3,
                    category: 1,
                    tf: true,
                    atf: false,
                 selective: None, },
            ));
        }
        std::sync::Arc::new(s)
    }
    pub fn small_a_physical_dtype(&self, o: Uid, ty: DamageType, normal: bool) -> DamageType {
        if normal
            && self.small_a_active(o)
            && self
                .small_a_plans_iter(o)
                .any(|p| p.kind == K::PhysicalMode)
        {
            DamageType::Physical
        } else {
            ty
        }
    }
    pub fn small_a_can_target(&self, o: Uid, t: Uid) -> bool {
        !(self.small_a_active(o)
            && self
                .small_a_plans_iter(o)
                .any(|p| p.kind == K::PhysicalMode)
            && self.changeable_motion_mode(t) != 0)
    }
    fn small_a_physical_mode(&mut self, o: Uid, p: &Plan) {
        let active = self.small_a_active(o);
        if active {
            let original = self.world.attack[o as usize].as_ref().unwrap().damage_type;
            self.small_a_runtime.physical.entry(o).or_insert(original);
            self.world.attack[o as usize].as_mut().unwrap().damage_type = DamageType::Physical;
            let op = self.world.op[o as usize].as_ref().unwrap();
            let origin = op.tile;
            let dir = op.range_dir;
            let grids = p.grids.as_ref().expect("physical-mode authored range");
            let bits=crate::grid_range::GridRange::from_grid(self.level.width,self.level.height,origin,dir,grids);
            self.world.op[o as usize].as_mut().unwrap().range_bits = bits;
        } else if let Some(ty) = self.small_a_runtime.physical.remove(&o) {
            self.world.attack[o as usize].as_mut().unwrap().damage_type = ty;
            self.rebuild_range(o);
        }
    }
    /// [STUB SkillInfluencedTalent] Area creation registers the real alchemy footprint; only periodic BUFF packets receive the bonus.
    pub fn small_a_register_zone(&mut self, o: Uid, origin: (Fp, Fp), radius: Fp, end: Fp) {
        if let Some(p) = self
            .small_a_plans(o)
            .into_iter()
            .find(|p| p.kind == K::DotAmp)
        {
            self.small_a_runtime
                .zones
                .push((o, origin, radius, end, p.v("skill@damage_scale")));
        }
    }
    pub fn small_a_dot_scale(&self, t: Uid) -> Fp {
        if self.changeable_motion_mode(t) != 0 {
            return Fp::ONE;
        }
        self.small_a_runtime
            .zones
            .iter()
            .filter(|z| {
                z.3 > self.play_time
                    && crate::route::distance(z.1, self.world.pos[t as usize]) <= z.2
            })
            .map(|z| z.4)
            .max()
            .unwrap_or(Fp::ONE)
    }
}

impl<S: Sink> Battle<S> {
    pub(crate) fn small_a_token_created(&mut self, host: Uid, token: Uid) {
        // The token skill's ordinary spawn callback already applies its selected talent burst.
        if self.world.op[host as usize]
            .as_ref()
            .and_then(|c| self.ops[c.template as usize].skill.as_ref())
            .is_some_and(|s| crate::prefab_active_tv_tokens::owns_talent(s, 0))
        {
            return;
        }

        for p in self.small_a_plans(host) {
            if p.kind == K::DollBurst {
                for t in self.live_hostiles() {
                    if self.world.alive[t as usize] && self.small_a_near(token, t, true) {
                        self.deal_damage(
                            token,
                            t,
                            self.world.stats[token as usize]
                                .atk
                                .mul(p.v("damage_scale")),
                            DamageType::Magical,
                            Fp::ZERO,
                            Fp::ZERO,
                        );
                    }
                }
            }
        }
    }
}

impl<S: Sink> Battle<S> {
    /// [STUB PeriodModifySharedDataBbTalent] Restore MP after every selected skill's deployment initializer.
    pub fn small_a_restore_mana(&mut self, o: Uid) {
        let ti = self.world.op[o as usize].as_ref().unwrap().template as usize;
        for p in self.small_a_plans(o) {
            if p.kind == K::Mana {
                let max =
                    p.bb.get("skill@mana_max")
                        .copied()
                        .unwrap_or(p.v("mana_max"));
                let initial = p.v("mana_initial_bonus")
                    + p.bb.get("skill@mana_init").copied().unwrap_or(Fp::ZERO);
                let value = self
                    .small_a_runtime
                    .off_mana
                    .remove(&ti)
                    .map_or(initial, |(v, at)| {
                        (v + (self.play_time - at)
                            .div(p.v("interval"))
                            .mul(p.v("mana_add")))
                        .min(max)
                    });
                if let Some(mut state) = self.skill_state(o) {
                    state.sp = value;
                    state.charges = 0;
                    self.set_skill_state(o, state);
                }
            }
        }
        self.tick_small_a();
    }
}

impl<S: Sink> Battle<S> {
    fn small_a_device_plan(&self, o: Uid) -> Option<Plan> {
        self.small_a_plans_iter(o)
            .find(|p| matches!(p.kind, K::DeviceAttack | K::DeviceShield)).cloned()
    }
    fn small_a_owns_devices(&self, o: Uid) -> bool {
        let Some(c) = self.world.op.get(o as usize).and_then(Option::as_ref) else {
            return false;
        };
        self.small_a_device_plan(o).is_some()
            && !self.ops[c.template as usize]
                .skill
                .as_ref()
                .and_then(|s| s.prefab.as_ref())
                .and_then(|p| p.passive.as_ref())
                .is_some_and(|p| p.device.is_some())
    }
    pub fn small_a_device_stock(&self, o: Uid) -> Option<u32> {
        if !self.small_a_owns_devices(o) {
            return None;
        }
        let p = self.small_a_device_plan(o)?;
        let ti = self.world.op[o as usize].as_ref()?.template as usize;
        Some(
            self.small_a_runtime
                .device_stock
                .get(&ti)
                .copied()
                .unwrap_or(p.v("cnt").floor_int() as u32),
        )
    }
    pub fn small_a_gain_device(&mut self, o: Uid, n: u32) -> Option<u32> {
        let before = self.small_a_device_stock(o)?;
        let p = self.small_a_device_plan(o)?;
        let ti = self.world.op[o as usize].as_ref()?.template as usize;
        let after = (before + n).min(p.bb.get("device_stock_cap").copied().unwrap_or(p.v("cnt")).floor_int() as u32);
        self.small_a_runtime.device_stock.insert(ti, after);
        Some(after - before)
    }
    pub fn small_a_player_input(&mut self) {
        let mut q = 0;
        while let Some(order) = self.deploy_queue.get(q).cloned() {
            if order.tick > self.frame {
                break;
            }
            let (o,p,cell,pos,t)=match self.small_a_device_deploy_check(&order){Ok(v)=>v,Err(_)=>{q+=1;continue;}};
            let d=p.device.as_ref().unwrap();
            let token = self.world.spawn(crate::event::Side::Ally, 0, pos, d.attrs);
            self.world.unit_meta[token as usize].native_kind = "Token";
            self.world.unit_meta[token as usize].id = d.id.clone();
            self.world.unit_meta[token as usize].token_host = Some(o);
            self.buffs.ensure_owner(token);
            let mut flags =
                BuffSpec::simple("small_a_device_flags", SourceKind::Talent, None, vec![]);
            flags.abnormal = crate::buff::ABN_INVINCIBLE
                | crate::buff::ABN_TARGET_FREE
                | crate::buff::ABN_HEAL_FREE;
            flags.native_abnormal_flags = Ok((1 << 5) | (1 << 2) | (1 << 7));
            let flags = self.buffs.register(flags);
            self.add_buff(flags, token, Some(o));
            let ti = self.world.op[o as usize].as_ref().unwrap().template as usize;
            let count = self.small_a_device_stock(o).unwrap();
            self.small_a_runtime.device_stock.insert(ti, count - 1);
            let pre = self.cost;
            self.cost -= d.cost;
            self.emit_cost_change(Some(o), "small_a_device", pre, self.cost);
            let end = if p.kind == K::DeviceAttack {
                Some(self.play_time + d.board["duration"])
            } else {
                None
            };
            if p.kind == K::DeviceShield {
                let amount = self.world.stats[o as usize]
                    .max_hp
                    .mul(d.board["max_shield_ratio"]);
                self.grant_healing_shield(o, t, amount, amount, Fp::from_int(1_000_000), None);
            }
            self.small_a_runtime.devices.push(Device {
                host: o,
                token,
                target: t,
                kind: p.kind,
                end,
                next: self.play_time + Fp::ONE,
                buff: None,
            });
            self.deploy_queue.remove(q);
            self.small_a_devices_tick();
        }
    }
    pub(crate) fn small_a_device_deploy_check(&self,order:&crate::snapshot::DeployOrder)->Result<(Uid,Plan,crate::data::Cell,(Fp,Fp),Uid),String>{
            let found = self
                .live_ops
                .iter()
                .copied()
                .filter(|&o| self.world.alive[o as usize] && self.small_a_owns_devices(o))
                .find_map(|o| {
                    self.small_a_device_plan(o)
                        .filter(|p| p.device.as_ref().is_some_and(|d| d.id == order.char_id))
                        .map(|p| (o, p))
                });
            let Some((o,p))=found else{return Err("not_small_a_device".into());};
            let d = p.device.as_ref().unwrap();
            let cell = crate::data::Cell {
                row: order.row,
                col: order.col,
            };
            if self.level.tile(cell).is_none()
                || self.small_a_device_stock(o) == Some(0)
                || self.cost < d.cost
                || self
                    .small_a_runtime
                    .devices
                    .iter()
                    .filter(|v| v.host == o)
                    .count()
                    >= d.cap as usize
            {
                return Err("device_condition_not_ready".into());
            }
            let pos = crate::route::centre(cell);
            // 假设：文字未写装备格的选择次序，取周围八格内最近的合格干员，同距离按UID。
            let target = self
                .live_ops
                .iter()
                .copied()
                .filter(|&t| {
                    self.world.alive[t as usize]
                        && self.world.unit_meta[t as usize].actual_character
                        && self.target_side_matches(o, t, 1)
                        && crate::route::distance(pos, self.world.pos[t as usize])
                            <= Fp::from_data(1.5)
                        && self.world.op[t as usize].as_ref().is_some_and(|c| {
                            p.kind != K::DeviceAttack
                                || matches!(
                                    self.ops[c.template as usize].profession.as_str(),
                                    "CASTER" | "SUPPORT"
                                )
                        })
                })
                .min_by_key(|&t| (crate::route::distance(pos, self.world.pos[t as usize]), t));
            let Some(t) = target else {
                return Err("device_condition_not_ready".into());
            };
            if self
                .small_a_runtime
                .devices
                .iter()
                .any(|v| v.target == t && v.kind == p.kind)
            {
                return Err("device_condition_not_ready".into());
            }
        Ok((o,p,cell,pos,t))
    }
    pub(crate) fn session_small_a_cards(&self)->Vec<serde_json::Value>{
        self.live_ops.iter().filter_map(|&owner|{
            if !self.world.alive[owner as usize]||!self.small_a_owns_devices(owner){return None;}
            let p=self.small_a_device_plan(owner)?;let d=p.device.as_ref()?;
            Some(serde_json::json!({"card":d.id,"kind":"device","host":owner,"remaining":self.small_a_device_stock(owner),"cost":d.cost,"cooldown":0}))
        }).collect()
    }
    pub fn small_a_target_attacked(&mut self, t: Uid) {
        self.small_a_runtime.last_attack.insert(t, self.play_time);
    }
    fn small_a_devices_tick(&mut self) {
        let now = self.play_time;
        let entries = std::mem::take(&mut self.small_a_runtime.devices);
        for mut v in entries {
            let alive = self.world.alive[v.host as usize]
                && self.world.alive[v.target as usize]
                && v.end.is_none_or(|end| end > now);
            if !alive {
                if let Some(b) = v.buff {
                    self.remove_buff(b, "small_a_device_end");
                }
                if v.kind == K::DeviceShield {
                    self.clear_healing_shield(v.target);
                }
                self.finish_unit_code(
                    v.token,
                    None,
                    "small_a_device_end",
                    crate::world::finish::SILENT_WITHDRAW,
                );
                continue;
            }
            let p = self.small_a_device_plan(v.host).unwrap();
            let d = p.device.as_ref().unwrap();
            if v.kind == K::DeviceAttack {
                let scale = if self.small_a_active(v.host) {
                    p.bb.get("skill@talent_scale").copied().unwrap_or(Fp::ONE)
                } else {
                    Fp::ONE
                };
                let mods = vec![(
                    Attr::Atk,
                    FormulaItem::Multiplier,
                    d.board["atk"].mul(scale),
                )];
                let same = v.buff.is_some_and(|b| {
                    !self.buffs.insts[b as usize].finished
                        && self.buffs.specs[self.buffs.insts[b as usize].spec as usize].mods == mods
                });
                if !same {
                    if let Some(b) = v.buff.take() {
                        self.remove_buff(b, "small_a_battery_refresh");
                    }
                    let spec = self.buffs.register(BuffSpec::simple(
                        "talent_probability_cost_battery",
                        SourceKind::Talent,
                        v.end.map(|end| end - now),
                        mods,
                    ));
                    v.buff = self.add_buff(spec, v.target, Some(v.host));
                }
            } else if v.next <= now {
                v.next += Fp::ONE;
                let cap = self.world.stats[v.host as usize]
                    .max_hp
                    .mul(d.board["max_shield_ratio"]);
                let active =
                    self.small_a_active(v.host) && p.bb.contains_key("skill@overwrite_ratio");
                let quiet = self
                    .small_a_runtime
                    .last_attack
                    .get(&v.target)
                    .is_none_or(|&at| now - at >= d.board["interval"]);
                if quiet || active {
                    let current = self.healing_shield_amount(v.target).unwrap_or(Fp::ZERO);
                    let ratio = if active {
                        p.v("skill@overwrite_ratio")
                    } else {
                        d.board["shield_ratio_each_trigger"]
                    };
                    let amount =
                        (current + self.world.stats[v.host as usize].max_hp.mul(ratio)).min(cap);
                    self.grant_healing_shield(
                        v.host,
                        v.target,
                        amount,
                        cap,
                        Fp::from_int(1_000_000),
                        None,
                    );
                }
            }
            self.small_a_runtime.devices.push(v);
        }
    }
    fn small_a_dust_delegated(&self, o: Uid) -> bool {
        self.world.op[o as usize]
            .as_ref()
            .and_then(|c| self.ops[c.template as usize].skill.as_ref())
            .and_then(|s| s.prefab.as_ref())
            .and_then(|p| p.other_ak.as_ref())
            .and_then(|p| p.social.as_ref())
            .is_some_and(|p| {
                matches!(
                    p.kind,
                    crate::prefab_other_ak_social::Kind::BardDust
                        | crate::prefab_other_ak_social::Kind::BardShare
                )
            })
    }
    pub fn small_a_dust_boost(&self, o: Uid, t: Uid) -> Fp {
        if !self.world.alive[o as usize] {
            return Fp::ONE;
        }
        if let Some(v) = self.social_dust_boost(o, t) {
            return v;
        }
        self.small_a_runtime
            .dust_boost
            .get(&(o, t))
            .filter(|&&end| end > self.play_time)
            .and_then(|_| {
                self.small_a_plans_iter(o)
                    .find(|p| p.kind == K::Dust).cloned()
            })
            .map_or(Fp::ONE, |p| p.v("attack@trait_mul"))
    }
    fn small_a_dust_tick(&mut self) {
        let now = self.play_time;
        self.small_a_runtime
            .orbs
            .retain(|&o, _| self.world.alive[o as usize]);
        self.small_a_runtime.dust_boost.retain(|&(o, t), end| {
            self.world.alive[o as usize] && self.world.alive[t as usize] && *end > now
        });
        for o in self.live_ops.clone() {
            if !self.world.alive[o as usize] || self.small_a_dust_delegated(o) {
                continue;
            }
            let Some(p) = self
                .small_a_plans_iter(o)
                .find(|p| p.kind == K::Dust).cloned()
            else {
                continue;
            };
            let count = p.v("cnt").floor_int() as usize;
            let mut orbs = self.small_a_runtime.orbs.remove(&o).unwrap_or_else(|| {
                (0..count)
                    .map(|i| Orb {
                        angle: i as f64 * 360. / count as f64,
                        ready: now,
                    })
                    .collect()
            });
            for orb in &mut orbs {
                if orb.ready > now {
                    continue;
                }
                let r = (orb.angle + p.v("dynamic_spd").to_f64() * self.small_a_age(o).to_f64())
                    .to_radians();
                let pos = (
                    self.world.pos[o as usize].0 + p.v("range_radius").mul(Fp::from_data(r.cos())),
                    self.world.pos[o as usize].1 + p.v("range_radius").mul(Fp::from_data(r.sin())),
                );
                let t = self.live_ops.iter().copied().find(|&t| {
                    t != o
                        && self.world.alive[t as usize]
                        && self.world.unit_meta[t as usize].actual_character
                        && crate::route::distance(pos, self.world.pos[t as usize])
                            <= Fp::from_data(0.25)
                }); // 假设：碰撞边界采用与既有微尘Host相同的四分之一格。
                if let Some(t) = t {
                    self.small_a_runtime
                        .dust_boost
                        .insert((o, t), now + p.v("talent_duration"));
                    self.equipment_wave48_b_dust_contact(o,t);
                    orb.ready = now + p.v("cooldown");
                }
            }
            self.small_a_runtime.orbs.insert(o, orbs);
        }
    }
}

impl<S: Sink> Battle<S> {
    pub fn small_a_dust_positions(&self, o: Uid) -> Vec<(Fp, Fp)> {
        if let Some(pos) = self.social_orb_positions(o) {
            return pos;
        }
        let Some(p) = self
            .small_a_plans_iter(o)
            .find(|p| p.kind == K::Dust).cloned()
        else {
            return vec![];
        };
        self.small_a_runtime
            .orbs
            .get(&o)
            .into_iter()
            .flatten()
            .filter(|v| v.ready <= self.play_time)
            .map(|v| {
                let r = (v.angle + p.v("dynamic_spd").to_f64() * self.small_a_age(o).to_f64())
                    .to_radians();
                (
                    self.world.pos[o as usize].0 + p.v("range_radius").mul(Fp::from_data(r.cos())),
                    self.world.pos[o as usize].1 + p.v("range_radius").mul(Fp::from_data(r.sin())),
                )
            })
            .collect()
    }
}

/// [STUB CardIconWithNumPluginTalent/CommonUICardPluginTalent] Live card data
/// for a UI/agent. The same cost ordering and pending stacks as skill execution
/// determine recipients. These hints never apply a combat buff themselves.
impl<S: Sink> Battle<S> {
    pub fn small_a_card_plugins(&self) -> Vec<serde_json::Value> {
        use serde_json::json;
        let mut out = vec![];
        for source in 0..self.n_squad {
            for p in self.ops[source]
                .small_a_talents
                .iter()
                .filter(|p| p.enabled && p.kind == K::UiCard)
            {
                let opts = p.definition.as_ref().expect("bound UI definition");
                let plugin = opts["_pluginName"].as_str().expect("plugin asset");
                let token = self.small_a_token_card(source);
                let host = self.cards[source].on_field;
                let always = opts["_isAlwaysAttachedPlugin"] == 1;
                if plugin != "plugin_common_icon_num_effect" {
                    let card = if plugin == "plugin_svash2_token_hint" {
                        token
                    } else {
                        Some(source)
                    };
                    if let Some(card) = card.filter(|&i| {
                        always || self.cards.get(i).is_none_or(|c| c.on_field.is_none())
                    }) {
                        out.push(json!({"source":source,"card":card,"plugin":plugin,"always":always,"token":card!=source,"number":null,"stacks":0}));
                    }
                    continue;
                }
                let sel = &opts["_deckSelector"];
                let mask = sel["categoryMask"].as_i64().expect("UI category mask");
                let selected = |i: usize| card_category(&self.ops[i].profession) & mask != 0;
                let mut deck: Vec<usize> = (0..self.n_squad)
                    .filter(|&i| {
                        self.cards[i].on_field.is_none() && self.frame >= self.cards[i].ready_frame
                    })
                    .collect();
                let mut targets = vec![];
                if opts["_useTokenCardAsSourceCard"] == 1 {
                    if let Some(token) = token {
                        let mut order: Vec<_> = deck
                            .iter()
                            .map(|&i| (self.card_cost(i), i, Some(i)))
                            .collect();
                        order.push((self.ops[token].cost, usize::MAX, None));
                        order.sort_by_key(|&(cost, index, _)| (cost, index));
                        let eye = order.iter().position(|x| x.2.is_none()).unwrap();
                        let choice = order
                            .iter()
                            .enumerate()
                            .filter_map(|(j, v)| v.2.map(|i| (j, i)))
                            .min_by_key(|&(j, i)| (!(j > eye && selected(i)), j.abs_diff(eye), i));
                        if let Some((_, i)) = choice {
                            targets.push(i);
                        }
                    }
                } else if opts["_selectOrder"] == 8 {
                    // Match the existing ordinary skill's rightmost hand order.
                    deck.sort_by_key(|&i| (self.card_cost(i), std::cmp::Reverse(i)));
                    targets.extend(
                        deck.into_iter()
                            .filter(|&i| selected(i))
                            .take(p.v("skill@cnt").floor_int().max(0) as usize),
                    );
                } else {
                    targets.extend(deck.into_iter().filter(|&i| selected(i)));
                }
                for card in targets {
                    let key = opts["_filterStackedDeckBuffKey"].as_str();
                    let stacks = match key {
                        Some("makiri_s_2[attr]") => self.small_a_card_hp_stacks(card),
                        Some("svash2_s_1[build]") => {
                            self.small_a_card_shield_stacks(card, host) as i64
                        }
                        _ => self.small_a_svash_stacks(card, host) as i64,
                    };
                    let limit = p.bb.get("skill@max_stack_cnt").map(|x| x.floor_int());
                    out.push(json!({"source":source,"card":card,"plugin":plugin,"icon":opts["_iconId"],"always":always,"token":opts["_useTokenCardAsSourceCard"]==1,"number":p.bb.get("cnt").map(|x|x.floor_int()),"stacks":stacks,"limit":limit,"stack_key":key}));
                }
            }
        }
        out
    }
    fn small_a_publish_cards(&mut self) {
        let current = serde_json::Value::Array(self.small_a_card_plugins());
        if current == self.small_a_runtime.card_plugins {
            return;
        }
        self.small_a_runtime.card_plugins = current.clone();
        self.emit(crate::event::Kind::ExtraBattleInfo, None, None, || {
            crate::event::Payload::Raw {
                logic: serde_json::Map::from_iter([("card_plugins".into(), current)]),
                pre: Default::default(),
                post: Default::default(),
            }
        });
    }
}
fn card_category(p: &str) -> i64 {
    match p {
        "CASTER" => 1,
        "SNIPER" => 2,
        "TANK" => 4,
        "MEDIC" => 8,
        "SUPPORT" => 16,
        "WARRIOR" => 32,
        "SPECIAL" => 64,
        "PIONEER" => 512,
        _ => 0,
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod trait_summon_tests {
    use super::*;
    #[test]
    fn trait_summon_four_outcome_weights_delay_and_three_damage_cap(){
        let data=crate::data::GameData::load(&crate::default_gamedata(&crate::repo_root())).unwrap();
        let mut snap:crate::snapshot::Snapshot=serde_json::from_str(include_str!("../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json")).unwrap();
        snap.squad=vec![serde_json::from_value(serde_json::json!({"charId":"char_4077_palico","evolvePhase":0,"level":30,"potentialRank":5,"mainSkillLvl":1,"skillIndex":0})).unwrap()];
        snap.deploy_script.truncate(1);snap.deploy_script[0].char_id="char_4077_palico".into();snap.deploy_script[0].tick=0;snap.deploy_script[0].col=6;snap.skill_script.clear();
        let mut b=Battle::new_with(&data,&snap,crate::event::NullSink,false,Default::default()).unwrap();b.cost=9999;b.sched.done=true;b.tick();let o=b.cards[0].on_field.unwrap();
        let mut attrs=b.world.attrs[o as usize];attrs.raw[Attr::MaxHp.idx()]=Fp::from_int(1000000);attrs.raw[Attr::Def.idx()]=Fp::ZERO;attrs.recompute(std::iter::empty());
        let t=b.world.spawn(crate::event::Side::Enemy,0,b.world.pos[o as usize],attrs);b.buffs.ensure_owner(t);let hp=b.world.hp[t as usize];let atk=b.world.stats[o as usize].atk;
        // Force each authored weight independently to cover the four branches;
        // production always reads the untouched table probabilities.
        for choice in [1,2,3,0,0,0,0,0] {
            let p=b.ops[0].small_a_talents.iter_mut().find(|p|p.kind==K::ProcRandom).unwrap();
            for (i,key) in ["attack@prob1","attack@prob2","attack@prob3","attack@prob4"].into_iter().enumerate(){p.bb.insert(key.into(),if i==choice{Fp::ONE}else{Fp::ZERO});}
            assert_eq!(b.small_a_before_spell(o,&[t],false),1);
            let before=b.world.hp[t as usize];b.small_a_after_spell(o,&[t],false);b.small_a_periodic();assert_eq!(b.world.hp[t as usize],before,"no immediate detonation");
            b.play_time+=Fp::ONE;b.small_a_periodic();
            if choice==1{assert!(b.world.abnormal[t as usize]&crate::buff::ABN_SLEEP!=0);}
            if choice==2{assert!(b.world.abnormal[t as usize]&crate::buff::ABN_STUNNED!=0);}
            for _ in 0..32{b.tick_buffs(t);}
        }
        assert_eq!(b.small_a_runtime.random_damage_count[&o],3);
        assert!((hp-b.world.hp[t as usize]-atk.mul(Fp::from_data(4.5)).mul(Fp::from_int(3))).abs()<Fp::from_data(0.01));
        b.small_a_depart(o,crate::world::finish::WITHDRAW);assert!(!b.small_a_runtime.random_damage_count.contains_key(&o));assert!(b.small_a_runtime.delayed_random.is_empty());
    }
}
