use super::*;
#[path = "audio_tests.rs"]
mod audio_tests;
use std::fs;

struct Fixture {
    app: App,
    root: PathBuf,
}
impl Fixture {
    fn new(id: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "prism-{}-{}-{}",
            std::process::id(),
            id,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        for n in 0..9 {
            let d = led::channel(&root, n);
            fs::create_dir(&d).unwrap();
            fs::write(d.join("brightness"), "0").unwrap();
            fs::write(d.join("max_brightness"), "255").unwrap();
            fs::write(d.join("trigger"), "[none] timer led_ring_fb").unwrap();
        }
        let app = App::new(root.clone(), Map::new());
        Self { app, root }
    }
    fn path(&self, i: usize, file: &str) -> PathBuf {
        led::channel(&self.root, i).join(file)
    }
    fn frame(&self) -> Frame {
        std::array::from_fn(|i| {
            std::array::from_fn(|j| {
                fs::read_to_string(self.path(i * 3 + j, "brightness"))
                    .unwrap()
                    .parse()
                    .unwrap()
            })
        })
    }
    fn action(&self, id: &str) -> String {
        self.app
            .dispatch("panel.action", json!({"action":id,"step":"","value":""}))["message"]
            .as_str()
            .unwrap()
            .into()
    }
    fn command(&self, cmd: &str) -> Value {
        self.app.dispatch("command", json!(cmd))
    }
    fn event(&self, key: &str) {
        self.app.dispatch("event", json!({"type":key}));
    }
    fn settings(&self, v: Value) {
        self.app.configure(v.as_object().unwrap().clone())
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        self.app.stop();
        for n in 0..9 {
            for key in ["trigger", "brightness", "max_brightness"] {
                let _ = fs::remove_file(self.path(n, key));
            }
            fs::remove_dir(led::channel(&self.root, n)).unwrap();
        }
        fs::remove_dir(&self.root).unwrap();
    }
}

