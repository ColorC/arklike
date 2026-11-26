//! [STUB Summon/Trap/Funnel] Token cards, real field entities and their effects.
use crate::{
    attributes::{Attr, AttrSet, FormulaItem, N_ATTR},
    battle::Battle,
    buff::{BuffSpec, OverrideType, SourceKind, ABN_INVISIBLE, ABN_TARGET_FREE_SET},
    crowd_summons::{Kind, NecrasUpgrade, Plan},
    data::{Cell, DamageType, GameData},
    event::{Kind as EventKind, Payload, Side, Sink},
    fp::Fp,
    snapshot::{Direction, Snapshot},
    world::{Attack, Blocker, OperatorComp, PeriodicTimer, Selector, Uid, World},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

#[derive(Clone)]
pub(crate) struct Stock {
    token: String,
    template: usize,
    count: u32,
    max: u32,
    prepare: Fp,
    deploy_cap: u32,
    lifetime: Fp,
    barrier: Fp,
    must_be_empty: bool,
}
#[derive(Clone)]
struct Token {
    host: Uid,
    kind: Kind,
    end: Option<Fp>,
    ready: Fp,
    chain_at: Option<Fp>,
    last_target: Option<Uid>,
    advanced: bool,
    upgrade: u32,
}
#[derive(Clone)]
struct Active {
    plan: Arc<Plan>,
    start: Fp,
    held: Vec<u32>,
    drones: Vec<Option<Uid>>,
    next_cost: Fp,
    cost_left: i64,
}
struct Dot {
    source: Uid,
    target: Uid,
    next: Fp,
    end: Fp,
    scale: Fp,
}
struct Weak {
    spec: u32,
    buff: u32,
    start: Fp,
}
#[derive(Default)]
pub struct Runtime {
    stocks: BTreeMap<usize, Stock>,
    units: BTreeMap<Uid, Token>,
    active: BTreeMap<Uid, Active>,
    energies: BTreeMap<Uid, u32>,
    dots: Vec<Dot>,
    magic_fragile: BTreeMap<Uid, (Fp, Fp)>,
    hitrate: BTreeMap<Uid, (Fp, Fp, Fp)>,
    pulses: BTreeMap<Uid, Fp>,
    equipment_armor: BTreeMap<Uid, u32>,
    revealed_states: BTreeMap<Uid, u32>,
    revealed_until: BTreeMap<Uid, Fp>,
    svash_pending: BTreeMap<usize, (Uid, u32)>,
    svash_cost_swapped: BTreeSet<usize>,
    svash_vulnerable: BTreeMap<Uid, (Fp, Fp)>,
    weak: BTreeMap<Uid, Weak>,
    tactical_pending: Vec<(Uid,Cell,Direction,Fp)>,
}

fn near(a: (Fp, Fp), b: (Fp, Fp), r: Fp) -> bool {
    let x = a.0 - b.0;
    let y = a.1 - b.1;
    x.mul(x) + y.mul(y) <= r.mul(r)
}
fn selected_talent<'a>(
    c: &'a serde_json::Value,
    phase: usize,
    level: i64,
    potential: i64,
) -> Vec<&'a serde_json::Value> {
    c["talents"]
        .as_array()
        .into_iter()
        .flatten()
        // [STUB CharacterData] Equipment data can carry PHASE_1/PHASE_2;
        // share the ordinary candidate selector instead of treating enums as 0.
        .filter_map(|t|crate::optalent::active_candidate(t,phase as i64,level,potential))
        .collect()
}
fn owned_cap(text: &str, default: u32) -> u32 {
    for marker in ["最多拥有", "最多可库存", "最多召唤"] {
        if let Some((_, s)) = text.split_once(marker) {
            let digits: String = s
                .chars()
                .skip_while(|c| !c.is_ascii_digit())
                .take_while(|c| c.is_ascii_digit())
                .collect();
            return digits.parse().unwrap_or(default);
        }
    }
    default
}
impl<S: Sink> Battle<S> {
    /// [STUB TokenData] The owner's selected table tokenKey supplies identity,
    /// level and initial cards. These are data links, never behaviour ID cases.
    pub fn init_crowd_summons(&mut self, data: &GameData, snap: &Snapshot) {
        for (ti, sc) in snap.squad.iter().enumerate() {
            let Some(p) = self
                .ops
                .get(ti)
                .and_then(|t| t.skill.as_ref())
                .and_then(|s| s.prefab.as_ref())
                .and_then(|p| p.summons.clone())
                .or_else(||self.passive_token_template(ti).map(|p|p.summon.clone()))
                .or_else(||self.ops[ti].aura_talents.iter().find_map(|p|p.summon.clone())).or_else(||crate::module_runtime_wave54_rosmon::summon_plan(&self.ops[ti]))
                .or_else(||crate::module_runtime_wave54_rosmon::summon_plan(&self.ops[ti]))
            else {
                continue;
            };
            if !p.range.is_empty() {
                if let Some(grids) = data.range_grids(&p.range) {
                    self.range_grids.insert(p.range.clone(), grids);
                }
            }
            let owner_data=match data.equipment_character_in_map(sc,Some(&self.game_tag),self.level.rune_map_data.as_ref()) {
                Ok(c)=>c,Err(e)=>{self.refuse(crate::backend::Mech::CharPotentialTrustModule,e);continue;}
            };
            let owner=&owner_data;
            let talents = selected_talent(owner, sc.evolve_phase, sc.level, sc.potential_rank);
            let selected = &owner["skills"][sc.skill_index];
            let token = selected["overrideTokenKey"]
                .as_str()
                .or_else(|| talents.iter().find_map(|t| t["tokenKey"].as_str()))
                .or_else(|| (p.kind==Kind::Equipment).then(||owner["displayTokenDict"].as_object()).flatten()
                    .filter(|m|m.len()==1).and_then(|m|m.keys().next().map(String::as_str)));
            let token_owned=token.or_else(||self.dependency_token_link(ti)).or_else(||self.ops[ti].aura_talents.iter().find_map(|p|p.token_id.as_deref())).map(str::to_string);
            let Some(token) = token_owned.as_deref() else { continue };
            let token_data=match data.equipment_token_in_map(token,sc,Some(&self.game_tag),self.level.rune_map_data.as_ref()){
                Ok(c)=>c,
                Err(e)=>{self.refuse(crate::backend::Mech::CharPotentialTrustModule,e);continue;}
            };
            let raw = &token_data;
            let phase = sc.evolve_phase.min(
                raw["phases"]
                    .as_array()
                    .map_or(1, Vec::len)
                    .saturating_sub(1),
            );
            let phase_data = &raw["phases"][phase];
            let Some(frames) = phase_data["attributesKeyFrames"].as_array() else {
                continue;
            };
            let Some(last) = frames.last() else { continue };
            // BattleDataConverter._ConvertToTokenData converts the
            // token with the host's own slot (ConvertToBattlePlayerData
            //  L251-256): the same TryGetFinalData composition as the
            // host card, at the host level and trust (attributes_data.rs).
            let favor_phase = match data.favor_battle_phase(sc) {
                Ok(v) => v,
                Err(e) => { self.refuse(crate::backend::Mech::CharPotentialTrustModule, e); continue; }
            };
            let attrs = match crate::attributes_data::basic(raw, phase, sc.level, favor_phase) {
                Ok(v) => v,
                Err(_) => continue,
            };
            let value = |key: &str| frames[0]["data"][key].as_f64().map(|_| attrs.fp(key));
            let (
                Some(hp),
                Some(atk),
                Some(def),
                Some(res),
                Some(base),
                Some(speed),
                Some(block),
                Some(cost),
            ) = (
                value("maxHp"),
                value("atk"),
                value("def"),
                value("magicResistance"),
                value("baseAttackTime"),
                value("attackSpeed"),
                value("blockCnt"),
                value("cost"),
            )
            else {
                continue;
            };
            let mut tpl = self.ops[ti].clone();
            tpl.char_id = token.into();
            tpl.summon_trait=None;
            tpl.support_trait=None;
            tpl.trait_combat=None;
            tpl.airborne_on_deploy=false;
            tpl.name = raw["name"].as_str().unwrap_or(token).into();
            tpl.max_hp = hp;
            tpl.atk = atk;
            tpl.def = def;
            tpl.res = res;
            tpl.base_attack_time = base;
            tpl.attack_speed = speed;
            tpl.block_cnt = block.floor_int();
            tpl.cost = cost.floor_int();
            tpl.melee = raw["position"].as_str() == Some("MELEE");
            tpl.respawn_time=value("respawnTime").expect("token respawn time").floor_int();
            tpl.range = phase_data["rangeId"]
                .as_str()
                .and_then(|id| data.range_grids(id))
                .unwrap_or_default();
            tpl.skill = None;
            tpl.skill_range = None;
            tpl.skill_switch = None;
            tpl.comp_talents.clear();
            tpl.equipment_effects.clear();
            tpl.equipment_tokens.clear();
            tpl.equipment_talent_hosts.clear();
            tpl.equipment_token_hosts.clear();
            tpl.equipment_mode_plans.clear();
            tpl.equipment_family_hosts.clear();
            tpl.equipment_charge_plan=None;
            tpl.passive_talents.clear();
            tpl.aura_talents.clear();
            tpl.global_talents.clear();
            tpl.small_a_talents.clear();
            tpl.small_b_talents.clear();tpl.small_c_talents.clear();tpl.misc_talents.clear();
            tpl.comp_talent_idx.clear();
            tpl.cond_parts.clear();
            if let Some(p)=crate::module_runtime_effects::placement(raw){tpl.equipment_talent_hosts.push(std::sync::Arc::new(p));}
            if let Some(plan)=self.ops[ti].equipment_tokens.get(token) {
                tpl.comp_talents=plan.abilities.clone();
                tpl.equipment_effects=plan.effects.clone();
                tpl.equipment_token_hosts=plan.token_hosts.clone();
                tpl.equipment_mode_plans=plan.mode_plans.clone();
                tpl.cond_parts=plan.parts.iter().cloned().enumerate().map(|(i,p)|(format!("module:{token}:{i}"),p)).collect();
            }
            tpl.refusals.clear();
            tpl.default_mode_index = Some(0);
            tpl.predefined = true;
            tpl.profession = "TOKEN".into();
            tpl.relic_extra_professions.clear();
            tpl.damage_type = if raw["description"]
                .as_str()
                .is_some_and(|s| s.contains("法术"))
                || matches!(p.kind, Kind::DroneAura | Kind::Arc | Kind::Remnants | Kind::LingAttack)
            {
                DamageType::Magical
            } else {
                DamageType::Physical
            };
            let mut count = 0;
            let mut max = last["data"]["maxDeckStackCnt"].as_u64().unwrap_or(10) as u32;
            for t in talents {
                if t["tokenKey"].as_str().is_some()
                    || p.kind==Kind::Equipment && t["description"].as_str().is_some_and(|s|s.contains("支援装置"))
                    || t["description"]
                        .as_str()
                        .is_some_and(|d| d.contains("可以使用") || d.contains("携带"))
                {
                    // [STUB RechargeToken] Initial carry count belongs to prose;
                    // maxDeckStackCnt and the talent's cnt may describe capacity.
                    let board=crate::skill::blackboard(&t["blackboard"]);
                    let text=crate::skill::render(t["description"].as_str().unwrap_or(""),&board).0;
                    count=crate::talent_passive_tokens::carry_count(&text).unwrap_or_else(||
                        board.get("cnt").copied().unwrap_or_else(||f64::from(t["tokenKey"].as_str().is_some())) as u32);
                    max = owned_cap(t["description"].as_str().unwrap_or(""), max.max(count));
                }
            }
            if let Some(id) = selected["skillId"].as_str() {
                let text = data.skill_table[id]["levels"][sc.main_skill_lvl.saturating_sub(1)]
                    ["description"]
                    .as_str()
                    .unwrap_or("");
                max = owned_cap(text, max.max(count));
            }
            if p.deck_max_stack > 0 {
                max = p.deck_max_stack;
            }
            let token_skill = raw["skills"][sc.skill_index]["skillId"]
                .as_str()
                .or_else(|| raw["skills"][0]["skillId"].as_str());
            // [STUB TokenData] A token's authored levels are independent of
            // its host's mastery. Invariant one-level token skills keep level 1.
            let token_level=token_skill.map(|id|{
                let levels=data.skill_table[id]["levels"].as_array().expect("token skill levels");
                &levels[sc.main_skill_lvl.saturating_sub(1).min(levels.len().checked_sub(1).expect("nonempty token skill levels"))]
            });
            if p.kind==Kind::TacticalPoint {
                if let Some(range)=token_level.and_then(|lv|lv["rangeId"].as_str()){tpl.range=data.range_grids(range).expect("tactical point range");}
            }
            let prepare = token_level
                .and_then(|lv| lv["spData"]["spCost"].as_f64())
                .map(Fp::from_data)
                .unwrap_or(Fp::ZERO);
            if let Some(grids) = token_level
                .and_then(|lv| lv["rangeId"].as_str())
                .and_then(|id| data.range_grids(id).map(|grids| (id, grids)))
            {
                self.range_grids.insert(grids.0.into(), grids.1);
            }
            let mut deploy_cap = last["data"]["maxDeployCount"].as_u64().unwrap_or(0) as u32;
            let mut lifetime = Fp::ZERO;
            let mut barrier = Fp::ZERO;
            for talent in selected_talent(raw, sc.evolve_phase, sc.level, sc.potential_rank) {
                let board = crate::skill::blackboard(&talent["blackboard"]);
                if let Some(value) = board.get("skill@duration") {
                    lifetime = Fp::from_data(*value);
                }
                if talent["description"].as_str().is_some_and(|text| text.contains("屏障")) {
                    if let Some(value) = board.get("hp_ratio") {
                        barrier = Fp::from_data(*value);
                    }
                }
                if let Some(value) = board.get("max_deck_stack_cnt").filter(|v| **v > 0.0) {
                    max = *value as u32;
                }
                if let Some(value) = board.get("max_deploy_count").filter(|v| **v > 0.0) {
                    deploy_cap = *value as u32;
                }
            }
            let index = self.ops.len();
            if p.kind==Kind::Typewriter {
                // [STUB RangedAttackWithExtraActions] Carrying the selected
                // skill scales the token's table respawn time even before use.
                let skill=crate::skill::compile_for(&data.skill_table,token_skill.expect("typewriter skill link"),sc.main_skill_lvl,Some(token)).expect("typewriter selected level");
                let plan=skill.prefab.as_ref().and_then(|s|s.ranged_extra.clone()).expect("typewriter extra projectile plan");
                let respawn=value("respawnTime").expect("typewriter table respawn time").mul(plan.v("respawn_time"));
                self.ranged_extra_runtime.token_plans.insert(index,plan);
                self.ranged_extra_runtime.token_respawn.insert(ti,respawn);
                lifetime=selected_talent(raw,sc.evolve_phase,sc.level,sc.potential_rank).into_iter().find_map(|t|crate::skill::blackboard(&t["blackboard"]).get("interval").copied()).map(Fp::from_data).expect("typewriter table lifetime");
            }
            if let Some(profile)=self.passive_token_template(ti).cloned(){
                count=profile.initial;max=profile.max;deploy_cap=profile.cap;lifetime=profile.life.unwrap_or(Fp::ZERO);
                if let Some(skill)=profile.mirror{tpl.skill=Some(skill);}
            }
            // [STUB DeckMaxStackModifier] The trait raises capacity, not the
            // talent's initial number of cards; normal recharge clamps here.
            max=self.equipment_token_capacity(ti,max);
            self.classes.push(token.into());
            self.ops.push(tpl);
            self.summons_runtime.stocks.insert(
                ti,
                Stock {
                    token: token.into(),
                    template: index,
                    count,
                    max,
                    prepare,
                    deploy_cap,
                    lifetime,
                    barrier,
                    must_be_empty: crate::optalent::trait_text(owner).contains("陷阱无法放置于敌人已在") || raw["description"]
                        .as_str()
                        .is_some_and(|d| d.contains("敌人已在")),
                },
            );
        }
    }
    fn summons_plan(&self, owner: Uid) -> Option<Arc<Plan>> {
        let ti=self.world.op.get(owner as usize)?.as_ref()?.template as usize;
        self.ops.get(ti).and_then(|t|t.skill.as_ref()).and_then(|s|s.prefab.as_ref()).and_then(|p|p.summons.clone()).or_else(||self.passive_token_plan(owner)).or_else(||self.ops[ti].aura_talents.iter().find_map(|p|p.summon.clone())).or_else(||crate::module_runtime_wave54_rosmon::summon_plan(&self.ops[ti]))
    }
    pub(crate) fn small_a_token_card(&self,host:usize)->Option<usize>{self.summons_runtime.stocks.get(&host).map(|s|s.template)}
    pub(crate) fn small_a_svash_stacks(&self,card:usize,owner:Option<Uid>)->u32{self.summons_runtime.svash_pending.get(&card).filter(|v|Some(v.0)==owner).map_or(0,|v|v.1)}
    pub fn crowd_summon_stock(&self, owner: Uid) -> u32 {
        if let Some(n)=self.small_a_device_stock(owner){return n;}
        if let Some(n)=self.passive_device_stock(owner){return n;}
        self.world
            .op
            .get(owner as usize)
            .and_then(|o| o.as_ref())
            .and_then(|o| self.summons_runtime.stocks.get(&(o.template as usize)))
            .map_or(0, |s| s.count)
    }
    pub fn crowd_summon_upgrade_level(&self, token: Uid) -> u32 {
        self.summons_runtime
            .units
            .get(&token)
            .map_or(0, |token| token.upgrade)
    }
    pub fn crowd_summon_is_special(&self, token: Uid) -> bool {
        self.summons_runtime.units.get(&token).is_some_and(|token|token.advanced)
    }
    pub(crate) fn summon_gain(&mut self, owner: Uid, count: u32) -> u32 {
        if let Some(n)=self.small_a_gain_device(owner,count){return n;}
        let Some(ti) = self.world.op[owner as usize]
            .as_ref()
            .map(|o| o.template as usize)
        else {
            return 0;
        };
        if self.passive_device_stock(owner).is_some(){
            // [STUB RechargeToken] This producer's selected token card owns
            // capacity even when no generic crowd-summon stock is installed.
            return match self.passive_gain_device(owner,count){Ok(n)=>n,Err(e)=>{self.refuse(crate::backend::Mech::OperatorTalent,e);0}};
        }
        if let Some(stock) = self.summons_runtime.stocks.get_mut(&ti) {
            let previous = stock.count;
            stock.count = stock.count.saturating_add(count).min(stock.max);
            stock.count - previous
        } else {
            0
        }
    }
    pub(crate) fn literal_summon_stock_config(&mut self,o:Uid,count:u32,max:u32,cap:u32){
        let ti=self.world.op[o as usize].as_ref().unwrap().template as usize;
        let max=self.equipment_token_capacity(ti,max);
        if let Some(s)=self.summons_runtime.stocks.get_mut(&ti){s.count=count;s.max=max;s.deploy_cap=cap;}
    }
    pub(crate) fn summon_reset_stock(&mut self, owner: Uid, count: u32, deploy_cap: u32) {
        let Some(ti) = self.world.op[owner as usize].as_ref().map(|op| op.template as usize) else { return };
        if let Some(stock) = self.summons_runtime.stocks.get_mut(&ti) {
            stock.count = count.min(stock.max);
            stock.max = stock.max.max(count);
            stock.count = count;
            stock.deploy_cap = deploy_cap;
        }
    }
    fn summon_scope(&self, owner: Uid, target: Uid) -> bool {
        let Some(op) = self.world.op[owner as usize].as_ref() else {
            return false;
        };
        let cell = World::cell_of(self.world.pos[target as usize]);
        if cell.row < 0
            || cell.col < 0
            || cell.row >= self.level.height
            || cell.col >= self.level.width
        {
            return false;
        }
        let bit = (cell.row * self.level.width + cell.col) as usize;
        op.range_bits
            .get(bit / 64)
            .is_some_and(|b| b & (1 << (bit % 64)) != 0)
    }
    fn summon_targets(&self, owner: Uid, centre: Option<(Fp, Fp)>, radius: Fp) -> Vec<Uid> {
        self.live_hostiles().iter()
            .copied()
            .filter(|&t| {
                self.world.alive[t as usize]
                    && self.world.abnormal[t as usize] & ABN_TARGET_FREE_SET == 0
                    && centre.map_or_else(
                        || self.summon_scope(owner, t),
                        |p| near(self.world.pos[t as usize], p, radius),
                    )
            })
            .collect()
    }
    fn svash_reveal(&mut self, source: Uid, target: Uid, life: Fp) {
        self.summons_runtime
            .revealed_states
            .entry(target)
            .or_insert(self.world.state_abn[target as usize] & ABN_INVISIBLE);
        let until = self.play_time + life;
        self.summons_runtime
            .revealed_until
            .entry(target)
            .and_modify(|end| *end = (*end).max(until))
            .or_insert(until);
        self.world.state_abn[target as usize] &= !ABN_INVISIBLE;
        let pre = self.world.attrs[target as usize];
        self.recompute_attrs(target, &pre);
        let mut spec = BuffSpec::simple(
            "svash_cold_reveal",
            SourceKind::Skill,
            Some(life),
            vec![],
        );
        spec.abnormal_immune = ABN_INVISIBLE;
        spec.native_abnormal_immune = Ok(1i64 << 9); // [STUB Reveal] 隐匿失效。
        spec.refresh_when_stack_max = true;
        let spec = self.buffs.register(spec);
        self.add_buff(spec, target, Some(source));
    }
    fn svash_s3_reveal(&mut self, owner: Uid) -> Vec<Uid> {
        let targets: Vec<_> = self.live_hostiles().iter()
            .copied()
            .filter(|&target| {
                self.world.alive[target as usize]
                    && self.world.abnormal[target as usize]
                        & (ABN_TARGET_FREE_SET & !ABN_INVISIBLE)
                        == 0
                    && self.multi_target_in_range(owner, target)
            })
            .collect();
        for target in &targets {
            self.svash_reveal(owner, *target, self.dt);
        }
        targets
    }
    fn svash_area(&mut self, source: Uid, plan: &Plan) {
        let Some(grids) = self.range_grids.get(&plan.range).cloned() else {
            self.refuse(
                crate::backend::Mech::SkillCastOther,
                format!("Svash2 range {} is not in range_table", plan.range),
            );
            return;
        };
        let Some(op) = self.world.op[source as usize].as_ref() else {
            return;
        };
        let (tile, direction) = (op.tile, op.range_dir);
        let mut targets: Vec<_> = self.live_hostiles().iter()
            .copied()
            .filter(|&target| {
                self.world.alive[target as usize]
                    && self.world.abnormal[target as usize]
                        & (ABN_TARGET_FREE_SET & !ABN_INVISIBLE)
                        == 0
                    && grids.iter().any(|&(row, col)| {
                        let (row, col) = super::deploy::rotate(row, col, direction);
                        World::cell_of(self.world.pos[target as usize])
                            == Cell {
                                row: tile.row + row,
                                col: tile.col + col,
                            }
                    })
            })
            .collect();
        targets.sort_by_key(|&target| {
            (-self.native_hatred(target), self.remaining_distance(target), target)
        });
        targets.truncate(plan.targets);
        let amount = self.world.stats[source as usize].atk.mul(plan.scale);
        for target in targets {
            self.deal_damage(
                source,
                target,
                amount,
                DamageType::Physical,
                Fp::ZERO,
                Fp::ZERO,
            );
            if self.world.alive[target as usize] {
                self.literal_cc_status(source, target, "cold", plan.cold);
                self.svash_reveal(source, target, plan.cold);
            }
        }
    }
    pub(crate) fn svash_eye_cost(&self,o:Uid)->Option<i64>{let host=self.world.op[o as usize].as_ref()?.template as usize;let stock=self.summons_runtime.stocks.get(&host)?;Some(self.ops[stock.template].cost)}
    pub(crate) fn svash_deck_order(&self, owner: Uid) -> Option<Vec<Option<usize>>> {
        let host = self.world.op[owner as usize].as_ref()?.template as usize;
        let stock = self.summons_runtime.stocks.get(&host)?;
        let mut cards: Vec<(i64, usize, Option<usize>)> = (0..self.n_squad)
            .filter(|&ti| {
                self.cards[ti].on_field.is_none() && self.frame >= self.cards[ti].ready_frame
            })
            .map(|ti| (self.card_cost(ti), ti, Some(ti)))
            .collect();
        cards.push((self.ops[stock.template].cost, usize::MAX, None));
        cards.sort_by_key(|&(cost, index, _)| (cost, index));
        Some(cards.into_iter().map(|(_, _, card)| card).collect())
    }
    fn svash_s2_cast(&mut self, owner: Uid, plan: &Plan) {
        self.svash_area(owner, plan);
        let Some(order) = self.svash_deck_order(owner) else {
            return;
        };
        let Some(eye) = order.iter().position(Option::is_none) else {
            return;
        };
        // [STUB Svash2Skchr2CardIconPluginTalent] The first talent sorts the
        // hand by deployment cost. The eye occupies its token-cost position;
        // unstated tie handling uses squad order, with the eye last.
        let selected = order
            .iter()
            .enumerate()
            .filter_map(|(index, card)| card.map(|ti| (index, ti)))
            .min_by_key(|&(index, ti)| {
                let preferred = index > eye
                    && matches!(self.ops[ti].profession.as_str(), "WARRIOR" | "CASTER" | "SNIPER");
                (!preferred, index.abs_diff(eye), ti)
            });
        if let Some((_, ti)) = selected {
            self.ops[ti].card_cost_delta -= plan.svash_cost;
        }
        for ti in order[..eye].iter().flatten().copied() {
            let entry = self
                .summons_runtime
                .svash_pending
                .entry(ti)
                .or_insert((owner, 0));
            if entry.0 == owner {
                entry.1 = (entry.1 + 1).min(plan.deck_max_stack);
            }
        }
    }
    fn svash_s3_cast(&mut self, owner: Uid, plan: &Plan) {
        let host = self.world.op[owner as usize].as_ref().unwrap().template as usize;
        // [STUB Svash2Skchr3CardIconPluginTalent] Swap base card costs once
        // per battle. Equal highest costs prefer the three named professions.
        if self.summons_runtime.svash_cost_swapped.insert(host) {
            let pending: Vec<usize> = (0..self.n_squad)
                .filter(|&ti| {
                    self.cards[ti].on_field.is_none() && self.frame >= self.cards[ti].ready_frame
                })
                .collect();
            let lowest = pending.iter().copied().min_by_key(|&ti| (self.ops[ti].cost, ti));
            let highest = pending
                .iter()
                .copied()
                .map(|ti| (self.ops[ti].cost, ti))
                .max_by_key(|&(cost, _)| cost)
                .and_then(|(max, _)| {
                    pending
                        .iter()
                        .copied()
                        .filter(|&ti| self.ops[ti].cost == max)
                        .min_by_key(|&ti| {
                            (
                                !matches!(
                                    self.ops[ti].profession.as_str(),
                                    "WARRIOR" | "CASTER" | "SNIPER"
                                ),
                                ti,
                            )
                        })
                });
            if let (Some(low), Some(high)) = (lowest, highest) {
                if low != high {
                    let (low_cost, high_cost) = (self.ops[low].cost, self.ops[high].cost);
                    self.ops[low].cost = high_cost;
                    self.ops[high].cost = low_cost;
                }
            }
        }
        let before = self.cost;
        self.cost = (self.cost + plan.svash_cost)
            .min(self.level.options.max_cost.max(before));
        if self.cost != before {
            self.emit_cost_change(Some(owner), "svash_s3_start", before, self.cost);
        }
    }
    pub(crate) fn crowd_summons_on_operator_deploy(&mut self, uid: Uid) {
        self.ak_move_owner_deployed(uid);self.ak_tokens_owner_deployed(uid);
        self.passive_token_owner_born(uid);
        let Some(ti) = self.world.op[uid as usize]
            .as_ref()
            .map(|op| op.template as usize)
            .filter(|&ti| ti < self.n_squad)
        else {
            return;
        };
        let Some((owner, count)) = self.summons_runtime.svash_pending.remove(&ti) else {
            return;
        };
        let Some(plan) = self.summons_plan(owner).filter(|p| p.kind == Kind::SvashS2) else {
            return;
        };
        for _ in 0..count {
            if self.world.alive[uid as usize] {
                self.svash_area(uid, &plan);
            }
        }
    }
    pub(crate) fn summon_free_cells(&self, owner: Uid, count: usize) -> Vec<Cell> {
        let Some(op) = self.world.op[owner as usize].as_ref() else {
            return vec![];
        };
        let mut cells = vec![];
        for row in 0..self.level.height {
            for col in 0..self.level.width {
                let i = (row * self.level.width + col) as usize;
                if self.level.tiles[i].walkable()
                    && self.op_at_cell[i].is_none()
                    && op
                        .range_bits
                        .get(i / 64)
                        .is_some_and(|b| b & (1 << (i % 64)) != 0)
                {
                    cells.push(Cell { row, col });
                }
            }
        }
        // Assumption where the text does not choose a tile: nearest enemy,
        // then closest to owner and map order; no battle-result fitting.
        cells.sort_by_key(|c| {
            let pos = crate::route::centre(*c);
            let distance = self.live_hostiles().iter()
                .filter(|&&t| self.world.alive[t as usize])
                .map(|&t| {
                    let p = self.world.pos[t as usize];
                    let x = pos.0 - p.0;
                    let y = pos.1 - p.1;
                    x.mul(x) + y.mul(y)
                })
                .min()
                .unwrap_or(Fp::ZERO);
            (
                distance,
                (c.row - op.tile.row).abs() + (c.col - op.tile.col).abs(),
                c.row,
                c.col,
            )
        });
        cells.truncate(count);
        cells
    }
    fn summon_modifier(
        &mut self,
        source: Uid,
        target: Uid,
        key: &str,
        life: Option<Fp>,
        mods: Vec<(Attr, FormulaItem, Fp)>,
    ) -> Option<u32> {
        let spec = self
            .buffs
            .register(BuffSpec::simple(key, SourceKind::Skill, life, mods));
        self.add_buff(spec, target, Some(source))
    }
    fn summon_mcgraf_rush(&mut self, host: Uid, token: Uid, p: &Plan) {
        let (direction, start) = {
            let op = self.world.op[token as usize].as_ref().unwrap();
            (op.range_dir, op.tile)
        };
        let (dr, dc) = super::deploy::rotate(0, 1, direction);
        let mut current = start;
        let mut collided = self.live_hostiles().iter().any(|&enemy| {
            self.world.alive[enemy as usize] && World::cell_of(self.world.pos[enemy as usize]) == start
        });
        for _ in 0..(self.level.width + self.level.height) {
            if collided {
                break;
            }
            let next = Cell {
                row: current.row + dr,
                col: current.col + dc,
            };
            if next.row < 0
                || next.col < 0
                || next.row >= self.level.height
                || next.col >= self.level.width
            {
                break;
            }
            let enemy = self.live_hostiles().iter().any(|&uid| {
                self.world.alive[uid as usize] && World::cell_of(self.world.pos[uid as usize]) == next
            });
            if enemy || !self.level.tiles[(next.row * self.level.width + next.col) as usize].walkable() {
                collided = true;
                break;
            }
            current = next;
        }
        if current != start {
            let old = (start.row * self.level.width + start.col) as usize;
            let new = (current.row * self.level.width + current.col) as usize;
            self.op_at_cell[old] = None;
            self.op_at_cell[new] = Some(token);
            self.world.op[token as usize].as_mut().unwrap().tile = current;
            self.world.pos[token as usize] = crate::route::centre(current);
            self.tile_sync_unit(token);
            self.rebuild_range(token);
        }
        if !collided {
            return;
        }
        let centre = self.world.pos[token as usize];
        for target in self.summon_targets(host, Some(centre), p.radius) {
            self.deal_damage(
                host,
                target,
                self.world.stats[host as usize].atk.mul(p.scale),
                DamageType::Physical,
                Fp::ZERO,
                Fp::ZERO,
            );
            if let Some(old) = self.summons_runtime.weak.remove(&target) {
                self.remove_buff(old.buff, "summon_mcgraf_weak_refresh");
            }
            // Assumption for the unstated decay duration: 50% falls linearly
            // to zero over five seconds, then the ordinary buff is removed.
            let spec = self.buffs.register(BuffSpec::simple(
                "summon_mcgraf_weak",
                SourceKind::Skill,
                Some(Fp::from_int(5)),
                vec![(Attr::Atk, FormulaItem::Multiplier, Fp::from_data(-0.5))],
            ));
            if let Some(buff) = self.add_buff(spec, target, Some(host)) {
                self.summons_runtime.weak.insert(
                    target,
                    Weak {
                        spec,
                        buff,
                        start: self.play_time,
                    },
                );
            }
        }
    }
    pub fn spawn_crowd_token(
        &mut self,
        host: Uid,
        cell: Cell,
        direction: Direction,
        p: &Plan,
        end: Option<Fp>,
    ) -> Option<Uid> {
        // The medical-drone text specifies automatic destruction after 10 seconds.
        let end = end.or((p.kind == Kind::MedicalDrone).then_some(self.play_time + Fp::from_int(10)));
        if !self.small_b_token_cell_allowed(host,cell){return None;}
        let host_op = self.world.op[host as usize].as_ref()?.clone();
        let stock = self
            .summons_runtime
            .stocks
            .get(&(host_op.template as usize))?
            .clone();
        let end = if self.active_extra_plan(host).is_some_and(|p|p.kind==crate::prefab_active_extra::Kind::Relay) && self.skill_state(host).is_some_and(|s|s.active.is_some()) {None}else{end.or((stock.lifetime > Fp::ZERO).then_some(self.play_time + stock.lifetime))};
        let index = (cell.row * self.level.width + cell.col) as usize;
        if cell.row < 0
            || cell.col < 0
            || cell.row >= self.level.height
            || cell.col >= self.level.width
            || self.op_at_cell[index].is_some()
        {
            return None;
        }
        let tpl = self.ops[stock.template].clone();
        // The serialized token root determines its native lifecycle. A
        // crowd-summoned Token is not automatically a Trap (and its recycle
        // delay comes from Character.OnReset, not Trap prefab fields).
        let native_kind=match crate::token_native_roots::kind(&stock.token) {
            Ok(kind)=>kind,
            Err(why)=>{self.refuse(crate::backend::Mech::Component,why);return None;}
        };
        let occupied=match self.equipment_token_host_occupied_for(host,&stock.token){Ok(n)=>n,Err(e)=>{self.refuse(crate::backend::Mech::CharPotentialTrustModule,e);return None;}};
        if self.act44_current_deployed()+occupied>self.level.options.character_limit{return None;}
        let mut raw = [Fp::ZERO; N_ATTR];
        for (a, v) in [
            (Attr::MaxHp, tpl.max_hp),
            (Attr::Atk, tpl.atk),
            (Attr::Def, tpl.def),
            (Attr::MagicResistance, tpl.res),
            (Attr::AttackSpeed, tpl.attack_speed),
            (Attr::BaseAttackTime, tpl.base_attack_time),
            (Attr::BlockCnt, Fp::from_int(tpl.block_cnt)),
            (Attr::SpRecoverRatio, Fp::ONE),
            (Attr::SlowDown, Fp::ONE),
        ] {
            raw[a.idx()] = v;
        }
        let attrs = AttrSet::new(raw);
        let pos = crate::route::centre(cell);
        let uid = self.world.spawn_unborn(
            Side::Ally,
            (self.level.enemies.len() + stock.template) as u16,
            pos,
            attrs,
        );
        let u = uid as usize;
        self.world.unit_meta[u] = crate::world::UnitMeta {
            native_kind,
            player_side: 0,
            category: 1,
            filter_tags: vec![],
            id: stock.token.clone(),
            created_time: self.play_time,
            token_host: Some(host),
            actual_character: true,
            predefined: true,
        };
        self.world.motion[u].mode = i32::from(tpl.airborne_on_deploy);
        self.world.motion[u].path_mode = i32::from(tpl.airborne_on_deploy);
        self.buffs.ensure_owner(uid);
        self.deploy_seq += 1;
        let bits = crate::grid_range::GridRange::from_grid(self.level.width,self.level.height,cell,direction,&tpl.range);
        self.world.op[u] = Some(OperatorComp {
            template: stock.template as u16,
            tile: cell,
            melee: tpl.melee,
            deploy_seq: self.deploy_seq,
            range_bits: bits,
            range_dir: direction,
            range_extend: 0,
            skill:tpl.skill.as_ref().map(|s|crate::world::SkillState{def:stock.template as u16,sp:s.init_sp,charges:0,active:None}),
            fly_first: false,
            selector: Selector::Advanced,
            deployed_at: self.play_time,
            cond: vec![],
            skill_buffs: vec![],
        });
        self.world.op_state[u] = super::combat::OP_IDLE;
        self.world.attack[u] = Some(Attack {
            timer: PeriodicTimer::new_ready(
                tpl.base_attack_time
                    .mul(Fp::from_int(100))
                    .div(tpl.attack_speed),
            ),
            damage_type: tpl.damage_type,
            penetrate_ratio: Fp::ZERO,
            penetrate_fixed: Fp::ZERO,
        });
        if tpl.block_cnt > 0 {
            self.world.blocker[u] = Some(Blocker {
                capacity: tpl.block_cnt,
                used: 0,
            });
        }
        self.op_at_cell[index] = Some(uid);
        self.live_ops.push(uid);
        self.summons_runtime.units.insert(
            uid,
            Token {
                host,
                kind:if self.passive_token_profile(host).is_some_and(|p|p.auto.is_some()){Kind::TacticalPoint}else{p.kind},
                end,
                ready: self.play_time + if p.remote { stock.prepare } else { Fp::ZERO },
                chain_at: None,
                last_target: None,
                advanced: false,
                upgrade: 0,
            },
        );
        // [STUB Summon/Necras] Keep the selected skill's special-servant
        // passive; the independent global callback handles talent birth effects.
        if p.kind==Kind::Necras&&self.summons_plan(host).is_some_and(|p|p.necras.is_some())
            &&!self.summons_runtime.units.iter().any(|(&a,t)|t.host==host&&t.advanced&&self.world.alive[a as usize]){
            self.summons_runtime.units.get_mut(&uid).unwrap().advanced=true;
        }
        if let Err(reason)=self.publish_unit_unity_created(uid) {self.unit_unity_creation_error(reason);return None;}
        self.comp_init_before_born(uid);
        self.owner_born_event(uid);
        self.small_a_token_created(host,uid);
        if self.global_talent_token_created(host,uid){self.summons_runtime.units.get_mut(&uid).unwrap().advanced=true;}
        // [STUB WholeBarrier] The inherited talent creates this same birth
        // barrier in its own overflow-aware pool during the spawn callbacks.
        // Only tokens without that real consumer use the ordinary shield pool.
        if stock.barrier > Fp::ZERO && !self.small_b_owns_whole_barrier(uid) {
            if let Some(end) = end {
                let amount = self.world.stats[u].max_hp.mul(stock.barrier);
                self.grant_healing_shield(
                    host,
                    uid,
                    amount,
                    amount,
                    (end - self.play_time).max(Fp::ZERO),
                    None,
                );
            }else{
                // [STUB BornBarrier] A defined birth barrier is independent
                // of whether the actual token has a finite lifetime.
                self.grant_permanent_healing_shield(host,uid,self.world.stats[u].max_hp.mul(stock.barrier));
            }
        }
        let attrs = self.world.attrs[u];
        let hp = self.world.hp[u];
        let cost = self.cost;
        let src = self.world.uref(uid);
        self.emit(EventKind::Deploy, Some(src), None, || Payload::Deploy {
            row: cell.row,
            col: cell.col,
            dir: super::deploy::dir_name(direction),
            cost_pre: cost,
            cost_post: cost,
            hp,
            attrs,
        });
        if matches!(p.kind, Kind::Trap | Kind::AutoMine | Kind::Remnants | Kind::MedicalDrone | Kind::SvashS2 | Kind::SvashS3) {
            self.world.state_abn[u] |= crate::buff::ABN_TARGET_FREE;
            self.world.abnormal[u] |= crate::buff::ABN_TARGET_FREE;
        }
        self.tile_sync_unit(uid);
        self.comp_attach_common_born(uid);
        self.cond_on_deploy(uid);
        self.passive_token_created(host,uid);
        self.rosmon54_token_created(host,uid);
        self.equipment_mode_token_spawned(host,uid);
        self.talent_probability_cost_on_token_deploy(uid);
        if let Some(active) = self.summons_runtime.active.get(&host).cloned() {
            self.summon_apply_token_mods(host, uid, &active.plan);
        }
        self.relic_on_born(uid);
        if !self.owner_post_born_event(uid) { return Some(uid); }
        if p.kind == Kind::Mcnist {
            self.summon_mcgraf_rush(host, uid, p);
        }
        if matches!(p.kind, Kind::Obelisk | Kind::Equipment) {
            for target in self.summon_targets(host, Some(pos), p.radius) {
                if p.scale > Fp::ZERO {
                    self.deal_damage(
                        host,
                        target,
                        self.world.stats[host as usize].atk.mul(p.scale),
                        p.dtype,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                }
                if p.stun > Fp::ZERO && !self.rosmon54_managed_token(uid) {
                    self.literal_cc_status(host, target, "stun", p.stun);
                }
            }
        }
        self.runtime_module_token_created(host,uid);
        self.ammo_token_spawned(host, uid);
        self.small_c_token_created(host,uid);
        self.hunter_token_spawned(host,uid);
        self.target_tokens_spawned(host,uid);
        self.ak_anchor_spawned(host,uid);self.ak_tokens_spawned(host,uid);
        self.dependency_spawned(host,uid);

        Some(uid)
    }
    pub(crate) fn refresh_or_spawn_ephemeral(&mut self,owner:Uid,cell:Cell,end:Fp){
        if let Some((&uid,_))=self.summons_runtime.units.iter().find(|(&uid,t)|t.host==owner&&t.kind==Kind::EphemeralMelee&&self.world.alive[uid as usize]&&self.world.op[uid as usize].as_ref().is_some_and(|o|o.tile==cell)){
            self.summons_runtime.units.get_mut(&uid).unwrap().end=Some(end);return;
        }
        let direction=self.world.op[owner as usize].as_ref().unwrap().range_dir;
        let p=Plan{kind:Kind::EphemeralMelee,..Default::default()};
        self.spawn_crowd_token(owner,cell,direction,&p,Some(end));
    }
    pub(crate) fn set_crowd_token_end(&mut self,uid:Uid,end:Option<Fp>)->bool{if let Some(t)=self.summons_runtime.units.get_mut(&uid){t.end=end;true}else{false}}
    pub(crate) fn recycle_crowd_token(&mut self,uid:Uid){
        self.summons_runtime.units.remove(&uid);
        if self.world.alive[uid as usize]{self.finish_unit_code(uid,None,"withdraw",crate::world::finish::WITHDRAW);}
    }
    pub(crate) fn finish_literal_field_tokens(&mut self,owner:Uid){
        let units:Vec<_>=self.summons_runtime.units.iter().filter(|(_,t)|t.host==owner&&matches!(t.kind,Kind::TacticalPoint|Kind::EphemeralMelee)).map(|(&u,_)|u).collect();
        for u in units{self.summons_runtime.units.remove(&u);if self.world.alive[u as usize]{self.finish_unit_code(u,None,"withdraw",crate::world::finish::WITHDRAW);}}
        self.summons_runtime.tactical_pending.retain(|(o,_,_,_)|*o!=owner);
    }
    /// Ordinary deployScript handling: card stock, tile availability and DP
    /// are checked before a real Token is located on the field.
    pub(crate) fn crowd_summon_player_input(&mut self) {
        let mut i = 0;
        while let Some(order) = self.deploy_queue.get(i).cloned() {
            if order.tick > self.frame {
                break;
            }
            if !crate::crowd_summons::is_summon_deploy_id(&order.char_id) {
                i += 1;
                continue;
            }
            let (owner,stock,p)=match self.crowd_deploy_check(&order){Ok(v)=>v,Err(_)=>{i+=1;continue;}};
            let cell=Cell{row:order.row,col:order.col};
            if self.active_support_has_devices(owner) {
                let index=(cell.row*self.level.width+cell.col) as usize;
                let target=self.op_at_cell.get(index).copied().flatten();
                let cost=self.native_spawn_token_cost(Some(owner),stock.template,self.ops[stock.template].cost);
                if self.cost<cost || target.is_none_or(|t|!self.active_support_deploy_device(owner,t,self.remaining_token_cap(&stock.token,stock.deploy_cap))) {i+=1;continue;}
                self.cost-=cost;self.equipment_wave48_c_token_paid(owner);
                self.summons_runtime.stocks.get_mut(&(self.world.op[owner as usize].as_ref().unwrap().template as usize)).unwrap().count-=1;
                self.deploy_queue.remove(i);continue;
            }
            if self.global_device_plan(owner).is_some()||self.active_extra_plan(owner).is_some_and(|p|p.kind==crate::prefab_active_extra::Kind::Devices) {
                let index=(cell.row*self.level.width+cell.col) as usize;
                let target=self.op_at_cell.get(index).copied().flatten();
                let cost=self.native_spawn_token_cost(Some(owner),stock.template,self.ops[stock.template].cost);
                if self.cost<cost || target.is_none_or(|t|!self.active_extra_deploy_device(owner,t,self.remaining_token_cap(&stock.token,stock.deploy_cap))) {i+=1;continue;}
                self.cost-=cost;self.equipment_wave48_c_token_paid(owner);
                self.summons_runtime.stocks.get_mut(&(self.world.op[owner as usize].as_ref().unwrap().template as usize)).unwrap().count-=1;
                self.deploy_queue.remove(i);continue;
            }
            let cost=self.native_spawn_token_cost(Some(owner),stock.template,self.ops[stock.template].cost);
            let Some(uid) = self.spawn_crowd_token(owner, cell, order.direction, &p, None) else {
                i += 1;
                continue;
            };
            self.trait_summon_selected(owner,cell);
            self.cost -= cost;self.equipment_wave48_c_token_paid(owner);
            self.summons_runtime
                .stocks
                .get_mut(&(self.world.op[owner as usize].as_ref().unwrap().template as usize))
                .unwrap()
                .count -= 1;
            self.deploy_queue.remove(i);
            self.ammo_token_deployed(owner, uid);
            self.passive_token_manual_deploy(owner,uid,&p);
            // A player's trap card placement is complete; its effect is
            // deferred until the authored trigger condition is reached.
        }
    }
    pub(crate) fn crowd_deploy_check(&self,order:&crate::snapshot::DeployOrder)->Result<(Uid,Stock,Arc<Plan>),String>{
            let found = self.live_ops.iter().copied().find_map(|owner| {
                let op = self.world.op[owner as usize].as_ref()?;
                let stock = self.summons_runtime.stocks.get(&(op.template as usize))?;
                // Dedicated device producers consume their own inventory.
                // A rejected empty device card must not fall through to this
                // second card store and manufacture another deployment.
                (self.passive_device_stock(owner).is_none()
                    && self.small_a_device_stock(owner).is_none()
                    && self.world.alive[owner as usize]
                    && stock.token == order.char_id
                    && stock.count > 0)
                    .then_some((owner, stock.clone()))
            });
            let Some((owner, stock)) = found else {
                return Err("summon_condition_not_ready".into());
            };
            let Some(p) = self.summons_plan(owner) else {
                return Err("summon_condition_not_ready".into());
            };
            if p.kind == Kind::SvashS3 && !self.summons_runtime.active.contains_key(&owner) {
                return Err("summon_condition_not_ready".into());
            }
            let cell = Cell {
                row: order.row,
                col: order.col,
            };
            if !self.trait_summon_can_deploy(owner,cell) || !self.small_c_token_can_deploy(owner,cell){return Err("summon_condition_not_ready".into());}
            if !self.tv_tokens_can_deploy(owner,cell) || self.ak_anchor_can_deploy(owner,cell)==Some(false) {return Err("summon_condition_not_ready".into());}
            // [STUB TacticalPoint] Tactical summons can only be deployed in
            // their host's attack range, as stated by their token descriptions.
            if (p.kind==Kind::TacticalPoint || self.passive_token_profile(owner).is_some_and(|p|p.auto.is_some()||matches!(p.role,crate::talent_passive_tokens::Role::Copy|crate::talent_passive_tokens::Role::Scout))) && self.world.op[owner as usize].as_ref().is_none_or(|op|{
                cell.row<0 || cell.col<0 || cell.row>=self.level.height || cell.col>=self.level.width
                    || !op.range_bits.get((cell.row*self.level.width+cell.col) as usize/64).is_some_and(|bits|bits&(1u64<<((cell.row*self.level.width+cell.col)%64))!=0)
            }) {return Err("summon_condition_not_ready".into());}
            let Some(tile) = self.level.tile(cell) else {
                return Err("summon_condition_not_ready".into());
            };
            let cap=self.remaining_token_cap(&stock.token,stock.deploy_cap);
            if self.active_support_has_devices(owner) {
                let idx=(cell.row*self.level.width+cell.col) as usize;
                let target=self.op_at_cell[idx].ok_or("device_target_missing")?;
                let cost=self.native_spawn_token_cost(Some(owner),stock.template,self.ops[stock.template].cost);
                if self.cost<cost{return Err("insufficient_cost".into());}
                if !self.active_support_can_deploy_device(owner,target,cap){return Err("device_target_or_limit".into());}
                return Ok((owner,stock,p));
            }
            if self.global_device_plan(owner).is_some()||self.active_extra_plan(owner).is_some_and(|p|p.kind==crate::prefab_active_extra::Kind::Devices) {
                let idx=(cell.row*self.level.width+cell.col) as usize;
                let target=self.op_at_cell[idx].ok_or("device_target_missing")?;
                let cost=self.native_spawn_token_cost(Some(owner),stock.template,self.ops[stock.template].cost);
                if self.cost<cost{return Err("insufficient_cost".into());}
                if !self.active_extra_can_deploy_device(owner,target,cap){return Err("device_target_or_limit".into());}
                return Ok((owner,stock,p));
            }
            if !self.dependency_can_deploy(owner,cell){return Err("summon_condition_not_ready".into());}
            if !self.runtime_module_can_deploy(owner){return Err("summon_condition_not_ready".into());}
            let ranged_tile = (!self.ops[stock.template].melee && tile.buildable & 2 != 0)||crate::equipment_native_deck_misc::additional_buildable(&self.ops[stock.template],tile);
            let special_tile = self.ammo_token_can_deploy(owner, cell).unwrap_or(false);
            if !special_tile && !tile.walkable() && !ranged_tile && !(p.kind == Kind::Arc && tile.buildable & 2 != 0) {
                return Err("summon_condition_not_ready".into());
            }
            if self.remaining_token_cap(&stock.token,stock.deploy_cap) > 0
                && self
                    .summons_runtime
                    .units
                    .iter()
                    .filter(|(&uid,t)| t.host == owner && self.other_lz_tokens_deploy_counted(uid))
                    .count()
                    >= self.remaining_token_cap(&stock.token,stock.deploy_cap) as usize
            {
                return Err("summon_condition_not_ready".into());
            }
            if stock.must_be_empty
                && self.live_hostiles().iter().any(|&e| {
                    self.world.alive[e as usize]
                        && World::cell_of(self.world.pos[e as usize]) == cell
                })
            {
                return Err("summon_condition_not_ready".into());
            }
            let cost = self.native_spawn_token_cost(Some(owner),stock.template,self.ops[stock.template].cost);
            if self.cost < cost {return Err("insufficient_cost".into());}
        Ok((owner,stock,p))
    }
    pub(crate) fn session_crowd_cards(&self)->Vec<serde_json::Value>{
        self.summons_runtime.stocks.iter().map(|(&ti,s)|{
            let owner=self.cards.get(ti).and_then(|c|c.on_field);
            let count=owner.and_then(|o|self.passive_device_stock(o).or_else(||self.small_a_device_stock(o))).unwrap_or(s.count);
            let cost=owner.map(|o|self.native_spawn_token_cost(Some(o),s.template,self.ops[s.template].cost));
            serde_json::json!({"card":s.token,"kind":"summon","host":owner,"remaining":count,"cost":cost,"cooldown":0})
        }).collect()
    }
    /// A token's own manual skill order detonates it only after its table SP preparation.
    pub(crate) fn crowd_summon_manual_skill(&mut self,id:&str)->bool {self.crowd_summon_manual_skill_target(id,None)}
    pub(crate) fn crowd_summon_manual_skill_target(&mut self, id: &str,target_uid:Option<Uid>) -> bool {
        let token = self.summons_runtime.units.iter().find_map(|(&u, t)| {
            (self.world.alive[u as usize]
                && self.world.unit_meta[u as usize].id == id
                && target_uid.is_none_or(|wanted|wanted==u)
                && self.play_time >= t.ready)
                .then_some((u, t.clone()))
        });
        let Some((token, state)) = token else {
            return false;
        };
        let Some(p) = self.summons_plan(state.host) else {
            return false;
        };
        if !p.remote {
            return false;
        }
        self.summon_explode(token, &p);
        true
    }
    pub(crate) fn summon_necras_upgrade(&mut self, special: Uid, plan: &NecrasUpgrade) {
        let Some(token) = self.summons_runtime.units.get_mut(&special) else {
            return;
        };
        if token.upgrade >= plan.max {
            return;
        }
        token.upgrade += 1;
        let host = token.host;
        let mut spec = BuffSpec::simple(
            "necras_special_upgrade",
            SourceKind::Skill,
            None,
            vec![
                (Attr::Atk, FormulaItem::Multiplier, plan.atk),
                (Attr::Def, FormulaItem::Multiplier, plan.def),
                (Attr::MaxHp, FormulaItem::Multiplier, plan.max_hp),
                (Attr::MagicResistance, FormulaItem::Addition, plan.res),
                (Attr::BlockCnt, FormulaItem::Addition, plan.block),
                (Attr::AbilityRangeForwardExtend, FormulaItem::Addition, plan.range),
            ],
        );
        spec.override_type = OverrideType::Stack;
        spec.max_stack = plan.max as i32;
        let spec = self.buffs.register(spec);
        self.add_buff(spec, special, Some(host));
        self.target_tokens_upgraded(host,special);
        self.global_talent_token_upgraded(host,special);
    }
    pub(crate) fn crowd_summons_on_kill(&mut self, killer: Uid, victim: Uid) {
        if self.aura_plans(killer).iter().any(|p|p.kind==crate::talent_aura::Kind::Servant){return;}
        let Some(plan) = self.summons_plan(killer) else {
            return;
        };
        if plan.kind != Kind::Necras || !self.summon_scope(killer, victim) {
            return;
        }
        let Some(basic) = plan.necras_basic.clone() else {
            return;
        };
        let existing: Vec<_> = self
            .summons_runtime
            .units
            .iter()
            .filter(|(_, token)| {
                token.host == killer && token.kind == Kind::Necras && !token.advanced
            })
            .map(|(&uid, _)| uid)
            .collect();
        if existing.len() < basic.max_tokens as usize {
            let cell = World::cell_of(self.world.pos[victim as usize]);
            let cell = if self.level.tile(cell).is_some_and(|tile| tile.walkable())
                && self.op_at_cell[(cell.row * self.level.width + cell.col) as usize].is_none()
            {
                cell
            } else if let Some(cell) = self.summon_free_cells(killer, 1).first().copied() {
                cell
            } else {
                return;
            };
            let direction = self.world.op[killer as usize].as_ref().unwrap().range_dir;
            self.spawn_crowd_token(killer, cell, direction, &plan, None);
        } else if let Some(&special) = existing.first() {
            self.summon_necras_upgrade(special, &basic);
        }
    }
    pub(crate) fn cast_crowd_summons(&mut self, owner: Uid, spec: u32) -> bool {
        let Some(p) = self.summons_plan(owner) else {
            return false;
        };
        let template = self.world.op[owner as usize]
            .as_ref()
            .map(|o| o.template as usize);
        if p.kind != Kind::Funnel
            && !template.is_some_and(|t| self.summons_runtime.stocks.contains_key(&t))
        {
            self.refuse(
                crate::backend::Mech::SkillCastOther,
                "summon skill selected token declaration or attributes missing".into(),
            );
            return true;
        }
        if self.ammo_plan(owner).is_some() {
            let active = self.add_buff(spec, owner, Some(owner));
            if let Some(mut state) = self.skill_state(owner) {
                state.active = active;
                self.set_skill_state(owner, state);
            }
            self.skill_active_since.insert(owner, self.frame);
            self.start_ammo(owner);
            self.rebuild_range(owner);
            self.ammo_after_range_change(owner);
            return true;
        }
        self.summon_gain(owner, p.gain);
        if p.kind == Kind::SvashS2 {
            self.svash_s2_cast(owner, &p);
            return true;
        }
        let ongoing = matches!(
            p.kind,
            Kind::Camera
                | Kind::Clockwork
                | Kind::Equipment
                | Kind::DroneAura
                | Kind::Arc
                | Kind::Funnel
                | Kind::AutoMine
                | Kind::Remnants
                | Kind::Obelisk
                | Kind::RadianGuard
                | Kind::RadianBullets
                | Kind::LingAttack
                | Kind::LingBurst
                | Kind::LingMerge
                | Kind::Mcnist
                | Kind::SvashS3
        ) || (p.kind == Kind::Trap && p.grant_at_end);
        let mut held = vec![];
        if ongoing {
            let active = self.add_buff(spec, owner, Some(owner));
            if let Some(mut s) = self.skill_state(owner) {
                s.active = active;
                self.set_skill_state(owner, s);
            }
            self.skill_active_since.insert(owner, self.frame);
            if p.kind == Kind::Equipment
                || p.kind == Kind::Funnel
                || p.kind == Kind::Arc
                || p.kind == Kind::RadianGuard
                || p.kind == Kind::RadianBullets
                || p.kind == Kind::LingAttack
                || p.kind == Kind::LingMerge
                || p.kind == Kind::Mcnist
                || (p.kind == Kind::Trap && p.grant_at_end)
            {
                if let Some(b) = self.summon_modifier(
                    owner,
                    owner,
                    "summon_owner_attributes",
                    None,
                    vec![
                        (Attr::Atk, FormulaItem::Multiplier, p.atk),
                        (
                            Attr::Def,
                            FormulaItem::Multiplier,
                            if p.kind == Kind::Equipment {
                                Fp::ZERO
                            } else {
                                p.def
                            },
                        ),
                        (Attr::BaseAttackTime, FormulaItem::Addition, p.shortened),
                        (
                            Attr::AttackSpeed,
                            FormulaItem::Addition,
                            if p.kind == Kind::LingAttack {
                                p.attack_speed
                            } else {
                                Fp::ZERO
                            },
                        ),
                    ],
                ) {
                    held.push(b);
                }
            }
            self.summons_runtime.active.insert(
                owner,
                Active {
                    plan: p.clone(),
                    start: self.play_time,
                    held,
                    drones: if p.kind == Kind::Funnel {
                        vec![None; p.targets]
                    } else {
                        vec![]
                    },
                    next_cost: self.play_time + p.interval,
                    cost_left: if p.kind == Kind::SvashS3 { 24 } else { 0 },
                },
            );
            if p.kind == Kind::RadianGuard {
                let amount = self.world.stats[owner as usize].max_hp.mul(p.barrier);
                self.grant_healing_shield(owner, owner, amount, amount, p.duration, None);
            }
        }
        if ongoing {
            self.rebuild_range(owner);
        }
        if p.kind == Kind::SvashS3 {
            self.svash_s3_cast(owner, &p);
        }
        let tokens: Vec<_> = self
            .summons_runtime
            .units
            .iter()
            .filter(|(_, t)| t.host == owner)
            .map(|(&id, _)| id)
            .collect();
        for id in tokens {
            self.summon_apply_token_mods(owner, id, &p);
        }
        let number = match p.kind {
            Kind::Obelisk => 1,
            Kind::Equipment => 2,
            Kind::Remnants => {
                self.summons_runtime.energies.remove(&owner).unwrap_or(0) as usize + 1
            }
            _ => 0,
        };
        if number > 0 {
            let life = if p.kind == Kind::Remnants {
                Fp::from_int(30)
            } else {
                p.duration
            };
            let dir = self.world.op[owner as usize].as_ref().unwrap().range_dir;
            for cell in self.summon_free_cells(owner, number) {
                self.spawn_crowd_token(owner, cell, dir, &p, Some(self.play_time + life));
            }
            if p.kind == Kind::Remnants {
                if let Some(s) = self.skill_state(owner) {
                    if let Some(b) = s.active {
                        self.remove_buff(b, "summons_created");
                    }
                }
            }
        }
        if p.kind == Kind::Necras {
            for target in self.summon_targets(owner, None, Fp::ZERO) {
                self.deal_damage(
                    owner,
                    target,
                    self.world.stats[owner as usize].atk.mul(p.scale),
                    DamageType::Magical,
                    Fp::ZERO,
                    Fp::ZERO,
                );
            }
            let special = self
                .summons_runtime
                .units
                .iter()
                .find(|(_, token)| token.host == owner && token.kind == Kind::Necras && token.advanced)
                .map(|(&uid, _)| uid)
                .or_else(|| {
                    self.summons_runtime
                        .units
                        .iter()
                        .find(|(_, token)| token.host == owner && token.kind == Kind::Necras)
                        .map(|(&uid, _)| uid)
                });
            if let Some(special) = special {
                let plan = p.necras.clone().expect("Necras skill upgrade plan");
                self.summons_runtime
                    .units
                    .get_mut(&special)
                    .unwrap()
                    .advanced = true;
                for _ in 0..plan.repeat {
                    let upgraded = self.summons_runtime.units[&special].upgrade;
                    if upgraded >= plan.max {
                        break;
                    }
                    let Some(consumed) = self
                        .summons_runtime
                        .units
                        .keys()
                        .copied()
                        .find(|&uid| {
                            uid != special
                                && self.summons_runtime.units[&uid].host == owner
                                && self.summons_runtime.units[&uid].kind == Kind::Necras
                        })
                    else {
                        break;
                    };
                    self.summons_runtime.units.remove(&consumed);
                    self.finish_unit(consumed, None, "necras_upgrade_consumed");
                    self.summon_necras_upgrade(special, &plan);
                    let level = self.summons_runtime.units[&special].upgrade;
                    let ratio = plan.heal.mul(if level >= 2 { Fp::from_int(2) } else { Fp::ONE });
                    let amount = self.world.stats[special as usize].max_hp.mul(ratio);
                    self.heal(owner, special, amount);
                }
            }
        }
        if p.kind == Kind::LingBurst {
            let mut sources = vec![owner];
            sources.extend(
                self.summons_runtime
                    .units
                    .iter()
                    .filter(|(_, token)| token.host == owner)
                    .map(|(&uid, _)| uid),
            );
            for source in sources {
                let mut targets = self.summon_targets(source, None, Fp::ZERO);
                targets.truncate(p.targets);
                for target in targets {
                    self.deal_damage(
                        source,
                        target,
                        self.world.stats[source as usize].atk.mul(p.scale),
                        p.dtype,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                    self.literal_cc_status(source, target, "root", p.root);
                }
            }
            if let Some(s) = self.skill_state(owner) {
                if let Some(b) = s.active {
                    self.remove_buff(b, "summons_created");
                }
            }
        }
        true
    }
    fn summon_apply_token_mods(&mut self, owner: Uid, target: Uid, p: &Plan) {
        if !matches!(
            p.kind,
            Kind::Camera | Kind::Clockwork | Kind::Arc | Kind::RadianGuard | Kind::RadianBullets | Kind::LingAttack | Kind::LingMerge
        ) {
            return;
        }
        let life = if matches!(p.kind, Kind::RadianGuard | Kind::RadianBullets | Kind::LingAttack | Kind::LingMerge) {
            self.summons_runtime
                .active
                .get(&owner)
                .map_or(p.duration, |active| {
                    (active.start + p.duration - self.play_time).max(Fp::ZERO)
                })
        } else {
            p.duration
        };
        let mods = vec![
            (Attr::Atk, FormulaItem::Multiplier, p.atk),
            (Attr::Def, FormulaItem::Multiplier, p.def),
            (Attr::MagicResistance, FormulaItem::Addition, p.res),
            (
                Attr::AbilityRangeForwardExtend,
                FormulaItem::Addition,
                if p.kind == Kind::RadianBullets {
                    Fp::from_int(p.range_extend)
                } else {
                    Fp::ZERO
                },
            ),
            (
                Attr::AttackSpeed,
                FormulaItem::Addition,
                if p.kind == Kind::LingAttack {
                    p.attack_speed
                } else {
                    Fp::ZERO
                },
            ),
        ];
        if let Some(b) = self.summon_modifier(
            owner,
            target,
            "summon_token_attributes",
            Some(life),
            mods,
        ) {
            if let Some(active) = self.summons_runtime.active.get_mut(&owner) {
                active.held.push(b);
            }
        }
        if p.kind == Kind::RadianBullets {
            self.world.op[target as usize].as_mut().unwrap().range_extend = p.range_extend;
            self.rebuild_range(target);
        }
        if p.kind == Kind::RadianGuard {
            let amount = self.world.stats[target as usize].max_hp.mul(p.barrier);
            self.grant_healing_shield(owner, target, amount, amount, life, None);
        }
    }
    pub(crate) fn area_trap_token(&self, token: Uid) -> Option<(Uid, (Fp, Fp))> {
        let state = self.summons_runtime.units.get(&token)?;
        Some((state.host, self.world.pos[token as usize]))
    }
    pub(crate) fn area_trap_targets(&self, host: Uid, centre: (Fp, Fp), radius: Fp) -> Vec<Uid> {
        self.summon_targets(host, Some(centre), radius)
    }
    pub(crate) fn area_trap_ready_tokens(&self, host: Uid, token: Uid) -> Vec<Uid> {
        let key = &self.world.unit_meta[token as usize].id;
        self.summons_runtime
            .units
            .iter()
            .filter_map(|(&uid, state)| {
                (state.host == host
                    && self.world.unit_meta[uid as usize].id == *key
                    && self.play_time >= state.ready)
                    .then_some(uid)
            })
            .collect()
    }
    pub(crate) fn area_trap_finish(&mut self, token: Uid) {
        if let Some(state) = self.summons_runtime.units.remove(&token) {
            self.finish_unit(token, Some(state.host), "trap_triggered");
        }
    }
    fn summon_explode(&mut self, token: Uid, p: &Plan) {
        if self.ammo_token_explode(token) {
            return;
        }
        if self.area_trap_explode(token) {
            return;
        }
        let Some(state) = self.summons_runtime.units.get(&token).cloned() else {
            return;
        };
        self.passive_talent_trap(state.host);
        let centre = self.world.pos[token as usize];
        let mut targets = self.summon_targets(state.host, Some(centre), p.radius);
        if p.stone || !p.area {
            targets.sort_by_key(|&t| {
                let d = self.world.pos[t as usize];
                let x = d.0 - centre.0;
                let y = d.1 - centre.1;
                (x.mul(x) + y.mul(y), t)
            });
            targets.truncate(1);
        }
        self.equipment_wave46_explosion_begin(token,targets.len());
        for target in targets {
            if p.stone {
                self.summons_runtime.dots.push(Dot {
                    source: state.host,
                    target,
                    next: self.play_time,
                    end: self.play_time + p.sluggish,
                    scale: p.scale,
                });
            } else if p.scale > Fp::ZERO {
                self.deal_damage(
                    state.host,
                    target,
                    self.world.stats[state.host as usize].atk.mul(p.scale),
                    p.dtype,
                    Fp::ZERO,
                    Fp::ZERO,
                );
            }
            self.summon_trap_controls(state.host,target,p);
            if let Some(force) = p.force {
                if p.kind == Kind::Remnants {
                    self.literal_cc_shift_to(state.host, target, force, centre);
                } else {
                    self.literal_cc_shift(token, target, force, false);
                }
            }
        }
        self.equipment_wave46_explosion_end(state.host);
        if p.chain {
            for (&id, t) in &mut self.summons_runtime.units {
                if id != token
                    && t.host == state.host
                    && near(self.world.pos[id as usize], centre, p.radius)
                    && t.chain_at.is_none()
                {
                    t.chain_at = Some(self.play_time + p.interval);
                }
            }
        }
        self.summons_runtime.units.remove(&token);
        self.finish_unit(token, Some(state.host), "trap_triggered");
    }
    pub(crate) fn tick_crowd_summons(&mut self) {
        let ready:Vec<_>=self.ranged_extra_runtime.token_cooldowns.iter().filter(|(_,end)|self.play_time>=**end).map(|(&ti,_)|ti).collect();
        for ti in ready {
            self.ranged_extra_runtime.token_cooldowns.remove(&ti);
            if let Some(stock)=self.summons_runtime.stocks.get_mut(&ti){stock.count=(stock.count+1).min(stock.max);}
        }
        let pending=std::mem::take(&mut self.summons_runtime.tactical_pending);
        for (owner,cell,direction,at) in pending{
            if !self.world.alive[owner as usize]{continue;}
            if self.play_time<at||self.spawn_crowd_token(owner,cell,direction,&Plan{kind:Kind::TacticalPoint,..Default::default()},None).is_none(){self.summons_runtime.tactical_pending.push((owner,cell,direction,at));}
        }
        let relays:Vec<_>=self.live_ops.iter().copied().filter(|&h|self.active_extra_plan(h).is_some_and(|p|p.kind==crate::prefab_active_extra::Kind::Relay)&&self.skill_state(h).is_some_and(|s|s.active.is_some())).collect();
        for token in self.summons_runtime.units.values_mut() {if relays.contains(&token.host){token.end=None;}}
        let cost_owners: Vec<_> = self
            .summons_runtime
            .active
            .iter()
            .filter(|(_, active)| active.plan.kind == Kind::SvashS3)
            .map(|(&owner, _)| owner)
            .collect();
        for owner in cost_owners {
            let mut gain = 0;
            if let Some(active) = self.summons_runtime.active.get_mut(&owner) {
                while active.cost_left > 0
                    && active.plan.interval > Fp::ZERO
                    && active.next_cost <= self.play_time
                {
                    let amount = active.plan.svash_cost_per_interval.min(active.cost_left);
                    active.cost_left -= amount;
                    active.next_cost += active.plan.interval;
                    gain += amount;
                }
            }
            if gain > 0 {
                let before = self.cost;
                self.cost = (self.cost + gain).min(self.level.options.max_cost.max(before));
                if self.cost != before {
                    self.emit_cost_change(Some(owner), "svash_s3_periodic", before, self.cost);
                }
            }
        }
        let weak_targets: Vec<_> = self.summons_runtime.weak.keys().copied().collect();
        for target in weak_targets {
            let Some((spec, buff, start)) = self
                .summons_runtime
                .weak
                .get(&target)
                .map(|weak| (weak.spec, weak.buff, weak.start))
            else {
                continue;
            };
            let elapsed = self.play_time - start;
            if !self.world.alive[target as usize] || elapsed >= Fp::from_int(5) {
                self.remove_buff(buff, "summon_mcgraf_weak_expired");
                self.summons_runtime.weak.remove(&target);
                continue;
            }
            let remaining = Fp::ONE - elapsed.div(Fp::from_int(5));
            self.buffs.specs[spec as usize].mods[0].2 =
                -Fp::from_data(0.5).mul(remaining);
            let pre = self.world.attrs[target as usize];
            self.recompute_attrs(target, &pre);
        }
        let candidates: Vec<_> = self
            .summons_runtime
            .units
            .iter()
            .filter(|(_, token)| token.kind == Kind::LingMerge && !token.advanced)
            .map(|(&uid, token)| (uid, token.host))
            .collect();
        for (uid, host) in candidates {
            if !self.world.alive[uid as usize] {
                continue;
            }
            let other = self.summons_runtime.units.iter().find_map(|(&other, token)| {
                (other != uid
                    && token.host == host
                    && token.kind == Kind::LingMerge
                    && !token.advanced
                    && self.world.alive[other as usize])
                    .then_some(other)
            });
            let Some(other) = other.filter(|&other| self.summon_scope(uid, other)) else {
                continue;
            };
            // Assumption for the text's unspecified survivor: the first token
            // remains as the advanced form; no unstated stat multiplier is added.
            if let Some(token) = self.summons_runtime.units.get_mut(&uid) {
                token.advanced = true;
            }
            self.summons_runtime.units.remove(&other);
            self.finish_unit(other, None, "summon_merged");
        }
        let aura: Vec<_> = self
            .summons_runtime
            .units
            .iter()
            .filter(|(_, token)| {
                token.kind == Kind::LingMerge
                    && self.summons_runtime.active.contains_key(&token.host)
            })
            .map(|(&uid, token)| (uid, token.host))
            .collect();
        for (token, host) in aura {
            let Some(plan) = self.summons_plan(host) else {
                continue;
            };
            let next = *self
                .summons_runtime
                .pulses
                .entry(token)
                .or_insert(self.play_time);
            if self.play_time < next {
                continue;
            }
            let origin = World::cell_of(self.world.pos[token as usize]);
            for target in self.summon_targets(token, None, Fp::ZERO) {
                let cell = World::cell_of(self.world.pos[target as usize]);
                if (cell.row - origin.row).abs() + (cell.col - origin.col).abs() <= 1 {
                    self.deal_damage(
                        token,
                        target,
                        self.world.stats[token as usize].atk.mul(plan.scale),
                        DamageType::Magical,
                        Fp::ZERO,
                        Fp::ZERO,
                    );
                }
            }
            self.summons_runtime
                .pulses
                .insert(token, self.play_time + plan.interval);
        }
        // Passive drone aura exists both before and during the active skill.
        let mut detected = BTreeSet::new();
        for owner in self.live_ops.clone() {
            if !self.world.alive[owner as usize] {
                continue;
            }
            let Some(p) = self.summons_plan(owner) else {
                continue;
            };
            let on = self.summons_runtime.active.contains_key(&owner);
            if p.kind == Kind::DroneAura {
                let next = *self
                    .summons_runtime
                    .pulses
                    .entry(owner)
                    .or_insert(self.play_time);
                if self.play_time >= next {
                    let mut sources = vec![owner];
                    sources.extend(
                        self.summons_runtime
                            .units
                            .iter()
                            .filter(|(_, t)| t.host == owner)
                            .map(|(&id, _)| id),
                    );
                    for src in sources {
                        for target in self.summon_targets(src, None, Fp::ZERO) {
                            self.literal_cc_status(
                                owner,
                                target,
                                if on { "root" } else { "sluggish" },
                                if on { p.root } else { p.sluggish },
                            );
                        }
                    }
                    self.summons_runtime
                        .pulses
                        .insert(owner, self.play_time + p.interval);
                }
            }
            if p.kind == Kind::Camera {
                let sources: Vec<_> = self
                    .summons_runtime
                    .units
                    .iter()
                    .filter(|(_, t)| t.host == owner)
                    .map(|(&id, _)| id)
                    .collect();
                for src in sources {
                    // Assumption: expanded reconnaissance adds one surrounding tile ring.
                    let radius = if on {
                        Fp::from_data(2.5)
                    } else {
                        Fp::from_data(1.5)
                    };
                    for target in self.live_hostiles() {
                        if self.world.alive[target as usize]
                            && near(
                                self.world.pos[src as usize],
                                self.world.pos[target as usize],
                                radius,
                            )
                        {
                            detected.insert(target);
                            // [STUB Reveal] Reconnaissance suppresses invisibility from
                            // both persistent unit state and Buff producers. Retain only
                            // that state bit so leaving the detector restores its source.
                            self.summons_runtime
                                .revealed_states
                                .entry(target)
                                .or_insert(self.world.state_abn[target as usize] & ABN_INVISIBLE);
                            self.world.state_abn[target as usize] &= !ABN_INVISIBLE;
                            let mut spec = BuffSpec::simple(
                                "summon_reveal",
                                SourceKind::Skill,
                                Some(self.dt + self.dt),
                                vec![],
                            );
                            spec.abnormal_immune = ABN_INVISIBLE;
                            spec.native_abnormal_immune = Ok(1i64 << 9); // [STUB Reveal] 隐匿失效。
                            spec.refresh_when_stack_max = true;
                            let id = self.buffs.register(spec);
                            self.add_buff(id, target, Some(src));
                        }
                    }
                }
            }
        }
        let viewers: Vec<_> = self
            .summons_runtime
            .active
            .iter()
            .filter(|(_, active)| {
                active.plan.kind == Kind::SvashS3
                    && self.play_time < active.start + active.plan.duration
            })
            .map(|(&owner, _)| owner)
            .collect();
        for owner in viewers {
            for target in self.svash_s3_reveal(owner) {
                detected.insert(target);
            }
        }
        let no_longer_seen: Vec<_> = self
            .summons_runtime
            .revealed_states
            .keys()
            .copied()
            .filter(|target| {
                !detected.contains(target)
                    && self
                        .summons_runtime
                        .revealed_until
                        .get(target)
                        .is_none_or(|end| *end <= self.play_time)
            })
            .collect();
        for target in no_longer_seen {
            self.summons_runtime.revealed_until.remove(&target);
            if let Some(original) = self.summons_runtime.revealed_states.remove(&target) {
                if self.world.alive[target as usize] {
                    self.world.state_abn[target as usize] |= original;
                    let pre = self.world.attrs[target as usize];
                    self.recompute_attrs(target, &pre);
                }
            }
        }
        let mut gear_targets = Vec::new();
        for target in self.live_hostiles() {
            let Some(blocker) = self.world.blocked_by[target as usize] else {
                continue;
            };
            let Some(token) = self.summons_runtime.units.get(&blocker) else {
                continue;
            };
            if self.rosmon54_managed_token(blocker)||token.kind != Kind::Equipment {
                continue;
            }
            let Some(p) = self.summons_plan(token.host) else {
                continue;
            };
            if p.armor_reduction <= Fp::ZERO {
                continue;
            }
            gear_targets.push(target);
            if !self.summons_runtime.equipment_armor.contains_key(&target) {
                if let Some(buff) = self.summon_modifier(
                    token.host,
                    target,
                    "summon_gear_armor",
                    None,
                    vec![(Attr::Def, FormulaItem::Addition, -p.armor_reduction)],
                ) {
                    self.summons_runtime.equipment_armor.insert(target, buff);
                }
            }
        }
        let stale: Vec<_> = self
            .summons_runtime
            .equipment_armor
            .keys()
            .copied()
            .filter(|t| !gear_targets.contains(t))
            .collect();
        for target in stale {
            if let Some(buff) = self.summons_runtime.equipment_armor.remove(&target) {
                self.remove_buff(buff, "summon_gear_released");
            }
        }
        let units: Vec<_> = self
            .summons_runtime
            .units
            .iter()
            .map(|(&u, t)| (u, t.clone()))
            .collect();
        for (token, state) in units {
            if state.kind==Kind::Typewriter && (!self.world.alive[token as usize] || !self.world.alive[state.host as usize] || state.end.is_some_and(|end|self.play_time>=end)) {
                let ti=self.world.op[state.host as usize].as_ref().unwrap().template as usize;
                // Assumption: the independently redeployable card enters its
                // table cooldown on retreat/destruction, like ordinary cards.
                self.ranged_extra_runtime.token_cooldowns.insert(ti,self.play_time+self.ranged_extra_runtime.token_respawn[&ti]);
                self.summons_runtime.units.remove(&token);
                if self.world.alive[token as usize]{self.finish_unit(token,None,"summon_time_up");}
                continue;
            }
            if !self.world.alive[token as usize] {
                if state.kind==Kind::TacticalPoint&&self.passive_token_respawnable(token)&&self.world.alive[state.host as usize]&&crate::world::finish::is_death(self.world.finish_reason[token as usize]){
                    let op=self.world.op[token as usize].as_ref().unwrap();self.summons_runtime.tactical_pending.push((state.host,op.tile,op.range_dir,self.play_time+self.passive_token_respawn(state.host).unwrap_or(Fp::from_int(15))));
                }
                self.summons_runtime.units.remove(&token);
                continue;
            }
            if state.end.is_some_and(|end| self.play_time >= end) {
                self.summons_runtime.units.remove(&token);
                self.finish_unit(token, None, "summon_time_up");
                continue;
            }
            if !matches!(state.kind, Kind::Trap | Kind::AutoMine | Kind::Remnants)
                || self.ammo_token_passive(token) {
                continue;
            }
            let Some(p) = self.summons_plan(state.host) else {
                continue;
            };
            if self.play_time < state.ready {
                continue;
            }
            let adjacent = !p.stone
                || self.summons_runtime.units.iter().any(|(&other, t)| {
                    other != token && t.host == state.host && {
                        let a = World::cell_of(self.world.pos[other as usize]);
                        let b = World::cell_of(self.world.pos[token as usize]);
                        (a.row - b.row).abs() + (a.col - b.col).abs() == 1
                    }
                });
            let triggered = state.chain_at.is_some_and(|at| self.play_time >= at)
                || (!p.remote
                    && adjacent
                    && !self
                        .summon_targets(
                            state.host,
                            Some(self.world.pos[token as usize]),
                            p.trigger_radius,
                        )
                        .is_empty());
            if triggered {
                self.summon_explode(token, &p);
            }
        }
        let dots = std::mem::take(&mut self.summons_runtime.dots);
        for mut d in dots {
            if !self.world.alive[d.target as usize] || self.play_time >= d.end {
                continue;
            }
            if self.play_time >= d.next {
                self.deal_damage(
                    d.source,
                    d.target,
                    self.world.stats[d.source as usize].atk.mul(d.scale),
                    DamageType::Magical,
                    Fp::ZERO,
                    Fp::ZERO,
                );
                d.next += Fp::ONE;
            }
            self.summons_runtime.dots.push(d);
        }
        self.summons_runtime
            .magic_fragile
            .retain(|_, (_, end)| *end > self.play_time);
        self.summons_runtime
            .hitrate
            .retain(|_, (_, _, end)| *end > self.play_time);
        self.summons_runtime
            .svash_vulnerable
            .retain(|_, (_, end)| *end > self.play_time);
    }
    pub(crate) fn crowd_summons_attack(&mut self, owner: Uid) -> bool {
        if self.ammo_token_attack(owner) {
            return true;
        }
        if self.ammo_active(owner) {
            return false;
        }
        if let Some(token) = self.summons_runtime.units.get(&owner).cloned() {
            if self.passive_token_no_attack(owner){self.op_cooldown_tick(owner);return true;}
            if matches!(
                token.kind,
                Kind::Trap
                    | Kind::AutoMine
                    | Kind::Remnants
                    | Kind::Obelisk
                    | Kind::Equipment
                    | Kind::DroneAura
                    | Kind::SvashS2 | Kind::SvashS3
            ) {
                self.op_cooldown_tick(owner);
                return true;
            }
            let Some(p) = self.summons_plan(token.host) else {
                return true;
            };
            self.op_cooldown_tick(owner);
            let Some(a) = self.world.attack[owner as usize].as_ref() else {
                return true;
            };
            if !a.timer.is_ready() {
                return true;
            }
            if token.kind == Kind::MedicalDrone {
                self.world.attack[owner as usize]
                    .as_mut()
                    .unwrap()
                    .timer
                    .next();
                if let Some((target, _, _, _)) = self.select_heal_target(owner) {
                    let amount = self.world.stats[owner as usize].atk;
                    self.heal(owner, target, amount);
                }
                return true;
            }
            let mut targets = self.summon_targets(owner, None, Fp::ZERO);
            if p.kind == Kind::RadianBullets {
                targets.retain(|&target| {
                    !self.world.enemy[target as usize].is_some_and(|e| e.flying)
                        && self.world.abnormal[target as usize] & crate::buff::ABN_LEVITATE == 0
                });
            }
            if p.kind == Kind::Clockwork {
                targets.sort_by_key(|&t| {
                    std::cmp::Reverse(
                        self.effective_enemy_mass(t as u32),
                    )
                });
            }
            if targets.is_empty() && p.kind == Kind::Arc {
                for (&other, t) in &self.summons_runtime.units {
                    if other == owner || t.host != token.host || !self.summon_scope(owner, other) {
                        continue;
                    }
                    if let Some(target) = t.last_target.filter(|&t| self.world.alive[t as usize]) {
                        targets.push(target);
                        break;
                    }
                }
            }
            if let Some(&target) = targets.first() {
                self.world.attack[owner as usize]
                    .as_mut()
                    .unwrap()
                    .timer
                    .next();
                let hits = if p.kind == Kind::RadianBullets
                    && self.summons_runtime.active.contains_key(&token.host)
                {
                    1 + p.extra_bullets
                } else {
                    1
                };
                let dtype=self.ops[self.world.op[owner as usize].as_ref().unwrap().template as usize].damage_type;
                let (scale,dtype,extra)=self.passive_attack_values(owner,target,Fp::ONE,dtype);
                self.shadow54_spell(owner,&targets);
                for _ in 0..hits*extra as usize {
                    self.deal_normal_damage_ex(
                        owner,
                        target,
                        self.world.stats[owner as usize].atk.mul(scale),
                        dtype,
                        Fp::ZERO,
                        Fp::ZERO,false,
                    );
                }
                self.passive_after_spell(owner);
                if self.summons_runtime.active.contains_key(&token.host) {
                    if p.sluggish > Fp::ZERO {
                        self.literal_cc_status(token.host, target, "sluggish", p.sluggish);
                    }
                    if p.magic_fragile > Fp::ONE {
                        self.summons_runtime
                            .magic_fragile
                            .insert(target, (p.magic_fragile, self.play_time + Fp::from_int(2)));
                    }
                }
                if let Some(t) = self.summons_runtime.units.get_mut(&owner) {
                    t.last_target = Some(target);
                }
            }
            return true;
        }
        let Some(p) = self.summons_plan(owner) else {
            return false;
        };
        let Some(active) = self.summons_runtime.active.get(&owner).cloned() else {
            if p.kind == Kind::Remnants {
                if self.summon_targets(owner, None, Fp::ZERO).is_empty() {
                    self.op_cooldown_tick(owner);
                    if self.world.attack[owner as usize]
                        .as_ref()
                        .is_some_and(|a| a.timer.is_ready())
                    {
                        let energy = self.summons_runtime.energies.entry(owner).or_default();
                        *energy = (*energy + 1).min(4);
                        self.world.attack[owner as usize]
                            .as_mut()
                            .unwrap()
                            .timer
                            .next();
                    }
                    return true;
                }
            }
            return false;
        };
        if p.kind == Kind::DroneAura {
            return false;
        }
        if !matches!(
            p.kind,
            Kind::AutoMine | Kind::Equipment | Kind::Funnel | Kind::Arc | Kind::Obelisk | Kind::Mcnist | Kind::SvashS3
        ) && !(p.kind == Kind::Trap && p.grant_at_end)
        {
            return false;
        }
        self.op_cooldown_tick(owner);
        if !self.world.attack[owner as usize]
            .as_ref()
            .is_some_and(|a| a.timer.is_ready())
        {
            return true;
        }
        if p.kind == Kind::AutoMine {
            if let Some(cell) = self.summon_free_cells(owner, 1).first().copied() {
                let dir = self.world.op[owner as usize].as_ref().unwrap().range_dir;
                self.spawn_crowd_token(
                    owner,
                    cell,
                    dir,
                    &p,
                    Some(self.play_time + Fp::from_int(120)),
                );
                self.world.attack[owner as usize]
                    .as_mut()
                    .unwrap()
                    .timer
                    .next();
                if let Some(s) = self.skill_state(owner) {
                    if let Some(b) = s.active {
                        self.remove_buff(b, "mine_laid");
                    }
                }
            }
            return true;
        }
        if p.kind == Kind::SvashS3 {
            self.svash_s3_reveal(owner);
        }
        let mut targets = if p.kind == Kind::Funnel {
            self.live_hostiles().iter()
                .copied()
                .filter(|&t| {
                    self.world.alive[t as usize]
                        && self.world.abnormal[t as usize] & ABN_TARGET_FREE_SET == 0
                })
                .collect()
        } else {
            self.summon_targets(owner, None, Fp::ZERO)
        };
        if p.kind == Kind::Equipment {
            targets.retain(|&t| self.world.blocked_by[t as usize].is_some());
        }
        if p.kind == Kind::Mcnist {
            let origin = self.world.op[owner as usize].as_ref().unwrap().tile;
            targets.retain(|&target| {
                let cell = World::cell_of(self.world.pos[target as usize]);
                cell.row == origin.row || cell.col == origin.col
            });
        }
        if p.kind == Kind::SvashS3 {
            let op = self.world.op[owner as usize].as_ref().unwrap();
            let (origin, direction) = (op.tile, op.range_dir);
            let (dr, dc) = super::deploy::rotate(0, 1, direction);
            targets.retain(|&target| {
                let cell = World::cell_of(self.world.pos[target as usize]);
                if dr == 0 {
                    cell.row == origin.row && (cell.col - origin.col).signum() == dc.signum()
                } else {
                    cell.col == origin.col && (cell.row - origin.row).signum() == dr.signum()
                }
            });
        }
        if targets.is_empty() {
            return true;
        }
        self.world.attack[owner as usize]
            .as_mut()
            .unwrap()
            .timer
            .next();
        let atk = self.world.stats[owner as usize].atk.mul(if p.kind == Kind::Mcnist {
            p.mode_scale
        } else if p.kind == Kind::SvashS3 {
            p.scale
        } else {
            Fp::ONE
        });
        if p.kind == Kind::Funnel {
            let mut locks = active.drones;
            for target in &mut locks {
                if target.is_none_or(|t| !self.world.alive[t as usize]) {
                    *target = targets
                        .iter()
                        .copied()
                        .find(|&t| self.world.alive[t as usize]);
                }
                if let Some(t) = *target {
                    if self.misc_funnel_burst(owner,t){*target=None;continue;}
                    self.deal_damage(owner, t, atk, DamageType::Magical, Fp::ZERO, Fp::ZERO);
                    self.wave53_floating_hit(owner,t);
                    self.literal_cc_status(owner, t, "sluggish", p.sluggish);
                }
            }
            if let Some(state) = self.summons_runtime.active.get_mut(&owner) {
                state.drones = locks;
            }
        } else {
            targets.truncate(p.targets);
            for target in targets {
                let splash = p.kind == Kind::Trap && p.grant_at_end;
                let hits = if splash {
                    self.summon_targets(
                        owner,
                        Some(self.world.pos[target as usize]),
                        Fp::from_data(1.1),
                    )
                } else {
                    vec![target]
                };
                for hit in hits {
                    self.deal_damage(
                        owner,
                        hit,
                        atk,
                        if matches!(p.kind, Kind::Arc | Kind::Obelisk | Kind::Mcnist) {
                            DamageType::Magical
                        } else {
                            DamageType::Physical
                        },
                        Fp::ZERO,
                        p.penetrate,
                    );
                    if p.kind == Kind::Arc {
                        self.literal_cc_status(owner, hit, "sluggish", p.sluggish);
                        self.summons_runtime
                            .magic_fragile
                            .insert(hit, (p.magic_fragile, self.play_time + Fp::from_int(2)));
                    }
                    if p.kind == Kind::SvashS3 && self.world.alive[hit as usize] {
                        self.summons_runtime.svash_vulnerable.insert(
                            hit,
                            (p.magic_fragile, active.start + active.plan.duration),
                        );
                    }
                }
            }
        }
        true
    }
    pub(crate) fn finish_crowd_summons(&mut self, owner: Uid, why: &str) {
        let Some(active) = self.summons_runtime.active.remove(&owner) else {
            return;
        };
        if active.plan.kind == Kind::SvashS3
            && active.cost_left > 0
            && self.world.alive[owner as usize]
            && self.play_time >= active.start + active.plan.duration
        {
            let before = self.cost;
            self.cost = (self.cost + active.cost_left)
                .min(self.level.options.max_cost.max(before));
            if self.cost != before {
                self.emit_cost_change(Some(owner), "svash_s3_periodic_end", before, self.cost);
            }
        }
        for b in active.held {
            if !self.buffs.insts[b as usize].finished {
                self.remove_buff(b, "summon_skill_end");
            }
        }
        if active.plan.grant_at_end && self.world.alive[owner as usize] {
            self.summon_gain(owner, 1);
        }
        let units: Vec<_> = self
            .summons_runtime
            .units
            .iter()
            .filter(|(_, t)| t.host == owner)
            .map(|(&id, _)| id)
            .collect();
        if active.plan.kind == Kind::DroneAura && self.world.alive[owner as usize] {
            self.summon_gain(owner, units.len() as u32);
        }
        for id in units {
            if active.plan.kind == Kind::RadianBullets && self.world.alive[id as usize] {
                self.world.op[id as usize].as_mut().unwrap().range_extend = 0;
                self.rebuild_range(id);
            }
            if active.plan.kind == Kind::Camera {
                self.literal_cc_status(owner, id, "stun", active.plan.stun);
            }
            if active.plan.kind == Kind::LingBurst
                && self.world.alive[id as usize]
                && self.world.hp[id as usize]
                    < self.world.stats[id as usize].max_hp.mul(active.plan.recall_low)
            {
                self.summons_runtime.units.remove(&id);
                self.summon_gain(owner, 1);
                self.finish_unit(id, None, "summon_recycled");
                continue;
            }
            if matches!(
                active.plan.kind,
                Kind::DroneAura | Kind::Obelisk | Kind::Equipment
            ) || matches!(why, "owner_dead" | "withdraw" | "fake_death")
            {
                self.summons_runtime.units.remove(&id);
                self.finish_unit(id, None, "summon_recycled");
            }
        }
    }
    pub(crate) fn crowd_summon_damage_scale(
        &self,
        _source: Uid,
        target: Uid,
        dtype: DamageType,
    ) -> Fp {
        let svash = self
            .summons_runtime
            .svash_vulnerable
            .get(&target)
            .filter(|(_, end)| *end > self.play_time)
            .map_or(Fp::ONE, |(scale, _)| *scale);
        let magical = if dtype == DamageType::Magical {
            self.summons_runtime
                .magic_fragile
                .get(&target)
                .filter(|(_, end)| *end > self.play_time)
                .map_or(Fp::ONE, |(v, _)| *v)
        } else {
            Fp::ONE
        };
        svash.mul(magical)
    }
    pub(crate) fn crowd_summon_can_hit(&mut self, source: Uid, dtype: DamageType) -> bool {
        if !matches!(dtype, DamageType::Physical | DamageType::Magical) {
            return true;
        }
        let Some(&(physical, magical, end)) = self.summons_runtime.hitrate.get(&source) else {
            return true;
        };
        if end <= self.play_time {
            return true;
        }
        self.roll(if dtype == DamageType::Physical {
            physical
        } else {
            magical
        })
    }
}

impl<S:Sink> Battle<S>{
 fn summon_trap_controls(&mut self,host:Uid,target:Uid,p:&Plan){
  for (key,life) in [("stun",p.stun),("sluggish",p.sluggish)]{if life>Fp::ZERO{self.literal_cc_status(host,target,key,life);}}
  if p.hitrate<Fp::ZERO||p.hitrate_magical<Fp::ZERO{self.summons_runtime.hitrate.insert(target,(Fp::ONE+p.hitrate,Fp::ONE+p.hitrate_magical,self.play_time+p.sluggish));}
  if p.magic_fragile>Fp::ONE{self.has_programs=true;let program=self.programs.len() as u32;self.programs.push(vec![(crate::template::Trigger::TakeDamage,crate::template::Node::DamageScale{mask:crate::template::DamageMask(3),scale:p.magic_fragile})]);let mut spec=BuffSpec::simple("literal_trap_fragile",SourceKind::Talent,Some(p.sluggish),vec![]);spec.effect=crate::buff::Effect::Template(program);let spec=self.buffs.register(spec);self.add_buff(spec,target,Some(host));}
 }
 pub(crate) fn summon_trap_departure(&mut self,host:Uid){let Some(p)=self.summons_plan(host)else{return;};let centre=self.world.pos[host as usize];for target in self.summon_targets(host,Some(centre),p.radius){self.summon_trap_controls(host,target,&p);}}
}

impl<S:Sink> Battle<S>{
    pub(crate) fn runtime_module_stock_capacity(&mut self,ti:usize,extra:u32)->bool{
        let Some(stock)=self.summons_runtime.stocks.get_mut(&ti)else{return false;};
        stock.max+=extra;true
    }
}
