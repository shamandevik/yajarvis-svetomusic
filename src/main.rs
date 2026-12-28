mod led;
mod reactive;
mod scenes;
mod sound;
use jarvis_plugin_sdk::{Map, Plugin, Response, Value, json, process};
use led::{Frame, Logo, Rgb};
use reactive::{Audio, Change};
use scenes::{SCENES, Scene};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::task::JoinHandle;

const COLORS: &[(&str, Rgb)] = &[
    ("красный", [255, 0, 0]),
    ("оранжевый", [255, 70, 0]),
    ("желтый", [255, 205, 0]),
    ("зеленый", [0, 255, 0]),
    ("бирюзовый", [0, 255, 170]),
    ("голубой", [0, 165, 255]),
    ("синий", [0, 0, 255]),
    ("фиолетовый", [145, 0, 255]),
    ("розовый", [255, 0, 90]),
    ("белый", [255, 255, 255]),
];
const DARK: Frame = [[0; 3]; 3];
const OK: &str = "Мигание запущено.";
const HALT: &str = "Эффект остановлен.";
fn norm(s: &str) -> String {
    let clean = s.to_lowercase().replace('ё', "е");
    let t = clean
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let t = t
        .strip_prefix("джарвис ")
        .or_else(|| t.strip_prefix("jarvis "))
        .unwrap_or(&t);
    t.strip_suffix(" пожалуйста").unwrap_or(t).to_owned()
}
fn voice_name(t: &str) -> Option<&str> {
    // Keep ordinary fireplace commands available to the home integration.
    if matches!(
        t,
        "включи камин"
            | "выключи камин"
            | "отключи камин"
            | "погаси камин"
            | "запусти камин"
            | "останови камин"
    ) {
        return None;
    }
    match t {
        "погаси логотип"
        | "выключи логотип"
        | "останови мигание логотипа"
        | "выключи переливы"
        | "останови световое шоу" => return Some("стоп"),
        "мигай логотипом" | "включи мигание логотипа" => {
            return Some("радуга");
        }
        "проверь логотип" => return Some("проверка"),
        _ => {}
    }
    if let Some(t) = t.strip_prefix("логотип ") {
        return Some(t);
    }
    for stop in ["погаси ", "останови ", "выключи ", "отключи "] {
        if let Some(n) = t.strip_prefix(stop) {
            return scenes::parse(n.strip_prefix("эффект ").unwrap_or(n)).map(|_| "стоп");
        }
    }
    let t = ["запусти ", "включи ", "покажи "]
        .iter()
        .find_map(|p| t.strip_prefix(p))
        .unwrap_or(t);
    let t = t
        .strip_prefix("эффект ")
        .or_else(|| t.strip_prefix("режим "))
        .or_else(|| t.strip_prefix("логотип "))
        .unwrap_or(t);
    scenes::parse(t).map(scenes::title)
}
fn custom(s: &str) -> Option<Rgb> {
    let s = s.trim().strip_prefix('#')?;
    if s.len() != 6 || !s.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(s, 16).ok()?;
    (n != 0).then_some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}
