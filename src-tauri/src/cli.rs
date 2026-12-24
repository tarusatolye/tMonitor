//! Komut satırı (Parla ile aynı): --probe, --self-test, --set-brightness, --set-contrast, --set-temp, --apply-preset

use crate::color;
use crate::display::{Manager, Mode, Worker};
use crate::plat;
use crate::state::{self, Config};
use std::sync::{Arc, Mutex};

const KNOWN: &[&str] = &[
    "--probe", "--probe-peripherals", "--bench-refresh", "--self-test", "--set-brightness", "--set-contrast", "--set-temp", "--set-input", "--apply-preset", "--help", "-h",
];

/// CLI komutu çalıştıysa true (arayüz başlatılmamalı). Çıkış kodunu döndürür.
pub fn run(args: &[String]) -> Option<i32> {
    let cmd = args.first()?.to_lowercase();
    if !KNOWN.contains(&cmd.as_str()) {
        return None;
    }
    let option = |name: &str| -> Option<String> {
        args.iter().position(|a| a.eq_ignore_ascii_case(name)).and_then(|i| args.get(i + 1)).cloned()
    };
    let target = option("--display").unwrap_or_else(|| state::ALL.to_string());

    match cmd.as_str() {
        "--help" | "-h" => {
            println!(
                "Monitör Yöneticisi {}\n  --probe                        ekranları ve denetim modlarını listele (yalnız okur)\n  --probe-peripherals            Logitech klavye ve fareleri kanallarıyla listele (yalnız okur)\n  --self-test                    iç denetimleri çalıştır\n  --set-brightness N [--display AD]\n  --set-contrast N   [--display AD]\n  --set-temp K       [--display AD]   (2700-9300)\n  --set-input KOD    --display AD     (15=DP1 16=DP2 17=HDMI1 18=HDMI2 27=USB-C)\n  --apply-preset AD",
                env!("CARGO_PKG_VERSION")
            );
            Some(0)
        }
        "--probe" => {
            let mut m = Manager::new(state::load_config());
            m.refresh_readonly();
            println!("Monitör Yöneticisi {} | Detected Displays: {}", env!("CARGO_PKG_VERSION"), m.displays.len());
            for d in &m.displays {
                println!(
                    " - [{}] {} | Mode={} | Internal={} | Bright={}% (max {}) | Contrast={}% (HW={}) | Temp={}K | Input=0x{:02X}",
                    d.id,
                    m.display_name(d),
                    match d.mode { Mode::Ddc => "DDC/CI", Mode::Builtin => "Builtin", Mode::Software => "Software" },
                    d.builtin,
                    d.brightness,
                    d.bright_max,
                    d.contrast,
                    d.has_contrast,
                    d.temperature,
                    d.input_code
                );
                if let Some(v) = &d.supported_inputs {
                    let list: Vec<String> = v.iter().map(|c| format!("{}=0x{:02X}", crate::display::input_name(*c), c)).collect();
                    println!("   Supported inputs: {}", list.join(", "));
                }
            }
            if m.displays.is_empty() {
                println!("no displays");
            }
            Some(0)
        }
        "--probe-peripherals" => {
            let t0 = std::time::Instant::now();
            let c = crate::hidpp::tara();
            println!("permission={} interface={} devices={} ms={}", c.izin, c.var, c.cihazlar.len(), t0.elapsed().as_millis());
            for d in &c.cihazlar {
                println!(" - [{}] {} | {} | channel={}", d.id, d.ad, if d.dongle { "Dongle" } else { "Bluetooth" }, d.kanal);
                for k in &d.kanallar {
                    println!("   {} {} {}", k.no, if k.esli { "paired" } else { "empty" }, k.ad);
                }
            }
            Some(0)
        }
        "--bench-refresh" => {
            // Açılış gecikmesi ölçümü: hızlı aşama (liste) ve yavaş aşama (DDC okumaları)
            let mut m = Manager::new(state::load_config());
            let t0 = std::time::Instant::now();
            m.refresh_list_only();
            let list_ms = t0.elapsed().as_millis();
            let t1 = std::time::Instant::now();
            let targets: Vec<_> = m.displays.iter().map(|d| (d.mode, d.native.clone())).collect();
            for (mode, n) in targets {
                let _ = crate::display::read_hw(&String::new(), mode, &n);
            }
            println!("list_ms={} hw_read_ms={}", list_ms, t1.elapsed().as_millis());
            Some(0)
        }
        "--self-test" => Some(self_test()),
        _ => {
            let value = args.get(1).and_then(|v| v.parse::<i32>().ok());
            let mut m = Manager::new(state::load_config());
            m.refresh(false);
            match cmd.as_str() {
                "--set-input" => {
                    // Giriş kaynağı yalnız tek ekran için (--display zorunlu); kod: 15=DP1, 16=DP2, 17=HDMI1, 18=HDMI2, 27=USB-C
                    let Some(code) = value else {
                        eprintln!("missing input code");
                        return Some(2);
                    };
                    if target == state::ALL {
                        eprintln!("--set-input requires --display NAME");
                        return Some(2);
                    }
                    let ids: Vec<String> = m
                        .displays
                        .iter()
                        .filter(|d| d.id == target || m.display_name(d).eq_ignore_ascii_case(&target))
                        .map(|d| d.id.clone())
                        .collect();
                    if ids.is_empty() {
                        eprintln!("display not found");
                        return Some(1);
                    }
                    for id in ids {
                        m.set_input(&id, code);
                    }
                }
                "--set-brightness" | "--set-contrast" | "--set-temp" => {
                    let Some(n) = value else {
                        eprintln!("missing value");
                        return Some(2);
                    };
                    match cmd.as_str() {
                        "--set-brightness" => m.apply_levels(&target, Some(n), None, None),
                        "--set-contrast" => m.apply_levels(&target, None, Some(n), None),
                        _ => m.apply_levels(&target, None, None, Some(n)),
                    }
                }
                _ => {
                    let Some(name) = args.get(1) else {
                        eprintln!("missing value");
                        return Some(2);
                    };
                    let found = m
                        .config
                        .presets
                        .iter()
                        .find(|p| p.key.eq_ignore_ascii_case(name) || p.name.eq_ignore_ascii_case(name))
                        .cloned()
                        .or_else(|| {
                            // Yerelleştirilmiş varsayılan adlar
                            let alias = match name.to_lowercase().as_str() {
                                "film" => "movie",
                                "gün ışığı" | "gun isigi" => "daylight",
                                "çalışma" | "calisma" => "work",
                                "gece" => "night",
                                _ => "",
                            };
                            m.config.presets.iter().find(|p| p.key == alias).cloned()
                        });
                    match found {
                        Some(p) => m.apply_preset(&p),
                        None => {
                            eprintln!("preset not found");
                            return Some(1);
                        }
                    }
                }
            }
            m.flush();
            m.save();
            if cmd == "--set-input" && m.config.settings.peripheral_switch {
                // Klavye/fare geçişi arka planda: ilk deneme bitmeden süreç kapanmasın.
                let _ = crate::hidpp::tara();
            }
            Some(0)
        }
    }
}

