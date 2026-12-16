//! Sound effects, synthesised at startup (no audio files): boing, thud, clink, pop,
//! splat, squish and boom. Played on physics impacts and from the Physics panel.
//! Also timeline sounds: RuBlender-style layered recipes (24 presets or custom layers).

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


// ------------------------------------------------------------------ timeline sounds

/// One layer of a designed sound (same recipe format as RuBlender).
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct Layer {
    #[serde(default = "d_wave")]
    pub wave: String,
    #[serde(default = "d_f0")]
    pub f0: f32,
    #[serde(default)]
    pub f1: Option<f32>,
    #[serde(default = "d_dur")]
    pub dur: f32,
    #[serde(default = "d_vol")]
    pub vol: f32,
    #[serde(default)]
    pub t0: f32,
    #[serde(default = "d_attack")]
    pub attack: f32,
    #[serde(default = "d_decay")]
    pub decay: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<Filter>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vibrato: Option<Vibrato>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arp: Option<Vec<f32>>,
    #[serde(default = "d_arp_rate", alias = "arp_rate", rename = "arpRate")]
    pub arp_rate: f32,
}
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct Filter {
    #[serde(rename = "type", default = "d_ftype")]
    pub kind: String,
    #[serde(default = "d_freq")]
    pub freq: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub f1: Option<f32>,
    #[serde(default = "d_q")]
    pub q: f32,
}
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct Vibrato {
    #[serde(default = "d_vrate")]
    pub rate: f32,
    #[serde(default = "d_vdepth")]
    pub depth: f32,
}
fn d_wave() -> String { "sine".into() }
fn d_f0() -> f32 { 440.0 }
fn d_dur() -> f32 { 0.3 }
fn d_vol() -> f32 { 0.4 }
fn d_attack() -> f32 { 0.004 }
fn d_decay() -> f32 { 1.6 }
fn d_arp_rate() -> f32 { 0.08 }
fn d_ftype() -> String { "lowpass".into() }
fn d_freq() -> f32 { 1000.0 }
fn d_q() -> f32 { 0.707 }
fn d_vrate() -> f32 { 6.0 }
fn d_vdepth() -> f32 { 10.0 }
fn d_one() -> f32 { 1.0 }

pub const WAVES: &[&str] = &["sine", "square", "saw", "triangle", "noise"];

/// A sound placed on the timeline: plays when playback reaches `frame`.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, PartialEq)]
pub struct Clip {
    pub preset: String,
    pub frame: i32,
    #[serde(default = "d_one")]
    pub volume: f32,
    #[serde(default = "d_one")]
    pub pitch: f32,
    #[serde(default, rename = "loop")]
    pub looped: bool,
    /// Custom layers (instead of a preset).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layers: Option<Vec<Layer>>,
}

impl Clip {
    pub fn recipe(&self) -> Vec<Layer> {
        self.layers.clone().or_else(|| preset(&self.preset)).or_else(|| preset("Blip")).unwrap_or_default()
    }
    /// Seconds (at this clip's pitch).
    pub fn duration(&self) -> f32 {
        duration(&self.recipe()) / self.pitch.max(0.1)
    }
    pub fn key(&self) -> String {
        format!("{}|{}", serde_json::to_string(&self.recipe()).unwrap_or_default(), self.pitch)
    }
}

fn presets() -> &'static Vec<(String, Vec<Layer>)> {
    static P: std::sync::OnceLock<Vec<(String, Vec<Layer>)>> = std::sync::OnceLock::new();
    P.get_or_init(|| serde_json::from_str(include_str!("sfx_presets.json")).expect("sfx presets"))
}

pub fn preset_names() -> Vec<&'static str> {
    presets().iter().map(|(n, _)| n.as_str()).collect()
}

/// A preset by name (any case).
pub fn preset(name: &str) -> Option<Vec<Layer>> {
    presets().iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, l)| l.clone())
}

