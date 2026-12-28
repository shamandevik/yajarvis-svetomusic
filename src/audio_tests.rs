use super::*;
use crate::sound::{Config, MODES, Meter, Mode, Sample};

fn cfg() -> Config {
    Config::new(&Map::new())
}
#[tokio::test(start_paused = true)]
async fn timer_completion_wakes_music_worker() {
    let f = Fixture::new("wake");
    f.settings(json!({"minutes":1,"music_auto":true}));
    f.action("lava");
    let notify = f.app.0.lock().unwrap().audio.notify.clone();
    notify.notified().await;
    advance(60100).await;
    assert!(
        tokio::time::timeout(Duration::from_millis(20), notify.notified())
            .await
            .is_ok()
    );
    tick(&f, loud());
    assert_ne!(f.frame(), DARK);
}
fn loud() -> Sample {
    Sample {
        playing: true,
        level: 0.66,
        bass: 0.5,
        bands: [0.6; 12],
        ..Sample::default()
    }
}
fn energy(f: Frame) -> u32 {
    f.iter().flatten().map(|&v| v as u32).sum()
}
fn tick(f: &Fixture, s: Sample) {
    let mut state = f.app.0.lock().unwrap();
    let now = state.audio.last + Duration::from_millis(50);
    state.audio_tick(Ok(s), now);
}
fn input() -> Value {
    json!({"available":true,"playing":true,"bands":[0.8,0.6,0.5,0.1,0.4,0.5,0.3,0.7,0.1,0.2,0.3,0.4],"level":0.65,"bass":0.63,"beat":true,"kick":0.89,"hats":0.3,"beat_count":123,"cover":[{"r":255,"g":18,"b":74},{"r":0,"g":128,"b":255}]})
}
#[test]
fn validates_spectrum_and_cover() {
    let mut v = input();
    let s = Sample::decode(&v).unwrap();
    assert_eq!(s.count, 123);
    assert_eq!(s.cover.unwrap()[2], [255, 18, 74]);
    v["cover"] = json!([]);
    assert!(Sample::decode(&v).unwrap().cover.is_none());
    v["available"] = json!(false);
    assert!(Sample::decode(&v).is_err());
    v["available"] = json!(true);
    v["bands"] = json!([1]);
    assert!(Sample::decode(&v).is_err());
    v["bands"] = input()["bands"].take();
    v["kick"] = json!("bad");
    assert!(Sample::decode(&v).is_err());
}
#[test]
fn music_pulses_then_releases() {
    let mut signatures = std::collections::HashSet::new();
    for (mode, _, _) in MODES {
        let mut m = Meter::default();
        let c = cfg();
        let mut s = loud();
        let mut base = DARK;
        for _ in 0..15 {
            base = m.render(&c, Some(mode), &s, false, 0.05);
        }
        s.beat = true;
        s.count = 1;
        s.kick = 0.9;
        let hit = m.render(&c, Some(mode), &s, false, 0.05);
        assert!(energy(hit) > energy(base), "{mode:?} didn't accent kick");
        assert!(signatures.insert(hit));
        for _ in 0..65 {
            m.render(&c, Some(mode), &Sample::default(), false, 0.05);
        }
        assert!(!m.active());
    }
}
#[test]
fn equalizer_splits_low_mid_high() {
    for zone in 0..3 {
        let mut m = Meter::default();
        let mut s = Sample {
            playing: true,
            ..Sample::default()
        };
        if zone == 0 {
            s.bass = 0.8
        } else if zone == 1 {
            s.bands[3..8].fill(0.9)
        } else {
            s.hats = 0.9
        }
        let frame = m.render(&cfg(), Some(Mode::Equalizer), &s, false, 0.05);
        let max = frame
            .iter()
            .enumerate()
            .max_by_key(|(_, c)| *c.iter().max().unwrap())
            .unwrap()
            .0;
        assert_eq!(zone, max)
    }
}
#[test]
fn orbit_counts_one_step_per_beat() {
    let mut m = Meter::default();
    let mut s = loud();
    s.beat = true;
    s.count = 1;
    let mut out = DARK;
    for _ in 0..4 {
        out = m.render(&cfg(), Some(Mode::Orbit), &s, false, 0.05);
    }
    let brightest = |f: Frame| {
        f.iter()
            .enumerate()
            .max_by_key(|(_, c)| *c.iter().max().unwrap())
            .unwrap()
            .0
    };
    assert_eq!(brightest(out), 1);
    s.count = 2;
    out = m.render(&cfg(), Some(Mode::Orbit), &s, false, 0.05);
    assert_eq!(brightest(out), 2);
}
#[test]
fn cover_changes_palette_fallback_still_lights() {
    let s = Sample::decode(&input()).unwrap();
    let a = Meter::default().render(&cfg(), Some(Mode::Album), &s, false, 0.05);
    let b = Meter::default().render(
        &cfg(),
        Some(Mode::Album),
        &Sample { cover: None, ..s },
        false,
        0.05,
    );
    assert_ne!(a, b);
    assert_ne!(b, DARK);
}
#[test]
fn attenuate_bass_and_noise_gate() {
    let s = Sample {
        playing: true,
        bass: 1.,
        kick: 1.,
        ..Sample::default()
    };
    let c = Config { low: 0., ..cfg() };
    assert_eq!(
        Meter::default().render(&c, Some(Mode::Bass), &s, false, 0.05),
        DARK
    );
    let noise = Sample {
        playing: true,
        level: 0.02,
        ..Sample::default()
    };
    assert_eq!(
        Meter::default().render(&cfg(), Some(Mode::Wave), &noise, false, 0.05),
        DARK
    );
}
#[test]
fn speech_envelope_has_attack_release_and_no_mic() {
    for style in 0..3 {
        let mut m = Meter::default();
        let c = Config { style, ..cfg() };
        let mut s = loud();
        s.playing = false;
        assert_eq!(m.render(&c, None, &s, false, 0.05), DARK);
        let a = energy(m.render(&c, None, &s, true, 0.05));
        let mut b = 0;
        for _ in 0..6 {
            b = energy(m.render(&c, None, &s, true, 0.05))
        }
        assert!(b > a && a > 0);
        let end = energy(m.render(&c, None, &Sample::default(), false, 0.05));
        assert!(end > 0 && end < b);
        for _ in 0..28 {
            m.render(&c, None, &Sample::default(), false, 0.05);
        }
        assert!(!m.active());
    }
}
#[tokio::test]
async fn auto_music_manual_mix_and_full_stop() {
    let f = Fixture::new("mix");
    let mut s = loud();
    s.playing = false;
    tick(&f, s);
    assert_eq!(f.frame(), DARK);
    s.playing = true;
    tick(&f, s);
    assert_ne!(f.frame(), DARK);
    f.command("выключи светомузыку");
    tick(&f, s);
    assert_eq!(f.frame(), DARK);
    assert!(
        f.command("включи светомузыку бас")
            .as_str()
            .unwrap()
            .contains("Бас")
    );
    s.playing = false;
    tick(&f, s);
    assert_ne!(f.frame(), DARK);
    f.command("погаси логотип");
    tick(&f, s);
    assert_eq!(f.frame(), DARK);
    assert!(f.command("включи музыку").is_null());
    assert!(f.command("прибавь басы").is_null());
}
#[tokio::test]
async fn music_voice_resume_and_interruption() {
    let f = Fixture::new("voice");
    let s = loud();
    tick(&f, s);
    let music = f.frame();
    f.event("dialog.speaking_start");
    for _ in 0..7 {
        tick(&f, s)
    }
    assert_ne!(f.frame(), music);
    assert_ne!(f.frame(), DARK);
    f.app.dispatch(
        "event",
        json!({"type":"dialog.speaking_end","interrupted":true}),
    );
    for _ in 0..30 {
        tick(&f, s)
    }
    assert_ne!(f.frame(), DARK);
    for _ in 0..60 {
        tick(&f, Sample::default())
    }
    assert_eq!(f.frame(), DARK);
    assert!(f.app.0.lock().unwrap().audio.leds.is_none());
}
#[tokio::test(start_paused = true)]
async fn voice_overlay_returns_to_same_scene() {
    let f = Fixture::new("overlay");
    f.action("lava");
    advance(1800).await;
    let red = f.frame();
    f.event("dialog.speaking_start");
    for _ in 0..9 {
        tick(&f, loud());
        advance(50).await;
    }
    let voice = f.frame();
    assert_ne!(red, voice);
    assert!(voice.iter().all(|px| px[2] > px[0]));
    f.event("dialog.ended");
    for _ in 0..30 {
        tick(&f, Sample::default());
        advance(50).await;
    }
    assert!(f.frame().iter().all(|px| px[0] > px[2]));
    assert!(f.app.0.lock().unwrap().run.is_some());
}
#[tokio::test]
async fn missing_spectrum_and_conflict_do_not_fight() {
    let f = Fixture::new("fault");
    tick(&f, loud());
    for _ in 0..50 {
        let mut a = f.app.0.lock().unwrap();
        let t = a.audio.last + Duration::from_millis(50);
        a.audio_tick(Err("Нет данных"), t);
    }
    assert_eq!(f.frame(), DARK);
    assert!(
        f.command("проверь спектр")
            .as_str()
            .unwrap()
            .contains("Нет данных")
    );
    tick(&f, loud());
    fs::write(f.path(2, "brightness"), "177").unwrap();
    tick(&f, loud());
    tick(&f, loud());
    assert_eq!(f.frame()[0][2], 177);
    assert!(f.app.0.lock().unwrap().audio.blocked);
}
#[tokio::test]
async fn panel_tools_and_persistent_defaults() {
    let f = Fixture::new("options");
    let menu = f
        .app
        .dispatch("panel.action", json!({"action":"audio","step":""}));
    assert_eq!(menu["prompt"]["type"], "select");
    let choose = |v: &str| {
        f.app.dispatch(
            "panel.action",
            json!({"action":"audio","step":"audio","value":v}),
        )
    };
    assert_eq!(choose("cancel")["message"], "Отменено.");
    for (mode, name, key) in MODES {
        assert!(choose(key)["message"].as_str().unwrap().contains(name));
        assert_eq!(f.app.0.lock().unwrap().audio.mode, Some(mode));
        assert!(
            f.app
                .dispatch(
                    "tool",
                    json!({"name":"lite_logo_blink","arguments":{"effect":key}})
                )
                .as_str()
                .unwrap()
                .contains(name)
        );
    }
    f.settings(json!({"music_auto":false,"voice_react":false,"gain":300,"music_mode":"Орбита"}));
    let state = f.app.0.lock().unwrap();
    assert_eq!(state.audio.cfg.default_mode, Mode::Orbit);
    assert_eq!(state.audio.cfg.gain, 2.5);
    assert!(state.audio.mode.is_none() && !state.audio.voice);
}

