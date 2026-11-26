//! [STUB Buff.OnAppliedModifier] Real settled deltas, scoped to each callback.
use crate::{battle::Battle, event::Sink, fp::Fp, enemy_damage_event_hosts::{Plan, ModifierTarget}};
use super::nodes::{Ctx, ModInfo};

impl<S: Sink> Battle<S> {
    pub(crate) fn sp_applied_event(&mut self, src: Option<u32>, dst: u32, value: Fp, delta: Fp) {
        let info=ModInfo {damage:false,heal:false,dtype:crate::data::DamageType::True,
            attack_type:None,value,cancelled:false,shared:0,ignore_for_sp:false};
        self.applied_modifier_delta(src,dst,info,ModifierTarget::Sp,delta);
    }
    pub(crate) fn applied_modifier_delta(&mut self, src: Option<u32>, dst: u32, info: ModInfo, target: ModifierTarget, delta: Fp) {
        let key=if info.damage {None}else{self.enemy_damage_events.active_key.take()};
        let outer=self.enemy_damage_events.delta.replace((dst,target,delta));
        self.modifier_event(crate::nodes::Ev::AppliedModifier,src,dst,info);
        self.enemy_damage_events.delta=outer;
        if !info.damage {self.enemy_damage_events.active_key=key;}
    }

    /// [STUB RecordDamageModifier] Damage contribution belongs to the actual
    /// source and Buff instance. It survives successive hits, ends with Buff.
    pub fn recorded_damage(&self, buff: u32, source: u32) -> Fp {
        self.enemy_damage_events.records.get(&(buff,source)).copied().unwrap_or(Fp::ZERO)
    }

