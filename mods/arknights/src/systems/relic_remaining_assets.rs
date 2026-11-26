//! [STUB MRandomInsertTokenCard] Battle-only cards deploy real Trap templates.
use crate::{battle::Battle, event::Sink, world::Uid};
impl<S: Sink> Battle<S> {
    pub(crate) fn init_remaining_cards(&mut self) {
        for card in &self.token_cards {
            if let Some(k) = &card.key {
                if self
                    .level
                    .predefined
                    .iter()
                    .any(|p| p.alias == "remaining_card" && p.key == *k)
                {
                    *self.relic_rest.cards.entry(k.clone()).or_default() += card.cnt.max(0) as u32;
                }
            }
        }
    }
    pub fn remaining_is_card(&self, key: &str) -> bool {
        self.relic_rest.cards.contains_key(key)
    }
    pub fn remaining_card_count(&self, key: &str) -> u32 {
        self.relic_rest.cards.get(key).copied().unwrap_or(0)
    }
    pub(crate) fn remaining_card_input(&mut self) {
        let mut i = 0;
        while let Some(order) = self.deploy_queue.get(i).cloned() {
            if order.tick > self.frame {
                break;
            }
            if !self.remaining_is_card(&order.char_id) {
                i += 1;
                continue;
            }
            let cell=crate::data::Cell{row:order.row,col:order.col};
            if self.level.tile(cell).is_none(){self.deploy_queue.remove(i);continue;}
            let (mut spawn,cost)=match self.remaining_deploy_check(&order){Ok(v)=>v,Err(_)=>{i+=1;continue;}};
            spawn.inst.hidden = false;
            spawn.inst.cell = cell;
            spawn.inst.direction = match order.direction {
                crate::snapshot::Direction::Up => 0,
                crate::snapshot::Direction::Right => 1,
                crate::snapshot::Direction::Down => 2,
                crate::snapshot::Direction::Left => 3,
            };
            let before = self.world.len();
            self.spawn_predefined(vec![spawn]);
            if self.world.len() > before {
                self.cost -= cost;
                *self.relic_rest.cards.get_mut(&order.char_id).unwrap() -= 1;
                self.deploy_queue.remove(i);
            } else {
                i += 1;
            }
        }
    }
    pub(crate) fn remaining_deploy_check(&self,order:&crate::snapshot::DeployOrder)->Result<(crate::predefined::Spawn,i64),String>{
            let cell = crate::data::Cell {
                row: order.row,
                col: order.col,
            };
            let tile = self.level.tile(cell).ok_or("tile_outside_map")?;
            let idx = (cell.row * self.level.width + cell.col) as usize;
            if self.remaining_card_count(&order.char_id) == 0
                || self.op_at_cell[idx].is_some()
                    && !self
                        .predefined_spawns
                        .iter()
                        .find(|s| s.inst.alias == "remaining_card" && s.inst.key == order.char_id)
                        .is_some_and(|s| {
                            self.ops[s.template]
                                .skill
                                .as_ref()
                                .and_then(|s| s.prefab.as_ref())
                                .is_some_and(|p| {
                                    matches!(
                                        p.relic_device_born,
                                        Some(crate::relic_remaining_devices::Born::Crane { .. })
                                    )
                                })
                        })
                || tile.buildable == 0
            {
                return Err("card_empty_or_tile_unavailable".into());
            }
            let Some(spawn) = self
                .predefined_spawns
                .iter()
                .find(|s| s.inst.alias == "remaining_card" && s.inst.key == order.char_id)
                .cloned()
            else {
                return Err("card_template_missing".into());
            };
            let cost = self.remaining_card_cost(spawn.template, self.ops[spawn.template].cost);
            if self.cost < cost {
                return Err("insufficient_cost".into());
            }
        Ok((spawn,cost))
    }
    pub fn remaining_inserted_units(&self) -> Vec<Uid> {
        self.live_ops
            .iter()
            .copied()
            .filter(|&u| {
                self.world.alive[u as usize]
                    && self.world.op[u as usize].as_ref().is_some_and(|o| {
                        self.level.predefined.iter().any(|p| {
                            p.alias == "remaining_device"
                                && p.key == self.ops[o.template as usize].char_id
                        })
                    })
            })
            .collect()
    }
}

impl<S: Sink> Battle<S> {
    pub(crate) fn remaining_remove_assets(&mut self, key: &str) {
        if key == "misc_random_insert_token_card" {
            let keys: Vec<_> = self.relic_rest.cards.keys().cloned().collect();
            self.relic_rest.cards.clear();
            self.token_cards
                .retain(|c| !c.key.as_ref().is_some_and(|k| keys.contains(k)));
        }
        if key == "level_insert_token_inst" {
            for u in self.remaining_inserted_units() {
                self.finish_unit_code(
                    u,
                    None,
                    "relic_device_unloaded",
                    crate::world::finish::SILENT_WITHDRAW,
                );
            }
        }
    }
}
