use crate::{
    sound::{Config, MODES, Meter, Mode, Sample},
    *,
};
use std::sync::Weak;
use tokio::{sync::Notify, time::Instant};

#[derive(Clone, Copy, PartialEq)]
pub enum Change {
    Music(Option<Mode>),
    MusicOff,
    Voice(bool),
    Status,
}
pub const OPS: [&str; 5] = [
    "светомузыка",
    "выключи светомузыку",
    "подсветка голоса",
    "выключи подсветку голоса",
    "статус светомузыки",
];
pub fn command(t: &str) -> Option<Change> {
    let t = t.strip_prefix("логотип ").unwrap_or(t);
    Some(match t {
        "светомузыка"
        | "цветомузыка"
        | "включи светомузыку"
        | "запусти светомузыку"
        | "включи цветомузыку"
        | "в такт музыке" => Change::Music(None),
        "выключи светомузыку"
        | "отключи светомузыку"
        | "останови светомузыку"
        | "выключи цветомузыку" => Change::MusicOff,
        "подсветка голоса" | "включи подсветку голоса" | "включи реакцию на голос" => {
            Change::Voice(true)
        }
        "выключи подсветку голоса" | "отключи подсветку голоса" | "выключи реакцию на голос" => {
            Change::Voice(false)
        }
        "статус светомузыки" | "проверь спектр" => Change::Status,
        _ => {
            let name = t.strip_prefix("включи ").unwrap_or(t);
            let mode = Mode::from_key(name).or_else(|| {
                let key = name
                    .strip_prefix("светомузыка ")
                    .or_else(|| name.strip_prefix("светомузыку "))?;
                MODES.iter().find(|r| norm(r.1) == key).map(|r| r.0)
            })?;
            Change::Music(Some(mode))
        }
    })
}
pub fn menu() -> Value {
    let mut options = vec![
        json!({"value":"cancel","label":"Отмена"}),
        json!({"value":"status","label":"Статус и уровень звука"}),
    ];
    for (_, label, key) in MODES {
        options.push(json!({"value":key,"label":format!("Светомузыка · {label}")}));
    }
    for (v, t) in [
        (OPS[1], "Выключить светомузыку"),
        (OPS[2], "Включить реакцию на голос"),
        (OPS[3], "Выключить реакцию на голос"),
    ] {
        options.push(json!({"value":v,"label":t}));
    }
    json!({"message":"Быстрый выбор до перезапуска или сохранения настроек.","prompt":{"step":"audio","label":"Звук и свет","type":"select","options":options}})
}
pub struct Audio {
    pub cfg: Config,
    pub meter: Meter,
    pub mode: Option<Mode>,
    pub force_mix: bool,
    pub voice: bool,
    pub started: Option<Instant>,
    pub leds: Option<Logo>,
    pub blocked: bool,
    pub shutdown: bool,
    pub notify: Arc<Notify>,
    pub current: Option<Sample>,
    pub fault: Option<&'static str>,
    pub last: Instant,
    pub talking: bool,
    pub guard_until: Option<Instant>,
    pub revision: u64,
}
impl Audio {
    pub fn new(map: &Map<String, Value>) -> Self {
        let cfg = Config::new(map);
        Self {
            cfg,
            voice: cfg.voice,
            mode: cfg.auto_music.then_some(cfg.default_mode),
            force_mix: false,
            meter: Meter::default(),
            started: None,
            leds: None,
            blocked: false,
            shutdown: false,
            notify: Arc::new(Notify::new()),
            current: None,
            fault: None,
            last: Instant::now(),
            talking: false,
            guard_until: None,
            revision: 0,
        }
    }
    pub fn wake(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.notify.notify_one();
    }
    pub fn release(&mut self) -> Result<(), &'static str> {
        if let Some(mut l) = self.leds.take() {
            l.restore()?;
        }
        Ok(())
    }
    pub fn reset(&mut self) -> Result<(), &'static str> {
        self.started = None;
        self.talking = false;
        self.guard_until = None;
        self.meter = Meter::default();
        self.wake();
        self.release()
    }
    pub fn status(&self) -> String {
        let mode = self.mode.map_or("выкл", Mode::label);
        let voice = if self.voice { "вкл" } else { "выкл" };
        let signal = if let Some(e) = self.fault {
            e.to_owned()
        } else if let Some(s) = self.current {
            format!(
                "Уровень {:.0} %, бас {:.0} %, счётчик ударов {}. {}",
                s.level * 100.,
                s.bass * 100.,
                s.count,
                if self.talking {
                    "Ответ Джарвиса."
                } else if s.playing {
                    "Плеер активен."
                } else {
                    "Плеер не отмечен активным."
                }
            )
        } else {
            "Нет замера. Включите светомузыку или дождитесь ответа.".into()
        };
        format!("Светомузыка — {mode}. Голос — {voice}. {signal}")
    }
}
impl State {
    pub fn change(&mut self, op: Change) -> String {
        if op == Change::Status {
            if let Some(error) = self.error {
                return format!("{} {}", error, self.audio.status());
            }
            return self.audio.status();
        }
        let result = match op {
            Change::Music(mode) => {
                if let Err(e) = Logo::inspect(&self.root) {
                    return e.into();
                }
                if self.run.is_some() {
                    if let Err(e) = self.stop() {
                        return e.into();
                    }
                }
                let m = mode.unwrap_or(self.audio.cfg.default_mode);
                self.audio.mode = Some(m);
                self.audio.force_mix = true;
                if let Some(err) = self.audio.fault {
                    format!("Режим «{}» выбран. {err}", m.label())
                } else {
                    format!("Выбран режим «{}».", m.label())
                }
            }
            Change::MusicOff => {
                self.audio.mode = None;
                self.audio.force_mix = false;
                if self.audio.started.is_none() {
                    if let Err(e) = self.audio.reset() {
                        return e.into();
                    }
                }
                "Светомузыка выключена.".into()
            }
            Change::Voice(on) => {
                self.audio.voice = on;
                if on {
                    self.quiet = false;
                } else {
                    self.audio.started = None;
                }
                if on {
                    "Подсветка голоса включена.".into()
                } else {
                    "Подсветка голоса выключена.".into()
                }
            }
            Change::Status => unreachable!(),
        };
        self.error = None;
        self.audio.blocked = false;
        self.audio.wake();
        result
    }
    pub fn speech_event(&mut self, key: &str) {
        match key {
            "dialog.listening" => {
                if self.audio.talking {
                    self.audio.guard_until = Some(Instant::now() + Duration::from_millis(380));
                }
                self.audio.talking = false;
                self.audio.started = None;
                self.quiet = false;
            }
            "dialog.speaking_start" => {
                if self.audio.voice && !self.quiet {
                    if self.run.as_ref().is_some_and(|r| !r.manual) {
                        if let Err(e) = self.stop() {
                            self.error = Some(e);
                            return;
                        }
                    }
                    self.audio.started = Some(Instant::now());
                }
                self.audio.talking = true;
                self.audio.guard_until = Some(Instant::now() + Duration::from_secs(180));
            }
            "dialog.speaking_end" | "dialog.ended" | "dialog.thinking" => {
                if self.audio.talking {
                    self.audio.guard_until = Some(Instant::now() + Duration::from_millis(380));
                }
                self.audio.talking = false;
                self.audio.started = None;
            }
            _ => return,
        }
        self.audio.wake();
    }
    pub fn audio_tick(&mut self, result: Result<Sample, &'static str>, now: Instant) {
        let a = &mut self.audio;
        if a.shutdown || a.blocked {
            return;
        }
        if a.guard_until.is_some_and(|end| now >= end) {
            a.guard_until = None;
            a.talking = false;
            a.started = None;
        }
        let dt = now.duration_since(a.last).as_secs_f32();
        a.last = now;
        let sample = match result {
            Ok(s) => {
                a.fault = None;
                a.current = Some(s);
                s
            }
            Err(e) => {
                a.fault = Some(e);
                a.current = None;
                Sample::default()
            }
        };
        // Trailing speech energy must not become a new beat when the playback flag is false.
        let music = if self.run.is_none()
            && !a.talking
            && (sample.playing || (a.guard_until.is_none() && (a.force_mix || a.cfg.all_output)))
        {
            a.mode
        } else {
            None
        };
        let out = a
            .meter
            .render(&a.cfg, music, &sample, a.started.is_some(), dt);
        if self.run.is_some() || !a.meter.active() {
            if let Err(e) = a.release() {
                self.error = Some(e);
                a.blocked = true;
            }
            return;
        }
        if a.leds.is_none() {
            match Logo::claim(&self.root) {
                Ok(l) => a.leds = Some(l),
                Err(e) => {
                    self.error = Some(e);
                    a.blocked = true;
                    return;
                }
            }
        }
        if let Err(e) = a.leds.as_mut().unwrap().paint(out, self.cfg.level) {
            self.error = Some(a.release().err().unwrap_or(e));
            a.blocked = true;
        }
    }
}

