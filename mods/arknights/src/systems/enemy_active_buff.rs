//! [STUB ActiveBuffAbility.StopAffect] Own only the UIDs returned by this
//! spell. Natural cast completion may precede the owner's Buff lifetime.
use crate::{battle::Battle, event::Sink, world::Uid};
impl<S: Sink> Battle<S> {
    pub(crate) fn run_enemy_active_buff_node(
        &mut self,
        cx: &crate::systems::nodes::Ctx,
        node: &crate::enemy_active_buff::Node,
    ) -> Result<bool, String> {
        use crate::enemy_active_buff::Node;
        match node {
            Node::TileRange{owner,radius,keys,operation,mode,empty_character}=>{
                let Some(owner)=self.node_role(cx,*owner)else{return Ok(false);};let pos=self.world.pos[owner as usize];let mut changed=false;
                for row in 0..self.level.height {for col in 0..self.level.width {let cell=crate::data::Cell{row,col};
                    if crate::route::distance(pos,crate::route::centre(cell))>*radius{continue;}
                    let tile=self.level.tile(cell).ok_or("tile range grid missing")?;
                    if !keys.is_empty()&&!keys.contains(&tile.key){continue;}
                    if *empty_character&&self.live_ops.iter().any(|&u|self.world.alive[u as usize]&&crate::world::World::cell_of(self.world.pos[u as usize])==cell){continue;}
                    let Some(current)=self.tile_plans[(row*self.level.width+col) as usize].as_ref().and_then(|p|p.dynamic.as_ref()).map(|d|d.mode)else{continue;};
                    let next=if operation=="FLIP_BOOL"{if current==0{1}else{0}}else{*mode};changed|=self.switch_tile_mode(cell,next)?;
                }}Ok(changed)
            }
            Node::Affecting { owner } => {
                let Some(owner) = self.node_role(cx, *owner) else {
                    return Ok(false);
                };
                let Some(e) = self.world.enemy[owner as usize] else {
                    return Ok(false);
                };
                let skills = &self.level.enemies[e.template as usize].skills;
                Ok(self.enemy_casting_held.casts.keys().any(|(u,i)|*u==owner&&*i<skills.len())
                    || self.enemy_casting_held.affecting.keys().any(|(u,path)|*u==owner&&skills.iter().any(|s|matches!(s,crate::enemy_skill::EnemySkillImpl::CastingBuff{plan}if plan.path==*path))))
            }
            Node::Energy { owner, name } => {
                let Some(owner) = self.node_role(cx, *owner) else {
                    return Ok(false);
                };
                if self.enemy_energy_refresh(owner,name)? {return Ok(true);}
                let Some(value) = self
                    .enemy_casting_bridge
                    .ability
                    .get(&(owner, name.clone(), name.to_ascii_lowercase()))
                    .copied()
                else {
                    return Err("energy ability blackboard value missing".into());
                };
                let ids = self.buffs.by_owner[owner as usize].clone();
                let mut changed = false;
                for id in ids {
                    if self.buffs.insts[id as usize].finished {
                        continue;
                    }
                    let spec = self.buffs.spec_of(id);
                    let slot = spec
                        .graph
                        .as_ref()
                        .and_then(|g| g.rt_keys.iter().position(|k| k.eq_ignore_ascii_case(name)));
                    if let Some(slot) = slot {
                        self.bb_set(id, slot as u8, value as f32);
                        changed = true;
                    }
                    if value <= 0. && self.buffs.spec_of(id).key == format!("{name}[mark]") {
                        self.remove_buff(id, "energy_depleted");
                        changed = true;
                    }
                }
                // The ordinary named ability board is the counter source;
                // its attached threshold marker is removed at zero energy.
                Ok(changed)
            }
            Node::Tiles { owner, name, mode } => {
                let Some(owner) = self.node_role(cx, *owner) else {
                    return Ok(false);
                };
                let e = self.world.enemy[owner as usize].ok_or("tile effect owner missing")?;
                let template = &self.level.enemies[e.template as usize];
                let p = crate::enemy_casting_buff::with_fields(
                    crate::prefab::get()
                        .enemy(&template.prefab)
                        .ok_or("tile effect prefab missing")?,
                    &template.prefab,
                )?;
                let ability = p
                    .comps
                    .iter()
                    .find(|c| {
                        c.kind == "ability"
                            && (c.path.rsplit('/').next() == Some(name.as_str())
                                || c.alias.as_deref() == Some(name))
                    })
                    .ok_or("tile effect named ability missing")?;
                let path = ability
                    .opts
                    .get("_selector")
                    .and_then(|v| v["$ref"].as_str())
                    .and_then(|s| s.rsplit_once('#'))
                    .map(|(p, _)| p)
                    .ok_or("tile effect selector missing")?;
                let selector = p
                    .at(path)
                    .find(|c| c.class == "TileSelector")
                    .ok_or("tile effect needs tile selector")?;
                // [STUB GlobalRange] The Doom selector explicitly covers
                // every eligible map tile; a circle consumer keeps its radius.
                let radius=if p.at(path).any(|c|c.class=="GlobalRange"){None}else{
                    let range=p.circle_ranges.get(path).ok_or("tile effect circle range missing")?;
                    Some(crate::fp::Fp::from_data(range.radius.ok_or("tile effect radius missing")?).mul(if range.scaleble{e.range_radius}else{crate::fp::Fp::ONE}))
                };
                let pos = self.world.pos[owner as usize];
                let mut cells = Vec::new();
                for row in 0..self.level.height {
                    for col in 0..self.level.width {
                        let cell = crate::data::Cell { row, col };
                        if radius.is_some_and(|r|crate::route::distance(pos,crate::route::centre(cell))>r) {
                            continue;
                        }
                        let tile = self.level.tile(cell).ok_or("tile effect grid missing")?;
                        if selector.opts["_tileOrTokenIdListPreferred"]
                            .as_array()
                            .is_some_and(|list| {
                                !list.is_empty()
                                    && !list.iter().any(|v| v.as_str() == Some(tile.key.as_str()))
                            })
                        {
                            continue;
                        }
                        let current = self.tile_plans[(row * self.level.width + col) as usize]
                            .as_ref()
                            .and_then(|p| p.dynamic.as_ref())
                            .map(|d| d.mode);
                        if current.is_some_and(|m| {
                            selector.opts["_options"]["checkTileMode"] != 1
                                || selector.opts["_options"]["modeIndex"].as_i64() == Some(m as i64)
                        }) {
                            cells.push(cell);
                        }
                    }
                }
                let max = if selector.opt_i64("_limitTargetNum") != 0 {
                    selector.opt_i64("_maxNum").max(0) as usize
                } else {
                    cells.len()
                };
                for _ in 0..max.min(cells.len()) {
                    let index = if selector.opt_i64("_alwaysRandomInTheEnd") != 0 {
                        self.roll_index(cells.len())
                    } else {
                        0
                    };
                    let cell = cells.remove(index);
                    self.switch_tile_mode(cell, *mode)?;
                }
                // [STUB SwitchDynamicBuffTileModeUseAbilitySelector] "并扣除30目标生命":
                // an empty/already-converted valid tile pool does not cancel
                // the following owner actions. Missing dependencies above fail.
                Ok(true)
            }
            Node::SummonRows {
                owner,
                branch,
                rows,
                default_rows,
                row,
                cap,
                unharmful,
                managed,
                count_as_killed,
                enemy,
                buff,
            } => {
                let Some(owner) = self.node_role(cx, *owner) else {
                    return Ok(false);
                };
                let read=|operand,default| -> Result<i32,String> {
                    let value=match operand {crate::nodes::BbRef::Lit(v)=>v,other=>cx.buff.and_then(|b|self.bb_get(b,other))};
                    match value {Some(v) if !v.is_finite()=>Err("row summon nonfinite Int32 blackboard operand".into()),Some(v)=>Ok(v as i32),None=>Ok(default)}
                };
                let (row,rows,cap)=(read(*row,0)?,read(*rows,*default_rows)?,read(*cap,0)?);
                let text=|key:&str,default:&str|cx.buff.and_then(|b|self.rt_strings.get(&b)).and_then(|b|b.get(key)).cloned().unwrap_or_else(||default.to_string());
                let branch=text("branch_id",branch);
                if branch.is_empty(){return Ok(false);}
                let enemy=text("enemy_key",enemy.as_deref().unwrap_or(""));
                let spec=crate::enemy_empty_animated::BranchSummon{branch,index:crate::nodes::BbRef::Lit(None),all:false,
                    unharmful:*unharmful,managed:*managed,count_as_killed:*count_as_killed,set_host:false,
                    enemy:(!enemy.is_empty()).then_some(enemy),buff:None};
                self.enemy_active_buff_summon_rows(
                    owner, &spec, row, rows, cap, cx.buff, buff.as_deref(),
                )
            }
        }
    }
    pub(crate) fn enemy_blink_distance(
        &mut self,
        owner: Uid,
        mut distance: crate::fp::Fp,
    ) -> Result<bool, String> {
        use crate::{fp::Fp, route::Step};
        if distance < Fp::ZERO {
            return Ok(false);
        }
        let mv = self.world.mover[owner as usize].ok_or("blink route cursor missing")?;
        let steps = self
            .plans
            .get(mv.plan as usize)
            .and_then(Option::as_ref)
            .ok_or("blink route missing")?
            .steps
            .clone();
        let mut pos = self.world.pos[owner as usize];
        let mut cursor = mv.step;
        // [STUB Enemy.Blink] dist is measured along the ordinary route.
        // No enemy ID or observed position determines the landing point.
        for (i, step) in steps.iter().enumerate().skip(mv.step as usize) {
            let target = match step {
                Step::MoveTo { x, y, .. } | Step::AppearAt { x, y } => (*x, *y),
                _ => continue,
            };
            let length = crate::route::distance(pos, target);
            cursor = i as u16;
            if length > distance && length > Fp::ZERO {
                let ratio = distance.div(length);
                pos = (
                    pos.0 + (target.0 - pos.0).mul(ratio),
                    pos.1 + (target.1 - pos.1).mul(ratio),
                );
                break;
            }
            pos = target;
            distance -= length;
            cursor = i as u16 + 1;
            if distance <= Fp::ZERO {
                break;
            }
        }
        self.enemy_casting_held
            .blink_pending
            .push((owner, pos, cursor));
        if self.enemy_casting_held.blink_defer == 0 {
            self.enemy_blink_commit();
        }
        Ok(true)
    }
    pub(crate) fn enemy_blink_commit(&mut self) {
        for (owner, pos, cursor) in std::mem::take(&mut self.enemy_casting_held.blink_pending) {
            self.release_block(owner);
            self.cancel_literal_shift(owner);
            if let Some(m) = self.world.mover[owner as usize].as_mut() {
                m.step = cursor;
                m.wait_until = None;
            }
            self.cleanup_place(owner, pos);
        }
    }
    pub(crate) fn enemy_active_buff_stop(&mut self, owner: Uid, path: Option<&str>) {
        self.enemy_active_buff_finish(owner, path, false);
    }
    fn enemy_active_buff_finish(&mut self, owner: Uid, path: Option<&str>, normal: bool) {
        let keys = self
            .enemy_casting_held
            .affecting
            .keys()
            .filter(|(u, p)| {
                *u == owner
                    && path.is_none_or(|want| p == want || p.starts_with(&format!("{want}/")))
            })
            .cloned()
            .collect::<Vec<_>>();
        for key in keys {
            if let Some(effect) = self.enemy_casting_held.affecting.remove(&key) {
                if normal && effect.early_finish {
                    for ((uid, _), cast) in &mut self.enemy_casting_held.casts {
                        if *uid == owner
                            && cast.plan.path == key.1
                            && cast.plan.active_buff.as_ref().is_some_and(|p| p.wait)
                        {
                            cast.end_at = self.play_time;
                        }
                    }
                }
                for id in effect.ids {
                    self.remove_buff(id, "active_buff_stop_affect");
                }
                if self.world.alive[owner as usize] {
                    for (index, only_stop, buffs) in effect.after {
                        if normal || only_stop {
                            self.casting_buffs(owner, owner, &key.1, usize::MAX - index, &buffs);
                        }
                    }
                }
                self.enemy_energy_finished(owner,&key.1);
            }
        }
    }
    pub(crate) fn enemy_active_buff_tick(&mut self, owner: Uid) {
        let paths = self
            .enemy_casting_held
            .affecting
            .iter()
            .filter(|((u, _), e)| {
                *u == owner
                    && (self.play_time >= e.end
                        || !self.world.alive[owner as usize]
                        || e.early_finish
                            && e.ids
                                .iter()
                                .all(|id| self.buffs.insts[*id as usize].finished))
            })
            .map(|((_, p), _)| p.clone())
            .collect::<Vec<_>>();
        for path in paths {
            self.enemy_active_buff_finish(owner, Some(&path), true);
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::{Attr, AttrSet, N_ATTR},
        event::{Event, Kind, Side},
        fp::Fp,
        route::{RoutePlan, Step},
        world::{EnemyComp, Mover},
    };
    #[derive(Default)]
    struct Events(Vec<Event>);
    impl Sink for Events {
        const ENABLED: bool = true;
        fn emit(&mut self, event: &Event, _: &[String]) {
            self.0.push(event.clone());
        }
    }
    fn field(prefab: &str, key: &str, blackboard: serde_json::Value) -> (Battle<Events>, Uid) {
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            Events::default(),
            false,
        )
        .unwrap();
        b.deploy_queue.clear();
        b.dt = Fp::from_data(0.1);
        let row = serde_json::json!({"prefabKey":key,"cooldown":15.,"initCooldown":0.,"spCost":0,"blackboard":blackboard});
        let t = &mut b.level.enemies[0];
        t.prefab = prefab.into();
        t.skills_raw = vec![row];
        t.comp = Default::default();
        let object = crate::enemy_skill_objects::catalog().enemies[prefab]
            .iter()
            .find(|o| o.skill_key.eq_ignore_ascii_case(key))
            .unwrap();
        let mut plan =
            crate::enemy_casting_buff::compile_skill(t, &t.skills_raw[0], object).unwrap();
        plan.mode = None;
        t.skills = vec![crate::enemy_skill::EnemySkillImpl::CastingBuff {
            plan: std::sync::Arc::new(plan),
        }];
        let mut raw = [Fp::ZERO; N_ATTR];
        raw[Attr::MaxHp.idx()] = Fp::from_int(1000);
        raw[Attr::Atk.idx()] = Fp::from_int(100);
        raw[Attr::MoveSpeed.idx()] = Fp::ONE;
        let owner = b
            .world
            .spawn(Side::Enemy, 1, (Fp::ONE, Fp::ONE), AttrSet::new(raw));
        b.buffs.ensure_owner(owner);
        b.world.enemy[owner as usize] = Some(EnemyComp {
            template: 0,
            block_cost: 1,
            apply_way: 1,
            range_radius: Fp::ONE,
            life_point_reduce: 1,
            flying: false,
            unblockable: false,
            unharmful: false,
            always_count_as_killed: false,
        });
        b.live_enemies.push(owner);
        b.sched.wave_live+=1;
        b.world.enemy_skill_cd[owner as usize] = vec![(Fp::ZERO, 0)];
        b.plans[0] = Some(RoutePlan {
            steps: vec![Step::MoveTo {
                x: Fp::from_int(5),
                y: Fp::ONE,
                remain_after: Fp::ZERO,
                fallback: false,
            }],
            ..Default::default()
        });
        b.world.mover[owner as usize] = Some(Mover {
            plan: 0,
            step: 0,
            wait_until: None,
            speed_per_tick: Fp::ONE,
            fragment_start: Fp::ZERO,
            wave_start: Fp::ZERO,
        });
        (b, owner)
    }
    fn starts(b: &Battle<Events>) -> usize {
        b.sink
            .0
            .iter()
            .filter(|e| e.kind == Kind::SkillStart)
            .count()
    }
    fn plan(b: &mut Battle<Events>) -> &mut crate::enemy_casting_buff::Plan {
        let crate::enemy_skill::EnemySkillImpl::CastingBuff { plan } =
            &mut b.level.enemies[0].skills[0]
        else {
            panic!()
        };
        std::sync::Arc::make_mut(plan)
    }
    #[test]
    // TEXT enemy_1502_crowns Blink.dist "被阻挡时可以快速移动至其身后": 1.5 tiles, one start, cooldown and silence/disabled negative cases.
    fn blink_uses_actual_route_distance_and_one_start_with_ready_and_silence_gates() {
        let (mut b, owner) = field(
            "enemy_1502_crowns",
            "blink",
            serde_json::json!([{"key":"dist","value":1.5}]),
        );
        let epoch = b.node_refusal_epoch;
        b.enemy_casting_tick(owner);
        assert_eq!(starts(&b), 0, "unblocked must not blink");
        let blocker = b.world.spawn(
            Side::Ally,
            2,
            (Fp::from_int(2), Fp::ONE),
            AttrSet::new([Fp::ZERO; N_ATTR]),
        );
        b.buffs.ensure_owner(blocker);
        b.world.blocked_by[owner as usize] = Some(blocker);
        b.world.abnormal[owner as usize] |= crate::buff::ABN_SILENCED;
        b.enemy_casting_tick(owner);
        assert_eq!(starts(&b), 0);
        b.world.abnormal[owner as usize] &= !crate::buff::ABN_SILENCED;
        plan(&mut b).enabled = false;
        b.enemy_casting_tick(owner);
        assert_eq!(starts(&b), 0);
        plan(&mut b).enabled = true;
        b.enemy_casting_tick(owner);
        assert_eq!(starts(&b), 1);
        b.enemy_casting_tick(owner);
        assert_eq!(starts(&b), 1);
        assert_eq!(b.world.pos[owner as usize], (Fp::from_data(2.5), Fp::ONE));
        assert!(b.world.blocked_by[owner as usize].is_none());
        assert!(b.enemy_casting_held.casts.is_empty());
        assert!(
            !b.enemy_casting_held.affecting.is_empty(),
            "one-second Buff outlives instant cast"
        );
        b.world.blocked_by[owner as usize] = Some(blocker);
        b.enemy_casting_tick(owner);
        assert_eq!(starts(&b), 1, "15-second cooldown");
        let id = b.enemy_casting_held.affecting.values().next().unwrap().ids[0];
        assert!(!b.buffs.insts[id as usize].finished);
        b.play_time += Fp::ONE;
        b.enemy_active_buff_tick(owner);
        assert!(b.buffs.insts[id as usize].finished);
        assert_eq!(starts(&b), 1);
        assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
    }
    #[test]
    // TEXT enemy_2026_syudg Charge.duration "需要装填弹药": authored two-second cast owns its Buff; an interrupt removes exactly that cast's UIDs.
    fn charge_waits_for_two_seconds_and_interruption_clears_only_its_buffs() {
        let (mut b, owner) = field("enemy_2026_syudg", "Charge", serde_json::json!([]));
        let epoch = b.node_refusal_epoch;
        assert_eq!(plan(&mut b).duration, Fp::from_int(2));
        b.enemy_casting_tick(owner);
        b.enemy_casting_tick(owner);
        assert_eq!(starts(&b), 1);
        let id = b.enemy_casting_held.affecting.values().next().unwrap().ids[0];
        b.play_time += Fp::ONE;
        b.enemy_casting_tick(owner);
        assert!(!b.buffs.insts[id as usize].finished);
        assert!(!b.enemy_casting_held.casts.is_empty());
        let mut other = crate::buff::BuffSpec::simple(
            "unrelated",
            crate::buff::SourceKind::EnemyTalent,
            None,
            vec![],
        );
        other.native_ability_events_empty = true;
        let other = b.buffs.register(other);
        let other = b.add_buff(other, owner, Some(owner)).unwrap();
        b.enemy_casting_interrupt(owner, None);
        assert!(b.buffs.insts[id as usize].finished);
        assert!(!b.buffs.insts[other as usize].finished);
        assert!(b.enemy_casting_held.casts.is_empty());
        assert!(b.enemy_casting_held.affecting.is_empty());
        assert_eq!(starts(&b), 1);
        assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
    }
    #[test]
    // TEXT enemy_2118_dylbhm Reborning.duration "第二形态": creator duration overrides the asset's 15-second default; natural expiry clears control/invulnerability Buffs.
    fn reborn_uses_twenty_second_creator_lifetime_and_natural_finish() {
        let (mut b, owner) = field(
            "enemy_2118_dylbhm",
            "Reborning",
            serde_json::json!([{"key":"duration","value":20.}]),
        );
        let epoch = b.node_refusal_epoch;
        assert_eq!(plan(&mut b).duration, Fp::from_int(20));
        assert!(!plan(&mut b).auto);
        b.enemy_casting_tick(owner);
        assert_eq!(starts(&b), 0, "NeverTrigger cannot start itself");
        assert!(b.casting_start(owner, 0, None));
        b.enemy_casting_tick(owner);
        let ids = b
            .enemy_casting_held
            .affecting
            .values()
            .next()
            .unwrap()
            .ids
            .clone();
        b.play_time += Fp::from_int(19);
        b.enemy_casting_tick(owner);
        assert!(ids.iter().all(|id| !b.buffs.insts[*id as usize].finished));
        b.play_time += Fp::ONE;
        b.enemy_casting_tick(owner);
        assert!(ids.iter().all(|id| b.buffs.insts[*id as usize].finished));
        assert!(b.enemy_casting_held.casts.is_empty());
        assert!(b.enemy_casting_held.affecting.is_empty());
        assert_eq!(starts(&b), 1);
        assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
    }
    #[test]
    // TEXT enemy_2016_csphtm Blink.dist "被阻挡时可以快速移动至其身后并在原地留下一个<不祥幻影>": route movement and phantom birth retain their distinct positions.
    fn blink_leaves_one_phantom_at_the_departure_position() {
        let (mut b, owner) = field(
            "enemy_2016_csphtm",
            "blink",
            serde_json::json!([{"key":"dist","value":1.5}]),
        );
        let epoch = b.node_refusal_epoch;
        b.level.summon_index.push(("enemy_2017_csphts".into(), 0));
        let departure = b.world.pos[owner as usize];
        assert!(b.casting_start(owner, 0, None));
        b.enemy_casting_tick(owner);
        assert_eq!(b.world.pos[owner as usize], (Fp::from_data(2.5), Fp::ONE));
        assert_eq!(b.pending_summons.len(), 1);
        assert_eq!(b.pending_summons[0].pos, departure);
        assert_eq!(starts(&b), 1);
        assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
    }
    #[test]
    // TEXT enemy_2018_csdoll Shield.hp_ratio "周期性释放屏障保护自身，屏障期间停止攻击": all three 5%-MAX_HP layers absorb real damage and the last one ends the shield mode.
    fn shield_capacity_layers_absorb_damage_and_deplete_in_order() {
        let (mut b, owner) = field(
            "enemy_2018_csdoll",
            "shield",
            serde_json::json!([
            {"key":"hp_ratio","value":0.05},{"key":"interval","value":20.},{"key":"branch_id","value":0.,"valueStr":"csdoll_rush"}]),
        );
        let epoch = b.node_refusal_epoch;
        assert!(b.casting_start(owner, 0, None));
        b.enemy_casting_tick(owner);
        let ids = b
            .enemy_casting_held
            .affecting
            .values()
            .next()
            .unwrap()
            .ids
            .clone();
        assert_eq!(ids.len(), 4);
        let hp = b.world.hp[owner as usize];
        for amount in [40, 60] {
            b.deal_damage(
                owner,
                owner,
                Fp::from_int(amount),
                crate::data::DamageType::True,
                Fp::ZERO,
                Fp::ZERO,
            );
            assert_eq!(b.world.hp[owner as usize], hp);
        }
        b.deal_damage(
            owner,
            owner,
            Fp::from_int(100),
            crate::data::DamageType::True,
            Fp::ZERO,
            Fp::ZERO,
        );
        assert_eq!(b.world.hp[owner as usize], hp - Fp::from_int(50));
        assert!(ids.iter().all(|id| b.buffs.insts[*id as usize].finished));
        b.enemy_active_buff_tick(owner);
        assert!(b.enemy_casting_held.affecting.is_empty());
        assert_eq!(starts(&b), 1);
        assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
    }
    #[test]
    // TEXT over_energy duration.attack_speed.def.magic_resistance "【过载】较长一段时间内攻击速度、防御力和法术抗性大幅提升": owner stats persist for twenty seconds, then revert and consume its energy.
    fn overload_keeps_owner_stats_until_twenty_seconds_then_clears_energy() {
        let (mut b, owner) = field(
            "enemy_1502_crowns",
            "blink",
            serde_json::json!([{"key":"dist","value":1.5}]),
        );
        let epoch = b.node_refusal_epoch;
        let t = &mut b.level.enemies[0];
        t.prefab = "enemy_1357_erob".into();
        t.skills_raw.clear();
        t.talent_bb = vec![
            ("over_energy.duration".into(), 20., None),
            ("over_energy.attack_speed".into(), 120., None),
            ("over_energy.def".into(), 2., None),
            ("over_energy.magic_resistance".into(), 30., None),
        ];
        let p =
            crate::enemy_casting_buff::compile_component(t, "enemy_1357_erob/Talents/over_energy")
                .unwrap();
        t.skills = vec![crate::enemy_skill::EnemySkillImpl::CastingBuff {
            plan: std::sync::Arc::new(p),
        }];
        let u = owner as usize;
        b.world.attrs[u].raw[Attr::Def.idx()] = Fp::from_int(100);
        b.world.attrs[u].raw[Attr::AttackSpeed.idx()] = Fp::from_int(100);
        b.world.attrs[u].raw[Attr::MagicResistance.idx()] = Fp::from_int(10);
        b.world.attrs[u].recompute(b.buffs.owner_mods(owner));
        let mut marker = crate::buff::BuffSpec::simple(
            "blacksteel_energy[mark]",
            crate::buff::SourceKind::EnemyTalent,
            None,
            vec![],
        );
        marker.native_ability_events_empty = true;
        let marker = b.buffs.register(marker);
        let marker = b.add_buff(marker, owner, Some(owner)).unwrap();
        b.enemy_casting_bridge.ability.insert(
            (
                owner,
                "blacksteel_energy".into(),
                "blacksteel_energy".into(),
            ),
            20.,
        );
        assert!(b.casting_start(owner, 0, None));
        b.enemy_casting_tick(owner);
        for (attr, value) in [
            (Attr::Def, 200),
            (Attr::AttackSpeed, 220),
            (Attr::MagicResistance, 40),
        ] {
            assert_eq!(b.world.attrs[u].get(attr), Fp::from_int(value));
        }
        b.play_time += Fp::from_int(19);
        b.enemy_active_buff_tick(owner);
        assert!(!b.buffs.insts[marker as usize].finished);
        assert_eq!(b.world.attrs[u].get(Attr::Def), Fp::from_int(200));
        b.play_time += Fp::ONE;
        b.enemy_active_buff_tick(owner);
        assert!(b.buffs.insts[marker as usize].finished);
        assert_eq!(
            b.enemy_casting_bridge.ability[&(
                owner,
                "blacksteel_energy".into(),
                "blacksteel_energy".into()
            )],
            0.
        );
        for (attr, value) in [
            (Attr::Def, 100),
            (Attr::AttackSpeed, 100),
            (Attr::MagicResistance, 10),
        ] {
            assert_eq!(b.world.attrs[u].get(attr), Fp::from_int(value));
        }
        assert_eq!(starts(&b), 1);
        assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
    }
    #[test]
    // TEXT enemy_2145_cadejo Boom.value "【湮灭】战斗经过较长时间后，离场并扣除30点目标生命": one real start, one -30 life change and actual enemy departure.
    fn annihilation_removes_thirty_life_and_the_caster_once() {
        let (mut b, owner) = field(
            "enemy_2145_cadejo",
            "Boom",
            serde_json::json!([{"key":"value","value":-30.}]),
        );
        let epoch = b.node_refusal_epoch;
        b.life = 100;
        let mut passive = crate::buff::BuffSpec::simple(
            "enemy_cadejo_passive",
            crate::buff::SourceKind::EnemyTalent,
            None,
            vec![],
        );
        passive.native_ability_events_empty = true;
        passive.graph = Some(std::sync::Arc::new(crate::nodes::Graph {
            rt: vec![crate::nodes::RtInit {
                init: Some(0.),
                own: true,
            }],
            rt_keys: vec!["suiside".into()],
            ..Default::default()
        }));
        let passive = b.buffs.register(passive);
        b.add_buff(passive, owner, Some(owner));
        assert!(b.casting_start(owner, 0, None));
        b.enemy_casting_tick(owner);
        assert_eq!(b.life, 70);
        assert!(!b.world.alive[owner as usize]);
        assert!(b.enemy_casting_held.affecting.is_empty());
        assert_eq!(starts(&b), 1);
        b.enemy_casting_tick(owner);
        assert_eq!(b.life, 70);
        assert_eq!(starts(&b), 1);
        assert_eq!(b.node_refusal_epoch, epoch, "{:?}", b.refused);
    }
    #[test]
    // TEXT enemy_1419_mmcike Blink.max_hp_ratio.dist "生命值降至一半时，能够穿过一次阻挡其的单位": the actual half-health threshold gates the 1.5-tile move.
    fn half_health_blink_requires_the_literal_health_threshold(){
        let (mut b,owner)=field("enemy_1419_mmcike","Blink",serde_json::json!([
            {"key":"max_hp_ratio","value":0.5},{"key":"dist","value":1.5}]));
        let epoch=b.node_refusal_epoch;
        b.enemy_casting_tick(owner);assert_eq!(starts(&b),0);
        b.world.hp[owner as usize]=Fp::from_int(501);b.enemy_casting_tick(owner);assert_eq!(starts(&b),0);
        b.world.hp[owner as usize]=Fp::from_int(500);b.enemy_casting_tick(owner);assert_eq!(starts(&b),1);
        b.enemy_casting_tick(owner);assert_eq!(b.world.pos[owner as usize],(Fp::from_data(2.5),Fp::ONE));assert_eq!(starts(&b),1);
        assert_eq!(b.node_refusal_epoch,epoch,"{:?}",b.refused);
    }
    #[test]
    // TEXT enemy_2118_dylbhm Reborn.duration "第二形态": real HP-zero fake death invokes the bound 20-second handle and uses the actual talent BB, whose absent hp_ratio keeps the native full-HP default.
    fn real_reborn_talent_starts_its_skill_handle_and_restores_authored_health(){
        let (mut b,owner)=field("enemy_2118_dylbhm","Reborning",serde_json::json!([{"key":"duration","value":20.}]));
        // The unrelated base enemy fixture does not supply this talent board.
        let source=crate::data::Level::load(crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::level_snap("Obt/Roguelike/RO5/level_rogue5_b-4","rogue_5")).unwrap();
        let board=source.enemies.into_iter().find(|t|t.key=="enemy_2118_dylbhm").unwrap().talent_bb;
        let t=&mut b.level.enemies[0];t.talent_bb=board;t.comp=crate::component::compile(t,&|_|false);
        t.comp.abilities.retain(|a|matches!(a.kind,crate::component::CKind::Reborn{..})||a.path=="enemy_2118_dylbhm/Skills/Reborning");
        t.comp.mode_slot.clear();
        b.register_comp_specs();b.comp_on_spawn(owner);
        let epoch=b.node_refusal_epoch;b.world.hp[owner as usize]=Fp::ZERO;
        assert!(b.comp_try_fake_death(owner,Some(owner)),"{:?}",b.level.enemies[0].comp.refused);assert!(b.reborning(owner));assert_eq!(starts(&b),1);
        b.comp_reborn_tick(owner);assert!(!b.enemy_casting_held.affecting.is_empty());
        b.play_time+=Fp::from_int(20);b.dt=Fp::from_int(20);b.comp_reborn_tick(owner);
        b.dt=Fp::from_data(0.1);b.play_time+=b.dt;b.comp_reborn_tick(owner);
        assert!(!b.reborning(owner));assert_eq!(b.world.hp[owner as usize],Fp::from_int(1000));
        assert!(b.enemy_casting_held.affecting.is_empty());assert_eq!(starts(&b),1);
        assert_eq!(b.node_refusal_epoch,epoch,"{:?}",b.refused);
    }
    #[test]
    // TEXT enemy_2118_dylbhm Reborn.switch_tile "改变晦明属性": only matching tiles inside the authored range flip their real dynamic mode.
    fn reborn_tile_flip_obeys_tile_keys_and_radius(){
        let (mut b,owner)=field("enemy_1502_crowns","blink",serde_json::json!([{"key":"dist","value":1.5}]));
        for (col,key) in [(0,"unrelated"),(2,"tile_yinyang_road"),(4,"tile_yinyang_road")] {
            let i=(b.level.width+col)as usize;b.level.tiles[i].key=key.into();
            b.tile_plans[i]=Some(crate::tiles::TilePlan{dynamic:Some(crate::tiles_dynamic::DynamicPlan{mode:0,initial_mode:0,fixed:false,apply_enemy_on_switch:false,modes:vec![crate::tiles::TilePlan::default();2]}),..Default::default()});
        }
        let node=crate::enemy_active_buff::Node::TileRange{owner:crate::nodes::Role::Source,radius:Fp::from_data(1.5),keys:vec!["tile_yinyang_road".into()],operation:"FLIP_BOOL".into(),mode:0,empty_character:false};
        let cx=crate::systems::nodes::Ctx{source:Some(owner),..Default::default()};
        assert!(b.run_enemy_active_buff_node(&cx,&node).unwrap());
        let mode=|b:&Battle<Events>,col|b.tile_plans[(b.level.width+col)as usize].as_ref().unwrap().dynamic.as_ref().unwrap().mode;
        assert_eq!(mode(&b,0),0);assert_eq!(mode(&b,2),1);assert_eq!(mode(&b,4),0);
        b.run_enemy_active_buff_node(&cx,&node).unwrap();assert_eq!(mode(&b,2),0);
    }
    #[test]
    // TEXT RebornTalent Entity.OnTick "重生阶段，期间持续对周围造成真实伤害": periodic owner Buffs keep ticking once per real frame during fake death.
    fn periodic_owner_buffs_advance_during_real_rebirth(){
        let (mut b,owner)=field("enemy_2118_dylbhm","Reborning",serde_json::json!([{"key":"duration","value":20.}]));
        let t=&mut b.level.enemies[0];t.comp=crate::component::compile(t,&|_|false);
        t.comp.abilities.retain(|a|matches!(a.kind,crate::component::CKind::Reborn{..})||a.path=="enemy_2118_dylbhm/Skills/Reborning");t.comp.mode_slot.clear();
        b.register_comp_specs();b.comp_on_spawn(owner);b.world.hp[owner as usize]=Fp::ZERO;assert!(b.comp_try_fake_death(owner,None));
        let mut spec=crate::buff::BuffSpec::simple("text_rebirth_tick",crate::buff::SourceKind::EnemyTalent,None,vec![]);spec.native_ability_events_empty=true;spec.trigger_count=Ok(100);
        spec.graph=Some(std::sync::Arc::new(crate::nodes::Graph{events:vec![(crate::nodes::Ev::BuffTrigger,vec![crate::nodes::Op::BbAdd{key:crate::nodes::BbRef::Rt(0),add:None,addition:1,max:None,out:0,float:false}])],trigger:Some((Fp::from_data(0.8),Fp::from_data(0.8))),trigger_count:Some(100),rt:vec![crate::nodes::RtInit{init:Some(0.),own:true}],rt_keys:vec!["tick_count".into()],..Default::default()}));
        let spec=b.buffs.register(spec);let buff=b.add_buff(spec,owner,Some(owner)).unwrap();
        b.entity_tick_hooks_ready=true;b.frame+=1;b.dt=Fp::from_data(0.8);b.play_time+=b.dt;b.comp_reborn_tick(owner);
        assert_eq!(b.rt_bb[&buff][0],Some(1.));b.comp_reborn_tick(owner);assert_eq!(b.rt_bb[&buff][0],Some(1.));
        b.frame+=1;b.play_time+=b.dt;b.comp_reborn_tick(owner);assert_eq!(b.rt_bb[&buff][0],Some(2.));assert!(b.reborning(owner));
    }
}
