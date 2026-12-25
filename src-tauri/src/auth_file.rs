use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::models::{CloseBehavior, ReopenBehavior, Settings, ThemeMode};

pub const AUTH_FILENAME: &str = "jetski-standalone-oauth-token";
pub const UNIFIED_AUTH_FILENAME: &str = "jetski-standalone-oauth-token-unified";
pub const UNIFIED_SESSION_FILENAME: &str = "jetski-standalone-oauth-token-unified-session";
pub const SCOPE_FILENAME: &str = "credential-user-scope";

#[derive(Debug, Clone, Default)]
pub struct ParsedAuthMeta {
    pub email: Option<String>,
    pub auth_method: Option<String>,
    pub token_expiry: Option<String>,
    pub sha256: String,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

pub fn parse_auth_bytes(bytes: &[u8]) -> ParsedAuthMeta {
    let sha256 = sha256_hex(bytes);
    let Ok(val) = serde_json::from_slice::<Value>(bytes) else {
        return ParsedAuthMeta {
            sha256,
            ..Default::default()
        };
    };

    let email = val
        .get("id_token_email")
        .and_then(|v| v.as_str())
        .or_else(|| val.get("email").and_then(|v| v.as_str()))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    let auth_method = val
        .get("auth_method")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    let token_expiry = val
        .get("token")
        .and_then(|t| t.get("expiry"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    ParsedAuthMeta {
        email,
        auth_method,
        token_expiry,
        sha256,
    }
}

pub fn file_modified_utc(path: &Path) -> Option<DateTime<Utc>> {
    let meta = fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?;
    Some(DateTime::<Utc>::from(modified))
}

pub fn expand_tilde(path_str: &str) -> PathBuf {
    let trimmed = path_str.trim();
    if let Some(rest) = trimmed.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    } else if trimmed == "~" {
        if let Some(home) = dirs::home_dir() {
            return home;
        }
    }
    PathBuf::from(trimmed)
}

pub fn ensure_private_dir(path: &Path) -> Result<()> {
    fs::create_dir_all(path)
        .with_context(|| format!("Failed to create directory: {}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

pub fn atomic_write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .context("Target file has no parent directory")?;
    fs::create_dir_all(parent)
        .with_context(|| format!("Failed to create parent directory: {}", parent.display()))?;

    let tmp_name = format!(
        ".{}.tmp.{}",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file"),
        uuid::Uuid::new_v4()
    );
    let tmp_path = parent.join(tmp_name);

    fs::write(&tmp_path, bytes)
        .with_context(|| format!("Failed to write temp file: {}", tmp_path.display()))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o600)).with_context(|| {
            format!("Failed to set 0600 permissions on {}", tmp_path.display())
        })?;
    }

    fs::rename(&tmp_path, path).with_context(|| {
        let _ = fs::remove_file(&tmp_path);
        format!("Failed to move {} into place at {}", tmp_path.display(), path.display())
    })?;

    Ok(())
}

pub fn atomic_write_regular(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .context("Target file has no parent directory")?;
    fs::create_dir_all(parent)
        .with_context(|| format!("Failed to create parent directory: {}", parent.display()))?;

    let tmp_name = format!(
        ".{}.tmp.{}",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file"),
        uuid::Uuid::new_v4()
    );
    let tmp_path = parent.join(tmp_name);
    fs::write(&tmp_path, bytes)
        .with_context(|| format!("Failed to write temp file: {}", tmp_path.display()))?;

    fs::rename(&tmp_path, path).with_context(|| {
        let _ = fs::remove_file(&tmp_path);
        format!("Failed to move {} into place at {}", tmp_path.display(), path.display())
    })?;
    Ok(())
}

pub fn remove_if_exists(path: &Path) -> Result<bool> {
    if !path.exists() && path.symlink_metadata().is_err() {
        return Ok(false);
    }
    fs::remove_file(path)
        .with_context(|| format!("Failed to remove file: {}", path.display()))?;
    Ok(true)
}

/// Updates or removes only the onboarding login-hint keys in Antigravity's
/// `app_storage.json` while keeping all other settings and layouts untouched.
pub fn update_app_storage_login_hint(app_storage_path: &Path, email: Option<&str>) -> Result<()> {
    if !app_storage_path.exists() {
        return Ok(());
    }

    let raw = fs::read_to_string(app_storage_path).with_context(|| {
        format!(
            "Failed to read Antigravity app storage: {}",
            app_storage_path.display()
        )
    })?;

    let Ok(mut json) = serde_json::from_str::<Value>(&raw) else {
        return Ok(());
    };

    let Some(obj) = json.as_object_mut() else {
        return Ok(());
    };

    match email.map(str::trim).filter(|s| !s.is_empty()) {
        Some(addr) => {
            obj.insert(
                "agy.onboarding.lastLoginUsername".to_string(),
                Value::String(addr.to_string()),
            );
        }
        None => {
            obj.remove("agy.onboarding.lastLoginUsername");
            obj.remove("agy.onboarding.lastLoginIsGcpTos");
        }
    }

    let serialized = serde_json::to_string_pretty(&json)
        .context("Failed to serialize Antigravity app storage")?;
    atomic_write_regular(app_storage_path, serialized.as_bytes())?;
    Ok(())
}

pub fn default_config_dir() -> Result<PathBuf> {
    if let Ok(override_dir) = std::env::var("ANTIGRAVITY_SWITCHER_CONFIG_DIR") {
        let trimmed = override_dir.trim();
        if !trimmed.is_empty() {
            return Ok(expand_tilde(trimmed));
        }
    }
    let base = dirs::config_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join(".config")))
        .context("Could not determine configuration directory")?;
    Ok(base.join("antigravity-switcher"))
}

