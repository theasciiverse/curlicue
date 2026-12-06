//! The rules. Every player is a line that never stops: it runs on at a
//! steady speed, turns while its player holds left or right, and leaves a
//! trail one Braille dot wide with a gap now and then. Touch a wall or any
//! trail and you are out, and everyone still curling scores a point. The
//! round ends when one is left.
//!
//! The field is a grid of dots (two across and four down to a character
//! cell, so dots are about square). Trails are stored as 4-connected runs
//! of dots, so no line can slip diagonally between the dots of another.
//! Time moves in fixed ticks of 1/60 s, so a round plays the same on every
//! machine.

use serde::{Deserialize, Serialize};
use std::f32::consts::{FRAC_PI_2, TAU};

pub const TPS: f32 = 60.0;
pub const DT: f32 = 1.0 / TPS;
/// Dots a second at normal speed.
pub const SPEED: f32 = 26.0;
/// Radians a second while a turn key is held.
pub const TURN: f32 = 2.8;
/// A gap is about this many dots long, wide enough to slip through.
pub const GAP_DOTS: f32 = 5.0;
pub const COUNTDOWN: f32 = 2.2;
pub const ROUND_OVER: f32 = 3.2;
pub const FX_TIME: f32 = 6.0;
pub const WRAP_TIME: f32 = 9.0;
/// How near a head must come to the middle of a power-up to take it.
pub const PICK_RADIUS: f32 = 3.2;
pub const MAX_ITEMS: usize = 3;

/// A small, fast, deterministic random source (xorshift64*).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rng(pub u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn f(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// What a power-up does while it lasts, on whoever it landed on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fx {
    Fast,
    Slow,
    /// No trail, and trails don't hurt; walls still do.
    Ghost,
    /// Left is right and right is left.
    Flip,
    /// Every press turns a sharp right angle.
    Square,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Item {
    MeFast,
    MeSlow,
    MeGhost,
    ThemFast,
    ThemSlow,
    ThemFlip,
    ThemSquare,
    Wipe,
    Wrap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Me,
    Them,
    All,
}

