//! Computer players. Every few ticks a computer line tries a handful of
//! plans (straight on, or a turn held for a while, then straight), runs
//! each ahead on the field as it is, and takes the one that lives longest;
//! among plans that all live to the end of what it can see, the one that
//! ends with the most room around it. Other heads are treated as walls a
//! little way ahead of where they are going. Stronger players look further
//! and think more often; the easy one also dithers.

use crate::curve::{DT, Fx, Game, Item, TURN, Who};
use std::f32::consts::FRAC_PI_2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Level {
    Easy,
    #[default]
    Normal,
    Hard,
}

impl Level {
    pub const ALL: [Level; 3] = [Level::Easy, Level::Normal, Level::Hard];
    pub fn name(self) -> &'static str {
        match self {
            Level::Easy => "easy",
            Level::Normal => "normal",
            Level::Hard => "hard",
        }
    }
    /// Ticks looked ahead, ticks between plans.
    fn reach(self) -> (u32, u32) {
        match self {
            Level::Easy => (45, 9),
            Level::Normal => (85, 4),
            Level::Hard => (140, 2),
        }
    }
}

/// What a computer player remembers between ticks.
#[derive(Clone, Debug, Default)]
pub struct Brain {
    /// The plan being followed: steer, and ticks left on it.
    plan: (i8, u32),
    wait: u32,
    /// For the easy player: a wobble of its own.
    wobble: u32,
}

const PLANS: [(i8, u32); 11] = [(0, 0), (-1, 6), (1, 6), (-1, 14), (1, 14), (-1, 28), (1, 28), (-1, 55), (1, 55), (-1, 999), (1, 999)];

/// This tick's steer for player `i`, as a key press would give it (so it
/// already allows for swapped keys).
pub fn steer(g: &Game, i: usize, level: Level, brain: &mut Brain, salt: u64) -> i8 {
    let w = &g.worms[i];
    if !w.alive {
        return 0;
    }
    let square = w.has(Fx::Square);
    let flip = if w.has(Fx::Flip) { -1 } else { 1 };
    if brain.wait > 0 {
        brain.wait -= 1;
        if square || brain.plan.1 == 0 {
            return 0;
        }
        brain.plan.1 -= 1;
        return brain.plan.0 * flip;
    }
    let (reach, every) = level.reach();
    brain.wait = every;
    let danger = heads_ahead(g, i);
    let mut best = (i64::MIN, (0i8, 0u32));
    for (k, &(s, hold)) in PLANS.iter().enumerate() {
        if square && hold != 0 && hold != 6 {
            continue;
        }
        let (life, room, prize) = run(g, i, s, if square { 1 } else { hold }, reach, &danger);
        let mut score = life as i64 * 1000 + room as i64 * 3 + prize as i64;
        // keep to the current plan unless another is clearly better
        if s == brain.plan.0 && brain.plan.1 > 0 {
            score += 40;
        }
        if s == 0 {
            score += 10;
        }
        // a little taste of its own so not every computer curls alike
        score += ((salt.wrapping_mul(k as u64 + 7) >> 3) % 9) as i64;
        if score > best.0 {
            best = (score, (s, hold));
        }
    }
    let (mut s, hold) = best.1;
    if level == Level::Easy {
        brain.wobble = brain.wobble.wrapping_mul(1_103_515_245).wrapping_add(12_345 + salt as u32);
        if (brain.wobble >> 16) % 10 == 0 {
            s = ((brain.wobble >> 8) % 3) as i8 - 1;
        }
    }
    if square {
        brain.plan = (0, 0);
        return if hold > 0 && w.last_steer == 0 { s * flip } else { 0 };
    }
    brain.plan = (s, hold.saturating_sub(1));
    if hold == 0 { 0 } else { s * flip }
}

