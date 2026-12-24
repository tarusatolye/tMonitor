pub mod automation;
pub mod cli;
pub mod color;
pub mod display;
pub mod hidpp;
mod popup_boyut;
pub mod state;
#[cfg(target_os = "windows")]
mod tray_scroll;
#[cfg(target_os = "macos")]
mod tray_scroll_macos;
pub mod tray_icon;

#[cfg(target_os = "macos")]
#[path = "macos.rs"]
pub mod plat;
#[cfg(target_os = "windows")]
#[path = "windows.rs"]
pub mod plat;
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
#[path = "other.rs"]
pub mod plat;

use crate::display::{DisplayDto, Manager};
use crate::state::{AppRule, Config, InputAlias, Preset, Schedule, Settings};
use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager as _, State};


struct AppState {
    mgr: Arc<Mutex<Manager>>,
    /// Tepsi simgesi dikdörtgeni (fiziksel px): x, y, w, h
    tray_rect: Mutex<Option<(f64, f64, f64, f64)>>,
    tray_hovering: Mutex<bool>,
    last_tray_visual: Mutex<Option<(usize, bool)>>,
    last_hidden: Mutex<Option<Instant>>,
}

fn compute_avg_brightness(m: &Manager) -> i32 {
    let enabled: Vec<i32> = m.displays.iter().map(|d| d.brightness).collect();
    if enabled.is_empty() {
        80
    } else {
        (enabled.iter().sum::<i32>() as f64 / enabled.len() as f64).round() as i32
    }
}

fn sync_tray_icon(app: &AppHandle, avg_brightness: i32) {
    let light = {
        #[cfg(target_os = "windows")]
        {
            plat::taskbar_is_light()
        }
        #[cfg(not(target_os = "windows"))]
        {
            false
        }
    };
    let rays = tray_icon::brightness_ray_count(avg_brightness);
    let st = app.state::<AppState>();
    let changed = {
        let mut guard = st.last_tray_visual.lock().unwrap();
        if *guard == Some((rays, light)) {
            false
        } else {
            *guard = Some((rays, light));
            true
        }
    };
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_tooltip(Some(format!("tMonitor · {}%", avg_brightness.clamp(0, 100))));
        if changed {
            let img = tray_icon::render_brightness_tray_icon(avg_brightness, light);
            let _ = tray.set_icon(Some(img));
            #[cfg(target_os = "macos")]
            let _ = tray.set_icon_as_template(true);
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    version: String,
    platform: String,
    portable: bool,
    config_path: String,
}

// ------------------------------------------------------------------ komutlar

#[tauri::command]
fn get_app_info() -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        platform: std::env::consts::OS.to_string(),
        portable: state::is_portable(),
        config_path: state::config_path().to_string_lossy().to_string(),
    }
}

#[tauri::command]
fn get_config(st: State<AppState>) -> Config {
    st.mgr.lock().unwrap().config.clone()
}

#[tauri::command]
fn get_displays(st: State<AppState>) -> Vec<DisplayDto> {
    st.mgr.lock().unwrap().snapshot()
}

#[tauri::command]
fn refresh_displays(app: AppHandle, st: State<AppState>, read_hardware: bool) -> Vec<DisplayDto> {
    let mut m = st.mgr.lock().unwrap();
    m.refresh(read_hardware);
    let avg = compute_avg_brightness(&m);
    let snap = m.snapshot();
    drop(m);
    sync_tray_icon(&app, avg);
    snap
}

/// Ekran listesi arka planda yenilenince tepsi simgesini ve arayüzü eşitler.
fn displays_notifier(app: &AppHandle, mgr: &Arc<Mutex<Manager>>) -> automation::Notify {
    let (app, mgr) = (app.clone(), mgr.clone());
    Arc::new(move || {
        let avg = compute_avg_brightness(&mgr.lock().unwrap());
        sync_tray_icon(&app, avg);
        let _ = app.emit("displays-changed", ());
    })
}

