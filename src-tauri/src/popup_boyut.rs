//! Açılır pencerenin boyutu: içerikten gelen yükseklik saklanır ve pencere her açıldığında yeniden uygulanır.
//! Ekran ölçeği pencere gizliyken değişince (monitör uyandı, takıldı) Windows eski piksel boyutunu bırakabiliyor;
//! içerik yüksekliği değişmediği için arayüz boyutu yeniden göndermiyor ve içerik sağdan/alttan kesik kalıyordu.

use std::sync::atomic::{AtomicU32, Ordering};
use tauri::{LogicalSize, WebviewWindow};

const GENISLIK: f64 = 340.0;

/// Arayüzün son istediği yükseklik (mantıksal piksel); 0 = henüz istenmedi.
static YUKSEKLIK: AtomicU32 = AtomicU32::new(0);

pub fn iste(win: &WebviewWindow, yukseklik: f64) {
    YUKSEKLIK.store(yukseklik.clamp(120.0, 900.0).ceil() as u32, Ordering::Relaxed);
    uygula(win);
}

/// Son istenen boyutu şimdiki ekran ölçeğiyle uygular.
pub fn uygula(win: &WebviewWindow) {
    let h = YUKSEKLIK.load(Ordering::Relaxed);
    if h > 0 {
        let _ = win.set_size(LogicalSize::new(GENISLIK, h as f64));
    }
}