/// The preset's proper name.
pub fn preset_name(name: &str) -> Option<&'static str> {
    presets().iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(n, _)| n.as_str())
}

pub fn duration(layers: &[Layer]) -> f32 {
    layers.iter().map(|l| l.t0 + l.dur).fold(0.05, f32::max)
}

/// Checks and clamps custom layers (1–8).
pub fn clean_layers(layers: Vec<Layer>) -> Result<Vec<Layer>, String> {
    if layers.is_empty() || layers.len() > 8 {
        return Err("layers: 1–8 sound layers".into());
    }
    layers
        .into_iter()
        .map(|mut l| {
            if !WAVES.contains(&l.wave.as_str()) {
                return Err(format!("layer.wave: {}", WAVES.join(", ")));
            }
            l.f0 = l.f0.clamp(20.0, 12000.0);
            l.f1 = l.f1.map(|f| f.clamp(20.0, 12000.0));
            l.dur = l.dur.clamp(0.01, 10.0);
            l.vol = l.vol.clamp(0.0, 1.0);
            l.t0 = l.t0.clamp(0.0, 10.0);
            l.attack = l.attack.clamp(0.001, 5.0);
            l.decay = l.decay.clamp(0.0, 10.0);
            l.arp_rate = l.arp_rate.clamp(0.01, 2.0);
            if let Some(a) = &mut l.arp {
                a.truncate(32);
            }
            if let Some(f) = &mut l.filter {
                if !["lowpass", "highpass", "bandpass"].contains(&f.kind.as_str()) {
                    return Err("filter.type: lowpass, highpass, bandpass".into());
                }
                f.freq = f.freq.clamp(20.0, 20000.0);
                f.q = f.q.clamp(0.1, 30.0);
            }
            Ok(l)
        })
        .collect()
}