#[tokio::test]
async fn three_zones_and_cancel() {
    let f = Fixture::new("rgb");
    assert!(f.action("check").contains("три RGB"));
    assert_eq!(f.frame(), DARK);
    assert_eq!(f.action("rgb"), OK);
    assert_eq!(f.frame(), [[77, 0, 0], [0, 77, 0], [0, 0, 77]]);
    assert_eq!(f.command("погаси логотип"), HALT);
    tokio::time::sleep(Duration::from_millis(850)).await;
    assert_eq!(f.frame(), DARK);
    assert!(f.app.0.lock().unwrap().run.is_none());
}
#[tokio::test]
async fn natural_end_restores_snapshot() {
    let f = Fixture::new("end");
    fs::write(f.path(0, "brightness"), "12").unwrap();
    f.settings(json!({"count":1,"ms":250}));
    assert_eq!(f.command("логотип зелёный"), OK);
    assert_eq!(f.frame(), [[0, 77, 0]; 3]);
    tokio::time::sleep(Duration::from_millis(320)).await;
    assert_eq!(f.frame(), DARK);
    tokio::time::sleep(Duration::from_millis(350)).await;
    assert_eq!(f.frame()[0], [12, 0, 0]);
    assert!(f.app.0.lock().unwrap().run.is_none());
}
#[tokio::test]
async fn missing_channel_writes_nothing() {
    let f = Fixture::new("missing");
    fs::remove_file(f.path(8, "max_brightness")).unwrap();
    assert_ne!(f.action("rainbow"), OK);
    assert_eq!(f.frame(), DARK);
}
#[tokio::test]
async fn busy_trigger_writes_nothing() {
    let f = Fixture::new("busy");
    fs::write(f.path(8, "trigger"), "none [timer]").unwrap();
    assert!(f.action("custom").contains("заняты"));
    assert_eq!(f.frame(), DARK);
}
#[tokio::test]
async fn restore_trigger_and_skip_mute() {
    let f = Fixture::new("restore");
    fs::write(f.path(0, "trigger"), "none [led_ring_fb]").unwrap();
    let unrelated = f.root.join("micro_red_mute");
    fs::write(&unrelated, "77").unwrap();
    assert_eq!(f.action("chase"), OK);
    assert_eq!(fs::read_to_string(f.path(0, "trigger")).unwrap(), "none");
    f.app.stop();
    assert_eq!(
        fs::read_to_string(f.path(0, "trigger")).unwrap(),
        "led_ring_fb"
    );
    assert_eq!(fs::read_to_string(&unrelated).unwrap(), "77");
    fs::remove_file(unrelated).unwrap();
}
#[tokio::test]
async fn yield_to_external_writer() {
    let f = Fixture::new("conflict");
    f.settings(json!({"ms":250}));
    assert_eq!(f.action("rgb"), OK);
    fs::write(f.path(0, "brightness"), "17").unwrap();
    tokio::time::sleep(Duration::from_millis(350)).await;
    assert!(f.action("check").contains("заняты"));
    assert_eq!(f.frame(), [[17, 0, 0], [0, 0, 0], [0, 0, 0]]);
}
#[tokio::test]
async fn rejects_bad_color_and_noncommands() {
    let f = Fixture::new("ignored");
    f.settings(json!({"color":"#000000"}));
    assert_ne!(f.action("custom"), OK);
    for cmd in [
        "логотип банка",
        "выключи свет",
        "стоп",
        "отмена",
        "погаси логотип телевизора",
    ] {
        assert_eq!(f.command(cmd), Value::Null);
    }
    assert!(f.app.dispatch("tool", json!({"name":"other"})).is_null());
    assert_eq!(f.frame(), DARK);
}
#[tokio::test]
async fn events_and_manual_override() {
    let f = Fixture::new("events");
    f.event("dialog.listening");
    assert_eq!(f.frame(), DARK);
    f.settings(json!({"auto":true,"brightness":100,"voice_react":false}));
    f.event("dialog.listening");
    assert_eq!(f.frame(), [[0, 165, 255]; 3]);
    f.event("dialog.thinking");
    assert_eq!(f.frame(), [[145, 0, 255]; 3]);
    f.event("dialog.speaking_start");
    assert_eq!(f.frame(), [[0, 255, 170]; 3]);
    f.event("dialog.ended");
    assert_eq!(f.frame(), DARK);
    assert_eq!(f.command("логотип синий"), OK);
    f.event("dialog.speaking_start");
    assert_eq!(f.frame(), [[0, 0, 255]; 3]);
    assert_eq!(f.action("stop"), HALT);
    f.event("dialog.speaking_start");
    assert_eq!(f.frame(), DARK);
}
#[tokio::test]
async fn tool_and_replacement() {
    let f = Fixture::new("tool");
    f.settings(json!({"color":"#abcdef","brightness":100,"ms":250}));
    assert_eq!(
        f.app.dispatch(
            "tool",
            json!({"name":"lite_logo_blink","arguments":{"effect":"мой цвет"}})
        ),
        OK
    );
    assert_eq!(f.frame(), [[171, 205, 239]; 3]);
    assert_eq!(f.action("rainbow"), OK);
    assert_eq!(f.frame(), [[255, 0, 0]; 3]);
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(f.frame(), [[255, 70, 0]; 3]);
    f.settings(json!({}));
    assert_eq!(f.frame(), DARK);
}
#[test]
fn bounds_and_chase() {
    let cfg = Settings::new(
        json!({"count":999,"brightness":400,"ms":0})
            .as_object()
            .unwrap(),
    );
    assert_eq!(cfg.level, 100);
    assert_eq!(cfg.count, 30);
    assert_eq!(cfg.delay, Duration::from_millis(250));
    let c = [15, 33, 180];
    for i in 0..9 {
        let f = Effect::Chase(c).frame(i);
        assert_eq!(f[i % 3], c);
        assert_eq!(f.iter().filter(|v| **v == c).count(), 1);
    }
}
#[test]
fn commands_do_not_capture_other_devices() {
    for raw in [
        "Джарвис, Лава-лампа!",
        "лава лампа",
        "включи лава лампу пожалуйста",
        "лавалампа",
        "Логотип лава",
        "запусти эффект лава-лампа",
    ] {
        assert_eq!(
            scenes::parse(voice_name(&norm(raw)).unwrap()),
            Some(Scene::Lava)
        );
    }
    for raw in [
        "выключи камин",
        "включи камин",
        "лава лампа в спальне",
        "что такое лава лампа",
        "погаси свет",
        "поставь песню океан",
        "световое шоу в комнате",
    ] {
        assert!(voice_name(&norm(raw)).is_none());
    }
    assert_eq!(voice_name("выключи лава лампу"), Some("стоп"));
}
#[test]
fn continuous_and_distinct() {
    let mut signatures = std::collections::HashSet::new();
    for (scene, _, key, _) in SCENES {
        let color = [0, 180, 255];
        let mut last = scene.frame(0., color);
        let mut trace = vec![];
        let mut max_delta = 0;
        for i in 1..=8000 {
            let frame = scene.frame(i as f32 / 20., color);
            assert!(frame != DARK, "blackout {key} {i}");
            for (p, q) in last.iter().flatten().zip(frame.iter().flatten()) {
                max_delta = max_delta.max(p.abs_diff(*q))
            }
            if i % 10 == 0 {
                trace.push(frame);
            }
            last = frame;
        }
        eprintln!("{key} max channel delta {max_delta}");
        assert!(max_delta <= 35, "jump {key}: {max_delta}");
        assert!(trace.windows(2).any(|p| p[0] != p[1]));
        assert!(trace.iter().any(|f| f[0] != f[1] && f[1] != f[2]));
        assert!(signatures.insert(trace));
    }
}