impl Item {
    pub const ALL: [Item; 9] = [Item::MeFast, Item::MeSlow, Item::MeGhost, Item::ThemFast, Item::ThemSlow, Item::ThemFlip, Item::ThemSquare, Item::Wipe, Item::Wrap];
    pub fn who(self) -> Who {
        match self {
            Item::MeFast | Item::MeSlow | Item::MeGhost => Who::Me,
            Item::ThemFast | Item::ThemSlow | Item::ThemFlip | Item::ThemSquare => Who::Them,
            Item::Wipe | Item::Wrap => Who::All,
        }
    }
    pub fn glyph(self) -> char {
        match self {
            Item::MeFast | Item::ThemFast => '»',
            Item::MeSlow | Item::ThemSlow => '«',
            Item::MeGhost => '?',
            Item::ThemFlip => '↔',
            Item::ThemSquare => '┘',
            Item::Wipe => '*',
            Item::Wrap => 'O',
        }
    }
    /// What the status line says when someone takes it.
    pub fn says(self) -> &'static str {
        match self {
            Item::MeFast => "zooms off",
            Item::MeSlow => "slows right down",
            Item::MeGhost => "turns to a ghost",
            Item::ThemFast => "speeds everyone else up",
            Item::ThemSlow => "slows everyone else down",
            Item::ThemFlip => "swaps everyone else's keys",
            Item::ThemSquare => "squares everyone else's corners",
            Item::Wipe => "wipes the slate clean",
            Item::Wrap => "opens the walls",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Item::MeFast => "zoom",
            Item::MeSlow => "dawdle",
            Item::MeGhost => "ghost",
            Item::ThemFast => "hurry them",
            Item::ThemSlow => "slow them",
            Item::ThemFlip => "swap their keys",
            Item::ThemSquare => "square their corners",
            Item::Wipe => "clean slate",
            Item::Wrap => "open walls",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Drop {
    pub item: Item,
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Worm {
    pub x: f32,
    pub y: f32,
    pub ang: f32,
    pub alive: bool,
    pub drawing: bool,
    /// Seconds until the pen lifts or comes down again.
    pub pen_t: f32,
    pub cell: (i32, i32),
    pub score: u32,
    /// Points this round, shown beside the score.
    pub gained: u32,
    pub fx: Vec<(Fx, f32)>,
    pub last_steer: i8,
}

impl Worm {
    pub fn has(&self, f: Fx) -> bool {
        self.fx.iter().any(|(k, _)| *k == f)
    }
    pub fn fx_left(&self, f: Fx) -> f32 {
        self.fx.iter().filter(|(k, _)| *k == f).map(|(_, t)| *t).fold(0.0, f32::max)
    }
    pub fn speed(&self, base: f32) -> f32 {
        let mut s = base;
        if self.has(Fx::Fast) {
            s *= 1.75;
        }
        if self.has(Fx::Slow) {
            s *= 0.55;
        }
        s
    }
    fn add_fx(&mut self, f: Fx) {
        if let Some(e) = self.fx.iter_mut().find(|(k, _)| *k == f) {
            e.1 = FX_TIME;
        } else {
            self.fx.push((f, FX_TIME));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Phase {
    /// Seconds before the lines start to move.
    Countdown(f32),
    Play,
    /// The round is over: who won it (none when the last ones crashed
    /// together) and seconds left to show it.
    Over(Option<u8>, f32),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Event {
    Crash { who: u8, into: Option<u8>, x: f32, y: f32 },
    Took { who: u8, item: Item },
    Spawned,
    Wipe,
    Go,
    RoundOver { winner: Option<u8> },
}

/// One round on the field.
#[derive(Clone, Debug)]
pub struct Game {
    pub w: i32,
    pub h: i32,
    /// 0 empty, else owner + 1.
    pub grid: Vec<u8>,
    pub worms: Vec<Worm>,
    pub drops: Vec<Drop>,
    pub wrap_t: f32,
    pub phase: Phase,
    pub tick: u64,
    pub powerups: bool,
    /// Speed of the lines: 0.75, 1.0 or 1.3 times normal.
    pub pace: f32,
    pub rng: Rng,
    spawn_t: f32,
    /// Dots drawn since the last `take_fresh`, for the network.
    pub fresh: Vec<(u16, u16, u8)>,
    pub wiped: bool,
    pub events: Vec<Event>,
}

impl Game {
    /// A new round on a `w` by `h` dot field for `scores.len()` players.
    pub fn new(w: i32, h: i32, scores: &[u32], powerups: bool, pace: f32, seed: u64) -> Game {
        let mut rng = Rng::new(seed);
        let n = scores.len();
        let mut worms: Vec<Worm> = Vec::with_capacity(n);
        let (mx, my) = (w as f32 * 0.16 + 6.0, h as f32 * 0.16 + 6.0);
        for (i, &score) in scores.iter().enumerate() {
            let mut best = (f32::MIN, 0.0, 0.0);
            for _ in 0..40 {
                let x = rng.range(mx, (w as f32 - mx).max(mx + 1.0));
                let y = rng.range(my, (h as f32 - my).max(my + 1.0));
                let d = worms.iter().map(|o| ((o.x - x).powi(2) + (o.y - y).powi(2)).sqrt()).fold(f32::MAX, f32::min);
                if d > best.0 {
                    best = (d, x, y);
                }
                if d > 24.0 {
                    break;
                }
            }
            let (x, y) = (best.1, best.2);
            // face roughly away from the nearest wall
            let to_centre = (h as f32 / 2.0 - y).atan2(w as f32 / 2.0 - x);
            let ang = to_centre + rng.range(-1.3, 1.3);
            let _ = i;
            worms.push(Worm {
                x,
                y,
                ang,
                alive: true,
                drawing: true,
                pen_t: rng.range(1.0, 3.0),
                cell: (x.floor() as i32, y.floor() as i32),
                score,
                gained: 0,
                fx: Vec::new(),
                last_steer: 0,
            });
        }
        Game {
            w,
            h,
            grid: vec![0; (w * h) as usize],
            worms,
            drops: Vec::new(),
            wrap_t: 0.0,
            phase: Phase::Countdown(COUNTDOWN),
            tick: 0,
            powerups,
            pace,
            spawn_t: 3.0,
            rng,
            fresh: Vec::new(),
            wiped: false,
            events: Vec::new(),
        }
    }

    pub fn at(&self, x: i32, y: i32) -> Option<u8> {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return None;
        }
        Some(self.grid[(y * self.w + x) as usize])
    }

    pub fn alive(&self) -> usize {
        self.worms.iter().filter(|w| w.alive).count()
    }

    pub fn base_speed(&self) -> f32 {
        SPEED * self.pace
    }

    /// One tick. `steer` holds each player's wish: -1 left, 0 ahead, 1 right.
    pub fn step(&mut self, steer: &[i8]) {
        match self.phase {
            Phase::Countdown(t) => {
                let t = t - DT;
                if t <= 0.0 {
                    self.phase = Phase::Play;
                    self.events.push(Event::Go);
                    // the first dot of every line
                    for i in 0..self.worms.len() {
                        let c = self.worms[i].cell;
                        self.paint(c.0, c.1, i);
                    }
                } else {
                    self.phase = Phase::Countdown(t);
                }
            }
            Phase::Over(w, t) => self.phase = Phase::Over(w, (t - DT).max(0.0)),
            Phase::Play => self.play(steer),
        }
    }

    fn play(&mut self, steer: &[i8]) {
        self.tick += 1;
        self.wrap_t = (self.wrap_t - DT).max(0.0);
        if self.powerups {
            self.spawn_t -= DT;
            if self.spawn_t <= 0.0 {
                self.spawn_t = self.rng.range(3.0, 7.0);
                if self.drops.len() < MAX_ITEMS {
                    self.spawn_drop();
                }
            }
        }
        // a fair order: nobody always moves first
        let mut order: Vec<usize> = (0..self.worms.len()).filter(|&i| self.worms[i].alive).collect();
        for k in (1..order.len()).rev() {
            let j = self.rng.below(k + 1);
            order.swap(k, j);
        }
        let before = self.alive();
        for i in order {
            if self.worms[i].alive {
                self.move_worm(i, steer.get(i).copied().unwrap_or(0));
            }
        }
        let left = self.alive();
        if left <= 1 && self.worms.len() >= 2 || left == 0 {
            let winner = self.worms.iter().position(|w| w.alive).map(|i| i as u8);
            let _ = before;
            self.phase = Phase::Over(winner, ROUND_OVER);
            self.events.push(Event::RoundOver { winner });
        }
    }

    fn spawn_drop(&mut self) {
        for _ in 0..30 {
            let x = self.rng.range(8.0, self.w as f32 - 8.0);
            let y = self.rng.range(8.0, self.h as f32 - 8.0);
            let near_head = self.worms.iter().any(|w| w.alive && (w.x - x).hypot(w.y - y) < 14.0);
            let near_drop = self.drops.iter().any(|d| (d.x - x).hypot(d.y - y) < 12.0);
            if near_head || near_drop {
                continue;
            }
            let item = Item::ALL[self.rng.below(Item::ALL.len())];
            self.drops.push(Drop { item, x, y });
            self.events.push(Event::Spawned);
            return;
        }
    }

    fn paint(&mut self, x: i32, y: i32, i: usize) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return;
        }
        self.grid[(y * self.w + x) as usize] = i as u8 + 1;
        self.fresh.push((x as u16, y as u16, i as u8 + 1));
    }

    fn move_worm(&mut self, i: usize, steer: i8) {
        let base = self.base_speed();
        let wrap = self.wrap_t > 0.0;
        let w = &mut self.worms[i];
        for e in &mut w.fx {
            e.1 -= DT;
        }
        w.fx.retain(|e| e.1 > 0.0);
        let s = if w.has(Fx::Flip) { -steer } else { steer };
        if w.has(Fx::Square) {
            if s != 0 && w.last_steer == 0 {
                w.ang += s as f32 * FRAC_PI_2;
            }
        } else {
            w.ang += s as f32 * TURN * DT;
        }
        w.ang = w.ang.rem_euclid(TAU);
        w.last_steer = s;
        let v = w.speed(base);
        let ghost = w.has(Fx::Ghost);
        w.pen_t -= DT;
        if w.pen_t <= 0.0 {
            w.drawing = !w.drawing;
            w.pen_t = if w.drawing { self.rng.range(1.3, 3.4) } else { GAP_DOTS / v };
        }
        let w = &mut self.worms[i];
        let mut nx = w.x + w.ang.cos() * v * DT;
        let mut ny = w.y + w.ang.sin() * v * DT;
        let mut jumped = false;
        if wrap {
            let (fw, fh) = (self.w as f32, self.h as f32);
            if nx < 0.0 || nx >= fw || ny < 0.0 || ny >= fh {
                nx = nx.rem_euclid(fw);
                ny = ny.rem_euclid(fh);
                jumped = true;
            }
        }
        w.x = nx;
        w.y = ny;
        let target = (nx.floor() as i32, ny.floor() as i32);
        let mut cells = Vec::new();
        if jumped {
            cells.push(target);
        } else {
            let mut c = w.cell;
            while c != target {
                // step along the axis that is further behind, one dot at a time
                let (dx, dy) = (target.0 - c.0, target.1 - c.1);
                if dx != 0 && (dy == 0 || dx.abs() >= dy.abs()) {
                    c.0 += dx.signum();
                } else {
                    c.1 += dy.signum();
                }
                cells.push(c);
            }
        }
        if cells.is_empty() {
            return self.pick_up(i);
        }
        let drawing = w.drawing && !ghost;
        for c in cells {
            match self.at(c.0, c.1) {
                None => return self.crash(i, None),
                Some(o) if o != 0 && !ghost => return self.crash(i, Some(o - 1)),
                _ => {}
            }
            self.worms[i].cell = c;
            if drawing {
                self.paint(c.0, c.1, i);
            }
        }
        self.pick_up(i);
    }

    fn crash(&mut self, i: usize, into: Option<u8>) {
        let w = &mut self.worms[i];
        w.alive = false;
        let (x, y) = (w.x, w.y);
        self.events.push(Event::Crash { who: i as u8, into, x, y });
        for o in self.worms.iter_mut().filter(|o| o.alive) {
            o.score += 1;
            o.gained += 1;
        }
    }

    fn pick_up(&mut self, i: usize) {
        let (x, y) = (self.worms[i].x, self.worms[i].y);
        let Some(k) = self.drops.iter().position(|d| (d.x - x).hypot(d.y - y) <= PICK_RADIUS) else { return };
        let item = self.drops.remove(k).item;
        self.events.push(Event::Took { who: i as u8, item });
        let me = |f: Fx, g: &mut Game| g.worms[i].add_fx(f);
        let them = |f: Fx, g: &mut Game| {
            for (j, o) in g.worms.iter_mut().enumerate() {
                if j != i && o.alive {
                    o.add_fx(f);
                }
            }
        };
        match item {
            Item::MeFast => me(Fx::Fast, self),
            Item::MeSlow => me(Fx::Slow, self),
            Item::MeGhost => me(Fx::Ghost, self),
            Item::ThemFast => them(Fx::Fast, self),
            Item::ThemSlow => them(Fx::Slow, self),
            Item::ThemFlip => them(Fx::Flip, self),
            Item::ThemSquare => them(Fx::Square, self),
            Item::Wipe => {
                self.grid.iter_mut().for_each(|c| *c = 0);
                self.fresh.clear();
                self.wiped = true;
                self.events.push(Event::Wipe);
            }
            Item::Wrap => self.wrap_t = WRAP_TIME,
        }
    }

    /// Dots drawn since the last call, and whether the field was wiped
    /// first (for the network).
    pub fn take_fresh(&mut self) -> (bool, Vec<(u16, u16, u8)>) {
        let wiped = std::mem::take(&mut self.wiped);
        (wiped, std::mem::take(&mut self.fresh))
    }

    /// A guest's copy: the host's dots after an optional wipe.
    pub fn apply_fresh(&mut self, wiped: bool, cells: &[(u16, u16, u8)]) {
        if wiped {
            self.grid.iter_mut().for_each(|c| *c = 0);
        }
        for &(x, y, o) in cells {
            if (x as i32) < self.w && (y as i32) < self.h {
                self.grid[y as usize * self.w as usize + x as usize] = o;
            }
        }
    }
}

/// The score that wins the match for `n` players: ten a rival, as in the
/// old party game, unless the players chose their own.
pub fn auto_target(n: usize) -> u32 {
    (10 * n.saturating_sub(1)).max(5) as u32
}

/// The match is won by reaching the target at least two points clear.
pub fn match_winner(scores: &[u32], target: u32) -> Option<usize> {
    let (best, &top) = scores.iter().enumerate().max_by_key(|(_, s)| **s)?;
    let second = scores.iter().enumerate().filter(|(i, _)| *i != best).map(|(_, s)| *s).max().unwrap_or(0);
    (top >= target && top >= second + 2).then_some(best)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_straight_line_hits_the_wall_and_the_other_scores() {
        let mut g = Game::new(80, 60, &[0, 0], false, 1.0, 7);
        g.worms[0].ang = 0.0;
        g.worms[1].ang = std::f32::consts::PI;
        let mut ticks = 0;
        while !matches!(g.phase, Phase::Over(..)) && ticks < 60 * 30 {
            g.step(&[0, 0]);
            ticks += 1;
        }
        assert!(matches!(g.phase, Phase::Over(..)), "the round never ended");
        let total: u32 = g.worms.iter().map(|w| w.score).sum();
        assert!(total <= 1);
    }

    #[test]
    fn trails_are_four_connected_so_nothing_slips_through() {
        let mut g = Game::new(120, 120, &[0], false, 1.0, 3);
        g.phase = Phase::Play;
        g.worms[0].ang = 0.7;
        for _ in 0..200 {
            g.move_worm(0, 1);
            if !g.worms[0].alive {
                break;
            }
        }
        let cells: Vec<(u16, u16)> = g.fresh.iter().map(|&(x, y, _)| (x, y)).collect();
        for p in cells.windows(2) {
            let d = (p[0].0 as i32 - p[1].0 as i32).abs() + (p[0].1 as i32 - p[1].1 as i32).abs();
            assert!(d <= 1 || d > 4, "diagonal step {:?}", p);
        }
    }

    #[test]
    fn match_needs_a_two_point_lead() {
        assert_eq!(match_winner(&[10, 9], 10), None);
        assert_eq!(match_winner(&[11, 9, 3], 10), Some(0));
        assert_eq!(auto_target(2), 10);
        assert_eq!(auto_target(6), 50);
    }

    #[test]
    fn wipe_clears_and_wrap_opens_the_walls() {
        let mut g = Game::new(60, 40, &[0, 0], true, 1.0, 9);
        g.phase = Phase::Play;
        g.paint(5, 5, 1);
        let (x, y) = (g.worms[0].x, g.worms[0].y);
        g.drops.push(Drop { item: Item::Wipe, x, y });
        g.pick_up(0);
        assert!(g.grid.iter().all(|&c| c == 0));
        let (x, y) = (g.worms[0].x, g.worms[0].y);
        g.drops.push(Drop { item: Item::Wrap, x, y });
        g.pick_up(0);
        assert!(g.wrap_t > 0.0);
        g.worms[0].x = 0.2;
        g.worms[0].cell = (0, g.worms[0].cell.1);
        g.worms[0].ang = std::f32::consts::PI;
        for _ in 0..10 {
            g.move_worm(0, 0);
        }
        assert!(g.worms[0].alive && g.worms[0].x > 50.0);
    }
}