fn biquad(kind: &str, freq: f32, q: f32) -> [f32; 5] {
    let w = std::f32::consts::TAU * freq.min(SR * 0.45) / SR;
    let a = w.sin() / (2.0 * if q > 0.0 { q } else { 0.707 });
    let c = w.cos();
    let (a0, a1, a2) = (1.0 + a, -2.0 * c, 1.0 - a);
    let (b0, b1, b2) = match kind {
        "highpass" => ((1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0),
        "bandpass" => (a, 0.0, -a),
        _ => ((1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0),
    };
    [b0 / a0, b1 / a0, b2 / a0, a1 / a0, a2 / a0]
}

/// Renders layers to mono samples. `pitch` speeds up (and raises) the sound.
pub fn synth_layers(layers: &[Layer], pitch: f32) -> Vec<f32> {
    let pitch = pitch.clamp(0.1, 4.0);
    let sr = SR / pitch; // render at a lower rate, play at SR = pitched up
    let len = (duration(layers) * sr).ceil() as usize + 64;
    let mut out = vec![0.0f32; len];
    let mut seed: u32 = 1234567;
    let mut rnd = move || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        seed as f32 / 4294967296.0 * 2.0 - 1.0
    };
    for l in layers {
        let s0 = (l.t0 * sr) as usize;
        let n = (l.dur * sr) as usize;
        let att = (l.attack * sr).max(1.0);
        let f1 = l.f1.unwrap_or(l.f0);
        let (mut ph, mut x1, mut x2, mut y1, mut y2) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
        let mut coef: Option<[f32; 5]> = None;
        for i in 0..n {
            if s0 + i >= len {
                break;
            }
            let t = i as f32 / n as f32;
            let sec = i as f32 / sr;
            let mut f = l.f0 * (f1 / l.f0).powf(t);
            if let Some(arp) = l.arp.as_ref().filter(|a| !a.is_empty()) {
                let k = ((sec / l.arp_rate) as usize).min(arp.len() - 1);
                f *= 2f32.powf(arp[k] / 12.0);
            }
            if let Some(v) = &l.vibrato {
                f += (sec * std::f32::consts::TAU * v.rate).sin() * v.depth;
            }
            ph = (ph + f / sr).rem_euclid(1.0);
            let mut v = match l.wave.as_str() {
                "square" => if ph < 0.5 { 1.0 } else { -1.0 },
                "saw" => ph * 2.0 - 1.0,
                "triangle" => 1.0 - 4.0 * (ph - 0.5).abs(),
                "noise" => rnd(),
                _ => (ph * std::f32::consts::TAU).sin(),
            };
            if let Some(fl) = &l.filter {
                if coef.is_none() || i & 63 == 0 {
                    let ff = fl.f1.map_or(fl.freq, |e| fl.freq * (e / fl.freq).powf(t));
                    // Filter maths runs at the render rate, so scale cut-offs with it.
                    coef = Some(biquad(&fl.kind, ff / pitch, fl.q));
                }
                let c = coef.unwrap();
                let y = c[0] * v + c[1] * x1 + c[2] * x2 - c[3] * y1 - c[4] * y2;
                x2 = x1;
                x1 = v;
                y2 = y1;
                y1 = y;
                v = y;
            }
            let env = (i as f32 / att).min(1.0) * (1.0 - t).powf(l.decay);
            out[s0 + i] += v * env * l.vol;
        }
    }
    let peak = out.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    if peak > 0.98 {
        for v in &mut out {
            *v *= 0.98 / peak;
        }
    }
    out
}

/// Loads a sound right away (native audio loads without waiting).
fn load_now(bytes: &[u8]) -> Option<macroquad::audio::Sound> {
    use std::future::Future;
    let mut fut = Box::pin(load_sound_from_bytes(bytes));
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    for _ in 0..1000 {
        if let std::task::Poll::Ready(r) = fut.as_mut().poll(&mut cx) {
            return r.ok();
        }
    }
    None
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

    /// Plays a timeline clip (synthesised once, then cached).
    pub fn play_clip(&mut self, c: &Clip) {
        if self.sounds.is_none() {
            return; // audio isn't ready (or is off in tests)
        }
        let key = c.key();
        if !self.clip_cache.contains_key(&key) {
            let Some(snd) = load_now(&wav(&synth_layers(&c.recipe(), c.pitch))) else { return };
            self.clip_cache.insert(key.clone(), snd);
        }
        if let Some(snd) = self.clip_cache.get(&key) {
            play_sound(snd, PlaySoundParams { looped: c.looped, volume: c.volume.clamp(0.0, 1.0) });
        }
    }

    /// Stops looping timeline clips (when playback stops).
    pub fn stop_clips(&mut self) {
        for snd in self.clip_cache.values() {
            macroquad::audio::stop_sound(snd);
        }
    }

    /// Plays the clips whose frame playback just passed (`from` exclusive, `to` inclusive).
    pub fn trigger_clips(&mut self, from: i32, to: i32) {
        let hits: Vec<Clip> = self
            .scene
            .objects
            .iter()
            .filter_map(|o| o.sfx.as_ref())
            .filter(|c| if to >= from { c.frame > from && c.frame <= to } else { c.frame > from || c.frame <= to })
            .cloned()
            .collect();
        for c in hits.iter().take(8) {
            self.play_clip(c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeline_presets_synthesise() {
        assert_eq!(preset_names().len(), 24);
        for n in preset_names() {
            let s = synth_layers(&preset(n).unwrap(), 1.0);
            assert!(s.iter().any(|v| v.abs() > 0.01), "{n} is silent");
            assert!(s.iter().all(|v| v.is_finite() && v.abs() <= 1.0), "{n} clips");
        }
        let fast = synth_layers(&preset("Bell").unwrap(), 2.0);
        assert!(fast.len() < synth_layers(&preset("Bell").unwrap(), 1.0).len());
        assert!(clean_layers(vec![]).is_err());
    }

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
