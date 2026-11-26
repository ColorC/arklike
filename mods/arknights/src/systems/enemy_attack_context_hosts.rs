use crate::{battle::Battle,event::Sink,world::Uid};
impl<S:Sink> Battle<S> {
    /// [STUB BlockedSelector] An enemy targets its blocker; a blocking
    /// character targets the enemies it actually holds. Alive and hostile
    /// checks are evaluated at the query, so release/death takes effect now.
    pub(crate) fn attack_context_blocked_targets(&self,owner:Uid,max:usize,exclude:&[Uid])->Vec<Uid>{
        if !self.world.alive[owner as usize] {return Vec::new();}
        let mut out=self.world.registered_units.iter().copied().filter(|&u|
            self.world.alive[u as usize] && self.world.side[u as usize]!=self.world.side[owner as usize]
            && !exclude.contains(&u) && (self.world.blocked_by[owner as usize]==Some(u)
                || self.world.blocked_by[u as usize]==Some(owner))).collect::<Vec<_>>();
        out.sort_by_key(|&u|(self.world.block_seq[u as usize],u));out.dedup();out.truncate(max);out
    }
}

#[cfg(all(test, feature = "repo-tests"))] mod tests {
    use super::*;
    use crate::{attributes::{AttrSet,N_ATTR},event::{NullSink,Side},fp::Fp};
    #[test]
    // TEXT BlockedSelector relation "攻击阻挡的单位": dead/friendly/unblocked units cannot replace the real blocker.
    fn blocking_lifetime(){
        let s=crate::c10e_tests::snap("rogue_1","blocked",&serde_json::json!("Obt/Roguelike/RO1/level_rogue1_1-1"));
        let mut b=Battle::new(crate::c10e_tests::data().unwrap(),&s,NullSink,false).unwrap();
        let mut spawn=|side|b.world.spawn(side,1,(Fp::ZERO,Fp::ZERO),AttrSet::new([Fp::ONE;N_ATTR]));
        let owner=spawn(Side::Enemy);let blocker=spawn(Side::Ally);let friend=spawn(Side::Enemy);
        b.world.blocked_by[owner as usize]=Some(blocker);
        assert_eq!(b.attack_context_blocked_targets(owner,99,&[]),vec![blocker]);
        assert_eq!(b.attack_context_blocked_targets(blocker,99,&[]),vec![owner]);
        assert!(b.attack_context_blocked_targets(owner,99,&[blocker]).is_empty());
        b.world.blocked_by[owner as usize]=None;
        assert!(b.attack_context_blocked_targets(owner,99,&[]).is_empty());
        b.world.blocked_by[owner as usize]=Some(friend);
        assert!(b.attack_context_blocked_targets(owner,99,&[]).is_empty());
        b.world.blocked_by[owner as usize]=Some(blocker);b.world.alive[blocker as usize]=false;
        assert!(b.attack_context_blocked_targets(owner,99,&[]).is_empty());
    }
}

