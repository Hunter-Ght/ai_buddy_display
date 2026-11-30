export type ConnectionMode = "active" | "passive" | "auto_direct" | "ble_direct" | "usb_direct";
export type AppEdition = "stock" | "direct";
export type EInkTheme =
  | "lock_screen"
  | "live_activity"
  | "editorial_lock"
  | "note"
  | "lulu"
  | "doujie"
  | "mochi_cat"
  | "capybara"
  | "tamagotchi"
  | "maison"
  | "noir"
  | "cover"
  | "studio"
  | "gallery_label"
  | "rhythm"
  | "grid"
  | "poetry_page"
  | "almanac"
  | "editorial_swiss"
  | "braun_hardware"
  | "paper_zen"
  | "lab_panel"
  | "dot_matrix"
  | "broadsheet";
export type EInkImageFormat = "mono" | "gray4" | "gray16";
export type PageKind = "overview" | "timeline" | "quota_detail" | "gallery" | "gift_card";
export type GalleryFit = "contain" | "cover";
export type GalleryTone = "photo" | "document";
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
  | "vertical_letter";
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

export interface AgentTask {
  id: string;
  agent: string;
  workspace: string;
  title: string;
  detail: string;
  status: AgentStatus;
  started_at: number;
  updated_at: number;
  finished_at: number | null;
  acknowledged: boolean;
  pid: number | null;
  source: string;
}

export interface GiftCardConfig {
  title: string;
  message: string;
  signature: string;
  frame: GiftCardFrame;
  photo_base64: string | null;
}

export interface ProviderVisibility {
  codex: boolean;
  antigravity: boolean;
  cindy: boolean;
  claude_code: boolean;
}

export interface Settings {
  device_ip: string;
  ble_device_id: string;
  ble_pairing_pin: string;
  usb_port: string;
  connection_mode: ConnectionMode;
  auto_connect: boolean;
  theme: EInkTheme;
  image_format: EInkImageFormat;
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
  fw_version: string | null;
  dual_boot_available: boolean;
  active_ota_slot: number | null;
  battery_percent: number | null;
  charging: boolean | null;
  wifi_rssi_dbm: number | null;
  last_push_at: number | null;
  last_error: string | null;
}

export interface AppSnapshot {
  edition: AppEdition;
  settings: Settings;
  device: DeviceState;
  current_page: PageKind;
  tasks: AgentTask[];
  quotas: ProviderQuota[];
  active_quota_count: number;
  preview_png_base64: string;
  demo_active: boolean;
  hook_port: number;
  last_updated: number;
  gallery_count: number;
}

export interface DirectDiscoveredDevice {
  id: string;
  name: string;
  transport: "ble" | "usb";
  address: string;
  rssi: number | null;
}

export interface UsbPortInfo {
  port: string;
  label: string;
  is_esp32s3: boolean;
  vid: number | null;
  pid: number | null;
}

export interface PartitionEntry {
  name: string;
  ptype: number;
  subtype: number;
  type_label: string;
  subtype_label: string;
  offset: number;
  size: number;
  flags: number;
}

export interface PartitionAnalysis {
  entries: PartitionEntry[];
  dual_ota_supported: boolean;
  otadata_offset: number | null;
  otadata_size: number | null;
  active_stock_slot: string | null;
  active_ota_seq: number;
  target_dual_slot: PartitionEntry | null;
  summary: string;
}

export interface BackupRecord {
  filename: string;
  path: string;
  size_bytes: number;
  sha256: string;
  created_at: number;
  mac: string | null;
  analysis: PartitionAnalysis | null;
}

export interface FirmwareToolboxStatus {
  esptool_found: boolean;
  esptool_cmd: string | null;
  esptool_version: string | null;
  bundled_app_bin: string | null;
  bundled_app_size: number | null;
  bundled_merged_bin: string | null;
  bundled_merged_size: number | null;
  usb_ports: UsbPortInfo[];
  backup_dir: string;
  backups: BackupRecord[];
}

export interface ChipProbeResult {
  port: string;
  chip: string;
  mac: string | null;
  flash_size: string | null;
  raw_output: string;
}

export interface FirmwareProgressEvent {
  stage: string;
  percent: number | null;
  line: string;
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
