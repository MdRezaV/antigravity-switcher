export type CloseBehavior = "ask" | "graceful" | "force";
export type ReopenBehavior = "ask" | "always" | "never";
export type ThemeMode = "system" | "light" | "dark";

export interface Settings {
  auth_file_path: string;
  credential_scope_path: string;
  app_storage_path: string;
  launch_command: string;
  clean_companion_state: boolean;
  close_behavior: CloseBehavior;
  reopen_behavior: ReopenBehavior;
  theme: ThemeMode;
  mask_emails: boolean;
}

export interface Profile {
  id: string;
  name: string;
  note: string;
  created_at: string;
  last_used_at: string | null;
  last_synced_at: string | null;
  has_auth: boolean;
  email: string | null;
  auth_method: string | null;
  token_expiry: string | null;
  auth_sha256: string | null;
}

export interface LiveAuthStatus {
  exists: boolean;
  path: string;
  email: string | null;
  auth_method: string | null;
  token_expiry: string | null;
  sha256: string | null;
  modified_at: string | null;
  synced_with_active: boolean;
  email_mismatch: boolean;
  matches_profile_id: string | null;
}

export interface ProcessStatus {
  running: boolean;
  app_pids: number[];
  language_server_pids: number[];
  total_count: number;
}

export interface AppSnapshot {
  active_profile_id: string | null;
  profiles: Profile[];
  settings: Settings;
  live_auth: LiveAuthStatus;
  process: ProcessStatus;
  config_dir: string;
}

export interface SyncOutcome {
  changed: boolean;
  synced_profile_id: string | null;
  email: string | null;
  email_mismatch: boolean;
  message: string | null;
}

export interface SwitchResult {
  snapshot: AppSnapshot;
  switched_to_empty: boolean;
  reopened: boolean;
  backup_created: string | null;
}

export type CreateProfileMode =
  | { mode: "empty" }
  | { mode: "capture_live" }
  | { mode: "import_file"; path: string };
