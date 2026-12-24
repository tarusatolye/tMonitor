//! Zamanlamalar, uygulama kuralları ve ekran değişikliği izleme (AutomationEngine.cs / Automation.swift karşılığı).

use crate::display::Manager;
use crate::plat;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Bir değişiklik olduğunda arayüzü bilgilendiren geri çağrı.
pub type Notify = Arc<dyn Fn() + Send + Sync>;

/// DDC/CI'ye yanıt vermeyen ekranın yeniden deneme aralıkları (sn). Monitör açılışta geç hazır olursa ekran
/// yazılımsal kipte kalıp giriş ayarları kaybolmasın; gerçekten DDC'siz ekran da sonsuza dek yoklanmasın.
const DDC_RETRY_SECS: [u64; 6] = [15, 30, 60, 120, 300, 600];

pub fn start(mgr: Arc<Mutex<Manager>>, notify: Notify) {
    std::thread::spawn(move || {
        let mut last_fired: HashMap<String, String> = HashMap::new();
        let mut last_app: Option<String> = None;
        let mut tick: u64 = 0;
        let mut ddc_tries = 0usize;
        let mut ddc_next = DDC_RETRY_SECS[0];
        loop {
            std::thread::sleep(Duration::from_secs(1));
            tick += 1;

            // Ekran bağlandı/çıkarıldı/uyanma: her 3 sn imza kontrolü
            if tick % 3 == 0 {
                let sig = plat::signature();
                let changed = sig != mgr.lock().unwrap().signature;
                if changed {
                    crate::display::refresh_async(mgr.clone(), notify.clone());
                }
                if changed || !mgr.lock().unwrap().ddc_missing() {
                    ddc_tries = 0;
                    ddc_next = tick + DDC_RETRY_SECS[0];
                } else if ddc_tries < DDC_RETRY_SECS.len() && tick >= ddc_next {
                    crate::display::refresh_async(mgr.clone(), notify.clone());
                    ddc_tries += 1;
                    ddc_next = tick + DDC_RETRY_SECS.get(ddc_tries).copied().unwrap_or(0);
                }
            }

            // Zamanlamalar: her 15 sn
            if tick % 15 == 0 {
                let (hhmm, day) = plat::local_time();
                let stamp = format!("{} {}", day, hhmm);
                let mut m = mgr.lock().unwrap();
                let due: Vec<_> = m
                    .config
                    .schedules
                    .iter()
                    .filter(|s| s.enabled && s.time == hhmm && last_fired.get(&s.id) != Some(&stamp))
                    .cloned()
                    .collect();
                let mut changed = false;
                for s in due {
                    last_fired.insert(s.id.clone(), stamp.clone());
                    m.apply_levels(&s.target, s.brightness, s.contrast, s.temperature);
                    changed = true;
                }
                drop(m);
                if changed {
                    notify();
                }
            }

            // Uygulama kuralları: her 2 sn (yalnızca etkin kural varsa süreç yoklanır)
            if tick % 2 == 0 {
                let has_rules = mgr.lock().unwrap().config.app_rules.iter().any(|r| r.enabled);
                if has_rules {
                    if let Some(app) = plat::foreground_app() {
                        if last_app.as_deref() != Some(app.as_str()) {
                            last_app = Some(app.clone());
                            let mut m = mgr.lock().unwrap();
                            let rules: Vec<_> = m
                                .config
                                .app_rules
                                .iter()
                                .filter(|r| r.enabled && r.app_id.eq_ignore_ascii_case(&app))
                                .cloned()
                                .collect();
                            let changed = !rules.is_empty();
                            for r in rules {
                                m.apply_levels(&r.target, r.brightness, r.contrast, r.temperature);
                            }
                            drop(m);
                            if changed {
                                notify();
                            }
                        }
                    }
                }
            }
        }
    });
}
