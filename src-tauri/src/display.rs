//! Platformdan bağımsız ekran yöneticisi (Parla DisplayManager / Displays.swift karşılığı).

use crate::color::{self, TEMP_MAX, TEMP_MIN};
use crate::plat;
use crate::state::{self, Config, DisplayProfile, Preset, ALL};
use serde::Serialize;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const VCP_BRIGHTNESS: u8 = 0x10;
pub const VCP_CONTRAST: u8 = 0x12;
pub const VCP_INPUT: u8 = 0x60;

/// VCP 0x60 değerleri için ad (MCCS). Bilinmeyen kod: "Giriş 0xNN".
pub fn input_name(code: i32) -> String {
    let n = match code {
        0x01 => "VGA 1", 0x02 => "VGA 2", 0x03 => "DVI 1", 0x04 => "DVI 2",
        0x05 => "Composite 1", 0x06 => "Composite 2", 0x07 => "S-Video 1", 0x08 => "S-Video 2",
        0x09 => "Tuner 1", 0x0A => "Tuner 2", 0x0B => "Tuner 3",
        0x0C => "Component 1", 0x0D => "Component 2", 0x0E => "Component 3",
        0x0F => "DisplayPort 1", 0x10 => "DisplayPort 2", 0x11 => "HDMI 1", 0x12 => "HDMI 2",
        0x13 => "HDMI 3", 0x14 => "HDMI 4", 0x1B => "USB-C",
        _ => return format!("Giriş 0x{:02X}", code),
    };
    n.to_string()
}

/// Yetenek dizgesinden "60(0F 11 1B)" grubundaki giriş kodları.
pub fn parse_input_codes(caps: &str) -> Vec<i32> {
    let b = caps.as_bytes();
    let mut i = 0;
    while i + 3 <= b.len() {
        let boundary = i == 0 || b[i - 1] == b' ' || b[i - 1] == b'(';
        if boundary && caps[i..].starts_with("60(") {
            if let Some(end) = caps[i + 3..].find(')') {
                return caps[i + 3..i + 3 + end]
                    .split_whitespace()
                    .filter_map(|t| i32::from_str_radix(t, 16).ok())
                    .collect();
            }
        }
        i += 1;
    }
    vec![]
}

static INPUT_CACHE: std::sync::Mutex<Option<std::collections::HashMap<String, (Option<Vec<i32>>, u8)>>> = std::sync::Mutex::new(None);

/// Monitörün gerçekten desteklediği giriş kodları; ekran başına bir kez okunur (başarısızlıkta en çok 3 deneme).
fn supported_inputs(id: &str, n: &plat::Native) -> Option<Vec<i32>> {
    {
        let g = INPUT_CACHE.lock().unwrap();
        if let Some((v, tries)) = g.as_ref().and_then(|m| m.get(id)) {
            if v.is_some() || *tries >= 3 {
                return v.clone();
            }
        }
    }
    let v = plat::ddc_capabilities(n).map(|c| parse_input_codes(&c)).filter(|v| !v.is_empty());
    let mut g = INPUT_CACHE.lock().unwrap();
    let m = g.get_or_insert_with(Default::default);
    let tries = m.get(id).map(|e| e.1).unwrap_or(0) + 1;
    m.insert(id.to_string(), (v.clone(), tries));
    v
}