// Export the actual renderer's frames on generated spectral inputs, never audio.
#[test]
fn export_sound_demo_if_requested() {
    let Some(path) = std::env::var_os("PRISM_SOUND_DEMO") else {
        return;
    };
    let mut bytes = Vec::new();
    for index in 0usize..9 {
        let mut meter = Meter::default();
        let style = index.saturating_sub(6);
        let config = Config {
            style: style as u8,
            ..cfg()
        };
        let voice = index >= 6;
        let mode = MODES.get(index).map(|p| p.0);
        let mut count = 0;
        for i in 0..400 {
            let t = i as f32 / 20.;
            let beat = i % 10 == 0 && (i / 10) % 8 != 6;
            if beat {
                count += 1;
            }
            let kick = if (i / 10) % 8 == 6 {
                0.
            } else {
                (-((i % 10) as f32) / 2.6).exp()
            };
            let hats = (-(((i + 2) % 5) as f32) / 1.5).exp();
            let phrase = (i % 100) < 78;
            let block = if phrase { 1. } else { 0. };
            let syllable = block
                * (0.25 + 0.75 * (t * 12. + (t * 3.).sin()).sin().abs().powf(1.7))
                * (0.62 + 0.33 * (t * 4.4).sin());
            let mut s = Sample {
                level: 0.25 + kick * 0.52 + 0.14 * (t * 6.28).sin(),
                bass: 0.12 + 0.8 * kick,
                kick,
                hats,
                beat,
                count,
                playing: !voice,
                cover: Some([[252, 50, 5], [120, 2, 170], [11, 90, 202]]),
                ..Sample::default()
            };
            for (j, b) in s.bands.iter_mut().enumerate() {
                *b = if voice {
                    syllable * (0.65 + 0.34 * (t * 5. + j as f32 * 0.69).cos())
                } else if j < 3 {
                    s.bass
                } else if j < 8 {
                    0.38 + 0.32 * (t * 5. + j as f32 * 0.22).sin()
                } else {
                    hats * 0.75
                }
            }
            if voice {
                s.level = syllable;
                s.bass = syllable * 0.3;
                s.hats = 0.;
                s.beat = false;
                s.kick = 0.;
            }
            let pixels = meter.render(&config, mode, &s, voice && phrase, 0.05);
            for p in pixels {
                bytes.extend(p)
            }
            for b in s.bands {
                bytes.push((255. * b).round() as u8)
            }
            bytes.push((s.level * 255.) as u8);
        }
    }
    assert_eq!(bytes.len(), 9 * 400 * 22);
    std::fs::write(path, bytes).unwrap();
}
