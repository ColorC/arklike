//! [STUB GlobalAuraAbility] Whole-map target events use ordinary Buff UIDs.
use crate::{battle::Battle, component::CKind, event::Sink, world::Uid};
#[derive(Default)]
pub(crate) struct Runtime {
    tokens: std::collections::BTreeMap<String, Result<crate::predefined::Spawn, String>>,
    ranges: std::collections::BTreeMap<String, Vec<(i32, i32)>>,
    attacks: std::collections::BTreeMap<usize, Vec<NormalAttack>>,
    attack_left: std::collections::BTreeMap<Uid, crate::fp::Fp>,
    predefined_attack_templates: std::collections::BTreeSet<usize>,
}
#[derive(Clone)]
struct NormalAttack {
    path: String,
    mode: u8,
    combat: bool,
    cooldown: Option<crate::fp::Fp>,
    selector: std::sync::Arc<crate::selector_runtime::SelectorSpec>,
    dtype: crate::data::DamageType,
    scale: crate::fp::Fp,
    buffs: Vec<u32>,
    /// A6 g9j (predefined_combat::Plan::pre_buffs): added before the packet.
    pre_buffs: Vec<u32>,
    /// A6 g9j: publish Character ATTACK / IDLE in op_state.
    attack_state: bool,
}
impl<S: Sink> Battle<S> {
    /// [STUB UnitMode / MeleeAttack] Authored predefined normal attacks use
    /// the existing token selector, damage and interval host. Register once
    /// per selected template; each unit retains its own ordinary cooldown.
    pub(crate) fn register_predefined_normal_attacks(&mut self, template: usize) {
        let plans=self.ops[template].predefined_attacks.clone();
        if plans.is_empty() || !self.enemy_global_aura.predefined_attack_templates.insert(template) {return;}
        for p in plans {
            let mut buffs=Vec::new();
            for child in &p.buffs {
                let spec=crate::systems::components::spec_of(&child.0,crate::buff::SourceKind::EnemyTalent,&mut self.programs);
                buffs.push(self.buffs.register(spec));
            }
            let mut pre_buffs=Vec::new();
            for child in &p.pre_buffs {
                let spec=crate::systems::components::spec_of(&child.0,crate::buff::SourceKind::EnemyTalent,&mut self.programs);
                pre_buffs.push(self.buffs.register(spec));
            }
            let attacks=self.enemy_global_aura.attacks.entry(template).or_default();
            attacks.retain(|a|a.mode!=p.mode || a.path!=p.path);
            attacks.push(NormalAttack{path:p.path.clone(),mode:p.mode,combat:p.combat,cooldown:p.cooldown,selector:p.selector.clone(),dtype:p.dtype,scale:p.scale,buffs,pre_buffs,attack_state:p.attack_state});
        }
    }
    pub(crate) fn init_global_aura_hosts(&mut self, data: &crate::data::GameData) {
        // Asset dependencies of the authored SpawnTokenOnRangeTile nodes.
        // Their ordinary templates/abilities are built by the predefined host.
        let mut raw: serde_json::Value =
            serde_json::from_str(crate::rule_data_str!("enemy_global_aura_tokens.json"))
                .expect("global aura token assets");
        for (key,asset) in crate::enemy_target_range_selector_hosts::spawn_tokens().as_object().into_iter().flatten(){raw.as_object_mut().unwrap().entry(key.clone()).or_insert_with(||asset.clone());}
        for (key,asset) in crate::enemy_tile_cast_deployment_hosts::assets()["tokens"].as_object().into_iter().flatten(){raw.as_object_mut().unwrap().entry(key.clone()).or_insert_with(||asset.clone());}
        fn needed(op: &crate::nodes::Op, out: &mut std::collections::BTreeSet<String>) {
            match op {
                crate::nodes::Op::TileDeployment(p)=>{if let crate::enemy_tile_cast_deployment_hosts::Node::Spawn(p)=&**p{out.insert(p.key.clone());}},
                crate::nodes::Op::BuffLifecycle(p) => {
                    if let crate::enemy_buff_lifecycle_hosts::Plan::ChessSpawn {key,..}=&**p {out.insert(key.clone());}
                }
                crate::nodes::Op::GlobalAuraNode(p) => {
                    if let crate::enemy_global_aura_runtime::Plan::SpawnRange { key, .. } = &**p {
                        out.insert(key.clone());
                    }
                }
                crate::nodes::Op::IfElse { cond, then, els } => {
                    needed(cond, out);
                    for op in then.iter().chain(els) {
                        needed(op, out);
                    }
                }
                _ => {}
            }
            for b in op.child_buffs() {
                if let Some(g) = &b.0.graph {
                    for (_, ops) in &g.events {
                        for op in ops {
                            needed(op, out);
                        }
                    }
                }
            }
        }
        let mut required = std::collections::BTreeSet::new();
        fn needed_cast(plan:&crate::enemy_casting_buff::Plan,out:&mut std::collections::BTreeSet<String>){
            for buff in &plan.active {if let Some(graph)=&buff.graph {for (_,ops) in &graph.events {for op in ops {needed(op,out);}}}}
            if let Some(tile)=&plan.tile {for op in &tile.tile_actions {needed(op,out);}}
            for child in &plan.children {needed_cast(child,out);}
        }
        for t in &self.level.enemies {
            for skill in &t.skills {if let crate::enemy_skill::EnemySkillImpl::CastingBuff{plan}=skill {needed_cast(plan,&mut required);}}
            for a in &t.comp.abilities {
                if let CKind::CastingComponent{plan}=&a.kind {needed_cast(plan,&mut required);}
                for b in a.kind.buffs().iter().chain(a.kind.passive_buffs()) {
                    if let Some(g) = &b.graph {
                        for (_, ops) in &g.events {
                            for op in ops {
                                needed(op, &mut required);
                            }
                        }
                    }
                }
            }
        }
        for (key, asset) in raw
            .as_object()
            .unwrap()
            .iter()
            .filter(|(key, _)| required.contains(*key))
        {
            if self.enemy_global_aura.tokens.contains_key(key) {
                continue;
            }
            let inst = crate::data::PredefinedInst {
                alias: format!("global_aura:{key}"),
                hidden: false,
                raw: serde_json::json!({}),
                key: key.clone(),
                cell: crate::data::Cell { row: 0, col: 0 },
                direction: 1,
                level: 1,
                phase: 0,
                potential_rank: 0,
                skill_index: 0,
                main_skill_lvl: 1,
                token: true,
                executed: false,
                creation_refusal: None,
            };
            let result = (|| {
                let profile = crate::predefined::profile_of(asset, &self.level, &inst)?;
                let mut pf = crate::predefined_assets::prefab(asset);
                let mut attack_range = None;
                let mut board = Vec::new();
                for talent in data.character_table[key]["talents"]
                    .as_array()
                    .into_iter()
                    .flatten()
                {
                    if let Some(c) = crate::optalent::active_candidate(talent, 0, 1, 0) {
                        attack_range = c["rangeId"].as_str().map(str::to_string).or(attack_range);
                        for row in c["blackboard"].as_array().into_iter().flatten() {
                            if let (Some(k), Some(v)) = (row["key"].as_str(), row["value"].as_f64())
                            {
                                // Normal-attack operands override the talent's
                                // unprefixed values (stun=10, attack@stun=1).
                                if let Some((_, key)) = k.split_once("attack@") {
                                    board.insert(0, (key.to_string(), v));
                                } else {
                                    board.push((k.to_string(), v));
                                }
                            }
                        }
                    }
                }
                // [STUB CircleRange] The written four neighbouring cells
                // and talent rangeId are explicit inputs. Use those grid cells
                // for this literal host when the sparse prefab has no collider.
                if let Some(id) = attack_range.as_deref() {
                    for range in &mut pf.comps {
                        if range.class == "CircleRange"
                            && !pf.circle_ranges.contains_key(&range.path)
                        {
                            range.class = "ConstBoxRange".into();
                            range.opts.insert("_rangeId".into(), serde_json::json!(id));
                            range.opts.insert("_scaleble".into(), serde_json::json!(0));
                        }
                    }
                }
                let bb = |k: &str| {
                    board
                        .iter()
                        .find(|(n, _)| n.eq_ignore_ascii_case(k))
                        .map(|(_, v)| *v)
                };
                let mut hosted = std::collections::BTreeSet::new();
                let mut attacks = Vec::new();
                for (mode, m) in pf.comps.iter().filter(|c| c.kind == "mode").enumerate() {
                    let Some(path) = m
                        .opts
                        .get("_attack")
                        .and_then(|r| r["$ref"].as_str())
                        .and_then(|s| s.split('#').next())
                    else {
                        continue;
                    };
                    let Some(a) = pf.at(path).find(|a| a.class == "RangedAttack") else {
                        continue;
                    };
                    if a.opt_i64("_elementDamageType") != 0
                        || a.opt_i64("_useDynamicAttackType") != 0
                    {
                        return Err("global aura token attack alternate packet".into());
                    }
                    let trigger = m
                        .opts
                        .get("_attackTrigger")
                        .and_then(|r| r["$ref"].as_str())
                        .and_then(|s| s.split('#').next())
                        .and_then(|path| pf.at(path).find(|c| c.class == "SelectorTrigger"))
                        .ok_or("token attack selector trigger missing")?;
                    let mut trigger = trigger.clone();
                    let selector_component = pf
                        .at(&trigger.path)
                        .find(|c| c.kind == "selector")
                        .ok_or("token co-located selector missing")?;
                    trigger.opts.insert("_selector".into(),serde_json::json!({"$ref":format!("{}#{}",selector_component.path,selector_component.class)}));
                    let selector = std::sync::Arc::new(crate::selector_runtime::compile_selector(
                        &pf, &trigger, &bb,
                    )?);
                    let dtype = match a.opt_i64("_damageType") {
                        1 => crate::data::DamageType::Physical,
                        2 => crate::data::DamageType::Magical,
                        3 => crate::data::DamageType::True,
                        _ => return Err("token attack damage type".into()),
                    };
                    let mut buffs = Vec::new();
                    for pb in a.buffs.get("_activeBuffs").into_iter().flatten() {
                        if let Some(cb) =
                            crate::enemy_casting_buff::bind_literal(pb, &bb, true, true)?
                        {
                            let spec = crate::systems::components::spec_of(
                                &cb,
                                crate::buff::SourceKind::EnemyTalent,
                                &mut self.programs,
                            );
                            buffs.push(self.buffs.register(spec));
                        }
                    }
                    attacks.push(NormalAttack {
                        path: a.path.clone(),
                        cooldown: None,
                        mode: mode as u8,
                        combat: m.opts.get("_combat").and_then(|r|r["$ref"].as_str())
                            ==m.opts.get("_attack").and_then(|r|r["$ref"].as_str()),
                        selector,
                        dtype,
                        scale: crate::fp::Fp::from_data(a.opt_f64("_atkScale")).mul(
                            crate::fp::Fp::from_data(bb(a.opt_str("_atkScaleKey")).unwrap_or(1.)),
                        ),
                        buffs,
                        pre_buffs: Vec::new(),
                        attack_state: false,
                    });
                    hosted.insert(m.path.clone());
                }
                let scenery = data.character_table.get(key).is_none();
                let mut template = if scenery {
                    crate::enemy_tile_spatial_tokens::scenery_template(key,asset)?
                } else {crate::predefined::source_template_with_attacks(
                    data,
                    &inst,
                    asset,
                    &self.level.character_runes,
                    self.level.rune_map_data.as_ref(),
                    &hosted,
                )?};
                if let Some(id) = attack_range.as_deref() {
                    template.range = data
                        .range_grids(id)
                        .ok_or_else(|| format!("global aura token talent range {id} missing"))?;
                }
                let index = self.ops.len();
                self.ops.push(template);
                if !attacks.is_empty() {
                    self.enemy_global_aura.attacks.insert(index, attacks);
                }
                Ok(crate::predefined::Spawn {
                    tile_before: None,
                    profile: Some(profile),
                    template: index,
                    inst,
                    abn: if scenery {crate::enemy_tile_spatial_tokens::SCENERY_FLAGS} else {0},
                    immune: 0,
                    combo: 0,
                })
            })();
            self.enemy_global_aura.tokens.insert(key.clone(), result);
        }
        fn ranges(v: &serde_json::Value, out: &mut Vec<String>) {
            match v {
                serde_json::Value::Object(m) => {
                    if let Some(id) = m.get("_rangeId").and_then(|v| v.as_str()) {
                        out.push(id.into());
                    }
                    for c in m.values() {
                        ranges(c, out);
                    }
                }
                serde_json::Value::Array(a) => {
                    for c in a {
                        ranges(c, out);
                    }
                }
                _ => {}
            }
        }
        let templates: serde_json::Value =
            serde_json::from_str(crate::rule_data_str!("enemy_global_aura_templates.json"))
                .unwrap();
        let mut ids = Vec::new();
        ranges(&templates, &mut ids);
        ids.extend(crate::enemy_target_range_selector_hosts::spawn_ranges().as_object().into_iter().flatten().map(|(id,_)|id.clone()));
        for id in ids {
            if let Some(grids) = data.range_grids(&id) {
                self.enemy_global_aura.ranges.insert(id, grids);
            }
        }
    }
    /// [STUB SpawnTokenOnRangeTile] Shared placement entry for lifecycle
    /// nodes; token attacks and passives retain the existing compiled Host.
    pub(crate) fn global_aura_spawn_cell(&mut self,source:Uid,key:&str,cell:crate::data::Cell)->Result<bool,String>{
        let mut spawn=self.enemy_global_aura.tokens.get(key).ok_or_else(||format!("chess token asset {key} missing"))?.clone()?;
        spawn.inst.cell=cell;let before=self.world.len();self.spawn_predefined(vec![spawn]);
        if self.world.len()>before {self.world.unit_meta[before].token_host=Some(source);self.world.host[before]=Some(source);Ok(true)}else{Ok(false)}
    }
    /// [STUB RangedAttack] These source TrapMode slots use the ordinary
    /// selector and normal damage/Buff consumers, including opposite-side
    /// player targets. Modes without an attack stay idle. Text does not
    /// specify animation/projectile delay: settle at this ordinary attack slot.
    pub(crate) fn global_aura_token_attack(&mut self, owner: Uid) -> bool {
        use crate::fp::Fp;
        let Some(op) = self.world.op[owner as usize].as_ref() else {
            return false;
        };
        let Some(attacks) = self.enemy_global_aura.attacks.get(&(op.template as usize)) else {
            return false;
        };
        if !self.world.alive[owner as usize] {return true;}
        let mode = self.world.comp[owner as usize]
            .as_ref()
            .map(|s| s.mode)
            .unwrap_or(0);
        let candidates = attacks.iter().filter(|a| a.mode == mode).cloned().collect::<Vec<_>>();
        if candidates.is_empty() {
            return true;
        }
        // [STUB Character attack cooldown] Like ordinary op_cooldown_tick,
        // cooldown elapses while control prevents a new attack from starting.
        let ready={
            let left=self.enemy_global_aura.attack_left.entry(owner).or_default();
            *left-=self.dt;*left<=Fp::ZERO
        };
        let ab=self.world.abnormal[owner as usize];
        let combat=candidates.iter().any(|a|a.combat) && ab&crate::buff::ABN_DISABLE_COMBAT==0
            && self.blocked_enemy_combat_target(owner).is_some();
        if ab
            & (crate::buff::ABN_STUNNED
                | crate::buff::ABN_FROZEN
                | crate::buff::ABN_SLEEP
                | crate::buff::ABN_PALSY)
            != 0
            || self.op_is_disarmed(owner)
            || (combat && ab&crate::buff::ABN_DISARMED_COMBAT!=0)
        {
            return true;
        }
        // A6 g9j: a group slot keeps Character ATTACK while its trigger
        // still finds a target (猜想: AttackState persists across the
        // cooldown and exits to IDLE on losing every target).
        let publishes = candidates.iter().any(|a| a.attack_state);
        if !ready {
            if publishes && self.world.op_state[owner as usize] == crate::systems::combat::OP_ATTACK {
                let mut any = false;
                for candidate in candidates.iter().filter(|a| a.attack_state) {
                    match self.find_selector_targets(owner, owner, &candidate.selector, &[]) {
                        Ok(found) => { if !found.is_empty() { any = true; break; } }
                        Err(e) => { self.refuse(crate::backend::Mech::Component, e); return true; }
                    }
                }
                if !any { self.world.op_state[owner as usize] = crate::systems::combat::OP_IDLE; }
            }
            return true;
        }
        let mut attack = None;
        let mut targets = Vec::new();
        for candidate in candidates {
            match self.find_selector_targets(owner, owner, &candidate.selector, &[]) {
                Ok(found) if !found.is_empty() => { attack=Some(candidate); targets=found; break; }
                Ok(_) => {}
                Err(e) => { self.refuse(crate::backend::Mech::Component, e); return true; }
            }
        }
        let Some(attack) = attack else {
            if publishes && self.world.op_state[owner as usize] == crate::systems::combat::OP_ATTACK {
                self.world.op_state[owner as usize] = crate::systems::combat::OP_IDLE;
            }
            return true;
        };
        if attack.attack_state { self.world.op_state[owner as usize] = crate::systems::combat::OP_ATTACK; }
        self.enemy_global_aura.attack_left.insert(
            owner,
            attack.cooldown.unwrap_or_else(||crate::systems::scheduler::attack_interval(
                self.world.attrs[owner as usize].get(crate::attributes::Attr::BaseAttackTime),
                self.world.attrs[owner as usize].get(crate::attributes::Attr::AttackSpeed),
            )),
        );
        for target in targets {
            // A6 g9j: the group's AnimatedActionToTargetAbility child.
            for &spec in &attack.pre_buffs {
                if !self.world.alive[target as usize] {break;}
                let epoch = self.node_refusal_epoch;
                self.add_buff(spec, target, Some(owner));
                if self.node_refusal_epoch != epoch {return true;}
            }
            if !attack.pre_buffs.is_empty() && !self.world.alive[target as usize] {continue;}
            if attack.scale>Fp::ZERO {self.deal_normal_damage_ex(
                owner,
                target,
                self.world.stats[owner as usize].atk.mul(attack.scale),
                attack.dtype,
                Fp::ZERO,
                Fp::ZERO,
                false,
            );}
            if self.world.alive[target as usize] {
                for &spec in &attack.buffs {
                    self.add_buff(spec, target, Some(owner));
                }
            }
        }
        true
    }
    pub(crate) fn run_global_aura_node(
        &mut self,
        cx: &crate::systems::nodes::Ctx,
        p: &crate::enemy_global_aura_runtime::Plan,
    ) -> bool {
        use crate::enemy_global_aura_runtime::Plan;
        let result = (|| -> Result<bool, String> {
            Ok(match p {
                Plan::Heal {
                    target,
                    source,
                    value,
                    scale,
                    ignore_free,
                } => {
                    let Some(target) = self.node_role(cx, *target) else {
                        return Ok(false);
                    };
                    if !*ignore_free
                        && self.world.abnormal[target as usize] & crate::buff::ABN_HEAL_FREE != 0
                    {
                        return Ok(false);
                    }
                    let source = self.node_role(cx, *source);
                    let value = match value {
                        crate::nodes::BbRef::Lit(v) => *v,
                        crate::nodes::BbRef::Rt(_) => {
                            cx.buff.and_then(|id| self.bb_get(id, *value))
                        }
                    }
                    .ok_or("FixedValueHeal value missing")?;
                    self.heal_from(source, target, crate::fp::Fp::from_f32(value).mul(*scale));
                    true
                }
                Plan::InAttackRange { unit, target } => {
                    let (Some(unit), Some(target)) =
                        (self.node_role(cx, *unit), self.node_role(cx, *target))
                    else {
                        return Ok(false);
                    };
                    self.multi_target_in_range(target, unit)
                }
                Plan::InsertRoute { source, target } => {
                    let (Some(source), Some(target)) =
                        (self.node_role(cx, *source), self.node_role(cx, *target))
                    else {
                        return Ok(false);
                    };
                    self.global_aura_insert_route(source, target)?
                }
                Plan::SpawnRange {
                    passable,
                    source,
                    target,
                    key,
                    range,
                    count,
                    random,
                    buildable,
                } => {
                    let (Some(source), Some(target)) =
                        (self.node_role(cx, *source), self.node_role(cx, *target))
                    else {
                        return Ok(false);
                    };
                    let spawn = self
                        .enemy_global_aura
                        .tokens
                        .get(key)
                        .ok_or_else(|| format!("SpawnTokenOnRangeTile asset {key} missing"))?
                        .clone()?;
                    let offsets = self
                        .enemy_global_aura
                        .ranges
                        .get(range)
                        .ok_or_else(|| format!("SpawnTokenOnRangeTile range {range} missing"))?
                        .clone();
                    let centre = crate::world::World::cell_of(self.world.pos[target as usize]);
                    let mut cells = offsets
                        .into_iter()
                        .map(|(r, c)| crate::data::Cell {
                            row: centre.row + r,
                            col: centre.col + c,
                        })
                        .filter(|&cell| {
                            self.level.tile(cell).is_some_and(|tile| {
                                (!*buildable || tile.buildable != 0)
                                    && passable.is_none_or(|mask|tile.passable_mask&mask!=0)
                                    && self.op_at_cell
                                        [(cell.row * self.level.width + cell.col) as usize]
                                        .is_none()
                            })
                        })
                        .collect::<Vec<_>>();
                    let mut spawned = false;
                    for _ in 0..(*count).min(cells.len()) {
                        // Text does not prescribe tile order; random placement
                        // uses the battle RNG and removes a chosen tile once.
                        let at = if *random {
                            self.roll_index(cells.len())
                        } else {
                            0
                        };
                        let cell = cells.remove(at);
                        let mut instance = spawn.clone();
                        instance.inst.cell = cell;
                        let before = self.world.len();
                        self.spawn_predefined(vec![instance]);
                        if self.world.len() > before {
                            self.world.unit_meta[before].token_host = Some(source);
                            spawned = true;
                        }
                    }
                    spawned
                }
            })
        })();
        match result {
            Ok(v) => v,
            Err(e) => {
                self.refuse(crate::backend::Mech::Component, e);
                false
            }
        }
    }
    fn global_aura_insert_route(&mut self, source: Uid, target: Uid) -> Result<bool, String> {
        let u = target as usize;
        let Some(mut mover) = self.world.mover[u] else {
            return Ok(false);
        };
        let original = mover.plan as usize;
        let mut plan = self
            .plans
            .get(original)
            .and_then(Option::as_ref)
            .ok_or("insert route original plan missing")?
            .clone();
        let start = crate::world::World::cell_of(self.world.pos[u]);
        let end = crate::world::World::cell_of(self.world.pos[source as usize]);
        let route = crate::data::Route {
            motion_mode: i64::from(self.world.motion[u].path_mode),
            start,
            end,
            checkpoints: vec![],
            allow_diagonal: true,
            visit_every_tile_center: false,
            visit_every_node_center: false,
            visit_every_check_point: true,
            spawn_offset: (crate::fp::Fp::ZERO, crate::fp::Fp::ZERO),
            spawn_random_range: (crate::fp::Fp::ZERO, crate::fp::Fp::ZERO),
        };
        let opts = crate::route::CompileOpts {
            teleport: true,
            hole_route: true,
            native_route: true,
            native_flying: true,
            native_no_grid: true,
            native_checkpoint: true,
            native_appear_turns: true,
            native_final_distance: true,
            native_tile_cost: true,
            native_tile_obstacle: true,
        };
        let inserted = crate::route::compile_with(&self.level, &route, opts)?;
        let index = mover.step as usize;
        let native = inserted
            .native
            .ok_or("insert route native segment absent")?;
        let segment = native
            .segments
            .first()
            .cloned()
            .ok_or("insert route move segment absent")?;
        if let Some(current) = plan.native.as_mut() {
            current.segments.insert(index, segment);
        }
        plan.steps.insert(
            index,
            crate::route::Step::MoveTo {
                x: self.world.pos[source as usize].0,
                y: self.world.pos[source as usize].1,
                remain_after: crate::fp::Fp::ZERO,
                fallback: false,
            },
        );
        if self.plans.len() >= u16::MAX as usize {
            return Err("insert route plan capacity".into());
        }
        mover.plan = self.plans.len() as u16;
        mover.wait_until = None;
        self.plans.push(Some(plan));
        self.level.routes.push(self.level.routes[original].clone());
        self.plan_refusals_done.push(false);
        self.world.mover[u] = Some(mover);
        self.world.native_cursor[u] = Some(crate::route::CursorState::new(
            self.level.width,
            self.level.height,
            crate::steering::V2 {
                x: self.world.pos[u].0.to_f64() as f32,
                y: self.world.pos[u].1.to_f64() as f32,
            },
        ));
        Ok(true)
    }
    pub(crate) fn global_aura_matches(&self, owner: Uid, t: usize, i: usize, target: Uid) -> bool {
        let CKind::Aura {
            validator,
            lifecycle: Some(g),
            ..
        } = &self.comp_ability(t, i).kind
        else {
            return true;
        };
        if !self.world.comp[owner as usize]
            .as_ref()
            .is_some_and(|s| s.physics_attached.get(i) == Some(&true))
        {
            return false;
        }
        if self.world.disappeared[owner as usize] && g.clear_disappear {
            return false;
        }
        if self.reborning(owner) && !g.ignore_fake_death {
            return false;
        }
        validator
            .as_ref()
            .is_none_or(|v| self.aura_validator_matches(owner, target, v))
    }