/// Ayarlar açılınca: DDC/CI'ye yanıt vermemiş ekran varsa yeniden dener.
#[tauri::command(async)]
fn retry_missing_displays(app: AppHandle, st: State<AppState>) {
    if st.mgr.lock().unwrap().ddc_missing() {
        display::refresh_async(st.mgr.clone(), displays_notifier(&app, &st.mgr));
    }
}

#[tauri::command]
fn set_brightness(app: AppHandle, st: State<AppState>, id: String, value: i32) {
    let mut m = st.mgr.lock().unwrap();
    m.set_brightness(&id, value);
    let avg = compute_avg_brightness(&m);
    drop(m);
    sync_tray_icon(&app, avg);
}

#[tauri::command]
fn set_contrast(st: State<AppState>, id: String, value: i32) {
    st.mgr.lock().unwrap().set_contrast(&id, value);
}

#[tauri::command]
fn set_temperature(st: State<AppState>, id: String, value: i32) {
    st.mgr.lock().unwrap().set_temperature(&id, value);
}

static INPUT_VERIFY_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[tauri::command]
fn set_input(app: AppHandle, st: State<AppState>, id: String, code: i32) {
    let native = {
        let mut m = st.mgr.lock().unwrap();
        m.set_input(&id, code);
        m.displays
            .iter()
            .find(|d| d.id == id && d.mode == display::Mode::Ddc)
            .map(|d| d.native.clone())
    };
    if let Some(native) = native {
        let seq = INPUT_VERIFY_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        let mgr = st.mgr.clone();
        std::thread::spawn(move || {
            for wait_ms in [1500_u64, 2500_u64] {
                std::thread::sleep(Duration::from_millis(wait_ms));
                if INPUT_VERIFY_SEQ.load(std::sync::atomic::Ordering::SeqCst) != seq {
                    return;
                }
                let actual_in = plat::ddc_get(&native, display::VCP_INPUT).map(|(c, _)| c & 0xFF);
                let bright = plat::ddc_get(&native, display::VCP_BRIGHTNESS);
                let contrast = plat::ddc_get(&native, display::VCP_CONTRAST);
                let mut m = mgr.lock().unwrap();
                let mut changed = false;
                if let Some(a) = actual_in {
                    changed |= m.sync_input(&id, a);
                }
                changed |= m.sync_levels(&id, bright, contrast);
                drop(m);
                if changed {
                    let _ = app.emit("displays-changed", ());
                }
            }
        });
    }
}

static TRAY_TITLE_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Tepsi kaydırması veya kısayol ile tüm ekranların parlaklığını `delta` kadar değiştirir.
pub fn tray_step_brightness(app: &AppHandle, delta: i32) {
    let avg = {
        let Some(st) = app.try_state::<AppState>() else { return };
        let Ok(mut m) = st.mgr.lock() else { return };
        m.step_brightness(delta)
    };
    let _ = app.emit("displays-changed", ());
    let tip = format!("tMonitor · %{}", avg.clamp(0, 100));
    #[cfg(target_os = "macos")]
    let seq = TRAY_TITLE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let a2 = app.clone();
    let _ = app.run_on_main_thread(move || {
        sync_tray_icon(&a2, avg);
        if let Some(tray) = a2.tray_by_id("main") {
            let _ = tray.set_tooltip(Some(&tip));
            #[cfg(target_os = "macos")]
            let _ = tray.set_title(Some(&format!("{}%", avg.clamp(0, 100))));
        }
    });
    #[cfg(target_os = "macos")]
    {
        let a3 = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1400));
            if TRAY_TITLE_SEQ.load(std::sync::atomic::Ordering::Relaxed) == seq {
                let a4 = a3.clone();
                let _ = a3.run_on_main_thread(move || {
                    if let Some(tray) = a4.tray_by_id("main") {
                        let _ = tray.set_title(Some(""));
                    }
                });
            }
        });
    }
}

