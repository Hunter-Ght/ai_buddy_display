export type ConnectionMode = "auto" | "usb_adb" | "wifi_lan";
export type DisplayColorMode = "vivid_color" | "warm_paper" | "e_ink_mono";
export type AppEdition = "lx04";
export type EInkTheme =
  | "focus_card"
  | "bento"
  | "lens"
  | "weather"
  | "news"
  | "lanes"
  | "hand"
  | "room"
  | "lulu"
  | "board"
  | "garden"
  | "cockpit"
  | "flap_board"
  | "terminal"
  | "metro"
  | "editorial_swiss";
export type Buddy = "lulu" | "doujie" | "mochi" | "capy" | "clawd" | "codex";
export type ColorScheme = "auto" | "light" | "dark";
export type EInkImageFormat = "mono" | "gray4" | "gray16";
export type PageKind = "overview" | "timeline" | "quota_detail" | "gallery" | "gift_card";
export type GalleryFit = "contain" | "cover";
export type GalleryTone = "color" | "photo" | "document";
export type GalleryFrame = "borderless" | "gallery_mat" | "polaroid";

export interface GalleryItemView {
  id: string;
  title: string;
  caption: string;
  fit: GalleryFit;
  tone: GalleryTone;
  frame: GalleryFrame;
  created_at: number;
  thumb_base64: string;
}

export interface GallerySettings {
  active_item_id: string | null;
  slideshow_enabled: boolean;
  slideshow_interval_mins: number;
  yield_to_agent: boolean;
}
export type AgentStatus = "WORKING" | "WAITING" | "DONE" | "ERROR" | "IDLE";
export type GiftCardFrame =
  | "exhibition"
  | "maison_card"
  | "noir_card"
  | "minimal_stamp"
  | "botanical_ink"
  | "tech_blueprint"
  | "boarding_pass"
  | "wax_seal"
  | "poster_bold"
  | "night_sky"
  | "ribbon_box"
  | "vertical_letter"
  | "red_envelope"
  | "christmas";
export type DeviceLinkStatus =
  | "disconnected"
  | "connecting"
  | "listening"
  | "connected"
  | "reconnecting"
  | "error";

export interface QuotaWindow {
  label: string;
  remaining_percent: number;
  resets_at: number | null;
}

export interface ProviderQuota {
  id: string;
  name: string;
  short_name: string;
  active: boolean;
  installed: boolean;
  logged_in: boolean;
  plan: string | null;
  primary: QuotaWindow | null;
  secondary: QuotaWindow | null;
  extra_note: string | null;
  updated_at: number;
  status_reason: string;
}

export interface TaskSteps {
  done: number;
  total: number;
  current: string;
}

export interface AgentTask {
  id: string;
  agent: string;
  workspace: string;
  title: string;
  detail: string;
  /** Latest sentence worth reading (question / error / what it last said). */
  headline: string;
  /** What it is doing right now, in plain words. */
  action: string;
  steps: TaskSteps | null;
  status: AgentStatus;
  started_at: number;
  updated_at: number;
  finished_at: number | null;
  acknowledged: boolean;
  pid: number | null;
  source: string;
}

export interface GiftMusicTrackInfo {
  id: string;
  title: string;
  subtitle: string;
  tag: string;
  duration_secs: number;
  size_bytes: number;
}

export interface PreparedCustomAudio {
  name: string;
  mime: string;
  ext: string;
  size_bytes: number;
  data_url: string;
  trimmed_to_15s: boolean;
}

export interface GiftCardConfig {
  title: string;
  message: string;
  signature: string;
  frame: GiftCardFrame;
  photo_base64: string | null;
  music_id: string;
  music_volume: number;
  custom_audio_name: string | null;
  custom_audio_base64: string | null;
}

export interface ProviderVisibility {
  codex: boolean;
  antigravity: boolean;
  cindy: boolean;
  claude_code: boolean;
  workbuddy: boolean;
}