/// Dots just ahead of every other head: going there is asking for it.
fn heads_ahead(g: &Game, i: usize) -> Vec<(i32, i32)> {
    let mut v = Vec::new();
    for (j, o) in g.worms.iter().enumerate() {
        if j == i || !o.alive {
            continue;
        }
        for d in 1..12 {
            let x = o.x + o.ang.cos() * d as f32;
            let y = o.y + o.ang.sin() * d as f32;
            v.push((x.floor() as i32, y.floor() as i32));
        }
    }
    v
}

/// Follows a plan ahead: ticks lived (up to `reach`), free dots around the
/// end, and how much it likes the power-ups it passes.
fn run(g: &Game, i: usize, s: i8, hold: u32, reach: u32, danger: &[(i32, i32)]) -> (u32, u32, i32) {
    let w = &g.worms[i];
    let v = w.speed(g.base_speed());
    let square = w.has(Fx::Square);
    let ghost = w.fx_left(Fx::Ghost);
    let wrap = g.wrap_t;
    let (mut x, mut y, mut a) = (w.x, w.y, w.ang);
    let mut cell = w.cell;
    let mut prize = 0;
    let mut trail: Vec<(i32, i32)> = Vec::new();
    for t in 0..reach {
        if t < hold {
            if square {
                if t == 0 {
                    a += s as f32 * FRAC_PI_2;
                }
            } else {
                a += s as f32 * TURN * DT;
            }
        }
        x += a.cos() * v * DT;
        y += a.sin() * v * DT;
        let secs = t as f32 * DT;
        if secs < wrap {
            x = x.rem_euclid(g.w as f32);
            y = y.rem_euclid(g.h as f32);
        }
        let c = (x.floor() as i32, y.floor() as i32);
        if c != cell {
            if c.0 < 0 || c.1 < 0 || c.0 >= g.w || c.1 >= g.h {
                return (t, 0, prize);
            }
            let ghostly = secs < ghost;
            let hit = !ghostly && (g.at(c.0, c.1).unwrap_or(1) != 0 || trail.contains(&c) || danger.contains(&c));
            // a diagonal step passes a corner dot too
            let corner = (c.0, cell.1);
            let hit = hit || (!ghostly && c.0 != cell.0 && c.1 != cell.1 && g.at(corner.0, corner.1).unwrap_or(0) != 0);
            if hit {
                return (t, 0, prize);
            }
            if trail.len() > 6 {
                trail.remove(0);
            }
            trail.push(cell);
            cell = c;
        }
        for d in &g.drops {
            if (d.x - x).hypot(d.y - y) < 3.0 {
                prize += match (d.item.who(), d.item) {
                    (_, Item::Wipe) => 60,
                    (Who::Them, _) => 80,
                    (_, Item::MeSlow) => 30,
                    (_, Item::MeGhost) => 70,
                    (_, Item::Wrap) => 20,
                    _ => -40,
                };
            }
        }
    }
    let mut room = 0;
    for dy in (-8..=8).step_by(2) {
        for dx in (-8..=8).step_by(2) {
            if g.at(cell.0 + dx, cell.1 + dy) == Some(0) {
                room += 1;
            }
        }
    }
    (reach, room, prize)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::Phase;

    #[test]
    fn computers_outlast_a_line_that_never_turns() {
        // six computers on a small field: the round must end, and they
        // should live well past the time a straight line hits a wall
        let mut g = Game::new(150, 100, &[0; 6], true, 1.0, 11);
        let mut brains = vec![Brain::default(); 6];
        let mut ticks = 0u32;
        while !matches!(g.phase, Phase::Over(..)) && ticks < 60 * 240 {
            let s: Vec<i8> = (0..6).map(|i| steer(&g, i, Level::ALL[i % 3], &mut brains[i], i as u64)).collect();
            g.step(&s);
            ticks += 1;
        }
        assert!(matches!(g.phase, Phase::Over(..)));
        assert!(ticks > 60 * 8, "over after {ticks} ticks");
    }
}