fn register_shortcuts(app: &AppHandle, s: &Settings) -> Result<(), String> {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    for val in [&s.shortcut_bright_up, &s.shortcut_bright_down, &s.shortcut_popup] {
        let k = val.trim();
        if !k.is_empty() {
            gs.register(k).map_err(|e| format!("{k}: {e}"))?;
        }
    }
    Ok(())
}

#[tauri::command]
fn set_shortcut(app: AppHandle, st: State<AppState>, action: String, shortcut: String) -> Result<Settings, String> {
    let mut m = st.mgr.lock().unwrap();
    let eski = m.config.settings.clone();
    let mut yeni = eski.clone();
    match action.as_str() {
        "bright_up" => yeni.shortcut_bright_up = shortcut,
        "bright_down" => yeni.shortcut_bright_down = shortcut,
        "popup" => yeni.shortcut_popup = shortcut,
        _ => return Err("bilinmeyen kısayol eylemi".into()),
    }
    if let Err(e) = register_shortcuts(&app, &yeni) {
        let _ = register_shortcuts(&app, &eski);
        return Err(e);
    }
    m.config.settings = yeni.clone();
    m.save();
    drop(m);
    let _ = app.emit("config-changed", ());
    Ok(yeni)
}

#[tauri::command]
fn set_all_brightness(app: AppHandle, st: State<AppState>, value: i32) -> Vec<DisplayDto> {
    let mut m = st.mgr.lock().unwrap();
    m.apply_levels(state::ALL, Some(value), None, None);
    let avg = compute_avg_brightness(&m);
    let snap = m.snapshot();
    drop(m);
    sync_tray_icon(&app, avg);
    snap
}

#[tauri::command]
fn reset_display(app: AppHandle, st: State<AppState>, id: String) -> Vec<DisplayDto> {
    let mut m = st.mgr.lock().unwrap();
    m.reset(&id);
    let avg = compute_avg_brightness(&m);
    let snap = m.snapshot();
    drop(m);
    sync_tray_icon(&app, avg);
    snap
}

#[tauri::command]
fn apply_preset(app: AppHandle, st: State<AppState>, id: String) -> Vec<DisplayDto> {
    let mut m = st.mgr.lock().unwrap();
    if let Some(p) = m.config.presets.iter().find(|p| p.id == id).cloned() {
        m.apply_preset(&p);
    }
    let avg = compute_avg_brightness(&m);
    let snap = m.snapshot();
    drop(m);
    sync_tray_icon(&app, avg);
    snap
}

#[tauri::command]
fn update_settings(app: AppHandle, st: State<AppState>, settings: Settings) -> Settings {
    let mut m = st.mgr.lock().unwrap();
    let prev = m.config.settings.start_at_login;
    m.config.settings = settings;
    if m.config.settings.start_at_login != prev {
        plat::set_login_item(m.config.settings.start_at_login);
    }
    m.save();
    let s = m.config.settings.clone();
    drop(m);
    rebuild_tray_menu(&app, &s.language);
    let _ = app.emit("config-changed", ());
    s
}

#[tauri::command]
fn save_presets(app: AppHandle, st: State<AppState>, presets: Vec<Preset>) {
    let mut m = st.mgr.lock().unwrap();
    m.config.presets = presets;
    m.save();
    drop(m);
    let _ = app.emit("config-changed", ());
}

#[tauri::command]
fn save_schedules(app: AppHandle, st: State<AppState>, schedules: Vec<Schedule>) {
    let mut m = st.mgr.lock().unwrap();
    m.config.schedules = schedules;
    m.save();
    drop(m);
    let _ = app.emit("config-changed", ());
}

#[tauri::command]
fn save_app_rules(app: AppHandle, st: State<AppState>, rules: Vec<AppRule>) {
    let mut m = st.mgr.lock().unwrap();
    m.config.app_rules = rules;
    m.save();
    drop(m);
    let _ = app.emit("config-changed", ());
}

