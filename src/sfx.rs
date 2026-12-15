//! Sound effects, synthesised at startup (no audio files): boing, thud, clink, pop,
//! splat, squish and boom. Played on physics impacts and from the Physics panel.

use crate::app::App;
use crate::physics::Sound;
use macroquad::audio::{load_sound_from_bytes, play_sound, PlaySoundParams};

const SR: f32 = 44100.0;

pub struct SoundBank {
    sounds: Vec<(Sound, macroquad::audio::Sound)>,
}

struct Rng(u32);
impl Rng {
    fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    }
}

fn gen(secs: f32, mut f: impl FnMut(f32) -> f32) -> Vec<f32> {
    (0..(secs * SR) as usize).map(|i| f(i as f32 / SR)).collect()
}

/// Samples (mono, -1..1) for a sound.
pub fn synth(s: Sound) -> Vec<f32> {
    use std::f32::consts::TAU;
    let mut rng = Rng(0x1234_5678);
    let mut phase = 0.0f32;
    let mut lp = 0.0f32;
    let mut lp2 = 0.0f32;
    let mut out = match s {
        Sound::None => Vec::new(),
        Sound::Boing => gen(0.55, |t| {
            // A spring: pitch springs up, then wobbles.
            let f = 120.0 + 230.0 * (1.0 - (-t * 14.0).exp()) + 55.0 * (TAU * 11.0 * t).sin() * (-t * 3.5).exp();
            phase += TAU * f / SR;
            let env = (t * 300.0).min(1.0) * (-t * 5.0).exp();
            (phase.sin() + 0.3 * (2.0 * phase).sin() + 0.12 * (3.0 * phase).sin()) * env
        }),
        Sound::Thud => gen(0.35, |t| {
            let f = 45.0 + 95.0 * (-t * 22.0).exp();
            phase += TAU * f / SR;
            lp += (rng.next() - lp) * 0.08;
            let body = phase.sin() * (-t * 13.0).exp();
            let knock = lp * 3.0 * (-t * 60.0).exp();
            body + knock
        }),
        Sound::Clink => gen(0.7, |t| {
            // Inharmonic partials of a small metal object.
            let parts = [(1180.0, 9.0, 1.0), (2730.0, 13.0, 0.6), (4120.0, 18.0, 0.4), (5530.0, 24.0, 0.25), (7210.0, 30.0, 0.15)];
            let mut v = 0.0;
            for (f, d, a) in parts {
                v += (TAU * f * t).sin() * (-t * d).exp() * a;
            }
            v * (t * 2000.0).min(1.0) + rng.next() * 0.3 * (-t * 200.0).exp()
        }),
        Sound::Pop => gen(0.16, |t| {
            let f = 380.0 + 1400.0 * (t / 0.16);
            phase += TAU * f / SR;
            phase.sin() * (-t * 32.0).exp() + rng.next() * 0.5 * (-t * 400.0).exp()
        }),
        Sound::Splat => gen(0.4, |t| {
            let cut = 0.35 * (-t * 7.0).exp() + 0.02;
            lp += (rng.next() - lp) * cut;
            lp2 += (lp - lp2) * cut;
            let crackle = if rng.next() > 0.96 { rng.next() * 0.6 } else { 0.0 } * (-t * 10.0).exp();
            (lp2 * 4.0 + crackle) * (t * 400.0).min(1.0) * (-t * 7.5).exp()
        }),
        Sound::Squish => gen(0.45, |t| {
            // Wet noise through a wobbling filter.
            let cut = 0.04 + 0.12 * (0.5 + 0.5 * (TAU * 9.0 * t).sin()) * (-t * 3.0).exp();
            lp += (rng.next() - lp) * cut;
            lp2 += (lp - lp2) * cut;
            let f = 180.0 - 90.0 * t;
            phase += TAU * f / SR;
            (lp2 * 6.0 + phase.sin() * 0.25) * (t * 60.0).min(1.0) * (-t * 5.5).exp()
        }),
        Sound::Boom => gen(1.4, |t| {
            lp += (rng.next() - lp) * 0.03;
            lp2 += (lp - lp2) * 0.05;
            let f = 38.0 + 60.0 * (-t * 6.0).exp();
            phase += TAU * f / SR;
            let crack = rng.next() * (-t * 45.0).exp();
            (lp2 * 9.0 * (-t * 2.6).exp() + phase.sin() * 0.8 * (-t * 3.5).exp() + crack * 0.7).tanh()
        }),
    };
    let peak = out.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    if peak > 1e-6 {
        for v in &mut out {
            *v *= 0.9 / peak;
        }
    }
    out
}

/// 16-bit mono PCM WAV.
pub fn wav(samples: &[f32]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut b = Vec::with_capacity(44 + data_len as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&(SR as u32).to_le_bytes());
    b.extend_from_slice(&(SR as u32 * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        b.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    b
}

impl SoundBank {
    pub async fn load() -> SoundBank {
        let mut sounds = Vec::new();
        for &s in Sound::ALL {
            if s == Sound::None {
                continue;
            }
            if let Ok(snd) = load_sound_from_bytes(&wav(&synth(s))).await {
                sounds.push((s, snd));
            }
        }
        SoundBank { sounds }
    }

    pub fn len(&self) -> usize {
        self.sounds.len()
    }
}

impl App {
    /// Plays a sound effect (at most a few per frame so big pile-ups stay pleasant).
    pub fn play_sound(&mut self, s: Sound, volume: f32) {
        if s == Sound::None || self.sounds_this_frame >= 4 {
            return;
        }
        let Some(bank) = &self.sounds else { return };
        if let Some((_, snd)) = bank.sounds.iter().find(|(k, _)| *k == s) {
            self.sounds_this_frame += 1;
            play_sound(snd, PlaySoundParams { looped: false, volume: (volume * self.phys_world.volume).clamp(0.0, 1.0) });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_is_audible_and_valid_wav() {
        for &s in Sound::ALL {
            let v = synth(s);
            if s == Sound::None {
                assert!(v.is_empty());
                continue;
            }
            assert!(v.len() > 2000, "{s:?}");
            assert!(v.iter().all(|x| x.is_finite() && x.abs() <= 1.0), "{s:?}");
            let rms = (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt();
            assert!(rms > 0.02, "{s:?} rms {rms}");
            let w = wav(&v);
            assert_eq!(&w[0..4], b"RIFF");
            assert_eq!(w.len(), 44 + v.len() * 2);
        }
    }

    /// `NEXUS_WAV_DIR=dir cargo test dump_wavs -- --ignored` writes every sound as a WAV.
    #[test]
    #[ignore]
    fn dump_wavs() {
        let dir = std::env::var("NEXUS_WAV_DIR").unwrap_or_else(|_| ".".into());
        for &s in Sound::ALL.iter().filter(|s| **s != Sound::None) {
            std::fs::write(format!("{dir}/{}.wav", s.label().to_ascii_lowercase()), wav(&synth(s))).unwrap();
        }
    }
}
