import React, { useEffect, useState } from "react";
import { CalendarX, MonitorOff, Play, Plus, Trash2, AppWindow } from "lucide-react";
import {
  applyPreset, getAppInfo, getDisplays, onEvent, onEventPayload, openUrl, retryMissingDisplays, saveAppRules, saveDisplayProfile, savePresets, saveSchedules, setShortcut, updateSettings
} from "../api/tauri";
import { KisayolKutusu } from "./KisayolKutusu";
import { KlavyeFare } from "./KlavyeFare";
import { presetLabel, t } from "../i18n";
import { checkForUpdate, downloadAndInstall, restart, type UpdateState } from "../updater";
import {
  ALL, DEFAULT_PRESET_KEYS, KNOWN_INPUTS, type AppInfo, type AppRule, type Config, type DisplayInfo, type InputAlias, type Levels,
  type Preset, type Schedule, type ThemeId
} from "../types/app";
import {
  Anahtar, AyarBolumu, AyarlarSayfasi, AyarSatiri, BosDurum, Dugme, GenelBolumu, GuncellemeKarti, HakkindaSayfasi, Secim,
  SEKME_SIMGELERI, SimgeDugmesi, TemaBolumu, UygulamaKabugu, YanMenu, YAN_AYARLAR, YAN_HAKKINDA, type YanOge
} from "./ayarlar";

const LEGACY_THEMES: Record<string, ThemeId> = {
  dark: "karanlik", light: "modern", emerald: "forest", amethyst: "violet",
  amber: "sunset", rose: "sunset", cyber: "ocean", coffee: "sand"
};

const REPO = "https://github.com/tarusatolye/tMonitor";

const UCUNCU_TARAF = [
  { ad: "Tauri", lisans: "Apache-2.0 / MIT", url: "https://github.com/tauri-apps/tauri" },
  { ad: "React", lisans: "MIT", url: "https://github.com/facebook/react" },
  { ad: "lucide-react", lisans: "ISC", url: "https://github.com/lucide-icons/lucide" },
  { ad: "Tailwind CSS", lisans: "MIT", url: "https://github.com/tailwindlabs/tailwindcss" },
  { ad: "serde / serde_json (Rust)", lisans: "MIT / Apache-2.0", url: "https://github.com/serde-rs/serde" },
  { ad: "libc / core-foundation-sys (Rust)", lisans: "MIT / Apache-2.0", url: "https://github.com/rust-lang/libc" },
  { ad: "windows-rs (Rust)", lisans: "MIT / Apache-2.0", url: "https://github.com/microsoft/windows-rs" }
];

const uid = () => Math.random().toString(36).slice(2) + Date.now().toString(36);

type Lang = "tr" | "en";

interface Props {
  config: Config;
  reload: () => void;
}