fn self_test() -> i32 {
    let mut failures = 0;
    let mut check = |name: &str, ok: bool| {
        println!("{} {}", if ok { "PASS" } else { "FAIL" }, name);
        if !ok {
            failures += 1;
        }
    };
    let n = color::kelvin_to_rgb(6500.0);
    check("6500K neutral", (n.0 - 1.0).abs() < 0.01 && (n.1 - 1.0).abs() < 0.01 && (n.2 - 1.0).abs() < 0.01);
    let w = color::kelvin_to_rgb(3000.0);
    check("3000K is warm (r>b)", w.0 > w.2);
    let c = color::kelvin_to_rgb(9300.0);
    check("9300K is cool (b>r)", c.2 > c.0);
    let lo = color::kelvin_to_rgb(2700.0);
    check("2700K warmer than 3000K", lo.2 < w.2);

    let cfg = Config::default();
    let json = serde_json::to_string(&cfg).unwrap_or_default();
    check("settings round-trip", serde_json::from_str::<Config>(&json).is_ok());
    check("partial JSON loads with defaults", serde_json::from_str::<Config>("{\"settings\":{\"language\":\"en\"}}").map(|c| c.presets.len() == 4).unwrap_or(false));
    check("capabilities parser reads input list", crate::display::parse_input_codes("(prot(monitor)vcp(10 12 14(01 05) 60(0F 11 12) 62))") == vec![0x0F, 0x11, 0x12]);
    check("capabilities parser: no input group", crate::display::parse_input_codes("(vcp(10 12 160(01)))").is_empty());
    check("HID++ frames and channel rules", crate::hidpp::oz_denetim());
    {
        let mut m = Manager::new(Config::default());
        m.config.settings.peripheral_switch = true;
        m.config.profiles.insert("x".into(), state::DisplayProfile { input_channels: [(0x11, 3)].into(), ..Default::default() });
        let json = serde_json::to_string(&m.config).unwrap_or_default();
        m.config = serde_json::from_str(&json).unwrap_or_default();
        let on = m.peripheral_channel("x", 0x11) == Some(3) && m.peripheral_channel("x", 0x0F).is_none() && m.peripheral_channel("y", 0x11).is_none();
        m.config.settings.peripheral_switch = false;
        check("input channel map", on && m.peripheral_channel("x", 0x11).is_none());
    }
    check("peripheral switch off by default", !cfg.settings.peripheral_switch);
    check("default presets", cfg.presets.len() == 4);
    check("default language is tr", cfg.settings.language == "tr");
    check("auto update check on by default", cfg.settings.auto_update_check && cfg.settings.last_update_check == 0);
    check("old settings JSON keeps auto update on", serde_json::from_str::<Config>("{\"settings\":{\"theme\":\"dark\",\"startAtLogin\":true}}").map(|c| c.settings.auto_update_check && c.settings.start_at_login).unwrap_or(false));

    // Yazma işçisi: aynı anahtardaki işler birleştirilmeli, son değer kazanmalı
    let w = Worker::new();
    let log = Arc::new(Mutex::new(Vec::<i32>::new()));
    for v in [10, 20, 30] {
        let l = log.clone();
        w.submit("k".into(), move || l.lock().unwrap().push(v));
    }
    w.flush();
    check("worker coalesces to last value", *log.lock().unwrap() == vec![30]);

    // Hedef eşleme
    let mut m = Manager::new(Config::default());
    m.refresh(false);
    check("target __ALL__ selects all", m.target_indices(state::ALL).len() == m.displays.len());
    check("unknown target selects none", m.target_indices("__yok__").is_empty());

    let (hhmm, day) = plat::local_time();
    check("local time format", hhmm.len() == 5 && day.len() == 10);
    check("platform enumerate does not crash", { let _ = plat::enumerate(); true });
    check("config path resolvable", !state::config_path().as_os_str().is_empty());

    if failures > 0 { 1 } else { 0 }
}