// One request in flight. Never hold the LED lock while waiting for the host.
pub async fn poll(weak: Weak<Mutex<State>>, host: process::HostLink, notify: Arc<Notify>) {
    loop {
        let (revision, needed) = {
            let Some(shared) = weak.upgrade() else { return };
            let s = shared.lock().unwrap();
            let a = &s.audio;
            if a.shutdown {
                return;
            }
            (
                a.revision,
                !a.blocked
                    && ((s.run.is_none() && a.mode.is_some())
                        || a.started.is_some()
                        || a.meter.active()
                        || a.leds.is_some()),
            )
        };
        if !needed {
            notify.notified().await;
            continue;
        }
        let start = Instant::now();
        let data = match tokio::time::timeout(Duration::from_millis(330), host.spectrum()).await {
            Ok(Ok(v)) => Sample::decode(&v),
            _ => Err("Ядро не передало спектр. Проверьте разрешение spectrum."),
        };
        let interval = {
            let Some(shared) = weak.upgrade() else { return };
            let mut s = shared.lock().unwrap();
            if revision != s.audio.revision {
                continue;
            }
            s.audio_tick(data, Instant::now());
            let a = &s.audio;
            if a.started.is_some()
                || a.meter.active()
                || a.current.is_some_and(|v| v.playing && a.mode.is_some())
            {
                a.cfg.interval
            } else if data.is_err() {
                2000
            } else if a.force_mix || a.cfg.all_output {
                180
            } else {
                550
            }
        };
        tokio::select! {
            _=notify.notified()=>{},
            _=tokio::time::sleep_until(start+Duration::from_millis(interval))=>{}
        }
    }
}