#[derive(Clone, Copy)]
enum Effect {
    Solid(Rgb),
    Rainbow,
    Rgb,
    Chase(Rgb),
}
impl Effect {
    fn frame(self, i: usize) -> Frame {
        match self {
            Self::Solid(c) => [c; 3],
            Self::Rainbow => [COLORS[i % 9].1; 3],
            Self::Rgb => [[255, 0, 0], [0, 255, 0], [0, 0, 255]],
            Self::Chase(c) => {
                let mut f = DARK;
                f[i % 3] = c;
                f
            }
        }
    }
}
enum Action {
    Play(Effect),
    Flow(Scene),
    Stop,
    Check,
}
struct Settings {
    level: u32,
    count: usize,
    delay: Duration,
    color: Option<Rgb>,
    auto: bool,
    speed: f32,
    minutes: u64,
}
impl Settings {
    fn new(map: &Map<String, Value>) -> Self {
        let num = |key: &str, def: u64, lo: u64, hi: u64| {
            map.get(key)
                .and_then(Value::as_f64)
                .map(|x| x.round() as u64)
                .unwrap_or(def)
                .clamp(lo, hi)
        };
        Self {
            level: num("brightness", 30, 1, 100) as u32,
            count: num("count", 9, 1, 30) as usize,
            delay: Duration::from_millis(num("ms", 400, 250, 1000)),
            color: custom(
                map.get("color")
                    .and_then(Value::as_str)
                    .unwrap_or("#00B4FF"),
            ),
            auto: map.get("auto").and_then(Value::as_bool) == Some(true),
            speed: num("speed", 100, 50, 175) as f32 / 100.,
            minutes: num("minutes", 15, 0, 120),
        }
    }
    fn parse(&self, name: &str) -> Option<Result<Action, &'static str>> {
        let bad = "Задайте цвет в формате #00B4FF. Чёрный не светится.";
        if let Some(scene) = scenes::parse(name) {
            if scene == Scene::Silk && self.color.is_none() {
                return Some(Err(bad));
            }
            return Some(Ok(Action::Flow(scene)));
        }
        let effect = match name {
            "радуга" => Effect::Rainbow,
            "три цвета" => Effect::Rgb,
            "по кругу" | "мой цвет" => match self.color {
                Some(c) if name == "по кругу" => Effect::Chase(c),
                Some(c) => Effect::Solid(c),
                None => return Some(Err(bad)),
            },
            "стоп" | "отмена" | "выключи" => return Some(Ok(Action::Stop)),
            "проверка" => return Some(Ok(Action::Check)),
            _ => Effect::Solid(COLORS.iter().find(|(k, _)| *k == name)?.1),
        };
        Some(Ok(Action::Play(effect)))
    }
}
struct Run {
    leds: Logo,
    task: JoinHandle<()>,
    manual: bool,
    frame: Frame,
}
struct State {
    audio: Audio,
    root: PathBuf,
    cfg: Settings,
    run: Option<Run>,
    error: Option<&'static str>,
    quiet: bool,
}
impl State {
    fn stop(&mut self) -> Result<(), &'static str> {
        let reactive = self.audio.reset();
        if let Some(mut run) = self.run.take() {
            run.task.abort();
            run.leds.restore()?;
        }
        reactive
    }
    // A single-thread Tokio runtime serializes frames with incoming SDK requests.
    fn play(
        &mut self,
        shared: &Arc<Mutex<Self>>,
        fx: Effect,
        manual: bool,
    ) -> Result<(), &'static str> {
        self.stop()?;
        self.error = None;
        let mut leds = Logo::claim(&self.root)?;
        let Settings {
            level,
            count,
            delay,
            ..
        } = self.cfg;
        leds.paint(fx.frame(0), level)?;
        let weak = Arc::downgrade(shared);
        let task = tokio::spawn(async move {
            for step in 1..=count * 2 {
                tokio::time::sleep(delay).await;
                let Some(shared) = weak.upgrade() else { return };
                let mut s = shared.lock().unwrap();
                let Some(run) = &mut s.run else { return };
                let result = if step == count * 2 {
                    Ok(())
                } else {
                    let frame = if step % 2 == 0 {
                        fx.frame(step / 2)
                    } else {
                        DARK
                    };
                    run.frame = frame;
                    run.leds.paint(frame, level)
                };
                if step == count * 2 || result.is_err() {
                    let mut done = s.run.take().unwrap();
                    let restore = done.leds.restore();
                    s.error = restore.err().or(result.err());
                    s.audio.blocked = s.error.is_some();
                    s.audio.wake();
                    if let Some(e) = s.error {
                        eprintln!("lite-logo: {e}");
                    }
                    return;
                }
            }
        });
        self.run = Some(Run {
            leds,
            task,
            manual,
            frame: fx.frame(0),
        });
        Ok(())
    }
    fn flow(&mut self, shared: &Arc<Mutex<Self>>, scene: Scene) -> Result<(), &'static str> {
        self.audio.reset()?;
        let level = self.cfg.level;
        // Keep ownership across transitions. Releasing triggers here would produce a black flash.
        let (mut leds, from) = if let Some(old) = self.run.take() {
            old.task.abort();
            (old.leds, old.frame)
        } else {
            let leds = Logo::claim(&self.root)?;
            let start = leds.background(level);
            (leds, start)
        };
        let base = leds.background(level);
        leds.paint(from, level)?;
        self.error = None;
        let speed = self.cfg.speed;
        let duration = self.cfg.minutes * 60;
        let color = self.cfg.color.unwrap_or([0, 180, 255]);
        let weak = Arc::downgrade(shared);
        let task = tokio::spawn(async move {
            let start = tokio::time::Instant::now();
            let dt = Duration::from_millis(50);
            let mut ticks = tokio::time::interval_at(start + dt, dt);
            ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                ticks.tick().await;
                let elapsed = start.elapsed().as_secs_f32();
                let Some(shared) = weak.upgrade() else { return };
                let mut s = shared.lock().unwrap();
                let f = scene.frame(elapsed * speed, color);
                let f = if elapsed < 1.25 {
                    scenes::blend(from, f, elapsed / 1.25)
                } else {
                    f
                };
                let remaining = duration as f32 - elapsed;
                let f = if duration > 0 && remaining < 2. {
                    scenes::blend(base, f, remaining / 2.)
                } else {
                    f
                };
                let f = if s.audio.cfg.overlay {
                    s.audio.meter.overlay(f)
                } else {
                    f
                };
                let Some(run) = &mut s.run else { return };
                let result = run.leds.paint(f, level);
                run.frame = f;
                if (duration > 0 && remaining <= 0.) || result.is_err() {
                    let mut done = s.run.take().unwrap();
                    s.error = done.leds.restore().err().or(result.err());
                    s.audio.blocked = s.error.is_some();
                    s.audio.wake();
                    if let Some(e) = s.error {
                        eprintln!("lite-logo: {e}");
                    }
                    return;
                }
            }
        });
        self.run = Some(Run {
            leds,
            task,
            manual: true,
            frame: from,
        });
        Ok(())
    }
    fn action(
        &mut self,
        shared: &Arc<Mutex<Self>>,
        a: Action,
    ) -> Result<&'static str, &'static str> {
        match a {
            Action::Stop => {
                self.quiet = true;
                let was_on =
                    self.run.is_some() || self.audio.leds.is_some() || self.audio.force_mix;
                self.audio.mode = None;
                self.audio.force_mix = false;
                self.stop()?;
                if let Some(e) = self.error.take() {
                    return Err(e);
                }
                Ok(if was_on {
                    HALT
                } else {
                    "Свечение уже выключено."
                })
            }
            Action::Check => {
                Logo::inspect(&self.root)?;
                self.audio.blocked = false;
                self.audio.wake();
                if let Some(e) = self.error.take() {
                    return Err(e);
                }
                Ok("Найдены три RGB-зоны. Нажмите «Три цвета» для проверки свечения.")
            }
            Action::Play(fx) => {
                self.play(shared, fx, true)?;
                self.quiet = true;
                Ok(OK)
            }
            Action::Flow(scene) => {
                self.flow(shared, scene)?;
                self.quiet = false;
                Ok(scenes::response(scene))
            }
        }
    }
    fn event(&mut self, shared: &Arc<Mutex<Self>>, key: &str) {
        self.speech_event(key);
        if self.audio.voice && key == "dialog.speaking_start" {
            return;
        }
        if self.audio.voice
            && self.run.is_none()
            && matches!(key, "dialog.speaking_end" | "dialog.ended")
        {
            return;
        }
        if !self.cfg.auto || self.run.as_ref().is_some_and(|r| r.manual) {
            return;
        }
        let color = match key {
            "dialog.listening" => {
                self.quiet = false;
                [0, 165, 255]
            }
            "dialog.thinking" => [145, 0, 255],
            "dialog.speaking_start" => [0, 255, 170],
            "dialog.speaking_end" | "dialog.ended" => {
                if let Err(e) = self.stop() {
                    self.error = Some(e)
                }
                return;
            }
            _ => return,
        };
        if !self.quiet {
            if let Err(e) = self.play(shared, Effect::Solid(color), false) {
                self.error = Some(e)
            }
        }
    }
}
struct App(Arc<Mutex<State>>);
impl App {
    fn new(root: PathBuf, map: Map<String, Value>) -> Self {
        Self(Arc::new(Mutex::new(State {
            audio: Audio::new(&map),
            root,
            cfg: Settings::new(&map),
            run: None,
            error: None,
            quiet: false,
        })))
    }
    fn dispatch(&self, method: &str, p: Value) -> Value {
        let mut s = self.0.lock().unwrap();
        let name = match method {
            "command" => {
                let t = norm(p.as_str().unwrap_or(""));
                if let Some(op) = reactive::command(&t) {
                    return json!(s.change(op));
                }
                let Some(name) = voice_name(&t) else {
                    return Value::Null;
                };
                name.to_owned()
            }
            "tool" if p["name"] == "lite_logo_blink" => {
                let t = norm(p["arguments"]["effect"].as_str().unwrap_or(""));
                if let Some(op) = reactive::command(&t) {
                    return json!(s.change(op));
                }
                t
            }
            "panel.action" => {
                if p["action"] == "audio" {
                    let step = p["step"].as_str().unwrap_or("");
                    if step.is_empty() {
                        return reactive::menu();
                    }
                    if step != "audio" {
                        return json!({"message":"Неизвестный шаг."});
                    }
                    let v = p["value"].as_str().unwrap_or("");
                    if v == "cancel" {
                        return json!({"message":"Отменено."});
                    }
                    let op = if v == "status" {
                        Some(Change::Status)
                    } else {
                        reactive::command(v)
                    };
                    return json!({"message":op.map(|op|s.change(op)).unwrap_or_else(||"Нет такого режима.".to_string())});
                }
                if !p["step"].as_str().unwrap_or("").is_empty() {
                    return json!({"message":"Неизвестный шаг."});
                }
                match p["action"].as_str().unwrap_or("") {
                    "rainbow" => "радуга",
                    "rgb" => "три цвета",
                    "chase" => "по кругу",
                    "custom" => "мой цвет",
                    "stop" => "стоп",
                    "check" => "проверка",
                    k => match SCENES.iter().find(|r| r.1 == k) {
                        Some(r) => r.2,
                        None => return json!({"message":"Нет такой кнопки."}),
                    },
                }
                .into()
            }
            "event" => {
                s.event(&self.0, p["type"].as_str().unwrap_or(""));
                return Value::Null;
            }
            _ => return Value::Null,
        };
        let text = match s.cfg.parse(&name) {
            Some(action) => action
                .and_then(|a| s.action(&self.0, a))
                .unwrap_or_else(|e| e),
            None if method == "command" => return Value::Null,
            None => "Эффект не поддерживается.",
        };
        if method == "panel.action" {
            json!({"message":text})
        } else {
            json!(text)
        }
    }
}
impl Plugin for App {
    fn request(&self, method: &str, p: Value) -> Response<'_> {
        let answer = self.dispatch(method, p);
        Box::pin(async move { Ok(answer) })
    }
    fn tools(&self) -> Vec<Value> {
        let mut choices = vec![
            "радуга",
            "три цвета",
            "по кругу",
            "мой цвет",
            "стоп",
            "проверка",
        ];
        choices.extend(COLORS.iter().map(|(name, _)| *name));
        choices.extend(SCENES.iter().map(|r| r.2));
        choices.extend(reactive::OPS);
        choices.extend(sound::MODES.iter().map(|r| r.2));
        vec![json!({"type":"function","name":"lite_logo_blink",
          "description":"Свет логотипа колонки. Для подсветки в такт выбери светомузыка или музыка бас, музыка волна, музыка эквалайзер, музыка орбита, музыка обложка, музыка магма. Подсветка голоса реагирует на ответ Джарвиса. Лава-лампа и другие сцены по названию. Стоп гасит логотип. Не включает музыку или домашний свет.",
          "parameters":{"type":"object","properties":{"effect":{"type":"string","enum":choices}},"required":["effect"]}})]
    }
    fn configure(&self, map: Map<String, Value>) {
        let mut s = self.0.lock().unwrap();
        let restore_error = s.stop().err();
        s.cfg = Settings::new(&map);
        let notify = s.audio.notify.clone();
        let revision = s.audio.revision;
        s.audio = Audio::new(&map);
        s.audio.notify = notify;
        s.audio.revision = revision;
        s.audio.wake();
        s.error = restore_error;
        s.quiet = false;
    }
    fn stop(&self) {
        let mut s = self.0.lock().unwrap();
        s.audio.shutdown = true;
        if let Err(e) = s.stop() {
            eprintln!("lite-logo: {e}")
        }
    }
}
#[tokio::main(flavor = "current_thread")]
async fn main() -> std::io::Result<()> {
    process::serve_rpc(|init, host| {
        let app = App::new("/sys/class/leds".into(), init.settings);
        let notify = app.0.lock().unwrap().audio.notify.clone();
        tokio::spawn(reactive::poll(Arc::downgrade(&app.0), host, notify));
        Ok(Box::new(app))
    })
    .await
}
#[cfg(test)]
mod tests;