#[tauri::command]
fn save_display_profile(app: AppHandle, st: State<AppState>, id: String, custom_name: String, input_aliases: Vec<InputAlias>) -> Vec<DisplayDto> {
    let mut m = st.mgr.lock().unwrap();
    let p = m.config.profiles.entry(id.clone()).or_insert_with(|| state::DisplayProfile { id, ..Default::default() });
    p.custom_name = custom_name;
    p.input_aliases = input_aliases;
    m.save();
    let snap = m.snapshot();
    drop(m);
    let _ = app.emit("config-changed", ());
    snap
}

/// Bağlı Logitech klavye ve fareler. HID okuması sürdüğü için ana iş parçacığında çalışmaz.
#[tauri::command(async)]
fn get_peripherals() -> hidpp::CevreDurumu {
    hidpp::tara()
}

#[tauri::command]
fn request_input_permission() {
    hidpp::izin_iste();
}

#[tauri::command]
fn set_input_channel(app: AppHandle, st: State<AppState>, id: String, code: i32, channel: u8) {
    st.mgr.lock().unwrap().set_input_channel(&id, code, channel);
    let _ = app.emit("config-changed", ());
}

#[tauri::command]
fn resize_popup(app: AppHandle, height: f64) {
    if let Some(w) = app.get_webview_window("main") {
        popup_boyut::iste(&w, height);
        if w.is_visible().unwrap_or(false) {
            position_popup(&app);
        }
    }
}

#[tauri::command]
fn open_settings(app: AppHandle) {
    show_window(&app, Some("ayarlar"));
}

/// Hakkında bağlantıları için varsayılan tarayıcıyı açar; yalnız https://github.com/ ve tarus.tr.
#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    let ok = url.starts_with("https://github.com/") || url == "https://tarus.tr" || url.starts_with("https://tarus.tr/");
    if !ok {
        return Err("url-not-allowed".into());
    }
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(&url).spawn();
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", &url]).spawn();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let r = std::process::Command::new("xdg-open").arg(&url).spawn();
    r.map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    app.exit(0);
}

// ------------------------------------------------------------------ pencere yönetimi

fn position_popup(app: &AppHandle) {
    let Some(win) = app.get_webview_window("main") else { return };
    let st = app.state::<AppState>();
    let rect = *st.tray_rect.lock().unwrap();
    let Ok(size) = win.outer_size() else { return };
    let (w, h) = (size.width as f64, size.height as f64);
    let scale = win.scale_factor().unwrap_or(1.0);
    let gap = 6.0 * scale;

    let (cx, cy, ty, th) = match rect {
        Some((x, y, rw, rh)) => (x + rw / 2.0, y + rh / 2.0, y, rh),
        None => {
            // Tepsi konumu bilinmiyor: birincil ekranın sağ alt köşesi
            let Ok(Some(mon)) = app.primary_monitor() else { return };
            let p = mon.position();
            let s = mon.size();
            (p.x as f64 + s.width as f64 - w / 2.0 - 12.0 * scale, p.y as f64 + s.height as f64 - 1.0, p.y as f64 + s.height as f64 - 48.0 * scale, 48.0 * scale)
        }
    };
    let mon = app.monitor_from_point(cx, cy).ok().flatten().or_else(|| app.primary_monitor().ok().flatten());
    let (mx, my, mw, mh) = match &mon {
        Some(m) => (m.position().x as f64, m.position().y as f64, m.size().width as f64, m.size().height as f64),
        None => (0.0, 0.0, 1920.0, 1080.0),
    };
    let x = (cx - w / 2.0).clamp(mx + 8.0 * scale, (mx + mw - w - 8.0 * scale).max(mx));
    // Tepsi ekranın alt yarısındaysa (Windows) pencere yukarı, değilse (macOS menü çubuğu) aşağı açılır.
    let y = if cy > my + mh / 2.0 { ty - h - gap } else { ty + th + gap };
    let _ = win.set_position(tauri::PhysicalPosition::new(x.round() as i32, y.round() as i32));
}

