//! Analytic animation for the three equal sectors of the Lite 1 diffuser.
//! No frame queue, random jitter, or drift tied to the number of sysfs writes.
use crate::led::{Frame, Rgb};
use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Scene {
    Lava,
    Aurora,
    Ocean,
    Fire,
    Sunset,
    Cosmos,
    Prism,
    Silk,
    Tour,
}
use Scene::*;
pub const SCENES: [(Scene, &str, &str, &str); 9] = [
    (Lava, "lava", "лава лампа", "Лава-лампа включена."),
    (
        Aurora,
        "aurora",
        "северное сияние",
        "Северное сияние включено.",
    ),
    (Ocean, "ocean", "океан", "Океан включён."),
    (Fire, "fire", "камин", "Камин включён."),
    (Sunset, "sunset", "закат", "Закат включён."),
    (Cosmos, "cosmos", "космос", "Космос включён."),
    (Prism, "prism", "плавная радуга", "Плавная радуга включена."),
    (Silk, "silk", "шелк", "Шёлк включён."),
    (Tour, "tour", "световое шоу", "Световое шоу запущено."),
];

pub fn parse(name: &str) -> Option<Scene> {
    match name {
        "лава" | "лавалампа" | "лава лампу" | "лавалампу" | "лампа лава" | "лаву" => {
            Some(Lava)
        }
        "сияние" | "полярное сияние" => Some(Aurora),
        "плавную радугу" | "переливы" | "переливашки" => {
            Some(Prism)
        }
        "шоу" => Some(Tour),
        _ => SCENES.iter().find(|r| r.2 == name).map(|r| r.0),
    }
}
pub fn title(s: Scene) -> &'static str {
    SCENES[s as usize].2
}
pub fn response(s: Scene) -> &'static str {
    SCENES[s as usize].3
}

fn wave(turns: f32) -> f32 {
    0.5 + 0.5 * (TAU * turns).sin()
}
fn ease(x: f32) -> f32 {
    let u = x.clamp(0., 1.);
    u * u * (3. - 2. * u)
}
fn rgb(a: Rgb, b: Rgb, mix: f32) -> Rgb {
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * mix).round() as u8)
}
fn gain(c: Rgb, x: f32) -> Rgb {
    rgb([0; 3], c, x)
}
// Perceptual interpolation between four hand-picked stops in LED intensity space.
fn ramp(p: [Rgb; 4], x: f32) -> Rgb {
    let pos = x.clamp(0., 1.) * 3.;
    let i = (pos as usize).min(2);
    rgb(p[i], p[i + 1], ease(pos - i as f32))
}
pub fn blend(a: Frame, b: Frame, progress: f32) -> Frame {
    let mix = ease(progress);
    std::array::from_fn(|i| rgb(a[i], b[i], mix))
}
impl Scene {
    pub fn frame(self, t: f32, color: Rgb) -> Frame {
        if self == Tour {
            // Every scene keeps its own clock through the four-second overlap.
            let i = (t / 22.) as usize % 8;
            let u = t % 22.;
            let current = SCENES[i].0.frame(t, color);
            if u < 18. {
                return current;
            }
            return blend(
                current,
                SCENES[(i + 1) % 8].0.frame(t, color),
                (u - 18.) / 4.,
            );
        }
        std::array::from_fn(|i| self.pixel(t, i as f32 / 3., color))
    }
    fn pixel(self, t: f32, z: f32, c: Rgb) -> Rgb {
        match self {
            Lava => {
                // Warm lobes drift in opposite directions and merge.
                let a = wave(t / 11. + z + 0.135 * wave(t / 16.7));
                let b = wave(t / 7.6 - z + 0.18 * wave(t / 12.3 + z) + 0.31);
                let heat = 0.56 * a + 0.32 * b + 0.12 * wave(t / 19.4 + 0.7);
                ramp(
                    [[40, 0, 9], [162, 1, 16], [255, 28, 2], [255, 143, 12]],
                    heat,
                )
            }
            Aurora => {
                let curtain = wave(t / 12.3 - z + 0.19 * wave(t / 9.7 + z));
                let veil = wave(t / 5.8 + z + 0.32);
                let col = ramp(
                    [[45, 2, 132], [6, 42, 224], [0, 223, 140], [49, 255, 86]],
                    0.78 * curtain + 0.22 * veil,
                );
                gain(col, 0.53 + 0.47 * wave(t / 8. - z + 0.3))
            }
            Ocean => {
                let swell = wave(t / 6.7 - z + 0.12 * wave(t / 11.));
                let foam = wave(t / 3.7 + z + 0.3);
                let sea = rgb([0, 5, 72], [0, 105, 234], swell);
                rgb(sea, [71, 248, 255], swell * swell * foam * foam)
            }
            Fire => {
                // A shared draft and small local flames, no per-frame noise.
                let heat = 0.49 * wave(t / 3.75 + 0.15 * z)
                    + 0.29 * wave(t / 1.94 - z)
                    + 0.15 * wave(t / 1.17 + z)
                    + 0.07 * wave(t / 0.85 - z);
                rgb([80, 4, 0], [255, 107, 9], heat * heat)
            }
            Sunset => {
                let horizon = 0.80 * wave(t / 27.0 + 0.25 * z) + 0.20 * wave(t / 12.7 - z);
                ramp(
                    [[29, 3, 102], [164, 7, 90], [255, 42, 25], [255, 128, 26]],
                    horizon,
                )
            }
            Cosmos => {
                let dust = wave(t / 17.2 + z);
                let star = wave(t / 5.4 - z + 0.10 * wave(t / 12.6));
                rgb(
                    rgb([4, 1, 48], [76, 3, 144], dust),
                    [126, 118, 255],
                    star.powi(6) * 0.82,
                )
            }
            Prism => {
                let hue = t / 15.0 + z;
                std::array::from_fn(|j| {
                    let x = wave(hue + 0.25 - j as f32 / 3.);
                    (255. * x * x).round() as u8
                })
            }
            Silk => {
                let breath = wave(t / 7. - 0.16 * z);
                let tail = wave(t / 10.5 - z);
                gain(c, 0.085 + 0.65 * breath * breath + 0.265 * tail)
            }
            Tour => unreachable!(),
        }
    }
}
