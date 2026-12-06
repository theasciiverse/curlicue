//! Keys and gamepads, as one stream of events.
//!
//! Steering needs to know when a key is let go. Terminals that speak the
//! kitty keyboard protocol (kitty, WezTerm, foot, Ghostty, recent Alacritty
//! and iTerm2) and Windows consoles say so; others only say when a key goes
//! down, and the game then steers by taps instead (see `app.rs`). The first
//! release seen switches to holding.
//!
//! Every gamepad is a player of its own: d-pad left and right, the
//! shoulder buttons or the left stick steer. In menus the d-pad moves, A
//! picks, B and Start go back. Only pads in SDL's controller database
//! count (gilrs also reports tablets and 3D mice); `CURLICUE_ANY_PAD=1`
//! accepts everything.

use ratatui::crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Down,
    Repeat,
    Up,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ev {
    Key { code: KeyCode, mods: KeyModifiers, press: Press },
    /// A pad's steering changed: -1 left, 0 ahead, 1 right.
    Pad { pad: usize, steer: i8 },
    /// A pad button that means something in a menu, as a key.
    PadKey { pad: usize, code: KeyCode },
    Paste(String),
}

#[cfg(feature = "gamepad")]
fn usable_pad(p: &gilrs::Gamepad) -> bool {
    p.mapping_source() == gilrs::MappingSource::SdlMappings || std::env::var("CURLICUE_ANY_PAD").is_ok_and(|v| v == "1")
}

#[cfg(feature = "gamepad")]
#[derive(Default, Clone, Copy)]
struct PadState {
    left: bool,
    right: bool,
    lb: bool,
    rb: bool,
    stick: i8,
    steer: i8,
}

pub struct Input {
    #[cfg(feature = "gamepad")]
    gilrs: Option<gilrs::Gilrs>,
    #[cfg(feature = "gamepad")]
    pads: std::collections::HashMap<usize, PadState>,
    pub pad_names: Vec<String>,
}

impl Input {
    pub fn new() -> Input {
        Input {
            #[cfg(feature = "gamepad")]
            gilrs: None,
            #[cfg(feature = "gamepad")]
            pads: Default::default(),
            pad_names: Vec::new(),
        }
    }

    pub fn open_pad(&mut self) {
        #[cfg(feature = "gamepad")]
        match gilrs::Gilrs::new() {
            Ok(g) => {
                let all: Vec<_> = g.gamepads().map(|(_, p)| (p.name().to_string(), usable_pad(&p))).collect();
                log::info!("gamepads (name, used): {all:?}");
                self.pad_names = all.into_iter().filter(|(_, u)| *u).map(|(n, _)| n).collect();
                self.gilrs = Some(g);
            }
            Err(e) => log::warn!("gamepad support unavailable: {e}"),
        }
    }

    /// Gamepad events since the last call.
    pub fn poll_pad(&mut self, out: &mut Vec<Ev>) {
        #[cfg(feature = "gamepad")]
        {
            use gilrs::{Axis, Button, EventType};
            let Some(g) = &mut self.gilrs else { return };
            while let Some(ev) = g.next_event() {
                let p = g.gamepad(ev.id);
                if !usable_pad(&p) {
                    continue;
                }
                let pad: usize = ev.id.into();
                let st = self.pads.entry(pad).or_default();
                let key = |code: KeyCode| Some(Ev::PadKey { pad, code });
                let mut menu = None;
                match ev.event {
                    EventType::Connected => {
                        log::info!("gamepad {pad} connected: {}", p.name());
                        if !self.pad_names.contains(&p.name().to_string()) {
                            self.pad_names.push(p.name().to_string());
                        }
                    }
                    EventType::Disconnected => log::info!("gamepad {pad} disconnected"),
                    EventType::ButtonPressed(b, _) => {
                        log::debug!("pad {pad} {b:?} down");
                        match b {
                            Button::DPadLeft => {
                                st.left = true;
                                menu = key(KeyCode::Left);
                            }
                            Button::DPadRight => {
                                st.right = true;
                                menu = key(KeyCode::Right);
                            }
                            Button::LeftTrigger => st.lb = true,
                            Button::RightTrigger => st.rb = true,
                            Button::DPadUp => menu = key(KeyCode::Up),
                            Button::DPadDown => menu = key(KeyCode::Down),
                            Button::South => menu = key(KeyCode::Enter),
                            Button::East => menu = key(KeyCode::Backspace),
                            Button::Start => menu = key(KeyCode::Esc),
                            Button::Select | Button::West | Button::North => menu = key(KeyCode::Char('?')),
                            _ => {}
                        }
                    }
                    EventType::ButtonReleased(b, _) => match b {
                        Button::DPadLeft => st.left = false,
                        Button::DPadRight => st.right = false,
                        Button::LeftTrigger => st.lb = false,
                        Button::RightTrigger => st.rb = false,
                        _ => {}
                    },
                    EventType::AxisChanged(Axis::LeftStickX, v, _) => {
                        let s = if v > 0.45 { 1 } else if v < -0.45 { -1 } else { 0 };
                        if s != st.stick && s != 0 {
                            menu = key(if s > 0 { KeyCode::Right } else { KeyCode::Left });
                        }
                        st.stick = s;
                    }
                    EventType::AxisChanged(Axis::LeftStickY, v, _) => {
                        if v.abs() > 0.6 {
                            menu = key(if v > 0.0 { KeyCode::Up } else { KeyCode::Down });
                        }
                    }
                    _ => {}
                }
                let steer = (st.right || st.rb || st.stick > 0) as i8 - (st.left || st.lb || st.stick < 0) as i8;
                if steer != st.steer {
                    st.steer = steer;
                    out.push(Ev::Pad { pad, steer });
                }
                out.extend(menu);
            }
        }
        #[cfg(not(feature = "gamepad"))]
        let _ = out;
    }

    pub fn from_terminal(&self, e: Event) -> Option<Ev> {
        match e {
            Event::Key(k) => {
                let press = match k.kind {
                    KeyEventKind::Press => Press::Down,
                    KeyEventKind::Repeat => Press::Repeat,
                    KeyEventKind::Release => Press::Up,
                };
                log::debug!("key {:?} {:?} {:?}", k.code, k.modifiers, press);
                Some(Ev::Key { code: k.code, mods: k.modifiers, press })
            }
            Event::Paste(s) => Some(Ev::Paste(s)),
            Event::Resize(w, h) => {
                log::info!("resize {w}x{h}");
                None
            }
            _ => None,
        }
    }
}