export const SettingsView: React.FC<Props> = ({ config, reload }) => {
  const s = config.settings;
  const lang = s.language;
  const [displays, setDisplays] = useState<DisplayInfo[]>([]);
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [update, setUpdate] = useState<UpdateState>({ kind: "idle" });
  const save = (next: typeof s) => void updateSettings(next).then(reload);
  const refresh = () => { void getDisplays().then(setDisplays); void getAppInfo().then(setInfo); };
  useEffect(refresh, []);
  // Monitör geç yanıt verince liste kendiliğinden yenilenir; pencereye dönüşte eksik ekran yeniden denenir.
  useEffect(() => {
    let un: (() => void) | undefined;
    void onEvent("displays-changed", () => void getDisplays().then(setDisplays)).then((u) => (un = u));
    const odak = () => void retryMissingDisplays();
    window.addEventListener("focus", odak);
    return () => { un?.(); window.removeEventListener("focus", odak); };
  }, []);
  const [sayfa, setSayfa] = useState<string>("ekranlar");
  const git = (id: string) => { setSayfa(id); refresh(); };
  // Rust (popup dişlisi, tepsi «Ayarlar…», dock) belirli sayfayı açtırabilir.
  useEffect(() => {
    let un: (() => void) | undefined;
    void onEventPayload<string>("navigate", (id) => { if (typeof id === "string") git(id); }).then((u) => (un = u));
    return () => un?.();
  }, []);

  const runUpdate = async () => {
    setUpdate({ kind: "checking" });
    try {
      const u = await checkForUpdate();
      void updateSettings({ ...s, lastUpdateCheck: Date.now() }).then(reload);
      if (!u) return setUpdate({ kind: "none" });
      setUpdate({ kind: "downloading", version: u.version, percent: null });
      await downloadAndInstall((percent) => setUpdate({ kind: "downloading", version: u.version, percent }));
      setUpdate({ kind: "ready", version: u.version });
    } catch (e) {
      console.error(e);
      setUpdate({ kind: "error", message: String(e) });
    }
  };

  const app = t(lang, "appTitle");
  const simge = <img src="/logo.png" alt="" />;
  const surum = info?.version ?? "";

  const sayfaBasligi = (id: string) => t(lang, id === "ekranlar" ? "tabDisplays" : id === "modlar" ? "tabModes" : id === "zamanlama" ? "tabSchedules" : "tabRules");
  const ogeler: YanOge[] = [
    { id: "ekranlar", ad: t(lang, "tabDisplays"), simge: SEKME_SIMGELERI.ekranlar },
    { id: "modlar", ad: t(lang, "tabModes"), simge: SEKME_SIMGELERI.modlar },
    { id: "zamanlama", ad: t(lang, "tabSchedules"), simge: SEKME_SIMGELERI.zamanlama },
    { id: "kurallar", ad: t(lang, "tabRules"), simge: SEKME_SIMGELERI.kurallar }
  ];

  return (
    <UygulamaKabugu
      uygulama={app}
      simge={simge}
      surum={surum}
      onBaglanti={(u) => void openUrl(u)}
      yan={<YanMenu dil={lang} ogeler={ogeler} aktif={sayfa} onSec={git} />}
    >
      {sayfa === YAN_AYARLAR && (
        <AyarlarSayfasi
          dil={lang}
          tema={<TemaBolumu dil={lang} tema={LEGACY_THEMES[s.theme] ?? s.theme} onDegis={(th) => save({ ...s, theme: th })} />}
          genel={
            <GenelBolumu
              dil={lang}
              onDil={(l) => save({ ...s, language: l })}
              giristeBaslat={s.startAtLogin}
              onGiristeBaslat={(v) => save({ ...s, startAtLogin: v })}
              ayarDosyasi={info?.configPath}
              ek={
                <>
                  {info?.portable && <AyarSatiri etiket={t(lang, "portableOn")} />}
                  <AyarSatiri etiket={t(lang, "shortcutBrightUp")}>
                    <KisayolKutusu lang={lang} deger={s.shortcutBrightUp ?? ""} onDegis={async (k) => { await setShortcut("bright_up", k); reload(); }} />
                  </AyarSatiri>
                  <AyarSatiri etiket={t(lang, "shortcutBrightDown")}>
                    <KisayolKutusu lang={lang} deger={s.shortcutBrightDown ?? ""} onDegis={async (k) => { await setShortcut("bright_down", k); reload(); }} />
                  </AyarSatiri>
                  <AyarSatiri etiket={t(lang, "shortcutPopup")}>
                    <KisayolKutusu lang={lang} deger={s.shortcutPopup ?? ""} onDegis={async (k) => { await setShortcut("popup", k); reload(); }} />
                  </AyarSatiri>
                </>
              }
            />
          }
        />
      )}
      {sayfa === YAN_HAKKINDA && (
        <HakkindaSayfasi
          dil={lang}
          uygulama={app}
          simge={simge}
          surum={surum}
          aciklama={t(lang, "aboutDesc")}
          depoUrl={REPO}
          sozlesmeUrl={`${REPO}/blob/main/KULLANIM-SOZLESMESI.md`}
          ucuncuTaraf={UCUNCU_TARAF}
          onBaglanti={(u) => void openUrl(u)}
          guncelleme={
            <GuncellemeKarti
              dil={lang}
              durum={update}
              otomatik={s.autoUpdateCheck}
              onOtomatik={(v) => save({ ...s, autoUpdateCheck: v })}
              onDenetle={() => void runUpdate()}
              onYenidenBaslat={() => void restart()}
            />
          }
        />
      )}
      {sayfa !== YAN_AYARLAR && sayfa !== YAN_HAKKINDA && (
        <div className="tarus-ayar-alan">
          <div className="tarus-ayar-icerik-kolon">
            <h2 className="tarus-ayar-baslik">{sayfaBasligi(sayfa)}</h2>
            {sayfa === "ekranlar" && (
              <>
                <Displays lang={lang} displays={displays} setDisplays={setDisplays} config={config} />
                <KlavyeFare lang={lang} config={config} displays={displays} save={save} reload={reload} />
              </>
            )}
            {sayfa === "modlar" && <Modes config={config} displays={displays} reload={reload} />}
            {sayfa === "zamanlama" && <Schedules config={config} displays={displays} reload={reload} />}
            {sayfa === "kurallar" && <Rules config={config} displays={displays} info={info} reload={reload} />}
          </div>
        </div>
      )}
    </UygulamaKabugu>
  );
};