    pub(crate) fn global_aura_on_disappear(&mut self, owner: Uid) {
        let Some(t) = self.comp_tpl(owner) else {
            return;
        };
        for i in 0..self.comp_n(t) {
            let CKind::Aura {
                lifecycle: Some(g), ..
            } = self.comp_ability(t, i).kind
            else {
                continue;
            };
            if g.clear_disappear {
                self.global_aura_clear_buffs(owner, i, g);
            }
        }
    }

    pub(crate) fn global_aura_fake_death(&mut self, owner: Uid) {
        let Some(t) = self.comp_tpl(owner) else {
            return;
        };
        for i in 0..self.comp_n(t) {
            let CKind::Aura {
                lifecycle: Some(g), ..
            } = self.comp_ability(t, i).kind
            else {
                continue;
            };
            if !g.ignore_fake_death {
                self.global_aura_clear_buffs(owner, i, g);
            }
        }
    }

    pub(crate) fn global_aura_on_reborn(&mut self, target: Uid) {
        // A fake death preserves identity. The rebirth subscription must
        // invalidate its old row so cleared recipient Buffs can attach again.
        let owners = self.world.registered_units.clone();
        for owner in owners {
            if !self.world.alive[owner as usize] || self.world.comp[owner as usize].is_none() {
                continue;
            }
            let Some(t) = self.comp_tpl(owner) else {
                continue;
            };
            for i in 0..self.comp_n(t) {
                if !self.comp_active(owner, t, i) {
                    continue;
                }
                let CKind::Aura {
                    lifecycle: Some(g), ..
                } = self.comp_ability(t, i).kind
                else {
                    continue;
                };
                if owner == target {
                    // Its own passive Buffs were cleared by fake death too.
                    for spec in self.comp_specs[t][i].unmanaged.clone() {
                        if let Some(b) = self.add_buff(spec, owner, Some(owner)) {
                            self.world.comp[owner as usize]
                                .as_mut()
                                .unwrap()
                                .held
                                .push((i as u16, b));
                        }
                    }
                    let all = self.world.registered_units.clone();
                    for u in all {
                        if self.world.alive[u as usize] {
                            self.global_aura_deal_target(owner, t, i, u);
                        }
                    }
                }
                if !g.listen_reborn || g.only_started {
                    continue;
                }
                let old = self.world.comp[owner as usize]
                    .as_ref()
                    .unwrap()
                    .aura
                    .iter()
                    .filter(|(a, u, _)| *a as usize == i && *u == target)
                    .map(|(_, _, b)| *b)
                    .collect::<Vec<_>>();
                if g.remove_first_reborn {
                    for &b in &old {
                        self.remove_buff(b, "aura_reborn");
                    }
                }
                // Without force-removal, still-running effects retain their
                // row. Text does not specify renewal of an already live Buff.
                if old.iter().any(|&b| !self.buffs.insts[b as usize].finished) {
                    continue;
                }
                if let Some(st) = self.world.comp[owner as usize].as_mut() {
                    st.aura.retain(|(a, u, _)| *a as usize != i || *u != target);
                    st.aura_targets
                        .retain(|(a, u)| *a as usize != i || *u != target);
                    if g.remove_first_reborn {
                        st.aura_seen
                            .retain(|(a, u)| *a as usize != i || *u != target);
                    }
                }
                self.global_aura_deal_target(owner, t, i, target);
            }
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        buff::{BuffSpec, SourceKind},
        component::{CAbility, CRange},
        data::Cell,
        event::{NullSink, Side},
        fp::Fp,
        snapshot::Direction,
        systems::components::CompState,
    };
    fn field() -> Battle<NullSink> {
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            NullSink,
            false,
        )
        .unwrap();
        b.deploy_queue.clear();
        b
    }
    fn unit(b: &mut Battle<NullSink>, side: Side, id: &str) -> Uid {
        let mut a = [Fp::ZERO; N_ATTR];
        a[Attr::MaxHp.idx()] = Fp::from_int(10000);
        a[Attr::Atk.idx()] = Fp::from_int(100);
        let u = b.world.spawn(side, 1, (Fp::ONE, Fp::ONE), AttrSet::new(a));
        b.buffs.ensure_owner(u);
        b.world.unit_meta[u as usize].id = id.into();
        if side == Side::Enemy {
            b.world.enemy[u as usize] = Some(crate::world::EnemyComp {
                template: 0,
                block_cost: 1,
                apply_way: 0,
                range_radius: Fp::ONE,
                life_point_reduce: 1,
                flying: false,
                unblockable: false,
                unharmful: false,
                always_count_as_killed: false,
            });
        }
        u
    }
    fn install(b: &mut Battle<NullSink>, key: &str, suffix: &str, board: &[(&str, f64)]) -> Uid {
        let p = crate::prefab::get().enemy(key).unwrap();
        let a = p
            .comps
            .iter()
            .find(|a| a.class == "GlobalAuraAbility" && a.path.ends_with(suffix))
            .unwrap();
        let kind = crate::component::bind_global_aura(
            p,
            a,
            &|k| {
                board
                    .iter()
                    .find(|(n, _)| n.eq_ignore_ascii_case(k))
                    .map(|(_, v)| *v)
            },
            true,
            true,
        )
        .unwrap();
        b.level.enemies[0].comp.abilities = vec![CAbility {
            path: a.path.clone(),
            class: a.class.clone(),
            kind,
            selector: None,
            toggle_group: None,
            alias: String::new(),
            skill_inactive: false,
            talent: true,
            mode: None,
        }];
        b.init_global_aura_hosts(crate::c10e_tests::data().unwrap());
        b.register_comp_specs();
        let u = unit(b, Side::Enemy, key);
        b.world.comp[u as usize] = Some(CompState {
            on: vec![false],
            latched: vec![false],
            ..Default::default()
        });
        u
    }
    fn refresh(b: &mut Battle<NullSink>, o: Uid) {
        let CKind::Aura {
            filter,
            exclude_self,
            prof_mask,
            rarity_mask,
            ..
        } = b.comp_ability(0, 0).kind
        else {
            panic!()
        };
        b.comp_aura(
            o,
            0,
            0,
            CRange::Global,
            filter,
            exclude_self,
            (prof_mask, rarity_mask),
        );
    }
    fn held(b: &Battle<NullSink>, u: Uid, key: &str) -> Vec<u32> {
        b.buffs.by_owner[u as usize]
            .iter()
            .copied()
            .filter(|&id| {
                let i = &b.buffs.insts[id as usize];
                !i.finished && b.buffs.specs[i.spec as usize].key == key
            })
            .collect()
    }
    fn hit(b: &mut Battle<NullSink>, u: Uid, dtype: crate::data::DamageType) {
        b.node_damage(crate::systems::damage::NodePacket {
            src: None,
            at: u,
            dst: u,
            atk: Fp::from_int(100),
            dtype,
            attack_type: None,
            calc: false,
            skip: false,
            unhurtable: true,
            ignore_for_sp: true,
        });
    }
    #[test]
    // TEXT enemy_2007_flwitch RespawnTimeMul.respawn_time "如果目标在冻结状态下死亡或撤退，使其再部署时间加倍"
    fn frozen_death_changes_real_card_until_next_deploy_only() {
        for frozen in [false, true] {
            let mut b = field();
            b.ops[0].respawn_time = 70;
            b.ops[0].respawn_time_data = Some(70);
            let o = install(
                &mut b,
                "enemy_2007_flwitch",
                "/RespawnTimeMul",
                &[("respawn_time", 2.)],
            );
            b.comp_attach(o, 0, 0);
            let target = b.deploy_squad_unit(0, Cell { row: 0, col: 0 }, Direction::Right, 0);
            assert_eq!(
                held(&b, target, "flwitch_t[respwan_mul]").len(),
                1,
                "birth subscription"
            );
            if frozen {
                let mut spec =
                    BuffSpec::simple("text_frozen", SourceKind::EnemyTalent, None, vec![]);
                spec.abnormal = crate::buff::ABN_FROZEN;
                spec.native_abnormal_flags = Ok(1i64 << 16);
                let spec = b.buffs.register(spec);
                b.add_buff(spec, target, Some(o));
            }
            b.finish_unit(target, Some(o), "damage");
            assert_eq!(
                b.cards[0].ready_frame - b.frame,
                crate::systems::deploy::respawn_ticks(if frozen { 140 } else { 70 })
            );
            b.frame = b.cards[0].ready_frame;
            let next = b.deploy_squad_unit(0, Cell { row: 0, col: 0 }, Direction::Right, 0);
            b.comp_on_death(o);
            b.finish_unit(next, None, "damage");
            assert_eq!(
                b.cards[0].ready_frame - b.frame,
                crate::systems::deploy::respawn_ticks(70)
            );
        }
    }
    #[test]
    // TEXT enemy_2114_dylbgg GlobalDyBuff.damage_resistance "炭长矛与枣大刀在场时，自身受到的物理和法术伤害降低": each authored marker grants source resistance; disappearance/unload removes its derived Buff.
    fn global_dy_resistance_reaches_damage_packets_and_cleans_up() {
        use crate::data::DamageType;
        let mut b = field();
        let o = install(
            &mut b,
            "enemy_2114_dylbgg",
            "/GlobalDyBuff",
            &[("damage_resistance", 0.4)],
        );
        let target = unit(&mut b, Side::Enemy, "marked");
        let unmarked = unit(&mut b, Side::Enemy, "unmarked");
        let marker = b.buffs.register(BuffSpec::simple(
            "dy_group_flag_buff",
            SourceKind::EnemyTalent,
            None,
            vec![],
        ));
        b.add_buff(marker, target, Some(target));
        b.comp_attach(o, 0, 0);
        assert_eq!(held(&b, target, "enemy_dylbgg_buff").len(), 1);
        assert!(held(&b, unmarked, "enemy_dylbgg_buff").is_empty());
        assert!(held(&b, o, "enemy_dylbgg_buff").is_empty(), "exclude self");
        for dtype in [DamageType::Physical, DamageType::Magical] {
            let hp = b.world.hp[o as usize];
            hit(&mut b, o, dtype);
            assert!((hp - b.world.hp[o as usize] - Fp::from_int(60)).abs() < Fp::from_data(0.001));
        }
        let hp = b.world.hp[o as usize];
        hit(&mut b, o, DamageType::True);
        assert!((hp - b.world.hp[o as usize] - Fp::from_int(100)).abs() < Fp::from_data(0.001));
        refresh(&mut b, o);
        assert_eq!(
            held(&b, o, "enemy_dylbgg_damage_resistance").len(),
            1,
            "no duplicate"
        );
        b.enemy_disappear(o);
        assert!(held(&b, o, "enemy_dylbgg_damage_resistance").is_empty());
        b.world.disappeared[o as usize] = false;
        b.world.state_abn[o as usize] = 0;
        let pre = b.world.attrs[o as usize];
        b.recompute_attrs(o, &pre);
        refresh(&mut b, o);
        assert_eq!(held(&b, o, "enemy_dylbgg_damage_resistance").len(), 1);
        b.comp_on_death(o);
        assert!(held(&b, o, "enemy_dylbgg_damage_resistance").is_empty());
        let hp = b.world.hp[o as usize];
        hit(&mut b, o, DamageType::Magical);
        assert!((hp - b.world.hp[o as usize] - Fp::from_int(100)).abs() < Fp::from_data(0.001));
    }
    #[test]
    // TEXT enemy_2114_dylbgg GlobalDyBuff.damage_resistance "炭长矛与枣大刀在场时，自身受到的物理和法术伤害降低": the ordinary compiled Normal-mode ability activates on mode switch, never in Default.
    fn late_declared_global_uses_the_ordinary_mode_attachment_path() {
        let scope: serde_json::Value = serde_json::from_str(include_str!(
            "../../../ak_game/fixtures/text_enemy_global_aura_members.json"
        ))
        .unwrap();
        let row = &scope["regression_component_objects"][0];
        let mut snap = crate::c13_tests::basic();
        snap.level_id = row["level"].as_str().unwrap().into();
        let level = crate::data::Level::load(crate::c10e_tests::data().unwrap(), &snap).unwrap();
        let mut template = level
            .enemies
            .iter()
            .find(|t| t.key == row["enemy"].as_str().unwrap())
            .unwrap()
            .clone();
        template
            .comp
            .abilities
            .retain(|a| a.class == "GlobalAuraAbility");
        assert_eq!(template.comp.abilities.len(), 1);
        assert_eq!(template.comp.abilities[0].mode, Some(1));
        let mut b = field();
        b.sm_modes[0] = crate::enemy_sm::modes_of(&template.prefab);
        b.level.enemies[0] = template;
        b.register_comp_specs();
        let owner = unit(&mut b, Side::Enemy, "enemy_2114_dylbgg");
        b.world.comp[owner as usize] = Some(CompState {
            mode: 0,
            mode_known: true,
            mode_present: true,
            on: vec![false],
            latched: vec![false],
            ..Default::default()
        });
        let target = unit(&mut b, Side::Enemy, "marked");
        let mark = b.buffs.register(BuffSpec::simple(
            "dy_group_flag_buff",
            SourceKind::EnemyTalent,
            None,
            vec![],
        ));
        b.add_buff(mark, target, Some(target));
        b.global_aura_on_unit_born(target);
        assert!(held(&b, target, "enemy_dylbgg_buff").is_empty());
        b.comp_switch_mode(owner, 1, "text_normal_mode");
        assert_eq!(held(&b, target, "enemy_dylbgg_buff").len(), 1);
        let hp = b.world.hp[owner as usize];
        hit(&mut b, owner, crate::data::DamageType::Physical);
        assert!((hp - b.world.hp[owner as usize] - Fp::from_int(60)).abs() < Fp::from_data(0.001));
        b.comp_switch_mode(owner, 0, "text_default_mode");
        assert!(held(&b, target, "enemy_dylbgg_buff").is_empty());
    }
    #[test]
    // TEXT GlobalAuraAbility target_id/tag "指定目标、机械": ID/tag filters retain side and category; a birth attaches once.
    fn shared_id_tag_filters_and_repeat_birth() {
        let mut b = field();
        let o = install(&mut b, "enemy_1513_dekght", "/TriggerRage", &[]);
        let right = unit(&mut b, Side::Enemy, "enemy_1513_dekght_2");
        let wrong = unit(&mut b, Side::Enemy, "wrong");
        b.comp_attach(o, 0, 0);
        assert_eq!(held(&b, right, "dekght[trigger_rage]").len(), 1);
        assert!(held(&b, wrong, "dekght[trigger_rage]").is_empty());
        b.global_aura_on_unit_born(right);
        assert_eq!(held(&b, right, "dekght[trigger_rage]").len(), 1);
        b.comp_attach(o, 0, 0);
        assert_eq!(
            held(&b, right, "dekght[trigger_rage]").len(),
            1,
            "repeat attach"
        );
        let mut b = field();
        let o = install(&mut b, "enemy_1532_minima", "/Aura", &[("atk", 0.2)]);
        let right = unit(&mut b, Side::Enemy, "machine");
        let wrong = unit(&mut b, Side::Enemy, "other");
        b.world.unit_meta[right as usize]
            .filter_tags
            .push("machine".into());
        b.comp_attach(o, 0, 0);
        assert_eq!(held(&b, right, "enemy_miinma_t2").len(), 1);
        assert!(held(&b, wrong, "enemy_miinma_t2").is_empty());
        assert!(
            (b.world.stats[right as usize].atk - Fp::from_int(120)).abs() < Fp::from_data(0.001)
        );
    }
    #[test]
    // TEXT enemy_2082_skzdd Respawn_S1.respawn_time "主动撤退的单位再部署时间大幅延长": professionMask 639 includes all eight professions and excludes TOKEN/TRAP.
    fn profession_639_filters_tokens_and_real_withdrawal_doubles_redeploy() {
        let mut b = field();
        let o = install(
            &mut b,
            "enemy_2082_skzdd",
            "/Respawn_S1",
            &[("respawn_time", 2.)],
        );
        b.ops[0].profession = "WARRIOR".into();
        b.ops[1].profession = "TOKEN".into();
        b.ops[0].respawn_time = 70;
        b.ops[0].respawn_time_data = Some(70);
        b.comp_attach(o, 0, 0);
        let character = b.deploy_squad_unit(0, Cell { row: 0, col: 0 }, Direction::Right, 0);
        let token = b.deploy_squad_unit(1, Cell { row: 0, col: 2 }, Direction::Right, 1);
        assert_eq!(held(&b, character, "enemy_skzdd_respawn_mark").len(), 1);
        assert!(held(&b, token, "enemy_skzdd_respawn_mark").is_empty());
        b.finish_unit(character, None, "withdraw");
        assert_eq!(
            b.cards[0].ready_frame - b.frame,
            crate::systems::deploy::respawn_ticks(140)
        );
    }
    #[test]
    // TEXT enemy_1513_dekght TriggerRage "当凋零骑士死亡时，攻击力、攻击速度、移动速度大幅提升": receiver-owned attributes survive the source's cleanup.
    fn partner_death_runs_recipient_rage_attributes() {
        let mut b = field();
        let o = install(
            &mut b,
            "enemy_1513_dekght",
            "/TriggerRage",
            &[("atk", 0.5), ("attack_speed", 50.), ("move_speed", 0.5)],
        );
        let target = unit(&mut b, Side::Enemy, "enemy_1513_dekght_2");
        b.comp_attach(o, 0, 0);
        assert_eq!(b.world.stats[target as usize].atk, Fp::from_int(100));
        b.world.alive[o as usize] = false;
        b.comp_on_death(o);
        b.tick_buffs(target);
        assert_eq!(held(&b, target, "dekght[rage]").len(), 1);
        assert!(
            (b.world.stats[target as usize].atk - Fp::from_int(150)).abs() < Fp::from_data(0.001)
        );
        assert!(held(&b, target, "dekght[trigger_rage]").is_empty());
    }
    #[test]
    // TEXT enemy_3010_mcreep GetHeal.heal_scale "友方单位，在医疗干员攻击范围内可恢复生命"
    fn medic_profession_rarity_range_and_real_healing() {
        let mut b = field();
        let o = install(
            &mut b,
            "enemy_3010_mcreep",
            "/GetHeal",
            &[("heal_scale", 0.5)],
        );
        b.ops[0].profession = "MEDIC".into();
        b.ops[0].stars = 6;
        b.ops[1].profession = "WARRIOR".into();
        let medic = b.deploy_squad_unit(0, Cell { row: 0, col: 0 }, Direction::Right, 0);
        let wrong = b.deploy_squad_unit(1, Cell { row: 0, col: 2 }, Direction::Right, 1);
        b.comp_attach(o, 0, 0);
        assert_eq!(held(&b, medic, "mcreep_t[get_heal]").len(), 1);
        assert!(held(&b, wrong, "mcreep_t[get_heal]").is_empty());
        let c = crate::world::World::cell_of(b.world.pos[o as usize]);
        let bit = (c.row * b.level.width + c.col) as usize;
        b.world.op[medic as usize]
            .as_mut()
            .unwrap()
            .range_bits
            .clear();
        b.world.hp[o as usize] = Fp::from_int(1000);
        let before = b.world.hp[o as usize];
        b.tick_buffs(medic);
        assert_eq!(b.world.hp[o as usize], before);
        b.world.op[medic as usize].as_mut().unwrap().range_bits.insert(c);
        for _ in 0..31 {
            b.tick_buffs(medic);
        }
        let expected = b.world.stats[medic as usize].atk.mul(Fp::from_data(0.5));
        assert!(
            (b.world.hp[o as usize] - before - expected).abs() < Fp::from_data(0.001),
            "actual periodic healing uses the authored 0.5 ratio"
        );
        b.ops[0].stars = 7;
        refresh(&mut b, o);
        assert!(
            held(&b, medic, "mcreep_t[get_heal]").is_empty(),
            "rarity mask"
        );
    }
    #[test]
    // TEXT GlobalAuraAbility _listenUnitRebornEvent/_tryRemoveBuffFirstWhenReborn "复活后": restored same-UID recipients regain effects, while owner fake-death/disappearance obey independent options.
    fn rebirth_disappearance_and_detach_options_preserve_lifetime() {
        let mut b = field();
        let o = install(&mut b, "enemy_1532_minima", "/Aura", &[("atk", 0.2)]);
        let target = unit(&mut b, Side::Enemy, "machine");
        b.world.unit_meta[target as usize]
            .filter_tags
            .push("machine".into());
        if let CKind::Aura {
            lifecycle: Some(g), ..
        } = &mut b.level.enemies[0].comp.abilities[0].kind
        {
            g.listen_reborn = true;
            g.remove_first_reborn = true;
        }
        b.comp_attach(o, 0, 0);
        let old = held(&b, target, "enemy_miinma_t2")[0];
        b.remove_buff(old, "text_fake_death");
        b.global_aura_on_reborn(target);
        assert_eq!(held(&b, target, "enemy_miinma_t2").len(), 1);
        assert!(!held(&b, target, "enemy_miinma_t2").contains(&old));
        b.global_aura_on_reborn(target);
        assert_eq!(held(&b, target, "enemy_miinma_t2").len(), 1);
        b.enemy_disappear(o);
        assert_eq!(
            held(&b, target, "enemy_miinma_t2").len(),
            1,
            "clear flag false"
        );
        b.world.disappeared[o as usize] = false;
        b.global_aura_fake_death(o);
        assert!(held(&b, target, "enemy_miinma_t2").is_empty());
        b.global_aura_on_reborn(o);
        assert_eq!(held(&b, target, "enemy_miinma_t2").len(), 1);
        if let CKind::Aura {
            lifecycle: Some(g), ..
        } = &mut b.level.enemies[0].comp.abilities[0].kind
        {
            g.remove_on_detach = false;
        }
        b.comp_detach(o, 0);
        assert_eq!(
            held(&b, target, "enemy_miinma_t2").len(),
            1,
            "do not clear on detach"
        );
    }
    #[test]
    // TEXT enemy_2120_dywqgs SummonChessWhenBorn "每次部署单位时，在该单位周围4格的可部署位置部署一枚瑕"
    fn new_deploy_spawns_real_token_in_a_free_adjacent_tile_once() {
        let mut b = field();
        let o = install(
            &mut b,
            "enemy_2120_dywqgs",
            "/SummonChessWhenBorn",
            &[("cd_duration", 30.)],
        );
        let dependency = b.enemy_global_aura.tokens["trap_226_dychss"]
            .as_ref()
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(dependency.profile.is_some());
        b.comp_attach(o, 0, 0);
        let before = b.world.len();
        let deploy = (0..b.level.height)
            .flat_map(|row| (0..b.level.width).map(move |col| Cell { row, col }))
            .find(|&c| {
                b.level.tile(c).is_some_and(|t| t.buildable != 0)
                    && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(r, k)| {
                        b.level
                            .tile(Cell {
                                row: c.row + r,
                                col: c.col + k,
                            })
                            .is_some_and(|t| t.buildable != 0)
                    })
            })
            .expect("arena has adjacent deployable cells");
        let target = b.deploy_squad_unit(0, deploy, Direction::Right, 0);
        let tokens = (before..b.world.len())
            .filter(|&u| b.world.unit_meta[u].id == "trap_226_dychss")
            .collect::<Vec<_>>();
        assert_eq!(
            tokens.len(),
            1,
            "refused={:?} targets={:?} units={:?}",
            b.refused,
            b.world.comp[o as usize].as_ref().unwrap().aura_targets,
            b.world.unit_meta.iter().map(|u| &u.id).collect::<Vec<_>>()
        );
        let token = tokens[0];
        let cell = crate::world::World::cell_of(b.world.pos[token]);
        assert_eq!(
            (cell.row - deploy.row).abs() + (cell.col - deploy.col).abs(),
            1
        );
        assert!(b.level.tile(cell).unwrap().buildable != 0);
        assert_eq!(b.world.unit_meta[token].token_host, Some(o));
        assert!(b.world.op[token].is_some());
        let count = b.world.len();
        b.global_aura_on_unit_born(target);
        refresh(&mut b, o);
        assert_eq!(b.world.len(), count);
        // TEXT trap_226_dychss RangedAttack "会攻击周围的我方目标并使其眩晕": the authored S1 slot has a real damage and control consumer.
        b.comp_switch_mode(token as u32, 1, "text_chess_activate");
        let hp = b.world.hp[target as usize];
        assert!(b.global_aura_token_attack(token as u32));
        assert!(b.world.hp[target as usize] < hp);
        assert_ne!(
            b.world.abnormal[target as usize] & crate::buff::ABN_STUNNED,
            0
        );
        let stun = held(&b, target, "stun");
        assert_eq!(stun.len(), 1);
        assert_eq!(
            b.buffs.specs[b.buffs.insts[stun[0] as usize].spec as usize].life,
            Some(Fp::ONE),
            "attack@stun=1 overrides the area talent's stun=10"
        );
        let hp = b.world.hp[target as usize];
        b.global_aura_token_attack(token as u32);
        assert_eq!(b.world.hp[target as usize], hp, "ordinary attack cooldown");
        // TEXT Entity.get_isDisarmed: INVINCIBLE suppresses ordinary disarm,
        // while FORCE_DISARMED and control flags still prevent a new attack.
        for (flags,can_attack) in [
            (crate::buff::ABN_DISARMED,false),
            (crate::buff::ABN_DISARMED|crate::buff::ABN_INVINCIBLE,true),
            (crate::buff::ABN_FORCE_DISARMED|crate::buff::ABN_INVINCIBLE,false),
            (crate::buff::ABN_STUNNED|crate::buff::ABN_INVINCIBLE,false),
            (crate::buff::ABN_FROZEN,false),
            (crate::buff::ABN_SLEEP,false),
            (crate::buff::ABN_PALSY,false),
            (0,true),
        ] {
            b.world.abnormal[token]=flags;
            b.enemy_global_aura.attack_left.insert(token as u32,Fp::ZERO);
            b.world.hp[target as usize]=b.world.stats[target as usize].max_hp;
            let hp=b.world.hp[target as usize];
            assert!(b.global_aura_token_attack(token as u32));
            assert_eq!(b.world.hp[target as usize]<hp,can_attack,"flags={flags}");
        }
    }
    #[test]
    // TEXT enemy_2123_dyjsww ModifyRoute "使场上除矩兽以外的敌人以自身为目标点移动，直到自身被击倒或退场"
    fn temporary_route_checkpoint_is_private_and_skipped_when_source_finishes() {
        let mut b = field();
        let o = install(&mut b, "enemy_2123_dyjsww", "/ModifyRoute", &[]);
        let target = unit(&mut b, Side::Enemy, "ordinary");
        let excluded = unit(&mut b, Side::Enemy, "enemy_2124_dyjsfg");
        let mut excluded_template = b.level.enemies[0].clone();
        excluded_template.key = "enemy_2124_dyjsfg".into();
        excluded_template.comp = Default::default();
        let ti = b.level.enemies.len();
        b.level.enemies.push(excluded_template);
        b.world.enemy[excluded as usize].as_mut().unwrap().template = ti as u16;
        let original = b.plans.iter().position(Option::is_some).unwrap();
        let steps = b.plans[original].as_ref().unwrap().steps.len();
        for u in [target, excluded] {
            b.world.mover[u as usize] = Some(crate::world::Mover {
                plan: original as u16,
                step: 0,
                wait_until: None,
                speed_per_tick: Fp::ONE,
                fragment_start: Fp::ZERO,
                wave_start: Fp::ZERO,
            });
        }
        b.world.pos[o as usize] = (Fp::from_int(2), Fp::ONE);
        b.comp_attach(o, 0, 0);
        let mover = b.world.mover[target as usize].unwrap();
        assert_ne!(mover.plan, original as u16);
        assert_eq!(
            b.plans[mover.plan as usize].as_ref().unwrap().steps.len(),
            steps + 1
        );
        assert_eq!(b.plans[original].as_ref().unwrap().steps.len(), steps);
        assert_eq!(
            b.world.mover[excluded as usize].unwrap().plan,
            original as u16
        );
        b.world.alive[o as usize] = false;
        b.comp_on_death(o);
        b.tick_buffs(target);
        assert_eq!(
            b.world.mover[target as usize].unwrap().step,
            1,
            "resume original checkpoint"
        );
    }
}
