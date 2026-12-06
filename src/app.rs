//! Screens and the match: the title, the setup (which is also the host's
//! lobby), the rounds themselves, the champion, and the guest's side of a
//! game on the local network.
//!
//! Steering. Where the terminal says when a key is let go, a line turns
//! while its key is held. Where it does not, it steers by taps: tap left
//! and it curls left until you tap right, which straightens it (tap right
//! again to curl right). Holding a key still works there, since a held key
//! only repeats itself.

use crate::ai::{self, Brain, Level};
use crate::audio::{Audio, Sfx};
use crate::curve::{self, DT, Event, Game, Phase};
use crate::input::{Ev, Press};
use crate::lan;
use crate::net::{self, ClientId, Cmd, Evt, Net};
use crate::proto::{Msg, Seat};
use crate::store::Kv;
use ratatui::crossterm::event::{KeyCode, KeyModifiers};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

pub const SLOTS: usize = 6;
pub const COLOR_NAMES: [&str; SLOTS] = ["Red", "Green", "Blue", "Yellow", "Pink", "Cyan"];
/// Key pairs that sit apart and stay put on QWERTY, QWERTZ and AZERTY.
pub const DEFAULT_KEYS: [(KeyCode, KeyCode); SLOTS] = [
    (KeyCode::Left, KeyCode::Right),
    (KeyCode::Char('x'), KeyCode::Char('c')),
    (KeyCode::Char('o'), KeyCode::Char('p')),
    (KeyCode::Char('b'), KeyCode::Char('n')),
    (KeyCode::Char('r'), KeyCode::Char('t')),
    (KeyCode::Char('k'), KeyCode::Char('l')),
];
const PING: Duration = Duration::from_secs(2);
/// The panel beside the field.
pub const PANEL: u16 = 24;
pub const TARGETS: [u32; 12] = [0, 3, 5, 10, 15, 20, 25, 30, 40, 50, 75, 100];
pub const PACES: [(f32, &str); 3] = [(0.75, "gentle"), (1.0, "normal"), (1.3, "brisk")];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Keys,
    Pad(usize),
    Computer(Level),
    /// A seat for a LAN guest; `Some` once someone sits in it.
    Remote(Option<ClientId>),
    Off,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Steering {
    Auto,
    Hold,
    Tap,
}