// ---------------------------------------------------------------- Ekranlar

const Displays: React.FC<{ lang: Lang; displays: DisplayInfo[]; setDisplays: (d: DisplayInfo[]) => void; config: Config }> = ({ lang, displays, setDisplays, config }) => (
  <>
    {displays.length === 0 && <BosDurum simge={MonitorOff} baslik={t(lang, "noDisplaysTitle")} aciklama={t(lang, "noDisplays")} />}
    {displays.map((d) => (
      <DisplayCard key={d.id} d={d} lang={lang} config={config} setDisplays={setDisplays} />
    ))}
  </>
);

const DisplayCard: React.FC<{ d: DisplayInfo; lang: Lang; config: Config; setDisplays: (d: DisplayInfo[]) => void }> = ({ d, lang, config, setDisplays }) => {
  const prof = config.profiles[d.id];
  const [name, setName] = useState(prof?.customName ?? "");
  const [aliases, setAliases] = useState<InputAlias[]>(
    KNOWN_INPUTS.map(([code]) => {
      const a = prof?.inputAliases?.find((x) => x.code === code);
      return { code, name: a?.name ?? "", enabled: a?.enabled ?? true };
    })
  );
  const commit = (n: string, a: InputAlias[]) => void saveDisplayProfile(d.id, n, a).then(setDisplays);
  return (
    <AyarBolumu baslik={d.systemName}>
      <AyarSatiri
        etiket={t(lang, "controlMode")}
        deger={t(lang, d.mode === "ddc" ? "modeDdc" : d.mode === "builtin" ? "modeBuiltin" : "modeSoftware")}
      />
      <AyarSatiri etiket={t(lang, "customName")} aciklama={t(lang, "customNameHint")}>
        <input className="tarus-input" aria-label={t(lang, "customName")} value={name} onChange={(e) => setName(e.target.value)} onBlur={() => commit(name, aliases)} />
      </AyarSatiri>
      {d.mode === "ddc" && aliases.map((a, i) => (
        <AyarSatiri key={a.code} etiket={KNOWN_INPUTS[i][1]} aciklama={i === 0 ? t(lang, "inputNames") : undefined}>
          <div className="ayar-ikili">
            <input
              className="tarus-input" aria-label={KNOWN_INPUTS[i][1]} placeholder={KNOWN_INPUTS[i][1]} value={a.name}
              onChange={(e) => setAliases(aliases.map((x, j) => (j === i ? { ...x, name: e.target.value } : x)))}
              onBlur={() => commit(name, aliases)}
            />
            <Anahtar
              acik={a.enabled} etiket={KNOWN_INPUTS[i][1]}
              onDegis={(v) => { const next = aliases.map((x, j) => (j === i ? { ...x, enabled: v } : x)); setAliases(next); commit(name, next); }}
            />
          </div>
        </AyarSatiri>
      ))}
    </AyarBolumu>
  );
};

// ---------------------------------------------------------------- Ortak düzenleyiciler

const TargetSelect: React.FC<{ lang: Lang; value: string; displays: DisplayInfo[]; onChange: (v: string) => void }> = ({ lang, value, displays, onChange }) => {
  const secenekler = [
    { value: ALL, label: t(lang, "allDisplaysTarget") },
    ...displays.map((d) => ({ value: d.id, label: d.name })),
    ...(value !== ALL && !displays.some((d) => d.id === value) ? [{ value, label: value }] : [])
  ];
  return <Secim deger={value} onDegis={onChange} secenekler={secenekler} etiket={t(lang, "target")} />;
};