    pub(crate) fn run_damage_event_host(&mut self, cx: &Ctx, plan: &Plan) -> bool {
        match plan {
            Plan::MarkHp {at,out} => {
                let Some(u)=self.node_role(cx,*at) else {return false};
                let Some(b)=cx.buff else {return false};
                let max=self.world.stats[u as usize].max_hp;
                if max<=Fp::ZERO {return false;}
                self.bb_set(b,*out,self.world.hp[u as usize].div(max).to_f64() as f32);
                true
            }
            Plan::RealDelta {target,cmp} => {
                let Some((owner,kind,delta))=self.enemy_damage_events.delta else {
                    self.refuse(crate::backend::Mech::Component,"settled modifier delta Host missing".into());return false;
                };
                cx.modifier.is_some_and(|(_,dst)|dst==owner) && kind==*target && cmp.test_source(delta,Fp::ZERO,true)
            }
            Plan::ApplyWay {mask} => {
                let Some(source)=cx.buff.map(|b|self.buffs.insts[b as usize].owner).or(cx.source) else {return false};
                // [STUB FilterAbilityApplyWay] Ordinary source mode supplies
                // the apply-way. Assumption: a Character's normal mode uses
                // its authored melee flag; unrepresented sources refuse.
                let way=if let Some(enemy)=self.world.enemy[source as usize] {enemy.apply_way}
                else if let Some(op)=&self.world.op[source as usize] {if self.ops[op.template as usize].melee {1}else{2}}
                else {self.refuse(crate::backend::Mech::Component,"AttackInfo apply-way source Host missing".into());return false;};
                way & mask != 0
            }
            Plan::ZeroScale => {self.calc_scale=Fp::ZERO;true}
            Plan::ContainsKey(key) => cx.modifier.is_some() && self.enemy_damage_events.active_key.as_ref()==Some(key),
            Plan::RecordDamage {filter_cancelled} => {
                let Some(info)=cx.modk else {return false};
                if !info.damage || (*filter_cancelled && info.cancelled) {return false;}
                let (Some(buff),Some((Some(source),dst)))=(cx.buff,cx.modifier) else {return false};
                let Some((owner,ModifierTarget::Hp,delta))=self.enemy_damage_events.delta else {return false};
                if owner!=dst || delta>=Fp::ZERO {return false;}
                *self.enemy_damage_events.records.entry((buff,source)).or_default() += -delta;
                true
            }
        }
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{attributes::{Attr,AttrSet,N_ATTR}, event::{NullSink,Side}, nodes::{Cmp,Op,Role}, buff::{BuffSpec,SourceKind}};
    fn field()->(Battle<NullSink>,u32,u32) {
        let data=crate::c10e_tests::data().expect("game tables");
        let snap=crate::snapshot::Snapshot::from_json(include_str!("../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json")).unwrap();
        let mut b=Battle::new(data,&snap,NullSink,false).unwrap();
        let mut raw=[Fp::ZERO;N_ATTR];raw[Attr::MaxHp.idx()]=Fp::from_int(1000);
        let a=b.world.spawn(Side::Ally,1,(Fp::ZERO,Fp::ZERO),AttrSet::new(raw));
        let t=b.world.spawn(Side::Enemy,1,(Fp::ONE,Fp::ZERO),AttrSet::new(raw));
        b.world.unit_meta[a as usize].id="damage_source".into();
        b.world.unit_meta[t as usize].id="damage_target".into();
        b.buffs.ensure_owner(a);b.buffs.ensure_owner(t);(b,a,t)
    }
    #[test]
    // TEXT FilterModifierByRealDelta SP "有效增加弹药": compare actual capped delta and modifier target; nested callbacks restore outer delta.
    fn settled_delta_distinguishes_sp_hp_sign_and_missing_producer() {
        let (mut b,a,t)=field();
        let info=ModInfo {damage:false,heal:false,dtype:crate::data::DamageType::True,attack_type:None,value:Fp::from_int(9),cancelled:false,shared:0,ignore_for_sp:false};
        let cx=Ctx {modifier:Some((Some(a),t)),modk:Some(info),..Default::default()};
        let plan=Plan::RealDelta {target:ModifierTarget::Sp,cmp:Cmp::Gt};
        for (kind,delta,expected) in [(ModifierTarget::Sp,Fp::ZERO,false),(ModifierTarget::Hp,Fp::ONE,false),(ModifierTarget::Sp,Fp::ONE,true),(ModifierTarget::Sp,-Fp::ONE,false)] {
            b.enemy_damage_events.delta=Some((t,kind,delta));assert_eq!(b.run_damage_event_host(&cx,&plan),expected);
        }
        b.enemy_damage_events.delta=Some((a,ModifierTarget::Sp,Fp::ONE));
        b.applied_modifier_delta(Some(a),t,info,ModifierTarget::Hp,-Fp::ONE);
        assert_eq!(b.enemy_damage_events.delta,Some((a,ModifierTarget::Sp,Fp::ONE)));
        b.enemy_damage_events.delta=None;
        assert!(!b.run_damage_event_host(&cx,&plan));assert!(!b.refused.is_empty());
    }
    #[test]
    // TEXT ON_TARGET_KILLED MAIN_TARGET "击杀干员": the dead Character's profession is available to the killer's real passive callback.
    fn kill_event_binds_real_character_profession() {
        let (mut b,killer,target)=field();
        b.ops[0].profession="MEDIC".into();
        b.world.op[target as usize]=Some(crate::world::OperatorComp {template:0,tile:crate::data::Cell{row:0,col:0},melee:false,deploy_seq:1,range_bits:Default::default(),range_dir:crate::snapshot::Direction::Right,range_extend:0,skill:None,fly_first:false,selector:crate::world::Selector::Advanced,deployed_at:Fp::ZERO,cond:vec![],skill_buffs:vec![]});
        let pb=crate::prefab::PrefabBuff {key:"kill_log".into(),template:"enemy_dyspll_kill_char_log".into(),life_type:2,override_on_event_priority:Some(false),on_event_priority:Some(serde_json::json!(0)),..Default::default()};
        let cb=crate::enemy_passive_blackboard::bind_buff(&pb,&|_|None,true,true).unwrap().unwrap();
        let spec=crate::systems::components::spec_of(&cb,SourceKind::EnemyTalent,&mut b.programs);
        let sid=b.buffs.register(spec);b.add_buff(sid,killer,Some(killer)).unwrap();
        b.world.alive[target as usize]=false;
        b.target_killed_event(killer,target);
        assert_eq!(b.extra_battle_info.values().sum::<i64>(),1);
        b.ops[0].profession="TOKEN".into();b.target_killed_event(killer,target);
        assert_eq!(b.extra_battle_info.values().sum::<i64>(),1);
        assert!(b.refused.is_empty(),"{:?}",b.refused);
    }
    #[test]
    // TEXT CheckModifierContainsKey shcolo_damage "持续生命流失": nested ordinary packets do not inherit a parent's tagged modifier.
    fn named_damage_packet_key_does_not_leak() {
        let (mut b,a,t)=field();
        b.enemy_damage_events.active_key=Some("parent".into());
        b.deal_buff_damage(a,t,Fp::ONE,crate::data::DamageType::True);
        assert_eq!(b.enemy_damage_events.active_key.as_deref(),Some("parent"));
        let spec=b.buffs.register(BuffSpec::simple("key_probe",SourceKind::Abnormal,None,vec![]));
        let buff=b.add_buff(spec,a,Some(a)).unwrap();let cx=b.buff_ctx(buff);
        assert!(!b.run_op(&cx,&Op::DamageEventHost(Box::new(Plan::ContainsKey("parent".into())))));
        assert_eq!(b.node_role(&Ctx{kill_target_hosted:true,main_target:Some(t),..Default::default()},Role::MainTarget),Some(t));
    }
    #[test]
    // TEXT enemy_1152_dsurch damage_trigger.hp_ratio "每损失一定生命": snapshot the starting ratio, consume crossed thresholds once, healing never re-arms consumed loss.
    fn hp_snapshot_threshold_and_repeated_callback() {
        use crate::nodes::{Graph,RtInit,BbRef};
        let (mut b,_,t)=field();b.world.hp[t as usize]=Fp::from_int(500);
        let mut spec=BuffSpec::simple("hp_threshold",SourceKind::EnemyTalent,None,vec![]);
        spec.graph=Some(std::sync::Arc::new(Graph {rt:vec![RtInit{init:None,own:false};2],rt_keys:vec!["max_hp_ratio".into(),"hp_ratio_trigger_count".into()],..Default::default()}));
        let sid=b.buffs.register(spec);let id=b.add_buff(sid,t,Some(t)).unwrap();let cx=b.buff_ctx(id);
        assert!(b.run_damage_event_host(&cx,&Plan::MarkHp{at:Role::BuffOwner,out:0}));
        assert_eq!(b.bb_get(id,BbRef::Rt(0)),Some(0.5));
        let gate=crate::enemy_casting_complex::Plan::HpTrigger {at:Role::BuffOwner,cmp:Cmp::Gt,step:BbRef::Lit(Some(0.15)),fallback:Fp::ZERO,count:1,start:BbRef::Rt(0),min:None};
        b.world.hp[t as usize]=Fp::from_int(351);assert!(!b.run_casting_complex_op(&cx,&gate));
        b.world.hp[t as usize]=Fp::from_int(349);assert!(b.run_casting_complex_op(&cx,&gate));
        assert!(!b.run_casting_complex_op(&cx,&gate));
        b.world.hp[t as usize]=Fp::from_int(500);assert!(!b.run_casting_complex_op(&cx,&gate));
        b.world.hp[t as usize]=Fp::from_int(198);assert!(b.run_casting_complex_op(&cx,&gate));
        assert!(!b.run_casting_complex_op(&cx,&gate));
        b.world.hp[t as usize]=Fp::ZERO;assert!(!b.run_casting_complex_op(&cx,&gate));
    }
    #[test]
    // TEXT enemy_1216_cansld ShotBuff "弹药上限：2": an explicit SP modifier reports only its effective capped gain; recovery has no modifier callback.
    fn sp_modifier_emits_effective_gain_and_respects_capacity() {
        let (mut b,_,t)=field();
        b.level.enemies[0].sp_data=Some(crate::data::EnemySpData{sp_type:8,max_sp:2,init_sp:0,increment:Fp::ONE});
        b.world.enemy[t as usize]=Some(crate::world::EnemyComp {template:0,block_cost:1,apply_way:2,range_radius:Fp::ONE,life_point_reduce:1,flying:false,unblockable:false,unharmful:false,always_count_as_killed:false});
        let pb=crate::prefab::PrefabBuff {key:"sp_log".into(),template:"enemy_cansld_log".into(),life_type:2,override_on_event_priority:Some(false),on_event_priority:Some(serde_json::json!(0)),..Default::default()};
        let cb=crate::enemy_passive_blackboard::bind_buff(&pb,&|_|None,true,true).unwrap().unwrap();
        let spec=crate::systems::components::spec_of(&cb,SourceKind::EnemyTalent,&mut b.programs);
        let sid=b.buffs.register(spec);b.add_buff(sid,t,Some(t)).unwrap();
        assert!(b.node_modify_sp(t,Fp::from_int(9),true));assert_eq!(b.world.enemy_sp[t as usize],Fp::from_int(2));
        assert_eq!(b.extra_battle_info.values().sum::<i64>(),1);
        assert!(b.node_modify_sp(t,Fp::ONE,true));assert_eq!(b.extra_battle_info.values().sum::<i64>(),1);
        assert!(b.node_modify_sp(t,-Fp::ONE,true));assert_eq!(b.extra_battle_info.values().sum::<i64>(),1);
        assert!(b.modify_entity_sp(t,Fp::ONE,true,"recovery"));assert_eq!(b.extra_battle_info.values().sum::<i64>(),1);
        assert!(b.refused.is_empty(),"{:?}",b.refused);
    }
    #[test]
    // TEXT enemy_1152_dsurch Stab.ep_damage_ratio "每损失一定生命，立即对周围造成大量法术和神经损伤": the real passive starts the real area skill exactly once per threshold.
    fn hp_loss_runs_actual_passive_skill_damage_and_element() {
        let data=crate::c10e_tests::data().unwrap();
        let mut snap=crate::snapshot::Snapshot::from_json(include_str!("../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json")).unwrap();
        snap.level_id="Obt/Roguelike/RO2/level_rogue2_3-3".into();
        snap.deploy_script.clear();
        let mut b=Battle::new(data,&snap,NullSink,false).unwrap();
        let ti=b.level.enemies.iter().position(|e|e.key=="enemy_1152_dsurch").unwrap();
        let route=b.plans.iter().position(Option::is_some).expect("ordinary compiled stage route");
        b.spawn_enemy(ti,route,Fp::ZERO,Fp::ZERO,(0,0,0));
        let owner=*b.live_enemies.last().unwrap();let pos=b.world.pos[owner as usize];
        let target=b.deploy_squad_unit(0,crate::world::World::cell_of(pos),crate::snapshot::Direction::Right,0);
        b.world.pos[target as usize]=pos;
        let before=b.world.hp[target as usize];let max=b.world.stats[owner as usize].max_hp;
        b.deal_buff_damage(target,owner,max.mul(Fp::from_f32(0.16)),crate::data::DamageType::True);
        b.enemy_casting_tick(owner);
        assert!(b.world.hp[target as usize]<before,"real Stab damage: {:?}",b.refused);
        assert!(b.world.element[target as usize].bar[1]>Fp::ZERO || b.world.element[target as usize].burst_active[1],"real neural payload");
        let after=b.world.hp[target as usize];
        b.deal_buff_damage(target,owner,Fp::ONE,crate::data::DamageType::True);b.enemy_casting_tick(owner);
        assert_eq!(b.world.hp[target as usize],after,"same threshold cannot fire twice");
        assert!(b.refused.is_empty(),"{:?}",b.refused);
    }
}