export interface Settings {
  host_id: string;
  host_name: string;
  device_ip: string;
  usb_serial: string;
  usb_auto_launch: boolean;
  connection_mode: ConnectionMode;
  auto_connect: boolean;
  theme: EInkTheme;
  /** Companion character used by every layout: lulu, doujie, mochi, capy, clawd, codex. */
  buddy: Buddy;
  /** Light / dark for layouts the speaker draws itself. */
  color_scheme: ColorScheme;
  display_color_mode: DisplayColorMode;
  image_format: EInkImageFormat;
  lx04_brightness: number;
  /** Phones play to the speaker over Bluetooth (kept connectable for paired phones). */
  lx04_bt_speaker: boolean;
  /** The speaker shows up in music apps' 投放 (DLNA) lists. */
  lx04_dlna: boolean;
  night_dim_enabled: boolean;
  speaker_approval: boolean;
  night_dim_start_hour: number;
  night_dim_end_hour: number;
  night_dim_brightness: number;
  standby_mode: string;
  animation_enabled: boolean;
  poll_interval_secs: number;
  sound_enabled: boolean;
  sound_volume: number;
  dnd_enabled: boolean;
  dnd_start_hour: number;
  dnd_end_hour: number;
  launch_at_login: boolean;
  codex_auto_follow: boolean;
  cindy_auto_follow: boolean;
  claude_auto_follow: boolean;
  antigravity_auto_follow: boolean;
  workbuddy_auto_follow: boolean;
  workbuddy_monthly_credits: number;
  lx04_bluetooth: boolean;
  /** Speakers paired over USB / Wi-Fi: the only ones Bluetooth connects to. */
  lx04_ble_speakers?: string[];
  provider_visibility: ProviderVisibility;
  onboarding_completed: boolean;
  gift_card: GiftCardConfig;
  gallery: GallerySettings;
}

export interface DeviceState {
  status: DeviceLinkStatus;
  device_id: string | null;
  device_name: string | null;
  address: string | null;
  transport: string | null;
  app_version: string | null;
  battery_percent: number | null;
  charging: boolean | null;
  wifi_rssi_dbm: number | null;
  free_ram_mb: number | null;
  brightness: number | null;
  gift_sealed: boolean;
  last_push_at: number | null;
  last_error: string | null;
}

export interface DiscoveredLanLx04 {
  device_id: string;
  model: string;
  app_version: string;
  ip: string;
  gift_sealed: boolean;
  last_seen: number;
}

export interface AppSnapshot {
  edition: AppEdition;
  settings: Settings;
  device: DeviceState;
  current_page: PageKind;
  /** Scene page shared by the speaker and the Mac preview. */
  scene_page?: string;
  tasks: AgentTask[];
  quotas: ProviderQuota[];
  active_quota_count: number;
  preview_png_base64: string;
  demo_active: boolean;
  hook_port: number;
  sync_port: number;
  ble_status: string;
  ble_connected: boolean;
  lan_ips: string[];
  discovered_lan: DiscoveredLanLx04[];
  last_updated: number;
  gallery_count: number;
}

export type AdbDeviceAuthState = "ready" | "unauthorized" | "offline" | "unknown";

export interface AdbDeviceInfo {
  serial: string;
  auth_state: AdbDeviceAuthState;
  model: string | null;
  device_name: string | null;
  android_version: string | null;
  sdk_int: number | null;
  screen_size: string | null;
  wifi_ip: string | null;
  app_installed: boolean;
  app_version: string | null;
  reverse_active: boolean;
  stay_awake_enabled: boolean;
}

export interface Lx04UsbProbeReport {
  adb_found: boolean;
  adb_path: string | null;
  adb_version: string | null;
  bundled_apk_found: boolean;
  bundled_apk_path: string | null;
  bundled_apk_size: number | null;
  bundled_apk_version: string | null;
  devices: AdbDeviceInfo[];
  /** LX04 speakers on USB with USB debugging off (a stock, never-flashed unit). */
  stock_usb_devices: string[];
  hint: string;
}

export interface Lx04SetupProgress {
  stage: string;
  percent: number;
  message: string;
}

export interface HookStatusReport {
  codex_installed: boolean;
  codex_hook_configured: boolean;
  antigravity_installed: boolean;
  antigravity_hook_configured: boolean;
  antigravity_cli_installed: boolean;
  antigravity_cli_path: string | null;
  claude_installed: boolean;
  claude_hook_configured: boolean;
  claude_statusline_configured: boolean;
  cindy_installed: boolean;
  backup_files: Record<string, string>;
}