#[cfg(all(test, feature = "repo-tests"))] mod effect_tests {
 use super::*;
 use crate::{attributes::{Attr,AttrSet,N_ATTR},component::CKind,event::{NullSink,Side},fp::Fp,world::EnemyComp};
 fn scene(key:&str)->(Battle<NullSink>,Uid){
  let scope:serde_json::Value=serde_json::from_str(include_str!("../../../ak_game/fixtures/text_enemy_attack_context_hosts_members.json")).unwrap();
  let row=scope["component_objects"].as_array().unwrap().iter().find(|r|r["enemy"]==key).unwrap();
  let mut snap=crate::snapshot::Snapshot::from_json(include_str!("../../../ak_game/fixtures/ro1_n_1_1.basic-squad.snapshot.json")).unwrap();
  snap.level_id=row["level"].as_str().unwrap().into();snap.deploy_script.clear();
  let mut b=Battle::new(crate::c10e_tests::data().unwrap(),&snap,NullSink,false).unwrap();b.sched.done=true;b.refused.clear();
  let ti=b.level.enemies.iter().position(|t|t.prefab==key).unwrap();
  let owner=unit(&mut b,Side::Enemy);
  b.world.enemy[owner as usize]=Some(EnemyComp{template:ti as u16,block_cost:1,apply_way:1,range_radius:Fp::from_int(3),life_point_reduce:0,flying:false,unblockable:false,unharmful:false,always_count_as_killed:false});
  let n=b.level.enemies[ti].comp.abilities.len();
  b.world.comp[owner as usize]=Some(crate::systems::components::CompState{mode_known:true,mode_present:true,on:vec![true;n],latched:vec![false;n],toggle_attached:vec![true;n],cast_run:vec![false;n],native_hp:vec![Some(Default::default());n],physics_attached:vec![false;n],aura_timers:vec![None;n],restore_at:vec![None;n],..Default::default()});
  (b,owner)
 }
 fn unit(b:&mut Battle<NullSink>,side:Side)->Uid{
  let mut a=[Fp::ZERO;N_ATTR];for(k,v)in [(Attr::MaxHp,10000),(Attr::Atk,100),(Attr::Def,200),(Attr::AttackSpeed,100),(Attr::BaseAttackTime,1)]{a[k.idx()]=Fp::from_int(v);}
  let u=b.world.spawn(side,1,(Fp::from_int(2),Fp::from_int(2)),AttrSet::new(a));b.buffs.ensure_owner(u);u
 }
 #[test]
 // TEXT Talent attackBlackboardModeIndex "携带弹药时攻击会扣除一定费用，弹药上限：3": range-mode attack consumes one ammo and its own cost value; default melee does neither.
 fn mode_board_cost_and_ammo_follow_the_cast_slot(){
  for (key,cost) in [("enemy_1317_wdexg",2),("enemy_1317_wdexg_2",3)]{
   let(mut b,owner)=scene(key);let target=unit(&mut b,Side::Ally);b.cost=20;b.world.enemy_sp[owner as usize]=Fp::from_int(3);
   b.world.esm[owner as usize].cast_mode=0;b.comp_cast_event(owner,1,4);
   b.deal_normal_damage_ex(owner,target,Fp::from_int(100),crate::data::DamageType::Physical,Fp::ZERO,Fp::ZERO,false);
   assert_eq!(b.cost,20);assert_eq!(b.world.enemy_sp[owner as usize],Fp::from_int(3));
   b.world.comp[owner as usize].as_mut().unwrap().mode=1;b.world.esm[owner as usize].cast_mode=1;
   b.comp_cast_event(owner,1,4);assert_eq!(b.world.enemy_sp[owner as usize],Fp::from_int(2));
   b.deal_normal_damage_ex(owner,target,Fp::from_int(100),crate::data::DamageType::Physical,Fp::ZERO,Fp::ZERO,false);
   assert_eq!(b.cost,20-cost);assert!(b.refused.is_empty(),"{key}: {:?}",b.refused);
  }
 }
 #[test]
 // TEXT enemy_2082_skzdd Splash_S2 "攻击变为远程，每次攻击造成一定物理溅射伤害": the selected mode's attack@ scale reaches the ordinary physical damage packet.
 fn splash_attack_mode_board_feeds_the_ordinary_packet(){
  let(mut b,owner)=scene("enemy_2082_skzdd");let target=unit(&mut b,Side::Ally);let ti=b.world.enemy[owner as usize].unwrap().template as usize;
  // Distinct board value verifies mode selection instead of a coincidental default 1.
  b.level.enemies[ti].talent_bb.iter_mut().find(|(k,_,_)|k=="Splash_S2.attack@atk_scale").unwrap().1=1.75;
  crate::data::compile_enemy(&mut b.level.enemies[ti]);
  b.world.comp[owner as usize].as_mut().unwrap().mode=1;b.world.esm[owner as usize].cast_mode=1;
  b.world.attrs[target as usize].raw[Attr::Def.idx()]=Fp::ZERO;b.world.attrs[target as usize].recompute(std::iter::empty());b.world.stats[target as usize]=crate::world::Stats::from_attrs(&b.world.attrs[target as usize]);
  b.enemy_strike_targets_with_buffs(owner,&[target],0,false,crate::data::DamageType::Physical,crate::systems::combat::EnemyProj::Key(None),false,Some(Vec::new()));
  assert!((b.world.hp[target as usize]-Fp::from_int(9825)).abs()<Fp::from_data(0.001));
 }
 #[test]
 // TEXT ExtraAbilities "不停止移动的四向攻击": repeated listener callbacks keep every delayed burst alive and emit four directions.
 fn periodic_extra_attacks_keep_their_pending_spells(){
  for key in ["enemy_1331_cbsisy","enemy_1331_cbsisy_2"]{for state in [crate::enemy_sm::MOVE,crate::enemy_sm::ATTACK]{
   let(mut b,owner)=scene(key);let ti=b.world.enemy[owner as usize].unwrap().template as usize;b.world.esm[owner as usize].state=state;
   let i=b.level.enemies[ti].comp.abilities.iter().position(|a|a.path.ends_with("/Talents/AttackTrigger")&&matches!(a.kind,CKind::Passive{..})).unwrap();
   b.comp_attach(owner,ti,i);b.dt=Fp::from_data(0.1);
   for _ in 0..45{b.tick_buffs(owner);b.enemy_casting_tick(owner);b.play_time+=b.dt;}
   assert!(b.line_projectiles.len()>=4,"{key} state={state}");assert!(b.refused.is_empty(),"{:?}",b.refused);
   b.comp_detach(owner,i);let created=b.enemy_casting_held.next;
   for _ in 0..45{b.tick_buffs(owner);b.enemy_casting_tick(owner);b.play_time+=b.dt;}
   assert_eq!(b.enemy_casting_held.next,created,"removing the listener stops new attacks");
   assert!(!b.enemy_casting_held.casts.keys().any(|(u,_)|*u==owner));
  }}
 }
 #[test]
 // TEXT PassiveAttachmentAbility family "未被阻挡时会发射榴弹": combat hits do not carry the attack-only DEF debuff; detach prevents later applications.
 fn attachment_family_and_detach_use_ordinary_hit_hook(){
  let(mut b,owner)=scene("enemy_1500_skulsr");let target=unit(&mut b,Side::Ally);let ti=b.world.enemy[owner as usize].unwrap().template as usize;
  let index=b.level.enemies[ti].comp.abilities.iter().position(|a|a.path.ends_with("/DefDown")&&matches!(a.kind,CKind::AttachOnHit{..})).unwrap();
  b.comp_on_attack_family_hit(owner,target,true,2);assert_eq!(b.world.attrs[target as usize].get(Attr::Def),Fp::from_int(200));
  b.comp_on_attack_family_hit(owner,target,true,1);assert_eq!(b.world.attrs[target as usize].get(Attr::Def),Fp::from_int(100));
  b.dt=Fp::from_int(6);b.tick_buffs(target);b.comp_detach(owner,index);
  b.comp_on_attack_family_hit(owner,target,true,1);assert_eq!(b.world.attrs[target as usize].get(Attr::Def),Fp::from_int(200));
 }
 #[test]
 // TEXT PassiveAttachmentAbility passive "攻击会降低目标的防御力": owner passive and target stacks have distinct ownership and detach cleanup.
 fn attachment_own_passive_uses_exact_cleanup(){
  let(mut b,owner)=scene("enemy_2150_shchmr");let ti=b.world.enemy[owner as usize].unwrap().template as usize;
  let i=b.level.enemies[ti].comp.abilities.iter().position(|a|a.path.ends_with("/DefReduce")&&matches!(a.kind,CKind::Passive{..})).unwrap();
  b.comp_attach(owner,ti,i);assert!(b.buffs.contains_enabled(owner,"enemy_shwolf_passive",Some(owner)));
  b.comp_detach(owner,i);assert!(!b.buffs.contains_enabled(owner,"enemy_shwolf_passive",Some(owner)));
 }
 #[test]
 // TEXT Talent attackBlackboardModeIndex "初始形态；斯第奇形态；不进行攻击": leaving the attack mode stops new drone attachments.
 fn attack_board_attachment_is_owned_by_its_mode(){
  let(mut b,owner)=scene("enemy_1532_minima");let target=unit(&mut b,Side::Ally);let later=unit(&mut b,Side::Ally);
  b.comp_on_attack_family_hit(owner,target,false,1);assert!(b.buffs.contains_enabled(target,"enemy_minima_dot",Some(owner)));
  b.comp_switch_mode(owner,1,"text_mode_change");
  b.comp_on_attack_family_hit(owner,later,false,1);assert!(!b.buffs.contains_enabled(later,"enemy_minima_dot",Some(owner)));
 }
}