#[tokio::test]
async fn scenes_match_buttons_and_tool() {
    let f = Fixture::new("routes");
    let manifest = include_str!("../plugin.json");
    let tools = f.app.tools();
    let choices = tools[0]["parameters"]["properties"]["effect"]["enum"]
        .as_array()
        .unwrap();
    for (scene, id, key, answer) in SCENES {
        assert!(manifest.contains(&format!("\"id\":\"{id}\"")));
        assert!(choices.contains(&json!(key)));
        assert_eq!(scenes::parse(key), Some(scene));
        assert_eq!(f.action(id), answer);
        assert_eq!(f.command(key), answer);
        assert_eq!(
            f.app.dispatch(
                "tool",
                json!({"name":"lite_logo_blink","arguments":{"effect":key}})
            ),
            answer
        );
        assert_eq!(f.action("stop"), HALT);
    }
}
async fn advance(ms: u64) {
    tokio::task::yield_now().await;
    tokio::time::advance(Duration::from_millis(ms)).await;
    tokio::task::yield_now().await;
}
#[tokio::test(start_paused = true)]
async fn crossfade_never_releases_the_logo() {
    let f = Fixture::new("blend");
    f.settings(json!({"brightness":100,"minutes":0,"auto":true}));
    assert!(
        f.command("Джарвис, Лава-лампа!")
            .as_str()
            .unwrap()
            .contains("включена")
    );
    advance(1300).await;
    let a = f.frame();
    assert_ne!(a, DARK);
    f.action("aurora");
    assert_eq!(f.frame(), a);
    f.event("dialog.ended");
    for _ in 0..28 {
        advance(50).await;
        assert_ne!(f.frame(), DARK)
    }
    assert_ne!(a, f.frame());
    advance(7201000).await;
    assert_ne!(f.frame(), DARK);
    assert_eq!(f.command("погаси логотип"), HALT);
    advance(500).await;
    assert_eq!(f.frame(), DARK);
}
#[tokio::test(start_paused = true)]
async fn soft_timeout_and_restore() {
    let f = Fixture::new("timeout");
    f.settings(json!({"minutes":1,"brightness":100}));
    fs::write(f.path(3, "brightness"), "12").unwrap();
    let initial = f.frame();
    f.action("ocean");
    assert_eq!(f.frame(), initial);
    advance(2200).await;
    assert_ne!(f.frame(), initial);
    advance(57700).await;
    assert!(
        f.frame()
            .iter()
            .flatten()
            .zip(initial.iter().flatten())
            .all(|(a, b)| a.abs_diff(*b) < 5)
    );
    advance(200).await;
    assert!(f.app.0.lock().unwrap().run.is_none());
    assert_eq!(f.frame(), initial);
}
#[tokio::test(start_paused = true)]
async fn scene_yields_to_another_writer() {
    let f = Fixture::new("handoff");
    f.action("lava");
    advance(1250).await;
    fs::write(f.path(6, "brightness"), "201").unwrap();
    advance(100).await;
    assert_eq!(f.frame()[2][0], 201);
    assert!(f.action("check").contains("заняты"));
    assert!(f.app.0.lock().unwrap().run.is_none());
}
#[tokio::test]
async fn settings_migration_and_limits() {
    let f = Fixture::new("migrate");
    f.settings(json!({"brightness":45,"color":"#b3aacc","count":6,"ms":300,"auto":true}));
    {
        let state = f.app.0.lock().unwrap();
        let c = &state.cfg;
        assert_eq!(
            (c.level, c.speed, c.minutes, c.color, c.count, c.auto),
            (45, 1.0, 15, Some([179, 170, 204]), 6, true)
        );
    }
    f.settings(json!({"speed":600,"minutes":9999,"color":"#000000"}));
    assert!(f.action("silk").contains("цвет"));
    let state = f.app.0.lock().unwrap();
    assert_eq!((state.cfg.minutes, state.cfg.speed), (120, 1.75));
}
#[test]
fn export_preview_if_requested() {
    if let Some(path) = std::env::var_os("PRISM_PREVIEW") {
        let mut buf = Vec::new();
        for (scene, _, _, _) in SCENES {
            let n = if scene == Scene::Tour {
                176 * 20
            } else {
                45 * 20
            };
            for i in 0..n {
                for zone in scene.frame(i as f32 / 20., [0, 180, 255]) {
                    buf.extend(zone)
                }
            }
        }
        fs::write(path, buf).unwrap();
    }
}
