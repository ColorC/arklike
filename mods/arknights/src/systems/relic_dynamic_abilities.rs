//! [STUB CDynamicAbilityNew] Carriers, target membership and lifetime.
use crate::{
    attributes::{Attr, FormulaItem},
    battle::Battle,
    buff::{BuffSpec, BuffUid, SourceKind, ABN_CAMOUFLAGE},
    event::{Side, Sink},
    fp::Fp,
    relic_dynamic_abilities::Plan,
    world::{Uid, World},
};
use std::collections::{BTreeMap, BTreeSet};
type Mods = Vec<(Attr, FormulaItem, Fp)>;
#[derive(Default)]
pub(crate) struct Runtime {
    pub hosts: Vec<Host>,
    pub max_life: i64,
    pub king_suit: usize,
    pub owns_link_controller: bool,
    pub relics: BTreeSet<String>,
    pub born: BTreeSet<Uid>,
    pub revived: BTreeSet<usize>,
    pub next_redeploy: BTreeSet<usize>,
    pub copying: bool,
    pub views: Vec<Host>,
    pub refreshing: bool,
}
#[derive(Clone)]
pub(crate) struct Host {
    pub plan: Plan,
    held: BTreeMap<(Uid, Uid), BuffUid>,
    pub next: BTreeMap<Uid, Fp>,
    pub inside: BTreeSet<(Uid, Uid)>,
    pub ends: BTreeMap<Uid, Fp>,
    pub latched: BTreeSet<Uid>,
}
fn modifier(a: Attr, v: f64) -> (Attr, FormulaItem, Fp) {
    (
        a,
        if matches!(
            a,
            Attr::Atk | Attr::Def | Attr::MaxHp | Attr::MoveSpeed | Attr::OneMinusStatusResistance
        ) {
            FormulaItem::Multiplier
        } else {
            FormulaItem::Addition
        },
        Fp::from_data(v),
    )
}
impl<S: Sink> Battle<S> {
    pub fn install_relic_dynamic_ability(&mut self, plan: &Plan) {
        if plan.key=="rogue_6_character_connect" && !self.relic_card_event_runtime.controllers.iter().any(|c|c.key=="rogue_6_character_connect_trigger"){
            let bb=crate::relic::Bb::parse(&serde_json::json!({"interval":0.5})).unwrap();
            self.relic_card_event_runtime.controllers.push(super::relic_buff_events_cards::Controller{key:"rogue_6_character_connect_trigger".into(),bb,selected:None,next:None,done:false});
            self.relic_dynamic.owns_link_controller=true;
        }
        self.relic_dynamic.hosts.push(Host {
            plan: plan.clone(),
            held: BTreeMap::new(),
            next: BTreeMap::new(),
            inside: Default::default(),
            ends: Default::default(),
            latched: Default::default(),
        });
        self.refresh_relic_dynamic_abilities();
        self.dynamic_reconcile_occupancy();
    }
    pub fn remove_relic_dynamic_ability(&mut self, key: &str) {
        if key.eq_ignore_ascii_case("rogue_6_character_connect")&&self.relic_dynamic.owns_link_controller{
            self.relic_card_event_runtime.controllers.retain(|c|c.key!="rogue_6_character_connect_trigger");
            self.relic_card_event_runtime.links.clear();self.relic_dynamic.owns_link_controller=false;
        }
        let hosts = std::mem::take(&mut self.relic_dynamic.hosts);
        for h in hosts {
            if h.plan.key.eq_ignore_ascii_case(key) {
                for (_, b) in h.held {
                    self.remove_buff(b, "dynamic_ability_unloaded");
                }
            } else {
                self.relic_dynamic.hosts.push(h);
            }
        }
        self.dynamic_reconcile_occupancy();
    }
    pub(crate) fn dynamic_matches(&self, p: &Plan, u: Uid) -> bool {
        if !self.world.alive[u as usize] || self.world.side[u as usize] != Side::Ally {
            return false;
        }
        self.dynamic_matches_data(p, u)
    }
    pub(crate) fn dynamic_matches_data(&self, p: &Plan, u: Uid) -> bool {
        if self.world.side[u as usize] != Side::Ally {
            return false;
        }
        let Some(op) = self.world.op[u as usize].as_ref() else {
            return false;
        };
        let t = &self.ops[op.template as usize];
        let meta = &self.world.unit_meta[u as usize];
        let id = if meta.id.is_empty() {
            &t.char_id
        } else {
            &meta.id
        };
        let profession = if meta.token_host.is_some() || t.profession == "TOKEN" {
            "TOKEN"
        } else {
            &t.profession
        };
        if profession=="TOKEN"{p.sel.char_ok(id,profession,&t.sub_profession,op.melee)}else{p.sel.char_ok_with_extra(id,profession,&t.sub_profession,op.melee,&t.relic_extra_professions)}
    }
    pub(crate) fn dynamic_four(&self, a: Uid, b: Uid) -> bool {
        let a = World::cell_of(self.world.pos[a as usize]);
        let b = World::cell_of(self.world.pos[b as usize]);
        (a.row - b.row).abs() + (a.col - b.col).abs() <= 1
    }
    pub(crate) fn dynamic_eight(&self, a: Uid, b: Uid) -> bool {
        let a = World::cell_of(self.world.pos[a as usize]);
        let b = World::cell_of(self.world.pos[b as usize]);
        (a.row - b.row).abs() <= 1 && (a.col - b.col).abs() <= 1
    }
    pub(crate) fn dynamic_is_char(&self, u: Uid) -> bool {
        self.world.op[u as usize]
            .as_ref()
            .is_some_and(|o| self.ops[o.template as usize].profession != "TOKEN")
            && self.world.unit_meta[u as usize].token_host.is_none()
    }
    fn dynamic_held(
        &mut self,
        h: &mut Host,
        source: Uid,
        target: Uid,
        mods: Mods,
        flags: u32,
        wanted: &mut BTreeSet<(Uid, Uid)>,
    ) {
        wanted.insert((source, target));
        if let Some(&b) = h.held.get(&(source, target)) {
            let i = self.buffs.insts[b as usize];
            let s = self.buffs.spec_of(b);
            if !i.finished && s.mods == mods && s.abnormal == flags {
                return;
            }
            self.remove_buff(b, "dynamic_ability_refresh");
        }
        let mut spec = BuffSpec::simple(
            format!("dynamic:{}:{source}:{target}", h.plan.key),
            SourceKind::Relic,
            None,
            mods,
        );
        if h.plan.key == "rogue_6_medic_book" {
            let immunity = crate::buff::ABN_STUNNED
                | crate::buff::ABN_FROZEN
                | crate::buff::ABN_UNMOVABLE
                | crate::buff::ABN_SLEEP
                | crate::buff::ABN_SILENCED
                | crate::buff::ABN_LEVITATE
                | crate::buff::ABN_COLD
                | crate::buff::ABN_FEARED;
            spec.abnormal_immune = immunity;
            spec.combo_immune = Ok(1);
            spec.native_abnormal_immune =
                crate::relic_buff_events::native_status_mask(immunity & !crate::buff::ABN_SLEEP);
        }
        spec.abnormal = flags;
        spec.native_abnormal_flags = crate::relic_buff_events::native_status_mask(flags);
        spec.override_key.clear();
        let id = self.buffs.register(spec);
        if let Some(b) = self.add_independent_buff(id, target, Some(source)) {
            h.held.insert((source, target), b);
        }
    }
    /// Public seam also used by the ordinary frame/birth path. No separate
    /// simulation clock: all periods below use Battle.play_time.
    // Damage and birth callbacks must still see sibling abilities while the
    // mutable carrier states are temporarily borrowed by their frame update.
    pub(crate) fn dynamic_hosts(&self) -> &[Host] {
        if self.relic_dynamic.refreshing {
            &self.relic_dynamic.views
        } else {
            &self.relic_dynamic.hosts
        }
    }
    pub fn refresh_relic_dynamic_abilities(&mut self) {
        if self.relic_dynamic.refreshing {
            return;
        }
        self.relic_dynamic.refreshing = true;
        let mut hosts = std::mem::take(&mut self.relic_dynamic.hosts);
        self.relic_dynamic.views = hosts.clone();
        let allies: Vec<_> = self
            .live_ops
            .iter()
            .copied()
            // [STUB CDynamicAbilityNew] "我方单位" is a side condition.
            // Enemy predefined devices also have OperatorComp/live_ops entries.
            .filter(|&u| self.world.alive[u as usize] && self.world.side[u as usize] == Side::Ally)
            .collect();
        let enemies: Vec<_> = self.live_hostiles().iter()
            .copied()
            .filter(|&u| self.world.alive[u as usize])
            .collect();
        for h in &mut hosts {
            let p = h.plan.clone();
            let k = p.key.as_str();
            let bb = &p.bb;
            let n = |key: &str| bb.num(key).unwrap();
            let sources: Vec<_> = allies
                .iter()
                .copied()
                .filter(|&u| self.dynamic_matches(&p, u))
                .collect();
            let mut wanted = BTreeSet::new();
            let count_kind = matches!(
                k,
                "rogue_6_fly_aura" | "rogue_6_land_aura" | "rogue_3_relic_book_4"
                    | "rogue_3_relic_book_6"
                    | "rogue_3_relic_book_8"
                    | "rogue_3_relic_book_10"
                    | "rogue_2_relic_fight_155"
                    | "rogue_3_defincreaseaura"
                    | "rogue_3_maxhpincreaseaura"
            );
            if count_kind {
                let cap = bb.num("max_valid_stack_cnt").unwrap_or(f64::INFINITY);
                let count = (sources.iter().filter(|&&u|match k {"rogue_6_fly_aura"=>self.world.motion[u as usize].mode==1,"rogue_6_land_aura"=>self.world.motion[u as usize].mode!=1,_=>true}).count() as f64).min(cap);
                if let Some(&src) = sources.first() {
                    let (attr, key) = match k {
                        "rogue_6_fly_aura" | "rogue_3_relic_book_4" => (Attr::Atk, "atk"),
                        "rogue_6_land_aura" => (Attr::Def,"def"),
                        "rogue_3_relic_book_6" => (Attr::AttackSpeed, "attack_speed"),
                        "rogue_3_relic_book_8" => (Attr::SpRecoveryPerSec, "sp_recovery_per_sec"),
                        "rogue_3_relic_book_10" => (Attr::MoveSpeed, "move_speed"),
                        "rogue_2_relic_fight_155" => (Attr::MagicResistance, "magic_resistance"),
                        "rogue_3_defincreaseaura" => (Attr::Def, "def"),
                        _ => (Attr::MaxHp, "max_hp"),
                    };
                    let targets =
                        if matches!(k, "rogue_3_relic_book_10" | "rogue_2_relic_fight_155") {
                            &enemies
                        } else {
                            &allies
                        };
                    for &t in targets {
                        if k=="rogue_6_fly_aura" && self.world.motion[t as usize].mode!=1 {continue;}
                        if k == "rogue_3_relic_book_8"
                            && !self.world.op[t as usize]
                                .as_ref()
                                .and_then(|o| self.ops[o.template as usize].skill.as_ref())
                                .is_some_and(|s| s.sp_type == 1)
                        {
                            continue;
                        }
                        self.dynamic_held(
                            h,
                            src,
                            t,
                            vec![modifier(attr, n(key) * count)],
                            0,
                            &mut wanted,
                        );
                    }
                }
            } else {
                for &src in &sources {
                    let blocked = self.live_hostiles().iter()
                        .filter(|&&e| {
                            self.world.alive[e as usize]
                                && self.world.blocked_by[e as usize] == Some(src)
                        })
                        .count();
                    let (mut mods, mut flags) = (vec![], 0);
                    let mut targets = vec![src];
                    let active = match k {
                        "rogue_1_encore_life_point_buff"=>{mods.push((Attr::SpRecoverRatio,FormulaItem::FinalScaler,Fp::from_data(n("sp_recover_ratio"))));self.life<=n("life_point") as i64},
                        "rogue_1_encore_cost_buff"=>{mods.push(modifier(Attr::Atk,n("atk")));self.cost<=n("cost") as i64},
                        "attackspeedup[lifepoint]"|"rogue_2_attack_speed_up[life_point]"=>{mods.push(modifier(Attr::AttackSpeed,n("attack_speed")));self.life==n("life_point") as i64},
                        "rogue_2_atk_up[life_point][king_suit]"=>{
                            // Collection membership comes from the existing authored marker,
                            // rather than guessing king membership from relic IDs.
                            let count=self.relic_dynamic.king_suit;
                            mods.push(modifier(Attr::Atk,n(if count>=3{"rogue_2_atk_up[king_suit][bonus].atk"}else{"rogue_2_atk_up[king_suit].atk"})));self.life==1
                        },
                        "rogue_5_attribute_up_when_in_range"|"rogue_5_max_hp_when_in_range"=>{
                            if k=="rogue_5_max_hp_when_in_range"{mods.push(modifier(Attr::MaxHp,n("max_hp")));}else{mods.push((Attr::Def,FormulaItem::Addition,Fp::from_data(n("def"))));mods.push(modifier(Attr::MagicResistance,n("magic_resistance")));}
                            allies.iter().any(|&t|t!=src&&self.dynamic_is_char(t)&&self.dynamic_eight(src,t))
                        },
                        "tokenatkup[support]" => {
                            targets = allies
                                .iter()
                                .copied()
                                .filter(|&t| {
                                    self.world.unit_meta[t as usize].token_host == Some(src)
                                })
                                .collect();
                            mods.push(modifier(Attr::Atk, n("atk")));
                            true
                        }
                        "atkdown[support]" | "defdown[support]" => {
                            targets = enemies
                                .iter()
                                .copied()
                                .filter(|&t| self.multi_target_in_range(src, t))
                                .collect();
                            if k == "atkdown[support]" {
                                mods.push(modifier(Attr::Atk, n("atk")));
                            } else {
                                mods.push(modifier(Attr::Def, n("def")));
                                mods.push((
                                    Attr::MagicResistance,
                                    FormulaItem::Multiplier,
                                    Fp::from_data(n("magic_resistance")),
                                ));
                            }
                            true
                        }
                        "rogue_2_atk_up_in_range"
                        | "statusresistance[medic]"
                        | "rogue_6_medic_book_2"
                        | "rogue_6_char_invisible_aura" => {
                            targets = allies
                                .iter()
                                .copied()
                                .filter(|&t| self.multi_target_in_range(src, t))
                                .filter(|&t| match k {
                                    "rogue_6_medic_book_2" => {
                                        self.dynamic_is_char(t)
                                            && self.world.motion[t as usize].mode==0
                                            && self.level.tile(World::cell_of(self.world.pos[t as usize])).is_some_and(|tile|tile.height_type==0)
                                    }
                                    "rogue_6_char_invisible_aura" => {
                                        t != src && self.dynamic_is_char(t)
                                    }
                                    _ => true,
                                })
                                .collect();
                            let (attr, key) = match k {
                                "statusresistance[medic]" => (
                                    Attr::OneMinusStatusResistance,
                                    "one_minus_status_resistance",
                                ),
                                "rogue_6_medic_book_2" => (Attr::BlockCnt, "block_cnt"),
                                _ => (Attr::Atk, "atk"),
                            };
                            mods.push(modifier(attr, n(key)));
                            if k == "rogue_6_char_invisible_aura" {
                                flags = ABN_CAMOUFLAGE;
                            }
                            true
                        }
                        "autoskilltrigger" => {
                            if self.world.op_state[src as usize] != crate::systems::combat::OP_BORN
                                && !self.skill_locked(src)
                            {
                                self.skill_auto(src);
                            }
                            false
                        }
                        "rogue_6_medic_book" => {
                            targets = allies
                                .iter()
                                .copied()
                                .filter(|&t| {
                                    self.dynamic_is_char(t) && self.multi_target_in_range(src, t)
                                })
                                .collect();
                            true
                        }
                        "atkanddefup[blocktwoormore]" | "atkspeedupandevade[blockthreeormore]" => {
                            let enough = blocked >= if k.starts_with("atkanddef") { 2 } else { 3 };
                            // Text leaves retrigger details unspecified: rearm only
                            // after the blocking count falls below the threshold.
                            if enough && h.latched.insert(src) {
                                h.ends
                                    .insert(src, self.play_time + Fp::from_data(n("duration")));
                            }
                            if !enough {
                                h.latched.remove(&src);
                            }
                            if k.starts_with("atkanddef") {
                                mods.push(modifier(Attr::Atk, n("atk")));
                                mods.push(modifier(Attr::Def, n("def")));
                            } else {
                                mods.push(modifier(Attr::AttackSpeed, n("attack_speed")));
                            }
                            h.ends.get(&src).is_some_and(|end| self.play_time < *end)
                        }
                        "atkup[blockjustone]" => {
                            mods.push(modifier(Attr::Atk, n("atk")));
                            blocked == 1
                        }
                        "hprecoveryup[blockthreeormore]" => {
                            mods.push(modifier(Attr::HpRecoveryPerSec, n("hp_recovery_per_sec")));
                            blocked >= 3
                        }
                        "attackspeedup[noallyinrange]"
                        | "attackspeedup[nocharinrange]"
                        | "rogue_2_attack_speed_up[no_ally_in_range]"
                        | "atkup[noallyinrange]" => {
                            let attack = k == "atkup[noallyinrange]";
                            mods.push(modifier(
                                if attack { Attr::Atk } else { Attr::AttackSpeed },
                                n(if attack { "atk" } else { "attack_speed" }),
                            ));
                            !allies.iter().any(|&t| {
                                t != src
                                    && if k == "attackspeedup[nocharinrange]" {
                                        self.dynamic_is_char(t) && self.dynamic_eight(src, t)
                                    } else if k == "attackspeedup[noallyinrange]" {
                                        self.dynamic_eight(src, t)
                                    } else {
                                        self.dynamic_four(src, t)
                                    }
                            })
                        }
                        "rogue_2_block_cnt[life_point]" => {
                            mods.push(modifier(Attr::BlockCnt, n("block_cnt")));
                            self.life == 1
                        }
                        "rogue_4_def_up[life_point]"
                        | "rogue_4_magic_resistance_up[life_point]"
                        | "rogue_4_attack_speed_up[life_point]" => {
                            let (a, key) = match k {
                                "rogue_4_def_up[life_point]" => (Attr::Def, "def"),
                                "rogue_4_magic_resistance_up[life_point]" => {
                                    (Attr::MagicResistance, "magic_resistance")
                                }
                                _ => (Attr::AttackSpeed, "attack_speed"),
                            };
                            mods.push(modifier(a, n(key)));
                            self.life >= self.relic_dynamic.max_life
                        }
                        "rogue_4_maxhp_up[life_point][lordoffiends_suit]" => {
                            let bonus = self
                                .relic_dynamic
                                .relics
                                .iter()
                                .filter(|id| crate::relic_dynamic_abilities::lord_relic(id))
                                .count()
                                >= 3;
                            mods.push(modifier(
                                Attr::MaxHp,
                                n(if bonus {
                                    "rogue_4_maxhp_up[lordoffiends_suit][bonus].max_hp"
                                } else {
                                    "rogue_4_maxhp_up[lordoffiends_suit].max_hp"
                                }),
                            ));
                            self.life >= self.relic_dynamic.max_life
                        }
                        "rogue_3_relic_fight_35" => {
                            mods.push(modifier(Attr::MaxHp, n("max_hp")));
                            self.cost >= self.level.options.max_cost
                        }
                        "passive_hp_ratio_to_attr_add[atk]"
                        | "rogue_6_hp_ratio_to_attr_add[sp_recover]" => {
                            let atk = k == "passive_hp_ratio_to_attr_add[atk]";
                            let ratio = self.world.hp[src as usize]
                                .div(self.world.stats[src as usize].max_hp)
                                .to_f64();
                            let v = crate::relic_dynamic_abilities::hp_value(
                                bb,
                                ratio,
                                if atk {
                                    "min_atk"
                                } else {
                                    "min_sp_recovery_per_sec"
                                },
                                if atk {
                                    "max_atk"
                                } else {
                                    "max_sp_recovery_per_sec"
                                },
                            );
                            mods.push(modifier(
                                if atk {
                                    Attr::Atk
                                } else {
                                    Attr::SpRecoveryPerSec
                                },
                                v,
                            ));
                            true
                        }
                        _ => false,
                    };
                    if active && (!mods.is_empty() || k == "rogue_6_medic_book") {
                        for t in targets {
                            self.dynamic_held(h, src, t, mods.clone(), flags, &mut wanted);
                        }
                    }
                    self.dynamic_periodic(h, src, &allies, &enemies);
                    if matches!(
                        k,
                        "rogue_2_block_cnt[life_point]" | "rogue_4_recover_hp[life_point]"
                    ) {
                        if self.life != 1 {
                            h.next.remove(&src);
                        } else {
                            let next = h
                                .next
                                .entry(src)
                                .or_insert(self.play_time + Fp::from_data(n("interval")));
                            if self.play_time >= *next {
                                *next += Fp::from_data(n("interval"));
                                if k == "rogue_2_block_cnt[life_point]" {
                                    self.modify_entity_sp(
                                        src,
                                        Fp::from_data(n("sp")),
                                        false,
                                        "dynamic_life_sp",
                                    );
                                } else {
                                    self.heal_ex(
                                        Some(src),
                                        src,
                                        self.world.stats[src as usize]
                                            .max_hp
                                            .mul(Fp::from_data(n("hp_ratio"))),
                                        true,
                                    );
                                }
                            }
                        }
                    }
                }
            }
            let stale: Vec<_> = h
                .held
                .keys()
                .filter(|key| !wanted.contains(key))
                .copied()
                .collect();
            for key in stale {
                if let Some(b) = h.held.remove(&key) {
                    self.remove_buff(b, "dynamic_target_left");
                }
            }
            h.next.retain(|src, _| sources.contains(src));
            h.inside
                .retain(|(src, t)| sources.contains(src) && self.world.alive[*t as usize]);
            h.ends.retain(|src, _| sources.contains(src));
            h.latched.retain(|src| sources.contains(src));
        }
        self.relic_dynamic.hosts = hosts;
        self.relic_dynamic.views.clear();
        self.relic_dynamic.refreshing = false;
    }
}
