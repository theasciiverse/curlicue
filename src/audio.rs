//! All sound is made here in code; Curlicue ships no audio files.
//!
//! Every effect is rendered once at start-up: a beep for each second of
//! the countdown and a higher one for go, a crunch when a line crashes, a
//! chime when someone takes a power-up, a pop when one appears, a little
//! tune for a round and a bigger one for the match. Grid Prix's layout.
//!
//! Without an audio device, or with `--mute`, every call does nothing.

use rodio::buffer::SamplesBuffer;
use rodio::{MixerDeviceSink, Source};
use std::f32::consts::TAU;
use std::num::NonZero;

const SR: u32 = 44_100;
const SRF: f32 = SR as f32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sfx {
    Beep,
    Go,
    Crash,
    Take,
    Spawn,
    Round,
    Champion,
    Select,
}

const ALL: [Sfx; 8] = [Sfx::Beep, Sfx::Go, Sfx::Crash, Sfx::Take, Sfx::Spawn, Sfx::Round, Sfx::Champion, Sfx::Select];

pub struct Audio {
    // the sink must outlive everything playing on its mixer
    sink: Option<MixerDeviceSink>,
    other: Vec<SamplesBuffer>,
    pub muted: bool,
}

impl Audio {
    pub fn new(muted: bool) -> Audio {
        let sink = if muted || cfg!(test) {
            None
        } else {
            match rodio::DeviceSinkBuilder::open_default_sink() {
                Ok(mut s) => {
                    s.log_on_drop(false);
                    Some(s)
                }
                Err(e) => {
                    log::warn!("no audio: {e}");
                    None
                }
            }
        };
        let other = if sink.is_some() { ALL.iter().map(|&s| buffer(render(s))).collect() } else { Vec::new() };
        Audio { sink, other, muted }
    }

    pub fn available(&self) -> bool {
        self.sink.is_some()
    }

    pub fn play(&mut self, sfx: Sfx) {
        if self.muted {
            return;
        }
        let Some(sink) = &self.sink else { return };
        let b = self.other[ALL.iter().position(|&o| o == sfx).unwrap_or(0)].clone();
        sink.mixer().add(b.amplify(0.8));
    }

    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
    }
}

fn buffer(samples: Vec<f32>) -> SamplesBuffer {
    SamplesBuffer::new(NonZero::new(1).unwrap(), NonZero::new(SR).unwrap(), samples)
}

struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

fn midi(n: f32) -> f32 {
    440.0 * 2f32.powf((n - 69.0) / 12.0)
}

fn tri(ph: f32) -> f32 {
    let p = ph - ph.floor();
    4.0 * (p - 0.5).abs() - 1.0
}

fn square(ph: f32) -> f32 {
    if ph - ph.floor() < 0.5 { 1.0 } else { -1.0 }
}

fn synth(dur: f32, mut f: impl FnMut(f32, &mut Noise) -> f32) -> Vec<f32> {
    let mut n = Noise(0x1234_5678);
    (0..(dur * SRF) as usize).map(|i| f(i as f32 / SRF, &mut n)).collect()
}

fn tune(notes: &[(f32, f32)], gain: f32, wave: fn(f32) -> f32) -> Vec<f32> {
    let mut out = Vec::new();
    let mut ph = 0.0f32;
    for &(n, d) in notes {
        let len = (d * SRF) as usize;
        for i in 0..len {
            let t = i as f32 / SRF;
            if n <= 0.0 {
                out.push(0.0);
                continue;
            }
            ph += midi(n) / SRF;
            let env = (t / 0.01).min(1.0) * ((d - t) / 0.03).clamp(0.0, 1.0);
            out.push(wave(ph) * env * gain);
        }
    }
    out
}

fn render(s: Sfx) -> Vec<f32> {
    match s {
        Sfx::Beep => tune(&[(69.0, 0.09)], 0.18, tri),
        Sfx::Go => tune(&[(81.0, 0.16)], 0.2, square),
        // a crunch: noise falling away under a dropping tone
        Sfx::Crash => {
            let (mut ph, mut lp) = (0.0f32, 0.0f32);
            synth(0.45, |t, n| {
                lp += (n.next() - lp) * (0.6 - t).max(0.05);
                ph += (220.0 * (-t * 5.0).exp() + 40.0) / SRF;
                let env = (t / 0.004).min(1.0) * (-t * 7.0).exp();
                ((lp * 0.7 + square(ph) * 0.35) * env).clamp(-1.0, 1.0) * 0.8
            })
        }
        Sfx::Take => tune(&[(84.0, 0.05), (88.0, 0.05), (91.0, 0.05), (96.0, 0.12)], 0.14, tri),
        Sfx::Spawn => {
            let mut ph = 0.0f32;
            synth(0.08, |t, _| {
                ph += (600.0 + t * 9000.0) / SRF;
                (ph * TAU).sin() * (1.0 - t / 0.08) * 0.15
            })
        }
        Sfx::Round => tune(&[(72.0, 0.09), (76.0, 0.09), (79.0, 0.18)], 0.18, square),
        Sfx::Champion => tune(&[(72.0, 0.1), (76.0, 0.1), (79.0, 0.1), (84.0, 0.2), (79.0, 0.1), (84.0, 0.1), (88.0, 0.45)], 0.18, square),
        Sfx::Select => tune(&[(81.0, 0.035)], 0.15, tri),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_render_and_stay_in_range() {
        for s in ALL {
            let v = render(s);
            assert!(!v.is_empty() && v.iter().all(|x| x.is_finite() && x.abs() <= 1.0), "{s:?}");
        }
        assert!(!Audio::new(false).available());
    }
}
