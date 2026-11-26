//! [STUB DeckBuffTalent/trap_trfood_common/trap_trfood_frutwn]
//! Ordinary token-card input and the serialized exclusive alternating food
//! effect. All modifiers use BuffStore, and retain the real consumed source.
use crate::{
    battle::Battle,
    data::{Cell, GameData},
    enemy_casting_tokens::{self, Plan},
    event::{Kind, Payload, Side, Sink},
    fp::Fp,
    world::Uid,
};
use std::collections::BTreeMap;
#[derive(Clone, Debug)]
pub(crate) struct CardPlan {
    plan: Plan,
    template: usize,
}
#[derive(Clone, Debug)]
struct Cycle {
    target: Uid,
    source: Uid,
    plan: Plan,
    phase: usize,
    next: Fp,
    buff: u32,
}
#[derive(Default)]
pub(crate) struct Runtime {
    plans: BTreeMap<String, Result<CardPlan, String>>,
    cycles: Vec<Cycle>,
}
impl<S: Sink> Battle<S> {
    pub(crate) fn init_casting_tokens(&mut self, data: &GameData) {
        for key in enemy_casting_tokens::assets()["entities"]
            .as_object()
            .into_iter()
            .flat_map(|m| m.keys())
        {
            let p = enemy_casting_tokens::compile(data, &self.level, key).map(|plan| {
                let template = self.ops.len();
                self.ops.push(plan.template.clone());
                CardPlan { plan, template }
            });
            self.casting_tokens.plans.insert(key.clone(), p);
        }
    }
    fn casting_token_selected(&self, owner: Uid, p: &Plan) -> bool {
        let Some(food) = p.food.as_ref() else {
            return false;
        };
        let u = owner as usize;
        self.world.alive[u]
            && self.world.side[u] == Side::Ally
            && self.world.op[u].as_ref().is_some_and(|o| {
                crate::nodes::source_profession_bit(&self.ops[o.template as usize].profession)
                    .is_some_and(|bit| bit != 0 && bit & food.professions == bit)
            })
    }
    fn casting_food_phase(
        &mut self,
        target: Uid,
        source: Uid,
        p: &Plan,
        phase: usize,
    ) -> Option<u32> {
        let food = p.food.as_ref()?;
        use crate::{
            attributes::{Attr, FormulaItem},
            buff::{BuffSpec, SourceKind},
        };
        let mut spec = BuffSpec::simple(
            "trap_trfood[buff]",
            SourceKind::Talent,
            None,
            vec![(
                Attr::AttackSpeed,
                FormulaItem::Addition,
                food.attack_speed[phase],
            )],
        );
        // Literal singleton food family: eating another buff food replaces
        // this food, as trap_trfood_common[start].ON_BUFF_START specifies.
        // The authored trap_trfood[buff] lives indefinitely. Its mark
        // child changes the modifier every duration_N seconds, represented
        // by this ordinary timer and exact BuffUid replacement.
        spec.native_ability_events_empty = true;
        spec.trigger_actions_known_empty = true;
        let spec = self.buffs.register(spec);
        self.add_buff(spec, target, Some(source))
    }
    pub(crate) fn casting_token_deploy_check(&self,order:&crate::snapshot::DeployOrder)->Result<(usize,CardPlan,Cell,usize,Option<Uid>,i64),(String,Option<crate::backend::Mech>)>{
            if self.casting_card_token_locked(&order.char_id){return Err(("token_condition_not_ready".into(),None));}
            let Some(card_index) = self
                .token_cards
                .iter()
                .position(|c| c.key.as_deref() == Some(order.char_id.as_str()) && c.cnt > 0)
            else {
                return Err(("token_condition_not_ready".into(),None));
            };
            let cp = match self.casting_tokens.plans.get(&order.char_id).cloned() {
                Some(Ok(p)) => p,
                other => {
                    return Err((format!("[STUB token card] {}: {:?}",order.char_id,other),Some(crate::backend::Mech::Component)));
                }
            };
            let cell = Cell {
                row: order.row,
                col: order.col,
            };
            let Some(tile) = self.level.tile(cell) else {
                return Err(("token card tile outside map".into(),Some(crate::backend::Mech::DeployTile)));
            };
            if tile.buildable & cp.plan.build == 0
                || tile.advanced_buildable_mask & cp.plan.advanced == 0
            {
                return Err(("token_condition_not_ready".into(),None));
            }
            let idx = (cell.row * self.level.width + cell.col) as usize;
            let overlap = self.op_at_cell[idx];
            if overlap.is_some_and(|o| !self.casting_token_selected(o, &cp.plan)) {
                return Err(("token_condition_not_ready".into(),None));
            }
            let cost = cp.plan.template.cost;
            if self.cost < cost {
                return Err(("token_condition_not_ready".into(),None));
            }
        Ok((card_index,cp,cell,idx,overlap,cost))
    }
    pub(crate) fn session_casting_cards(&self)->Vec<serde_json::Value>{
        self.token_cards.iter().filter_map(|c|{
            let key=c.key.as_ref()?;
            if !enemy_casting_tokens::has_card_source(key){return None;}
            let cost=self.casting_tokens.plans.get(key).and_then(|p|p.as_ref().ok()).map(|p|p.plan.template.cost);
            Some(serde_json::json!({"card":key,"kind":"token","remaining":c.cnt,"cost":cost,"cooldown":0,"locked":self.casting_card_token_locked(key)}))
        }).collect()
    }
    pub(crate) fn casting_token_player_input(&mut self) {
        let mut i = 0;
        while let Some(order) = self.deploy_queue.get(i).cloned() {
            if order.tick > self.frame {
                break;
            }
            if !enemy_casting_tokens::has_card_source(&order.char_id) {
                i += 1;
                continue;
            }
            let (card_index,cp,cell,idx,overlap,cost)=match self.casting_token_deploy_check(&order){
                Ok(v)=>v,Err((why,Some(mech)))=>{self.refuse(mech,why);self.deploy_queue.remove(i);continue;},
                Err((_,None))=>{i+=1;continue;}
            };
            let pre = self.cost;
            self.cost -= cost;
            // Overlap is a real source token creation at the same tile; the
            // existing recipient is retained rather than replaced.
            if overlap.is_some() {
                self.op_at_cell[idx] = None;
            }
            let mut inst = cp.plan.declaration.clone();
            inst.cell = cell;
            inst.direction = match order.direction {
                crate::snapshot::Direction::Up => 0,
                crate::snapshot::Direction::Right => 1,
                crate::snapshot::Direction::Down => 2,
                crate::snapshot::Direction::Left => 3,
            };
            let before = self.world.len();
            self.spawn_predefined(vec![crate::predefined::Spawn {
                tile_before: None,
                profile: Some(cp.plan.profile.clone()),
                template: cp.template,
                inst,
                abn: 0,
                immune: 0,
                combo: 0,
            }]);
            if self.world.len() == before {
                self.cost = pre;
                self.op_at_cell[idx] = overlap;
                self.deploy_queue.remove(i);
                continue;
            }
            let source = before as Uid;
            self.token_cards[card_index].cnt -= 1;
            self.deploy_queue.remove(i);
            if let Some(target) = overlap {
                self.op_at_cell[idx] = Some(target);
                // ON_OWNER_OVERLAPPED creates the start buff on the actual
                // character; its known TRFOOD tag selects this board's effect.
                let old = self.buffs.by_owner[target as usize]
                    .iter()
                    .copied()
                    .filter(|&b| {
                        !self.buffs.insts[b as usize].finished
                            && self.buffs.specs[self.buffs.insts[b as usize].spec as usize].key
                                == "trap_trfood[buff]"
                    })
                    .collect::<Vec<_>>();
                for b in old {
                    self.remove_buff(b, "food_replaced");
                }
                self.casting_tokens.cycles.retain(|c| c.target != target);
                if let Some(buff) = self.casting_food_phase(target, source, &cp.plan, 0) {
                    self.casting_tokens.cycles.push(Cycle {
                        target,
                        source,
                        plan: cp.plan.clone(),
                        phase: 0,
                        next: self.play_time + cp.plan.food.as_ref().unwrap().duration[0],
                        buff,
                    });
                }
                // The original start template instant-kills its food source,
                // while the target's durable modifier retains that source UID.
                self.finish_unit(source, None, "food_consumed");
            }
            let post = self.cost;
            let me = self.world.uref(source);
            self.emit(Kind::ExtraBattleInfo,Some(me),overlap.map(|u|self.world.uref(u)),||Payload::Raw {
                logic:serde_json::json!({"reason":"token_card_deploy","key":order.char_id,"overlap":overlap}).as_object().unwrap().clone(),
                pre:serde_json::json!({"cost":pre}).as_object().unwrap().clone(),post:serde_json::json!({"cost":post}).as_object().unwrap().clone(),
            });
        }
    }
    pub(crate) fn tick_casting_token_food(&mut self) {
        let cycles = std::mem::take(&mut self.casting_tokens.cycles);
        for mut c in cycles {
            if !self.world.alive[c.target as usize] {
                continue;
            }
            // A foreign finish before this phase's deadline cancels the cycle.
            if self.buffs.insts[c.buff as usize].finished && self.play_time < c.next {
                continue;
            }
            if self.play_time >= c.next {
                self.remove_buff(c.buff, "food_phase_end");
                c.phase = 1 - c.phase;
                let Some(buff) = self.casting_food_phase(c.target, c.source, &c.plan, c.phase)
                else {
                    continue;
                };
                c.buff = buff;
                c.next = self.play_time + c.plan.food.as_ref().unwrap().duration[c.phase];
            }
            self.casting_tokens.cycles.push(c);
        }
    }
}
#[cfg(all(test, feature = "repo-tests"))]
mod tests {
    use super::*;
    use crate::{
        attributes::Attr,
        event::NullSink,
        relic::TokenCard,
        snapshot::{DeployOrder, Direction},
    };
    #[test]
    // TEXT trap_176_frutwn duration_1/attack_speed_1/duration_2/attack_speed_2 "独享：使干员单独获得上述效果"：普通卡部署消耗5费，同UID干员+100攻速30秒、-50攻速30秒并循环。
    fn earned_token_card_deploys_on_ground_and_deck_overlap_uses_the_real_character() {
        let mut b = Battle::new(
            crate::c10e_tests::data().unwrap(),
            &crate::c13_tests::basic(),
            NullSink,
            false,
        )
        .unwrap();
        b.deploy_queue.clear();
        let cp = b
            .casting_tokens
            .plans
            .get("trap_176_frutwn")
            .cloned()
            .unwrap()
            .unwrap();
        assert_eq!(
            cp.plan.food.as_ref().unwrap().duration,
            [Fp::from_int(30), Fp::from_int(30)]
        );
        assert_eq!(
            cp.plan.food.as_ref().unwrap().attack_speed,
            [Fp::from_int(100), Fp::from_int(-50)]
        );
        assert_eq!(cp.plan.profile.category, 2);
        assert_eq!(cp.plan.food.as_ref().unwrap().professions, 639);
        assert_eq!(cp.plan.food.as_ref().unwrap().overlap_tag, "TRFOOD_FRUTWN");
        let cell = Cell { row: 0, col: 0 };
        let idx = 0;
        b.level.tiles[idx].buildable = 1;
        b.level.tiles[idx].advanced_buildable_mask = 1;
        b.cost = 50;
        b.token_cards.push(TokenCard {
            key: Some("trap_176_frutwn".into()),
            cnt: 2,
            level: None,
            skill: None,
        });
        b.deploy_queue.push_back(DeployOrder {
            tick: 0,
            char_id: "trap_176_frutwn".into(),
            row: 0,
            col: 0,
            direction: Direction::Right,
        });
        b.phase_player_input();
        let ground = b.op_at_cell[idx].unwrap();
        assert_eq!(b.world.unit_meta[ground as usize].id, "trap_176_frutwn");
        assert_eq!(b.world.unit_meta[ground as usize].native_kind, "Trap");
        assert!(
            b.world.unit_meta[ground as usize]
                .filter_tags
                .contains(&"TRFOOD_FRUTWN".into())
        );
        assert_eq!(b.cost, 45);
        assert_eq!(b.token_cards.last().unwrap().cnt, 1);
        b.finish_unit(ground, None, "text_clear_ground_food");
        let target = b.deploy_squad_unit(0, cell, Direction::Right, 0);
        let hp = b.world.hp[target as usize];
        let base = b.world.attrs[target as usize].get(Attr::AttackSpeed);
        assert!(b.casting_token_selected(target, &cp.plan));
        b.deploy_queue.push_back(DeployOrder {
            tick: 0,
            char_id: "trap_176_frutwn".into(),
            row: 0,
            col: 0,
            direction: Direction::Right,
        });
        b.phase_player_input();
        assert_eq!(b.op_at_cell[idx], Some(target));
        assert_eq!(b.world.hp[target as usize], hp);
        assert!(b.world.alive[target as usize]);
        assert_eq!(b.cost, 40);
        assert_eq!(b.token_cards.last().unwrap().cnt, 0);
        assert_eq!(
            b.world.attrs[target as usize].get(Attr::AttackSpeed),
            base + Fp::from_int(100)
        );
        b.play_time = Fp::from_data(29.99);
        b.tick_casting_token_food();
        assert_eq!(
            b.world.attrs[target as usize].get(Attr::AttackSpeed),
            base + Fp::from_int(100)
        );
        b.play_time = Fp::from_int(30);
        b.tick_casting_token_food();
        assert_eq!(
            b.world.attrs[target as usize].get(Attr::AttackSpeed),
            base - Fp::from_int(50)
        );
        b.play_time = Fp::from_int(60);
        b.tick_casting_token_food();
        assert_eq!(
            b.world.attrs[target as usize].get(Attr::AttackSpeed),
            base + Fp::from_int(100)
        );
        let own = b.casting_tokens.cycles[0].buff;
        b.remove_buff(own, "text_cancel_food");
        b.play_time = Fp::from_int(61);
        b.tick_casting_token_food();
        assert!(b.casting_tokens.cycles.is_empty());
    }
}
