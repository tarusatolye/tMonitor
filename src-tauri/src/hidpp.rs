//! Logitech klavye ve farelerin kanalını (Easy-Switch) değiştirir: HID++ 2.0, uzun rapor (0x11).
//! Monitörün girişi tMonitor'den değişince cihazlar da o girişe atanan kanala gönderilir.
//!
//! - Dongle (Bolt/Unifying): alıcının satıcı arabirimi, cihazlar 1–6 numaralı yuvalarda.
//! - Bluetooth: cihazın kendi satıcı arabirimi, numara 0xFF.
//!
//! Öbür bilgisayara geçen cihaz buradan geri çağrılamaz; dönüşü oradaki tMonitor yapar.

use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Kanal {
    /// 1'den başlar (cihazın üzerindeki düğmeyle aynı).
    pub no: u8,
    /// Cihazın o kanal için sakladığı bilgisayar adı; boş olabilir.
    pub ad: String,
    pub esli: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Cihaz {
    /// Cihazın birim kimliği; bağlantı türünden bağımsızdır.
    pub id: String,
    pub ad: String,
    pub dongle: bool,
    /// Yanıt verdi mi? Uyuyan ya da başka bilgisayara geçen cihaz son bilinen hâliyle listede kalır.
    pub burada: bool,
    /// Bu bilgisayarın kanalı (1'den başlar).
    pub kanal: u8,
    pub kanallar: Vec<Kanal>,
    #[serde(skip)]
    pub tur: u8,
}

/// Ayarlar'daki «Klavye ve Fare» bölümünün verisi.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CevreDurumu {
    /// macOS «Giriş İzleme» izni; başka sistemde her zaman açık.
    pub izin: bool,
    /// Kanal değiştirebilen bir Logitech arabirimi takılı ya da eşli.
    pub var: bool,
    pub cihazlar: Vec<Cihaz>,
}

// ---------------------------------------------------------------- HID++ çerçevesi

const RAPOR: u8 = 0x11;
const BOY: usize = 20;
/// Yanıtı başka HID++ yazılımının isteklerinden ayıran yazılım kimliği (1–15).
const YAZILIM: u8 = 0x0B;
const PING: u8 = 0x5A;

const OZ_KIMLIK: u16 = 0x0003;
const OZ_AD: u16 = 0x0005;
const OZ_KANAL: u16 = 0x1814;
const OZ_KANAL_BILGI: u16 = 0x1815;

fn cerceve(cihaz: u8, sira: u8, islev: u8, veri: &[u8]) -> [u8; BOY] {
    let mut b = [0u8; BOY];
    b[0] = RAPOR;
    b[1] = cihaz;
    b[2] = sira;
    b[3] = (islev << 4) | YAZILIM;
    for (hedef, v) in b[4..].iter_mut().zip(veri) {
        *hedef = *v;
    }
    b
}

#[derive(Debug, PartialEq)]
enum Yanit {
    Tamam([u8; 16]),
    Hata,
    /// Başka bir isteğin yanıtı ya da olay bildirimi.
    Baska,
}

fn yanit_coz(b: &[u8], cihaz: u8, sira: u8, islev: u8) -> Yanit {
    if b.len() < BOY || b[0] != RAPOR || b[1] != cihaz {
        return Yanit::Baska;
    }
    let imza = (islev << 4) | YAZILIM;
    if b[2] == sira && b[3] == imza {
        let mut v = [0u8; 16];
        v.copy_from_slice(&b[4..BOY]);
        return Yanit::Tamam(v);
    }
    if b[2] == 0xFF && b[3] == sira && b[4] == imza {
        return Yanit::Hata;
    }
    Yanit::Baska
}

/// Cihaz gönderilmeli mi? `hedef` 1'den başlar. Eşli olmayan kanala gönderilen cihaz eşleşme
/// moduna girip iki bilgisayardan da kopar; o yüzden atlanır.
fn gonderilir(simdiki: u8, hedef: u8, kanal_sayisi: u8, esli: Option<bool>) -> bool {
    hedef >= 1 && hedef <= kanal_sayisi && hedef != simdiki && esli != Some(false)
}

/// İç denetim (`--self-test`): cihaza dokunmaz.
pub fn oz_denetim() -> bool {
    let istek = cerceve(3, 10, 1, &[2]);
    let mut yanit = istek;
    yanit[4] = 7;
    let mut hata = cerceve(3, 0xFF, 0, &[]);
    hata[3] = 10;
    hata[4] = istek[3];
    istek[..5] == [0x11, 3, 10, 0x1B, 2]
        && matches!(yanit_coz(&yanit, 3, 10, 1), Yanit::Tamam(v) if v[0] == 7)
        && yanit_coz(&hata, 3, 10, 1) == Yanit::Hata
        && yanit_coz(&yanit, 1, 10, 1) == Yanit::Baska
        && gonderilir(1, 3, 3, Some(true))
        && !gonderilir(3, 3, 3, Some(true))
        && !gonderilir(1, 2, 3, Some(false))
        && !gonderilir(1, 0, 3, None)
        && !gonderilir(1, 4, 3, None)
}

