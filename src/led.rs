use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

pub type Rgb = [u8; 3];
pub type Frame = [Rgb; 3];
const NO_LED: &str =
    "Нет доступа к девяти RGB-каналам micro:ring1–3. Проверьте модель и права службы.";
const BUSY: &str =
    "Диоды заняты. Отключите штатную подсветку во время разговора и повторите тест без музыки.";
const WRITE: &str = "Не удалось записать яркость или вернуть управление диодами.";

fn read(path: &Path) -> Result<u16, &'static str> {
    fs::read_to_string(path)
        .map_err(|_| NO_LED)?
        .trim()
        .parse()
        .map_err(|_| NO_LED)
}
fn write(path: &Path, value: &str) -> io::Result<()> {
    // Do not create files. Sysfs consumes the entire value in a single write.
    fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(path)?
        .write_all(value.as_bytes())
}
fn active(path: &Path) -> Result<String, &'static str> {
    match fs::read_to_string(path) {
        Ok(s) => s
            .split_whitespace()
            .find_map(|s| s.strip_prefix('[')?.strip_suffix(']'))
            .or_else(|| {
                if matches!(s.trim(), "none" | "led_ring_fb") {
                    Some(s.trim())
                } else {
                    None
                }
            })
            .map(str::to_owned)
            .ok_or(BUSY),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok("none".into()),
        _ => Err(NO_LED),
    }
}
pub fn channel(root: &Path, i: usize) -> PathBuf {
    let name = format!(
        "micro:{}:ring{}",
        ["red", "green", "blue"][i % 3],
        1 + i / 3
    );
    #[cfg(all(test, windows))]
    let name = name.replace(':', "_");
    root.join(name)
}
struct Pin {
    dir: PathBuf,
    max: u16,
    prior: u16,
    last: Option<u16>,
    trigger: String,
    borrowed: bool,
}
pub struct Logo {
    pins: Vec<Pin>,
}
impl Logo {
    pub fn inspect(root: &Path) -> Result<Self, &'static str> {
        let mut pins = Vec::with_capacity(9);
        for i in 0..9 {
            let dir = channel(root, i);
            let max = read(&dir.join("max_brightness"))?;
            let prior = read(&dir.join("brightness"))?;
            if max == 0 || prior > max {
                return Err(NO_LED);
            }
            let trigger = active(&dir.join("trigger"))?;
            if !matches!(trigger.as_str(), "none" | "led_ring_fb") {
                return Err(BUSY);
            }
            pins.push(Pin {
                dir,
                max,
                prior,
                last: None,
                trigger,
                borrowed: false,
            });
        }
        Ok(Self { pins })
    }
    pub fn claim(root: &Path) -> Result<Self, &'static str> {
        let mut leds = Self::inspect(root)?;
        for p in &mut leds.pins {
            if p.trigger != "none" {
                write(&p.dir.join("trigger"), "none").map_err(|_| WRITE)?;
                p.borrowed = true;
            }
        }
        Ok(leds)
    }
    pub fn background(&self, brightness: u32) -> Frame {
        std::array::from_fn(|z| {
            std::array::from_fn(|c| {
                let p = &self.pins[z * 3 + c];
                if p.borrowed {
                    return 0;
                }
                let denom = brightness * p.max as u32;
                ((p.prior as u32 * 25500 + denom / 2) / denom).min(255) as u8
            })
        })
    }
    pub fn paint(&mut self, frame: Frame, brightness: u32) -> Result<(), &'static str> {
        // Yield if another controller has replaced a frame.
        for p in &self.pins {
            if let Some(last) = p.last {
                if read(&p.dir.join("brightness"))? != last
                    || active(&p.dir.join("trigger"))? != "none"
                {
                    return Err(BUSY);
                }
            }
        }
        for (i, p) in self.pins.iter_mut().enumerate() {
            let v = frame[i / 3][i % 3] as u32;
            let out = if v == 0 {
                0
            } else {
                ((v * brightness * p.max as u32 + 12750) / 25500).max(1) as u16
            };
            if p.last != Some(out) {
                write(&p.dir.join("brightness"), &out.to_string()).map_err(|_| WRITE)?;
                p.last = Some(out);
            }
        }
        Ok(())
    }
    pub fn restore(&mut self) -> Result<(), &'static str> {
        let mut failed = false;
        for p in &mut self.pins {
            if !p.borrowed && p.last.is_none() {
                continue;
            }
            let b = p.dir.join("brightness");
            let t = p.dir.join("trigger");
            match active(&t) {
                Ok(a) if a == "none" => {
                    if let Some(last) = p.last.take() {
                        match read(&b) {
                            Ok(current) if current == last => {
                                let target = if p.borrowed { 0 } else { p.prior };
                                failed |= write(&b, &target.to_string()).is_err();
                            }
                            Err(_) => failed = true,
                            _ => {}
                        }
                    }
                    if p.borrowed {
                        failed |= write(&t, &p.trigger).is_err();
                    }
                }
                Ok(_) => p.last = None,
                Err(_) => failed = true,
            }
            p.borrowed = false;
        }
        if failed { Err(WRITE) } else { Ok(()) }
    }
}
impl Drop for Logo {
    fn drop(&mut self) {
        let _ = self.restore();
    }
}