fn show_popup(app: &AppHandle) {
    let Some(win) = app.get_webview_window("main") else { return };
    // Önce tepsinin olduğu ekrana taşı (ölçek oraya göre belirlenir), sonra boyutu uygula ve yeniden hizala.
    position_popup(app);
    popup_boyut::uygula(&win);
    position_popup(app);
    let _ = win.show();
    let _ = win.set_focus();
    // Pencere hemen gösterilir; donanım değerleri arka planda okunup gelince arayüz güncellenir
    let mgr = app.state::<AppState>().mgr.clone();
    let app2 = app.clone();
    display::refresh_async(mgr, Arc::new(move || {
        let _ = app2.emit("displays-changed", ());
    }));
}

fn toggle_popup(app: &AppHandle) {
    let Some(win) = app.get_webview_window("main") else { return };
    if win.is_visible().unwrap_or(false) {
        let _ = win.hide();
        return;
    }
    // Odak kaybıyla az önce kapandıysa aynı tıklamada yeniden açma
    let recent = app
        .state::<AppState>()
        .last_hidden
        .lock()
        .unwrap()
        .map(|t| t.elapsed() < Duration::from_millis(300))
        .unwrap_or(false);
    if !recent {
        show_popup(app);
    }
}

/// Ana pencereyi (Ekranlar, Ayarlar, Hakkında…) açar/öne getirir; açılır pencere kapanır.
/// macOS'ta pencere açıkken Dock simgesi görünür (Regular); kapanınca tepsi uygulamasına döner (Accessory).
fn show_window(app: &AppHandle, page: Option<&str>) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
    }
    if let Some(w) = app.get_webview_window("pencere") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        if let Some(p) = page {
            let _ = w.emit("navigate", p.to_string());
        }
    }
}

fn menu_labels(lang: &str) -> (&'static str, &'static str, &'static str) {
    if lang == "en" {
        ("Open", "Settings…", "Quit")
    } else {
        ("Aç", "Ayarlar…", "Çık")
    }
}

fn build_menu(app: &AppHandle, lang: &str) -> tauri::Result<Menu<tauri::Wry>> {
    let (open, settings, quit) = menu_labels(lang);
    let open_i = MenuItem::with_id(app, "open", open, true, None::<&str>)?;
    let settings_i = MenuItem::with_id(app, "settings", settings, true, None::<&str>)?;
    let quit_i = MenuItem::with_id(app, "quit", quit, true, None::<&str>)?;
    Menu::with_items(app, &[&open_i, &settings_i, &quit_i])
}

fn rebuild_tray_menu(app: &AppHandle, lang: &str) {
    if let Some(tray) = app.tray_by_id("main") {
        if let Ok(menu) = build_menu(app, lang) {
            let _ = tray.set_menu(Some(menu));
        }
    }
}