// ---------------------------------------------------------------- cihaz erişimi

#[cfg(any(target_os = "windows", target_os = "macos"))]
mod erisim {
    use super::*;
    use hidapi::{HidApi, HidDevice};
    use std::collections::HashSet;
    use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
    use std::sync::OnceLock;
    use std::time::{Duration, Instant};

    const LOGITECH: u16 = 0x046D;
    /// Unifying, Unifying (yeni) ve Bolt alıcıları.
    const ALICILAR: [u16; 3] = [0xC52B, 0xC532, 0xC548];
    const YUVALAR: std::ops::RangeInclusive<u8> = 1..=6;
    const DOGRUDAN: u8 = 0xFF;

    const YANIT_SURESI: Duration = Duration::from_millis(500);
    /// Uykudaki cihaz ilk seslenişe geç yanıt verir; klavye ve fare bulununca bu süre beklenmez.
    const UYANMA_SURESI: Duration = Duration::from_millis(1500);
    /// Uyuyan cihaz ancak dokununca bağlanır: giriş değiştikten sonra bu süre boyunca yeniden denenir.
    const BEKLEME: Duration = Duration::from_secs(60);
    const ARALIK: Duration = Duration::from_secs(2);

    enum Istek {
        Tara(Sender<CevreDurumu>),
        Gecir { hedef: u8, haric: Vec<String> },
    }

    struct Gecis {
        hedef: u8,
        haric: Vec<String>,
        bitis: Instant,
        /// Bir kez gönderilip buradan ayrılan cihaz yeniden gönderilmez (kullanıcı elle geri almış olabilir).
        ayrilan: HashSet<String>,
        gonderilen: HashSet<String>,
    }

