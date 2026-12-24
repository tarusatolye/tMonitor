//! Pano ortaklığı 1. adım denemesi: cihazların birbirini bulması ve pano okuma izni.
//! Pano içeriği hiçbir yere yazılmaz ve ağa gönderilmez; günlükte yalnız tür ve uzunluk görünür.

use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use std::collections::HashSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const TUR: &str = "_tmonitor-pano._tcp.local.";
const EN_COK: u64 = 256;

static BASLANGIC: Mutex<Option<Instant>> = Mutex::new(None);

fn yaz(m: impl AsRef<str>) {
    let t = BASLANGIC.lock().unwrap().get_or_insert_with(Instant::now).elapsed().as_secs_f32();
    println!("[{t:7.2}] {}", m.as_ref());
    let _ = std::io::stdout().flush();
}

fn satir_oku(s: &TcpStream) -> std::io::Result<String> {
    let mut l = String::new();
    BufReader::new(s.take(EN_COK)).read_line(&mut l)?;
    Ok(l.trim().chars().filter(|c| !c.is_control()).collect())
}

fn dinle(l: TcpListener, ben: String) {
    for s in l.incoming() {
        let ben = ben.clone();
        match s {
            Ok(mut s) => {
                std::thread::spawn(move || {
                    let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
                    match satir_oku(&s) {
                        Ok(k) => yaz(format!("GELEN bağlantı {:?}: «{k}»", s.peer_addr().ok())),
                        Err(e) => yaz(format!("GELEN bağlantı okunamadı: {e}")),
                    }
                    let _ = s.write_all(format!("{ben}\n").as_bytes());
                });
            }
            Err(e) => yaz(format!("accept hatası: {e}")),
        }
    }
}

fn baglan(adres: SocketAddr, ben: &str) -> bool {
    let t = Instant::now();
    let sonuc = TcpStream::connect_timeout(&adres, Duration::from_secs(4)).and_then(|mut s| {
        s.set_read_timeout(Some(Duration::from_secs(5)))?;
        s.write_all(format!("{ben}\n").as_bytes())?;
        satir_oku(&s)
    });
    match sonuc {
        Ok(k) => {
            yaz(format!("GİDEN bağlantı {adres}: «{k}» ({} ms)", t.elapsed().as_millis()));
            true
        }
        Err(e) => {
            yaz(format!("GİDEN bağlantı {adres} OLMADI: {e} (os {:?})", e.raw_os_error()));
            false
        }
    }
}

fn ag(elle: Option<SocketAddr>) {
    let no = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos() as u32 ^ std::process::id();
    let ben = format!("{}-{no:08x}", std::env::consts::OS);
    let l = TcpListener::bind("0.0.0.0:0").expect("dinleyici");
    let kapi = l.local_addr().unwrap().port();
    yaz(format!("ben {ben}, kapı {kapi}"));
    let b2 = ben.clone();
    std::thread::spawn(move || dinle(l, b2));

    if let Some(a) = elle {
        baglan(a, &ben);
    }

    let d = match ServiceDaemon::new() {
        Ok(d) => d,
        Err(e) => return yaz(format!("mDNS başlamadı: {e}")),
    };
    if let Ok(m) = d.monitor() {
        std::thread::spawn(move || {
            while let Ok(o) = m.recv() {
                yaz(format!("mDNS: {o:?}"));
            }
        });
    }
    let bilgi = ServiceInfo::new(TUR, &ben, &format!("{ben}.local."), "", kapi, &[("s", "1")][..])
        .expect("hizmet bilgisi")
        .enable_addr_auto();
    if let Err(e) = d.register(bilgi) {
        yaz(format!("mDNS kaydı olmadı: {e}"));
    }
    let r = d.browse(TUR).expect("arama");
    let mut tamam = HashSet::new();
    while let Ok(o) = r.recv() {
        match o {
            ServiceEvent::ServiceResolved(b) => {
                if b.get_fullname().starts_with(&ben) || tamam.contains(b.get_fullname()) {
                    continue;
                }
                let v4: Vec<IpAddr> = b.get_addresses_v4().into_iter().map(IpAddr::V4).collect();
                yaz(format!("BULUNDU {} → {v4:?}:{}", b.get_fullname(), b.get_port()));
                if v4.is_empty() {
                    continue;
                }
                tamam.insert(b.get_fullname().to_string());
                let (kapi, ben) = (b.get_port(), ben.clone());
                // Güvenlik duvarı penceresi yanıtlanana kadar bağlantı olmayabilir: 2 dakika denenir.
                std::thread::spawn(move || {
                    for _ in 0..24 {
                        if v4.iter().any(|ip| baglan(SocketAddr::new(*ip, kapi), &ben)) {
                            return;
                        }
                        std::thread::sleep(Duration::from_secs(5));
                    }
                });
            }
            ServiceEvent::ServiceRemoved(_, ad) => {
                yaz(format!("GİTTİ {ad}"));
                tamam.remove(&ad);
            }
            _ => {}
        }
    }
}

#[cfg(target_os = "macos")]
fn pano() {
    use objc2::rc::autoreleasepool;
    use objc2_app_kit::NSPasteboard;
    let mut son = -1;
    let mut bos = 0;
    loop {
        autoreleasepool(|_| {
            let p = NSPasteboard::generalPasteboard();
            let n = p.changeCount();
            if n == son {
                return;
            }
            let izin = |p: &NSPasteboard| match p.accessBehavior().0 {
                0 => "varsayılan (sorar)",
                1 => "sor",
                2 => "her zaman izin",
                3 => "her zaman ret",
                _ => "?",
            };
            let once = izin(&p);
            let turler: Vec<String> = p.types().map(|t| t.iter().map(|x| x.to_string()).collect()).unwrap_or_default();
            // Yazan uygulama panoyu önce boşaltır, sonra doldurur; sayaç yalnız boşaltırken artar.
            // Arada denk gelinirse aynı sayaç birkaç tur daha denenir, yoksa kopya kaçar.
            if turler.is_empty() && bos < 4 {
                bos += 1;
                return;
            }
            bos = 0;
            son = n;
            yaz(format!("PANO değişti #{n}, izin: {once}, türler: {turler:?}"));
            if turler.is_empty() {
                return;
            }
            if turler.iter().any(|t| t == "org.nspasteboard.ConcealedType" || t == "org.nspasteboard.TransientType") {
                return yaz("PANO gizli işaretli: okunmadı");
            }
            let t = Instant::now();
            let sonuc = arboard::Clipboard::new().and_then(|mut c| c.get_text());
            let ne = match sonuc {
                Ok(m) => format!("okundu, {} karakter", m.chars().count()),
                Err(e) => format!("OKUNAMADI: {e}"),
            };
            yaz(format!("PANO {ne} ({} ms bekledi), izin şimdi: {}", t.elapsed().as_millis(), izin(&p)));
        });
        std::thread::sleep(Duration::from_millis(500));
    }
}

fn main() {
    let elle = std::env::args().skip(1).find_map(|a| a.parse::<SocketAddr>().ok());
    let yalniz_ag = std::env::args().any(|a| a == "--ag");
    yaz("başladı");
    #[cfg(target_os = "macos")]
    {
        std::thread::spawn(move || ag(elle));
        if !yalniz_ag {
            std::thread::spawn(pano);
        }
        let mtm = objc2::MainThreadMarker::new().unwrap();
        let app = objc2_app_kit::NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(objc2_app_kit::NSApplicationActivationPolicy::Accessory);
        app.run();
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = yalniz_ag;
        ag(elle);
    }
}
