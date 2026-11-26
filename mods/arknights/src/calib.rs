//! K1 calibration: a sample of the battle state in the device record's
//! schema (`arknights-agent.battle-trace.v1`, `rogue-collect.md` 3.6), so
//! `scripts/m1_calib.py compare` reads the simulator and the device with
//! one reader.
//!
//! Only the fields the comparison uses are written, with the device's
//! names and units:
//!
//! * `frame` = `Battle::frame` after `tick` (the device samples
//!   `BattleController.s_fixedFrameCnt` between two OnTick calls; both
//!   count the OnTick that just ran).
//! * `globals`: `life_point_side` (target life), `spawned`, `killed`,
//!   `finished` (killed + escaped + fell), `cost`.
//! * `units`: `uid`, `side` (1 ally / 2 enemy), `kind` (`Enemy` /
//!   `Character`), `id` (template key), `hp`, `sp` / `max_sp` (operators),
//!   `state` (enemy `EnemySm.state`, native Enemy.States ids; operator
//!   `op_state`, native Character.States ids), `pos` ([x, y] map
//!   coordinates, x = col, y = row), `tile` ([row, col]),
//!   `blocker_uid`, `blocking`, `buff_list[{key, stack}]`, `direction`
//!   (operators: native Direction 0 UP, 1 RIGHT, 2 DOWN, 3 LEFT).
//!
//! Unit records (`kind: "unit"`) are written the first time a uid shows up.

use crate::battle::Battle;
use crate::event::Sink;
use crate::world::World;
use serde_json::{json, Value};

impl<S: Sink> Battle<S> {
    fn calib_kind(&self, u: usize) -> &'static str {
        let meta=&self.world.unit_meta[u];
        if meta.native_kind != "Entity" { meta.native_kind }
        else if self.world.enemy[u].is_some() { "Enemy" }
        else if self.world.op[u].is_some() { "Character" }
        else { "Entity" }
    }

    fn calib_id(&self, uid: usize) -> String {
        // Summons have a runtime asset identity even when their late class slot
        // is outside the initial class-name table. This is read-only reporting.
        let id = &self.world.unit_meta[uid].id;
        if !id.is_empty() { return id.clone(); }
        self.classes.get(self.world.class[uid] as usize).cloned().unwrap_or_default()
    }

    /// One unit record per uid (device `kind: "unit"`).
    pub fn calib_unit(&self, uid: u32) -> Value {
        let u = uid as usize;
        let kind = self.calib_kind(u);
        json!({
            "kind": "unit", "uid": uid,
            "unit_kind": kind,
            "id": self.calib_id(u),
        })
    }

    /// Uids alive now (ascending).
    pub fn calib_live(&self) -> Vec<u32> {
        (0..self.world.len() as u32).filter(|&u| self.world.alive[u as usize]).collect()
    }

    /// One `sample` line at the current frame.
    pub fn calib_sample(&self) -> Value {
        let w = &self.world;
        let mut units = Vec::new();
        for uid in self.calib_live() {
            let u = uid as usize;
            let enemy = w.enemy[u].is_some();
            let side = w.side[u];
            let (x, y) = w.pos[u];
            let cell = World::cell_of(w.pos[u]);
            let mut o = json!({
                "uid": uid,
                "side": side.mask(),
                "kind": self.calib_kind(u),
                "id": self.calib_id(u),
                "hp": w.hp[u].to_f64(),
                "pos": [x.to_f64(), y.to_f64()],
            });
            let buffs: Vec<Value> = self
                .buffs
                .by_owner
                .get(u)
                .into_iter()
                .flatten()
                .map(|&b| {
                    let i = &self.buffs.insts[b as usize];
                    json!({"key": self.buffs.specs[i.spec as usize].key, "stack": i.stack, "enabled": i.enabled, "remaining": i.remaining.map(|r| r.to_f64())})
                })
                .collect();
            o["buff_list"] = Value::Array(buffs);
            // Logical facing/motion evidence is separate from the historical
            // sprite flip and does not alter the core event stream.
            let facing = &w.native_facing[u];
            o["native_facing_enabled"] = json!(true);
            o["native_face_sign"] = json!(facing.face_sign());
            o["native_body_direction"] = json!(facing.body_direction as i32);
            o["native_face_to"] = json!(facing.face_to);
            o["native_last_move_dir"] = json!(facing.last_move_dir);
            o["native_disable_move_face"] = json!(facing.disable_switch_face_by_move);
            o["native_motion_mode"] = json!(w.motion[u].mode);
            o["native_root_tile"] = json!(w.motion[u].current_tile.map(|c| [c.row, c.col]));
            if enemy {
                o["state"] = json!(w.esm.get(u).map(|s| s.state).unwrap_or(0));
                o["tile"] = json!([cell.row, cell.col]);
                o["blocker_uid"] = json!(w.blocked_by[u]);
            } else {
                o["state"] = json!(w.op_state[u]);
                if let Some(op) = &w.op[u] {
                    o["tile"] = json!([op.tile.row, op.tile.col]);
                    o["direction"] = json!(match op.range_dir {
                        crate::snapshot::Direction::Up => 0,
                        crate::snapshot::Direction::Right => 1,
                        crate::snapshot::Direction::Down => 2,
                        crate::snapshot::Direction::Left => 3,
                    });
                    if let Some(sk) = &op.skill {
                        o["sp"] = json!(sk.sp.to_f64());
                        o["max_sp"] = json!(self.ops.get(op.template as usize).and_then(|t| t.skill.as_ref()).map(|s| s.sp_cost.to_f64()));
                        o["skill"] = json!({"active": sk.active.is_some(), "charges": sk.charges});
                    }
                }
                let blocking: Vec<u32> = (0..w.len()).filter(|&e| w.alive[e] && w.blocked_by[e] == Some(uid)).map(|e| e as u32).collect();
                o["blocking"] = json!(blocking);
            }
            units.push(o);
        }
        json!({
            "kind": "sample", "frame": self.frame, "play_time": self.play_time.to_f64(),
            "globals": {
                "life_point_side": self.life, "spawned": self.spawned, "killed": self.killed,
                "finished": self.killed + self.escaped + self.fell, "escaped": self.escaped, "cost": self.cost,
            },
            "units": units,
        })
    }
}

#[cfg(all(test, feature = "repo-tests"))]
mod identity_tests {
    use crate::{battle::{Battle, BattleOpts}, event::NullSink};

    #[test]
    fn calibration_retains_runtime_identity_when_class_slot_is_late() {
        let data = crate::c10e_tests::data().expect("gamedata");
        let snapshot = crate::c13_tests::level_snap("Obt/Roguelike/RO3/level_rogue3_2-4", "rogue_3");
        let mut battle = Battle::new_with(data, &snapshot, NullSink, false, BattleOpts::default()).unwrap();
        let uid = battle.world.unit_meta.iter().position(|m| m.id == "trap_111_wdfarm").expect("real created trap");
        battle.world.class[uid] = u16::MAX;
        let hp = battle.world.hp[uid];
        assert_eq!(battle.calib_unit(uid as u32)["id"], "trap_111_wdfarm");
        let sample = battle.calib_sample();
        let row = sample["units"].as_array().unwrap().iter().find(|r| r["uid"] == uid).unwrap();
        assert_eq!(row["id"], "trap_111_wdfarm");
        assert_eq!(battle.world.class[uid], u16::MAX);
        assert_eq!(battle.world.hp[uid], hp);
    }
}
