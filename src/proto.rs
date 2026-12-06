//! Wire messages between a Curlicue host and its guests.
//!
//! The host plays the only game. A guest steers one line: it sees the
//! lobby while the host sets up, then gets a `Frame` thirty times a second
//! with every line's head, the dots drawn since the last frame, the
//! power-ups on the field and what happened, and sends its steering
//! whenever it changes. Encoding is postcard inside u32-length-prefixed
//! frames, as in Grid Prix, Panzer, Tetrix and tspace.

use crate::curve::{Drop, Event, Phase, Worm};
use serde::{Deserialize, Serialize};

/// Bumped on any incompatible change; the host turns away other versions.
pub const VERSION: u32 = 1;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Seat {
    pub name: String,
    pub color: u8,
    /// What the seat is, as shown: "you", "host's keyboard", "computer", ...
    pub what: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub enum Msg {
    /// A guest's first message.
    Hello { name: String, version: u32 },
    Reject { reason: String },
    /// Which seat is the guest's.
    Welcome { seat: u8 },
    Lobby { seats: Vec<Seat>, target: u32, powerups: bool },
    /// A new round: the field's size in dots, the players, the target.
    Round { w: i32, h: i32, round: u32, target: u32, seats: Vec<Seat> },
    Frame {
        phase: Phase,
        worms: Vec<Worm>,
        drops: Vec<Drop>,
        wrap_t: f32,
        wiped: bool,
        cells: Vec<(u16, u16, u8)>,
        events: Vec<Event>,
        /// Set when the match is over: the champion.
        champion: Option<u8>,
    },
    /// A guest's steering: -1 left, 0 ahead, 1 right.
    Steer { steer: i8 },
    /// Keeps a quiet connection from timing out.
    Ping,
}

pub fn encode(m: &Msg) -> Vec<u8> {
    postcard::to_allocvec(m).expect("postcard encoding of an owned message cannot fail")
}

pub fn decode(b: &[u8]) -> Option<Msg> {
    postcard::from_bytes(b).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::Game;

    #[test]
    fn frames_are_small_and_round_trip() {
        let mut g = Game::new(150, 100, &[0; 6], true, 1.0, 5);
        for _ in 0..200 {
            g.step(&[1, -1, 0, 1, 0, -1]);
        }
        let (wiped, mut cells) = g.take_fresh();
        cells.truncate(12);
        let m = Msg::Frame { phase: g.phase, worms: g.worms.clone(), drops: g.drops.clone(), wrap_t: 0.0, wiped, cells, events: vec![], champion: None };
        let bytes = encode(&m);
        assert!(bytes.len() < 2000, "{} bytes", bytes.len());
        match decode(&bytes) {
            Some(Msg::Frame { worms, .. }) => assert_eq!(worms.len(), 6),
            other => panic!("decoded {other:?}"),
        }
        assert!(decode(&[0xff, 0xff]).is_none());
    }
}
