<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/afis-koyu.svg">
  <source media="(prefers-color-scheme: light)" srcset="docs/readme/afis-acik.svg">
  <img alt="tMonitor — macOS ve Windows" src="docs/readme/afis-koyu.svg" width="100%">
</picture>

<p align="center">
  <a href="LICENSE"><img alt="Lisans: MIT" src="https://img.shields.io/github/license/tarusatolye/tMonitor?style=flat-square&color=c8b89a&labelColor=0c0b0a&label=lisans"></a>
  <img alt="Platform: macOS ve Windows" src="https://img.shields.io/badge/platform-macOS%20%C2%B7%20Windows-c8b89a?style=flat-square&labelColor=0c0b0a">
  <a href="https://github.com/tarusatolye/tMonitor/releases/latest"><img alt="Son sürüm" src="https://img.shields.io/github/v/release/tarusatolye/tMonitor?style=flat-square&color=c8b89a&labelColor=0c0b0a&label=s%C3%BCr%C3%BCm"></a>
</p>

**tMonitor**, macOS ve Windows 10/11 için harici ve dahili ekranların parlaklık, kontrast, renk sıcaklığı ve giriş kaynağı (HDMI / DisplayPort / USB-C) ayarlarını menü çubuğundan ya da sistem tepsisinden yöneten, tek kod tabanlı (Tauri 2 · Rust + React/TypeScript) hafif bir masaüstü uygulamasıdır.

<table>
  <tr>
    <td width="32%"><img src="docs/readme/ekran-ana.png" alt="Açılır pencere: ekranlar, parlaklık ve modlar"></td>
    <td width="68%"><img src="docs/readme/ekran-ayarlar.png" alt="Ayarlar: genel, ekranlar, modlar ve zamanlamalar"></td>
  </tr>
  <tr>
    <td align="center"><sub><b>01</b> · AÇILIR PENCERE</sub></td>
    <td align="center"><sub><b>02</b> · AYARLAR</sub></td>
  </tr>
</table>

### ◢ Ne yapar

- **Donanımsal DDC/CI kontrolü:** harici monitörlerin parlaklığını (VCP `0x10`), kontrastını (`0x12`) ve giriş kaynağını (`0x60`) doğrudan değiştirir. Windows'ta `dxva2.dll`, Apple Silicon'da `IOAVService` kullanılır.
- **Giriş kaynağı değiştirici:** `HDMI 1/2`, `DisplayPort 1/2` ve `USB-C` arasında tek tıkla geçiş; girişlere özel ad verilir, kullanılmayanlar gizlenir (Ayarlar → Ekranlar).
- **Klavye ve fare geçişi (Logitech):** monitörün girişi değişince Easy-Switch destekli klavye ve fare de o girişe atanan bilgisayara geçer (Ayarlar → Ekranlar). Dönüş için öbür bilgisayarda da tMonitor çalışmalıdır; macOS «Giriş İzleme» izni ister.
- **Dahili ekran ve yazılımsal yedek:** dizüstü panelleri Windows'ta WMI, macOS'ta DisplayServices ile yönetilir; DDC/CI desteklemeyen ekranlar gamma tablosuyla yazılımsal karartılır.
- **Renk sıcaklığı (2.700 K – 9.300 K):** ekran başına gamma tablosuyla sıcak kehribardan soğuk mavi tonlara geçiş.
- **Tüm ekranlar ana kontrolü:** tek kaydırıcıyla bağlı bütün ekranların parlaklığı birlikte ayarlanır.
- **Modlar, zamanlamalar, uygulama kuralları:** Film, Gün Işığı, Çalışma ve Gece modları (düzenlenebilir, yenisi eklenebilir); saate göre otomatik değerler; öndeki uygulamaya göre profil.
- **Sade açılır pencere:** tepsi simgesine tıklayınca içeriğe göre boyutlanan küçük pencere açılır. Dil ve «girişte başlat» yalnızca Ayarlar'dadır.
- **Taşınabilir mod (Windows):** `monitor-yoneticisi.exe` yanında `portable.flag` varsa tüm ayarlar `data` klasöründe saklanır.
- **Türkçe / English arayüz:** 10 tema.

### ◢ Kurulum

