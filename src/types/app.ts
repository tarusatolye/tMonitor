export type LanguageId = "tr" | "en";
export type ThemeId = "system" | "karanlik" | "modern" | "sage" | "ocean" | "forest" | "sunset" | "violet" | "sand";
export type ControlMode = "ddc" | "builtin" | "software";

export const ALL = "__ALL__";

export interface InputAlias {
  code: number;
  name: string;
  enabled: boolean;
}

export interface InputOption {
  code: number;
  name: string;
  enabled: boolean;
}

export interface DisplayInfo {
  id: string;
  name: string;
  systemName: string;
  builtin: boolean;
  mode: ControlMode;
  brightness: number;
  contrast: number;
  temperature: number;
  hasContrast: boolean;
  inputCode: number;
  inputs: InputOption[];
}

export interface DisplayProfile {
  id: string;
  customName: string;
  brightness: number;
  contrast: number;
  temperature: number;
  lastInput: number;
  inputAliases: InputAlias[];
  inputChannels?: Record<string, number>;
}

export interface Levels {
  target: string;
  brightness: number | null;
  contrast: number | null;
  temperature: number | null;
}

export interface Preset extends Levels {
  id: string;
  key: string;
  name: string;
}

export interface Schedule extends Levels {
  id: string;
  enabled: boolean;
  time: string;
}

export interface AppRule extends Levels {
  id: string;
  enabled: boolean;
  appId: string;
}

export interface Settings {
  language: LanguageId;
  theme: ThemeId;
  startAtLogin: boolean;
  autoUpdateCheck: boolean;
  lastUpdateCheck: number;
  shortcutBrightUp?: string;
  shortcutBrightDown?: string;
  shortcutPopup?: string;
  peripheralSwitch?: boolean;
  peripheralsOff?: string[];
}

export interface PeripheralChannel {
  no: number;
  ad: string;
  esli: boolean;
}

export interface Peripheral {
  id: string;
  ad: string;
  dongle: boolean;
  burada: boolean;
  kanal: number;
  kanallar: PeripheralChannel[];
}

export interface Peripherals {
  izin: boolean;
  var: boolean;
  cihazlar: Peripheral[];
}

export interface Config {
  settings: Settings;
  profiles: Record<string, DisplayProfile>;
  presets: Preset[];
  schedules: Schedule[];
  appRules: AppRule[];
}

export interface AppInfo {
  version: string;
  platform: string;
  portable: boolean;
  configPath: string;
}

export const KNOWN_INPUTS: Array<[number, string]> = [
  [0x0f, "DisplayPort 1"], [0x10, "DisplayPort 2"], [0x11, "HDMI 1"], [0x12, "HDMI 2"], [0x1b, "USB-C"]
];

export const DEFAULT_PRESET_KEYS = ["movie", "daylight", "work", "night"];