impl Steering {
    pub fn name(self) -> &'static str {
        match self {
            Steering::Auto => "auto",
            Steering::Hold => "hold keys",
            Steering::Tap => "tap keys",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Player {
    pub kind: Kind,
    pub keys: (KeyCode, KeyCode),
    /// The name a LAN guest gave.
    pub guest: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Title,
    Setup,
    Browse,
    /// A guest waiting in the host's lobby.
    Lobby,
    Play,
    Results,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Overlay {
    None,
    Help,
    Menu,
}

pub enum Role {
    Local,
    Host { ticket: Option<String> },
    Guest { seat: Option<u8> },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Start {
    Title,
    Play,
    Demo,
    Host,
    Browse,
    Join,
}

/// The match under way.
pub struct Match {
    pub game: Game,
    pub round: u32,
    pub target: u32,
    pub seats: Vec<Seat>,
    /// The slot each line of the game belongs to.
    pub slot_of: Vec<usize>,
    pub champion: Option<u8>,
}

pub const TITLE_ITEMS: [&str; 6] = ["Play", "Host a game on the local network", "Join a game on the local network", "Watch the computers", "How to play", "Quit"];
/// Setup rows after the six seats.
pub const SETUP_ROWS: [&str; 5] = ["First to", "Power-ups", "Pace", "Steering", "Start"];

pub struct App {
    pub screen: Screen,
    pub overlay: Overlay,
    pub title_sel: usize,
    pub setup_sel: usize,
    pub menu_sel: usize,
    pub players: Vec<Player>,
    pub target: u32,
    pub powerups: bool,
    pub pace: usize,
    pub steering: Steering,
    /// True once the terminal is known to report key releases.
    pub releases: bool,
    pub m: Option<Match>,
    brains: Vec<Brain>,
    acc: f32,
    last: Instant,
    pub paused: bool,
    pub ticker: Vec<(String, Option<u8>)>,
    pub msg: String,
    pub role: Role,
    net: Option<Net>,
    pub listener: Option<lan::Listener>,
    pub ticket: String,
    pub browse_sel: usize,
    pub lobby: Option<(Vec<Seat>, u32, bool)>,
    pub demo: bool,
    pub exit: bool,
    pub audio: Audio,
    seed: u64,
    last_ping: Instant,
    /// The terminal's size, kept by the renderer, for the field.
    pub term: (u16, u16),
    held: HashSet<KeyCode>,
    taps: [i8; SLOTS],
    pad_steer: HashMap<usize, i8>,
    remote_steer: HashMap<ClientId, i8>,
    my_steer: i8,
    /// Binding keys for a seat: the seat and the left key once pressed.
    pub binding: Option<(usize, Option<KeyCode>)>,
    sent_tick: u64,
    pending_events: Vec<Event>,
    demo_wait: Option<Instant>,
    pub my_name: String,
    pub pad_count: usize,
    pub title_t: f32,
}

pub fn version_string() -> String {
    format!("Curlicue {}", env!("CARGO_PKG_VERSION"))
}

pub fn clean_name(s: &str) -> String {
    let t: String = s.chars().filter(|c| !c.is_control() && *c != '|').take(14).collect();
    t.trim().to_string()
}

fn login_name() -> String {
    let n = std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_default();
    let n = clean_name(&n);
    if n.is_empty() || n == "root" { "Player".into() } else { n }
}

/// Lower case letters, so Shift or Caps Lock never loses a line.
fn norm(k: KeyCode) -> KeyCode {
    match k {
        KeyCode::Char(c) => KeyCode::Char(c.to_ascii_lowercase()),
        k => k,
    }
}

pub fn key_name(k: KeyCode) -> String {
    match k {
        KeyCode::Left => "←".into(),
        KeyCode::Right => "→".into(),
        KeyCode::Up => "↑".into(),
        KeyCode::Down => "↓".into(),
        KeyCode::Char(c) => c.to_ascii_uppercase().to_string(),
        KeyCode::F(n) => format!("F{n}"),
        k => format!("{k:?}"),
    }
}

fn key_save(k: KeyCode) -> String {
    match k {
        KeyCode::Left => "left".into(),
        KeyCode::Right => "right".into(),
        KeyCode::Up => "up".into(),
        KeyCode::Down => "down".into(),
        KeyCode::Home => "home".into(),
        KeyCode::End => "end".into(),
        KeyCode::PageUp => "pageup".into(),
        KeyCode::PageDown => "pagedown".into(),
        KeyCode::Insert => "insert".into(),
        KeyCode::Delete => "delete".into(),
        KeyCode::Char(c) => format!("char:{c}"),
        _ => String::new(),
    }
}

fn key_load(s: &str) -> Option<KeyCode> {
    Some(match s {
        "left" => KeyCode::Left,
        "right" => KeyCode::Right,
        "up" => KeyCode::Up,
        "down" => KeyCode::Down,
        "home" => KeyCode::Home,
        "end" => KeyCode::End,
        "pageup" => KeyCode::PageUp,
        "pagedown" => KeyCode::PageDown,
        "insert" => KeyCode::Insert,
        "delete" => KeyCode::Delete,
        s => KeyCode::Char(s.strip_prefix("char:")?.chars().next()?),
    })
}

/// A key that can steer: not one the game itself needs.
fn bindable(k: KeyCode) -> bool {
    match k {
        KeyCode::Char(c) => c != ' ' && c != '?',
        KeyCode::Left | KeyCode::Right | KeyCode::Up | KeyCode::Down | KeyCode::Home | KeyCode::End | KeyCode::PageUp | KeyCode::PageDown | KeyCode::Insert | KeyCode::Delete => true,
        _ => false,
    }
}

impl App {
    pub fn new(start: Start, audio: Audio, ticket: Option<String>, seed: u64, steering: Option<Steering>, releases: bool) -> App {
        let kv = Kv::load("settings.txt");
        let mut players: Vec<Player> = (0..SLOTS)
            .map(|i| Player { kind: if i == 0 { Kind::Keys } else if i == 1 { Kind::Computer(Level::Normal) } else { Kind::Off }, keys: DEFAULT_KEYS[i], guest: String::new() })
            .collect();
        for (i, p) in players.iter_mut().enumerate() {
            if let Some(k) = kv.get(&format!("seat{i}")) {
                p.kind = match k {
                    "keys" => Kind::Keys,
                    "easy" => Kind::Computer(Level::Easy),
                    "normal" => Kind::Computer(Level::Normal),
                    "hard" => Kind::Computer(Level::Hard),
                    _ => Kind::Off,
                };
            }
            if let Some((l, r)) = kv.get(&format!("keys{i}")).and_then(|v| v.split_once(' ')).and_then(|(l, r)| Some((key_load(l)?, key_load(r)?))) {
                p.keys = (l, r);
            }
        }
        let saved_steering = match kv.get("steering") {
            Some("hold") => Steering::Hold,
            Some("tap") => Steering::Tap,
            _ => Steering::Auto,
        };
        let mut app = App {
            screen: Screen::Title,
            overlay: Overlay::None,
            title_sel: 0,
            setup_sel: SLOTS + SETUP_ROWS.len() - 1,
            menu_sel: 0,
            players,
            target: kv.get("target").and_then(|v| v.parse().ok()).filter(|t| TARGETS.contains(t)).unwrap_or(0),
            powerups: kv.get("powerups") != Some("off"),
            pace: kv.get("pace").and_then(|v| PACES.iter().position(|p| p.1 == v)).unwrap_or(1),
            steering: steering.unwrap_or(saved_steering),
            releases,
            m: None,
            brains: vec![Brain::default(); SLOTS],
            acc: 0.0,
            last: Instant::now(),
            paused: false,
            ticker: Vec::new(),
            msg: String::new(),
            role: Role::Local,
            net: None,
            listener: None,
            ticket: String::new(),
            browse_sel: 0,
            lobby: None,
            demo: false,
            exit: false,
            audio,
            seed,
            last_ping: Instant::now(),
            term: (100, 30),
            held: HashSet::new(),
            taps: [0; SLOTS],
            pad_steer: HashMap::new(),
            remote_steer: HashMap::new(),
            my_steer: 0,
            binding: None,
            sent_tick: 0,
            pending_events: Vec::new(),
            demo_wait: None,
            my_name: clean_name(&kv.get("name").map(String::from).unwrap_or_else(login_name)),
            pad_count: 0,
            title_t: 0.0,
        };
        if app.players.iter().filter(|p| p.kind != Kind::Off).count() < 2 {
            app.players[1].kind = Kind::Computer(Level::Normal);
        }
        match start {
            Start::Title => {}
            Start::Play => app.start_match(),
            Start::Demo => app.start_demo(),
            Start::Host => app.host(),
            Start::Browse => app.browse(),
            Start::Join => {
                if let Some(t) = ticket {
                    app.ticket = t;
                    app.join_ticket();
                }
            }
        }
        app
    }

    pub fn save_settings(&self) {
        if self.demo {
            return;
        }
        let mut kv = Kv::default();
        for (i, p) in self.players.iter().enumerate() {
            let k = match p.kind {
                Kind::Keys | Kind::Pad(_) => "keys",
                Kind::Computer(l) => l.name(),
                _ => "off",
            };
            kv.set(&format!("seat{i}"), k);
            kv.set(&format!("keys{i}"), format!("{} {}", key_save(p.keys.0), key_save(p.keys.1)));
        }
        kv.set("target", self.target);
        kv.set("powerups", if self.powerups { "on" } else { "off" });
        kv.set("pace", PACES[self.pace].1);
        kv.set("steering", match self.steering {
            Steering::Auto => "auto",
            Steering::Hold => "hold",
            Steering::Tap => "tap",
        });
        kv.set("name", &self.my_name);
        kv.save("settings.txt", "Curlicue settings");
    }

    /// Whether keys steer while held (else by taps).
    pub fn holding(&self) -> bool {
        match self.steering {
            Steering::Hold => true,
            Steering::Tap => false,
            Steering::Auto => self.releases,
        }
    }

    pub fn hosting(&self) -> bool {
        matches!(self.role, Role::Host { .. })
    }

    pub fn guest(&self) -> bool {
        matches!(self.role, Role::Guest { .. })
    }

    pub fn say(&mut self, m: impl Into<String>) {
        self.msg = m.into();
        if !self.msg.is_empty() {
            log::info!("say: {}", self.msg);
        }
    }

    fn tick_msg(&mut self, s: String, color: Option<u8>) {
        log::info!("ticker: {s}");
        self.ticker.push((s, color));
        if self.ticker.len() > 4 {
            self.ticker.remove(0);
        }
    }

    pub fn active(&self) -> Vec<usize> {
        (0..SLOTS).filter(|&i| self.players[i].kind != Kind::Off).collect()
    }

    pub fn seat_name(&self, i: usize) -> String {
        match self.players[i].kind {
            Kind::Remote(Some(_)) if !self.players[i].guest.is_empty() => self.players[i].guest.clone(),
            _ => COLOR_NAMES[i].to_string(),
        }
    }

    pub fn kind_label(&self, i: usize) -> String {
        let p = &self.players[i];
        match p.kind {
            Kind::Keys => format!("keys {} {}", key_name(p.keys.0), key_name(p.keys.1)),
            Kind::Pad(n) => format!("gamepad {}", n + 1),
            Kind::Computer(l) => format!("computer, {}", l.name()),
            Kind::Remote(None) => "open seat (network)".into(),
            Kind::Remote(Some(_)) => format!("{} on the network", p.guest),
            Kind::Off => "off".into(),
        }
    }

    fn seats_for(&self, client: Option<ClientId>) -> Vec<Seat> {
        self.active()
            .into_iter()
            .map(|i| Seat {
                name: self.seat_name(i),
                color: i as u8,
                what: match self.players[i].kind {
                    Kind::Remote(Some(c)) if Some(c) == client => "you".into(),
                    Kind::Keys | Kind::Pad(_) => "host's keyboard".into(),
                    _ => self.kind_label(i),
                },
            })
            .collect()
    }

    /// The field in dots for this terminal: everything left of the panel.
    pub fn field_dots(&self) -> (i32, i32) {
        let (w, h) = self.term;
        let cw = w.saturating_sub(PANEL).clamp(30, 112) - 2;
        let ch = h.clamp(16, 46) - 2;
        (cw as i32 * 2, ch as i32 * 4)
    }

    fn next_seed(&mut self) -> u64 {
        self.seed = self.seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        self.seed >> 1
    }

    // ---- the match ----

    fn start_demo(&mut self) {
        self.demo = true;
        for (i, p) in self.players.iter_mut().enumerate() {
            p.kind = Kind::Computer(Level::ALL[(i + 1) % 3]);
        }
        self.powerups = true;
        self.target = 15;
        self.start_match();
    }

    pub fn start_match(&mut self) {
        let active = self.active();
        if active.len() < 2 {
            self.screen = Screen::Setup;
            self.say("Curlicue needs two lines or more: add a computer player.");
            return;
        }
        if self.players.iter().any(|p| p.kind == Kind::Remote(None)) {
            for p in &mut self.players {
                if p.kind == Kind::Remote(None) {
                    p.kind = Kind::Off;
                }
            }
            return self.start_match();
        }
        let target = if self.target == 0 { curve::auto_target(active.len()) } else { self.target };
        let seats = self.seats_for(None);
        log::info!("match: {} players, first to {target}, power-ups {}, pace {}", active.len(), self.powerups, PACES[self.pace].1);
        self.m = Some(Match { game: self.new_round_game(&vec![0; active.len()]), round: 1, target, seats, slot_of: active, champion: None });
        self.brains = vec![Brain::default(); SLOTS];
        self.screen = Screen::Play;
        self.overlay = Overlay::None;
        self.paused = false;
        self.ticker.clear();
        self.taps = [0; SLOTS];
        self.say("");
        self.send_round();
        self.send_beacon();
    }

    fn new_round_game(&mut self, scores: &[u32]) -> Game {
        let (w, h) = self.field_dots();
        let seed = self.next_seed();
        Game::new(w, h, scores, self.powerups, PACES[self.pace].0, seed)
    }

    fn next_round(&mut self) {
        let Some(m) = &self.m else { return };
        let scores: Vec<u32> = m.game.worms.iter().map(|w| w.score).collect();
        let g = self.new_round_game(&scores);
        let m = self.m.as_mut().unwrap();
        m.game = g;
        m.round += 1;
        log::info!("round {} scores {scores:?}", m.round);
        self.taps = [0; SLOTS];
        self.send_round();
    }

    /// Each line's steering this tick.
    fn steering_now(&mut self) -> Vec<i8> {
        let Some(m) = &self.m else { return Vec::new() };
        let mut out = Vec::with_capacity(m.slot_of.len());
        for (gi, &slot) in m.slot_of.iter().enumerate() {
            let p = &self.players[slot];
            let s = match p.kind {
                Kind::Keys => {
                    if self.holding() {
                        self.held.contains(&norm(p.keys.1)) as i8 - self.held.contains(&norm(p.keys.0)) as i8
                    } else {
                        self.taps[slot]
                    }
                }
                Kind::Pad(n) => self.pad_steer.get(&n).copied().unwrap_or(0),
                Kind::Computer(l) => {
                    let salt = slot as u64 * 977 + m.round as u64;
                    ai::steer(&m.game, gi, l, &mut self.brains[slot], salt)
                }
                Kind::Remote(Some(c)) => self.remote_steer.get(&c).copied().unwrap_or(0),
                _ => 0,
            };
            out.push(s);
        }
        out
    }

    fn react(&mut self, events: Vec<Event>) {
        let Some(m) = &self.m else { return };
        let names: Vec<String> = m.seats.iter().map(|s| s.name.clone()).collect();
        let colors: Vec<u8> = m.seats.iter().map(|s| s.color).collect();
        let n = |i: u8| names.get(i as usize).cloned().unwrap_or_default();
        let c = |i: u8| colors.get(i as usize).copied();
        for e in events {
            match e {
                Event::Go => self.audio.play(Sfx::Go),
                Event::Crash { who, into, .. } => {
                    self.audio.play(Sfx::Crash);
                    let how = match into {
                        None => "hit the wall".to_string(),
                        Some(o) if o == who => "ran into their own line".to_string(),
                        Some(o) => format!("ran into {}", n(o)),
                    };
                    self.tick_msg(format!("{} {how}", n(who)), c(who));
                }
                Event::Took { who, item } => {
                    self.audio.play(Sfx::Take);
                    self.tick_msg(format!("{} {}", n(who), item.says()), c(who));
                }
                Event::Spawned => self.audio.play(Sfx::Spawn),
                Event::Wipe => {}
                Event::RoundOver { winner } => {
                    self.audio.play(Sfx::Round);
                    match winner {
                        Some(w) => self.tick_msg(format!("{} takes the round", n(w)), c(w)),
                        None => self.tick_msg("Nobody is left standing".into(), None),
                    }
                }
            }
        }
    }

    fn run_game(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32().min(0.1);
        self.last = now;
        if self.screen != Screen::Play || self.paused || self.overlay != Overlay::None || self.m.is_none() {
            return;
        }
        let before = self.m.as_ref().map(|m| m.game.phase);
        self.acc += dt;
        let mut steps = 0;
        while self.acc >= DT && steps < 6 {
            self.acc -= DT;
            steps += 1;
            let steer = self.steering_now();
            let m = self.m.as_mut().unwrap();
            if let Phase::Countdown(t) = m.game.phase
                && (t / 0.7).ceil() != ((t - DT) / 0.7).ceil()
                && t - DT > 0.0
            {
                self.audio.play(Sfx::Beep);
            }
            let m = self.m.as_mut().unwrap();
            m.game.step(&steer);
            let ev = std::mem::take(&mut m.game.events);
            self.react(ev.clone());
            self.queue_events(ev);
            let m = self.m.as_mut().unwrap();
            if let Phase::Over(_, t) = m.game.phase
                && t <= 0.0
            {
                let scores: Vec<u32> = m.game.worms.iter().map(|w| w.score).collect();
                if let Some(w) = curve::match_winner(&scores, m.target) {
                    m.champion = Some(w as u8);
                    log::info!("champion {} with {scores:?}", m.seats[w].name);
                    self.audio.play(Sfx::Champion);
                    self.screen = Screen::Results;
                    if self.demo {
                        self.demo_wait = Some(Instant::now() + Duration::from_secs(6));
                    }
                    self.send_frame(true);
                    return;
                }
                self.next_round();
            }
        }
        if self.acc > DT * 6.0 {
            self.acc = 0.0;
        }
        if before != self.m.as_ref().map(|m| m.game.phase) {
            log::debug!("phase {:?}", self.m.as_ref().map(|m| m.game.phase));
        }
        // thirty frames a second to the guests
        if self.hosting()
            && let Some(m) = &self.m
            && m.game.tick != self.sent_tick
            && (m.game.tick % 2 == 0 || !matches!(m.game.phase, Phase::Play))
        {
            self.send_frame(false);
        }
    }

    pub fn tick(&mut self) {
        self.title_t += 0.016;
        self.poll_net();
        if self.guest() {
            self.last = Instant::now();
            return;
        }
        self.run_game();
        if let Some(t) = self.demo_wait
            && Instant::now() >= t
        {
            self.demo_wait = None;
            self.start_match();
        }
    }

    // ---- the network ----

    pub fn host(&mut self) {
        self.stop_net();
        self.role = Role::Host { ticket: None };
        self.net = Some(Net::host(self.my_name.clone()));
        if !self.players.iter().any(|p| matches!(p.kind, Kind::Remote(_))) {
            let free = (1..SLOTS).find(|&i| self.players[i].kind == Kind::Off).or_else(|| (1..SLOTS).find(|&i| matches!(self.players[i].kind, Kind::Computer(_))));
            if let Some(i) = free {
                self.players[i].kind = Kind::Remote(None);
            }
        }
        self.screen = Screen::Setup;
        self.setup_sel = 0;
        self.say("Hosting: players on your network see this game under Join. Tab shows an invite ticket.");
        self.send_lobby();
    }

    pub fn browse(&mut self) {
        self.stop_net();
        self.screen = Screen::Browse;
        self.browse_sel = 0;
        self.listener = match lan::Listener::start(lan::PORT) {
            Ok(l) => Some(l),
            Err(e) => {
                self.say(format!("Can't listen for games on the network ({e}); paste a ticket instead."));
                None
            }
        };
    }

    fn join(&mut self, addr: iroh::EndpointAddr) {
        self.listener = None;
        self.role = Role::Guest { seat: None };
        self.net = Some(Net::join(addr, self.my_name.clone()));
        self.lobby = None;
        self.m = None;
        self.screen = Screen::Lobby;
        self.say("Connecting...");
    }

    fn join_ticket(&mut self) {
        match net::decode_ticket(&self.ticket) {
            Ok(a) => self.join(a),
            Err(e) => self.say(e),
        }
    }

    pub fn stop_net(&mut self) {
        if self.net.take().is_some() {
            log::info!("network closed");
        }
        self.listener = None;
        self.role = Role::Local;
        for p in &mut self.players {
            if matches!(p.kind, Kind::Remote(_)) {
                p.kind = Kind::Off;
            }
        }
    }

    fn to_title(&mut self) {
        self.stop_net();
        if self.demo {
            self.demo = false;
            // the demo borrowed every seat: put the player's own back
            let kv = Kv::load("settings.txt");
            for (i, p) in self.players.iter_mut().enumerate() {
                p.kind = match kv.get(&format!("seat{i}")) {
                    Some("keys") => Kind::Keys,
                    Some("easy") => Kind::Computer(Level::Easy),
                    Some("normal") => Kind::Computer(Level::Normal),
                    Some("hard") => Kind::Computer(Level::Hard),
                    Some(_) => Kind::Off,
                    None if i == 0 => Kind::Keys,
                    None if i == 1 => Kind::Computer(Level::Normal),
                    None => Kind::Off,
                };
            }
            self.target = kv.get("target").and_then(|v| v.parse().ok()).unwrap_or(0);
            self.powerups = kv.get("powerups") != Some("off");
        }
        self.m = None;
        self.demo_wait = None;
        self.screen = Screen::Title;
        self.overlay = Overlay::None;
        self.msg.clear();
    }

    fn send(&self, c: Cmd) {
        if let Some(n) = &self.net {
            n.send(c);
        }
    }

    fn send_beacon(&self) {
        if !self.hosting() {
            return;
        }
        let players = 1 + self.players.iter().filter(|p| matches!(p.kind, Kind::Remote(Some(_)))).count();
        self.send(Cmd::Beacon { players: players as u8, in_game: matches!(self.screen, Screen::Play | Screen::Results) });
    }

    fn send_lobby(&self) {
        if !self.hosting() {
            return;
        }
        let target = if self.target == 0 { curve::auto_target(self.active().len()) } else { self.target };
        for p in &self.players {
            if let Kind::Remote(Some(c)) = p.kind {
                self.send(Cmd::SendTo(c, Msg::Lobby { seats: self.seats_for(Some(c)), target, powerups: self.powerups }));
            }
        }
        self.send_beacon();
    }

    fn send_round(&mut self) {
        if !self.hosting() {
            return;
        }
        let Some(m) = &mut self.m else { return };
        let _ = m.game.take_fresh();
        let (w, h, round, target) = (m.game.w, m.game.h, m.round, m.target);
        for p in &self.players {
            if let Kind::Remote(Some(c)) = p.kind {
                self.send(Cmd::SendTo(c, Msg::Round { w, h, round, target, seats: self.seats_for(Some(c)) }));
            }
        }
        self.pending_events.clear();
        self.send_frame(false);
    }

    fn queue_events(&mut self, ev: Vec<Event>) {
        if self.hosting() {
            self.pending_events.extend(ev);
        }
    }

    fn send_frame(&mut self, _final: bool) {
        if !self.hosting() {
            return;
        }
        let Some(m) = &mut self.m else { return };
        self.sent_tick = m.game.tick;
        let (wiped, cells) = m.game.take_fresh();
        let msg = Msg::Frame {
            phase: m.game.phase,
            worms: m.game.worms.clone(),
            drops: m.game.drops.clone(),
            wrap_t: m.game.wrap_t,
            wiped,
            cells,
            events: std::mem::take(&mut self.pending_events),
            champion: m.champion,
        };
        self.send(Cmd::Broadcast(msg));
    }

    fn poll_net(&mut self) {
        let mut evts = Vec::new();
        if let Some(n) = &self.net {
            while let Some(e) = n.poll() {
                evts.push(e);
            }
        }
        for e in evts {
            if !matches!(e, Evt::HostMsg(Msg::Frame { .. }) | Evt::ClientMsg { .. }) {
                log::debug!("net {e:?}");
            }
            self.on_net(e);
        }
        if self.net.is_some() && self.last_ping.elapsed() >= PING {
            self.last_ping = Instant::now();
            self.send(Cmd::Broadcast(Msg::Ping));
        }
    }

    fn on_net(&mut self, e: Evt) {
        match e {
            Evt::Hosting { id } => log::info!("hosting as {id}"),
            Evt::Ticket(t) => {
                if let Role::Host { ticket } = &mut self.role {
                    *ticket = Some(t);
                }
            }
            Evt::Connected => self.say("Connected. Waiting for the host..."),
            Evt::Failed(m) => {
                self.to_title();
                self.say(format!("Network: {m}"));
            }
            Evt::Disconnected => {
                self.to_title();
                self.say("The host has gone.");
            }
            Evt::ClientJoined { client, name } => {
                let name = clean_name(&name);
                if matches!(self.screen, Screen::Play | Screen::Results) {
                    self.send(Cmd::SendTo(client, Msg::Reject { reason: "a match is under way; try again when it ends".into() }));
                    self.send(Cmd::Kick(client));
                    return;
                }
                let Some(i) = self.players.iter().position(|p| p.kind == Kind::Remote(None)) else {
                    self.send(Cmd::SendTo(client, Msg::Reject { reason: "no open seat in this game".into() }));
                    self.send(Cmd::Kick(client));
                    return;
                };
                self.players[i].kind = Kind::Remote(Some(client));
                self.players[i].guest = if name.is_empty() { format!("Guest {}", i + 1) } else { name };
                self.send(Cmd::SendTo(client, Msg::Welcome { seat: i as u8 }));
                self.say(format!("{} took the {} line.", self.players[i].guest, COLOR_NAMES[i]));
                self.audio.play(Sfx::Select);
                self.send_lobby();
            }
            Evt::ClientLeft { client } => {
                if let Some(p) = self.players.iter_mut().find(|p| p.kind == Kind::Remote(Some(client))) {
                    let name = p.guest.clone();
                    // mid-match a computer takes over the line
                    p.kind = if self.m.is_some() { Kind::Computer(Level::Normal) } else { Kind::Remote(None) };
                    self.say(format!("{name} left."));
                }
                self.remote_steer.remove(&client);
                self.send_lobby();
            }
            Evt::ClientMsg { client, msg } => match msg {
                Msg::Steer { steer } => {
                    self.remote_steer.insert(client, steer.clamp(-1, 1));
                }
                Msg::Ping => {}
                other => log::warn!("unexpected from client {client}: {other:?}"),
            },
            Evt::HostMsg(m) => self.on_host(m),
        }
    }

    fn on_host(&mut self, msg: Msg) {
        match msg {
            Msg::Welcome { seat } => {
                self.role = Role::Guest { seat: Some(seat) };
                self.say(format!("You steer the {} line.", COLOR_NAMES[seat as usize % SLOTS]));
            }
            Msg::Lobby { seats, target, powerups } => {
                self.lobby = Some((seats, target, powerups));
                if self.screen != Screen::Lobby {
                    self.screen = Screen::Lobby;
                    self.m = None;
                }
            }
            Msg::Round { w, h, round, target, seats } => {
                let n = seats.len();
                let slot_of = seats.iter().map(|s| s.color as usize).collect();
                let game = Game::new(w, h, &vec![0; n], false, 1.0, 1);
                let champion = None;
                if round == 1 {
                    self.ticker.clear();
                }
                self.m = Some(Match { game, round, target, seats, slot_of, champion });
                self.screen = Screen::Play;
                self.overlay = Overlay::None;
                self.say("");
            }
            Msg::Frame { phase, worms, drops, wrap_t, wiped, cells, events, champion } => {
                let Some(m) = &mut self.m else { return };
                if let (Phase::Countdown(a), Phase::Countdown(b)) = (m.game.phase, phase)
                    && (a / 0.7).ceil() != (b / 0.7).ceil()
                {
                    self.audio.play(Sfx::Beep);
                }
                m.game.phase = phase;
                m.game.worms = worms;
                m.game.drops = drops;
                m.game.wrap_t = wrap_t;
                m.game.apply_fresh(wiped, &cells);
                let fresh_champion = champion.is_some() && m.champion.is_none();
                m.champion = champion;
                self.react(events);
                if fresh_champion {
                    self.audio.play(Sfx::Champion);
                    self.screen = Screen::Results;
                }
            }
            Msg::Reject { reason } => {
                self.to_title();
                self.say(format!("The host said no: {reason}"));
            }
            _ => {}
        }
    }

    // ---- input ----

    pub fn on_event(&mut self, ev: Ev) {
        // track held keys for steering, whatever the screen
        if let Ev::Key { code, press, .. } = &ev {
            match press {
                Press::Down | Press::Repeat => {
                    self.held.insert(norm(*code));
                }
                Press::Up => {
                    self.held.remove(&norm(*code));
                    if !self.releases {
                        log::info!("the terminal reports key releases: steering by holding");
                        self.releases = true;
                    }
                }
            }
        }
        if let Ev::Pad { pad, steer } = ev {
            self.pad_steer.insert(pad, steer);
            self.pad_count = self.pad_count.max(pad + 1);
            if self.guest() && self.screen == Screen::Play {
                self.send_steer(steer);
            }
            return;
        }
        let ev = match ev {
            Ev::Key { press: Press::Up, code, .. } => {
                if self.guest() && self.screen == Screen::Play && self.holding() {
                    self.guest_keys(code, false);
                }
                return;
            }
            e => e,
        };
        if let Ev::PadKey { pad, .. } = ev {
            self.pad_count = self.pad_count.max(pad + 1);
        }
        if let Ev::Key { code: KeyCode::Char('c'), mods, .. } = ev
            && mods.contains(KeyModifiers::CONTROL)
        {
            self.exit = true;
            return;
        }
        if self.demo && self.screen != Screen::Title {
            if matches!(ev, Ev::Key { press: Press::Down, .. } | Ev::PadKey { .. }) {
                self.to_title();
            }
            return;
        }
        match self.overlay {
            Overlay::Help => {
                if matches!(ev, Ev::Key { press: Press::Down, .. } | Ev::PadKey { .. }) {
                    self.overlay = Overlay::None;
                }
                return;
            }
            Overlay::Menu => return self.on_menu(ev),
            Overlay::None => {}
        }
        match self.screen {
            Screen::Title => self.on_title(ev),
            Screen::Setup => self.on_setup(ev),
            Screen::Browse => self.on_browse(ev),
            Screen::Lobby => {
                if is(&ev, KeyCode::Esc) || is(&ev, KeyCode::Backspace) {
                    self.to_title();
                }
            }
            Screen::Play => self.on_play(ev),
            Screen::Results => self.on_results(ev),
        }
    }

    fn on_title(&mut self, ev: Ev) {
        let n = TITLE_ITEMS.len();
        match key_of(&ev) {
            Some(KeyCode::Up) => self.title_sel = (self.title_sel + n - 1) % n,
            Some(KeyCode::Down) | Some(KeyCode::Tab) => self.title_sel = (self.title_sel + 1) % n,
            Some(KeyCode::Enter) | Some(KeyCode::Char(' ')) => {
                self.audio.play(Sfx::Select);
                match self.title_sel {
                    0 => {
                        self.screen = Screen::Setup;
                        self.setup_sel = SLOTS + SETUP_ROWS.len() - 1;
                    }
                    1 => self.host(),
                    2 => self.browse(),
                    3 => self.start_demo(),
                    4 => self.overlay = Overlay::Help,
                    _ => self.exit = true,
                }
            }
            Some(KeyCode::Char('?')) | Some(KeyCode::F(1)) => self.overlay = Overlay::Help,
            Some(KeyCode::Esc) | Some(KeyCode::Char('q')) => self.exit = true,
            _ => {}
        }
    }

    fn cycle_kind(&mut self, i: usize, dir: i32) {
        let mut opts = vec![Kind::Off, Kind::Keys, Kind::Computer(Level::Easy), Kind::Computer(Level::Normal), Kind::Computer(Level::Hard)];
        for n in 0..self.pad_count {
            opts.push(Kind::Pad(n));
        }
        if self.hosting() {
            opts.push(Kind::Remote(None));
        }
        let cur = self.players[i].kind;
        if matches!(cur, Kind::Remote(Some(_))) {
            self.say("A guest sits there; it opens again when they leave.");
            return;
        }
        let k = opts.iter().position(|&o| o == cur).unwrap_or(0) as i32;
        let len = opts.len() as i32;
        let mut next = opts[((k + dir).rem_euclid(len)) as usize];
        // a gamepad steers one line only
        if let Kind::Pad(n) = next
            && self.players.iter().enumerate().any(|(j, p)| j != i && p.kind == Kind::Pad(n))
        {
            next = opts[((k + 2 * dir).rem_euclid(len)) as usize];
        }
        self.players[i].kind = next;
        self.audio.play(Sfx::Select);
        self.send_lobby();
    }

    /// A pad's A on the setup screen claims a line for that pad.
    fn pad_joins(&mut self, pad: usize) -> bool {
        if self.players.iter().any(|p| p.kind == Kind::Pad(pad)) {
            return false;
        }
        let free = (0..SLOTS).find(|&i| self.players[i].kind == Kind::Off).or_else(|| (0..SLOTS).find(|&i| matches!(self.players[i].kind, Kind::Computer(_))));
        if let Some(i) = free {
            self.players[i].kind = Kind::Pad(pad);
            self.say(format!("Gamepad {} steers the {} line.", pad + 1, COLOR_NAMES[i]));
            self.audio.play(Sfx::Select);
            self.send_lobby();
        }
        true
    }

    fn on_setup(&mut self, ev: Ev) {
        if let Some((i, first)) = self.binding {
            if let Ev::Key { code, press: Press::Down, .. } = ev {
                if code == KeyCode::Esc {
                    self.binding = None;
                    self.say("Keys unchanged.");
                    return;
                }
                if !bindable(code) {
                    self.say("That key is the game's own: pick another.");
                    return;
                }
                let code = norm(code);
                let taken = self.players.iter().enumerate().find(|(j, p)| *j != i && p.kind != Kind::Off && (norm(p.keys.0) == code || norm(p.keys.1) == code));
                if let Some((j, _)) = taken {
                    self.say(format!("{} already steers {}: pick another.", key_name(code), COLOR_NAMES[j]));
                    return;
                }
                match first {
                    None => {
                        self.binding = Some((i, Some(code)));
                        self.say(format!("{}: now the key to turn right.", COLOR_NAMES[i]));
                    }
                    Some(l) if l == code => self.say("Two different keys, please."),
                    Some(l) => {
                        self.players[i].keys = (l, code);
                        self.players[i].kind = Kind::Keys;
                        self.binding = None;
                        self.say(format!("{} turns with {} and {}.", COLOR_NAMES[i], key_name(l), key_name(code)));
                        self.audio.play(Sfx::Select);
                    }
                }
            }
            return;
        }
        if let Ev::PadKey { pad, code: KeyCode::Enter } = ev
            && self.pad_joins(pad)
        {
            return;
        }
        if let Ev::Paste(_) = ev {
            return;
        }
        let rows = SLOTS + SETUP_ROWS.len();
        let k = match key_of(&ev) {
            Some(k) => k,
            None => return,
        };
        let row = self.setup_sel;
        match k {
            KeyCode::Up => self.setup_sel = (row + rows - 1) % rows,
            KeyCode::Down => self.setup_sel = (row + 1) % rows,
            KeyCode::Esc | KeyCode::Backspace => self.to_title(),
            KeyCode::Char('?') | KeyCode::F(1) => self.overlay = Overlay::Help,
            KeyCode::Tab => {
                if let Role::Host { ticket } = &self.role {
                    let t = ticket.clone();
                    match t {
                        Some(t) => {
                            log::info!("ticket shown");
                            self.say(format!("Ticket: {t}"));
                        }
                        None => self.say("The ticket is still being made..."),
                    }
                }
            }
            KeyCode::Char(' ') => self.start_match(),
            KeyCode::Left | KeyCode::Right => {
                let d = if k == KeyCode::Left { -1 } else { 1 };
                if row < SLOTS {
                    self.cycle_kind(row, d);
                } else {
                    match row - SLOTS {
                        0 => {
                            let p = TARGETS.iter().position(|&t| t == self.target).unwrap_or(0) as i32;
                            self.target = TARGETS[(p + d).rem_euclid(TARGETS.len() as i32) as usize];
                        }
                        1 => self.powerups = !self.powerups,
                        2 => self.pace = (self.pace as i32 + d).rem_euclid(PACES.len() as i32) as usize,
                        3 => {
                            let all = [Steering::Auto, Steering::Hold, Steering::Tap];
                            let p = all.iter().position(|&s| s == self.steering).unwrap_or(0) as i32;
                            self.steering = all[(p + d).rem_euclid(3) as usize];
                        }
                        _ => {}
                    }
                    self.audio.play(Sfx::Select);
                    self.send_lobby();
                }
            }
            KeyCode::Enter => {
                if row < SLOTS {
                    if matches!(self.players[row].kind, Kind::Remote(_)) {
                        return;
                    }
                    self.binding = Some((row, None));
                    self.say(format!("{}: press the key to turn left (Esc keeps the old ones).", COLOR_NAMES[row]));
                } else if row == rows - 1 {
                    self.start_match();
                } else {
                    let ev = Ev::Key { code: KeyCode::Right, mods: KeyModifiers::NONE, press: Press::Down };
                    self.on_setup(ev);
                }
            }
            _ => {}
        }
    }

    fn on_browse(&mut self, ev: Ev) {
        let hosts = self.listener.as_ref().map(|l| l.hosts()).unwrap_or_default();
        if let Ev::Paste(s) = &ev {
            self.ticket.push_str(s.trim());
            return;
        }
        let mods = match &ev {
            Ev::Key { mods, .. } => *mods,
            _ => KeyModifiers::NONE,
        };
        match key_of(&ev) {
            Some(KeyCode::Esc) => self.to_title(),
            Some(KeyCode::Up) => self.browse_sel = self.browse_sel.saturating_sub(1),
            Some(KeyCode::Down) => self.browse_sel = (self.browse_sel + 1).min(hosts.len().saturating_sub(1)),
            Some(KeyCode::Enter) => {
                if !self.ticket.trim().is_empty() {
                    self.join_ticket();
                } else if let Some(h) = hosts.get(self.browse_sel) {
                    let a = h.addr();
                    self.join(a);
                }
            }
            Some(KeyCode::Backspace) => {
                if matches!(ev, Ev::PadKey { .. }) {
                    self.to_title();
                } else {
                    self.ticket.pop();
                }
            }
            Some(KeyCode::Char(c)) if !mods.contains(KeyModifiers::CONTROL) && matches!(ev, Ev::Key { .. }) => self.ticket.push(c),
            _ => {}
        }
    }

    pub fn menu_items(&self) -> Vec<&'static str> {
        let mut v = vec!["Carry on"];
        if !self.guest() {
            v.push("Start the match again");
            v.push("Back to the setup");
        }
        v.push(if self.audio.muted { "Sound: off" } else { "Sound: on" });
        v.push("How to play");
        v.push(if self.guest() { "Leave the game" } else { "Quit to the title" });
        v
    }

    fn on_menu(&mut self, ev: Ev) {
        let items = self.menu_items();
        match key_of(&ev) {
            Some(KeyCode::Up) => self.menu_sel = (self.menu_sel + items.len() - 1) % items.len(),
            Some(KeyCode::Down) => self.menu_sel = (self.menu_sel + 1) % items.len(),
            Some(KeyCode::Esc) | Some(KeyCode::Backspace) => self.overlay = Overlay::None,
            Some(KeyCode::Enter) | Some(KeyCode::Char(' ')) => {
                self.overlay = Overlay::None;
                match items[self.menu_sel] {
                    "Start the match again" => self.start_match(),
                    "Back to the setup" => {
                        self.m = None;
                        self.screen = Screen::Setup;
                        self.send_lobby();
                    }
                    "Sound: on" | "Sound: off" => {
                        self.audio.toggle_mute();
                        self.overlay = Overlay::Menu;
                    }
                    "How to play" => self.overlay = Overlay::Help,
                    "Leave the game" | "Quit to the title" => self.to_title(),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn send_steer(&mut self, s: i8) {
        if s != self.my_steer {
            self.my_steer = s;
            self.send(Cmd::Broadcast(Msg::Steer { steer: s }));
        }
    }

    /// A guest steers with the arrows or the Red keys.
    fn guest_keys(&mut self, code: KeyCode, down: bool) {
        let code = norm(code);
        let (l, r) = (KeyCode::Left, KeyCode::Right);
        let (l2, r2) = (norm(self.players[0].keys.0), norm(self.players[0].keys.1));
        let side = if code == l || code == l2 {
            -1
        } else if code == r || code == r2 {
            1
        } else {
            return;
        };
        let s = if self.holding() {
            let hr = self.held.contains(&r) || self.held.contains(&r2);
            let hl = self.held.contains(&l) || self.held.contains(&l2);
            hr as i8 - hl as i8
        } else if down {
            tap(self.my_steer, side)
        } else {
            self.my_steer
        };
        self.send_steer(s);
    }

    fn on_play(&mut self, ev: Ev) {
        match &ev {
            Ev::Key { code, press, .. } => {
                let code = norm(*code);
                if self.guest() {
                    if *press == Press::Down || *press == Press::Repeat {
                        self.guest_keys(code, *press == Press::Down);
                    }
                } else if *press == Press::Down {
                    // a tap turns a line one way, the other way straightens it
                    for i in 0..SLOTS {
                        let p = &self.players[i];
                        if p.kind != Kind::Keys {
                            continue;
                        }
                        if code == norm(p.keys.0) {
                            self.taps[i] = tap(self.taps[i], -1);
                        } else if code == norm(p.keys.1) {
                            self.taps[i] = tap(self.taps[i], 1);
                        }
                    }
                }
                if *press != Press::Down {
                    return;
                }
                let steers = self.players.iter().any(|p| p.kind == Kind::Keys && (norm(p.keys.0) == code || norm(p.keys.1) == code));
                if steers && !self.guest() {
                    return;
                }
                match code {
                    KeyCode::Esc => {
                        self.overlay = Overlay::Menu;
                        self.menu_sel = 0;
                    }
                    KeyCode::Char(' ') if !self.guest() => {
                        self.paused = !self.paused;
                        log::info!("paused {}", self.paused);
                    }
                    KeyCode::Char('?') | KeyCode::F(1) => self.overlay = Overlay::Help,
                    _ => {}
                }
            }
            Ev::PadKey { code: KeyCode::Esc, .. } => {
                self.overlay = Overlay::Menu;
                self.menu_sel = 0;
            }
            _ => {}
        }
    }

    fn on_results(&mut self, ev: Ev) {
        match key_of(&ev) {
            Some(KeyCode::Enter) | Some(KeyCode::Char(' ')) if !self.guest() => self.start_match(),
            Some(KeyCode::Esc) | Some(KeyCode::Backspace) => {
                if self.guest() {
                    self.to_title();
                } else {
                    self.m = None;
                    self.screen = Screen::Setup;
                    self.send_lobby();
                }
            }
            _ => {}
        }
    }

    pub fn snapshot(&self) -> String {
        let mut s = format!("screen {:?} overlay {:?} paused {} holding {}", self.screen, self.overlay, self.paused, self.holding());
        if let Some(m) = &self.m {
            let g = &m.game;
            let worms: Vec<String> = g.worms.iter().map(|w| format!("{}{}@{:.0},{:.0}", w.score, if w.alive { "" } else { "x" }, w.x, w.y)).collect();
            s.push_str(&format!(" round {} phase {:?} tick {} lines [{}] drops {}", m.round, g.phase, g.tick, worms.join(" "), g.drops.len()));
        }
        s
    }
}

/// Tap steering: a tap one way curls that way, unless the line curls the
/// other way, when it straightens.
fn tap(cur: i8, side: i8) -> i8 {
    if cur == -side { 0 } else { side }
}

/// A key press, from the keyboard or a pad, for menus.
fn key_of(ev: &Ev) -> Option<KeyCode> {
    match ev {
        Ev::Key { code, press: Press::Down | Press::Repeat, .. } => Some(*code),
        Ev::PadKey { code, .. } => Some(*code),
        _ => None,
    }
}

fn is(ev: &Ev, k: KeyCode) -> bool {
    key_of(ev) == Some(k)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        App::new(Start::Title, Audio::new(true), None, 42, None, false)
    }

    #[test]
    fn a_computer_match_runs_to_a_champion() {
        let mut a = app();
        for p in &mut a.players[..4] {
            p.kind = Kind::Computer(Level::Hard);
        }
        a.target = 3;
        a.start_match();
        assert_eq!(a.screen, Screen::Play);
        for _ in 0..60 * 60 * 10 {
            a.acc = DT;
            a.last = Instant::now();
            a.run_game();
            if a.screen == Screen::Results {
                break;
            }
        }
        assert_eq!(a.screen, Screen::Results);
        assert!(a.m.as_ref().unwrap().champion.is_some());
    }

    #[test]
    fn taps_curl_and_straighten() {
        assert_eq!(tap(0, -1), -1);
        assert_eq!(tap(-1, -1), -1);
        assert_eq!(tap(-1, 1), 0);
        assert_eq!(tap(0, 1), 1);
        let mut a = app();
        a.players[1].kind = Kind::Computer(Level::Easy);
        a.start_match();
        let down = |c| Ev::Key { code: c, mods: KeyModifiers::NONE, press: Press::Down };
        a.on_event(down(KeyCode::Left));
        assert_eq!(a.taps[0], -1);
        a.on_event(down(KeyCode::Right));
        assert_eq!(a.taps[0], 0);
        // a release switches to holding
        a.on_event(down(KeyCode::Right));
        a.on_event(Ev::Key { code: KeyCode::Right, mods: KeyModifiers::NONE, press: Press::Up });
        assert!(a.holding());
    }

    #[test]
    fn default_keys_never_clash() {
        let mut all: Vec<KeyCode> = DEFAULT_KEYS.iter().flat_map(|&(l, r)| [l, r]).collect();
        all.sort_by_key(|k| format!("{k:?}"));
        all.dedup();
        assert_eq!(all.len(), 12);
        assert!(DEFAULT_KEYS.iter().all(|&(l, r)| bindable(l) && bindable(r)));
        for &(l, r) in &DEFAULT_KEYS {
            assert_eq!(key_load(&key_save(l)), Some(l));
            assert_eq!(key_load(&key_save(r)), Some(r));
        }
    }
}