[**Son sürümü indir →**](https://github.com/tarusatolye/tMonitor/releases/latest)

- **macOS:** indirdiğiniz paketi açıp uygulamayı *Uygulamalar* klasörüne sürükleyin. İmzasız bir sürümde Gatekeeper uyarı verirse uygulamaya sağ tıklayıp «Aç»ı seçin.
- **Windows:** kurulum dosyasını çalıştırın. İmzasız bir sürümde SmartScreen uyarı verirse «Ek bilgi → Yine de çalıştır»ı seçin.

Yeni sürümler `A.B.C` biçimindedir ve [Releases](https://github.com/tarusatolye/tMonitor/releases) sayfasında yayımlanır; uygulamada Ayarlar → Güncellemeler bölümündeki «Güncellemeleri Denetle» ile yeni sürüm aranır.

### ◢ Komut satırı

```bash
# macOS
"tMonitor.app/Contents/MacOS/monitor-yoneticisi" --help
"tMonitor.app/Contents/MacOS/monitor-yoneticisi" --probe
"tMonitor.app/Contents/MacOS/monitor-yoneticisi" --self-test
```

```powershell
# Windows
.\monitor-yoneticisi.exe --help
.\monitor-yoneticisi.exe --probe
.\monitor-yoneticisi.exe --self-test
.\monitor-yoneticisi.exe --set-brightness 60 --display "GS27F"
.\monitor-yoneticisi.exe --apply-preset Gece
```

| Seçenek | Açıklama |
|---|---|
| `--help` | Kullanımı yazar. |
| `--probe` | Ekranları ve denetim modlarını listeler; yalnız okur, hiçbir değer yazmaz. |
| `--self-test` | İç denetimleri çalıştırır. |
| `--set-brightness N` · `--set-contrast N` | Parlaklığı ya da kontrastı ayarlar (`--display AD` ile tek ekran). |
| `--set-temp K` | Renk sıcaklığını ayarlar (2700–9300). |
| `--set-input KOD --display AD` | Giriş kaynağını değiştirir (15 = DP1, 16 = DP2, 17 = HDMI1, 18 = HDMI2, 27 = USB-C). |
| `--apply-preset AD` | Kayıtlı bir modu uygular. |

<details>
<summary><b>Kaynaktan derleme</b></summary>

Node.js 20 ya da üstü, Rust (stable) ve macOS 11+ ya da Windows 10/11 gerekir.

```bash
npm install
npm run tauri dev                         # geliştirme
npm run typecheck                         # tür denetimi
npm run tauri build -- --bundles app      # macOS: .app
npm run tauri build                       # Windows: MSI / NSIS
```

</details>

### ◢ Notlar ve sınırlar

- macOS'ta DDC/CI şu an Apple Silicon içindir; Intel Mac'ler yazılımsal yedeğe düşer. Harici ekranlar kayıt defteri sırasıyla eşlenir.
- Windows'ta DDC/CI'nın olmadığı ekranlar gamma ramp ile karartılır; sürücü kısıtı nedeniyle en fazla yaklaşık %50'ye kadar karartılabilir.
- Uygulama kuralları macOS'ta paket kimliğiyle (`org.videolan.vlc`), Windows'ta exe adıyla (`vlc.exe`) tanımlanır.
- Ayarlar yalnız bu bilgisayarda saklanır.

### ◢ Lisans ve atıf

[MIT](LICENSE) © 2026 Tarus. Kullanım koşulları ve sorumluluk reddi: [KULLANIM-SOZLESMESI.md](KULLANIM-SOZLESMESI.md).

---

<details>
<summary><b>English</b></summary>

**tMonitor** is a lightweight, single-codebase (Tauri 2 · Rust + React/TypeScript) utility for macOS and Windows 10/11. From the menu bar or system tray it controls brightness, contrast, color temperature and input source (HDMI / DisplayPort / USB-C) of external and built-in displays via DDC/CI, with a software-dimming fallback, modes, schedules and per-app rules. Settings stay on your computer. Get it from [Releases](https://github.com/tarusatolye/tMonitor/releases/latest). MIT licensed.

</details>

<p align="center"><sub><a href="https://tarus.tr">tarus.tr</a> · <a href="mailto:bilgi@tarus.tr">bilgi@tarus.tr</a> · PAFTA 06 · EKRAN · ÇARŞAMBA, SAMSUN</sub></p>