const NumberOpt: React.FC<{ label: string; value: number | null; min: number; max: number; step?: number; def: number; lang: Lang; onChange: (v: number | null) => void }> = ({ label, value, min, max, step, def, lang, onChange }) => (
  <AyarSatiri etiket={label}>
    <div className="ayar-ikili">
      <input
        className="tarus-input ayar-sayi" type="number" aria-label={label} min={min} max={max} step={step ?? 1} disabled={value === null} value={value ?? ""}
        onChange={(e) => onChange(Math.max(min, Math.min(max, Number(e.target.value) || min)))}
      />
      <Anahtar acik={value !== null} onDegis={(v) => onChange(v ? def : null)} etiket={`${label} · ${t(lang, "keep")}`} />
    </div>
  </AyarSatiri>
);

const LevelEditor: React.FC<{ lang: Lang; v: Levels; onChange: (v: Levels) => void }> = ({ lang, v, onChange }) => (
  <>
    <NumberOpt lang={lang} label={t(lang, "brightness") + " %"} value={v.brightness} min={0} max={100} def={70} onChange={(x) => onChange({ ...v, brightness: x })} />
    <NumberOpt lang={lang} label={t(lang, "contrast") + " %"} value={v.contrast} min={0} max={100} def={50} onChange={(x) => onChange({ ...v, contrast: x })} />
    <NumberOpt lang={lang} label={t(lang, "temperature") + " K"} value={v.temperature} min={2700} max={9300} step={100} def={6500} onChange={(x) => onChange({ ...v, temperature: x })} />
  </>
);

const Ekle: React.FC<{ label: string; onClick: () => void }> = ({ label, onClick }) => (
  <div><Dugme simge={Plus} onClick={onClick}>{label}</Dugme></div>
);

// ---------------------------------------------------------------- Modlar

const Modes: React.FC<{ config: Config; displays: DisplayInfo[]; reload: () => void }> = ({ config, displays, reload }) => {
  const lang = config.settings.language;
  const [items, setItems] = useState<Preset[]>(config.presets);
  const persist = (next: Preset[]) => { setItems(next); void savePresets(next).then(reload); };
  const upd = (id: string, patch: Partial<Preset>) => persist(items.map((p) => (p.id === id ? { ...p, ...patch } : p)));
  return (
    <>
      <div className="tarus-ayar-satir-aciklama">{t(lang, "modesDesc")}</div>
      {items.map((p) => (
        <AyarBolumu key={p.id}>
          <AyarSatiri etiket={t(lang, "name")}>
            <div className="ayar-ikili">
              <input className="tarus-input" aria-label={t(lang, "name")} placeholder={presetLabel(lang, { key: p.key, name: "" }) || t(lang, "name")} value={p.name} onChange={(e) => setItems(items.map((x) => (x.id === p.id ? { ...x, name: e.target.value } : x)))} onBlur={() => persist(items)} />
              <Dugme simge={Play} onClick={() => void applyPreset(p.id)}>{t(lang, "apply")}</Dugme>
              {!DEFAULT_PRESET_KEYS.includes(p.key) && (
                <SimgeDugmesi simge={Trash2} gorunum="tehlike" etiket={t(lang, "delete")} onClick={() => persist(items.filter((x) => x.id !== p.id))} />
              )}
            </div>
          </AyarSatiri>
          <AyarSatiri etiket={t(lang, "target")}>
            <TargetSelect lang={lang} value={p.target} displays={displays} onChange={(v) => upd(p.id, { target: v })} />
          </AyarSatiri>
          <LevelEditor lang={lang} v={p} onChange={(v) => upd(p.id, v)} />
        </AyarBolumu>
      ))}
      <Ekle label={t(lang, "addPreset")} onClick={() => persist([...items, { id: uid(), key: "custom", name: t(lang, "newMode"), target: ALL, brightness: 70, contrast: null, temperature: 6500 }])} />
    </>
  );
};

// ---------------------------------------------------------------- Zamanlamalar

