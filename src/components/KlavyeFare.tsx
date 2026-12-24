import React, { useCallback, useEffect, useState } from "react";
import { getPeripherals, requestInputPermission, setInputChannel } from "../api/tauri";
import { t } from "../i18n";
import { KNOWN_INPUTS, type Config, type DisplayInfo, type LanguageId, type Peripherals, type Settings } from "../types/app";
import { Anahtar, AyarBolumu, AyarSatiri, Dugme, Secim } from "./ayarlar";

interface Props {
  lang: LanguageId;
  config: Config;
  displays: DisplayInfo[];
  save: (s: Settings) => void;
  reload: () => void;
}

/** Ayarlar › Ekranlar: monitörün girişi değişince Logitech klavye ve farenin geçeceği kanal. */
export const KlavyeFare: React.FC<Props> = ({ lang, config, displays, save, reload }) => {
  const s = config.settings;
  const [cevre, setCevre] = useState<Peripherals | null>(null);
  const oku = useCallback(() => void getPeripherals().then(setCevre), []);
  // Cihaz uyanınca ya da Sistem Ayarları'nda izin verilince pencereye dönüşte yenilenir.
  useEffect(() => {
    oku();
    window.addEventListener("focus", oku);
    return () => window.removeEventListener("focus", oku);
  }, [oku]);

  const ddc = displays.filter((d) => d.mode === "ddc");
  if (!cevre || ddc.length === 0 || (!cevre.var && !s.peripheralSwitch)) return null;

  const kapali = !cevre.izin || !s.peripheralSwitch;
  const haric = s.peripheralsOff ?? [];
  const ilk = cevre.cihazlar[0];
  const kanallar = ilk?.kanallar ?? [1, 2, 3].map((no) => ({ no, ad: "", esli: true }));
  const secenekler = [
    { value: "0", label: t(lang, "channelNone") },
    ...kanallar.map((k) => {
      const ad = k.no === ilk?.kanal ? t(lang, "thisComputer") : k.esli ? k.ad : t(lang, "channelEmpty");
      return { value: String(k.no), label: ad ? `${k.no} · ${ad}` : t(lang, "channelNo").replace("{n}", String(k.no)) };
    })
  ];

  // Monitörler kullanılmayan kodları da bildirebiliyor (0x00, 0x2F…): yalnız bilinen, etkin ya da atanmış girişler.
  const girisler = (d: DisplayInfo) => d.inputs.filter((g) =>
    g.enabled && (g.code === d.inputCode || KNOWN_INPUTS.some(([kod]) => kod === g.code) || config.profiles[d.id]?.inputChannels?.[g.code]));

  return (
    <AyarBolumu baslik={t(lang, "peripherals")}>
      {!cevre.izin && (
        <AyarSatiri etiket={t(lang, "inputPermission")}>
          <Dugme onClick={() => void requestInputPermission().then(oku)}>{t(lang, "allow")}</Dugme>
        </AyarSatiri>
      )}
      <AyarSatiri etiket={t(lang, "peripheralSwitch")}>
        <Anahtar
          acik={s.peripheralSwitch ?? false} devreDisi={!cevre.izin} etiket={t(lang, "peripheralSwitch")}
          onDegis={(v) => save({ ...s, peripheralSwitch: v })}
        />
      </AyarSatiri>
      {cevre.cihazlar.map((c) => (
        <AyarSatiri
          key={c.id} etiket={c.ad}
          aciklama={c.burada ? `${t(lang, "channelNo").replace("{n}", String(c.kanal))} · ${c.dongle ? "Dongle" : "Bluetooth"}` : t(lang, "notConnected")}
        >
          <Anahtar
            acik={!haric.includes(c.id)} devreDisi={kapali} etiket={c.ad}
            onDegis={(v) => save({ ...s, peripheralsOff: v ? haric.filter((x) => x !== c.id) : [...haric, c.id] })}
          />
        </AyarSatiri>
      ))}
      {ddc.flatMap((d) => girisler(d).map((g) => {
        const ad = ddc.length > 1 ? `${d.name} · ${g.name}` : g.name;
        return (
          <AyarSatiri key={`${d.id}-${g.code}`} etiket={ad}>
            <Secim
              etiket={ad} devreDisi={kapali} secenekler={secenekler}
              deger={String(config.profiles[d.id]?.inputChannels?.[g.code] ?? 0)}
              onDegis={(v) => void setInputChannel(d.id, g.code, Number(v)).then(reload)}
            />
          </AyarSatiri>
        );
      }))}
    </AyarBolumu>
  );
};
