import type { FC, ReactNode } from 'react';
import { sade } from './ayarlar.i18n';

/**
 * UygulamaKabugu — beş masaüstü uygulamasının ana pencere kabuğu (karar 2026-12-05: tek kabuk).
 * Yuvalar: başlık (simge + ad, sağda `baslikSag`), araç çubuğu (`arac`), yan panel (`yan`), içerik, durum çubuğu.
 * Durum çubuğu (`tam`): sürüm · tarus.tr · özel öğeler (`durum`); sürüm ve bağlantıyı kabuk üretir, uygulama elle yazmaz;
 * çubuk her zaman görünür. `kompakt`: yalnız `durum` yuvası (sürüm/tarus.tr yok). Diğer boş yuvalar çizilmez. `kip`:
 *  - `tam`      (varsayılan): pencere boyu kadar; yan panel solda; içerik kayar.
 *  - `kompakt`  (popup, ör. Monitör/Batarya 340 px): aynı bileşenler sıkı ölçüde; yan panel çizilmez;
 *               yükseklik içeriğe göre (pencere ölçülen yükseklikten boyutlanır); genişliği uygulama verir.
 * Sistem stili: `kompakt` kipte varsayılan (`is-sistem`); popup işletim sistemi görünümündedir (bkz. kit CSS, `platformSinifi()`).
 * Ana pencere ve Ayarlar kit temalarında kalır. Vurgu rengi uygulama token'ından (`--uygulama-renk`) gelir; kit CSS'i `--accent`'i kabuk kapsamında buna bağlar.
 * Uygulamaya özgü stil `app.css`'te yazılır; `tarus-kabuk-*` sınıfları ezilmez.
 */
export type KabukKipi = 'tam' | 'kompakt';

export interface UygulamaKabuguProps {
  /** Ürün adı, «tarus» öneksiz: «Batarya Yöneticisi». */
  uygulama: string;
  /** Uygulama simgesi (ör. `<img src="/logo.png" alt="" />`). */
  simge: ReactNode;
  kip?: KabukKipi;
  /** Başlığın sağındaki yuva (kompakt kipte araçlar buraya konur). */
  baslikSag?: ReactNode;
  /** Başlık satırı (simge + ad). Varsayılan açık; `false` ise ve `baslikSag` yoksa çizilmez
   *  (ör. pencere başlığı zaten adı gösteren tam kip Ayarlar penceresi). Kompakt kipte hep çizilir. */
  baslik?: boolean;
  /** Araç çubuğu yuvası (SimgeDugmesi grubu, arama…). Yalnız `tam` kipte ayrı satır; kompaktta başlığın altında. */
  arac?: ReactNode;
  /** Yan panel yuvası (yalnız `tam` kip). */
  yan?: ReactNode;
  /** Uygulama sürümü (zorunlu; «v» öneki varsa soyulur). `tam` kipte durum çubuğunun solunda kabuk yazar. */
  surum: string;
  /** Sistem stili (yalnız `kompakt`; varsayılan açık): tepsi popup'ı işletim sistemi görünümünde. `false` kit temasını korur. */
  sistem?: boolean;
  /** Dış bağlantı açıcı (Tauri: opener, Electron: shell.openExternal). Verilmezse `window.open`. */
  onBaglanti?: (url: string) => void;
  /** Durum çubuğunun özel öğeleri (eklenti durumu, sayaç…); sürüm ve tarus.tr'den sonra, sağa yaslı. */
  durum?: ReactNode;
  className?: string;
  children: ReactNode;
}

export const UygulamaKabugu: FC<UygulamaKabuguProps> = ({
  uygulama, simge, kip = 'tam', baslikSag, baslik = true, arac, yan, surum, sistem, onBaglanti, durum, className = '', children,
}) => {
  const sistemli = kip === 'kompakt' && sistem !== false;
  const ac = (url: string) => (onBaglanti ? onBaglanti(url) : window.open(url, '_blank', 'noopener'));
  return (
  <div className={`tarus-kabuk is-${kip}${sistemli ? ' is-sistem' : ''} ${className}`.trim()}>
    {(baslik || kip === 'kompakt' || baslikSag) && (
      <header className="tarus-kabuk-baslik">
        <div className="tarus-kabuk-marka-simge">{simge}</div>
        <div className="tarus-kabuk-marka-ad">{uygulama}</div>
        {baslikSag && <div className="tarus-kabuk-baslik-sag">{baslikSag}</div>}
      </header>
    )}
    {arac && <div className="tarus-kabuk-arac">{arac}</div>}
    <div className="tarus-kabuk-govde">
      {yan && kip === 'tam' && <aside className="tarus-kabuk-yan">{yan}</aside>}
      <main className="tarus-kabuk-icerik">{children}</main>
    </div>
    {kip === 'tam' ? (
      <footer className="tarus-kabuk-durum">
        <span className="tarus-kabuk-surum">{sade(surum)}</span>
        <a className="tarus-kabuk-baglanti" href="https://tarus.tr" onClick={(e) => { e.preventDefault(); ac('https://tarus.tr'); }}>tarus.tr</a>
        {durum && <div className="tarus-kabuk-durum-ozel">{durum}</div>}
      </footer>
    ) : (
      durum && <footer className="tarus-kabuk-durum">{durum}</footer>
    )}
  </div>
  );
};
