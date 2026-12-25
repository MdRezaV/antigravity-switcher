use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CloseBehavior {
    Ask,
    Graceful,
    Force,
}

impl Default for CloseBehavior {
    fn default() -> Self {
        Self::Ask
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReopenBehavior {
    Ask,
    Always,
    Never,
}

impl Default for ReopenBehavior {
    fn default() -> Self {
        Self::Always
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

impl Default for ThemeMode {
    fn default() -> Self {
        Self::System
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub auth_file_path: String,
    pub credential_scope_path: String,
    pub app_storage_path: String,
    pub launch_command: String,
    pub clean_companion_state: bool,
    pub close_behavior: CloseBehavior,
    pub reopen_behavior: ReopenBehavior,
    pub theme: ThemeMode,
    pub mask_emails: bool,
}

impl Default for Settings {
    fn default() -> Self {
        crate::auth_file::detect_default_settings()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub note: String,
    pub created_at: DateTime<Utc>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub last_synced_at: Option<DateTime<Utc>>,
    pub has_auth: bool,
    pub email: Option<String>,
    pub auth_method: Option<String>,
    pub token_expiry: Option<String>,
    pub auth_sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoreData {
    pub version: u32,
    pub active_profile_id: Option<String>,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub profiles: Vec<Profile>,
}

impl StoreData {
    pub fn new(settings: Settings) -> Self {
        Self {
            version: 1,
            active_profile_id: None,
            settings,
            profiles: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveAuthStatus {
    pub exists: bool,
    pub path: String,
    pub email: Option<String>,
    pub auth_method: Option<String>,
    pub token_expiry: Option<String>,
    pub sha256: Option<String>,
    pub modified_at: Option<DateTime<Utc>>,
    pub synced_with_active: bool,
    pub email_mismatch: bool,
    pub matches_profile_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ProcessStatus {
    pub running: bool,
    pub app_pids: Vec<u32>,
    pub language_server_pids: Vec<u32>,
    pub total_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSnapshot {
    pub active_profile_id: Option<String>,
    pub profiles: Vec<Profile>,
    pub settings: Settings,
    pub live_auth: LiveAuthStatus,
    pub process: ProcessStatus,
    pub config_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncOutcome {
    pub changed: bool,
    pub synced_profile_id: Option<String>,
    pub email: Option<String>,
    pub email_mismatch: bool,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SwitchResult {
    pub snapshot: AppSnapshot,
    pub switched_to_empty: bool,
    pub reopened: bool,
    pub backup_created: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum CreateProfileMode {
    Empty,
    CaptureLive,
    ImportFile { path: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupProfileEntry {
    pub profile: Profile,
    pub auth_json_raw: Option<String>,
    pub credential_scope_raw: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupBundle {
    pub version: u32,
    pub exported_at: DateTime<Utc>,
    pub profiles: Vec<BackupProfileEntry>,
}