const Schedules: React.FC<{ config: Config; displays: DisplayInfo[]; reload: () => void }> = ({ config, displays, reload }) => {
  const lang = config.settings.language;
  const [items, setItems] = useState<Schedule[]>(config.schedules);
  const persist = (next: Schedule[]) => { setItems(next); void saveSchedules(next).then(reload); };
  const upd = (id: string, patch: Partial<Schedule>) => persist(items.map((s) => (s.id === id ? { ...s, ...patch } : s)));
  return (
    <>
      <div className="tarus-ayar-satir-aciklama">{t(lang, "schedulesDesc")}</div>
      {items.length === 0 && <BosDurum simge={CalendarX} baslik={t(lang, "noSchedulesTitle")} aciklama={t(lang, "noSchedules")} />}
      {items.map((s) => (
        <AyarBolumu key={s.id}>
          <AyarSatiri etiket={t(lang, "time")}>
            <div className="ayar-ikili">
              <input className="tarus-input" type="time" aria-label={t(lang, "time")} value={s.time} onChange={(e) => upd(s.id, { time: e.target.value })} />
              <Anahtar acik={s.enabled} onDegis={(v) => upd(s.id, { enabled: v })} etiket={t(lang, "time")} />
              <SimgeDugmesi simge={Trash2} gorunum="tehlike" etiket={t(lang, "delete")} onClick={() => persist(items.filter((x) => x.id !== s.id))} />
            </div>
          </AyarSatiri>
          <AyarSatiri etiket={t(lang, "target")}>
            <TargetSelect lang={lang} value={s.target} displays={displays} onChange={(v) => upd(s.id, { target: v })} />
          </AyarSatiri>
          <LevelEditor lang={lang} v={s} onChange={(v) => upd(s.id, v)} />
        </AyarBolumu>
      ))}
      <Ekle label={t(lang, "addSchedule")} onClick={() => persist([...items, { id: uid(), enabled: true, time: "20:00", target: ALL, brightness: 40, contrast: null, temperature: 4500 }])} />
    </>
  );
};

// ---------------------------------------------------------------- Uygulama kuralları

const Rules: React.FC<{ config: Config; displays: DisplayInfo[]; info: AppInfo | null; reload: () => void }> = ({ config, displays, info, reload }) => {
  const lang = config.settings.language;
  const [items, setItems] = useState<AppRule[]>(config.appRules);
  const persist = (next: AppRule[]) => { setItems(next); void saveAppRules(next).then(reload); };
  const upd = (id: string, patch: Partial<AppRule>) => persist(items.map((s) => (s.id === id ? { ...s, ...patch } : s)));
  const hint = info?.platform === "windows" ? t(lang, "appIdWin") : t(lang, "appIdMac");
  return (
    <>
      <div className="tarus-ayar-satir-aciklama">{t(lang, "rulesDesc")}</div>
      {items.length === 0 && <BosDurum simge={AppWindow} baslik={t(lang, "noRulesTitle")} aciklama={t(lang, "noRules")} />}
      {items.map((r) => (
        <AyarBolumu key={r.id}>
          <AyarSatiri etiket={t(lang, "tabRules")} aciklama={hint}>
            <div className="ayar-ikili">
              <input className="tarus-input" aria-label={hint} placeholder={hint} value={r.appId} onChange={(e) => setItems(items.map((x) => (x.id === r.id ? { ...x, appId: e.target.value } : x)))} onBlur={() => persist(items)} />
              <Anahtar acik={r.enabled} onDegis={(v) => upd(r.id, { enabled: v })} etiket={t(lang, "tabRules")} />
              <SimgeDugmesi simge={Trash2} gorunum="tehlike" etiket={t(lang, "delete")} onClick={() => persist(items.filter((x) => x.id !== r.id))} />
            </div>
          </AyarSatiri>
          <AyarSatiri etiket={t(lang, "target")}>
            <TargetSelect lang={lang} value={r.target} displays={displays} onChange={(v) => upd(r.id, { target: v })} />
          </AyarSatiri>
          <LevelEditor lang={lang} v={r} onChange={(v) => upd(r.id, v)} />
        </AyarBolumu>
      ))}
      <Ekle label={t(lang, "addRule")} onClick={() => persist([...items, { id: uid(), enabled: true, appId: "", target: ALL, brightness: 80, contrast: null, temperature: 6500 }])} />
    </>
  );
};