pub const KNOWN_INPUTS: &[(i32, &str)] = &[
    (0x0F, "DisplayPort 1"),
    (0x10, "DisplayPort 2"),
    (0x11, "HDMI 1"),
    (0x12, "HDMI 2"),
    (0x1B, "USB-C"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Ddc,
    Builtin,
    Software,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InputOption {
    pub code: i32,
    pub name: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayDto {
    pub id: String,
    pub name: String,
    pub system_name: String,
    pub builtin: bool,
    pub mode: Mode,
    pub brightness: i32,
    pub contrast: i32,
    pub temperature: i32,
    pub has_contrast: bool,
    pub input_code: i32,
    pub inputs: Vec<InputOption>,
}

pub struct Display {
    pub id: String,
    pub system_name: String,
    pub builtin: bool,
    pub mode: Mode,
    pub brightness: i32,
    pub contrast: i32,
    pub temperature: i32,
    pub input_code: i32,
    pub supported_inputs: Option<Vec<i32>>,
    pub has_contrast: bool,
    pub bright_max: i32,
    pub contrast_max: i32,
    pub native: plat::Native,
}

// ------------------------------------------------------------------ yazma işçisi

type Job = Box<dyn FnOnce() + Send>;
enum Msg {
    Job(String, Job),
    Flush(Sender<()>),
}

/// DDC yazmaları yavaştır: aynı anahtara gelen işler birleştirilir, son değer uygulanır.
pub struct Worker {
    tx: Sender<Msg>,
}

impl Worker {
    pub fn new() -> Self {
        let (tx, rx) = channel::<Msg>();
        std::thread::spawn(move || {
            let mut pending: Vec<(String, Job)> = vec![];
            loop {
                let msg = if pending.is_empty() {
                    match rx.recv() {
                        Ok(m) => Some(m),
                        Err(_) => break,
                    }
                } else {
                    match rx.recv_timeout(Duration::from_millis(120)) {
                        Ok(m) => Some(m),
                        Err(RecvTimeoutError::Timeout) => None,
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                };
                match msg {
                    Some(Msg::Job(key, job)) => {
                        if let Some(slot) = pending.iter_mut().find(|(k, _)| *k == key) {
                            slot.1 = job;
                        } else {
                            pending.push((key, job));
                        }
                    }
                    Some(Msg::Flush(done)) => {
                        for (_, j) in pending.drain(..) {
                            j();
                        }
                        let _ = done.send(());
                    }
                    None => {
                        for (_, j) in pending.drain(..) {
                            j();
                        }
                    }
                }
            }
        });
        Worker { tx }
    }
    pub fn submit(&self, key: String, job: impl FnOnce() + Send + 'static) {
        let _ = self.tx.send(Msg::Job(key, Box::new(job)));
    }
    pub fn flush(&self) {
        let (s, r) = channel();
        if self.tx.send(Msg::Flush(s)).is_ok() {
            let _ = r.recv_timeout(Duration::from_secs(10));
        }
    }
}


// ------------------------------------------------------------------ donanım okuma (kilitsiz)

#[derive(Default)]
pub struct HwReading {
    pub builtin: Option<i32>,
    pub brightness: Option<(i32, i32)>,
    pub contrast: Option<(i32, i32)>,
    pub input: Option<i32>,
    pub inputs: Option<Vec<i32>>,
    pub ddc_failed: bool,
}

/// Yavaş DDC/CI okumaları; yönetici kilidi tutulmadan çağrılmalıdır.
pub fn read_hw(id: &str, mode: Mode, n: &plat::Native) -> HwReading {
    let mut r = HwReading::default();
    match mode {
        Mode::Builtin => r.builtin = plat::builtin_get(n),
        Mode::Ddc => {
            r.brightness = plat::ddc_get(n, VCP_BRIGHTNESS).or_else(|| {
                std::thread::sleep(std::time::Duration::from_millis(80));
                plat::ddc_get(n, VCP_BRIGHTNESS)
            });
            if r.brightness.is_none() {
                r.ddc_failed = true;
            } else {
                r.contrast = plat::ddc_get(n, VCP_CONTRAST);
                r.input = plat::ddc_get(n, VCP_INPUT).map(|(c, _)| c & 0xFF);
                r.inputs = supported_inputs(id, n);
            }
        }
        Mode::Software => {}
    }
    r
}

fn apply_reading(d: &mut Display, r: HwReading) {
    if let Some(b) = r.builtin {
        d.brightness = b;
    }
    if r.ddc_failed && !d.has_contrast && d.supported_inputs.is_none() {
        d.mode = Mode::Software; // İlk DDC yanıtı yok → yazılımsal yedek (geçici I2C hatasında mevcut DDC'yi düşürme)
    }
    if r.brightness.is_some() && d.mode == Mode::Software && !d.builtin {
        d.mode = Mode::Ddc; // geç yanıt veren monitör: DDC'ye yükselt
    }
    if let Some((cur, max)) = r.brightness {
        d.bright_max = max.max(1);
        d.brightness = pct(cur, max);
    }
    if let Some((cur, max)) = r.contrast {
        d.has_contrast = true;
        d.contrast_max = max.max(1);
        d.contrast = pct(cur, max);
    }
    if let Some(i) = r.input {
        d.input_code = i;
    }
    if r.inputs.is_some() {
        d.supported_inputs = r.inputs;
    }
}

static REFRESHING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Hızlı aşama (liste, profil değerleri) hemen yayınlanır; yavaş DDC okumaları kilitsiz
/// arka plan iş parçacığında yapılıp sonuç gelince ikinci kez bildirilir.
pub fn refresh_async(mgr: Arc<Mutex<Manager>>, notify: Arc<dyn Fn() + Send + Sync>) {
    use std::sync::atomic::Ordering;
    if REFRESHING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        // Gamma burada uygulanmaz: enumerate açılışta DDC'ye geç yanıt veren monitörü yazılımsal sanabilir ve
        // kayıtlı parlaklığı donanımın üstüne gamma ile bir kez daha uygulayıp ekranı fazla karartır.
        mgr.lock().unwrap().refresh_list_only();
        notify();
        let targets: Vec<(String, Mode, plat::Native)> = mgr
            .lock()
            .unwrap()
            .displays
            .iter()
            .filter(|d| d.mode != Mode::Software || !d.builtin)
            .map(|d| (d.id.clone(), if d.mode == Mode::Software { Mode::Ddc } else { d.mode }, d.native.clone()))
            .collect();
        // Açılışta/kurulum sonrası monitör DDC'ye hemen yanıt vermeyebilir. Okuma başarısızsa yazılımsal (gamma)
        // karartmaya düşüp kayıtlı parlaklığı donanımın üstüne bir kez daha uygulamak ekranı fazla karartıyor:
        // önce birkaç kez yeniden dene.
        let readings: Vec<(String, HwReading)> = targets
            .into_iter()
            .map(|(id, m, n)| {
                let mut r = read_hw(&id, m, &n);
                for _ in 0..4 {
                    if !r.ddc_failed {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(2500));
                    r = read_hw(&id, m, &n);
                }
                (id, r)
            })
            .collect();
        {
            let mut m = mgr.lock().unwrap();
            for (id, r) in readings {
                if let Some(d) = m.displays.iter_mut().find(|d| d.id == id) {
                    apply_reading(d, r);
                }
            }
            m.apply_all_gamma();
        }
        notify();
        REFRESHING.store(false, Ordering::SeqCst);
    });
}

// ------------------------------------------------------------------ yönetici

pub struct Manager {
    pub displays: Vec<Display>,
    pub config: Config,
    pub worker: Worker,
    pub signature: String,
}

fn pct(cur: i32, max: i32) -> i32 {
    if max > 0 { ((cur as f64 / max as f64) * 100.0).round() as i32 } else { cur }
}
fn raw(p: i32, max: i32) -> i32 {
    ((p.clamp(0, 100) as f64 / 100.0) * max.max(1) as f64).round() as i32
}

impl Manager {
    pub fn new(config: Config) -> Self {
        Manager { displays: vec![], config, worker: Worker::new(), signature: String::new() }
    }

    pub fn save(&self) {
        state::save_config(&self.config);
    }

    fn save_debounced(&self) {
        let cfg = self.config.clone();
        self.worker.submit("save".into(), move || state::save_config(&cfg));
    }

    pub fn refresh(&mut self, read_hardware: bool) {
        self.refresh_inner(read_hardware, true);
    }

    /// Yalnızca liste (donanım okuması ve gamma yok).
    pub fn refresh_list_only(&mut self) {
        self.refresh_inner(false, false);
    }

    /// Yalnızca okuma: gamma tablosuna dokunmadan ekranları ve donanım değerlerini oku (--probe).
    pub fn refresh_readonly(&mut self) {
        self.refresh_inner(true, false);
    }

    fn refresh_inner(&mut self, read_hardware: bool, apply_gamma: bool) {
        let raws = plat::enumerate();
        self.signature = plat::signature();
        let mut list = vec![];
        for r in raws {
            let prof = self.config.profiles.get(&r.id).cloned().unwrap_or_else(|| DisplayProfile {
                id: r.id.clone(),
                ..Default::default()
            });
            let name = if !r.name.is_empty() {
                r.name.clone()
            } else if r.builtin {
                "Built-in Display".to_string()
            } else {
                "External Display".to_string()
            };
            let mut d = Display {
                id: r.id,
                system_name: name,
                builtin: r.builtin,
                mode: r.hw,
                brightness: prof.brightness,
                contrast: prof.contrast,
                temperature: prof.temperature,
                input_code: 0,
                supported_inputs: None,
                has_contrast: false,
                bright_max: 100,
                contrast_max: 100,
                native: r.native,
            };
            if read_hardware {
                let r = read_hw(&d.id, d.mode, &d.native);
                apply_reading(&mut d, r);
            } else if d.mode == Mode::Ddc {
                // Donanım okunmadı: önceki okumadan sınırları/özellikleri koru
                if let Some(o) = self.displays.iter().find(|o| o.id == d.id) {
                    d.has_contrast = o.has_contrast;
                    d.bright_max = o.bright_max;
                    d.contrast_max = o.contrast_max;
                    d.brightness = o.brightness;
                    d.contrast = o.contrast;
                    d.input_code = o.input_code;
                    d.supported_inputs = o.supported_inputs.clone();
                }
            }
            if d.input_code == 0 {
                d.input_code = prof.last_input;
            }
            list.push(d);
        }
        list.sort_by(|a, b| (!a.builtin, &a.system_name).cmp(&(!b.builtin, &b.system_name)));
        self.displays = list;
        if apply_gamma {
            self.apply_all_gamma();
        }
    }

    /// Harici bir ekran DDC/CI'ye yanıt vermediği için yazılımsal kipte mi? (yeniden denenmeli)
    pub fn ddc_missing(&self) -> bool {
        self.displays.iter().any(|d| d.mode == Mode::Software && !d.builtin)
    }

    pub fn display_name(&self, d: &Display) -> String {
        match self.config.profiles.get(&d.id) {
            Some(p) if !p.custom_name.trim().is_empty() => p.custom_name.clone(),
            _ => d.system_name.clone(),
        }
    }

    pub fn snapshot(&self) -> Vec<DisplayDto> {
        self.displays
            .iter()
            .map(|d| {
                let prof = self.config.profiles.get(&d.id);
                let mut inputs = vec![];
                if d.mode == Mode::Ddc {
                    // Monitörün bildirdiği girişler; yetenek dizgesi okunamadıysa bilinen liste.
                    let mut codes: Vec<i32> = match &d.supported_inputs {
                        Some(v) if !v.is_empty() => v.clone(),
                        _ => KNOWN_INPUTS.iter().map(|(c, _)| *c).collect(),
                    };
                    if d.input_code != 0 && !codes.contains(&d.input_code) {
                        codes.push(d.input_code);
                    }
                    for code in &codes {
                        let default_name = input_name(*code);
                        let alias = prof.and_then(|p| p.input_aliases.iter().find(|a| a.code == *code));
                        let enabled = alias.map(|a| a.enabled).unwrap_or(true);
                        let name = alias
                            .map(|a| a.name.trim().to_string())
                            .filter(|n| !n.is_empty())
                            .unwrap_or(default_name);
                        // Etkin giriş her zaman görünür kalsın
                        if enabled || d.input_code == *code {
                            inputs.push(InputOption { code: *code, name, enabled });
                        }
                    }
                }
                DisplayDto {
                    id: d.id.clone(),
                    name: self.display_name(d),
                    system_name: d.system_name.clone(),
                    builtin: d.builtin,
                    mode: d.mode,
                    brightness: d.brightness,
                    contrast: d.contrast,
                    temperature: d.temperature,
                    has_contrast: d.has_contrast,
                    input_code: d.input_code,
                    inputs,
                }
            })
            .collect()
    }

    fn profile_mut(&mut self, id: &str) -> &mut DisplayProfile {
        self.config
            .profiles
            .entry(id.to_string())
            .or_insert_with(|| DisplayProfile { id: id.to_string(), ..Default::default() })
    }

    fn persist(&mut self, idx: usize) {
        let (id, b, c, t) = {
            let d = &self.displays[idx];
            (d.id.clone(), d.brightness, d.contrast, d.temperature)
        };
        let p = self.profile_mut(&id);
        p.brightness = b;
        p.contrast = c;
        p.temperature = t;
        self.save_debounced();
    }

    fn index_of(&self, id: &str) -> Option<usize> {
        self.displays.iter().position(|d| d.id == id)
    }

    pub fn set_brightness_idx(&mut self, idx: usize, v: i32) {
        let v = v.clamp(0, 100);
        self.displays[idx].brightness = v;
        self.persist(idx);
        let d = &self.displays[idx];
        let n = d.native.clone();
        match d.mode {
            Mode::Ddc => {
                let value = raw(v, d.bright_max);
                self.worker.submit(format!("b-{}", d.id), move || {
                    plat::ddc_set(&n, VCP_BRIGHTNESS, value);
                });
            }
            Mode::Builtin => {
                if !plat::builtin_set(&n, v) {
                    self.apply_gamma_idx(idx);
                }
            }
            Mode::Software => self.apply_gamma_idx(idx),
        }
    }

    pub fn set_contrast_idx(&mut self, idx: usize, v: i32) {
        let v = v.clamp(0, 100);
        self.displays[idx].contrast = v;
        self.persist(idx);
        let d = &self.displays[idx];
        if d.mode == Mode::Ddc && d.has_contrast {
            let n = d.native.clone();
            let value = raw(v, d.contrast_max);
            self.worker.submit(format!("c-{}", d.id), move || {
                plat::ddc_set(&n, VCP_CONTRAST, value);
            });
        }
    }

    pub fn set_temperature_idx(&mut self, idx: usize, kelvin: i32) {
        let prev = self.displays[idx].temperature;
        self.displays[idx].temperature = kelvin.clamp(TEMP_MIN, TEMP_MAX);
        self.persist(idx);
        if prev != 6500 && self.displays[idx].temperature == 6500 && self.displays[idx].mode != Mode::Software {
            plat::restore_gamma();
            self.apply_all_gamma();
        } else {
            self.apply_gamma_idx(idx);
        }
    }

    pub fn set_brightness(&mut self, id: &str, v: i32) {
        if let Some(i) = self.index_of(id) { self.set_brightness_idx(i, v) }
    }
    pub fn set_contrast(&mut self, id: &str, v: i32) {
        if let Some(i) = self.index_of(id) { self.set_contrast_idx(i, v) }
    }
    pub fn set_temperature(&mut self, id: &str, v: i32) {
        if let Some(i) = self.index_of(id) { self.set_temperature_idx(i, v) }
    }

    pub fn set_input(&mut self, id: &str, code: i32) {
        let Some(idx) = self.index_of(id) else { return };
        if self.displays[idx].mode != Mode::Ddc {
            return;
        }
        self.displays[idx].input_code = code;
        let n = self.displays[idx].native.clone();
        self.profile_mut(id).last_input = code;
        let kanal = self.peripheral_channel(id, code);
        let haric = self.config.settings.peripherals_off.clone();
        self.worker.submit(format!("i-{}", id), move || {
            // Monitör komutu almadıysa klavye ve fare de yerinde kalır.
            if plat::ddc_set(&n, VCP_INPUT, code) {
                if let Some(kanal) = kanal {
                    crate::hidpp::gecir(kanal, haric);
                }
            }
        });
        self.save_debounced();
    }

    /// Bu girişe geçilince klavye ve farenin gideceği kanal; özellik kapalıysa ya da atanmadıysa `None`.
    pub fn peripheral_channel(&self, id: &str, code: i32) -> Option<u8> {
        if !self.config.settings.peripheral_switch {
            return None;
        }
        self.config.profiles.get(id)?.input_channels.get(&code).copied().filter(|k| *k > 0)
    }

    /// Girişe kanal atar; 0 atamayı kaldırır.
    pub fn set_input_channel(&mut self, id: &str, code: i32, kanal: u8) {
        let kanallar = &mut self.profile_mut(id).input_channels;
        if kanal == 0 {
            kanallar.remove(&code);
        } else {
            kanallar.insert(code, kanal);
        }
        self.save();
    }

    /// Donanımdan okunan gerçek giriş kaynağıyla durumu eşitler; değiştiyse `true` döner.
    pub fn sync_input(&mut self, id: &str, actual: i32) -> bool {
        let Some(idx) = self.index_of(id) else { return false };
        if self.displays[idx].input_code == actual {
            return false;
        }
        self.displays[idx].input_code = actual;
        self.profile_mut(id).last_input = actual;
        self.save_debounced();
        true
    }

    /// Giriş değişimi sonrası donanımdan okunan parlaklık ve kontrastı eşitler; değiştiyse `true` döner.
    pub fn sync_levels(&mut self, id: &str, bright: Option<(i32, i32)>, contrast: Option<(i32, i32)>) -> bool {
        let Some(idx) = self.index_of(id) else { return false };
        let mut changed = false;
        if let Some((cur, max)) = bright {
            let max = max.max(1);
            let p = pct(cur, max);
            if self.displays[idx].bright_max != max || self.displays[idx].brightness != p {
                self.displays[idx].bright_max = max;
                self.displays[idx].brightness = p;
                changed = true;
            }
        }
        if let Some((cur, max)) = contrast {
            let max = max.max(1);
            let p = pct(cur, max);
            if !self.displays[idx].has_contrast || self.displays[idx].contrast_max != max || self.displays[idx].contrast != p {
                self.displays[idx].has_contrast = true;
                self.displays[idx].contrast_max = max;
                self.displays[idx].contrast = p;
                changed = true;
            }
        }
        if changed {
            self.persist(idx);
        }
        changed
    }

    /// Tüm ekranların parlaklığını `delta` kadar değiştirir; ortalama yeni parlaklığı döner.
    pub fn step_brightness(&mut self, delta: i32) -> i32 {
        if self.displays.is_empty() {
            return 0;
        }
        let mut sum = 0i32;
        for i in 0..self.displays.len() {
            let next = (self.displays[i].brightness + delta).clamp(0, 100);
            self.set_brightness_idx(i, next);
            sum += next;
        }
        (sum as f64 / self.displays.len() as f64).round() as i32
    }

    pub fn reset(&mut self, id: &str) {
        if let Some(i) = self.index_of(id) {
            self.set_brightness_idx(i, 80);
            self.set_contrast_idx(i, 50);
            self.set_temperature_idx(i, 6500);
        }
    }

    // --- Gamma (renk sıcaklığı + yazılımsal karartma)

    pub fn apply_all_gamma(&self) {
        for i in 0..self.displays.len() {
            self.apply_gamma_idx(i);
        }
    }

    pub fn apply_gamma_idx(&self, idx: usize) {
        let d = &self.displays[idx];
        // Varsayılan 6500K ve donanımsal parlaklıkta ColorSync/TrueTone/HDR eğrisini ezme
        if d.mode != Mode::Software && d.temperature == 6500 {
            plat::clear_stale_dim(&d.native);
            return;
        }
        let (r, g, b) = color::kelvin_to_rgb(d.temperature as f64);
        let scale = if d.mode == Mode::Software {
            (d.brightness as f64 / 100.0).max(plat::MIN_SOFT_SCALE)
        } else {
            1.0
        };
        plat::apply_gamma(&d.native, r * scale, g * scale, b * scale);
    }

    pub fn restore_gamma(&self) {
        plat::restore_gamma();
    }

    // --- Hedefler / modlar

    pub fn target_indices(&self, target: &str) -> Vec<usize> {
        if target == ALL || target.is_empty() {
            return (0..self.displays.len()).collect();
        }
        let t = target.to_lowercase();
        let exact: Vec<usize> = (0..self.displays.len())
            .filter(|&i| {
                let d = &self.displays[i];
                d.id == target || d.system_name.to_lowercase() == t || self.display_name(d).to_lowercase() == t
            })
            .collect();
        if !exact.is_empty() {
            return exact;
        }
        (0..self.displays.len())
            .filter(|&i| {
                let d = &self.displays[i];
                d.system_name.to_lowercase().contains(&t) || self.display_name(d).to_lowercase().contains(&t)
            })
            .collect()
    }

    pub fn apply_levels(&mut self, target: &str, b: Option<i32>, c: Option<i32>, t: Option<i32>) {
        for i in self.target_indices(target) {
            if let Some(b) = b { self.set_brightness_idx(i, b) }
            if let Some(c) = c { self.set_contrast_idx(i, c) }
            if let Some(t) = t { self.set_temperature_idx(i, t) }
        }
    }

    pub fn apply_preset(&mut self, p: &Preset) {
        self.apply_levels(&p.target, p.brightness, p.contrast, p.temperature);
    }

    pub fn flush(&self) {
        self.worker.flush();
        std::thread::sleep(Duration::from_millis(250));
        self.worker.flush();
    }
}
