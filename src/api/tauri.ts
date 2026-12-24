import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { AppInfo, AppRule, Config, DisplayInfo, InputAlias, Peripherals, Preset, Schedule, Settings } from "../types/app";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

// Tarayıcıda (npm run dev) arayüzü denemek için sahte veri
const MOCK_DISPLAYS: DisplayInfo[] = [
  {
    id: "mock-1", name: "GS27F", systemName: "GS27F", builtin: false, mode: "ddc", brightness: 60, contrast: 50,
    temperature: 6500, hasContrast: true, inputCode: 0x11,
    inputs: [
      { code: 0x0f, name: "DisplayPort 1", enabled: true },
      { code: 0x11, name: "HDMI 1", enabled: true },
      { code: 0x1b, name: "USB-C", enabled: true }
    ]
  },
  {
    id: "mock-2", name: "OMEN 27", systemName: "OMEN 27", builtin: false, mode: "software", brightness: 80, contrast: 50,
    temperature: 5600, hasContrast: false, inputCode: 0, inputs: []
  }
];
const MOCK_CONFIG: Config = {
  settings: { language: "tr", theme: "system", startAtLogin: false, autoUpdateCheck: true, lastUpdateCheck: 0 },
  profiles: {},
  presets: ["movie", "daylight", "work", "night"].map((k, i) => ({
    id: k, key: k, name: "", target: "__ALL__",
    brightness: [25, 90, 70, 30][i], contrast: k === "night" ? null : 50, temperature: [3600, 6500, 5600, 3800][i]
  })),
  schedules: [],
  appRules: []
};
const MOCK_CHANNELS = [
  { no: 1, ad: "OFIS-PC", esli: true }, { no: 2, ad: "", esli: false }, { no: 3, ad: "MacBook Air", esli: true }
];
const MOCK_PERIPHERALS: Peripherals = {
  izin: true, var: true,
  cihazlar: [
    { id: "a1", ad: "MX Keys S", dongle: true, burada: true, kanal: 1, kanallar: MOCK_CHANNELS },
    { id: "a2", ad: "MX Master 3S", dongle: true, burada: true, kanal: 1, kanallar: MOCK_CHANNELS }
  ]
};
let mockDisplays = MOCK_DISPLAYS.map((d) => ({ ...d }));
let mockConfig: Config = JSON.parse(JSON.stringify(MOCK_CONFIG));

export const getAppInfo = (): Promise<AppInfo> =>
  isTauriRuntime()
    ? invoke("get_app_info")
    : Promise.resolve({ version: __APP_VERSION__, platform: "browser", portable: false, configPath: "(önizleme)" });

export const getConfig = (): Promise<Config> =>
  isTauriRuntime() ? invoke("get_config") : Promise.resolve(mockConfig);

export const getDisplays = (): Promise<DisplayInfo[]> =>
  isTauriRuntime() ? invoke("get_displays") : Promise.resolve(mockDisplays);

export const refreshDisplays = (readHardware: boolean): Promise<DisplayInfo[]> =>
  isTauriRuntime() ? invoke("refresh_displays", { readHardware }) : Promise.resolve(mockDisplays);

/** Monitör DDC/CI'ye henüz yanıt vermediyse arka planda yeniden dener; sonuç `displays-changed` ile gelir. */
export const retryMissingDisplays = () => isTauriRuntime() ? invoke<void>("retry_missing_displays") : Promise.resolve();

export const setBrightness = (id: string, value: number) => {
  if (!isTauriRuntime()) { mockDisplays = mockDisplays.map((d) => (d.id === id ? { ...d, brightness: value } : d)); return Promise.resolve(); }
  return invoke<void>("set_brightness", { id, value });
};
export const setContrast = (id: string, value: number) =>
  isTauriRuntime() ? invoke<void>("set_contrast", { id, value }) : Promise.resolve();
export const setTemperature = (id: string, value: number) =>
  isTauriRuntime() ? invoke<void>("set_temperature", { id, value }) : Promise.resolve();
export const setInput = (id: string, code: number) =>
  isTauriRuntime() ? invoke<void>("set_input", { id, code }) : Promise.resolve();

export const setAllBrightness = (value: number): Promise<DisplayInfo[]> => {
  if (!isTauriRuntime()) { mockDisplays = mockDisplays.map((d) => ({ ...d, brightness: value })); return Promise.resolve(mockDisplays); }
  return invoke("set_all_brightness", { value });
};
export const resetDisplay = (id: string): Promise<DisplayInfo[]> =>
  isTauriRuntime() ? invoke("reset_display", { id }) : Promise.resolve(mockDisplays);
export const applyPreset = (id: string): Promise<DisplayInfo[]> =>
  isTauriRuntime() ? invoke("apply_preset", { id }) : Promise.resolve(mockDisplays);

export const updateSettings = (settings: Settings): Promise<Settings> => {
  if (!isTauriRuntime()) { mockConfig = { ...mockConfig, settings }; return Promise.resolve(settings); }
  return invoke("update_settings", { settings });
};
export const setShortcut = (action: "bright_up" | "bright_down" | "popup", shortcut: string): Promise<Settings> =>
  isTauriRuntime() ? invoke("set_shortcut", { action, shortcut }) : Promise.resolve(mockConfig.settings);
export const savePresets = (presets: Preset[]) => isTauriRuntime() ? invoke<void>("save_presets", { presets }) : Promise.resolve();
export const saveSchedules = (schedules: Schedule[]) => isTauriRuntime() ? invoke<void>("save_schedules", { schedules }) : Promise.resolve();
export const saveAppRules = (rules: AppRule[]) => isTauriRuntime() ? invoke<void>("save_app_rules", { rules }) : Promise.resolve();
export const saveDisplayProfile = (id: string, customName: string, inputAliases: InputAlias[]): Promise<DisplayInfo[]> =>
  isTauriRuntime() ? invoke("save_display_profile", { id, customName, inputAliases }) : Promise.resolve(mockDisplays);
export const getPeripherals = (): Promise<Peripherals> =>
  isTauriRuntime() ? invoke("get_peripherals") : Promise.resolve(MOCK_PERIPHERALS);
export const requestInputPermission = () => isTauriRuntime() ? invoke<void>("request_input_permission") : Promise.resolve();
export const setInputChannel = (id: string, code: number, channel: number): Promise<void> => {
  if (isTauriRuntime()) return invoke<void>("set_input_channel", { id, code, channel });
  const p = mockConfig.profiles[id];
  mockConfig = { ...mockConfig, profiles: { ...mockConfig.profiles, [id]: { ...p, inputChannels: { ...p?.inputChannels, [code]: channel } } } };
  return Promise.resolve();
};

export const resizePopup = (height: number) => isTauriRuntime() ? invoke<void>("resize_popup", { height }) : Promise.resolve();
export const openUrl = (url: string) => isTauriRuntime() ? invoke<void>("open_url", { url }) : Promise.resolve(void window.open(url, "_blank", "noopener"));
export const openSettings = () => isTauriRuntime() ? invoke<void>("open_settings") : Promise.resolve();

export async function onEventPayload<T>(name: string, cb: (payload: T) => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<T>(name, (e) => cb(e.payload));
}
export async function onEvent(name: string, cb: () => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen(name, cb);
}