// ------------------------------------------------------------------ giriş noktası

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let config = state::load_config();
    let lang = config.settings.language.clone();
    let mgr = Arc::new(Mutex::new(Manager::new(config)));

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_window(app, None);
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, sc, event| {
                    if event.state != tauri_plugin_global_shortcut::ShortcutState::Pressed {
                        return;
                    }
                    let Some(st) = app.try_state::<AppState>() else { return };
                    let s = st.mgr.lock().unwrap().config.settings.clone();
                    let matches = |cfg_sc: &str| {
                        let c = cfg_sc.trim();
                        !c.is_empty() && c.parse::<tauri_plugin_global_shortcut::Shortcut>().map(|p| p == *sc).unwrap_or(false)
                    };
                    if matches(&s.shortcut_bright_up) {
                        tray_step_brightness(app, 5);
                    } else if matches(&s.shortcut_bright_down) {
                        tray_step_brightness(app, -5);
                    } else if matches(&s.shortcut_popup) {
                        toggle_popup(app);
                    }
                })
                .build(),
        )
        .manage(AppState {
            mgr: mgr.clone(),
            tray_rect: Mutex::new(None),
            tray_hovering: Mutex::new(false),
            last_tray_visual: Mutex::new(None),
            last_hidden: Mutex::new(None),
        })
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            // Güncelleme/yeniden kurulum Windows başlangıç kaydını silebiliyor: açılışta yeniden yaz.
            #[cfg(target_os = "windows")]
            if app.state::<AppState>().mgr.lock().map(|m| m.config.settings.start_at_login).unwrap_or(false) {
                plat::set_login_item(true);
            }

            // Windows: kenarlıksız saydam popup'ta sistem gölgesi içeriğin çevresine beyaz çerçeve çiziyor.
            #[cfg(target_os = "windows")]
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.set_shadow(false);
                // Gölge kapalıyken Windows 11 pencere köşesini de yuvarlamıyor: efekt kare kalıp içteki
                // yuvarlak çizginin arkasından taşıyordu. Köşeyi DWM'den ayrıca istiyoruz (8 px).
                if let Ok(hwnd) = w.hwnd() {
                    use windows::Win32::Graphics::Dwm::{
                        DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
                    };
                    let kose = DWMWCP_ROUND;
                    unsafe {
                        let _ = DwmSetWindowAttribute(
                            windows::Win32::Foundation::HWND(hwnd.0 as _),
                            DWMWA_WINDOW_CORNER_PREFERENCE,
                            std::ptr::from_ref(&kose).cast(),
                            std::mem::size_of_val(&kose) as u32,
                        );
                    }
                }
            }

            // Tepsi popup'ı sistem stilinde: macOS popover vibrancy, Windows Mica (yedek Acrylic).
            // Efekt pencere gösterilmeden önce uygulanır (ilk açılışta flaş olmaz); CSS zemini şeffaf bırakır.
            if let Some(w) = app.get_webview_window("main") {
                use tauri::window::{Effect, EffectState, EffectsBuilder};
                #[cfg(target_os = "macos")]
                let _ = w.set_effects(
                    EffectsBuilder::new().effect(Effect::Popover).state(EffectState::Active).radius(10.0).build(),
                );
                #[cfg(target_os = "windows")]
                if w.set_effects(EffectsBuilder::new().effect(Effect::Mica).build()).is_err() {
                    let _ = w.set_effects(EffectsBuilder::new().effect(Effect::Acrylic).build());
                }
                #[cfg(not(any(target_os = "macos", target_os = "windows")))]
                let _ = (w, EffectsBuilder::new, Effect::Popover, EffectState::Active);
            }

            let handle = app.handle().clone();
            let menu = build_menu(&handle, &lang)?;
            let init_avg = compute_avg_brightness(&mgr.lock().unwrap());
            let init_light = {
                #[cfg(target_os = "windows")]
                {
                    plat::taskbar_is_light()
                }
                #[cfg(not(target_os = "windows"))]
                {
                    false
                }
            };
            let init_img = tray_icon::render_brightness_tray_icon(init_avg, init_light);
            *app.state::<AppState>().last_tray_visual.lock().unwrap() =
                Some((tray_icon::brightness_ray_count(init_avg), init_light));

            let mut tray = TrayIconBuilder::with_id("main")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .tooltip(format!("tMonitor · {}%", init_avg));
            #[cfg(target_os = "macos")]
            {
                tray = tray.icon_templated(init_img);
            }
            #[cfg(not(target_os = "macos"))]
            {
                tray = tray.icon(init_img);
            }
            tray.on_menu_event(|app, event| match event.id.as_ref() {
                "open" => show_window(app, None),
                "settings" => show_window(app, Some("ayarlar")),
                "quit" => app.exit(0),
                _ => {}
            })
            .on_tray_icon_event(|tray, event| {
                let app = tray.app_handle();
                let scale = app
                    .get_webview_window("main")
                    .and_then(|w| w.scale_factor().ok())
                    .unwrap_or(1.0);
                match event {
                    TrayIconEvent::Enter { rect, .. } | TrayIconEvent::Move { rect, .. } => {
                        let p = rect.position.to_physical::<f64>(scale);
                        let s = rect.size.to_physical::<f64>(scale);
                        let st = app.state::<AppState>();
                        *st.tray_rect.lock().unwrap() = Some((p.x, p.y, s.width, s.height));
                        *st.tray_hovering.lock().unwrap() = true;
                    }
                    TrayIconEvent::Leave { .. } => {
                        *app.state::<AppState>().tray_hovering.lock().unwrap() = false;
                    }
                    TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, rect, .. } => {
                        let p = rect.position.to_physical::<f64>(scale);
                        let s = rect.size.to_physical::<f64>(scale);
                        *app.state::<AppState>().tray_rect.lock().unwrap() = Some((p.x, p.y, s.width, s.height));
                        toggle_popup(app);
                    }
                    _ => {}
                }
            })
            .build(app)?;

            #[cfg(target_os = "windows")]
            tray_scroll::baslat(handle.clone());
            #[cfg(target_os = "macos")]
            tray_scroll_macos::baslat(handle.clone());
            {
                let s = mgr.lock().unwrap().config.settings.clone();
                let _ = register_shortcuts(&handle, &s);
            }

            // Açılışta liste hemen, DDC okumaları arka planda
            display::refresh_async(mgr.clone(), displays_notifier(&handle, &mgr));
            automation::start(mgr.clone(), displays_notifier(&handle, &mgr));
            Ok(())
        })
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::Focused(false) if window.label() == "main" => {
                let _ = window.hide();
                *window.app_handle().state::<AppState>().last_hidden.lock().unwrap() = Some(Instant::now());
            }
            tauri::WindowEvent::ScaleFactorChanged { .. } if window.label() == "main" => {
                // Windows önerdiği boyutu bu olaydan sonra yazar: doğru boyut ardından, ayrı görevde uygulanır.
                let app = window.app_handle().clone();
                tauri::async_runtime::spawn(async move {
                    let Some(w) = app.get_webview_window("main") else { return };
                    popup_boyut::uygula(&w);
                    if w.is_visible().unwrap_or(false) {
                        position_popup(&app);
                    }
                });
            }
            tauri::WindowEvent::CloseRequested { api, .. } if window.label() == "pencere" => {
                // Kapatınca uygulama tepside kalır; Dock simgesi kalkar.
                api.prevent_close();
                let _ = window.hide();
                #[cfg(target_os = "macos")]
                {
                    let _ = window.app_handle().set_activation_policy(tauri::ActivationPolicy::Accessory);
                }
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            get_app_info,
            get_config,
            get_displays,
            refresh_displays,
            retry_missing_displays,
            set_brightness,
            set_contrast,
            set_temperature,
            set_input,
            set_all_brightness,
            reset_display,
            apply_preset,
            update_settings,
            save_presets,
            save_schedules,
            save_app_rules,
            save_display_profile,
            get_peripherals,
            request_input_permission,
            set_input_channel,
            set_shortcut,
            resize_popup,
            open_settings,
            open_url,
            quit_app
        ])
        .build(tauri::generate_context!())
        .expect("error while building monitor-yoneticisi");

    app.run(|handle, event| {
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Reopen { .. } = event {
            // Dock simgesine tıklama: ana pencere
            show_window(handle, None);
            return;
        }
        if let tauri::RunEvent::Exit = event {
            if let Some(st) = handle.try_state::<AppState>() {
                if let Ok(m) = st.mgr.lock() {
                    m.flush();
                    m.save();
                    m.restore_gamma();
                }
            }
        }
    });
}
