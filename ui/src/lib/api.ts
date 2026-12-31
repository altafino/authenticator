// Typed wrappers around the Tauri commands in src-tauri/src/commands.rs.
import { invoke } from "@tauri-apps/api/core";

export type Method = "totp" | "hotp" | "steam";
export type Algorithm = "sha1" | "sha256" | "sha512";

export interface Settings {
  db_path: string | null;
  theme: "system" | "light" | "dark";
  auto_lock: boolean;
  auto_lock_timeout: number;
  download_favicons: boolean;
  onboarded: boolean;
  shared_db_warning_ack: boolean;
}

export interface AppInfo {
  settings: Settings;
  db_path: string | null;
  db_error: string | null;
  db_read_only: boolean;
  default_db_path: string | null;
  default_db_exists: boolean;
  flatpak_db_path: string | null;
  flatpak_db_exists: boolean;
  store_backend: string | null;
  store_error: string | null;
  has_password: boolean;
  locked: boolean;
  adopt_available: boolean;
  platform: string;
}

export interface Provider {
  id: number;
  name: string;
  website: string | null;
  help_url: string | null;
  image_uri: string | null;
  period: number;
  digits: number;
  default_counter: number;
  algorithm: Algorithm;
  method: Method;
}

export interface Account {
  id: number;
  name: string;
  counter: number;
  provider: Provider;
  has_secret: boolean;
  /** This app's own icon for the account (overrides the provider image), or null. */
  icon: string | null;
}

export interface Group {
  provider: Provider;
  accounts: Account[];
}

/** The account list, ordered by the backend (pins first, then groups). */
export interface AccountsView {
  /** Echo back to the layout commands; the backend rejects a stale one. */
  db_path: string;
  can_reset_order: boolean;
  pinned: Account[];
  groups: Group[];
}

export type Section = { kind: "pinned" } | { kind: "groups" } | { kind: "group"; provider_id: number };

export interface Code {
  id: number;
  code: string | null;
  valid_until: number | null;
  period: number;
  error: string | null;
}

export type Scanned =
  | {
      kind: "account";
      issuer: string;
      name: string;
      secret: string;
      method: Method;
      algorithm: Algorithm;
      digits: number | null;
      period: number | null;
      counter: number | null;
    }
  | { kind: "migration"; count: number; data: string };

export interface FormatInfo {
  id: string;
  title: string;
  subtitle: string;
  encryptable: boolean;
  scannable: boolean;
}

export interface ImportResult {
  account: string;
  issuer: string;
  outcome: "adopted" | "created" | "skipped" | "failed";
  error: string | null;
}

export interface ImportSummary {
  format: string;
  results: ImportResult[];
  adopted: number;
  created: number;
  skipped: number;
  failed: number;
}

export interface AdoptReport {
  keyring_items: number;
  adopted: number;
  already_present: number;
  missing: number;
  orphan_tokens: number;
  password_adopted: boolean;
}

export type ExportFormat = "aegis" | "and_otp" | "otpauth_list";

export type InstallKind = "appimage" | "flatpak" | "arch" | "deb" | "rpm" | "dmg" | "msi" | "dev" | "other";

export interface AboutInfo {
  version: string;
  install_kind: InstallKind;
  os: string;
  arch: string;
}

export interface UpdateCheck {
  current: string;
  latest: string;
  /** The latest release is newer than the running version. */
  newer: boolean;
  /** The release page on GitHub. */
  url: string;
  published_at: string | null;
}

export const api = {
  appInfo: () => invoke<AppInfo>("app_info"),
  aboutInfo: () => invoke<AboutInfo>("about_info"),
  checkUpdate: () => invoke<UpdateCheck>("check_update"),
  chooseDb: (path: string, create: boolean) => invoke<void>("choose_db", { path, create }),
  saveSettings: (settings: Settings) => invoke<void>("save_settings", { settings }),
  unlock: (password: string) => invoke<boolean>("unlock", { password }),
  lock: () => invoke<void>("lock"),
  setPassword: (current: string | null, next: string) =>
    invoke<void>("set_password", { current, new: next }),
  removePassword: (current: string) => invoke<void>("remove_password", { current }),
  accounts: () => invoke<AccountsView>("accounts"),
  setPinned: (dbPath: string, id: number, pinned: boolean) => invoke<void>("set_pinned", { dbPath, id, pinned }),
  setOrder: (dbPath: string, section: Section, ids: number[]) => invoke<void>("set_order", { dbPath, section, ids }),
  resetOrder: (dbPath: string) => invoke<void>("reset_order", { dbPath }),
  /** Provider image, shared with GNOME Authenticator. `path: null` goes back to the website icon. */
  setProviderImage: (id: number, path: string | null) => invoke<void>("set_provider_image", { id, path }),
  /** Account icon, this app only. `path: null` removes it. */
  setAccountIcon: (dbPath: string, id: number, path: string | null) =>
    invoke<void>("set_account_icon", { dbPath, id, path }),
  accountIcon: (name: string, size: 32 | 96) => invoke<string | null>("account_icon", { name, size }),
  codes: () => invoke<Code[]>("codes"),
  hotpAdvance: (id: number) => invoke<number>("hotp_advance", { id }),
  addAccount: (account: {
    issuer: string;
    name: string;
    secret: string;
    method: Method;
    algorithm: Algorithm;
    digits: number | null;
    period: number | null;
    counter: number | null;
    website: string | null;
  }) => invoke<number>("add_account", { account }),
  updateAccount: (edit: { id: number; name: string; provider_name: string; counter: number | null }) =>
    invoke<void>("update_account", { edit }),
  deleteAccount: (id: number) => invoke<void>("delete_account", { id }),
  accountSecret: (id: number) =>
    invoke<{ secret: string; uri: string; qr_svg: string }>("account_secret", { id }),
  providers: () => invoke<Provider[]>("providers"),
  saveProvider: (provider: Omit<Provider, "id" | "image_uri"> & { id: number | null }) =>
    invoke<Provider>("save_provider", { provider }),
  deleteProvider: (id: number) => invoke<void>("delete_provider", { id }),
  providerIcon: (id: number, size: 32 | 96) => invoke<string | null>("provider_icon", { id, size }),
  parseUri: (uri: string) => invoke<Scanned>("parse_uri", { uri }),
  scanImageFile: (path: string) => invoke<Scanned>("scan_image_file", { path }),
  scanRgba: (width: number, height: number, rgba: number[]) =>
    invoke<Scanned>("scan_rgba", { width, height, rgba }),
  scanFrame: (width: number, height: number, b64: string) =>
    invoke<Scanned | null>("scan_frame", { width, height, b64 }),
  /** Use this, not the clipboard plugin: see src-tauri/src/clipboard.rs. */
  copyText: (text: string) => invoke<void>("copy_text", { text }),
  scanScreenshot: () => invoke<Scanned>("scan_screenshot"),
  restoreFormats: () => invoke<FormatInfo[]>("restore_formats"),
  importFile: (path: string, format: string | null, password: string | null) =>
    invoke<ImportSummary>("import_file", { path, format, password }),
  importText: (text: string) => invoke<ImportSummary>("import_text", { text }),
  adoptFlatpak: (adoptPassword: boolean) => invoke<AdoptReport>("adopt_flatpak", { adoptPassword }),
  exportFile: (path: string, format: ExportFormat, password: string | null) =>
    invoke<{ exported: number; missing: string[] }>("export_file", { path, format, password }),
};

export function errorText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : JSON.stringify(e);
}