pub fn detect_default_settings() -> Settings {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));

    let gemini_dir = home.join(".gemini");
    let unified_path = gemini_dir.join(UNIFIED_AUTH_FILENAME);
    let legacy_path = gemini_dir.join(AUTH_FILENAME);
    let auth_file_path = if unified_path.exists() {
        unified_path
    } else {
        legacy_path
    }
    .to_string_lossy()
    .into_owned();

    #[cfg(target_os = "macos")]
    let (credential_scope_path, app_storage_path, launch_command) = {
        let app_support = home.join("Library/Application Support");
        (
            app_support
                .join("antigravity")
                .join(SCOPE_FILENAME)
                .to_string_lossy()
                .into_owned(),
            app_support
                .join("Antigravity/app_storage.json")
                .to_string_lossy()
                .into_owned(),
            "open -a Antigravity".to_string(),
        )
    };

    #[cfg(target_os = "windows")]
    let (credential_scope_path, app_storage_path, launch_command) = {
        let roaming = dirs::config_dir().unwrap_or_else(|| home.join("AppData/Roaming"));
        let local = dirs::data_local_dir().unwrap_or_else(|| home.join("AppData/Local"));
        (
            roaming
                .join("antigravity")
                .join(SCOPE_FILENAME)
                .to_string_lossy()
                .into_owned(),
            roaming
                .join("Antigravity/app_storage.json")
                .to_string_lossy()
                .into_owned(),
            local
                .join("Programs/Antigravity/Antigravity.exe")
                .to_string_lossy()
                .into_owned(),
        )
    };

    #[cfg(all(unix, not(target_os = "macos")))]
    let (credential_scope_path, app_storage_path, launch_command) = {
        let config_root = dirs::config_dir().unwrap_or_else(|| home.join(".config"));
        let candidates = [
            home.join(".local/bin/antigravity-smart-launcher.sh"),
            home.join(".local/bin/antigravity"),
            PathBuf::from("/usr/bin/antigravity"),
            PathBuf::from("/opt/Antigravity/antigravity-app"),
        ];
        let detected_launch = candidates
            .into_iter()
            .find(|p| p.exists())
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| "antigravity".to_string());

        (
            config_root
                .join("antigravity")
                .join(SCOPE_FILENAME)
                .to_string_lossy()
                .into_owned(),
            config_root
                .join("Antigravity/app_storage.json")
                .to_string_lossy()
                .into_owned(),
            detected_launch,
        )
    };

    Settings {
        auth_file_path,
        credential_scope_path,
        app_storage_path,
        launch_command,
        clean_companion_state: true,
        close_behavior: CloseBehavior::Ask,
        reopen_behavior: ReopenBehavior::Always,
        theme: ThemeMode::System,
        mask_emails: false,
    }
}
