//! A single snapshot of the speaker's output. No PCM, microphone, track names or history.
use crate::{
    custom,
    led::{Frame, Rgb},
    scenes::Scene,
};
use jarvis_plugin_sdk::{Map, Value};
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Wave,
    Bass,
    Equalizer,
    Orbit,
    Album,
    Ember,
}
use Mode::*;
pub const MODES: [(Mode, &str, &str); 6] = [
    (Wave, "Волна", "музыка волна"),
    (Bass, "Бас", "музыка бас"),
    (Equalizer, "Эквалайзер", "музыка эквалайзер"),
    (Orbit, "Орбита", "музыка орбита"),
    (Album, "Обложка", "музыка обложка"),
    (Ember, "Магма", "музыка магма"),
];
impl Mode {
    pub fn from_key(k: &str) -> Option<Self> {
        MODES.iter().find(|r| r.2 == k).map(|r| r.0)
    }
    pub fn label(self) -> &'static str {
        MODES[self as usize].1
    }
}
#[derive(Clone, Copy)]
pub struct Config {
    pub default_mode: Mode,
    pub auto_music: bool,
    pub all_output: bool,
    pub voice: bool,
    pub overlay: bool,
    pub gain: f32,
    pub low: f32,
    pub punch: f32,
    pub gate: f32,
    pub tail: f32,
    pub rate: f32,
    pub music_light: f32,
    pub accent: Rgb,
    pub palette: Frame,
    pub voice_low: Rgb,
    pub voice_high: Rgb,
    pub sensitivity: f32,
    pub voice_light: f32,
    pub rise: f32,
    pub fall: f32,
    pub style: u8,
    pub idle: f32,
    pub reverse: bool,
    pub interval: u64,
}
impl Config {
    pub fn new(map: &Map<String, Value>) -> Self {
        let text = |k: &str| map.get(k).and_then(Value::as_str).unwrap_or("");
        let flag = |k: &str, def: bool| map.get(k).and_then(Value::as_bool).unwrap_or(def);
        let num = |k: &str, def: f32, lo: f32, hi: f32| {
            map.get(k)
                .and_then(Value::as_f64)
                .map(|n| n as f32)
                .unwrap_or(def)
                .clamp(lo, hi)
        };
        let col = |k: &str, def: Rgb| custom(text(k)).unwrap_or(def);
        Self {
            default_mode: MODES
                .iter()
                .find(|r| r.1 == text("music_mode"))
                .map_or(Wave, |r| r.0),
            auto_music: flag("music_auto", true),
            all_output: flag("all_output", false),
            voice: flag("voice_react", true),
            overlay: flag("voice_overlay", true),
            gain: num("gain", 110., 25., 250.) / 100.,
            low: num("bass_gain", 135., 0., 250.) / 100.,
            punch: num("kick", 70., 0., 100.) / 100.,
            gate: num("gate", 4., 0., 40.) / 100.,
            tail: num("decay", 280., 80., 900.) / 1000.,
            rate: num("tempo", 100., 25., 200.) / 100.,
            music_light: num("music_light", 100., 10., 100.) / 100.,
            reverse: flag("reverse", false),
            accent: col("accent", [255, 40, 90]),
            palette: [
                col("lows", [235, 4, 50]),
                col("mids", [32, 9, 255]),
                col("highs", [0, 250, 195]),
            ],
            voice_low: col("voice_low", [0, 42, 255]),
            voice_high: col("voice_high", [15, 255, 200]),
            voice_light: num("voice_light", 85., 10., 100.) / 100.,
            sensitivity: num("voice_gain", 120., 25., 250.) / 100.,
            rise: num("rise", 65., 20., 250.) / 1000.,
            fall: num("fall", 260., 80., 950.) / 1000.,
            idle: num("floor", 9., 0., 40.) / 100.,
            style: match text("voice_style") {
                "Пульс" => 1,
                "Спектр" => 2,
                _ => 0,
            },
            interval: match text("fps") {
                "12" => 83,
                "25" => 40,
                _ => 50,
            },
        }
    }
}
#[derive(Default, Clone, Copy)]
pub struct Sample {
    pub playing: bool,
    pub level: f32,
    pub bass: f32,
    pub kick: f32,
    pub hats: f32,
    pub beat: bool,
    pub count: u64,
    pub bands: [f32; 12],
    pub cover: Option<Frame>,
}
impl Sample {
    pub fn decode(v: &Value) -> Result<Self, &'static str> {
        let bad = "Повреждён ответ спектра.";
        if v["available"] != true {
            return Err("Спектр недоступен. Проверьте версию и звуковой выход YaJarvis.");
        }
        let read = |x: &Value| {
            x.as_f64()
                .filter(|n| n.is_finite())
                .map(|n| n.clamp(0., 1.) as f32)
                .ok_or(bad)
        };
        let mut bands = [0.; 12];
        if v["bands"].as_array().map(Vec::len) != Some(12) {
            return Err(bad);
        }
        for (i, b) in bands.iter_mut().enumerate() {
            *b = read(&v["bands"][i])?;
        }
        let mut colors = [[0; 3]; 3];
        let mut n = 0;
        if let Some(items) = v["cover"].as_array() {
            for c in items.iter().take(3) {
                let rgb = ["r", "g", "b"].map(|k| c[k].as_u64().unwrap_or(0).min(255) as u8);
                let peak = *rgb.iter().max().unwrap() as u32;
                if peak > 8 {
                    colors[n] = rgb.map(|x| ((x as u32 * 255) / peak) as u8);
                    n += 1;
                }
            }
        }
        let cover = (n > 0).then(|| std::array::from_fn(|i| colors[i % n]));
        Ok(Self {
            playing: v["playing"].as_bool().ok_or(bad)?,
            level: read(&v["level"])?,
            bass: read(&v["bass"])?,
            kick: read(&v["kick"])?,
            hats: read(&v["hats"])?,
            beat: v["beat"] == true,
            count: v["beat_count"].as_u64().ok_or(bad)?,
            bands,
            cover,
        })
    }
    fn avg(&self, i: usize, j: usize) -> f32 {
        self.bands[i..j].iter().sum::<f32>() / (j - i) as f32
    }
    pub fn energy(&self) -> f32 {
        self.level
            .max(self.bass)
            .max(self.kick)
            .max(self.hats)
            .max(self.bands.iter().copied().fold(0., f32::max))
    }
}
fn follow(old: f32, to: f32, dt: f32, up: f32, down: f32) -> f32 {
    let tau = if to > old { up } else { down };
    old + (to - old) * (1. - (-dt / tau).exp())
}
fn mix(a: Rgb, b: Rgb, m: f32) -> Rgb {
    std::array::from_fn(|i| {
        (a[i] as f32 + (b[i] as f32 - a[i] as f32) * m.clamp(0., 1.)).round() as u8
    })
}
fn lit(a: Rgb, m: f32) -> Rgb {
    mix([0; 3], a, m)
}
fn sin(x: f32) -> f32 {
    0.5 + 0.5 * (TAU * x).sin()
}
#[derive(Default)]
pub struct Meter {
    phase: f32,
    levels: [f32; 3],
    beat: f32,
    last_count: Option<u64>,
    beat_high: bool,
    step: usize,
    amp: f32,
    voice_amp: f32,
    voice_mix: f32,
    voice_phase: f32,
    last_voice: Frame,
    music: Frame,
    voice_bands: [f32; 3],
}
impl Meter {
    pub fn overlay(&self, base: Frame) -> Frame {
        std::array::from_fn(|i| mix(base[i], self.last_voice[i], self.voice_mix))
    }
    pub fn active(&self) -> bool {
        self.voice_mix > 0.005 || self.amp > 0.005 || self.music.iter().flatten().any(|&v| v > 0)
    }
    pub fn render(
        &mut self,
        c: &Config,
        mode: Option<Mode>,
        s: &Sample,
        talking: bool,
        dt: f32,
    ) -> Frame {
        let dt = dt.clamp(0.005, 0.12);
        // A shared 80 ms host snapshot can be seen twice. Count each onset only once.
        let hit = self.last_count.map_or(s.beat, |last| {
            s.count > last || (s.count == last && s.beat && !self.beat_high)
        });
        self.last_count = Some(s.count);
        self.beat_high = s.beat;
        let audible = mode.is_some() && !talking && s.energy() > c.gate;
        let drive = |x: f32| {
            if audible {
                (c.gain * x).clamp(0., 1.)
            } else {
                0.
            }
        };
        let raw = [s.bass * c.low, s.avg(3, 8), s.avg(8, 12).max(0.85 * s.hats)];
        for i in 0..3 {
            self.levels[i] = follow(self.levels[i], drive(raw[i]), dt, 0.034, c.tail);
        }
        let [lo, _, hi] = self.levels;
        self.amp = follow(
            self.amp,
            drive(s.level.max(raw[0] * 0.55).max(raw[1]).max(raw[2] * 0.55)),
            dt,
            0.035,
            c.tail,
        );
        if audible && hit {
            self.step = (self.step + 1) % 3;
        }
        let kick = if hit { s.kick.max(0.85) } else { s.kick };
        self.beat = follow(self.beat, drive(kick * c.low), dt, 0.016, c.tail * 0.55);
        let pulse = self.beat * c.punch;
        let dir = if c.reverse { -1. } else { 1. };
        self.phase += dt * dir * c.rate * (0.6 + 1.6 * lo + 3.4 * pulse);
        let rainbow = Scene::Prism.frame(self.phase, [0; 3]);
        let fire = Scene::Lava.frame(self.phase, [0; 3]);
        let pal = if mode == Some(Album) {
            s.cover.unwrap_or(c.palette)
        } else {
            c.palette
        };
        let a = self.amp;
        let zones = std::array::from_fn::<_, 3, _>(|i| {
            let z = i as f32 / 3.;
            let lead = if i
                == if c.reverse {
                    (3 - self.step) % 3
                } else {
                    self.step
                } {
                1.
            } else {
                0.24
            };
            let (rgb, strength) = match mode.unwrap_or(Wave) {
                Wave => (
                    mix(rainbow[i], c.accent, pulse * 0.68),
                    0.51 * a + 0.18 * self.levels[i] + pulse * 0.73,
                ),
                Bass => (
                    mix(pal[1], c.accent, (lo * 0.68 + pulse).min(1.)),
                    0.09 * a + 0.61 * lo + pulse * (0.51 + 0.39 * lead),
                ),
                Equalizer => (
                    mix(pal[i], c.accent, pulse * if i == 0 { 0.6 } else { 0.08 }),
                    0.05 * a + 0.89 * self.levels[i] + if i == 0 { pulse * 0.58 } else { 0. },
                ),
                Orbit => (
                    mix(rainbow[i], pal[i], 0.42),
                    a * (0.12 + 0.49 * lead) + pulse * lead + 0.2 * hi,
                ),
                Album => (
                    mix(pal[i], pal[(i + 1) % 3], sin(self.phase / 10. + z) * 0.45),
                    0.43 * a + 0.32 * self.levels[i] + pulse * 0.67,
                ),
                Ember => (
                    mix(fire[i], [255, 120, 9], lo * 0.39 + pulse * 0.55),
                    0.48 * a + lo * 0.38 + pulse * 0.74,
                ),
            };
            let wanted = if audible {
                lit(rgb, strength.min(1.) * c.music_light)
            } else {
                [0; 3]
            };
            let tau = if audible { 0.031 } else { c.tail * 0.52 };
            let mut out = mix(self.music[i], wanted, 1. - (-dt / tau).exp());
            // Finish low-level fades despite integer rounding.
            if !audible {
                for j in 0..3 {
                    if out[j] > 0 && out[j] == self.music[i][j] {
                        out[j] -= 1;
                    }
                }
            }
            out
        });
        self.music = zones;
        let vocal = if talking {
            (0.54 * s.level + 0.46 * s.avg(2, 10)) * c.sensitivity
        } else {
            0.
        };
        self.voice_amp = follow(self.voice_amp, vocal.min(1.), dt, c.rise, c.fall);
        self.voice_mix = follow(
            self.voice_mix,
            if talking { 1. } else { 0. },
            dt,
            0.065,
            c.fall * 0.55,
        );
        if self.voice_mix < 0.005 && !talking {
            self.voice_mix = 0.;
        }
        self.voice_phase = (self.voice_phase + dt * (0.32 + self.voice_amp * 0.56)).fract();
        for i in 0..3 {
            let target = if talking {
                s.avg(1 + i * 3, 4 + i * 3) * c.sensitivity
            } else {
                0.
            };
            self.voice_bands[i] = follow(self.voice_bands[i], target.min(1.), dt, c.rise, c.fall);
            let sweep = sin(self.voice_phase - dir * i as f32 / 3.);
            let v = match c.style {
                1 => self.voice_amp,
                2 => 0.34 * self.voice_amp + 0.66 * self.voice_bands[i],
                _ => self.voice_amp * (0.53 + 0.47 * sweep),
            };
            let base = c.idle * (0.72 + 0.28 * sweep);
            self.last_voice[i] = lit(
                mix(c.voice_low, c.voice_high, v),
                c.voice_light * (base + (1. - base) * v),
            );
        }
        self.overlay(self.music)
    }
}