    /// HID erişimi tek ve kalıcı bir iş parçacığındadır: istekler karışmaz, macOS'ta IOHIDManager'ın
    /// bağlı olduğu çalışma döngüsü uygulama boyunca yaşar.
    fn kuyruk() -> &'static Sender<Istek> {
        static KUYRUK: OnceLock<Sender<Istek>> = OnceLock::new();
        KUYRUK.get_or_init(|| {
            let (tx, rx) = channel();
            std::thread::spawn(move || isci(rx));
            tx
        })
    }

    /// Bağlı cihazları okur (kanal değiştirmez). Önceden istenen geçişin ilk denemesi bitmeden dönmez.
    pub fn tara() -> CevreDurumu {
        let (tx, rx) = channel();
        if kuyruk().send(Istek::Tara(tx)).is_err() {
            return CevreDurumu::default();
        }
        rx.recv().unwrap_or_default()
    }

    /// Cihazları `hedef` kanalına (1'den başlar) gönderir; arka planda çalışır. Yeni istek öncekini iptal eder.
    pub fn gecir(hedef: u8, haric: Vec<String>) {
        let _ = kuyruk().send(Istek::Gecir { hedef, haric });
    }

    fn isci(rx: Receiver<Istek>) {
        let mut api: Option<HidApi> = None;
        let mut gecis: Option<Gecis> = None;
        let mut bilinen: Vec<Cihaz> = vec![];
        loop {
            let istek = if gecis.is_some() {
                match rx.recv_timeout(ARALIK) {
                    Ok(i) => Some(i),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            } else {
                match rx.recv() {
                    Ok(i) => Some(i),
                    Err(_) => return,
                }
            };
            if api.is_none() {
                api = HidApi::new().ok();
            }
            match istek {
                Some(Istek::Tara(yanit)) => {
                    let _ = yanit.send(api.as_mut().map(|a| durum(a, &mut bilinen)).unwrap_or_default());
                    continue;
                }
                Some(Istek::Gecir { hedef, haric }) => {
                    gecis = Some(Gecis {
                        hedef,
                        haric,
                        bitis: Instant::now() + BEKLEME,
                        ayrilan: HashSet::new(),
                        gonderilen: HashSet::new(),
                    });
                }
                None => {}
            }
            if let (Some(g), Some(a)) = (gecis.as_mut(), api.as_mut()) {
                gecis_dene(a, g);
            }
            if gecis.as_ref().is_some_and(|g| Instant::now() >= g.bitis) {
                gecis = None;
            }
        }
    }

    fn gecis_dene(api: &mut HidApi, g: &mut Gecis) {
        let mut burada = HashSet::new();
        her_cihaz(api, |c| {
            let Some(id) = c.kimlik() else { return };
            burada.insert(id.clone());
            if g.haric.contains(&id) || g.ayrilan.contains(&id) {
                return;
            }
            let Some((sira, sayi, simdiki)) = c.kanal() else { return };
            let esli = c.kanal_bilgi(g.hedef).map(|(esli, _)| esli);
            if gonderilir(simdiki, g.hedef, sayi, esli) && c.kanala_gonder(sira, g.hedef) {
                g.gonderilen.insert(id);
            }
        });
        for id in &g.gonderilen {
            if !burada.contains(id) {
                g.ayrilan.insert(id.clone());
            }
        }
    }

    fn durum(api: &mut HidApi, bilinen: &mut Vec<Cihaz>) -> CevreDurumu {
        bilinen.iter_mut().for_each(|c| c.burada = false);
        let var = her_cihaz(api, |c| {
            let Some(cihaz) = c.oku() else { return };
            bilinen.retain(|x| x.id != cihaz.id);
            bilinen.push(cihaz);
        });
        bilinen.sort_by(|a, b| (a.tur, &a.ad).cmp(&(b.tur, &b.ad)));
        CevreDurumu { izin: izin_var(), var, cihazlar: bilinen.clone() }
    }

    /// Yanıt veren her cihaz için `f` çağrılır. Dönen değer: uygun bir arabirim görüldü mü?
    fn her_cihaz(api: &mut HidApi, mut f: impl FnMut(&Baglanti)) -> bool {
        if api.refresh_devices().is_err() {
            return false;
        }
        let mut yollar = HashSet::new();
        let arabirimler: Vec<_> = api
            .device_list()
            .filter(|d| d.vendor_id() == LOGITECH)
            .filter_map(|d| {
                let dongle = ALICILAR.contains(&d.product_id()) && d.usage_page() == 0xFF00 && d.usage() == 0x0002;
                let dogrudan = d.usage_page() == 0xFF43 && d.usage() == 0x0202;
                (dongle || dogrudan).then(|| (d.path().to_owned(), dongle))
            })
            .filter(|(yol, _)| yollar.insert(yol.clone()))
            .collect();
        for (yol, dongle) in &arabirimler {
            let Ok(hid) = api.open_path(yol) else { continue };
            for no in uyanik_olanlar(&hid, *dongle) {
                f(&Baglanti { hid: &hid, no, dongle: *dongle });
            }
        }
        !arabirimler.is_empty()
    }

    /// Yuvalara aynı anda seslenir; uyuyan ya da başka bilgisayardaki cihaz yanıt vermez.
    fn uyanik_olanlar(hid: &HidDevice, dongle: bool) -> Vec<u8> {
        let yuvalar: Vec<u8> = if dongle { YUVALAR.collect() } else { vec![DOGRUDAN] };
        let beklenen = yuvalar.iter().filter(|no| hid.write(&cerceve(**no, 0, 1, &[0, 0, PING])).is_ok()).count();
        let mut bulunan = vec![];
        let basla = Instant::now();
        while bulunan.len() < beklenen {
            let sure = if bulunan.len() < 2 { UYANMA_SURESI } else { YANIT_SURESI };
            let Some(b) = oku_rapor(hid, basla + sure) else { break };
            for no in &yuvalar {
                if matches!(yanit_coz(&b, *no, 0, 1), Yanit::Tamam(v) if v[2] == PING) && !bulunan.contains(no) {
                    bulunan.push(*no);
                }
            }
        }
        bulunan
    }

    /// `bitis` anına kadar bir rapor okur; süre dolarsa ya da cihaz koparsa `None`.
    fn oku_rapor(hid: &HidDevice, bitis: Instant) -> Option<Vec<u8>> {
        let kalan = bitis.checked_duration_since(Instant::now())?.as_millis().max(1) as i32;
        let mut b = [0u8; 64];
        match hid.read_timeout(&mut b, kalan) {
            Ok(n) if n > 0 => Some(b[..n].to_vec()),
            _ => None,
        }
    }

    struct Baglanti<'a> {
        hid: &'a HidDevice,
        no: u8,
        dongle: bool,
    }

    impl Baglanti<'_> {
        fn iste(&self, sira: u8, islev: u8, veri: &[u8]) -> Option<[u8; 16]> {
            self.hid.write(&cerceve(self.no, sira, islev, veri)).ok()?;
            let bitis = Instant::now() + YANIT_SURESI;
            while let Some(b) = oku_rapor(self.hid, bitis) {
                match yanit_coz(&b, self.no, sira, islev) {
                    Yanit::Tamam(v) => return Some(v),
                    Yanit::Hata => return None,
                    Yanit::Baska => {}
                }
            }
            None
        }

        /// Özelliğin bu cihazdaki sırası (cihazdan cihaza değişir).
        fn ozellik(&self, no: u16) -> Option<u8> {
            self.iste(0, 0, &no.to_be_bytes()).map(|v| v[0]).filter(|s| *s != 0)
        }

        fn kimlik(&self) -> Option<String> {
            let v = self.iste(self.ozellik(OZ_KIMLIK)?, 0, &[])?;
            Some(v[1..5].iter().map(|b| format!("{b:02x}")).collect())
        }

        /// (özellik sırası, kanal sayısı, şimdiki kanal)
        fn kanal(&self) -> Option<(u8, u8, u8)> {
            let sira = self.ozellik(OZ_KANAL)?;
            let v = self.iste(sira, 0, &[])?;
            Some((sira, v[0], v[1] + 1))
        }

        /// (eşli mi, bilgisayar adı)
        fn kanal_bilgi(&self, kanal: u8) -> Option<(bool, String)> {
            let sira = self.ozellik(OZ_KANAL_BILGI)?;
            let host = kanal.checked_sub(1)?;
            let v = self.iste(sira, 1, &[host])?;
            let boy = v[4] as usize;
            let mut ad = vec![];
            while ad.len() < boy {
                let Some(p) = self.iste(sira, 3, &[host, ad.len() as u8]) else { break };
                ad.extend_from_slice(&p[2..]);
            }
            ad.truncate(boy);
            Some((v[1] == 1, String::from_utf8_lossy(&ad).trim_matches(['\0', ' ']).to_string()))
        }

        /// (ad, tür): tür 0 klavye, 3 fare.
        fn ad(&self) -> Option<(String, u8)> {
            let sira = self.ozellik(OZ_AD)?;
            let boy = self.iste(sira, 0, &[])?[0] as usize;
            let mut ad = vec![];
            while ad.len() < boy {
                ad.extend_from_slice(&self.iste(sira, 1, &[ad.len() as u8])?);
            }
            ad.truncate(boy);
            let tur = self.iste(sira, 2, &[]).map_or(u8::MAX, |v| v[0]);
            Some((String::from_utf8_lossy(&ad).trim_matches(['\0', ' ']).to_string(), tur))
        }

        fn oku(&self) -> Option<Cihaz> {
            let (_, sayi, kanal) = self.kanal()?;
            let id = self.kimlik()?;
            let (ad, tur) = self.ad()?;
            let kanallar = (1..=sayi)
                .map(|no| {
                    let (esli, ad) = self.kanal_bilgi(no).unwrap_or((true, String::new()));
                    Kanal { no, ad, esli }
                })
                .collect();
            Some(Cihaz { id, ad, dongle: self.dongle, burada: true, kanal, kanallar, tur })
        }

        /// Cihaz hemen koptuğu için yanıt beklenmez.
        fn kanala_gonder(&self, sira: u8, kanal: u8) -> bool {
            self.hid.write(&cerceve(self.no, sira, 1, &[kanal - 1])).is_ok()
        }
    }

    #[cfg(target_os = "macos")]
    mod izin {
        /// kIOHIDRequestTypeListenEvent
        const DINLE: u32 = 1;
        #[link(name = "IOKit", kind = "framework")]
        extern "C" {
            fn IOHIDCheckAccess(istek: u32) -> u32;
            fn IOHIDRequestAccess(istek: u32) -> bool;
        }
        pub fn var() -> bool {
            unsafe { IOHIDCheckAccess(DINLE) == 0 }
        }
        /// Sistem izni bir kez sorar; daha önce reddedildiyse Sistem Ayarları'ndaki sayfa açılır.
        pub fn iste() {
            let reddedilmis = unsafe { IOHIDCheckAccess(DINLE) == 1 };
            if !unsafe { IOHIDRequestAccess(DINLE) } && reddedilmis {
                let _ = std::process::Command::new("open")
                    .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent")
                    .spawn();
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    mod izin {
        pub fn var() -> bool {
            true
        }
        pub fn iste() {}
    }
    pub fn izin_var() -> bool {
        izin::var()
    }
    pub fn izin_iste() {
        izin::iste()
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
mod erisim {
    use super::CevreDurumu;
    pub fn tara() -> CevreDurumu {
        CevreDurumu::default()
    }
    pub fn gecir(_: u8, _: Vec<String>) {}
    pub fn izin_iste() {}
}

pub use erisim::{gecir, izin_iste, tara};

#[cfg(test)]
mod tests {
    #[test]
    fn cerceve_ve_gonderme_kurali() {
        assert!(super::oz_denetim());
    }
}
