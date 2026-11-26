//! ASCII terminal renderer for a `td_core::pack` battle.

use td_core::pack::prelude::*;

/// Renders one frame: header, grid map with entities, squad status, and unit list.
pub fn frame(b: &Battle) -> String {
    let v = b.view();
    let m = b.map_view();
    let mut grid: Vec<Vec<char>> = (0..m.height)
        .map(|y| {
            (0..m.width)
                .map(|x| m.glyphs[(y * m.width + x) as usize])
                .collect()
        })
        .collect();
    for e in v.entities.iter().filter(|e| e.team == Team::Player) {
        if let Some(t) = e.tile {
            grid[t[1] as usize][t[0] as usize] = e.glyph;
        }
    }
    for e in v.entities.iter().filter(|e| e.team == Team::Hostile) {
        let x = (e.pos.0.round_int() as i32).clamp(0, m.width - 1) as usize;
        let y = (e.pos.1.round_int() as i32).clamp(0, m.height - 1) as usize;
        grid[y][x] = e.glyph;
    }
    let mut s = String::new();
    s.push_str(&format!(
        "tick {:>5}  t={:>6.1}s  cost {:>3}/{}  lives {}/{}  wave {}/{}  left {}  [{:?}]\n",
        v.tick,
        v.seconds.to_f64(),
        v.cost.floor_int(),
        v.max_cost.floor_int(),
        v.lives,
        v.max_lives,
        v.wave,
        v.total_waves,
        v.enemies_remaining,
        v.outcome
    ));
    s.push('+');
    s.push_str(&"-".repeat(m.width as usize));
    s.push_str("+\n");
    for row in &grid {
        s.push('|');
        s.extend(row.iter());
        s.push_str("|\n");
    }
    s.push('+');
    s.push_str(&"-".repeat(m.width as usize));
    s.push_str("+\n");
    s.push_str("squad: ");
    for q in &v.squad {
        let state = if q.entity != 0 {
            "on field".to_string()
        } else if q.cooldown_seconds > Fp::ZERO {
            format!("wait {:.0}s", q.cooldown_seconds.to_f64())
        } else if q.affordable {
            "ready".to_string()
        } else {
            "need cost".to_string()
        };
        s.push_str(&format!("{}={}({}, {})  ", q.glyph, q.unit, q.cost, state));
    }
    s.push('\n');
    for e in v.entities.iter().filter(|e| e.team == Team::Player) {
        let sp: Vec<String> = e
            .skills
            .iter()
            .map(|k| {
                format!(
                    "{} {:.0}/{:.0}{}",
                    k.id,
                    k.sp.to_f64(),
                    k.sp_cost.to_f64(),
                    if k.active { "*" } else { "" }
                )
            })
            .collect();
        s.push_str(&format!(
            "  {} {:<10} hp {:>5}/{:<5} {}\n",
            e.glyph,
            e.def,
            e.hp.floor_int(),
            e.max_hp.floor_int(),
            sp.join(", ")
        ));
    }
    let enemies = v
        .entities
        .iter()
        .filter(|e| e.team == Team::Hostile)
        .count();
    s.push_str(&format!("  enemies on field: {enemies}\n"));
    s
}
